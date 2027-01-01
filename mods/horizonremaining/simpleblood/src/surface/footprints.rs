//! `Footprints.java` and `Wading.java`: feet that carry blood on, and what they splash up.

use std::collections::{HashMap, HashSet};

use super::geom::Dir;
use super::tile::{FOREVER, Id, Ink};
use super::{Surfaces, World};
use crate::config::Config;
use crate::kinds::java_round;
use crate::vec::{Rng, V3, v3};

pub(super) const LEG_SWING: f32 = 0.6662;
const GOLEM_SWING: f32 = (std::f64::consts::PI / 6.5) as f32;
const LANDING: f64 = 0.2;
const TRAMPLE: f32 = 0.10;
const MAX_SPLASH: i32 = 6;
const SPRINT: f64 = 0.28;
const SLAM: f64 = 0.6;

type Cell = [i32; 2];

/// Somebody on foot, as a tick finds them.
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub id: i32,
    pub pos: V3,
    pub width: f32,
    pub height: f32,
    pub player: bool,
    pub grounded: bool,
    /// In water or in lava.
    pub bathing: bool,
    /// `yBodyRot`
    pub yaw: f32,
    /// `walkAnimation`: position and speed.
    pub walk: f32,
    pub speed: f32,
    /// How far the camera's bob has walked, of the player's own eyes.
    pub own_view: Option<f32>,
}

#[derive(Debug, Default)]
struct Feet {
    last: V3,
    step: Option<i32>,
    wet: f32,
    colour: i32,
    powder: bool,
    seen: i32,
    squelch: i32,
    airborne: bool,
    falling: f32,
    own_view: bool,
}

/// A splashed drop's landing, reckoned as it flies.
#[derive(Debug)]
struct Splash {
    tick: i32,
    at: V3,
    colour: i32,
    born: i32,
    life: i32,
}

/// `BloodSounds.squelch`
#[derive(Clone, Copy, Debug)]
pub struct Squelch {
    pub at: V3,
    pub wetness: f32,
    pub tacky: bool,
    pub snow: bool,
}

/// What a tick of the feet asks of the game.
#[derive(Debug, Default)]
pub struct Steps {
    pub squelches: Vec<Squelch>,
    /// Drops thrown up: from where, how fast, their colour.
    pub drops: Vec<(V3, V3, i32)>,
    /// `MobBlood.steppedIn`: who, where, the colour and how many pixels.
    pub stepped: Vec<(i32, V3, i32, i32)>,
}

