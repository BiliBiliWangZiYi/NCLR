use super::super::{
    screens::{StaticScreen, screen_slot},
    semantic::Plan,
};
use super::translated::{Label, Selection};
use super::{
    Session,
    wire::{self, Wire},
};
use horizon_protocol::{
    buf::Reader,
    packets::{configuration::CustomPayload, play},
    registry::Builtin,
};
pub use hzr_fabric_runtime::{Draw, Player, Stack};
use hzr_fabric_runtime::{Runtime, Screen, Slot};
use hzr_java_runtime::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

pub const OPEN: &str = "fabric-menu-api-v1:open_screen";
const EXTENDED: &str = "fabric-screen-handler-api-v1:open_screen";
pub fn is_open(channel: &str) -> bool {
    matches!(channel, OPEN | EXTENDED)
}
const REGISTER: &str = "minecraft:register";
const UNREGISTER: &str = "minecraft:unregister";
const CONFIG: &str = super::super::registry::CONFIG_FILE;

pub fn needs_player(channel: &str) -> bool {
    !matches!(channel, REGISTER | UNREGISTER | CONFIG)
}

pub struct Layout {
    owner: Option<usize>,
    pub(super) plan: Option<Plan>,
    pub(super) selection: Option<Selection>,
    pub(super) form: Option<super::form::Form>,
    pub labels: Vec<Label>,
    pub window: i32,
    pub name: String,
    pub panel: StaticScreen,
    /// Mapping in exact addSlot order, including interleaved player slots.
    slots: Vec<usize>,
    inverse: BTreeMap<usize, usize>,
    /// Add to native panel-relative coordinates to reproduce GUI events.
    pub offset: [i32; 2],
    pub draws: Vec<Draw>,
}
impl Layout {
    pub fn internal(&self, wire: usize) -> Option<usize> {
        self.slots.get(wire).copied()
    }
    pub fn wire(&self, internal: usize) -> Option<usize> {
        self.inverse.get(&internal).copied()
    }
    fn translated(
        plan: &Plan,
        window: i32,
        name: String,
        extra: &[u8],
        session: &Session,
    ) -> Result<Self> {
        let panel = plan.menu.panel.clone();
        let form = plan
            .menu
            .form
            .as_ref()
            .map(|spec| super::form::Form::decode(spec, plan, extra, session))
            .transpose()?;
        let selection = if plan.menu.list.is_some() {
            Some(Selection::decode(plan, extra, session)?)
        } else {
            if (form.is_none() && !panel.valid_geometry()) || extra.len() > 1024 * 1024 {
                return Err("invalid translated layout".into());
            }
            None
        };
        let slots = (0..panel.wire_len())
            .map(|wire| screen_slot(panel.slots.len(), wire).ok_or("unknown slot"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let inverse = slots
            .iter()
            .copied()
            .enumerate()
            .map(|(a, b)| (b, a))
            .collect();
        let mut out = Self {
            owner: None,
            plan: Some(plan.clone()),
            selection,
            form,
            labels: vec![],
            window,
            name,
            panel,
            slots,
            inverse,
            offset: [0, 0],
            draws: vec![],
        };
        out.refresh_controls(&session.allowed);
        Ok(out)
    }
    fn new(
        owner: usize,
        window: i32,
        name: String,
        slots: &[Slot],
        screen: Option<Screen>,
    ) -> Result<Self> {
        if !(37..=292).contains(&slots.len()) {
            return Err("menu size".into());
        }
        let mut order = vec![];
        let mut inverse = BTreeMap::new();
        let mut pos = vec![];
        let mut player = [[0, 0]; 36];
        for (wire, s) in slots.iter().enumerate() {
            if s.index < 0 || s.index >= 65536 {
                return Err("invalid slot index".into());
            }
            let id = if let Some(i) = s.inventory {
                *player
                    .get_mut(i)
                    .ok_or("unsupported player equipment layout")? = [s.x, s.y];
                i
            } else {
                let id = 300 + pos.len();
                pos.push([s.x, s.y]);
                id
            };
            if inverse.insert(id, wire).is_some() {
                return Err("ambiguous slot binding".into());
            }
            order.push(id);
        }
        if (0..36).any(|i| !inverse.contains_key(&i)) {
            return Err("incomplete player inventory".into());
        }
        let mut layout = Self {
            owner: Some(owner),
            plan: None,
            selection: None,
            form: None,
            labels: vec![],
            window,
            name,
            slots: order,
            inverse,
            offset: [0, 0],
            draws: vec![],
            panel: StaticScreen {
                size: [0, 0],
                sheet: [0, 0],
                inventory: [0, 0],
                slots: vec![],
                texture: None,
                hide_labels: false,
            },
        };
        if !layout.position(&pos, &player, screen.as_ref()) {
            // Off-screen or overlapping mod coordinates cannot identify a
            // touch target. The order is known, so keep every wire slot and
            // give it a distinct position on the native frame.
            let cols = if pos.len() > 162 { 14 } else { 9 };
            let rows = pos.len().div_ceil(cols);
            layout.panel.slots = (0..pos.len())
                .map(|i| [(8 + i % cols * 18) as u16, (18 + i / cols * 18) as u16])
                .collect();
            layout.panel.inventory = [8, (30 + rows * 18) as u16];
            layout.panel.size = [(14 + cols * 18) as u16, (112 + rows * 18) as u16];
            layout.panel.sheet = layout.panel.size;
            if !layout.panel.valid_geometry() {
                return Err("unsafe layout".into());
            }
        }
        Ok(layout)
    }
    fn position(
        &mut self,
        pos: &[[i32; 2]],
        player: &[[i32; 2]; 36],
        screen: Option<&Screen>,
    ) -> bool {
        let [ix, iy] = player[9];
        if pos
            .iter()
            .chain(player)
            .flatten()
            .any(|n| n.unsigned_abs() > 1024)
        {
            return false;
        }
        for (i, &p) in player.iter().enumerate() {
            let x = ix + i as i32 % 9 * 18;
            let y = iy + if i < 9 { 58 } else { (i as i32 / 9 - 1) * 18 };
            if p != [x, y] {
                return false;
            }
        }
        let (mut x0, mut y0, mut x1, mut y1) = (
            0,
            0,
            screen.map_or(176, |s| s.width),
            screen.map_or(0, |s| s.height),
        );
        for &[x, y] in pos.iter().chain(player) {
            x0 = x0.min(x - 3);
            y0 = y0.min(y - 3);
            x1 = x1.max(x + 19);
            y1 = y1.max(y + 19);
        }
        if let Some(s) = screen {
            for draw in &s.draws {
                let (x, y, w, h) = rect(draw);
                if !allowed(draw) {
                    continue;
                }
                let (x, y) = (x - s.left, y - s.top);
                if x < -80 || y < -80 || x + w > s.width + 80 || y + h > s.height + 80 {
                    continue;
                }
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + w);
                y1 = y1.max(y + h);
            }
        }
        let size = [(x1 - x0) as u16, (y1 - y0) as u16];
        let panel = StaticScreen {
            size,
            sheet: size,
            texture: None,
            hide_labels: false,
            inventory: [(ix - x0) as u16, (iy - y0) as u16],
            slots: pos
                .iter()
                .map(|[x, y]| [(x - x0) as u16, (y - y0) as u16])
                .collect(),
        };
        if !panel.valid_geometry() {
            return false;
        }
        self.panel = panel;
        if let Some(s) = screen {
            self.offset = [s.left + x0, s.top + y0];
            self.refresh(s.clone());
        }
        true
    }
    /// Draw only on a state change. A failed frame invalidates hit targets,
    /// while the validated native slots remain usable.
    fn redraw(&mut self, rt: &mut Runtime) {
        match rt.render_screen(-1, -1) {
            Ok(mut frame) => {
                filter_textures(rt, &mut frame);
                self.refresh(frame);
                rt.discard_outgoing();
            }
            Err(e) => {
                log::warn!("Fabric {} screen refresh failed: {e}", self.name);
                self.draws.clear();
                rt.abort_event();
            }
        }
    }
    fn refresh(&mut self, screen: Screen) {
        self.draws = screen
            .draws
            .into_iter()
            .filter(|d| {
                if !allowed(d) {
                    return false;
                }
                let (x, y, w, h) = rect(d);
                let (x, y) = (x - self.offset[0], y - self.offset[1]);
                x >= 0
                    && y >= 0
                    && x + w <= i32::from(self.panel.size[0])
                    && y + h <= i32::from(self.panel.size[1])
            })
            .collect();
    }
}
fn rect(d: &Draw) -> (i32, i32, i32, i32) {
    match *d {
        Draw::Blit { x, y, w, h, .. } | Draw::Fill { x, y, w, h, .. } => (x, y, w, h),
    }
}
fn allowed(d: &Draw) -> bool {
    let (x, y, w, h) = rect(d);
    if x.unsigned_abs() > 4096
        || y.unsigned_abs() > 4096
        || !(1..=512).contains(&w)
        || !(1..=512).contains(&h)
    {
        return false;
    }
    match d {
        Draw::Fill { .. } => true,
        Draw::Blit {
            id, u, v, tw, th, ..
        } => {
            *u >= 0
                && *v >= 0
                && *tw <= 4096
                && *th <= 4096
                && u.checked_add(w).is_some_and(|a| a <= *tw)
                && v.checked_add(h).is_some_and(|b| b <= *th)
                && id.split_once(':').is_some_and(|(ns, path)| {
                    super::super::registry::valid_part(ns, false)
                        && super::super::registry::valid_part(path, true)
                        && path.starts_with("textures/gui/")
                        && path.ends_with(".png")
                })
        }
    }
}

fn filter_textures(rt: &Runtime, screen: &mut Screen) {
    screen.draws.retain(|d| match d {
        Draw::Blit { id, .. } => id
            .split_once(':')
            .is_some_and(|(ns, _)| ns == "minecraft" || rt.host.owns_namespace(ns)),
        _ => true,
    });
}

fn unique(owners: impl Iterator<Item = usize>) -> Result<usize> {
    let mut owners = owners;
    let owner = owners.next().ok_or("no local registration")?;
    if owners.next().is_some() {
        return Err("ambiguous registration".into());
    }
    Ok(owner)
}
fn error(e: impl std::fmt::Display) -> Error {
    Error::new(e.to_string())
}
pub struct Request<'a> {
    pub name: String,
    pub window: i32,
    pub title: horizon_core::nbt::Tag,
    pub extra: &'a [u8],
}
impl<'a> Request<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        if data.len() > 1024 * 1024 {
            return Err("oversized menu payload".into());
        }
        let mut r = Reader::new(data);
        let name = r.string(256).map_err(error)?;
        if !name.split_once(':').is_some_and(|(ns, path)| {
            super::super::registry::valid_part(ns, false)
                && super::super::registry::valid_part(path, true)
        }) {
            return Err("invalid menu name".into());
        }
        let window = i32::from(r.i8().map_err(error)?);
        if window <= 0 {
            return Err("invalid window".into());
        }
        let title = r
            .nbt_accounted(
                horizon_core::nbt::Limits {
                    max_depth: 24,
                    max_nodes: 4096,
                    max_bytes: 64 * 1024,
                },
                256 * 1024,
            )
            .map_err(error)?;
        use horizon_core::nbt::Tag;
        if !matches!(title, Tag::String(_) | Tag::Compound(_) | Tag::List(_)) {
            return Err("invalid menu title".into());
        }
        let extra = r.rest();
        Ok(Self {
            name,
            window,
            title,
            extra,
        })
    }
}
impl Session {
    pub fn registration(&self) -> Option<CustomPayload> {
        let mut keys = BTreeSet::new();
        if self.plans.values().any(|p| p.menu.extended) {
            keys.insert(OPEN);
            keys.insert(EXTENDED);
        }
        for rt in &self.mods {
            if !rt.host.screens.is_empty() {
                keys.insert(OPEN);
                keys.insert(EXTENDED);
            }
            if rt.host.config.files.keys().any(|s| rt.accepts_config(s)) {
                keys.insert(CONFIG);
            }
            for k in rt
                .host
                .receivers
                .keys()
                .filter(|k| rt.host.incoming.contains_key(*k))
            {
                keys.insert(k.as_str());
            }
        }
        let data = keys.into_iter().collect::<Vec<_>>().join("\0").into_bytes();
        if data.is_empty() || data.len() > 32767 {
            return None;
        }
        Some(CustomPayload {
            channel: REGISTER.into(),
            data,
        })
    }
    pub fn listens(&self, channel: &str) -> bool {
        if self.mods.is_empty() && self.plans.is_empty() {
            return false;
        }
        matches!(channel, OPEN | EXTENDED | REGISTER | UNREGISTER | CONFIG)
            || self
                .mods
                .iter()
                .any(|rt| rt.host.receivers.contains_key(channel))
    }
    pub fn active(&self) -> Option<&Layout> {
        self.active.as_ref()
    }
    pub fn layout(&self, menu: &str) -> Option<&Layout> {
        self.active.as_ref().filter(|l| l.name == menu)
    }
    pub fn needs_snapshot(&self, name: &str) -> bool {
        !self.plans.contains_key(name)
            || self
                .mods
                .iter()
                .any(|rt| rt.host.screens.contains_key(name))
    }
    pub fn update_menu_data(&mut self, window: i32, values: &[i32]) {
        if let Some(layout) = self.active.as_mut().filter(|l| l.window == window) {
            layout.update_data(values)
        }
    }
    /// Nonextended menu packets do not contain a data buffer.
    pub fn stage_standard(&mut self, name: &str, window: i32) -> bool {
        if self.opening || window <= 0 {
            return false;
        }
        let Some(plan) = self
            .plans
            .get(name)
            .filter(|p| !p.menu.extended && p.menu.list.is_none() && p.menu.form.is_none())
        else {
            return false;
        };
        let Ok(layout) = Layout::translated(plan, window, name.to_owned(), &[], self) else {
            return false;
        };
        self.close();
        self.active = Some(layout);
        self.opening = true;
        true
    }
    pub fn close(&mut self) {
        if self.opening {
            return;
        }
        if let Some(owner) = self.active.take().and_then(|l| l.owner) {
            let _ = self.mods[owner].close_menu();
        }
    }
    pub fn finish_open(&mut self, shown: bool) {
        self.opening = false;
        if !shown {
            self.close();
        }
    }
    pub fn stage_open(
        &mut self,
        request: Request<'_>,
        title: &str,
        player: &Player,
        ids: &Builtin,
    ) -> Result<play::OpenScreen> {
        self.finish_open(false);
        let Request {
            name,
            window,
            title: tag,
            extra,
        } = request;
        let index = ids
            .get("minecraft:menu")
            .and_then(|i| i.id(&name))
            .ok_or("unknown menu id")?;
        let fallback = self.plans.get(&name).filter(|p| p.menu.extended);
        if !self.needs_snapshot(&name) {
            let plan = fallback.ok_or("menu does not accept extended payload")?;
            self.active = Some(Layout::translated(plan, window, name, extra, self)?);
            self.opening = true;
            return Ok(play::OpenScreen {
                container: window,
                menu: index,
                title: tag,
            });
        }
        let owner = unique(
            self.mods
                .iter()
                .enumerate()
                .filter_map(|(i, rt)| rt.host.screens.contains_key(&name).then_some(i)),
        )?;
        let wire = Wire {
            ids,
            codecs: &self.codecs,
            depth: 0,
            blocks: Some(&self.blocks),
        };
        let rt = &mut self.mods[owner];
        let result = (|| -> Result<Layout> {
            let base = rt.open_menu(&name, window, extra, player, &wire)?;
            let screen = match rt
                .start_screen(&name, title, 320, 240)
                .and_then(|()| rt.render_screen(-1, -1))
            {
                Ok(mut s) => {
                    filter_textures(rt, &mut s);
                    Some(s)
                }
                Err(e) => {
                    log::warn!("Fabric {name} using native menu frame: {e}");
                    rt.abort_event();
                    None
                }
            };
            let slots = if screen.is_some() {
                rt.menu_slots()?
            } else {
                base
            };
            Layout::new(owner, window, name.clone(), &slots, screen)
        })();
        rt.discard_outgoing();
        match result {
            Ok(layout) => {
                self.active = Some(layout);
                self.opening = true;
            }
            Err(e) => {
                let _ = rt.close_menu();
                let Some(plan) = fallback else { return Err(e) };
                self.active = Some(Layout::translated(plan, window, name, extra, self)?);
                self.opening = true;
            }
        }
        Ok(play::OpenScreen {
            container: window,
            menu: index,
            title: tag,
        })
    }
    pub fn snapshot(&self, ids: &Builtin, s: &horizon_protocol::item::Stack) -> Result<Stack> {
        wire::snapshot(ids, s)
    }
    pub fn receive(
        &mut self,
        channel: &str,
        data: &[u8],
        player: &Player,
        ids: &Builtin,
    ) -> Result<Vec<CustomPayload>> {
        if matches!(channel, REGISTER | UNREGISTER) {
            for s in data.split(|b| *b == 0).take(2048) {
                let Ok(id) = std::str::from_utf8(s) else {
                    continue;
                };
                if channel == UNREGISTER {
                    self.allowed.remove(id);
                } else if self.allowed.len() < 2048
                    && (self.mods.iter().any(|rt| rt.host.outgoing.contains_key(id))
                        || self.plans.values().any(|p| {
                            p.menu.list.as_ref().is_some_and(|l| l.channel == id)
                                || p.menu.form.as_ref().is_some_and(|f| f.channel == id)
                        }))
                {
                    self.allowed.insert(id.to_owned());
                }
            }
            if let Some(layout) = self.active.as_mut() {
                layout.refresh_controls(&self.allowed);
            }
            return Ok(vec![]);
        }
        if channel == CONFIG {
            let file = super::super::registry::Handshake::config(data).map_err(error)?;
            let owner = unique(
                self.mods
                    .iter()
                    .enumerate()
                    .filter_map(|(i, rt)| rt.accepts_config(&file.0).then_some(i)),
            )?;
            let mut candidate = self.mods[owner].clone();
            candidate.configure(&[file], true)?;
            candidate.discard_outgoing();
            self.mods[owner] = candidate;
            return Ok(vec![]);
        }
        let owner = unique(
            self.mods
                .iter()
                .enumerate()
                .filter_map(|(i, rt)| rt.host.receivers.contains_key(channel).then_some(i)),
        )?;
        let wire = Wire {
            ids,
            codecs: &self.codecs,
            depth: 0,
            blocks: Some(&self.blocks),
        };
        let rt = &mut self.mods[owner];
        let (_, packets) = action(rt, &wire, &self.allowed, |rt| {
            rt.receive(channel, data, player, &wire)
        })?;
        if let Some(panel) = self
            .active
            .as_mut()
            .filter(|panel| panel.owner == Some(owner) && !panel.draws.is_empty())
        {
            panel.redraw(rt);
        }
        Ok(packets)
    }
    pub fn click(
        &mut self,
        window: i32,
        at: [f32; 2],
        right: bool,
        ids: &Builtin,
    ) -> Result<(bool, Vec<CustomPayload>)> {
        let Some(panel) = self
            .active
            .as_mut()
            .filter(|l| l.window == window && !self.opening && !l.draws.is_empty())
        else {
            return Ok((false, vec![]));
        };
        if at
            .iter()
            .zip(panel.panel.size)
            .any(|(&v, n)| !v.is_finite() || v < 0. || v >= f32::from(n))
        {
            return Ok((false, vec![]));
        }
        if let Some(form) = panel.form.as_mut() {
            let packet = form.press(
                at[0] as i32,
                at[1] as i32,
                right,
                self.allowed.contains(&form.channel),
            );
            panel.refresh_controls(&self.allowed);
            return Ok((true, packet.into_iter().collect()));
        }
        if let Some(list) = panel.selection.as_mut() {
            let packet = list.press(
                at[0] as i32,
                at[1] as i32,
                right,
                self.allowed.contains(list.channel()),
            );
            panel.refresh_controls(&self.allowed);
            return Ok((true, packet.into_iter().collect()));
        }
        let Some(owner) = panel.owner else {
            return Ok((false, vec![]));
        };
        let rt = &mut self.mods[owner];
        let (x, y) = (
            f64::from(at[0]) + f64::from(panel.offset[0]),
            f64::from(at[1]) + f64::from(panel.offset[1]),
        );
        let wire = Wire {
            ids,
            codecs: &self.codecs,
            depth: 0,
            blocks: Some(&self.blocks),
        };
        let result = action(rt, &wire, &self.allowed, |rt| {
            rt.screen_click(x, y, i32::from(right))
        })?;
        panel.redraw(rt);
        Ok(result)
    }
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.mods
            .iter()
            .flat_map(|rt| rt.host.game.keys.keys().map(String::as_str))
    }
    pub fn key(
        &mut self,
        name: &str,
        player: &Player,
        ids: &Builtin,
    ) -> Result<Vec<CustomPayload>> {
        let owner = unique(
            self.mods
                .iter()
                .enumerate()
                .filter_map(|(i, rt)| rt.host.game.keys.contains_key(name).then_some(i)),
        )?;
        let wire = Wire {
            ids,
            codecs: &self.codecs,
            depth: 0,
            blocks: Some(&self.blocks),
        };
        let rt = &mut self.mods[owner];
        action(rt, &wire, &self.allowed, |rt| rt.key(name, player, &wire))
            .map(|(_, packets)| packets)
    }
}
/// Only an explicit input edge may send, and only on a channel that was
/// registered locally and advertised by this server.
fn action<T>(
    rt: &mut Runtime,
    wire: &Wire<'_>,
    allowed: &BTreeSet<String>,
    run: impl FnOnce(&mut Runtime) -> Result<T>,
) -> Result<(T, Vec<CustomPayload>)> {
    rt.discard_outgoing();
    let result = (|| {
        let handled = run(rt)?;
        let mut packets = Vec::new();
        for (channel, data) in rt.take_outgoing(wire)? {
            if !allowed.contains(&channel) || !rt.host.owns_id(&channel) {
                return Err(error(format!("unadvertised channel {channel}")));
            }
            packets.push(CustomPayload { channel, data });
        }
        Ok((handled, packets))
    })();
    if result.is_err() {
        rt.abort_event();
    }
    result
}

