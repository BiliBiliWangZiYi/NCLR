//! `CanvasTile.java` as far as one tile goes, and `Slope.java`. What crosses to other tiles is
//! in `flow.rs`.

use std::collections::{HashMap, HashSet};

use super::Atlas;
use super::geom::{Aabb, Dir, round};
use crate::kinds::{java_round, mix};
use crate::vec::{JRandom, Rng, V3, v3};

pub const EMPTY: u8 = 0;
pub const DARK: u8 = 1;
pub const BASE: u8 = 2;
pub const LIGHT: u8 = 3;
pub const TONE_FACTOR: [f32; 4] = [0.0, 0.87, 1.0, 1.28];
pub const MAX_DEPTH: u8 = 6;
pub const SPREAD_DEPTH: i32 = 3;
pub const OVERFLOW_REACH: usize = 64;
pub const RIPPLE_TICKS: i32 = 22;
pub const FOREVER: i32 = i32::MAX;
pub const FOREVER_BIT: i32 = 1 << 30;
const FOREVER_CURVE_TICKS: i32 = crate::config::SurfaceSettings::LIFETIME_MAX_SECONDS * 20;
const FOREVER_HOLD: f32 = 0.72;
const HOLD_REDRAW_TICKS: i32 = 40;
const WASHED_FOREVER_LIFE_TICKS: i32 = 60 * 20;
const WET_WHILE: f32 = 0.5;

pub type Id = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub pos: [i32; 3],
    pub face: Dir,
    pub part: i32,
}

/// `Slope.java`: how a face that has turned lies now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slope {
    along: f64,
    down: f64,
    out: f64,
    turned: bool,
}

impl Slope {
    const DRIPS: f64 = 0.5;
    const SLIDES: f64 = 0.34;
    const STILL: f64 = 0.1;

    pub fn new(uy: f64, vy: f64, ny: f64, rest: [f64; 3]) -> Self {
        Self {
            along: -uy,
            down: -vy,
            out: -ny,
            turned: (uy - rest[0]).abs() + (vy - rest[1]).abs() + (ny - rest[2]).abs() > Self::STILL,
        }
    }
    pub fn turned(self) -> bool {
        self.turned
    }
    pub fn drips(self) -> bool {
        self.out > Self::DRIPS
    }
    pub fn slides(self) -> bool {
        !self.drips() && self.along.hypot(self.down) > Self::SLIDES
    }
    fn step(self, part: f64) -> f64 {
        let most = self.along.abs().max(self.down.abs());
        if most < 1.0e-9 { 0.0 } else { part / most }
    }
    pub fn step_u(self) -> f64 {
        self.step(self.along)
    }
    pub fn step_v(self) -> f64 {
        self.step(self.down)
    }
}

/// `CanvasTile.Lifted`
#[derive(Clone, Copy, Debug)]
pub struct Lifted {
    pub px: i32,
    pub py: i32,
    pub tone: u8,
    pub depth: u8,
    pub rgb: i32,
    pub born: i32,
    pub life: i32,
    pub thin: u8,
    pub powder: bool,
}

/// What a stroke is painted with.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub colour: i32,
    pub now: i32,
    pub lifetime: i32,
    pub pattern: bool,
    /// `landingShare`: how much of its life it has behind it as it lands.
    pub share: f32,
}

/// `[cx, cy, tick, strength * 1000, reach * 10]`
pub type Ripple = [i32; 5];

/// `CanvasTile.fallingSnapshot`: x, y, colour, depth, powder, life behind it in thousandths
pub type Snap = (i32, i32, i32, i32, bool, i32);

/// `SavedTile.Pixels`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedPixels {
    pub index: Vec<i16>,
    pub tone: Vec<u8>,
    pub depth: Vec<u8>,
    pub thin: Vec<u8>,
    pub flags: Vec<u8>,
    pub rgb: Vec<i32>,
    pub elapsed: Vec<i32>,
    pub life: Vec<i32>,
}
pub const POWDER: u8 = 1;

