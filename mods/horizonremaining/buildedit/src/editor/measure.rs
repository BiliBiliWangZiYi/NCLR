//! The edges of a selected box with a tick at each block, and its sides' lengths in small labels;
//! for any other selection its outer size.
use super::{camera, config, theme};
use crate::api::{Line, Overlay, Shape};
use crate::world::mesh::Quad;
use crate::world::{Bounds, P};
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use glam::DVec3;
use std::sync::{Arc, Mutex};

const WHITE: [u8; 3] = [255; 3];
/// Points: an edge and a tick across, and how far apart ticks have to be to be seen.
const EDGE: f64 = 1.25;
const TICK: f64 = 0.9;
const APART: f64 = 7.0;
/// Ticks every so many blocks and how long they are, in points.
const LEVELS: [(i32, f64); 6] = [(500, 14.0), (100, 14.0), (50, 10.0), (10, 10.0), (5, 7.0), (1, 4.0)];
/// The room between a label and its edge, and round the handles.
const GAP: f32 = 7.0;

/// What the labels of this frame need of the world.
struct Shown {
    bounds: Bounds,
    whole: bool,
    quads: Arc<Vec<Quad>>,
    handles: Vec<[DVec3; 2]>,
}
static SHOWN: Mutex<(Option<Shown>, [Option<usize>; 3])> = Mutex::new((None, [None; 3]));

/// Texts that tools put at a place in the world, for one frame.
static NOTES: Mutex<Vec<([f64; 3], String)>> = Mutex::new(Vec::new());
/// Shows a short text at a place in the world, in this frame.
pub fn note(at: [f64; 3], text: String) {
    let mut all = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() < 32 {
        all.push((at, text));
    }
}
fn corners(b: &Bounds) -> [DVec3; 2] {
    let at = |p: P| DVec3::from_array(p.map(f64::from));
    [at(b.min), at(b.max) + 1.0]
}
/// The edge `n` (0 to 3) along an axis: its lower end and its length.
fn edge([min, max]: [DVec3; 2], axis: usize, n: usize) -> (DVec3, f64) {
    let mut at = min;
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    (at[u], at[v]) = (if n & 1 == 0 { min[u] } else { max[u] }, if n & 2 == 0 { min[v] } else { max[v] });
    (at, max[axis] - min[axis])
}
/// Whether the box's side along `axis` at its lower or upper end is turned to the eye.
fn faces([min, max]: [DVec3; 2], eye: DVec3, axis: usize, upper: bool) -> bool {
    if upper { eye[axis] > max[axis] } else { eye[axis] < min[axis] }
}