// This wire generation uses keyboard HID usages, independent of the
// windowing system's native scan codes.
fn usage(input: &str) -> Option<i32> {
    let key = input.strip_prefix("key.keyboard.")?;
    Some(match key.as_bytes() {
        [c @ b'a'..=b'z'] => i32::from(*c - b'a') + 4,
        [c @ b'1'..=b'9'] => i32::from(*c - b'1') + 30,
        b"0" => 39,
        b"enter" => 40,
        b"escape" => 41,
        b"backspace" => 42,
        b"tab" => 43,
        b"space" => 44,
        b"minus" => 45,
        b"equal" => 46,
        b"left.bracket" => 47,
        b"right.bracket" => 48,
        b"backslash" => 49,
        b"semicolon" => 51,
        b"apostrophe" => 52,
        b"grave.accent" => 53,
        b"comma" => 54,
        b"period" => 55,
        b"slash" => 56,
        b"right" => 79,
        b"left" => 80,
        b"down" => 81,
        b"up" => 82,
        _ => {
            key.strip_prefix('f')?
                .parse::<i32>()
                .ok()
                .filter(|n| (1..=12).contains(n))?
                + 57
        }
    })
}
impl Session {
    pub fn key_for(&self, input: &str) -> Option<&str> {
        let code = usage(input)?;
        self.mods.iter().find_map(|rt| rt.bound_key(code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_core::nbt::Tag;
    use horizon_protocol::buf::Writer;

    fn slots() -> Vec<Slot> {
        let mut v: Vec<_> = (0usize..36)
            .rev()
            .map(|i| Slot {
                inventory: Some(i),
                index: i as i32,
                x: 8 + (i % 9) as i32 * 18,
                y: 64 + if i < 9 { 58 } else { (i / 9 - 1) as i32 * 18 },
            })
            .collect();
        for (wire, index, x) in [(0, 3, -8), (17, 0, 10), (38, 1, 28)] {
            v.insert(
                wire,
                Slot {
                    inventory: None,
                    index,
                    x,
                    y: 17,
                },
            );
        }
        v
    }

    fn layout(slots: &[Slot]) -> Result<Layout> {
        Layout::new(0, 2, "example:desk".into(), slots, None)
    }

    #[test]
    fn interleaved_slots_round_trip_by_wire_and_player_index() {
        let list = slots();
        let panel = layout(&list).unwrap();
        assert!(panel.panel.valid_geometry());
        assert_eq!(panel.panel.slots, [[3, 17], [21, 17], [39, 17]]);
        assert_eq!(panel.panel.inventory, [19, 64]);
        assert_eq!(panel.internal(0), Some(300));
        assert_eq!(panel.internal(1), Some(35));
        assert_eq!(panel.internal(17), Some(301));
        assert_eq!(panel.internal(38), Some(302));
        for i in 0..list.len() {
            assert_eq!(panel.internal(i).and_then(|x| panel.wire(x)), Some(i));
        }
        assert_eq!(panel.internal(list.len()), None);
        assert_eq!(panel.wire(303), None);
        assert_eq!(panel.wire(36), None);
        assert_eq!(panel.wire(usize::MAX), None);
    }

    #[test]
    fn unsafe_coordinates_fall_back_without_reordering() {
        let mut list = slots();
        let original = layout(&list).unwrap();
        for x in [10, i32::MIN, i32::MAX] {
            list[0].x = x;
            let panel = layout(&list).unwrap();
            assert_eq!(panel.slots, original.slots);
            assert!(panel.panel.valid_geometry());
            assert_eq!(panel.panel.slots[0], [8, 18]);
            assert!(panel.draws.is_empty());
        }
        let mut largest = slots();
        largest.resize(292, largest[0].clone());
        assert_eq!(layout(&largest).unwrap().panel.slots.len(), 256);
        largest.push(largest[0].clone());
        assert!(layout(&largest).is_err());
    }

    #[test]
    fn inconsistent_slot_bindings_fail_closed() {
        let list = slots();
        for i in [-1, 65536] {
            let mut bad = list.clone();
            bad[0].index = i;
            assert!(layout(&bad).is_err());
        }
        for i in [None, Some(34), Some(36)] {
            let mut bad = list.clone();
            bad[1].inventory = i;
            assert!(layout(&bad).is_err());
        }
        assert!(layout(&list[1..37]).is_err());
    }

    #[test]
    fn open_screen_rejects_bad_envelope_and_preserves_codec_bytes() {
        let encode = |name: &str, window: i8, title: Tag| {
            let mut w = Writer::new();
            w.string(name);
            w.i8(window);
            w.nbt(&title);
            w.data
        };
        let title = Tag::String("Desk".into());
        let mut ok = encode("test:drawer", 1, title.clone());
        for n in 0..ok.len() {
            assert!(Request::parse(&ok[..n]).is_err());
        }
        ok.extend([0, 1, 2, 255]);
        let request = Request::parse(&ok).unwrap();
        assert_eq!(request.window, 1);
        assert_eq!(request.title, title);
        assert_eq!(request.extra, [0, 1, 2, 255]);
        for bad in [
            encode("test:drawer", 0, title.clone()),
            encode("test:drawer", -1, title.clone()),
            encode("test:drawer", 1, Tag::Int(2)),
            encode("test:../foreign", 1, title.clone()),
            encode("bad name", 1, title),
            vec![0; 1024 * 1024 + 1],
        ] {
            assert!(Request::parse(&bad).is_err());
        }
    }
}
