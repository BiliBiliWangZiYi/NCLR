// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Monitors: which blocks make one screen, touches, and sending screens to the players near.

use super::*;

impl Server {
    /// Every loaded monitor, for add-ons.
    pub fn monitors(&self) -> Vec<(&'static str, Group)> {
        let mut live = self.devices.live.lock().unwrap();
        let all = live.monitors.groups();
        // Its programs hear of a new size here, as when they are the first to find it.
        let mut told = Vec::new();
        for (dimension, group, _) in all.iter().filter(|g| g.2) {
            for (id, a) in live.attached.iter().filter(|(_, a)| a.dimension == *dimension) {
                let touches = |p: &&Peripheral| matches!(p.kind, Kind::Monitor(Some(g)) if g.origin == group.origin);
                told.extend(a.peripherals.iter().filter(touches).map(|p| (*id, p.side)));
            }
        }
        drop(live);
        for (id, side) in told {
            self.devices.hub.notify(id, vec![Value::str("monitor_resize"), Value::str(side)]);
        }
        all.into_iter().map(|(dimension, group, _)| (dimension, group)).collect()
    }
}

/// The methods a monitor peripheral has: the terminal's, and its text scale.
pub(super) const MONITOR_METHODS: &[&str] = &[
    "write", "blit", "clear", "clearLine", "scroll", "getCursorPos", "setCursorPos", "getCursorBlink",
    "setCursorBlink", "getSize", "isColour", "isColor", "getTextColour", "getTextColor", "setTextColour",
    "setTextColor", "getBackgroundColour", "getBackgroundColor", "setBackgroundColour", "setBackgroundColor",
    "getPaletteColour", "getPaletteColor", "setPaletteColour", "setPaletteColor", "getLine", "setTextScale",
    "getTextScale",
];

/// Every monitor block (by level: position, facing, tick last seen), the screens of their groups, and
/// the computers attached to each screen (by side), for their events.
#[derive(Default)]
pub struct Monitors {
    pub(super) blocks: HashMap<&'static str, HashMap<[i32; 3], (Direction, u64)>>,
    pub screens: Screens,
    pub(super) links: HashMap<monitor::Key, HashMap<u32, (&'static str, u64)>>,
    /// The screen version each player last got.
    pub(super) sent: HashMap<(u128, monitor::Key), u64>,
}

impl Monitors {
    pub(super) fn group(&self, dimension: &'static str, pos: [i32; 3]) -> Option<Group> {
        let blocks = self.blocks.get(dimension)?;
        let facing: HashMap<[i32; 3], Direction> = blocks.iter().map(|(p, (d, _))| (*p, *d)).collect();
        monitor::group_of(&facing, pos)
    }

    /// Every group there is. Each has a screen from now on, also one no program wrote on: that's how players near know its shape.
    /// With each, whether its screen was made again for a new size.
    pub(super) fn groups(&mut self) -> Vec<(&'static str, Group, bool)> {
        let mut all = Vec::new();
        for (dimension, blocks) in &self.blocks {
            let facing: HashMap<[i32; 3], Direction> = blocks.iter().map(|(p, (d, _))| (*p, *d)).collect();
            // Each group once: by the block that is its top left one.
            all.extend(facing.keys().filter_map(|&p| monitor::group_of(&facing, p).filter(|g| g.origin == p)).map(|g| (*dimension, g, false)));
        }
        for (dimension, group, resized) in &mut all {
            *resized = self.screens.get(dimension, *group).1;
        }
        all
    }

    /// A program's call to a monitor: its answer, and whether the screen has a new size.
    pub(super) fn call(&mut self, dimension: &'static str, group: Group, method: &str, args: &[Value]) -> Result<(Vec<Value>, bool), String> {
        let (screen, resized) = self.screens.get(dimension, group);
        match method {
            "setTextScale" => {
                let k = args.first().and_then(Value::as_number).ok_or("bad argument #1 (number expected)")?;
                if !(0.5..=5.0).contains(&k) || (k * 2.0).fract() != 0.0 {
                    return Err("Expected number in range 0.5-5".into());
                }
                screen.set_scale(k);
                Ok((vec![], true))
            }
            "getTextScale" => Ok((vec![Value::Number(screen.text_scale)], resized)),
            _ => Ok((screen.term.call(method, args)?, resized)),
        }
    }