#[derive(Debug, Default)]
pub struct Footprints {
    feet: HashMap<i32, Feet>,
    splashes: Vec<Splash>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gait {
    /// Width and length of the sole.
    pub(super) sole: Cell,
    quadruped: bool,
    pub(super) side: f64,
    hind: f64,
    front: f64,
    leg: f64,
    swing: f32,
}

/// `humanoid`
pub(super) fn humanoid(res: i32) -> Gait {
    let sole = if res < 16 { [2, 2] } else { [3, 4] };
    Gait { sole, quadruped: false, side: 0.12, hind: 0.0, front: 0.0, leg: 0.75, swing: LEG_SWING }
}

fn gait(o: &Walker, res: i32) -> Gait {
    let (w, h) = (o.width, o.height);
    let two = |sole: Cell, side: f64, leg: f64, swing: f32| Gait {
        sole,
        quadruped: false,
        side,
        hind: 0.0,
        front: 0.0,
        leg,
        swing,
    };
    let f = |v: f32| f64::from(v);
    let mut g = if o.player || w <= 0.75 && h >= 1.4 {
        two([3, 4], 0.12, 0.75, LEG_SWING)
    } else if w < 0.45 {
        two([2, 2], f(w) * 0.2, f(h) * 0.4, LEG_SWING)
    } else if w >= 1.6 || w >= 0.85 && h < 2.0 || h < 1.4 {
        let side = if w < 0.7 { 2 } else if w < 1.2 { 3 } else { 4 };
        Gait {
            sole: [side; 2],
            quadruped: true,
            side: f(w) * 0.28,
            hind: f(w) * 0.42,
            front: f(w) * 0.38,
            leg: f(h) * 0.5,
            swing: LEG_SWING,
        }
    } else {
        let golem = w >= 1.2 && h >= 2.4;
        two([4, 5], f(w) * 0.22, f(h) * 0.4, if golem { GOLEM_SWING } else { LEG_SWING })
    };
    if res < 16 {
        g.sole = g.sole.map(|c| ((c + 1) / 2).max(1));
    }
    g
}

pub(super) fn reach(g: &Gait, speed: f32) -> f64 {
    let angle = (1.4 * f64::from(speed.max(0.0))).min(1.4);
    (g.leg * angle.sin() * 0.5).clamp(0.04, 0.45)
}

/// The pixels under a sole that looks along (fx, fz), the nearest of eight ways.
pub(super) fn rasterise(sole: Cell, fx: f64, fz: f64, grow: i32) -> Vec<Cell> {
    let sign = |v: f64| if v.abs() < 0.3827 { 0.0 } else { v.signum() };
    let (mut sx, sz) = (sign(fx), sign(fz));
    if sx == 0.0 && sz == 0.0 {
        sx = 1.0;
    }
    let diagonal = sx != 0.0 && sz != 0.0;
    let n = if diagonal { std::f64::consts::SQRT_2 } else { 1.0 };
    let (ux, uz) = (sx / n, sz / n);
    let (rx, rz) = (uz, -ux);
    let [width, length] = sole.map(|c| c + grow * 2);
    let shift = |c: i32| if !diagonal && c & 1 == 0 { 0.5 } else { 0.0 };
    let (sa, sb) = (shift(length), shift(width));
    let eps = if diagonal { 0.2 } else { 0.3 };
    let r = length.max(width);
    let mut out = Vec::new();
    for i in -r..=r {
        for j in -r..=r {
            let (x, z) = (f64::from(i), f64::from(j));
            let (a, b) = (x * ux + z * uz - sa, x * rx + z * rz - sb);
            if a.abs() <= f64::from(length - 1) / 2.0 + eps && b.abs() <= f64::from(width - 1) / 2.0 + eps {
                out.push([i, j]);
            }
        }
    }
    out
}

/// A dry foot prints fewer pixels, the outer ones go first.
pub(super) fn fade(cells: &[Cell], strength: f32, rng: &mut dyn Rng) -> Vec<Cell> {
    let want = java_round(cells.len() as f32 * strength.min(1.0)).max(1) as usize;
    let mut chosen = cells.to_vec();
    while chosen.len() > want {
        let (mut worst, mut score) = (0, -1.0);
        for (i, c) in chosen.iter().enumerate() {
            let s = f64::from(c[0] * c[0] + c[1] * c[1]) * (0.6 + rng.double());
            if s > score {
                (worst, score) = (i, s);
            }
        }
        chosen.remove(worst);
    }
    chosen
}

fn round_random(v: f32, rng: &mut dyn Rng) -> i32 {
    let n = v as i32;
    if rng.float() < v - n as f32 { n + 1 } else { n }
}

fn pick(weight: &[f64], total: f64, rng: &mut dyn Rng) -> usize {
    if total <= 0.0 {
        return rng.int(weight.len() as i32) as usize;
    }
    let mut x = rng.double() * total;
    for (i, w) in weight.iter().enumerate() {
        x -= w;
        if x < 0.0 {
            return i;
        }
    }
    weight.len() - 1
}

/// The ground about a foot: the tiles found so far this step.
#[derive(Default)]
pub(super) struct Ground(HashMap<[i32; 3], Option<Id>>);

impl Ground {
    /// `topTile`
    fn tile(&mut self, s: &mut Surfaces, w: &dyn World, p: V3, create: bool) -> Option<Id> {
        let key = p.plus(0.0, -0.02, 0.0).block();
        let known = self.0.get(&key).copied();
        let cached = known.flatten().filter(|id| s.tiles.contains_key(id));
        if let Some(id) = cached {
            let (x, y) = pixel(s, id, p);
            if s.tiles[&id].inside(x, y) {
                return cached;
            }
        } else if !create && known == Some(None) {
            return None;
        }
        let hit = s.shapes.trace(w, p.plus(0.0, 0.25, 0.0), p.plus(0.0, -0.45, 0.0));
        let found = hit
            .filter(|h| h.face == Dir::Up && (h.point.y() - p.y()).abs() < 0.35)
            .and_then(|h| s.tile_at(w, h.pos, h.face, h.on_paint, create))
            .filter(|id| s.tiles.get(id).is_some_and(|t| !t.custom && t.face == Dir::Up));
        if found.is_some() || cached.is_none() {
            self.0.insert(key, found);
        }
        found
    }
}

/// `hitPoint`, and the pixel there.
fn pixel(s: &Surfaces, id: Id, p: V3) -> (i32, i32) {
    let t = &s.tiles[&id];
    let on = v3(p.x(), t.o.y(), p.z());
    (t.pixel_x(on), t.pixel_y(on))
}

/// How a foot comes down.
#[derive(Clone, Copy)]
pub(super) struct Tread {
    pub(super) foot: V3,
    pub(super) vx: f64,
    pub(super) vz: f64,
    pub(super) impact: f64,
    /// A pixel's size.
    pub(super) ps: f64,
}

impl Tread {
    fn cell(&self, c: Cell) -> V3 {
        self.foot.plus(f64::from(c[0]) * self.ps, 0.0, f64::from(c[1]) * self.ps)
    }
}

impl Footprints {
    pub fn clear(&mut self) {
        self.feet.clear();
        self.splashes.clear();
    }
    /// `washAround`: `at` finds who is where.
    pub fn wash_around(&mut self, centre: V3, radius: f64, at: impl Fn(i32) -> Option<V3>) {
        for (id, feet) in &mut self.feet {
            if at(*id).is_some_and(|p| p.distance_sqr(centre) <= radius * radius) {
                feet.wet = 0.0;
            }
        }
    }
    /// Whether a tick needs to know who walks where.
    pub fn wants(&self, s: &Surfaces) -> bool {
        s.s.enabled && (s.s.footprints || s.s.wading) && !(s.tiles.is_empty() && self.feet.is_empty())
    }