#[derive(Clone, Debug)]
pub struct CanvasTile {
    pub key: Key,
    pub pos: [i32; 3],
    pub face: Dir,
    pub state: u32,
    pub custom: bool,
    pub n: V3,
    pub mask: Option<Vec<bool>>,
    /// The holes of its texture, finer than its own pixels: width, height, what is there.
    pub cut: Option<(i32, i32, Vec<bool>)>,
    pub made_detailed: bool,
    pub twin: Option<Id>,
    /// The hinge a lid or banner turns on: a point and an axis.
    pub sway: Option<(V3, V3)>,
    pub slope: Option<Slope>,
    pub turning: bool,
    pub turn_drips: i32,
    pub turn_pours: i32,
    pub sizzled: bool,
    pub propagating: bool,
    pub o: V3,
    pub u: V3,
    pub v: V3,
    pub w: f64,
    pub h: f64,
    pub pw: i32,
    pub ph: i32,
    pub res: i32,
    pub tone: Vec<u8>,
    pub base_tone: Vec<u8>,
    pub depth: Vec<u8>,
    pub rgb: Vec<i32>,
    pub born: Vec<i32>,
    pub life: Vec<i32>,
    pub thin: Vec<u8>,
    pub powder: Vec<bool>,
    pub count: i32,
    pub exposed_mask: i32,
    pub active: bool,
    pub reshade: bool,
    pub seams: i32,
    pub slot: i32,
    pub dirty: bool,
    pub last_touched: i32,
    pub light: (u8, u8),
    pub light_tick: i32,
    pub on_see_through: bool,
    pub glow: i32,
    /// The block a piston moves here, and whether the tile rides on it.
    pub mover: Option<bool>,
    pub ripples: Vec<Ripple>,
}

fn side(length: f64, res: i32) -> i32 {
    round(length * f64::from(res)).clamp(1, Atlas::TILE)
}

pub fn life_for(lifetime: i32, rng: &mut JRandom) -> i32 {
    let jitter = 0.8 + rng.float() * 0.4;
    if !lasts_forever(lifetime) {
        return (lifetime as f32 * jitter) as i32;
    }
    let curve = if lifetime == FOREVER { FOREVER_CURVE_TICKS } else { lifetime & !FOREVER_BIT };
    FOREVER_BIT | (curve as f32 * jitter) as i32
}
pub fn lasts_forever(lifetime: i32) -> bool {
    lifetime & FOREVER_BIT != 0
}

pub fn neighbour(x: i32, y: i32, d: i32) -> (i32, i32) {
    match d {
        0 => (x + 1, y),
        1 => (x - 1, y),
        2 => (x, y + 1),
        _ => (x, y - 1),
    }
}

pub fn clamp_pixel(v: i32, max: i32) -> i32 {
    if v < 0 { 0 } else { v.min(max - 1) }
}

impl CanvasTile {
    #[allow(clippy::too_many_arguments)]
    fn blank(key: Key, face: Dir, state: u32, o: V3, u: V3, v: V3, n: V3, w: f64, h: f64, res: i32, now: i32, pw: i32, ph: i32) -> Self {
        let cells = (pw * ph) as usize;
        Self {
            key,
            pos: key.pos,
            face,
            state,
            custom: false,
            n,
            mask: None,
            cut: None,
            made_detailed: true,
            twin: None,
            sway: None,
            slope: None,
            turning: false,
            turn_drips: 0,
            turn_pours: 0,
            sizzled: false,
            propagating: false,
            o,
            u,
            v,
            w,
            h,
            pw,
            ph,
            res,
            tone: vec![EMPTY; cells],
            base_tone: vec![BASE; cells],
            depth: vec![0; cells],
            rgb: vec![0; cells],
            born: vec![0; cells],
            life: vec![0; cells],
            thin: vec![0; cells],
            powder: vec![false; cells],
            count: 0,
            exposed_mask: 0,
            active: false,
            reshade: false,
            seams: 0,
            slot: -1,
            dirty: false,
            last_touched: now,
            light: (0, 0),
            light_tick: -100,
            on_see_through: false,
            glow: 0,
            mover: None,
            ripples: Vec::new(),
        }
    }

    /// A tile on a plane of its own: a sign, a cross model, a slanted face.
    #[allow(clippy::too_many_arguments)]
    pub fn plane(key: Key, state: u32, o: V3, u: V3, v: V3, w: f64, h: f64, res: i32, now: i32, mask: Option<Vec<bool>>, pw: i32, ph: i32) -> Self {
        let (pw, ph) = (pw.clamp(1, Atlas::TILE), ph.clamp(1, Atlas::TILE));
        let mut tile = Self::blank(key, Dir::Up, state, o, u, v, u.cross(v).normalize(), w, h, res, now, pw, ph);
        tile.custom = true;
        tile.mask = mask.filter(|m| m.len() == tile.tone.len());
        tile
    }

