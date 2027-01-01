//! `MobBlood`: blood on the bodies of mobs and players, and the pools under the dead.

pub mod anchors;
pub mod bullets;
pub mod coat;
pub mod face;

use std::collections::HashMap;

use crate::body::Body;
use crate::config::{self, Config};
use crate::hit::{HitContext, Weapon};
use crate::kinds::{BloodKind, java_round};
use crate::surface::geom::Dir;
use crate::surface::{Atlas, Hit, Surfaces, World};
use crate::vec::{JRandom, Rng, V3, v3};
use anchors::Anchors;
use bullets::Bullets;
use coat::{CARRIED_FILM, Coat, Splat};
use face::{Face, When};

const MAX_COATS: usize = 96;
const MAX_PENDING: usize = 48;
const MAX_CORPSES: usize = 64;
const MAX_BLED_OUT: usize = 256;
const SETTLE_TICKS: i32 = 60;
const GHOST_STILL: f64 = 0.02;
const GHOST_STILL_TICKS: i32 = 5;
const GHOST_GRACE: i32 = 2;
const MAX_BLEED_TICKS: i32 = 60;

/// An entity of the level, as the blood on it asks for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub pos: V3,
    pub height: f64,
    pub on_ground: bool,
    pub death_time: i32,
    pub dead: bool,
    /// Its eyes are under water; it is in water; in a cauldron's; in the rain.
    pub under_water: bool,
    pub in_water: bool,
    pub in_cauldron: bool,
    pub in_rain: bool,
}

/// `Corpse`
#[derive(Debug)]
struct Corpse {
    age: i32,
    colour: i32,
    pos: V3,
    width: f64,
    height: f64,
    /// The parts that lie on the floor.
    low: Vec<V3>,
    seed: Option<V3>,
    bled: i32,
    gone_for: i32,
    low_centre: Option<V3>,
    tick_centre: Option<V3>,
    still_ticks: i32,
}

/// A side of a body to draw: corners from the camera, their places in the shared texture.
#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub p: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub n: V3,
    /// The block light its glowing blood gives.
    pub glow: i32,
}

/// A drop that met a body: whose, where, which way, its colour, size and pixels.
#[derive(Clone, Copy, Debug)]
pub struct Landed {
    pub id: i32,
    pub at: V3,
    pub dir: V3,
    pub colour: i32,
    pub size: f32,
    pub carried: i32,
}

/// `MobBlood.catchesDrops`
pub fn catches_drops(config: &Config) -> bool {
    config.mob_coat.enabled && config.mob_coat.amount > 0
}

#[derive(Default)]
pub struct Mobs {
    coats: HashMap<i32, Coat>,
    corpses: HashMap<i32, Corpse>,
    bled_out: Vec<i32>,
    pub anchors: Anchors,
    pub bullets: Bullets,
    now: i32,
    rng: JRandom,
}

fn colour_of(body: &Body, rng: &mut dyn Rng) -> i32 {
    let rgb = body.colour(rng).cut();
    if body.glows() { rgb | crate::kinds::GLOW_BIT } else { rgb }
}

fn lifetime() -> i32 {
    config::get().mob_coat.lifetime_seconds.max(1) * 20
}

impl Mobs {
    pub fn has_coats(&self) -> bool {
        !self.coats.is_empty()
    }
    pub fn has(&self, id: i32) -> bool {
        self.coats.contains_key(&id)
    }
    /// Whether anything wants the faces of a mob as it is drawn.
    pub fn watching(&mut self, id: i32) -> bool {
        self.has(id) || self.anchors.wants(id) || self.corpses.contains_key(&id)
    }

    fn coat(&mut self, body: &Body) -> Option<&mut Coat> {
        if !self.has(body.id) {
            if self.coats.len() >= MAX_COATS {
                return None;
            }
            let colour = colour_of(body, &mut self.rng);
            self.coats.insert(body.id, Coat::new(colour));
        }
        self.coats.get_mut(&body.id)
    }