/// The edges and ticks of what the frame measures, and what its labels are for.
pub fn draw(out: &mut Overlay) {
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown.0 = None;
    let (Some((bounds, whole)), Some((eye, _))) = (out.measured, camera::view()) else { return };
    let ruled = config::with(|c| c.show_measures);
    if ruled {
        let handles = out.shapes.iter().flat_map(|s| match *s {
            Shape::Arrow { from, tip, .. } => vec![[from, tip]],
            Shape::Knob { at, .. } => vec![[at, at]],
            Shape::Square { at, u, v, .. } => vec![[at, at + u + v]],
            Shape::Arc { at, u, v, from, to, .. } => (0..=12).map(|i| from + (to - from) * f64::from(i) / 12.0).map(|a| [at + u * a.cos() + v * a.sin(); 2]).collect(),
        }).collect();
        shown.0 = Some(Shown { bounds, whole, quads: out.selection.clone(), handles });
    }
    if !whole {
        return;
    }
    let b = corners(&bounds);
    let point = camera::span() / 900.0;
    let wide = |points: f64| (points * camera::points()).max(1.0) as f32;
    let within = (0..3).all(|i| eye[i] >= b[0][i] && eye[i] <= b[1][i]);
    for axis in 0..3 {
        let (along, sides) = (DVec3::AXES[axis], [(axis + 1) % 3, (axis + 2) % 3]);
        for n in 0..4 {
            let (at, long) = edge(b, axis, n);
            let upper = [n & 1 != 0, n & 2 != 0];
            // A little outside of the blocks it goes round.
            let off = |i: usize| DVec3::AXES[sides[i]] * if upper[i] { 0.01 } else { -0.01 };
            let at = at + off(0) + off(1);
            // Under the white a breath of shade, to be seen on snow.
            for (rgba, width) in [([0, 0, 0, 48], EDGE + 1.1), ([WHITE[0], WHITE[1], WHITE[2], 240], EDGE)] {
                out.lines.push(Line { from: (at - along * 0.01).to_array(), to: (at + along * (long + 0.01)).to_array(), rgba, width: wide(width) });
            }
            // Ticks lie on the side that is seen best, pointing inwards.
            let best = (0..2).filter(|&i| within || faces(b, eye, sides[i], upper[i])).max_by(|&i, &k| (eye - at)[sides[i]].abs().total_cmp(&(eye - at)[sides[k]].abs()));
            let Some(best) = best.filter(|_| ruled && long > 1.5) else { continue };
            let other = 1 - best;
            let inward = DVec3::AXES[sides[other]] * if upper[other] { -1.0 } else { 1.0 };
            let most = (b[1] - b[0])[sides[other]] / 3.0;
            let mut k = 1;
            while k < long as i32 {
                let p = at + along * f64::from(k);
                let to = p - eye;
                let far = to.length().max(0.05);
                // Points on the screen from one block to the next.
                let block = (1.0 - (to.dot(along) / far).powi(2)).max(0.0).sqrt() / (far * point);
                let Some(&(finest, _)) = LEVELS.iter().rfind(|l| f64::from(l.0) * block > APART) else {
                    k += 500;
                    continue;
                };
                if k % finest == 0 && let Some((step, tall)) = LEVELS.iter().find(|l| k % l.0 == 0) {
                    let clear = ((f64::from(*step) * block - APART) / APART).clamp(0.0, 1.0);
                    let end = p + inward * (tall * far * point).min(most);
                    out.lines.push(Line { from: p.to_array(), to: end.to_array(), rgba: [WHITE[0], WHITE[1], WHITE[2], (200.0 * clear) as u8], width: wide(TICK) });
                }
                k = (k / finest + 1) * finest;
            }
        }
    }
}

