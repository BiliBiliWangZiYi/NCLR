//! `render/AreaRenderer.kt`: the boxes, the automation overlay and its panel. What it shows is
//! taken from the game at the end of each tick.
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use mod_api::{DrawContext, GuiDraw, Text, WorldDrawContext};

use crate::approach::Approach;
use crate::area::{self, Area};
use crate::auto_pilot::{self, Phase, View};
use crate::malilib::overlay::Overlay;
use crate::mc::{self, *};
use crate::options::*;
use crate::{auto_miner, flow, inventory, player_mover};

const MAX_RENDER_DISTANCE_SQR: f64 = 64.0 * 64.0;
const BOX_RENDER_INSET: f64 = 0.03;

type Color = [f32; 4];

const BREAKING: Color = [1.0, 0.25, 0.2, 1.0];
const PATH_TARGET: Color = [1.0, 0.85, 0.1, 1.0];
const CLEARING: Color = [1.0, 0.55, 0.1, 1.0];
const WALK_RELOCATE: Color = [0.2, 0.85, 1.0, 0.9];
const WALK_COLLECT: Color = [0.3, 1.0, 0.45, 0.9];
const STAND: Color = [0.55, 0.75, 1.0, 1.0];
const QUEUE: Color = [1.0, 1.0, 1.0, 0.5];
const STEP_UP: Color = [1.0, 0.8, 0.25, 1.0];
const STEP_DOWN: Color = [0.45, 0.65, 1.0, 1.0];
const PISTON: Color = [1.0, 0.62, 0.3, 1.0];
const TORCH: Color = [1.0, 0.35, 0.35, 1.0];
const SUPPORT: Color = [0.5, 1.0, 0.55, 1.0];

fn alpha([r, g, b, _]: Color, a: f32) -> Color {
    [r, g, b, a]
}
fn argb([r, g, b, a]: Color) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u32;
    byte(a) << 24 | byte(r) << 16 | byte(g) << 8 | byte(b)
}
fn hue(t: f32, a: f32) -> Color {
    let h = t * 6.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let [r, g, b] = [[1.0, x, 0.0], [x, 1.0, 0.0], [0.0, 1.0, x], [0.0, x, 1.0], [x, 0.0, 1.0], [1.0, 0.0, x]][h as usize % 6];
    [r, g, b, a]
}

/// How an item on the ground is marked.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Unwanted,
    AtRisk,
    Later,
    Wanted,
}

struct Pilot {
    view: View,
    player: Player,
    targets: Vec<Pos>,
    approaches: Vec<Rc<Approach>>,
    queued: Vec<Pos>,
    pending: usize,
    items: Vec<(Item, Mark)>,
    item: Option<V3>,
    walk: Option<V3>,
    route: Vec<Pos>,
    durability: Option<i32>,
}

#[derive(Default)]
struct Scene {
    eye: Option<V3>,
    pilot: Option<Pilot>,
}

thread_local!(static SCENE: RefCell<Scene> = RefCell::default());

pub fn clear() {
    SCENE.take();
}

/// Takes what the next frames show.
pub fn capture() {
    let Some(player) = mc::player() else { return clear() };
    let pilot = auto_pilot::view().map(|view| {
        let flows = flow::active();
        let targets: Vec<Pos> = flows.iter().map(|f| f.target).collect();
        let shown: HashSet<Pos> = targets.iter().copied().chain(view.relocate).collect();
        let pending = auto_miner::pending();
        let wanted = auto_pilot::wanted_items();
        let (low, high) = player.bounds;
        let near = (low.map(|v| v - 12.0), high.map(|v| v + 12.0));
        let all = mc::items();
        let item = view.item.and_then(|id| all.iter().find(|i| i.id == id)).map(|i| i.pos);
        let items = all
            .into_iter()
            .filter(|i| intersects((sub(i.pos, [0.125, 0.0, 0.125]), add(i.pos, [0.125, 0.25, 0.125])), near))
            .take(32)
            .map(|i| {
                let mark = if !wanted.contains(&i.item) {
                    Mark::Unwanted
                } else if auto_pilot::item_at_risk(i.id) {
                    Mark::AtRisk
                } else if auto_pilot::item_deferred(i.id) || !auto_pilot::item_accessible(&player, &i) {
                    Mark::Later
                } else {
                    Mark::Wanted
                };
                (i, mark)
            })
            .collect();
        Pilot {
            approaches: flows.iter().filter_map(|f| f.approach.borrow().clone()).collect(),
            queued: pending.iter().take(6).copied().filter(|p| !shown.contains(p)).collect(),
            pending: pending.len(),
            targets,
            items,
            item,
            walk: player_mover::target(),
            route: player_mover::path(),
            durability: inventory::active_pickaxe_durability(),
            player,
            view,
        }
    });
    SCENE.set(Scene { eye: Some(player.eye), pilot });
}

