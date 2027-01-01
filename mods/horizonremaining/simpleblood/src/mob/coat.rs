//! `MobCoat`: the blood on one body.

use std::collections::HashMap;
use std::sync::Arc;

use super::face::{Canvas, Face, Key, MAX_DEPTH, When, downhill};
use crate::hit::Weapon;
use crate::kinds::java_round;
use crate::surface::Atlas;
use crate::vec::{Rng, V3, v3};

/// `Splat.CARRIED_FILM`
pub const CARRIED_FILM: i32 = -1;

/// Blood that comes at a body, until it is next drawn.
#[derive(Clone, Copy, Debug)]
pub struct Splat {
    /// From the feet; in the world while it is painted.
    pub at: V3,
    pub dir: V3,
    pub weapon: Weapon,
    pub size: f32,
    pub units: i32,
    pub made: i32,
    /// 0 for the body's own.
    pub colour: i32,
    pub drop: bool,
    pub carried: i32,
}

#[derive(Clone, Debug)]
struct Wound {
    face: Key,
    at: [i32; 2],
    size: [i32; 2],
    drawn: Option<Arc<Vec<bool>>>,
}

struct Struck {
    face: usize,
    t: f64,
    px: [i32; 2],
}

#[derive(Debug, Default)]
pub struct Coat {
    pub colour: i32,
    pub faces: HashMap<Key, Canvas>,
    pub pending: Vec<Splat>,
    /// Drops let go: where, and their colour.
    pub drips: Vec<(V3, i32)>,
    pub last_sim: i32,
    pub last_seen: i32,
    pub last_pos: Option<V3>,
    pub wash: i32,
    pub rinsed: i32,
    wound: Option<Wound>,
    seep: i32,
    strokes: u32,
}

const DROP_SPLASH_RADIUS: f64 = 0.12;
const DROP_SPLASH_DEPTH: f64 = 1.5;
const DROP_RING: i32 = 8;
const DROP_OUTER_CHANCE: f32 = 0.6;
const RUN_DEPTH: i32 = 3;

/// The face something coming from outside meets first; `near` keeps it to a depth.
fn strike(point: V3, dir: V3, faces: &[Face], near: Option<(f64, f64)>) -> Option<Struck> {
    let from = point - dir * 1.2;
    let mut best: Option<Struck> = None;
    for (i, f) in faces.iter().enumerate() {
        let facing = f.n.dot(dir);
        if facing > -0.05 {
            continue;
        }
        let t = (f.w[0] - from).dot(f.n) / facing;
        if t <= 0.0 || best.as_ref().is_some_and(|b| t >= b.t) || t > 4.0 {
            continue;
        }
        if near.is_some_and(|(at, within)| (t - at).abs() > within) {
            continue;
        }
        let Some([a, b, _]) = f.locate(from + dir * t) else { continue };
        if (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b) && f.drawn_at(a, b) {
            best = Some(Struck { face: i, t, px: f.pixel(a, b) });
        }
    }
    best
}

