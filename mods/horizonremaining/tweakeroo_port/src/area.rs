//! `RenderTweaks`' area selector (`tweakAreaSelector`): two corners picked with attack and use,
//! added to or removed from the selective-blocks lists, drawn as a box.

use std::sync::Mutex;

use mod_api::{ClientHost, CrosshairTarget, WorldDepth, WorldDrawContext, WorldLine, WorldQuad};

use crate::flags;
use crate::options::tw;

#[derive(Default)]
struct Selection {
    pos1: Option<[i32; 3]>,
    pos2: Option<[i32; 3]>,
    looking: Option<[i32; 3]>,
}

static SELECTION: Mutex<Selection> = Mutex::new(Selection { pos1: None, pos2: None, looking: None });

const POS1: u32 = 0xFFFF_1010;
const POS2: u32 = 0xFF10_10FF;
const OVERLAPPING: u32 = 0xFFFF_10FF;
const SIDES: u32 = 0x30FF_FFFF;
const AXES: [u32; 3] = [0xFFFF_4040, 0xFF40_FF40, 0xFF40_40FF];
const LOOKING: u32 = 0x99FF_FFFF;
const WHITELIST: u32 = 0x3F19_B219;
const BLACKLIST: u32 = 0x3FB2_1919;

fn selection() -> std::sync::MutexGuard<'static, Selection> {
    SELECTION.lock().unwrap_or_else(|e| e.into_inner())
}

/// `updateLookingAt` and `select`, each client tick.
pub fn tick(host: &dyn ClientHost, offset_held: bool) {
    if !flags::tweak(tw::AREA_SELECTOR) {
        selection().looking = None;
        return;
    }
    let looking = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, hit, .. }) => {
            let step = if offset_held { hit.face } else { [0; 3] };
            Some([pos.x + step[0], pos.y + step[1], pos.z + step[2]])
        }
        _ => None,
    };
    let mut s = selection();
    s.looking = looking;
    let Some(at) = looking.filter(|_| host.current_screen().is_none()) else { return };
    let down = |key: &str| matches!(host.mapping(key), Ok(Some(m)) if m.down);
    if down("key.attack") {
        s.pos1 = Some(at);
    }
    if down("key.use") {
        s.pos2 = Some(at);
    }
}

/// `addSelectionToList` (`add`) and `removeSelectionFromList`.
pub fn change_list(host: &dyn ClientHost, add: bool) {
    let (pos1, pos2) = {
        let s = selection();
        (s.pos1, s.pos2)
    };
    let (Some(a), Some(b)) = (pos1, pos2) else {
        flags::message("Please set an area first".into());
        return;
    };
    let white = match flags::string("selectiveBlocksListType").to_lowercase().as_str() {
        "whitelist" => true,
        "blacklist" => false,
        _ => {
            flags::message("No list selected".into());
            return;
        }
    };
    let level = host.client_session().client_level();
    let all = flags::bool("areaSelectionUseAll");
    let (low, high) = ([0, 1, 2].map(|k| a[k].min(b[k])), [0, 1, 2].map(|k| a[k].max(b[k])));
    let cells = (low[2]..=high[2]).flat_map(move |z| (low[1]..=high[1]).flat_map(move |y| (low[0]..=high[0]).map(move |x| [x, y, z])));
    let air = |pos: &[i32; 3]| {
        // The client's level holds air where a block is hidden.
        crate::selective::hides(*pos)
            || level
                .as_ref()
                .and_then(|l| l.block_state(host, *pos))
                .and_then(|s| host.block_state_string(s))
                .is_none_or(|s| matches!(s.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"))
    };
    let picked: Vec<[i32; 3]> = cells.filter(|p| !add || all || !air(p)).collect();
    let count = crate::selective::change(white, add, picked.into_iter());
    flags::message(format!("{} {count} blocks", if add { "Added" } else { "Removed" }));
}

/// The twelve edges of the box from `low` to `high`, coloured by their axis or all one.
fn edges(out: &mut Vec<WorldLine>, low: [f64; 3], high: [f64; 3], colors: [u32; 3], width: f32) {
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for (a, b) in [(low[u], low[v]), (high[u], low[v]), (low[u], high[v]), (high[u], high[v])] {
            let mut from = [0.0; 3];
            (from[axis], from[u], from[v]) = (low[axis], a, b);
            let mut to = from;
            to[axis] = high[axis];
            out.push(WorldLine::new(from, to, colors[axis], width, WorldDepth::Tested));
        }
    }
}

fn block(out: &mut Vec<WorldLine>, pos: [i32; 3], color: u32) {
    let low = pos.map(|v| f64::from(v) - 0.001);
    let high = pos.map(|v| f64::from(v) + 1.001);
    edges(out, low, high, [color; 3], 2.0);
}

pub fn draw(draw: &mut dyn WorldDrawContext) {
    let selector = flags::tweak(tw::AREA_SELECTOR);
    let lists = flags::tweak(tw::SELECTIVE_BLOCKS_RENDER_OUTLINE);
    if !selector && !lists {
        return;
    }
    let mut lines = Vec::new();
    let mut quads = Vec::new();
    if lists {
        crate::selective::lists(|white, black| {
            black.positions().for_each(|p| block(&mut lines, p, BLACKLIST));
            white.positions().for_each(|p| block(&mut lines, p, WHITELIST));
        });
    }
    if selector {
        let s = selection();
        if let Some(at) = s.looking {
            block(&mut lines, at, LOOKING);
        }
        match (s.pos1, s.pos2) {
            (Some(a), Some(b)) if a != b => {
                let low = [0, 1, 2].map(|k| f64::from(a[k].min(b[k])) - 0.001);
                let high = [0, 1, 2].map(|k| f64::from(a[k].max(b[k])) + 1.001);
                edges(&mut lines, low, high, AXES, 1.5);
                for axis in 0..3 {
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    for side in [low[axis], high[axis]] {
                        let corner = |x: f64, y: f64| {
                            let mut p = [0.0; 3];
                            (p[axis], p[u], p[v]) = (side, x, y);
                            p
                        };
                        let corners =
                            [corner(low[u], low[v]), corner(high[u], low[v]), corner(high[u], high[v]), corner(low[u], high[v])];
                        quads.push(WorldQuad::new(corners, SIDES, WorldDepth::Tested));
                    }
                }
                block(&mut lines, a, POS1);
                block(&mut lines, b, POS2);
            }
            (Some(a), Some(_)) => block(&mut lines, a, OVERLAPPING),
            (Some(a), None) => block(&mut lines, a, POS1),
            (None, Some(b)) => block(&mut lines, b, POS2),
            (None, None) => {}
        }
    }
    if !quads.is_empty() {
        let _ = draw.quads(&quads);
    }
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
}