/// The labels, over the world and under all windows.
pub fn show(ctx: &egui::Context, world: Rect) {
    let notes = std::mem::take(&mut *NOTES.lock().unwrap_or_else(|e| e.into_inner()));
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let (shown, before) = &mut *shown;
    let Some((eye, _)) = camera::view() else { return };
    let size = ctx.content_rect().size();
    let see = |p: DVec3| camera::on_screen(p.to_array()).map(|[x, y]| pos2(x * size.x, y * size.y)).filter(|p| p.x.abs() < 1e5 && p.y.abs() < 1e5);
    let t = theme::now();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("buildedit measures"))).with_clip_rect(world);
    let text = |s: String| painter.layout_no_wrap(s, theme::body(theme::SMALL), t.text);
    let label = |at: Rect, text| {
        painter.rect_filled(at, 4.0, t.ground);
        painter.galley(at.min + PAD, text, t.text);
    };
    const PAD: Vec2 = vec2(5.0, 2.0);
    let place = |middle: Pos2, room: Vec2| Rect::from_min_size((middle - room / 2.0).round(), room);
    for (at, note) in notes {
        let text = text(note);
        let room = text.size() + PAD * 2.0;
        if let Some(p) = see(DVec3::from_array(at)).filter(|p| world.contains(*p)) {
            label(place(p, room), text);
        }
    }
    let Some(s) = shown.as_ref() else { return };
    let b = corners(&s.bounds);
    let sides = s.bounds.size();
    if !s.whole {
        // One line below all of it; some of its blocks tell where that is.
        let some = s.quads.iter().step_by(s.quads.len() / 400 + 1);
        let all = some.filter_map(|q| see(DVec3::from_array(q.at.map(f64::from)))).filter(|p| world.contains(*p)).fold(Rect::NOTHING, |all, p| all.union(Rect::from_pos(p)));
        if all.is_finite() {
            let text = text(format!("{} x {} x {}", sides[0], sides[1], sides[2]));
            let room = text.size() + PAD * 2.0;
            let free = world.shrink2(room / 2.0 + vec2(8.0, 8.0));
            if free.is_positive() {
                label(place(free.clamp(pos2(all.center().x, all.bottom() + room.y / 2.0 + GAP)), room), text);
            }
        }
        return;
    }
    let Some(center) = see((b[0] + b[1]) / 2.0) else { return };
    // Points along each handle, to stay clear of.
    let mut taken: Vec<Rect> = s.handles.iter().filter_map(|[a, b]| Some((see(*a)?, see(*b)?))).flat_map(|(a, b)| {
        let n = ((b - a).length() / 8.0).ceil().clamp(1.0, 64.0);
        (0..=n as i32).map(move |i| Rect::from_center_size(a + (b - a) * (i as f32 / n), Vec2::splat(16.0)))
    }).collect();
    for axis in 0..3 {
        let text = text(super::grouped(sides[axis] as u64));
        let room = text.size() + PAD * 2.0;
        let free = world.shrink2(room / 2.0 + vec2(4.0, 4.0));
        let spot = |n: usize| {
            let (at, long) = edge(b, axis, n);
            // The part of the edge that is in view, from its middle outwards.
            let on: Vec<(f64, Pos2)> = (0..=32).map(|i| f64::from(i) / 32.0).filter_map(|k| Some((k, see(at + DVec3::AXES[axis] * long * k).filter(|p| free.contains(*p))?))).collect();
            let middle = on.iter().map(|o| o.0).sum::<f64>() / on.len().max(1) as f64;
            let (first, last) = (on.first()?.1, on.last()?.1);
            // Outwards of the box, across the edge.
            let way = (last - first).normalized();
            let across = if way == Vec2::ZERO { (first - center).normalized() } else { vec2(way.y, -way.x) };
            let across = if across.dot(first - center) < 0.0 { -across } else { across };
            let off = (room.x / 2.0 * across.x.abs()).max(room.y / 2.0 * across.y.abs()) + GAP;
            let mut best: Vec<_> = on.into_iter().collect();
            best.sort_by(|a, b| (a.0 - middle).abs().total_cmp(&(b.0 - middle).abs()));
            [0.0, 18.0, 36.0].into_iter().flat_map(|more| best.iter().map(move |o| (o.1, more))).map(|(p, more)| place(p + across * (off + more), room)).find(|r| world.contains_rect(*r) && !taken.iter().any(|k| k.intersects(*r)))
        };
        // Edges between a side that is seen and one that is not have the free world beside them.
        let score = |n: usize| {
            let (at, long) = edge(b, axis, n);
            let near = at + DVec3::AXES[axis] * (eye - at)[axis].clamp(0.0, long);
            let front = [n & 1 != 0, n & 2 != 0].into_iter().enumerate().filter(|&(i, upper)| faces(b, eye, (axis + 1 + i) % 3, upper)).count();
            (near - eye).length() * if front == 1 { 1.0 } else { 3.0 } * if before[axis] == Some(n) { 0.85 } else { 1.0 }
        };
        let mut order = [0, 1, 2, 3];
        order.sort_by(|&n, &m| score(n).total_cmp(&score(m)));
        let found = order.into_iter().find_map(|n| Some((n, spot(n)?)));
        before[axis] = found.map(|f| f.0);
        if let Some((_, at)) = found {
            label(at, text);
            taken.push(at.expand(3.0));
        }
    }
}
