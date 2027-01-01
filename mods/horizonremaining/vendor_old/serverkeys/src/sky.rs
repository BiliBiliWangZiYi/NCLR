//! The perk screen, in the manner of Skyrim's: a smoky night sky that turns, every branch a
//! constellation of its own, the stars without icons, and the hovered perk's card along the
//! bottom. One branch stands in the middle; its neighbours show smaller and dimmer at the sides.
//! ← → (or A D, or the wheel, or a click on a neighbour) turn the sky to the next branch. A land
//! skill's star wears a faint ring as wide as its radius (the wheel over it changes it).
//!
//! The server's tree is the same as before (`serverkeys:tree`): each branch's root (`branch`) and
//! its perks with x, y in the server's units. Here only the perks' places relative to their root
//! are used, so every constellation is drawn in the middle when it is chosen.

use super::{Node, Tree, inside, text_w, wrap};
use crate::words::t as tr;
use mod_api::*;

pub mod help;

/// The bar along the top: points and the buttons.
pub const TOP: f32 = 20.0;
/// The smallest card along the bottom (it grows upwards with longer texts).
pub const PANEL: f32 = 84.0;
/// The level bar under the card.
pub const BOTTOM: f32 = 16.0;
/// The constellations are drawn this much wider than the server's units (they are tall).
const STRETCH: f32 = 1.8;
/// Neighbours further than this many branches from the middle are not drawn.
const SHOWN: f32 = 1.75;

/// A branch: its root and every node of it (the root first), as places in `tree.nodes`.
pub struct Branch {
    pub root: usize,
    pub members: Vec<usize>,
}

/// The branch a node hangs from (its root's place in `tree.nodes`).
fn root_of(tree: &Tree, i: usize) -> Option<usize> {
    let mut at = i;
    for _ in 0..64 {
        let n = &tree.nodes[at];
        if n.state == "branch" {
            return Some(at);
        }
        let p = n.parent.as_deref()?;
        at = tree.nodes.iter().position(|m| m.id == p)?;
    }
    None
}

/// The branches in the server's order.
pub fn branches(tree: &Tree) -> Vec<Branch> {
    let mut out: Vec<Branch> = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.state == "branch")
        .map(|(i, _)| Branch { root: i, members: vec![i] })
        .collect();
    for i in 0..tree.nodes.len() {
        if tree.nodes[i].state == "branch" {
            continue;
        }
        if let Some(r) = root_of(tree, i)
            && let Some(b) = out.iter_mut().find(|b| b.root == r)
        {
            b.members.push(i);
        }
    }
    out
}

/// `v` brought into `-n/2..n/2` (the wheel has no ends).
fn around(v: f32, n: usize) -> f32 {
    let n = n.max(1) as f32;
    let mut v = v % n;
    if v > n / 2.0 {
        v -= n;
    } else if v < -n / 2.0 {
        v += n;
    }
    v
}

/// The view moved a step of `dt` seconds toward branch `target`, the short way round.
pub fn turn(view: f32, target: usize, n: usize, dt: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let gap = around(target as f32 - view, n);
    let k = 1.0 - (-dt.clamp(0.0, 0.25) * 9.0).exp();
    let v = if gap.abs() < 0.002 { target as f32 } else { view + gap * k };
    v.rem_euclid(n as f32)
}

/// Where the parts of the screen are, for a view that stands at `view` (a branch's place, with
/// fractions while the sky turns).
pub struct Sky<'t> {
    pub tree: &'t Tree,
    pub branches: Vec<Branch>,
    pub rect: [f32; 4],
    /// The sky between the top bar and the card.
    pub area: [f32; 4],
    pub view: f32,
    unit: f32,
    spacing: f32,
    mid_y: f32,
    /// The middle of the constellations' heights, in the server's units.
    mid_rel: f32,
}