/// `onRenderWorldLast`.
pub fn world(out: &mut dyn WorldDrawContext) {
    SCENE.with_borrow(|scene| {
        let Some(eye) = scene.eye else { return };
        let near = |a: &Area| a.distance_sqr(eye) <= MAX_RENDER_DISTANCE_SQR;
        let mut o = Overlay::default();
        if AREA_ENABLED.get() {
            for a in area::configured().iter().filter(|a| near(a)) {
                outline(&mut o, a, AREA_COLOR.argb());
            }
        }
        if let Some(p) = &scene.pilot {
            o.through_walls = true;
            automation(&mut o, p);
        }
        if SHOW_BOX.get()
            && let Some(a) = auto_miner::preview_area().filter(near)
        {
            let fill = BOX_FILL_COLOR.argb();
            if fill >> 24 > 0 {
                let (low, high) = inset(&a);
                o.through_walls = false;
                o.box_sides(low, high, fill);
            }
            outline(&mut o, &a, BOX_COLOR.argb());
        }
        if !o.is_empty() {
            o.draw(out);
        }
    });
}

fn inset(a: &Area) -> (V3, V3) {
    (a.min.map(|v| f64::from(v) + BOX_RENDER_INSET), a.max.map(|v| f64::from(v) + 1.0 - BOX_RENDER_INSET))
}