    /// A tile on one side of a box of the block.
    pub fn boxed(key: Key, face: Dir, state: u32, b: &Aabb, res: i32, now: i32) -> Self {
        let at = V3::of(key.pos);
        let (lo, hi) = (at + V3(b.min), at + V3(b.max));
        let (sx, sy, sz) = (b.size(0), b.size(1), b.size(2));
        let down = v3(0.0, -1.0, 0.0);
        let (o, u, v, w, h) = match face {
            Dir::Up => (v3(lo.x(), hi.y(), lo.z()), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), sx, sz),
            Dir::Down => (v3(lo.x(), lo.y(), hi.z()), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), sx, sz),
            Dir::North => (v3(hi.x(), hi.y(), lo.z()), v3(-1.0, 0.0, 0.0), down, sx, sy),
            Dir::South => (v3(lo.x(), hi.y(), hi.z()), v3(1.0, 0.0, 0.0), down, sx, sy),
            Dir::West => (v3(lo.x(), hi.y(), lo.z()), v3(0.0, 0.0, 1.0), down, sz, sy),
            Dir::East => (v3(hi.x(), hi.y(), hi.z()), v3(0.0, 0.0, -1.0), down, sz, sy),
        };
        Self::blank(key, face, state, o, u, v, face.vec(), w, h, res, now, side(w, res), side(h, res))
    }

    /// The same blood `by` blocks further, for a tile a piston carries.
    pub fn moved(&self, key: Key, by: V3) -> Self {
        Self {
            key,
            pos: key.pos,
            sway: self.sway.map(|(p, a)| (p + by, a)),
            o: self.o + by,
            twin: None,
            slope: None,
            turning: false,
            turn_drips: 0,
            turn_pours: 0,
            sizzled: false,
            active: false,
            reshade: false,
            seams: 0,
            slot: -1,
            dirty: true,
            light_tick: -100,
            on_see_through: false,
            mover: None,
            ripples: Vec::new(),
            ..self.clone()
        }
    }

    pub fn cell(&self, px: i32, py: i32) -> usize {
        (py * self.pw + px) as usize
    }
    pub fn xy(&self, i: usize) -> (i32, i32) {
        (i as i32 % self.pw, i as i32 / self.pw)
    }
    /// The world point at a part of the way across and down.
    pub fn at(&self, fu: f64, fv: f64) -> V3 {
        self.o + self.u * fu + self.v * fv
    }
    pub fn pixel_center(&self, px: i32, py: i32) -> V3 {
        self.at(
            (f64::from(px) + 0.5) / f64::from(self.pw) * self.w,
            (f64::from(py) + 0.5) / f64::from(self.ph) * self.h,
        )
    }
    pub fn pixel_x(&self, p: V3) -> i32 {
        ((p - self.o).dot(self.u) / self.w * f64::from(self.pw)).floor() as i32
    }
    pub fn pixel_y(&self, p: V3) -> i32 {
        ((p - self.o).dot(self.v) / self.h * f64::from(self.ph)).floor() as i32
    }
    /// The pixel under a point, held to the tile.
    pub fn pixel(&self, p: V3) -> (i32, i32) {
        (clamp_pixel(self.pixel_x(p), self.pw), clamp_pixel(self.pixel_y(p), self.ph))
    }
    pub fn center(&self) -> V3 {
        self.o + (self.u * self.w + self.v * self.h) * 0.5
    }
    pub fn inside(&self, px: i32, py: i32) -> bool {
        px >= 0 && py >= 0 && px < self.pw && py < self.ph
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn depth_at(&self, px: i32, py: i32) -> i32 {
        if self.inside(px, py) { i32::from(self.depth[self.cell(px, py)]) } else { 0 }
    }
    pub fn colour_at(&self, px: i32, py: i32) -> i32 {
        let i = self.cell(px, py);
        if self.tone[i] == EMPTY { 0 } else { self.rgb[i] }
    }
    pub fn filled(&self, px: i32, py: i32) -> bool {
        self.inside(px, py) && self.tone[self.cell(px, py)] != EMPTY
    }
    pub fn span(&self, i: usize) -> i32 {
        self.life[i] & !FOREVER_BIT
    }
    pub fn forever(&self, i: usize) -> bool {
        self.life[i] & FOREVER_BIT != 0
    }
    pub fn age_at(&self, px: i32, py: i32, now: i32) -> f32 {
        if !self.inside(px, py) {
            return 0.0;
        }
        let i = self.cell(px, py);
        (now - self.born[i]) as f32 / self.span(i).max(1) as f32
    }
    pub fn wet_depth_at(&self, px: i32, py: i32, now: i32) -> i32 {
        if !self.inside(px, py) {
            return 0;
        }
        let i = self.cell(px, py);
        if self.tone[i] == EMPTY || self.thin[i] != 0 || (now - self.born[i]) as f32 > self.span(i) as f32 * 0.55 {
            return 0;
        }
        i32::from(self.depth[i])
    }
    pub fn powder_at(&self, px: i32, py: i32) -> bool {
        self.inside(px, py) && self.powder[self.cell(px, py)]
    }
    pub fn scoop(&mut self, px: i32, py: i32) -> bool {
        if !self.inside(px, py) {
            return false;
        }
        let i = self.cell(px, py);
        if self.tone[i] == EMPTY || self.depth[i] < 2 {
            return false;
        }
        self.take_unit(i);
        true
    }
    /// Presses the blood under a foot flat; what it squeezed out, and the blood it came from.
    pub fn tread(&mut self, px: i32, py: i32, now: i32, trample: f32) -> Option<(i32, [i32; 3])> {
        if !self.inside(px, py) {
            return None;
        }
        let i = self.cell(px, py);
        if self.tone[i] == EMPTY || self.powder[i] || (now - self.born[i]) as f32 > self.span(i) as f32 * 0.55 {
            return None;
        }
        let from = [self.rgb[i], self.born[i], self.life[i]];
        let out = (i32::from(self.depth[i]) - 1).max(0);
        self.depth[i] = 1;
        self.born[i] -= java_round(self.span(i) as f32 * trample);
        self.dirty = true;
        self.active = true;
        self.last_touched = now;
        Some((out, from))
    }
    pub fn paintable(&self, px: i32, py: i32) -> bool {
        self.inside(px, py) && self.mask.as_ref().is_none_or(|m| m[self.cell(px, py)])
    }
    pub fn apply_visibility(&mut self, visible: Option<Vec<bool>>) {
        if self.custom || visible.as_ref().is_some_and(|v| v.len() != self.tone.len()) {
            return;
        }
        if let Some(v) = &visible {
            for i in 0..self.tone.len() {
                if !v[i] && self.tone[i] != EMPTY {
                    self.tone[i] = EMPTY;
                    self.depth[i] = 0;
                    self.count -= 1;
                    self.dirty = true;
                }
            }
        }
        self.mask = visible;
    }
    pub fn faces_up(&self) -> bool {
        if self.custom { self.n.y() > 0.9 } else { self.face == Dir::Up }
    }
    /// A floor its blood can run on from, as the flow between tiles knows it.
    pub fn is_floor(&self) -> bool {
        !self.custom && self.face == Dir::Up
    }

    fn push_ripple(&mut self, ripple: Ripple) {
        if self.ripples.len() >= 3 {
            self.ripples.remove(0);
        }
        self.ripples.push(ripple);
        self.dirty = true;
    }
    pub fn add_ripple(&mut self, cx: i32, cy: i32, now: i32, units: i32) {
        if !self.faces_up() {
            return;
        }
        let area = self.pw * self.ph;
        if self.count < (area / 10).max(8) || units < (area / 24).max(2) {
            return;
        }
        let pool = (self.count as f32 / (area as f32 * 0.5)).min(1.0);
        let drop = (units as f32 / (area as f32 / 12.0)).min(1.0);
        let strength = pool * (0.5 + 0.5 * drop);
        let reach = (f64::from(self.count) / std::f64::consts::PI).sqrt() * 1.1 + 1.0;
        self.push_ripple([cx, cy, now, java_round(strength * 1000.0), round(reach * 10.0)]);
    }
    pub fn add_wake(&mut self, cx: i32, cy: i32, now: i32, strength: f32, reach: f32) {
        if self.faces_up() && self.count != 0 {
            self.push_ripple([cx, cy, now, java_round(strength.min(1.0) * 1000.0), java_round(reach * 10.0)]);
        }
    }

    fn life_share(&self, i: usize, now: i32) -> f32 {
        ((now - self.born[i]) as f32 / self.span(i).max(1) as f32).clamp(0.0, 1.0)
    }
    /// What falls when the block goes (`fallsWhenBroken`): dry blood does not.
    pub fn falling_snapshot(&self, now: i32) -> Vec<Snap> {
        (0..self.tone.len())
            .filter(|&i| self.tone[i] != EMPTY && (self.powder[i] || self.life_share(i, now) < WET_WHILE))
            .map(|i| {
                let (x, y) = self.xy(i);
                let share = round(f64::from(1000.0 * self.life_share(i, now)));
                (x, y, self.rgb[i], i32::from(self.depth[i]), self.powder[i], share)
            })
            .collect()
    }
    /// Cuts what is drawn along the holes of the texture.
    pub fn cut_to(&mut self, w: i32, h: i32, texels: Vec<bool>) {
        let fits = texels.len() == (w * h) as usize && w >= self.pw && h >= self.ph && w.max(h) <= Atlas::TILE;
        if fits && (w, h) != (self.pw, self.ph) {
            self.cut = Some((w, h, texels));
        }
    }
    /// How large its picture is.
    pub fn image_size(&self) -> (i32, i32) {
        self.cut.as_ref().map_or((self.pw, self.ph), |c| (c.0, c.1))
    }
    /// Its pixels as they are drawn.
    pub fn cut_out(&self, rgba: Vec<u8>) -> Vec<u8> {
        let Some((w, h, there)) = &self.cut else { return rgba };
        let mut out = vec![0; there.len() * 4];
        for i in 0..self.tone.len() {
            let (x, y) = self.xy(i);
            for fy in y * h / self.ph..(y + 1) * h / self.ph {
                for fx in x * w / self.pw..(x + 1) * w / self.pw {
                    let to = (fy * w + fx) as usize;
                    if there[to] {
                        out[to * 4..to * 4 + 4].copy_from_slice(&rgba[i * 4..i * 4 + 4]);
                    }
                }
            }
        }
        out
    }
    pub fn lift(&self) -> Vec<Lifted> {
        (0..self.tone.len())
            .filter(|&i| self.tone[i] != EMPTY)
            .map(|i| {
                let (px, py) = self.xy(i);
                Lifted {
                    px,
                    py,
                    tone: self.tone[i],
                    depth: self.depth[i],
                    rgb: self.rgb[i],
                    born: self.born[i],
                    life: self.life[i],
                    thin: self.thin[i],
                    powder: self.powder[i],
                }
            })
            .collect()
    }
    pub fn place(&mut self, l: &Lifted, px: i32, py: i32, now: i32) -> bool {
        if !self.paintable(px, py) {
            return false;
        }
        let i = self.cell(px, py);
        if self.tone[i] == EMPTY {
            self.count += 1;
            self.tone[i] = l.tone;
            self.depth[i] = l.depth;
            self.born[i] = l.born;
            self.life[i] = l.life;
            self.thin[i] = l.thin;
            self.powder[i] = l.powder;
            self.rgb[i] = l.rgb;
        } else {
            self.rgb[i] = mix::join(
                self.rgb[i],
                f32::from(self.depth[i]),
                l.rgb,
                f32::from(l.depth),
                mix::wetness(now, self.born[i], self.span(i)),
                self.spot(px, py, 0),
                self.spot(px, py, 1),
            );
            let total = self.depth[i] + l.depth;
            self.depth[i] = total.min(MAX_DEPTH);
            self.born[i] = self.born[i].max(l.born);
            for _ in MAX_DEPTH..total {
                if self.powder[i] {
                    break;
                }
                let Some(j) = self.room_for(i) else { break };
                self.overflow_into(j, i, now);
            }
        }
        self.dirty = true;
        self.active = !self.powder[i];
        self.last_touched = now;
        true
    }

    /// The nearest pixel that takes one more unit.
    pub fn room_for(&self, i: usize) -> Option<usize> {
        if self.tone[i] == EMPTY || self.powder[i] || self.depth[i] < MAX_DEPTH {
            return Some(i);
        }
        let mut queue = Vec::with_capacity(OVERFLOW_REACH);
        queue.push(i);
        let mut head = 0;
        while head < queue.len() {
            let (x, y) = self.xy(queue[head]);
            head += 1;
            for d in 0..4 {
                let (nx, ny) = neighbour(x, y, d);
                if !self.paintable(nx, ny) {
                    continue;
                }
                let j = self.cell(nx, ny);
                if queue.contains(&j) {
                    continue;
                }
                if self.tone[j] == EMPTY {
                    return Some(j);
                }
                if self.powder[j] {
                    continue;
                }
                if self.depth[j] < MAX_DEPTH {
                    return Some(j);
                }
                if queue.len() < OVERFLOW_REACH {
                    queue.push(j);
                }
            }
        }
        None
    }
    fn overflow_into(&mut self, to: usize, from: usize, now: i32) {
        if self.tone[to] == EMPTY {
            self.count += 1;
            self.tone[to] = self.tone[from];
            self.depth[to] = 1;
            self.born[to] = self.born[from];
            self.life[to] = self.life[from];
            self.thin[to] = self.thin[from];
            self.powder[to] = false;
            self.rgb[to] = self.rgb[from];
            return;
        }
        let (x, y) = self.xy(to);
        self.rgb[to] = mix::join(
            self.rgb[to],
            f32::from(self.depth[to]),
            self.rgb[from],
            1.0,
            mix::wetness(now, self.born[to], self.span(to)),
            self.spot(x, y, 0),
            self.spot(x, y, 1),
        );
        self.depth[to] += 1;
        self.born[to] = self.born[to].max(self.born[from]);
    }
    pub fn filled_neighbours(&self, px: i32, py: i32) -> usize {
        (0..4).map(|d| neighbour(px, py, d)).filter(|&(x, y)| self.filled(x, y)).count()
    }
    pub fn set_base_tones(&mut self, tones: Option<Vec<u8>>) {
        if let Some(tones) = tones.filter(|t| t.len() == self.base_tone.len()) {
            self.base_tone = tones;
        }
    }

    /// `paintThin` once the pixel is settled on this very tile.
    pub fn paint_here(&mut self, px: i32, py: i32, ink: &Ink, thin: i32, rng: &mut JRandom) {
        if !self.inside(px, py) {
            return;
        }
        let mut i = self.cell(px, py);
        if self.mask.as_ref().is_some_and(|m| !m[i]) {
            return;
        }
        i = self.room_for(i).unwrap_or(i);
        let (px, py) = self.xy(i);
        let mut mixed = ink.colour;
        if self.tone[i] == EMPTY {
            self.count += 1;
            self.depth[i] = 1;
            self.life[i] = life_for(ink.lifetime, rng);
            self.born[i] = ink.now - crate::kinds::java_round(ink.share * self.span(i) as f32);
        } else {
            mixed = mix::join(
                self.rgb[i],
                f32::from(self.depth[i]),
                ink.colour,
                1.0,
                mix::wetness(ink.now, self.born[i], self.span(i)),
                self.spot(px, py, 0),
                rng.float(),
            );
            self.depth[i] = (self.depth[i] + 1).min(MAX_DEPTH);
            if lasts_forever(ink.lifetime) && !self.forever(i) {
                self.life[i] = life_for(ink.lifetime, rng);
            }
            let span = self.span(i);
            let back = if ink.share > 0.25 { crate::kinds::java_round(ink.share * span as f32) } else { span / 4 };
            self.born[i] = self.born[i].max(ink.now - back);
        }
        self.thin[i] = thin.clamp(0, 3) as u8;
        self.powder[i] = false;
        self.tone[i] = if ink.pattern {
            // `Vec3i.hashCode`
            let [x, y, z] = self.pos;
            let pos = y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x);
            let hash = px.wrapping_mul(73_856_093) ^ py.wrapping_mul(19_349_663) ^ pos.wrapping_mul(83_492_791);
            if (hash as u32 >> 4).is_multiple_of(8) { DARK } else { BASE }
        } else {
            self.base_tone[i]
        };
        self.rgb[i] = mixed;
        self.dirty = true;
        self.active = true;
        self.last_touched = ink.now;
    }
    pub fn spot(&self, px: i32, py: i32, which: i32) -> f32 {
        let res = f64::from(self.res);
        let fu = (f64::from(px) + 0.5) * self.w / f64::from(self.pw);
        let fv = (f64::from(py) + 0.5) * self.h / f64::from(self.ph);
        let u = ((self.o.dot(self.u) + fu) * res).floor() as i32;
        let v = ((self.o.dot(self.v) + fv) * res).floor() as i32;
        let plane = round(self.o.dot(self.n) * res);
        let salt = (plane.wrapping_mul(31) + self.face as i32) * 2 + which;
        mix::spot(u, v, salt)
    }

    pub fn release_unit(&mut self, rng: &mut JRandom) -> Option<(i32, i32, i32)> {
        if self.count == 0 {
            return None;
        }
        let cells = self.tone.len();
        let start = rng.int(cells as i32) as usize;
        let i = (0..cells).map(|k| (start + k) % cells).find(|&i| self.tone[i] != EMPTY && !self.powder[i])?;
        let (x, y) = self.xy(i);
        let colour = self.rgb[i];
        self.take_unit(i);
        Some((x, y, colour))
    }
    fn wet_pool(&self, i: usize, now: i32) -> bool {
        self.tone[i] != EMPTY
            && !self.powder[i]
            && self.thin[i] == 0
            && (now - self.born[i]) as f32 <= self.span(i) as f32 * WET_WHILE
    }
    pub fn downhill_rim(&self, slope: Slope, now: i32, rng: &mut JRandom) -> Option<(i32, i32)> {
        if self.count == 0 {
            return None;
        }
        let (sx, sy) = (round(slope.step_u()).signum(), round(slope.step_v()).signum());
        let mut best = None;
        let mut most = f64::MIN;
        for i in 0..self.tone.len() {
            if !self.wet_pool(i, now) {
                continue;
            }
            let (x, y) = self.xy(i);
            if self.inside(x + sx, y + sy) {
                let n = self.cell(x + sx, y + sy);
                if self.tone[n] != EMPTY && self.thin[n] == 0 {
                    continue;
                }
            }
            let score = downhill(slope, x, y, rng);
            if score > most {
                most = score;
                best = Some((x, y));
            }
        }
        best
    }
    pub fn release_lowest(&mut self, slope: Slope, now: i32, rng: &mut JRandom) -> Option<(i32, i32, i32)> {
        if self.count == 0 {
            return None;
        }
        let mut best = None;
        let mut most = f64::MIN;
        for i in 0..self.tone.len() {
            if self.depth[i] < 2 || !self.wet_pool(i, now) {
                continue;
            }
            let (x, y) = self.xy(i);
            let score = downhill(slope, x, y, rng);
            if score > most {
                most = score;
                best = Some(i);
            }
        }
        let i = best?;
        let (x, y) = self.xy(i);
        let colour = self.rgb[i];
        self.take_unit(i);
        Some((x, y, colour))
    }

    pub fn liquid(&self, px: i32, py: i32) -> bool {
        self.inside(px, py) && {
            let i = self.cell(px, py);
            self.tone[i] != EMPTY && !self.powder[i]
        }
    }
    /// Every pixel of the pool a pixel belongs to.
    pub fn pool(&self, px: i32, py: i32) -> Vec<usize> {
        let mut seed = self.liquid(px, py).then(|| self.cell(px, py));
        if seed.is_none() {
            'near: for dy in -1..=1 {
                for dx in -1..=1 {
                    if (dx != 0 || dy != 0) && self.liquid(px + dx, py + dy) {
                        seed = Some(self.cell(px + dx, py + dy));
                        break 'near;
                    }
                }
            }
        }
        let Some(seed) = seed else { return Vec::new() };
        let mut seen = vec![false; self.tone.len()];
        seen[seed] = true;
        let mut queue = vec![seed];
        let mut head = 0;
        while head < queue.len() {
            let (x, y) = self.xy(queue[head]);
            head += 1;
            for d in 0..4 {
                let (nx, ny) = neighbour(x, y, d);
                if self.liquid(nx, ny) {
                    let j = self.cell(nx, ny);
                    if !seen[j] {
                        seen[j] = true;
                        queue.push(j);
                    }
                }
            }
        }
        queue
    }
    pub fn take_unit(&mut self, i: usize) {
        if self.tone[i] == EMPTY {
            return;
        }
        if self.depth[i] <= 1 {
            self.depth[i] = 0;
            self.tone[i] = EMPTY;
            self.count -= 1;
        } else {
            self.depth[i] -= 1;
        }
        self.dirty = true;
    }

    pub fn accelerate_aging(&mut self, ticks: i32, now: i32, water: bool) {
        for i in 0..self.born.len() {
            if self.tone[i] == EMPTY {
                continue;
            }
            if water && self.forever(i) {
                let span = self.span(i);
                let share = (now - self.born[i]) as f32 / span.max(1) as f32;
                self.life[i] =
                    java_round(WASHED_FOREVER_LIFE_TICKS as f32 * (span as f32 / FOREVER_CURVE_TICKS as f32)).max(1);
                self.born[i] = now - java_round(share * self.life[i] as f32);
            }
            self.born[i] -= ticks;
        }
        self.dirty = true;
    }
    /// Dries the tile on; true when it must be drawn anew.
    pub fn age(&mut self, now: i32, rng: &mut JRandom, forever_fresh: bool) -> bool {
        let mut changed = self.dirty;
        let mut alive = 0;
        for i in 0..self.tone.len() {
            if self.tone[i] == EMPTY {
                continue;
            }
            alive += 1;
            let forever = self.forever(i);
            let mut held = false;
            if forever {
                let hold = if forever_fresh { 0 } else { (self.span(i) as f32 * FOREVER_HOLD) as i32 };
                let over = now - self.born[i] - hold;
                if over > 0 {
                    self.born[i] += over;
                    held = true;
                    changed |= over > HOLD_REDRAW_TICKS;
                }
            }
            let share = (100 * i64::from(now - self.born[i]) / i64::from(self.span(i).max(1))) as i32;
            let sinks = self.depth[i] > 1 && share > if self.depth[i] > 2 { 50 } else { 70 };
            if held {
                if sinks {
                    self.depth[i] -= 1;
                    changed = true;
                }
                continue;
            }
            if share >= 100 {
                self.depth[i] = 0;
                self.tone[i] = EMPTY;
                alive -= 1;
                changed = true;
            } else if sinks {
                self.depth[i] -= 1;
                changed = true;
            } else if share > 60 && self.depth[i] == 1 && !forever && self.is_edge(i) && rng.int(100) < (share - 60) / 2 {
                self.depth[i] = 0;
                self.tone[i] = EMPTY;
                alive -= 1;
                changed = true;
            } else if share > 30 && (now + self.slot) & 63 == 0 {
                changed = true;
            }
        }
        self.count = alive;
        changed
    }
    fn is_edge(&self, i: usize) -> bool {
        let (x, y) = self.xy(i);
        let w = self.pw as usize;
        x == 0
            || y == 0
            || x == self.pw - 1
            || y == self.ph - 1
            || [i - 1, i + 1, i - w, i + w].iter().any(|&j| self.tone[j] == EMPTY)
    }
    /// Lets go of what lies more than one deep: how much, and the lowest pixel of it.
    pub fn settle_excess(&mut self, now: i32) -> Option<(i32, (i32, i32, i32))> {
        let mut excess = 0;
        let mut lowest = f64::MAX;
        let mut low = (0, 0, 0);
        for i in 0..self.tone.len() {
            if self.tone[i] == EMPTY || self.powder[i] || self.depth[i] <= 1 {
                continue;
            }
            if mix::wetness(now, self.born[i], self.span(i)) < 0.5 {
                continue;
            }
            excess += i32::from(self.depth[i]) - 1;
            self.depth[i] = 1;
            let (x, y) = self.xy(i);
            let height = self.pixel_center(x, y).y();
            if height < lowest {
                lowest = height;
                low = (x, y, self.rgb[i]);
            }
        }
        if excess == 0 {
            return None;
        }
        self.dirty = true;
        self.active = true;
        Some((excess, low))
    }

    pub fn save_pixels(&self, now: i32) -> SavedPixels {
        let mut out = SavedPixels::default();
        for i in 0..self.tone.len() {
            if self.tone[i] == EMPTY || !(self.forever(i) || now - self.born[i] < self.span(i)) {
                continue;
            }
            out.index.push(i as i16);
            out.tone.push(self.tone[i]);
            out.depth.push(self.depth[i]);
            out.thin.push(self.thin[i]);
            out.flags.push(if self.powder[i] { POWDER } else { 0 });
            out.rgb.push(self.rgb[i]);
            out.elapsed.push((now - self.born[i]).max(0));
            out.life.push(self.life[i]);
        }
        out
    }
    pub fn load_pixels(&mut self, p: &SavedPixels, now: i32) {
        let live = self.count > 0;
        for k in 0..p.index.len() {
            let i = p.index[k] as usize;
            if p.index[k] < 0 || i >= self.tone.len() || self.mask.as_ref().is_some_and(|m| !m[i]) || self.tone[i] != EMPTY {
                continue;
            }
            self.count += 1;
            self.tone[i] = p.tone[k];
            self.depth[i] = p.depth[k].min(MAX_DEPTH);
            self.thin[i] = p.thin[k];
            self.powder[i] = p.flags[k] & POWDER != 0;
            self.rgb[i] = p.rgb[k];
            self.born[i] = now.wrapping_sub(p.elapsed[k]);
            self.life[i] = p.life[k];
        }
        self.dirty = true;
        if !live {
            self.active = false;
        }
        self.last_touched = self.last_touched.max(now);
    }
    pub fn seam_signature(&self) -> i32 {
        let band = super::flow::HALO + 1;
        let mut hash = 1i32;
        for i in 0..self.tone.len() {
            let (x, y) = self.xy(i);
            if x >= band && y >= band && x < self.pw - band && y < self.ph - band {
                continue;
            }
            let cell = if self.tone[i] == EMPTY {
                0
            } else if self.powder[i] {
                7
            } else {
                i32::from(self.depth[i])
            };
            hash = hash.wrapping_mul(31).wrapping_add(cell);
        }
        hash
    }

    /// The world box around the tile.
    pub fn bounds(&self) -> Aabb {
        let corners = [self.at(0.0, 0.0), self.at(self.w, 0.0), self.at(0.0, self.h), self.at(self.w, self.h)];
        Aabb {
            min: std::array::from_fn(|i| corners.iter().map(|c| c.0[i]).fold(f64::MAX, f64::min)),
            max: std::array::from_fn(|i| corners.iter().map(|c| c.0[i]).fold(f64::MIN, f64::max)),
        }
    }
    /// Where its plane lies along the axis of `face`.
    pub fn plane_coord(&self, face: Dir) -> f64 {
        self.o.0[face.axis()]
    }
    pub fn same_plane(&self, other: &Self, face: Dir) -> bool {
        (self.plane_coord(face) - other.plane_coord(face)).abs() < 1.0e-3
    }
    /// How far a point lies off the tile's plane, along its normal.
    pub fn off(&self, p: V3) -> f64 {
        (p - self.o).dot(self.n)
    }
}

fn downhill(slope: Slope, x: i32, y: i32, rng: &mut JRandom) -> f64 {
    f64::from(x) * slope.step_u() + f64::from(y) * slope.step_v() + rng.double() * 0.25
}

/// The cells beside a blob, with how much of it each touches (`addCandidates`). Kept in the
/// order they are found: Java's map order is its hash order, which nothing depends on.
#[derive(Default)]
pub struct Candidates {
    pub cells: Vec<((i32, i32), i32)>,
    index: HashMap<(i32, i32), usize>,
}

impl Candidates {
    pub fn clear(&mut self) {
        self.cells.clear();
        self.index.clear();
    }
    pub fn beside(&mut self, tile: &CanvasTile, x: i32, y: i32, blob: &HashSet<(i32, i32)>) {
        for d in 0..4 {
            let c = neighbour(x, y, d);
            if blob.contains(&c) || self.index.contains_key(&c) || tile.inside(c.0, c.1) && !tile.paintable(c.0, c.1) {
                continue;
            }
            let touching = (0..4).filter(|&d| blob.contains(&neighbour(c.0, c.1, d))).count() as i32;
            self.index.insert(c, self.cells.len());
            self.cells.push((c, touching));
        }
    }
}