impl<'t> Sky<'t> {
    pub fn new(tree: &'t Tree, rect: [f32; 4], view: f32) -> Sky<'t> {
        let branches = branches(tree);
        let [x0, y0, w, h] = rect;
        let area = [x0, y0 + TOP + 18.0, w, (h - TOP - 18.0 - PANEL - BOTTOM).max(60.0)];
        // How far the stars reach from their roots, over every branch (one scale for all).
        let (mut rx, mut ry_min, mut ry_max) = (0.5f32, 0.0f32, 0.0f32);
        for b in &branches {
            let r = &tree.nodes[b.root];
            for &i in &b.members {
                let n = &tree.nodes[i];
                rx = rx.max((n.x - r.x).abs());
                ry_min = ry_min.min(n.y - r.y);
                ry_max = ry_max.max(n.y - r.y);
            }
        }
        let tall = (ry_max - ry_min).max(1.0);
        let spacing = w * 0.46;
        // Room under the root for its name and count.
        let room_h = area[3] - 40.0;
        let unit = (room_h / tall).min(spacing * 0.42 / (rx * STRETCH)).clamp(6.0, 60.0);
        let mid_y = area[1] + 6.0 + room_h / 2.0;
        Sky { tree, branches, rect, area, view, unit, spacing, mid_y, mid_rel: (ry_min + ry_max) / 2.0 }
    }

    /// How far branch `b` is from the middle, in branches (negative: on the left).
    pub fn offset(&self, b: usize) -> f32 {
        around(b as f32 - self.view, self.branches.len())
    }

    /// Branch `b`'s centre x, its scale and how bright it is (1 in the middle).
    fn place(&self, b: usize) -> (f32, f32, f32) {
        let o = self.offset(b);
        let a = o.abs();
        let cx = self.area[0] + self.area[2] / 2.0 + o * self.spacing;
        let scale = 1.0 / (1.0 + 0.55 * a);
        let bright = (1.0 - 0.5 * a).clamp(0.18, 1.0);
        (cx, scale, bright)
    }

    /// Where node `i` of branch `b` is drawn, with the branch's scale and brightness.
    pub fn at(&self, b: usize, i: usize) -> ([f32; 2], f32, f32) {
        let (cx, scale, bright) = self.place(b);
        let r = &self.tree.nodes[self.branches[b].root];
        let n = &self.tree.nodes[i];
        let x = cx + (n.x - r.x) * STRETCH * self.unit * scale;
        let y = self.mid_y + ((n.y - r.y) - self.mid_rel) * self.unit * scale;
        ([x, y], scale, bright)
    }

    /// The branch nearest the middle.
    pub fn centred(&self) -> Option<usize> {
        (0..self.branches.len()).min_by(|a, b| self.offset(*a).abs().total_cmp(&self.offset(*b).abs()))
    }

    /// The node under `mouse`: only the middle branch's, once the sky has nearly stopped.
    pub fn hit(&self, mouse: [f32; 2]) -> Option<usize> {
        let b = self.centred()?;
        if self.offset(b).abs() > 0.3 || !inside(self.area, mouse) {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for &i in &self.branches[b].members {
            let (p, _, _) = self.at(b, i);
            let d = (p[0] - mouse[0]).hypot(p[1] - mouse[1]);
            if d <= 9.0 && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    }

    /// A neighbour branch under `mouse` (a click turns the sky to it).
    pub fn branch_at(&self, mouse: [f32; 2]) -> Option<usize> {
        if !inside(self.area, mouse) {
            return None;
        }
        (0..self.branches.len())
            .filter(|b| {
                let o = self.offset(*b).abs();
                o > 0.5 && o < SHOWN
            })
            .find(|b| {
                let (cx, scale, _) = self.place(*b);
                (mouse[0] - cx).abs() < self.spacing * 0.4 * scale.max(0.6)
            })
    }

    /// The turning arrows at the sides of the sky: (left, right).
    pub fn arrows(&self) -> ([f32; 4], [f32; 4]) {
        let [x0, y0, w, h] = self.area;
        let y = y0 + h / 2.0 - 12.0;
        ([x0 + 4.0, y, 16.0, 24.0], [x0 + w - 20.0, y, 16.0, 24.0])
    }

    /// The top bar's buttons, right to left from the edge: (rect, label, message to the server).
    pub fn buttons(&self) -> Vec<([f32; 4], &'static str, &'static str)> {
        // The horse's call and bags are keys only (J, N): the keys overview lists them.
        let labels: [(&str, &str); 4] = [
            (help::label(), help::MESSAGE),
            (tr("Скинути перки"), "progression:respec"),
            (tr("Лабораторія"), "progression:lab"),
            (tr("Вівтар надчар"), "progression:altar"),
        ];
        let [x0, y0, w, _] = self.rect;
        let mut right = x0 + w - 6.0;
        let mut out = Vec::new();
        for (label, message) in labels {
            let bw = text_w(&label.to_uppercase()) + 8.0;
            let left = right - bw;
            // Leave room on the left for the points.
            if left < x0 + w * 0.26 {
                break;
            }
            out.push(([left, y0 + 3.0, bw, TOP - 6.0], label, message));
            right = left - 4.0;
        }
        out
    }
}

/// A colour with its alpha scaled by `a` (0 to 1).
pub(crate) fn alpha(argb: u32, a: f32) -> u32 {
    let base = (argb >> 24) as f32 / 255.0;
    let v = (base * a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (v << 24) | (argb & 0x00FF_FFFF)
}

/// An rgb colour darkened toward black by `bright` (0 to 1).
pub(crate) fn dim(rgb: u32, bright: f32) -> u32 {
    let k = bright.clamp(0.0, 1.0);
    let c = |s: u32| ((((rgb >> s) & 0xFF) as f32 * k).round() as u32) << s;
    c(16) | c(8) | c(0)
}

/// Two colours mixed: `k` 0 is `a`, 1 is `b` (alpha included).
pub(crate) fn mix(a: u32, b: u32, k: f32) -> u32 {
    let k = k.clamp(0.0, 1.0);
    let c = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * k).round() as u32) << s
    };
    c(24) | c(16) | c(8) | c(0)
}

/// A tiny repeatable random number in 0..1 for `i`, `salt`.
pub(crate) fn hash(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

pub(crate) fn disc(host: &dyn ClientHost, batch: &mut dyn DrawContext, c: [f32; 2], r: f32, argb: u32) {
    let segments = if r > 30.0 { 28 } else if r > 8.0 { 18 } else { 10 };
    let point = |i: usize| {
        let a = std::f32::consts::TAU * i as f32 / segments as f32;
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    };
    for i in 0..segments {
        let (a, b) = (point(i), point(i + 1));
        batch.quad([c, a, b, b], argb);
    }
}

/// A thin circle.
pub(crate) fn ring(host: &dyn ClientHost, batch: &mut dyn DrawContext, c: [f32; 2], r: f32, width: f32, argb: u32) {
    const SEGMENTS: usize = 24;
    let point = |i: usize| {
        let a = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    };
    for i in 0..SEGMENTS {
        line(host, batch, point(i), point(i + 1), width, argb);
    }
}

pub(crate) fn line(host: &dyn ClientHost, batch: &mut dyn DrawContext, a: [f32; 2], b: [f32; 2], width: f32, argb: u32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    if len < 0.3 {
        return;
    }
    let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
    batch.quad([[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]], argb);
}

/// A small diamond (the ornament of Skyrim's lines).
pub(crate) fn diamond(host: &dyn ClientHost, batch: &mut dyn DrawContext, c: [f32; 2], r: f32, argb: u32) {
    batch.quad([[c[0], c[1] - r], [c[0] + r, c[1]], [c[0], c[1] + r], [c[0] - r, c[1]]], argb);
}

/// A horizontal line that fades out to both ends, with a diamond in the middle.
pub(crate) fn rule(host: &dyn ClientHost, batch: &mut dyn DrawContext, cx: f32, y: f32, half: f32, argb: u32) {
    const STEPS: usize = 12;
    for k in 0..STEPS {
        let a = 1.0 - k as f32 / STEPS as f32;
        let (from, to) = (half * k as f32 / STEPS as f32, half * (k + 1) as f32 / STEPS as f32);
        let c = alpha(argb, a);
        batch.fill([cx + from, y, to - from, 1.0], c);
        batch.fill([cx - to, y, to - from, 1.0], c);
    }
    diamond(host, batch, [cx, y + 0.5], 3.0, argb);
    diamond(host, batch, [cx, y + 0.5], 1.5, 0xFF0A_0E16);
}

/// A chevron: `dir` -1 points left, 1 right.
pub(crate) fn chevron(host: &dyn ClientHost, batch: &mut dyn DrawContext, r: [f32; 4], dir: f32, argb: u32) {
    let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let (tip, back) = ([cx + 4.0 * dir, cy], cx - 3.0 * dir);
    line(host, batch, [back, cy - 7.0], tip, 1.5, argb);
    line(host, batch, [back, cy + 7.0], tip, 1.5, argb);
}

/// Text centred on `x`.
pub(crate) fn text_c(host: &dyn ClientHost, batch: &mut dyn DrawContext, s: &str, x: f32, y: f32, rgb: u32) {
    batch.text(s, [(x - text_w(s) / 2.0).round(), y.round()], crate::opaque(rgb), true);
}

/// The sky itself: a dusk gradient, slow smoke and stars, all turning with the view.
fn draw_sky(host: &dyn ClientHost, batch: &mut dyn DrawContext, sky: &Sky<'_>, t: f32) {
    backdrop(host, batch, sky.rect, sky.view, t);
}

/// The sky behind a screen of `rect` whose view stands at `view` (the altar's and the lab's too).
pub(crate) fn backdrop(host: &dyn ClientHost, batch: &mut dyn DrawContext, rect: [f32; 4], view: f32, t: f32) {
    let [x0, y0, w, h] = rect;
    const BANDS: usize = 16;
    for k in 0..BANDS {
        let f = k as f32 / (BANDS - 1) as f32;
        let c = mix(0xF605_070D, 0xF61A_2232, f * f);
        let top = y0 + h * k as f32 / BANDS as f32;
        batch.fill([x0, top.floor(), w, (h / BANDS as f32).ceil() + 1.0], c);
    }
    // The sky turns a little as the branches do.
    let turn = view * w * 0.12;
    // Smoke: big soft clouds that drift and breathe.
    for i in 0..9u32 {
        let speed = 0.004 + 0.006 * hash(i, 13);
        let fx = (hash(i, 11) + t * speed).fract();
        let cx = x0 - w * 0.25 + ((fx * w * 1.5 - turn * (0.5 + hash(i, 14))).rem_euclid(w * 1.5));
        let cy = y0 + h * (0.12 + 0.62 * hash(i, 12)) + (t * 0.13 + i as f32).sin() * 6.0;
        let r = w.min(h) * (0.22 + 0.22 * hash(i, 15));
        let tint = if hash(i, 16) > 0.5 { 0xFF7E_8EAA } else { 0xFF5A_6A88 };
        let breathe = 0.8 + 0.2 * (t * 0.21 + 3.0 * hash(i, 17)).sin();
        for k in 0..4 {
            disc(host, batch, [cx, cy], r * (0.45 + 0.18 * k as f32), alpha(tint, 0.028 * breathe));
        }
    }
    // Stars: most faint and cold, a few warm, all twinkling.
    let stars = ((w * h) / 700.0).clamp(80.0, 340.0) as u32;
    for i in 0..stars {
        let depth = 0.4 + 0.6 * hash(i, 7);
        let sx = x0 + (w * hash(i, 1) - turn * depth).rem_euclid(w);
        let sy = y0 + h * hash(i, 2);
        let twinkle = 0.45 + 0.55 * (t * (0.6 + 2.2 * hash(i, 3)) + 6.3 * hash(i, 4)).sin().abs();
        let size = if hash(i, 5) > 0.94 { 2.0 } else { 1.0 };
        let tint = if hash(i, 6) > 0.85 { 0xFFFF_E8C0 } else { 0xFFD8_E2F4 };
        batch.fill([sx.floor(), sy.floor(), size, size], alpha(tint, twinkle * depth));
    }
    // A cold glow along the bottom, and the edges darker (a vignette).
    for k in 0..6 {
        let f = k as f32 / 6.0;
        batch.fill([x0, y0 + h * (0.72 + 0.28 * f), w, h * 0.05], alpha(0xFF3A_4E6E, 0.06));
        let side = w * 0.05;
        batch.fill([x0 + side * k as f32 * 0.5, y0, side * 0.5, h], alpha(0xFF00_0000, 0.16 * (1.0 - f)));
        batch.fill([x0 + w - side * (k as f32 + 1.0) * 0.5, y0, side * 0.5, h], alpha(0xFF00_0000, 0.16 * (1.0 - f)));
    }
}

/// How a star of `state` shines: its colour, core radius and glow (0 to 1).
pub(crate) fn star_look(state: &str) -> (u32, f32, f32) {
    match state {
        "max" => (0xFFFF_F2D2, 3.4, 1.0),
        "owned" => (0xFFFF_FFFF, 3.0, 0.8),
        "buy" => (0xFFCC_E4FF, 2.6, 0.65),
        "poor" => (0xFF9A_A6BC, 2.0, 0.25),
        "branch" => (0xFFE6_EEFF, 3.6, 0.7),
        _ => (0xFF5C_6680, 1.7, 0.12),
    }
}

/// One branch's constellation.
fn draw_branch(host: &dyn ClientHost, batch: &mut dyn DrawContext, sky: &Sky<'_>, b: usize, t: f32, hovered: Option<usize>) {
    let tree = sky.tree;
    let branch = &sky.branches[b];
    let (_, scale, bright) = sky.at(b, branch.root);
    // Its lines: faint where nothing is learnt, starlight where it is.
    for &i in branch.members.iter().skip(1) {
        let n = &tree.nodes[i];
        let Some(p) = n.parent.as_deref().and_then(|p| tree.nodes.iter().position(|m| m.id == p)) else {
            continue;
        };
        let (a, _, _) = sky.at(b, p);
        let (c, _, _) = sky.at(b, i);
        if n.level > 0 {
            line(host, batch, a, c, 4.0 * scale, alpha(0x40A8_C8FF, bright));
            line(host, batch, a, c, 1.4, alpha(0xE8F0_F6FF, bright));
        } else {
            line(host, batch, a, c, 1.0, alpha(0x7086_94B0, bright));
        }
    }
    // Its stars.
    for &i in &branch.members {
        let n = &tree.nodes[i];
        let (c, _, _) = sky.at(b, i);
        let (color, core, glow) = star_look(&n.state);
        let core = core * (0.65 + 0.35 * scale);
        let tw = 0.75 + 0.25 * (t * (1.1 + hash(i as u32, 9)) + 6.3 * hash(i as u32, 10)).sin();
        let lit = glow * bright * tw;
        // The halo.
        disc(host, batch, c, core * 5.0, alpha(0xFF9C_C0F0, 0.06 * lit));
        // A land skill's radius: a faint ring, the widest radius at about 20 pixels (a hint, not
        // a map), and a fainter one for how far it can go.
        if let Some((chosen, _, most)) = n.radius
            && most > 0
        {
            let reach = |r: u32| core + 4.0 + 16.0 * scale * r as f32 / most as f32;
            let hot = if hovered == Some(i) { 1.6 } else { 1.0 };
            ring(host, batch, c, reach(most), 1.0, alpha(0xFF8C_A8D0, 0.14 * bright * hot));
            disc(host, batch, c, reach(chosen), alpha(0xFFE8_D8A0, 0.05 * bright * hot));
            ring(host, batch, c, reach(chosen), 1.0, alpha(0xFFE8_D8A0, 0.42 * bright * hot));
        }
        disc(host, batch, c, core * 2.8, alpha(0xFFB8_D4FF, 0.14 * lit));
        // Rays: long on the learnt stars, a pulse on the ones ready to learn.
        let ray = match n.state.as_str() {
            "max" => core * 4.5,
            "owned" | "branch" => core * 3.4,
            "buy" => core * (2.4 + 1.2 * (t * 3.0).sin().abs()),
            _ => 0.0,
        } * tw;
        if ray > 0.0 {
            let rc = alpha(0xFFF0_F6FF, 0.6 * bright);
            line(host, batch, [c[0] - ray, c[1]], [c[0] + ray, c[1]], 1.0, rc);
            line(host, batch, [c[0], c[1] - ray], [c[0], c[1] + ray], 1.0, rc);
            let d = ray * 0.45;
            line(host, batch, [c[0] - d, c[1] - d], [c[0] + d, c[1] + d], 1.0, alpha(rc, 0.5));
            line(host, batch, [c[0] - d, c[1] + d], [c[0] + d, c[1] - d], 1.0, alpha(rc, 0.5));
        }
        if n.state == "buy" {
            let p = 0.5 + 0.5 * (t * 2.6).sin();
            ring(host, batch, c, core + 3.0 + p * 2.5, 1.0, alpha(0xFFB8_DCFF, (0.35 + 0.4 * p) * bright));
        }
        if n.state == "branch" {
            ring(host, batch, c, core + 4.0, 1.0, alpha(0xFFD8_E4FF, 0.7 * bright));
            ring(host, batch, c, core + 7.0 + (t * 1.4).sin() * 1.0, 1.0, alpha(0xFFD8_E4FF, 0.25 * bright));
        }
        if hovered == Some(i) {
            ring(host, batch, c, core + 6.0, 1.5, 0xFFFF_FFFF);
            disc(host, batch, c, core * 2.0, 0x50FF_FFFF);
        }
        disc(host, batch, c, core, mix(0xFF00_0000, color, bright.max(0.3)));
        // Ranks: a dot for each, filled where it is learnt.
        if n.max > 1 && n.state != "branch" && scale > 0.8 {
            let dot = 2.0;
            let gap = 2.0;
            let total = n.max as f32 * dot + (n.max - 1) as f32 * gap;
            let mut x = c[0] - total / 2.0;
            for k in 0..n.max {
                let on = k < n.level;
                let fill = if on {
                    if n.state == "max" { 0xFFFF_D98A } else { 0xFFE8_F0FF }
                } else {
                    0x806A_7690
                };
                batch.fill([x.round(), (c[1] + core + 5.0).round(), dot, dot], alpha(fill, bright));
                x += dot + gap;
            }
        }
    }
    // The branch's name under its root, and how much of it is learnt.
    let root = &tree.nodes[branch.root];
    let (c, _, _) = sky.at(b, branch.root);
    let (have, all) = branch.members.iter().skip(1).fold((0, 0), |(h, a), &i| (h + tree.nodes[i].level, a + tree.nodes[i].max));
    let name = root.name.to_uppercase();
    text_c(host, batch, &name, c[0], c[1] + 14.0, dim(0xF2F4_F8, bright));
    if bright > 0.6 {
        text_c(host, batch, &format!("{have} / {all}"), c[0], c[1] + 25.0, dim(0x8C96_A8, bright));
    }
}

/// The card along the bottom: the hovered perk's, or the middle branch's.
fn draw_card(host: &dyn ClientHost, batch: &mut dyn DrawContext, sky: &Sky<'_>, n: &Node, branch: Option<&Branch>) {
    let [x0, y0, w, h] = sky.rect;
    let pw = (w * 0.62).clamp(220.0, 420.0);
    let chars = (((pw - 16.0) / 6.0) as usize).max(20);
    let cx = x0 + w / 2.0;
    let mut lines: Vec<(String, u32)> = Vec::new();
    for part in n.about.split('¶') {
        let color = if crate::words::is_now(part) {
            0xA8DC_A8
        } else if crate::words::is_next(part) {
            0xA8CC_EC
        } else {
            0xC4CA_D4
        };
        for l in wrap(part, chars) {
            lines.push((l, color));
        }
    }
    if let Some((chosen, least, most)) = n.radius {
        lines.push((format!("{}: {chosen} ({}: {least}–{most})", tr("Радіус"), tr("колесо миші")), 0xE8D8_A0));
    }
    let mut status: Vec<(String, u32)> = Vec::new();
    if n.state == "branch" {
        if let Some(b) = branch {
            let tree = sky.tree;
            let (have, all) = b.members.iter().skip(1).fold((0, 0), |(h, a), &i| (h + tree.nodes[i].level, a + tree.nodes[i].max));
            status.push((format!("{}: {have} / {all}", tr("Вивчено")), 0xD8C8_98));
        }
        status.push((tr("Наведи на зірку, щоб побачити перк").to_owned(), 0x8C96_A8));
    } else {
        match (n.state.as_str(), n.price) {
            ("max", _) if n.max > 1 => status.push((tr("Максимальний рівень").to_owned(), 0xE8C8_7A)),
            ("max", _) => status.push((tr("Куплено").to_owned(), 0xE8C8_7A)),
            (state, Some(p)) => {
                let label = if n.max > 1 { tr("Наступний рівень") } else { tr("Ціна") };
                let color = if state == "buy" { 0xA8E8_A0 } else { 0xE08C_80 };
                status.push((format!("{label}: {p} {}", tr("ОП")), color));
            }
            _ => {}
        }
        if !n.hint.is_empty() && !(n.state == "max" && n.max > 1) {
            let color = if n.state == "buy" || n.state == "max" { 0xE8E0_C8 } else { 0xE08C_80 };
            status.push((n.hint.clone(), color));
        }
    }
    // Room for everything: the card grows upwards over the sky.
    let ph = (26.0 + 10.0 * (lines.len() + 1) as f32 + 4.0).max(PANEL);
    let top = y0 + h - BOTTOM - ph;
    // A dark band that melts into the sky above it.
    for k in 0..8 {
        let f = k as f32 / 8.0;
        batch.fill([x0, top - 16.0 + 2.0 * k as f32, w, 2.0], alpha(0xFF04_060A, 0.08 + 0.5 * f));
    }
    batch.fill([x0, top, w, ph + BOTTOM], 0xC804_060A);
    rule(host, batch, cx, top + 3.0, pw / 2.0, 0xFFC8_D0DC);
    // The title: the name in capitals, its rank beside it.
    let mut title = n.name.to_uppercase();
    if n.max > 1 && n.state != "branch" {
        title = format!("{title}   {} / {}", n.level, n.max);
    }
    text_c(host, batch, &title, cx, top + 9.0, 0xFFFF_FF);
    let mut y = top + 22.0;
    for (l, color) in &lines {
        text_c(host, batch, l, cx, y, *color);
        y += 10.0;
    }
    // The price and what to do, side by side on one line.
    let joined: Vec<String> = status.iter().map(|(s, _)| s.clone()).collect();
    let line_w = text_w(&joined.join("   ·   "));
    let mut x = cx - line_w / 2.0;
    for (k, (s, color)) in status.iter().enumerate() {
        if k > 0 {
            batch.text("   ·   ", [x.round(), y.round()], crate::opaque(0x5A64_78), true);
            x += text_w("   ·   ");
        }
        batch.text(s, [x.round(), y.round()], crate::opaque(*color), true);
        x += text_w(s);
    }
}

/// The level, its bar, and the points, along the very bottom.
fn draw_level(host: &dyn ClientHost, batch: &mut dyn DrawContext, sky: &Sky<'_>) {
    let tree = sky.tree;
    let [x0, y0, w, h] = sky.rect;
    let y = y0 + h - BOTTOM + 4.0;
    let cx = x0 + w / 2.0;
    let label = format!("{} {}", tr("Рівень").to_uppercase(), tree.level);
    let bar_w = (w * 0.26).clamp(80.0, 200.0);
    let total = text_w(&label) + 10.0 + bar_w;
    let lx = cx - total / 2.0;
    batch.text(&label, [lx.round(), y], crate::opaque(0xF2F4_F8), true);
    let bx = lx + text_w(&label) + 10.0;
    let by = y + 3.0;
    // Skyrim's bar: a thin track between two little caps.
    batch.fill([bx, by, bar_w, 3.0], 0xFF1A_2030);
    let part = if tree.need > 0 { (tree.xp as f32 / tree.need as f32).clamp(0.0, 1.0) } else { 1.0 };
    batch.fill([bx, by, bar_w * part, 3.0], 0xFFD8_E2F0);
    batch.fill([bx, by + 1.0, bar_w * part, 1.0], 0xFFFF_FFFF);
    diamond(host, batch, [bx - 2.0, by + 1.5], 2.5, 0xFFC8_D0DC);
    diamond(host, batch, [bx + bar_w + 2.0, by + 1.5], 2.5, 0xFFC8_D0DC);
    if tree.need > 0 {
        let xp = format!("{} / {}", tree.xp, tree.need);
        batch.text(&xp, [(bx + bar_w + 10.0).round(), y], crate::opaque(0x8C96_A8), true);
    }
    let tip = tr("← → гілки · Esc: закрити");
    batch.text(tip, [x0 + w - text_w(tip) - 6.0, y], crate::opaque(0x5A64_78), true);
}

/// The top bar: the points on the left, the buttons on the right.
fn draw_top(host: &dyn ClientHost, batch: &mut dyn DrawContext, sky: &Sky<'_>, mouse: [f32; 2]) {
    let [x0, y0, w, _] = sky.rect;
    for k in 0..6 {
        let f = k as f32 / 6.0;
        batch.fill([x0, y0 + TOP + 2.0 * k as f32, w, 2.0], alpha(0xFF04_060A, 0.45 * (1.0 - f)));
    }
    batch.fill([x0, y0, w, TOP], 0xB804_060A);
    let label = format!("{}:", tr("Очки перків").to_uppercase());
    batch.text(&label, [x0 + 8.0, y0 + 6.0], crate::opaque(0xC4CA_D4), true);
    let points = sky.tree.points.to_string();
    let color = if sky.tree.points > 0 { 0xFFE6_A0 } else { 0x8C96_A8 };
    batch.text(&points, [x0 + 12.0 + text_w(&label), y0 + 6.0], crate::opaque(color), true);
    for (r, text, _) in sky.buttons() {
        let over = inside(r, mouse);
        let s = text.to_uppercase();
        text_c(host, batch, &s, r[0] + r[2] / 2.0, r[1] + 3.0, if over { 0xFFFF_FF } else { 0x9AA4_B6 });
        if over {
            batch.fill([r[0] + 2.0, r[1] + r[3] - 1.0, r[2] - 4.0, 1.0], 0xFFE6_EEFA);
        }
    }
}

/// The whole screen. `t`: seconds since the mod started (for the twinkling).
pub fn draw(host: &dyn ClientHost, batch: &mut dyn DrawContext, sky: &Sky<'_>, mouse: [f32; 2], t: f32) {
    help::frame();
    // Under the keys overview nothing of the sky lights up for the mouse.
    let (real_mouse, mouse) = (mouse, if help::shown() { [-1.0e4, -1.0e4] } else { mouse });
    draw_sky(host, batch, sky, t);
    let hovered = sky.hit(mouse);
    // The far branches first, the middle one last (on top).
    let mut order: Vec<usize> = (0..sky.branches.len()).filter(|b| sky.offset(*b).abs() < SHOWN).collect();
    order.sort_by(|a, b| sky.offset(*b).abs().total_cmp(&sky.offset(*a).abs()));
    let centred = sky.centred();
    if let Some(b) = centred {
        // A soft glow behind the middle constellation.
        let (c, scale, bright) = sky.at(b, sky.branches[b].root);
        let cy = sky.mid_y;
        let r = sky.area[3] * 0.42 * scale;
        for k in 0..4 {
            disc(host, batch, [c[0], cy], r * (0.55 + 0.17 * k as f32), alpha(0xFF6C_84B0, 0.035 * bright));
        }
    }
    for b in order {
        draw_branch(host, batch, sky, b, t, hovered);
    }
    let (l, r) = sky.arrows();
    if sky.branches.len() > 1 {
        chevron(host, batch, l, -1.0, if inside(l, mouse) { 0xFFFF_FFFF } else { 0x908C_96A8 });
        chevron(host, batch, r, 1.0, if inside(r, mouse) { 0xFFFF_FFFF } else { 0x908C_96A8 });
    }
    draw_top(host, batch, sky, mouse);
    let shown = hovered.or_else(|| centred.map(|b| sky.branches[b].root));
    if let Some(i) = shown {
        let branch = centred.map(|b| &sky.branches[b]);
        draw_card(host, batch, sky, &sky.tree.nodes[i], branch);
    }
    draw_level(host, batch, sky);
    // Which branch of how many: a row of small diamonds under the top bar.
    if let Some(cb) = centred {
        let n = sky.branches.len();
        let gap = 9.0;
        let [x0, y0, w, _] = sky.rect;
        let y = y0 + TOP + 8.0;
        let left = x0 + w / 2.0 - gap * (n as f32 - 1.0) / 2.0;
        for b in 0..n {
            let on = b == cb;
            diamond(host, batch, [left + gap * b as f32, y], if on { 3.0 } else { 2.0 }, if on { 0xFFF2_F4F8 } else { 0x806A_7690 });
        }
    }
    if help::shown() {
        help::draw(host, batch, sky.rect, real_mouse);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, parent: Option<&str>, x: f32, y: f32, state: &str) -> Node {
        Node {
            id: id.into(),
            parent: parent.map(Into::into),
            x,
            y,
            icon: "minecraft:stone".into(),
            level: 0,
            max: 1,
            state: state.into(),
            name: id.into(),
            about: String::new(),
            price: None,
            hint: String::new(),
            radius: None,
        }
    }

    fn tree() -> Tree {
        Tree {
            nodes: vec![
                node("@a", None, -2.0, 3.0, "branch"),
                node("a1", Some("@a"), -2.7, 1.7, "buy"),
                node("a2", Some("a1"), -1.2, 1.0, "locked"),
                node("@b", None, 2.0, 3.0, "branch"),
                node("b1", Some("@b"), 2.7, 1.7, "owned"),
                node("@c", None, 6.0, 3.0, "branch"),
            ],
            ..Tree::default()
        }
    }

    #[test]
    fn groups_branches() {
        let t = tree();
        let b = branches(&t);
        assert_eq!(b.len(), 3);
        assert_eq!(b[0].members, vec![0, 1, 2]);
        assert_eq!(b[1].members, vec![3, 4]);
        assert_eq!(b[2].members, vec![5]);
    }

    #[test]
    fn wheel_has_no_ends() {
        assert!((around(2.0, 3) - -1.0).abs() < 1e-6);
        assert!((around(-2.0, 3) - 1.0).abs() < 1e-6);
        // From the last branch to the first is one step forward.
        let mut v = 2.0;
        for _ in 0..200 {
            v = turn(v, 0, 3, 0.05);
        }
        assert!(v.abs() < 1e-3 || (v - 3.0).abs() < 1e-3);
    }

    #[test]
    fn middle_branch_is_centred_and_hittable() {
        let t = tree();
        let sky = Sky::new(&t, [0.0, 0.0, 480.0, 270.0], 0.0);
        assert_eq!(sky.centred(), Some(0));
        let (p, scale, bright) = sky.at(0, 0);
        assert!((p[0] - 240.0).abs() < 0.01);
        assert!((scale - 1.0).abs() < 1e-6 && (bright - 1.0).abs() < 1e-6);
        assert_eq!(sky.hit(p), Some(0));
        let (q, _, _) = sky.at(0, 1);
        assert_eq!(sky.hit(q), Some(1));
        // Every star of the middle branch is inside the sky.
        for &i in &sky.branches[0].members {
            let (p, _, _) = sky.at(0, i);
            assert!(inside(sky.area, p), "{i} at {p:?}");
        }
        // The neighbour on the right takes a click.
        let (n, _, _) = sky.at(1, 3);
        assert_eq!(sky.branch_at(n), Some(1));
    }
}