    /// `splat`: a hit, or the death.
    pub fn splat(&mut self, body: &Body, ctx: Option<&HitContext>, death: bool) {
        let config = config::get();
        if !config.mob_coat.enabled || !body.takes_blood() || body.kind() != BloodKind::Liquid || !body.stains() {
            return;
        }
        let now = self.now;
        if self.coat(body).is_none() {
            return;
        }
        let amount = config.mob_coat.amount.max(0) as f32 / 100.0;
        if amount <= 0.0 {
            return;
        }
        let damage = ctx.map_or(4.0, |c| c.damage);
        let size = (0.6 + damage / 10.0).clamp(0.5, 1.6) * amount * if death { 1.25 } else { 1.0 };
        let units = if death || damage >= 8.0 {
            4
        } else if damage >= 4.0 {
            3
        } else {
            2
        };
        let weapon = ctx.filter(|_| config.directional.weapon_flavour).map_or(Weapon::None, |c| c.style);
        let base = body.pos;
        let centre = base + v3(0.0, body.height * 0.55, 0.0);
        let splat = |at: V3, dir: V3, weapon: Weapon, share: f32| Splat {
            at: at - base,
            dir,
            weapon,
            size: size * share,
            units,
            made: now,
            colour: 0,
            drop: false,
            carried: 0,
        };
        let mut made = Vec::new();
        let rng = &mut self.rng;
        match ctx.and_then(|c| Some((c, c.direction?))) {
            Some((c, direction)) if c.weapon == Weapon::Explosion => {
                for _ in 0..3 {
                    let off = v3(rng.half() * 0.7, rng.half() * 0.6, rng.half() * 0.7);
                    let dir = (direction + off).normalize();
                    made.push(splat(centre - dir * (body.width * 0.5), dir, Weapon::None, 0.8));
                }
            }
            Some((c, direction)) if !matches!(weapon, Weapon::Explosion | Weapon::Fall) => {
                let at = c.wound.unwrap_or(centre - direction * (body.width * 0.5));
                if weapon == Weapon::Spear && (damage >= 5.0 || c.crit || death) {
                    let exit = c.exit(body);
                    made.push(splat(v3(exit.x(), at.y(), exit.z()), direction * -1.0, Weapon::None, 0.6));
                }
                made.push(splat(at, direction, weapon, 1.0));
            }
            _ => {
                for _ in 0..3 {
                    let a = rng.double() * std::f64::consts::TAU;
                    let dir = v3(a.cos(), -0.3 + rng.double() * 0.4, a.sin()).normalize();
                    made.push(splat(centre - dir * (body.width * 0.5), dir, Weapon::None, 0.7));
                }
            }
        }
        if let Some(coat) = self.coat(body) {
            coat.last_pos = Some(base);
            coat.pending.append(&mut made);
        }
    }

    /// `corpse`: it leaves a pool where it falls.
    pub fn corpse(&mut self, body: &Body) {
        let config = config::get();
        if !config.surfaces.enabled
            || !config.surfaces.corpse_pools
            || body.kind() != BloodKind::Liquid
            || !body.stains()
            || !body.leaves_pool()
            || self.bled_out.contains(&body.id)
            || self.corpses.len() >= MAX_CORPSES
            || self.corpses.contains_key(&body.id)
        {
            return;
        }
        let corpse = self.new_corpse(body);
        self.corpses.insert(body.id, corpse);
    }
    fn new_corpse(&mut self, body: &Body) -> Corpse {
        Corpse {
            age: 0,
            colour: colour_of(body, &mut self.rng),
            pos: body.pos,
            width: body.width,
            height: body.height,
            low: Vec::new(),
            seed: None,
            bled: 0,
            gone_for: 0,
            low_centre: None,
            tick_centre: None,
            still_ticks: 0,
        }
    }
    /// `poolNow`
    pub fn pool_now(&mut self, body: &Body, s: &mut Surfaces, w: &dyn World) {
        let config = config::get();
        if !config.surfaces.enabled || !config.surfaces.corpse_pools {
            return;
        }
        let mut c = self.new_corpse(body);
        c.settle(s, w);
        for i in 0..12 {
            c.bled = i;
            c.bleed(s, w, &mut self.rng);
        }
    }

    // ---- as a mob is drawn ----