fn outline(o: &mut Overlay, a: &Area, color: u32) {
    let (low, high) = inset(a);
    o.through_walls = !AREA_HIDE.get();
    o.box_edges(low, high, color, AREA_LINE_WIDTH.float());
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn length(v: V3) -> f64 {
    dist_sqr(v, [0.0; 3]).sqrt()
}

/// Two crossed strips from `from` to `to`.
fn beam(o: &mut Overlay, from: V3, to: V3, color: Color, thickness: f32) {
    let along = sub(to, from);
    let len = length(along);
    if len * len < 1.0e-8 {
        return;
    }
    let along = scale(along, 1.0 / len);
    let mut side = cross(along, [0.0, 1.0, 0.0]);
    if length(side).powi(2) < 1.0e-6 {
        side = [1.0, 0.0, 0.0];
    }
    let to_width = |v: V3| scale(v, f64::from(thickness) / length(v));
    let side = to_width(side);
    for s in [side, to_width(cross(along, side))] {
        o.quad([sub(from, s), add(from, s), add(to, s), sub(to, s)], argb(color));
    }
}

fn beam_box(o: &mut Overlay, low: V3, high: V3, color: Color, thickness: f32) {
    let corner = |i: usize| std::array::from_fn(|axis| if i >> axis & 1 == 0 { low[axis] } else { high[axis] });
    for bit in [1, 2, 4] {
        for i in (0..8).filter(|i| i & bit == 0) {
            beam(o, corner(i), corner(i | bit), color, thickness);
        }
    }
}

fn block_outline(o: &mut Overlay, p: Pos, color: Color, thickness: f32) {
    let (low, high) = block_box(p);
    beam_box(o, low.map(|v| v - 0.005), high.map(|v| v + 0.005), color, thickness);
}

fn block_fill(o: &mut Overlay, p: Pos, color: Color, a: f32) {
    let (low, high) = block_box(p);
    o.box_sides(low.map(|v| v - 0.002), high.map(|v| v + 0.002), argb(alpha(color, a)));
}

fn circle(o: &mut Overlay, middle: V3, radius: f64, segments: i32, color: Color, thickness: f32) {
    let point = |i: i32| {
        let (sin, cos) = (f64::from(i) / f64::from(segments) * std::f64::consts::TAU).sin_cos();
        add(middle, [radius * cos, 0.0, radius * sin])
    };
    for i in 0..segments {
        beam(o, point(i), point(i + 1), color, thickness);
    }
}

fn chevron(o: &mut Overlay, base: V3, now: u64, color: Color, thickness: f32) {
    let bob = 0.22 * ((now % 900) as f64 / 900.0 * std::f64::consts::TAU).sin();
    let tip = add(base, [0.0, bob, 0.0]);
    for [x, z] in [[-0.28, 0.0], [0.28, 0.0], [0.0, -0.28], [0.0, 0.28]] {
        beam(o, add(tip, [x, 0.42, z]), tip, color, thickness);
    }
}

fn automation(o: &mut Overlay, s: &Pilot) {
    let thick = OVERLAY_WIDTH.float() * 0.004;
    let thin = thick * 0.55;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let part = |ms: u64| (now % ms) as f32 / ms as f32;
    let pulse = 0.18 + 0.14 * (part(1200) * std::f32::consts::TAU).sin();
    let feet = s.player.pos;
    let body = add(feet, [0.0, 0.9, 0.0]);
    for (i, p) in s.targets.iter().enumerate() {
        block_fill(o, *p, BREAKING, pulse);
        block_outline(o, *p, BREAKING, thick);
        beam(o, body, center(*p), alpha(BREAKING, 0.5), thin);
        if i < 8 {
            let fraction = (f64::from(part(1100)) + i as f64 * 0.13) % 1.0;
            let ring = add(p.map(f64::from), [0.5, 0.04, 0.5]);
            circle(o, ring, 0.2 + fraction * 1.1, 14, alpha(BREAKING, ((1.0 - fraction) * 0.85) as f32), thin);
        }
        if let Some(next) = s.targets.get(i + 1).filter(|_| i < 11) {
            beam(o, center(*p), center(*next), alpha(BREAKING, 0.3), thin * 0.7);
        }
    }
    for a in &s.approaches {
        block_outline(o, a.piston, PISTON, thin);
        block_outline(o, a.torch, TORCH, thin);
        if let Some(p) = a.support {
            block_outline(o, p, SUPPORT, thin);
        }
    }
    if let Some(p) = s.view.relocate {
        let top = |y: f64| add(p.map(f64::from), [0.5, y, 0.5]);
        block_fill(o, p, PATH_TARGET, 0.20);
        block_outline(o, p, PATH_TARGET, thick);
        beam(o, top(1.1), top(4.2), alpha(PATH_TARGET, 0.8), thick);
    }
    if let Some(p) = s.view.sidestep {
        block_fill(o, p, STAND, 0.18);
        block_outline(o, p, STAND, thick);
    }
    for p in &s.view.clearing {
        block_fill(o, *p, CLEARING, 0.20);
        block_outline(o, *p, CLEARING, thick);
    }
    for (i, p) in s.queued.iter().enumerate() {
        block_outline(o, *p, alpha(QUEUE, 0.75 - i as f32 * 0.08), thin);
        if i < 4 {
            beam(o, body, center(*p), alpha(QUEUE, 0.25), thin * 0.6);
        }
    }
    for (item, mark) in &s.items {
        let color = match mark {
            Mark::Unwanted => [0.62, 0.62, 0.68, 0.45],
            Mark::AtRisk if now % 500 < 250 => [1.0, 0.2, 0.15, 1.0],
            Mark::AtRisk => [1.0, 0.55, 0.2, 0.9],
            Mark::Later => [1.0, 0.65, 0.2, 0.8],
            Mark::Wanted => [0.3, 1.0, 0.45, 0.95],
        };
        let (height, width) = if *mark == Mark::Unwanted { (0.45, thin * 0.6) } else { (0.9, thin) };
        let p = item.pos;
        beam(o, add(p, [0.0, 0.3, 0.0]), add(p, [0.0, 0.3 + height, 0.0]), color, width);
        beam_box(o, add(p, [-0.14, 0.0, -0.14]), add(p, [0.14, 0.28, 0.14]), color, thin * 0.7);
    }
    let rainbow = hue(part(3000), 1.0);
    if let Some(p) = s.item {
        beam(o, body, add(p, [0.0, 0.2, 0.0]), WALK_COLLECT, thick);
        chevron(o, add(p, [0.0, 1.3, 0.0]), now, rainbow, thick);
    }
    if let Some(p) = s.view.relocate {
        chevron(o, add(p.map(f64::from), [0.5, 2.0, 0.5]), now, rainbow, thick);
    }
    circle(o, add(feet, [0.0, 0.05, 0.0]), f64::from(MAX_RANGE.float()), 40, hue(part(6000), 0.5), thin);
    let [vx, _, vz] = s.player.velocity;
    let speed = (vx * vx + vz * vz).sqrt();
    if speed > 0.03 {
        for i in 0..6 {
            let from = 0.6 + f64::from(i) * 0.55;
            let at = |d: f64| add(feet, [vx / speed * d, 0.12, vz / speed * d]);
            beam(o, at(from), at(from + 0.32), [0.3, 1.0, 0.9, 0.9 - i as f32 * 0.12], thin);
        }
    }
    if let Some(a) = auto_miner::preview_area() {
        let color = hue((part(6000) + 0.5) % 1.0, 0.95);
        let (low, high) = (a.min.map(f64::from), a.max.map(|v| f64::from(v) + 1.0));
        for i in 0..8usize {
            let corner: V3 = std::array::from_fn(|axis| if i >> axis & 1 == 0 { low[axis] } else { high[axis] });
            for axis in 0..3 {
                let mut to = corner;
                to[axis] += if i >> axis & 1 == 0 { 0.7 } else { -0.7 };
                beam(o, corner, to, color, thick);
            }
        }
    }
    if let Some(to) = s.walk {
        walk(o, s, to, now, thin);
    }
}

/// The way being walked, tile by tile.
fn walk(o: &mut Overlay, s: &Pilot, to: V3, now: u64, thin: f32) {
    let color = if s.view.sidestep.is_some() {
        STAND
    } else if matches!(s.view.phase, Phase::Collecting | Phase::Mining) || s.item.is_some() {
        WALK_COLLECT
    } else {
        WALK_RELOCATE
    };
    let feet = s.player.pos;
    beam(o, add(feet, [0.0, 0.9, 0.0]), add(to, [0.0, 0.3, 0.0]), color, thin);
    let time = (now % 900) as f64 / 900.0;
    let mut previous = add(feet, [0.0, 0.15, 0.0]);
    let mut previous_y = feet[1];
    for (i, p) in s.route.iter().take(32).enumerate() {
        let at = p.map(f64::from);
        let next = add(at, [0.5, 0.15, 0.5]);
        let base = if at[1] > previous_y + 0.5 {
            STEP_UP
        } else if at[1] < previous_y - 0.5 {
            STEP_DOWN
        } else {
            color
        };
        let marching = ((i as f64 * 0.45 - time * std::f64::consts::TAU).sin() as f32 + 1.0) / 2.0;
        beam(o, previous, next, alpha(base, 0.55 + 0.45 * marching), thin);
        let tile = if i == 0 { 0.65 } else { 0.45 - i as f32 * 0.010 };
        let tile = tile.max(0.18) * (0.8 + 0.2 * marching);
        let corners = |y: f64| [[0.08, 0.08], [0.92, 0.08], [0.92, 0.92], [0.08, 0.92]].map(|[x, z]| add(at, [x, y, z]));
        o.quad(corners(0.03), argb(alpha(base, tile)));
        let edge = corners(0.035);
        for n in 0..4 {
            beam(o, edge[n], edge[(n + 1) % 4], alpha(base, tile + 0.25), thin * 0.5);
        }
        let step = sub(next, previous);
        let flat = (step[0] * step[0] + step[2] * step[2]).sqrt();
        if i % 2 == 0 && flat * flat > 1.0e-4 {
            let (x, z) = (step[0] / flat, step[2] / flat);
            let mid = add(add(previous, scale(step, 0.55)), [0.0, 0.04, 0.0]);
            for side in [0.20, -0.20] {
                let back = add(mid, [-x * 0.30 - z * side, 0.0, -z * 0.30 + x * side]);
                beam(o, back, mid, alpha(base, 0.95), thin * 0.7);
            }
        }
        beam_box(o, next.map(|v| v - 0.09), next.map(|v| v + 0.09), alpha(base, 0.9), thin);
        previous = next;
        previous_y = at[1];
    }
    beam_box(o, add(to, [-0.18, 0.02, -0.18]), add(to, [0.18, 0.14, 0.18]), color, thin);
    let fraction = (now % 1000) as f64 / 1000.0;
    circle(o, add(to, [0.0, 0.03, 0.0]), 0.25 + fraction * 0.45, 16, alpha(color, ((1.0 - fraction) * 0.9) as f32), thin * 0.6);
}

#[rustfmt::skip]
const BEDROCK_ICON: [usize; 49] = [
    1, 1, 3, 3, 1, 2, 1,
    1, 3, 3, 1, 2, 2, 1,
    2, 3, 1, 1, 2, 1, 0,
    2, 2, 1, 3, 1, 0, 0,
    1, 1, 3, 3, 1, 0, 2,
    1, 3, 3, 1, 1, 2, 2,
    1, 1, 1, 2, 2, 2, 1,
];
const ICON_PALETTE: [u32; 4] = [0xFF6E_6E72, 0xFF54_545A, 0xFF3B_3B41, 0xFF88_888C];

fn clock(seconds: i64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn rect(x: i32, y: i32, w: i32, h: i32, color: u32) -> GuiDraw {
    GuiDraw::Fill { x0: x, y0: y, x1: x + w, y1: y + h, color }
}

/// `renderHud`: the panel at the top left while the automation runs.
pub fn hud(draw: &mut dyn DrawContext) {
    SCENE.with_borrow(|scene| {
        if let Some(p) = scene.pilot.as_ref().filter(|_| auto_pilot::active()) {
            panel(draw, p);
        }
    });
}

fn panel(draw: &mut dyn DrawContext, s: &Pilot) {
    let v = &s.view;
    let (key, phase_color) = match v.phase {
        Phase::Mining => ("mining", 0xFF60_FF60),
        Phase::Collecting => ("collecting", 0xFF40_E0A0),
        Phase::Clearing => ("clearing", 0xFFFF_A040),
        Phase::Relocating => ("relocating", 0xFF40_C8FF),
        Phase::Eating => ("eating", 0xFFFF_8899),
        Phase::Escaping => ("escaping", 0xFFCC_66FF),
    };
    let hud = |key: &str, args: &[&dyn std::fmt::Display]| tr(&format!("bedrockminer.hud.{key}"), args);
    let (total, remaining) = (v.initial as i64, v.remaining as i64);
    let broken = (total - remaining).max(0);
    let percent = if total > 0 { broken * 100 / total } else { 0 };
    let speed = if v.elapsed > 100 { broken * 1200 / v.elapsed } else { 0 };
    let eta = if broken > 0 && remaining > 0 { clock(remaining * v.elapsed / broken / 20) } else { "-:--".into() };
    let dim = 0xFFB8_C8D8;
    // Text, colour, whether a section starts here.
    let mut lines = vec![
        (hud(&format!("autopilot.{key}"), &[&s.targets.len()]), phase_color, false),
        (hud("panel.progress", &[&broken, &total, &percent]), 0xFFF0_F0F0, true),
        (hud("panel.eta", &[&eta]), dim, false),
        (hud("panel.speed", &[&speed]), dim, false),
        (hud("panel.time", &[&clock(v.elapsed / 20)]), dim, false),
        (hud("panel.items", &[&v.collected]), 0xFFE8_E8E8, true),
        (hud("panel.nearby", &[&v.nearby, &v.at_risk]), if v.at_risk > 0 { 0xFFFF_A040 } else { dim }, false),
        (hud("panel.queue", &[&s.pending]), dim, false),
    ];
    lines.push(match s.durability {
        Some(d) => {
            let threshold = TOOL_PROTECT_THRESHOLD.num() as i32;
            let color = if d <= threshold {
                0xFFFF_6060
            } else if d <= threshold * 2 {
                0xFFFF_D040
            } else {
                0xFF60_FF60
            };
            (hud("panel.pick", &[&d]), color, false)
        }
        None => (hud("panel.pick_none", &[]), 0xFFFF_6060, false),
    });
    let shades = [0xFFC0_C0C0, 0xFF8A_8A8A, 0xFF63_6363];
    lines.extend(v.events.iter().zip(shades).enumerate().map(|(i, (e, shade))| (e.clone(), shade, i == 0)));

    const X: i32 = 8;
    const LINE: i32 = 12;
    const SECTION_GAP: i32 = 5;
    const BAR: (i32, i32) = (134, 6);
    const TITLE: i32 = 16;
    let title = hud("panel.title", &[]);
    let width_of = |text: &str| draw.text_width(text).ceil() as i32;
    let widest = lines.iter().map(|l| width_of(&l.0)).max().unwrap_or(0);
    let width = (width_of(&title) + 20).max(BAR.0).max(widest) + 4;
    let sections = lines.iter().filter(|l| l.2).count() as i32;
    let height = TITLE + lines.len() as i32 * LINE + sections * SECTION_GAP + BAR.1 + 8;
    let text = |text: String, x, y, color| GuiDraw::Text { text: Text::literal(text), x, y, color, shadow: true };
    let mut ops = vec![
        rect(X - 5, 3, width + 12, height + 10, phase_color & 0x00FF_FFFF | 0xA000_0000),
        rect(X - 4, 4, width + 10, height + 8, 0xEE10_1016),
        rect(X - 4, 4, 2, height + 8, phase_color),
        rect(X - 2, 4, width + 8, TITLE + 2, 0xFF1B_1B24),
    ];
    for (i, shade) in BEDROCK_ICON.iter().enumerate() {
        ops.push(rect(X + (i % 7) as i32 * 2, 6 + (i / 7) as i32 * 2, 2, 2, ICON_PALETTE[*shade]));
    }
    ops.push(text(title, X + 18, 9, 0xFFFF_B020));
    let mut y = 6 + TITLE;
    for (line, color, section) in lines {
        if section {
            y += 2;
            ops.push(rect(X - 2, y, width + 6, 1, 0xFF2E_2E3A));
            y += SECTION_GAP - 2;
        }
        ops.push(text(line, X, y, color));
        y += LINE;
    }
    ops.push(rect(X - 1, y, BAR.0 + 2, BAR.1 + 2, 0xFF3A_3A46));
    ops.push(rect(X, y + 1, BAR.0, BAR.1, 0xFF20_202A));
    let filled = if total > 0 { (i64::from(BAR.0) * broken / total).min(i64::from(BAR.0)) as i32 } else { 0 };
    if filled > 0 {
        ops.push(rect(X, y + 1, filled, BAR.1, 0xFF50_E070));
        ops.push(rect(X + filled - 1, y + 1, 1, BAR.1, 0xFFB0_FFC0));
    }
    let _ = draw.gui_paint(&ops);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beam_is_two_strips_of_its_width() {
        let mut o = Overlay::default();
        beam(&mut o, [0.0; 3], [2.0, 0.0, 0.0], BREAKING, 0.01);
        assert_eq!(o.quads.len(), 2);
        beam(&mut o, [0.0; 3], [0.0; 3], BREAKING, 0.01);
        beam(&mut o, [0.0; 3], [0.0, 3.0, 0.0], BREAKING, 0.01);
        assert_eq!(o.quads.len(), 4);
        beam_box(&mut o, [0.0; 3], [1.0; 3], BREAKING, 0.01);
        assert_eq!(o.quads.len(), 4 + 24);
        assert_eq!((argb(BREAKING), clock(125)), (0xFFFF_3F33, "2:05".to_string()));
    }
}