fn nearest(point: V3, dir: V3, faces: &[Face]) -> Option<Struck> {
    for turned in [true, false] {
        let mut best: Option<Struck> = None;
        for (i, f) in faces.iter().enumerate() {
            if turned && f.n.dot(dir) > 0.2 {
                continue;
            }
            let Some([a, b, _]) = f.locate(point) else { continue };
            let (a, b) = (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
            if turned && !f.drawn_at(a, b) {
                continue;
            }
            let t = point.distance_sqr(f.point(a, b));
            if best.as_ref().is_none_or(|b| t < b.t) {
                best = Some(Struck { face: i, t, px: f.pixel(a, b) });
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// The box a place is in, but for one.
fn cube_around(p: V3, except: i32, posed: &[Face]) -> Option<i32> {
    posed.chunk_by(|a, b| a.cube == b.cube).find_map(|cube| {
        let id = cube[0].cube;
        (id != except && cube.len() == 6 && cube.iter().all(|f| (p - f.w[0]).dot(f.n) <= 0.002)).then_some(id)
    })
}

impl Coat {
    pub fn new(colour: i32) -> Self {
        Self { colour, last_sim: -1, ..Self::default() }
    }
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.pending.is_empty()
    }
    fn face(&mut self, f: &Face) -> &mut Canvas {
        self.faces.entry(f.key).or_insert_with(|| Canvas::of(f))
    }
    fn tint(&self, splat: &Splat) -> i32 {
        if splat.colour != 0 { splat.colour } else { self.colour }
    }

    /// True when some of it stuck.
    pub fn paint(&mut self, splat: &Splat, faces: &[Face], when: When, rng: &mut dyn Rng) -> bool {
        let before = self.strokes;
        self.lay(splat, faces, when, rng);
        self.strokes != before
    }

    fn lay(&mut self, splat: &Splat, faces: &[Face], when: When, rng: &mut dyn Rng) {
        if splat.drop {
            if splat.carried != 0 {
                self.carry(splat, faces, when, rng);
            } else {
                self.drop_splash(splat, faces, when, rng);
            }
            return;
        }
        let dir = splat.dir;
        let side = dir.cross(v3(0.0, 1.0, 0.0));
        let side = if side.length_sqr() < 1e-6 { v3(1.0, 0.0, 0.0) } else { side.normalize() };
        let up = side.cross(dir).normalize();
        let (size, units) = (f64::from(splat.size), splat.units);
        let zero = V3::default();
        if splat.weapon != Weapon::Arrow {
            self.stain(splat, zero, faces, units + 3, true, when, rng);
        }
        let steps = |half: f64, step: f64| {
            std::iter::successors(Some(-half), move |k| Some(k + step)).take_while(move |k| *k <= half)
        };
        match splat.weapon {
            Weapon::Blade => {
                let tilt = rng.half() * 70f64.to_radians();
                let along = side * tilt.cos() + up * tilt.sin();
                for k in steps(0.22 * size, 0.025) {
                    let off = along * k + up * (rng.half() * 0.012);
                    self.stain(splat, off, faces, if k.abs() < 0.04 { units + 2 } else { 2 }, false, when, rng);
                }
            }
            Weapon::Axe => {
                let tilt = rng.half() * 40f64.to_radians();
                let along = up * tilt.cos() + side * tilt.sin();
                let across = along.cross(dir).normalize();
                for k in steps(0.11 * size, 0.025) {
                    for row in [-1.0, 1.0] {
                        let off = along * k + across * (row * 0.018);
                        let much = if k.abs() < 0.05 { units + 3 } else { units };
                        self.stain(splat, off, faces, much, false, when, rng);
                    }
                }
            }
            Weapon::Mace => {
                let radius = 0.12 * size;
                for a in steps(radius, 0.028) {
                    for b in steps(radius, 0.028) {
                        let r = (a * a + b * b).sqrt();
                        if r > radius * (0.8 + rng.double() * 0.3) {
                            continue;
                        }
                        let much = if r < radius * 0.3 {
                            units + 3
                        } else if r < radius * 0.7 {
                            2
                        } else {
                            i32::from(rng.float() < 0.6)
                        };
                        if much > 0 {
                            self.stain(splat, side * a + up * b, faces, much, false, when, rng);
                        }
                    }
                }
                for _ in 0..6 {
                    let angle = rng.double() * std::f64::consts::TAU;
                    let r = radius * (1.2 + rng.double() * 0.6);
                    let off = side * (angle.cos() * r) + up * (angle.sin() * r);
                    self.stain(splat, off, faces, 1, false, when, rng);
                }
            }
            Weapon::Spear => {
                let tilt = rng.half() * 30f64.to_radians();
                let along = up * tilt.cos() + side * tilt.sin();
                let across = along.cross(dir).normalize();
                let half = 0.07 * size;
                for k in steps(half, 0.02) {
                    let width = 0.03 * size * (1.0 - k.abs() / (half + 1e-6));
                    let row = std::iter::successors(Some(-width), |w| Some(w + 0.02)).take_while(|w| *w <= width + 1e-6);
                    for w in row {
                        let much = if k.abs() < 0.03 && w.abs() < 0.02 { units + 3 } else { units };
                        self.stain(splat, along * k + across * w, faces, much, false, when, rng);
                    }
                }
                let mut k = 0.04;
                while k <= 0.04 + 0.12 * size {
                    let off = up * -k + side * (rng.half() * 0.015);
                    self.stain(splat, off, faces, 2, false, when, rng);
                    k += 0.025;
                }
            }
            Weapon::Arrow => {
                self.stain(splat, zero, faces, units + 3, true, when, rng);
                for _ in 0..3 {
                    let off = side * (rng.half() * 0.05) + up * (rng.half() * 0.05);
                    self.stain(splat, off, faces, 1, false, when, rng);
                }
            }
            _ => {
                for i in 0..java_round(3.0 * splat.size).max(1) {
                    let off = if i == 0 {
                        zero
                    } else {
                        side * (rng.half() * 0.3 * size) + up * (rng.half() * 0.3 * size)
                    };
                    self.blotch(splat, off, faces, units, when, rng);
                }
            }
        }
    }

    fn drop_splash(&mut self, splat: &Splat, faces: &[Face], when: When, rng: &mut dyn Rng) {
        let (at, d) = (splat.at, splat.dir);
        let Some(struck) = strike(at, d, faces, None) else { return };
        let radius = DROP_SPLASH_RADIUS * f64::from(splat.size.max(0.3));
        let len = d.x().hypot(d.z());
        let s = if len < 1e-6 { v3(1.0, 0.0, 0.0) } else { v3(-d.z() / len, 0.0, d.x() / len) };
        let o = v3(-s.z() * d.y(), s.z() * d.x() - s.x() * d.z(), s.x() * d.y());
        if o.length() < 1e-9 {
            return;
        }
        let o = o.normalize();
        let (colour, units) = (self.tint(splat), splat.units);
        let mut any = self.face(&faces[struck.face]).add(struck.px, units + 1, colour, when, rng);
        let turn = rng.double() * std::f64::consts::TAU;
        for ring in 1..=2 {
            let r = radius * f64::from(ring) / 2.0;
            for k in 0..DROP_RING {
                if ring == 2 && rng.float() > DROP_OUTER_CHANCE {
                    continue;
                }
                let a = turn
                    + (f64::from(k) + if ring == 2 { 0.5 } else { 0.0 }) * std::f64::consts::TAU / f64::from(DROP_RING);
                let from = at + s * (a.cos() * r) + o * (a.sin() * r);
                let Some(hit) = strike(from, d, faces, Some((struck.t, radius * DROP_SPLASH_DEPTH))) else { continue };
                let much = if ring == 1 { units } else { (units - 1).max(1) };
                any |= self.face(&faces[hit.face]).add(hit.px, much, colour, when, rng);
            }
        }
        self.strokes += u32::from(any);
    }

    fn carry(&mut self, splat: &Splat, faces: &[Face], when: When, rng: &mut dyn Rng) {
        let Some(struck) = strike(splat.at, splat.dir, faces, None) else { return };
        let colour = self.tint(splat);
        let film = splat.carried == CARRIED_FILM;
        let face = self.face(&faces[struck.face]);
        if film && face.depth_at(struck.px[0], struck.px[1]) > 0 {
            return;
        }
        if face.add(struck.px, if film { 1 } else { splat.carried }, colour, when, rng) {
            self.strokes += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stain(&mut self, splat: &Splat, off: V3, faces: &[Face], units: i32, wound: bool, when: When, rng: &mut dyn Rng) {
        let at = splat.at + off;
        let struck = strike(at, splat.dir, faces, None);
        let struck = struck.or_else(|| if wound { nearest(at, splat.dir, faces) } else { None });
        let Some(Struck { face, px, .. }) = struck else { return };
        let (f, colour) = (&faces[face], self.tint(splat));
        let canvas = self.face(f);
        let stuck = canvas.add(px, units, colour, when, rng);
        if wound {
            let (size, drawn) = ([canvas.pw, canvas.ph], canvas.drawn.clone());
            self.wound = Some(Wound { face: f.key, at: px, size, drawn });
        }
        self.strokes += u32::from(stuck);
    }

    fn blotch(&mut self, splat: &Splat, off: V3, faces: &[Face], units: i32, when: When, rng: &mut dyn Rng) {
        let Some(Struck { face, px: [cx, cy], .. }) = strike(splat.at + off, splat.dir, faces, None) else { return };
        let colour = self.tint(splat);
        let canvas = self.face(&faces[face]);
        let stuck = canvas.add([cx, cy], units, colour, when, rng);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx, dy) == (0, 0) || !canvas.inside(cx + dx, cy + dy) {
                    continue;
                }
                if rng.float() < if dx == 0 || dy == 0 { 0.7 } else { 0.35 } {
                    canvas.add([cx + dx, cy + dy], (units - 3).max(1), colour, when, rng);
                }
            }
        }
        self.strokes += u32::from(stuck);
    }

    /// More for the wound to bleed; false when there is none.
    pub fn seep(&mut self, units: i32) -> bool {
        if self.wound.is_some() {
            self.seep = (self.seep + units).min(MAX_DEPTH);
        }
        self.wound.is_some()
    }
    pub fn bleed(&mut self, when: When, rng: &mut dyn Rng) {
        let Some(w) = self.wound.as_ref().filter(|_| self.seep > 0) else { return };
        let [pw, ph] = w.size;
        let canvas = self.faces.entry(w.face).or_insert_with(|| Canvas::new(pw, ph, w.drawn.clone()));
        let at = [w.at[0].min(canvas.pw - 1), w.at[1].min(canvas.ph - 1)];
        canvas.add(at, self.seep, self.colour, when, rng);
        self.seep = 0;
    }

    /// Heavy blood runs down the body and drips off it.
    pub fn flow(&mut self, posed: &[Face], when: When, rng: &mut dyn Rng, runs: bool, drips: bool) {
        if !runs && !drips {
            return;
        }
        for f in posed {
            let Some(canvas) = self.faces.get(&f.key).filter(|c| c.count > 0) else { continue };
            let (pw, ph) = (canvas.pw, canvas.ph);
            if f.n.y() < f64::from(-0.7f32) {
                if !drips {
                    continue;
                }
                for y in 0..ph {
                    for x in 0..pw {
                        let Some(canvas) = self.faces.get_mut(&f.key) else { continue };
                        if canvas.depth_at(x, y) >= 2 && rng.float() < 0.08 {
                            let colour = canvas.take(x, y);
                            let share = |c: i32, n: i32| (f64::from(c) + 0.5) / f64::from(n);
                            self.let_go(f, f.at(share(x, pw), share(y, ph)), colour, posed, when, rng);
                        }
                    }
                }
                continue;
            }
            let Some([sx, sy]) = downhill(f, canvas).filter(|_| runs) else { continue };
            let order = |n: i32, step: i32| (0..n).map(move |i| if step > 0 { n - 1 - i } else { i });
            for y in order(ph, sy) {
                for x in order(pw, sx) {
                    let Some(canvas) = self.faces.get_mut(&f.key) else { continue };
                    if canvas.depth_at(x, y) < RUN_DEPTH || rng.float() > 0.6 {
                        continue;
                    }
                    let (mut nx, mut ny) = (x + sx, y + sy);
                    if rng.float() < 0.15 {
                        let aside = if rng.coin() { 1 } else { -1 };
                        if sy != 0 {
                            nx += aside;
                        } else {
                            ny += aside;
                        }
                    }
                    if canvas.inside(nx, ny) {
                        let colour = canvas.take(x, y);
                        canvas.add([nx, ny], 1, colour, when, rng);
                    } else {
                        self.over_edge(f, [pw, ph], [x, y], [nx, ny], posed, when, rng, drips);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn over_edge(
        &mut self,
        f: &Face,
        [pw, ph]: [i32; 2],
        [x, y]: [i32; 2],
        [nx, ny]: [i32; 2],
        posed: &[Face],
        when: When,
        rng: &mut dyn Rng,
        drips: bool,
    ) {
        let share = |c: i32, n: i32| ((f64::from(c) + 0.5) / f64::from(n)).clamp(0.0, 1.0);
        let edge = f.at(share(nx, pw), share(ny, ph));
        let beside = posed.iter().filter(|o| !std::ptr::eq(*o, f) && o.cube == f.cube).find_map(|o| {
            let [a, b, off] = o.locate(edge)?;
            let near = -0.05..=1.05;
            (off.abs() <= 0.02 && near.contains(&a) && near.contains(&b) && o.n.y() <= f64::from(0.7f32))
                .then(|| (o, o.pixel(a, b)))
        });
        if beside.is_none() && !drips {
            return;
        }
        let Some(colour) = self.faces.get_mut(&f.key).map(|c| c.take(x, y)) else { return };
        match beside {
            Some((o, px)) => {
                self.face(o).add(px, 1, colour, when, rng);
            }
            None => self.let_go(f, edge, colour, posed, when, rng),
        }
    }

    /// A drop off the body, or onto the part of it below.
    fn let_go(&mut self, from: &Face, at: V3, colour: i32, posed: &[Face], when: When, rng: &mut dyn Rng) {
        let below = at + v3(0.0, -0.06, 0.0);
        let Some(cube) = cube_around(below, from.cube, posed) else {
            self.drips.push((at, colour));
            return;
        };
        let mut best: Option<(f64, &Face, [i32; 2])> = None;
        for o in posed.iter().filter(|o| o.cube == cube && o.n.y().abs() <= f64::from(0.7f32)) {
            let Some([a, b, off]) = o.locate(below) else { continue };
            if best.as_ref().is_none_or(|b| off.abs() < b.0) {
                best = Some((off.abs(), o, o.pixel(a.clamp(0.0, 1.0), b.clamp(0.0, 1.0))));
            }
        }
        if let Some((_, o, px)) = best {
            self.face(o).add(px, 1, colour, when, rng);
        }
    }

    pub fn age(&mut self, now: i32, atlas: &mut Atlas) {
        let wash = self.wash;
        self.faces.retain(|_, f| {
            let gone = f.age(now, wash) || now - f.last_seen > 20 * 60;
            if gone {
                f.dispose(atlas);
            }
            !gone
        });
    }
    pub fn dispose(&mut self, atlas: &mut Atlas) {
        for (_, mut f) in self.faces.drain() {
            f.dispose(atlas);
        }
        self.pending.clear();
        self.drips.clear();
    }
}