    /// The faces of a mob's own model this frame.
    pub fn posed(&mut self, id: i32, faces: &[Face], seen: &Seen) {
        self.anchors.posed(id, faces);
        let Some(c) = self.corpses.get_mut(&id).filter(|_| !faces.is_empty()) else { return };
        if seen.death_time < 6 {
            return;
        }
        let floor = seen.pos.y();
        let mut low: HashMap<[i32; 2], V3> = HashMap::new();
        for p in faces.iter().flat_map(|f| f.w).filter(|p| p.y() <= floor + 0.35) {
            let cell = [p.x(), p.z()].map(|c| (c * 8.0).floor() as i32);
            low.entry(cell).or_insert(v3(p.x(), floor, p.z()));
        }
        if !low.is_empty() {
            c.low = low.into_values().collect();
            c.low_centre = Some(middle(&c.low, floor));
        }
    }

    /// `prepare`: what came at the body goes on it; what there is to draw.
    pub fn prepare(&mut self, id: i32, faces: &[Face], pos: V3) -> Vec<Quad> {
        let config = config::get();
        let when = When { now: self.now, lifetime: lifetime() };
        let rng = &mut self.rng;
        let Some(coat) = self.coats.get_mut(&id) else { return Vec::new() };
        coat.last_seen = when.now;
        for splat in std::mem::take(&mut coat.pending) {
            if when.now - splat.made > 40 {
                continue;
            }
            if !coat.paint(&Splat { at: splat.at + pos, ..splat }, faces, when, rng) {
                coat.pending.push(splat);
            }
        }
        if coat.last_sim != when.now {
            coat.last_sim = when.now;
            coat.flow(faces, when, rng, config.mob_coat.runs, config.mob_coat.drips);
        }
        let texel = 1.0 / Atlas::SIZE as f32;
        let mut quads = Vec::new();
        for f in faces {
            let Some(canvas) = coat.faces.get_mut(&f.key) else { continue };
            canvas.last_seen = when.now;
            if canvas.count == 0 || canvas.slot < 0 {
                continue;
            }
            let far = V3(f.p[0].map(f64::from)).length() as f32;
            let lift = 0.002 + far * 0.0001;
            let origin = Atlas::origin(canvas.slot);
            quads.push(Quad {
                p: f.p.map(|c| std::array::from_fn(|i| c[i] + f.n.0[i] as f32 * lift)),
                uv: std::array::from_fn(|k| {
                    let c = f.corner(k);
                    std::array::from_fn(|i| (origin[i] as f32 + c[i]) * texel)
                }),
                n: f.n,
                glow: canvas.glow,
            });
        }
        quads
    }

    // ---- blood that comes from elsewhere ----

    /// `steppedIn`: wet feet.
    pub fn stepped_in(&mut self, body: &Body, foot: V3, colour: i32, units: i32) {
        if units <= 0 || !catches_drops(&config::get()) || !body.takes_blood() {
            return;
        }
        let mut out = v3(foot.x() - body.pos.x(), 0.0, foot.z() - body.pos.z());
        if out.length_sqr() < 1e-4 {
            let a = self.rng.double() * std::f64::consts::TAU;
            out = v3(a.cos(), 0.0, a.sin());
        }
        let out = out.normalize();
        for _ in 0..units {
            let side = v3(-out.z(), 0.0, out.x()) * (self.rng.half() * 0.2);
            let up = 0.04 + self.rng.double() * (body.height * 0.15).min(0.3);
            let colour = if colour == 0 { 0x01_0101 } else { colour };
            let at = foot + side + v3(0.0, up, 0.0);
            self.landed(body, &Landed { id: body.id, at, dir: out * -1.0, colour, size: 0.0, carried: CARRIED_FILM });
        }
    }
    /// `landed`, `landedCarried`
    pub fn landed(&mut self, body: &Body, drop: &Landed) {
        let config = config::get();
        if !catches_drops(&config) || !body.takes_blood() {
            return;
        }
        let now = self.now;
        let Some(coat) = self.coat(body).filter(|c| c.pending.len() < MAX_PENDING) else { return };
        let amount = config.mob_coat.amount as f32 / 100.0;
        let whole = drop.carried == 0;
        coat.pending.push(Splat {
            at: drop.at - drop.dir * 0.3 - body.pos,
            dir: drop.dir,
            weapon: Weapon::None,
            size: if whole { drop.size * amount } else { 0.0 },
            units: if whole { 2 } else { 0 },
            made: now,
            colour: drop.colour,
            drop: true,
            carried: drop.carried,
        });
    }
    /// `seep`: the wound itself bleeds; false when there is none on the body.
    pub fn seep(&mut self, id: i32, units: i32) -> bool {
        config::get().mob_coat.enabled && self.coats.get_mut(&id).is_some_and(|c| c.seep(units))
    }
    pub fn wash_around(&mut self, at: V3, radius: f64, ticks: i32, seen: &dyn Fn(i32) -> Option<Seen>) {
        for (id, coat) in &mut self.coats {
            if seen(*id).is_some_and(|e| near(&e, at, radius)) {
                coat.rinsed = coat.rinsed.max(ticks);
            }
        }
    }