    pub(super) fn forget_old(&mut self, now: u64) {
        for blocks in self.blocks.values_mut() {
            blocks.retain(|_, (_, seen)| now.saturating_sub(*seen) <= FORGET_AFTER_TICKS);
        }
        let blocks = &self.blocks;
        self.screens
            .screens
            .retain(|(dim, origin), _| blocks.get(dim).is_some_and(|b| b.contains_key(origin)));
        for links in self.links.values_mut() {
            links.retain(|_, (_, seen)| now.saturating_sub(*seen) <= FORGET_AFTER_TICKS);
        }
    }
}

/// A monitor block's tick: it's here, facing this way.
pub fn tick_monitor(host: &dyn ServerHost, pos: [i32; 3]) {
    let dimension = host.dimension();
    let Some(level) = host.level(dimension) else { return };
    let front = facing(host, level, pos);
    with(host, |s| {
        let tick = s.tick;
        s.devices.live.lock().unwrap().monitors.blocks.entry(dimension).or_default().insert(pos, (front, tick));
    });
}

/// How far along a monitor from its left edge, and down from its top, a point of the world is, in blocks.
pub(super) fn touched(group: &Group, hit: [f64; 3]) -> [f64; 2] {
    let o = group.origin.map(f64::from);
    let along = match group.front {
        Direction::North => o[0] + 1.0 - hit[0],
        Direction::South => hit[0] - o[0],
        Direction::East => o[2] + 1.0 - hit[2],
        _ => hit[2] - o[2],
    };
    [along, o[1] + 1.0 - hit[1]]
}

/// A player right-clicked a monitor at `hit` (world coordinates): the computers attached to its screen
/// get `monitor_touch` with the character there, unless an add-on shows something else on it.
pub fn touch_monitor(host: &mut dyn ServerHost, player: u128, pos: [i32; 3], hit: [f64; 3]) -> bool {
    let dimension = host.dimension();
    let group = with(&*host, |s| s.devices.live.lock().unwrap().monitors.group(dimension, pos)).flatten();
    if let Some(group) = group
        && crate::computers::addon::all().iter().any(|a| a.touch_monitor(host, player, &group, touched(&group, hit)))
    {
        return true;
    }
    let host = &*host;
    with(host, |s| {
        let mut live = s.devices.live.lock().unwrap();
        let Some(group) = live.monitors.group(dimension, pos) else { return false };
        let (screen, _) = live.monitors.screens.get(dimension, group);
        let [u, v] = touched(&group, hit);
        let (w, h) = screen.term.size();
        let cw = monitor::CELL_W * screen.text_scale;
        let ch = monitor::CELL_H * screen.text_scale;
        let x = (((u - monitor::BORDER) / cw).floor() as i64 + 1).clamp(1, w as i64);
        let y = (((v - monitor::BORDER) / ch).floor() as i64 + 1).clamp(1, h as i64);
        let links = live.monitors.links.get(&(dimension, group.origin)).cloned().unwrap_or_default();
        drop(live);
        for (id, (side, _)) in links {
            if let Some(e) = s.computers.get(&id) {
                e.machine.queue_event("monitor_touch", [Value::str(side), Value::from(x), Value::from(y)]);
            }
        }
        true
    })
    .unwrap_or(false)
}

/// Send each screen to the players within 64 blocks who don't have its latest.
pub(super) fn sync_monitors(host: &mut dyn ServerHost) {
    let players: Vec<_> = host
        .players()
        .server_players()
        .into_iter()
        .filter_map(|p| {
            let at = p.entity().position(&*host)?;
            let level = p.level(&*host)?;
            Some((p, p.uuid(), at, level))
        })
        .collect();
    let turtle_sends = with(&*host, |s| {
        let mut sends = Vec::new();
        for (id, (view, version)) in &s.turtle_views {
            let Some(level) = host.level(&view.dimension) else { continue };
            let o: Vec<f64> = view.pos.iter().map(|c| f64::from(c.0)).collect();
            for (player, uuid, at, plevel) in &players {
                let near = *plevel == level
                    && (at[0] - o[0]).powi(2) + (at[1] - o[1]).powi(2) + (at[2] - o[2]).powi(2) < 64.0 * 64.0;
                if near && s.turtle_sent.get(&(*uuid, *id)) != Some(version) {
                    s.turtle_sent.insert((*uuid, *id), *version);
                    sends.push((*player, view.clone()));
                }
            }
        }
        sends
    });
    for (player, view) in turtle_sends.unwrap_or_default() {
        crate::computers::send_turtle(host, player, &view);
    }
    let sends = with(&*host, |s| {
        let mut sends = Vec::new();
        let mut live = s.devices.live.lock().unwrap();
        let monitors = &mut live.monitors;
        for ((dim, origin), screen) in &monitors.screens.screens {
            let Some(level) = host.level(dim) else { continue };
            let version = screen.version();
            let o = origin.map(f64::from);
            for (player, uuid, at, plevel) in &players {
                let near = *plevel == level
                    && (at[0] - o[0]).powi(2) + (at[1] - o[1]).powi(2) + (at[2] - o[2]).powi(2) < 64.0 * 64.0;
                let key = (*uuid, (*dim, *origin));
                if near && monitors.sent.get(&key) != Some(&version) {
                    monitors.sent.insert(key, version);
                    sends.push((*player, monitor_frame(dim, screen)));
                }
            }
        }
        sends
    });
    for (player, frame) in sends.unwrap_or_default() {
        crate::computers::send_monitor(host, player, &frame);
    }
}

pub(super) fn monitor_frame(dim: &str, screen: &monitor::Screen) -> protocol::MonitorFrame {
    let g = screen.group;
    protocol::MonitorFrame {
        dimension: dim.to_string(),
        origin: g.origin.iter().map(|c| VarInt(*c)).collect(),
        width: VarInt(g.w),
        height: VarInt(g.h),
        front: VarInt(dir_index(g.front) as i32),
        scale_halves: VarInt((screen.text_scale * 2.0).round() as i32),
        frame: frame(0, &screen.term, true),
    }
}