    pub fn tick(&mut self, s: &mut Surfaces, w: &dyn World, config: &Config, walkers: &[Walker]) -> Steps {
        let mut out = Steps::default();
        self.land(s, w);
        if !self.wants(s) {
            self.feet.clear();
            return out;
        }
        for o in walkers {
            self.step(s, w, config, o, &mut out);
        }
        let now = s.now;
        if now & 63 == 0 {
            self.feet.retain(|_, f| now - f.seen <= 100);
        }
        out
    }

    fn step(&mut self, s: &mut Surfaces, w: &dyn World, config: &Config, o: &Walker, out: &mut Steps) {
        let now = s.now;
        let feet = self.feet.entry(o.id).or_insert(Feet { last: o.pos, squelch: -100, ..Feet::default() });
        feet.seen = now;
        let moved = o.pos - feet.last;
        feet.last = o.pos;
        let (dx, dy, dz) = (moved.x(), moved.y(), moved.z());
        let far = dx.hypot(dz);
        let res = s.resolution();
        let gait = gait(o, res);

        let mut impact = 0.0;
        if !o.grounded {
            if dy.abs() > 4.0 {
                feet.falling = 0.0;
            } else if dy < 0.0 {
                feet.falling = feet.falling.max(-dy as f32);
            }
        } else {
            if feet.airborne {
                impact = f64::from(feet.falling);
            }
            feet.falling = 0.0;
        }
        feet.airborne = !o.grounded;
        let landed = impact > LANDING;

        let index = match o.own_view {
            Some(walked) => walked.floor() as i32,
            None => (f64::from(o.walk * gait.swing) / std::f64::consts::PI).floor() as i32,
        };
        let own_view = o.own_view.is_some();
        let mut stepped = false;
        if feet.step.is_none() || far > 4.0 || feet.own_view != own_view {
            feet.step = Some(index);
        } else if feet.step != Some(index) {
            feet.step = Some(index);
            stepped = o.grounded && far >= 0.002;
        }
        feet.own_view = own_view;
        if !stepped && !landed {
            return;
        }
        if o.bathing {
            feet.wet = 0.0;
            return;
        }

        let yaw = f64::from(o.yaw.to_radians());
        let forward = v3(-yaw.sin(), 0.0, yaw.cos());
        let right = v3(-forward.z(), 0.0, forward.x());
        let place = |side: f64, ahead: f64| o.pos + right * side + forward * ahead;
        let side = gait.side;
        let down: Vec<V3> = if landed && gait.quadruped {
            [side, -side].into_iter().flat_map(|s| [place(s, -gait.hind), place(s, gait.front)]).collect()
        } else if landed {
            vec![place(side, 0.0), place(-side, 0.0)]
        } else {
            let side = if index & 1 != 0 { side } else { -side };
            let reach = reach(&gait, o.speed);
            if gait.quadruped {
                vec![place(side, reach - gait.hind), place(-side, reach + gait.front)]
            } else {
                vec![place(side, reach)]
            }
        };

        let ps = 1.0 / f64::from(res);
        let (fx, fz) = (forward.x(), forward.z());
        let cells = rasterise(gait.sole, fx, fz, 0);
        let around = rasterise(gait.sole, fx, fz, 1);
        let mut ground = Ground::default();
        let max = s.s.footprint_steps as f32;
        for foot in down {
            let tread = Tread { foot, vx: dx, vz: dz, impact, ps };
            let (mut found, mut taken, mut colour, mut powder, mut ages) = (0, 0, 0, 0, 0.0f32);
            for c in &around {
                let p = tread.cell(*c);
                let Some(id) = ground.tile(s, w, p, false) else { continue };
                let (px, py) = pixel(s, id, p);
                let Some(t) = s.tiles.get_mut(&id) else { continue };
                let depth = t.wet_depth_at(px, py, now);
                if depth <= 0 {
                    continue;
                }
                if found == 0 {
                    colour = t.colour_at(px, py);
                }
                found += 1;
                powder += i32::from(t.powder_at(px, py));
                ages += t.age_at(px, py, now);
                if taken < 2 && depth >= 2 && t.scoop(px, py) {
                    taken += 1;
                }
            }
            if found > 0 {
                let before = feet.wet;
                feet.wet = max.min(feet.wet + max.min(found as f32 * 0.75));
                feet.colour = colour;
                feet.powder = powder * 2 > found;
                let mut squeezed = 0;
                if !feet.powder {
                    out.stepped.push((o.id, foot, colour, taken));
                    if s.s.wading {
                        let inner: HashSet<Cell> = cells.iter().copied().collect();
                        let mut rim = rasterise(gait.sole, fx, fz, 2);
                        rim.retain(|c| !inner.contains(c));
                        squeezed = wade(s, w, &mut ground, &tread, &cells, &rim, &mut |drops, from| {
                            splash(&mut self.splashes, config, now, drops, from, out);
                        });
                    }
                }
                let wetter = feet.wet > before + 0.5 && found >= 2;
                if (squeezed > 0 || landed || wetter) && now - feet.squelch > 4 {
                    feet.squelch = now;
                    out.squelches.push(Squelch {
                        at: foot,
                        wetness: ((found + squeezed) as f32 / 8.0 + impact as f32).min(1.0),
                        tacky: ages / found as f32 > 0.3,
                        snow: feet.powder,
                    });
                }
                continue;
            }
            if feet.wet <= 0.0 || !s.s.footprints {
                continue;
            }
            let strength = (feet.wet / max).min(1.0);
            feet.wet -= if gait.quadruped { 0.5 } else { 1.0 };
            let lifetime = if s.s.lasts_forever() { FOREVER } else { (s.s.lifetime_seconds * 20 / 2).max(40) };
            let ink = Ink { colour: feet.colour, now, lifetime, pattern: s.pattern(), share: 0.0 };
            for c in fade(&cells, strength, &mut s.rng) {
                let p = tread.cell(c);
                let Some(id) = ground.tile(s, w, p, true) else { continue };
                let (px, py) = pixel(s, id, p);
                s.paint_print(w, id, px, py, &ink, feet.powder);
            }
        }
    }