    // ---- the tick ----

    /// `tick`; drops that fall off bodies: whose, where, their colour.
    pub fn tick(
        &mut self,
        s: &mut Surfaces,
        w: &dyn World,
        still: bool,
        seen: &dyn Fn(i32) -> Option<Seen>,
    ) -> Vec<(i32, V3, i32)> {
        let mut falling = Vec::new();
        if !still {
            self.tick_corpses(s, w, seen);
        }
        if self.coats.is_empty() {
            return falling;
        }
        let config = config::get();
        if !still {
            self.now += 1;
            if !config.mob_coat.enabled {
                self.clear_coats(&mut s.atlas);
                return falling;
            }
            let when = When { now: self.now, lifetime: lifetime() };
            let rng = &mut self.rng;
            self.coats.retain(|id, coat| {
                let Some(e) = seen(*id) else {
                    coat.dispose(&mut s.atlas);
                    return false;
                };
                coat.wash = if e.under_water {
                    40
                } else if e.in_water || e.in_cauldron {
                    12
                } else if config.surfaces.rain_washes && e.in_rain {
                    3
                } else {
                    0
                };
                if coat.rinsed > 0 {
                    coat.rinsed -= 1;
                    coat.wash = coat.wash.max(40);
                }
                coat.bleed(when, rng);
                coat.age(when.now, &mut s.atlas);
                falling.extend(coat.drips.drain(..).map(|(at, colour)| (*id, at, colour)));
                let keep = !coat.is_empty() || when.now - coat.last_seen <= 100;
                if !keep {
                    coat.dispose(&mut s.atlas);
                }
                keep
            });
        }
        let opacity = config.surfaces.opacity as f32 / 100.0;
        for (id, coat) in &mut self.coats {
            for (key, f) in &mut coat.faces {
                let turn = (self.now as u32).wrapping_add(*id as u32 * 7).wrapping_add((*key / 16) as u32);
                if f.dirty || f.slot < 0 || turn.is_multiple_of(20) {
                    s.effects.extend(f.refresh(&mut s.atlas, self.now, opacity));
                }
            }
        }
        falling
    }

    fn tick_corpses(&mut self, s: &mut Surfaces, w: &dyn World, seen: &dyn Fn(i32) -> Option<Seen>) {
        self.bled_out.retain(|id| seen(*id).is_some_and(|e| e.dead));
        let (rng, bled_out) = (&mut self.rng, &mut self.bled_out);
        self.corpses.retain(|id, c| {
            let Some(e) = seen(*id) else {
                if c.seed.is_none() {
                    c.gone_for += 1;
                    if c.gone_for <= GHOST_GRACE && !c.at_rest() {
                        c.age += 1;
                        if c.age - 1 <= SETTLE_TICKS {
                            return true;
                        }
                    }
                    c.settle(s, w);
                    for _ in 0..3 {
                        c.bleed(s, w, rng);
                    }
                }
                return false;
            };
            if !e.dead {
                return false;
            }
            if c.bled >= MAX_BLEED_TICKS {
                if bled_out.len() >= MAX_BLED_OUT {
                    bled_out.remove(0);
                }
                bled_out.push(*id);
                return false;
            }
            c.pos = e.pos;
            c.age += 1;
            if c.seed.is_some() {
                c.bleed(s, w, rng);
            } else if e.on_ground && e.death_time >= 8 || c.age > SETTLE_TICKS {
                c.settle(s, w);
            }
            true
        });
    }

    // ---- taking it off ----

    /// `clear`
    pub fn clear(&mut self, atlas: &mut Atlas) {
        self.bullets.clear(&mut self.anchors);
        self.anchors.clear();
        self.corpses.clear();
        self.clear_coats(atlas);
    }
    fn clear_coats(&mut self, atlas: &mut Atlas) {
        for (_, mut coat) in self.coats.drain() {
            coat.dispose(atlas);
        }
    }
    /// `clearCoatOf`
    pub fn clear_of(&mut self, id: i32, atlas: &mut Atlas) -> bool {
        self.coats.remove(&id).map(|mut coat| coat.dispose(atlas)).is_some()
    }
    /// `clearCoatsAround`: how many.
    pub fn clear_around(&mut self, at: V3, radius: f64, atlas: &mut Atlas, seen: &dyn Fn(i32) -> Option<Seen>) -> usize {
        let ids: Vec<i32> =
            self.coats.keys().copied().filter(|id| seen(*id).is_some_and(|e| near(&e, at, radius))).collect();
        ids.iter().for_each(|id| {
            self.clear_of(*id, atlas);
        });
        ids.len()
    }
}

fn near(e: &Seen, at: V3, radius: f64) -> bool {
    (e.pos + v3(0.0, e.height * 0.5, 0.0)).distance_sqr(at) <= radius * radius
}

fn middle(points: &[V3], y: f64) -> V3 {
    let n = points.len() as f64;
    let sum = |axis: usize| points.iter().map(|p| p.0[axis]).sum::<f64>() / n;
    v3(sum(0), y, sum(2))
}

impl Corpse {
    /// `ghostAtRest`
    fn at_rest(&mut self) -> bool {
        let still = matches!((self.low_centre, self.tick_centre), (Some(a), Some(b)) if (a - b).length() < GHOST_STILL);
        self.still_ticks = if still { self.still_ticks + 1 } else { 0 };
        self.tick_centre = self.low_centre;
        self.still_ticks >= GHOST_STILL_TICKS
    }
    fn settle(&mut self, s: &mut Surfaces, w: &dyn World) {
        let seed = if self.low.is_empty() { self.pos } else { middle(&self.low, self.pos.y()) };
        self.seed = Some(seed);
        pour(s, w, seed, self.colour, 10);
    }
    fn bleed(&mut self, s: &mut Surfaces, w: &dyn World, rng: &mut dyn Rng) {
        let Some(middle) = self.seed else { return };
        let size = ((self.width as f32) * (self.height as f32)).clamp(0.6, 1.8);
        let reach = (0.35 + f64::from(self.bled) * 0.08).min(1.15);
        let radius = 0.35 + self.width * 0.6;
        for _ in 0..3 {
            let to = if self.low.is_empty() {
                let a = rng.double() * std::f64::consts::TAU;
                middle + v3(a.cos() * radius, 0.0, a.sin() * radius)
            } else {
                self.low[rng.int(self.low.len() as i32) as usize]
            };
            let f = reach * (0.75 + rng.double() * 0.3);
            let at = v3(middle.x() + (to.x() - middle.x()) * f, middle.y(), middle.z() + (to.z() - middle.z()) * f);
            let pixels = java_round((6 + rng.int(5)) as f32 * size * 0.8);
            pour(s, w, at, self.colour, pixels);
        }
        pour(s, w, middle, self.colour, 3);
        self.bled += 1;
    }
}

fn pour(s: &mut Surfaces, w: &dyn World, at: V3, colour: i32, pixels: i32) {
    let ground = (at + v3(0.0, -0.05, 0.0)).block();
    let top = w.collision(w.state(ground), ground).iter().map(|b| b.max[1]).reduce(f64::max);
    let hit = match top {
        Some(top) => Some(Hit::new(ground, Dir::Up, v3(at.x(), f64::from(ground[1]) + top, at.z()))),
        None => s.shapes.trace(w, at + v3(0.0, 0.4, 0.0), at + v3(0.0, -0.8, 0.0)),
    };
    if let Some(hit) = hit {
        s.deposit(w, &hit, colour, pixels.max(1), Some(v3(0.0, -1.0, 0.0)), false);
    }
}