    /// `landSplashes`
    fn land(&mut self, s: &mut Surfaces, w: &dyn World) {
        if !s.s.enabled {
            self.splashes.clear();
        }
        let now = s.now;
        let mut ground = Ground::default();
        self.splashes.retain(|l| {
            if now < l.tick && l.tick - now < 200 {
                return true;
            }
            if let Some(id) = ground.tile(s, w, l.at, true) {
                let (x, y) = pixel(s, id, l.at);
                let ink = Ink { lifetime: s.lifetime(40), ..s.ink(l.colour) };
                s.carry_pixel(w, id, [x, y], &ink, [l.born, l.life], 0);
            }
            false
        });
    }
}

/// `splashInWorld`: the drops fly, and stain where they are reckoned to come down.
fn splash(all: &mut Vec<Splash>, config: &Config, now: i32, drops: Vec<(V3, V3)>, from: [i32; 3], out: &mut Steps) {
    let gravity = f64::from(0.04 * config.particle_gravity_multiplier());
    let drag = f64::from((1.0 - 0.02 * config.particle_drag_multiplier()).max(0.0));
    let [colour, born, life] = from;
    for (at, vel) in drops {
        out.drops.push((at, vel, colour));
        let floor = at.y() - 0.03;
        let (mut p, mut v, mut t) = (at, vel, 0);
        while t < 60 {
            v = v.plus(0.0, -gravity, 0.0) * drag;
            p = p + v;
            t += 1;
            if v.y() < 0.0 && p.y() <= floor {
                break;
            }
        }
        if all.len() < 512 {
            all.push(Splash { tick: now + t, at: v3(p.x(), floor, p.z()), colour, born, life });
        }
    }
}

/// `Wading.stepIn`: a foot into a puddle squeezes it out; how many pixels it moved.
pub(super) fn wade(
    s: &mut Surfaces,
    w: &dyn World,
    ground: &mut Ground,
    tread: &Tread,
    sole: &[Cell],
    rim: &[Cell],
    fly: &mut dyn FnMut(Vec<(V3, V3)>, [i32; 3]),
) -> i32 {
    let now = s.now;
    let trample = TRAMPLE * s.s.trample.max(0) as f32 / 100.0;
    let (mut pressed, mut displaced, mut colour) = (0i32, 0, 0);
    let (mut borns, mut lives) = (0i64, 0i64);
    let mut centre = None;
    for c in sole {
        let p = tread.cell(*c);
        let Some(id) = ground.tile(s, w, p, false) else { continue };
        let (px, py) = pixel(s, id, p);
        let Some((out, from)) = s.tiles.get_mut(&id).and_then(|t| t.tread(px, py, now, trample)) else { continue };
        pressed += 1;
        displaced += out;
        colour = from[0];
        borns += i64::from(from[1]);
        lives += i64::from(from[2]);
        if centre.is_none() || *c == [0, 0] {
            centre = Some(id);
        }
    }
    let Some(centre) = centre else { return 0 };
    let res = s.tiles.get(&centre).map_or(16, |t| t.res);
    let born = (borns / i64::from(pressed)) as i32;
    let life = (lives / i64::from(pressed)).max(1) as i32;
    let tacky = (now - born) as f32 / life as f32 > 0.3;
    let speed = tread.vx.hypot(tread.vz);
    let dir = if speed > 1.0e-4 { [tread.vx / speed, tread.vz / speed] } else { [0.0; 2] };
    let pace = (speed / SPRINT).min(1.0) as f32;
    let slam = (tread.impact.max(0.0) / SLAM).min(1.0) as f32;
    if displaced == 0 {
        if s.s.wakes {
            wake(s, w, ground, tread.foot, res, 0, pace, slam);
        }
        return 0;
    }

    let most = MAX_SPLASH + java_round(MAX_SPLASH as f32 * slam);
    let share = if tacky {
        0.0
    } else {
        (0.12 + 0.45 * pace + 0.6 * slam).min(0.85) * s.s.wade_splash.max(0) as f32 / 100.0
    };
    let mut flying = most.min(displaced.min(round_random(displaced as f32 * share, &mut s.rng)));
    let smear = if pace < 0.15 {
        0
    } else {
        round_random((displaced - flying) as f32 * 0.5 * pace * (1.0 - slam), &mut s.rng)
    };
    let ring = displaced - flying - smear;

    let k = 2.5 * f64::from(pace) * (1.0 - 0.7 * f64::from(slam));
    let len = |r: &Cell| f64::from(r[0] * r[0] + r[1] * r[1]).sqrt();
    let along = |r: &Cell| f64::from(r[0]) * dir[0] + f64::from(r[1]) * dir[1];
    let weight: Vec<f64> = rim
        .iter()
        .map(|r| {
            let cos = if len(r) > 0.0 { along(r) / len(r) } else { 0.0 };
            (0.3 + k * cos).max(0.0) / len(r).max(1.0)
        })
        .collect();
    let total: f64 = weight.iter().sum();

    let from = [born, life];
    let ink = Ink { lifetime: s.lifetime(40), ..s.ink(colour) };
    let put = |s: &mut Surfaces, ground: &mut Ground, c: Cell, thin: i32| {
        let p = tread.cell(c);
        let Some(id) = ground.tile(s, w, p, true) else { return false };
        let (x, y) = pixel(s, id, p);
        s.carry_pixel(w, id, [x, y], &ink, from, thin)
    };
    let mut lost = 0;
    if !rim.is_empty() {
        for _ in 0..ring {
            let r = rim[pick(&weight, total, &mut s.rng)];
            lost += i32::from(!put(s, ground, r, 0));
        }
    }
    if smear > 0 {
        let start = sole.iter().map(|c| along(c) + 1.0).fold(1.0, f64::max);
        let length = 2 + java_round(4.0 * pace);
        for _ in 0..smear {
            let far = start + f64::from(s.rng.int(length));
            let side = if s.rng.float() < 0.25 { if s.rng.int(2) != 0 { 1.0 } else { -1.0 } } else { 0.0 };
            let round = |v: f64| (v + 0.5).floor() as i32;
            let c = [round(dir[0] * far - dir[1] * side), round(dir[1] * far + dir[0] * side)];
            lost += i32::from(!put(s, ground, c, 1));
        }
    }

    flying += lost.min(most - flying);
    if flying > 0 && !rim.is_empty() {
        let (pace, slam) = (f64::from(pace), f64::from(slam));
        let mut drops = Vec::new();
        for _ in 0..flying {
            let r = rim[pick(&weight, total, &mut s.rng)];
            let far = len(&r).max(0.5);
            let out = 0.03 + 0.04 * s.rng.double() + 0.05 * pace + 0.06 * slam;
            let up = 0.035 + (0.025 + 0.035 * pace + 0.08 * slam) * s.rng.double();
            let across = |i: usize| f64::from(r[i]) / far * out + dir[i] * speed * 0.5;
            drops.push((tread.cell(r).plus(0.0, 0.03, 0.0), v3(across(0), up, across(1))));
        }
        fly(drops, [colour, born, life]);
    }
    if s.s.wakes {
        wake(s, w, ground, tread.foot, res, displaced, pace, slam);
    }
    displaced
}

#[allow(clippy::too_many_arguments)]
fn wake(s: &mut Surfaces, w: &dyn World, ground: &mut Ground, foot: V3, res: i32, displaced: i32, pace: f32, slam: f32) {
    let strength = (0.55 + 0.04 * displaced as f32 + 0.1 * pace + 0.4 * slam).min(1.0);
    let reach = (6.0 + 6.0 * slam) * res as f32 / 16.0;
    let r = f64::from(reach / res as f32);
    let mut seen = Vec::new();
    for i in -1..=1 {
        for j in -1..=1 {
            let Some(id) = ground.tile(s, w, foot.plus(f64::from(i) * r, 0.0, f64::from(j) * r), false) else { continue };
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let (x, y) = pixel(s, id, foot);
            let now = s.now;
            if let Some(t) = s.tiles.get_mut(&id) {
                t.add_wake(x, y, now, strength, reach);
            }
        }
    }
}
