//! `ArmorSparks.java`, `Giblets.java`, `CreeperBlast.java`, `Coughing.java` and `CoughTiming.java`.

use std::collections::HashMap;

use crate::body::Body;
use crate::config;
use crate::emit::{Emitter, Kind, Sound, State};
use crate::hit::{HitContext, Source, Weapon};
use crate::kinds::{BloodKind, Rgb, giblet_for_blood, giblet_parse, is_red, java_round};
use crate::surface::{Hit, Surfaces, World};
use crate::vec::{Rng, V3, v3};

// ---- ArmorSparks ----

const SOFT: [&str; 9] = ["leather", "turtle", "cloth", "wool", "hide", "fur", "wood", "stone", "bone"];
const OTHER: Rgb = Rgb([0.7, 0.7, 0.72]);
const NETHERITE: Rgb = Rgb([0.3, 0.27, 0.28]);
const METALS: [(&[&str], Rgb); 7] = [
    (&["netherite"], NETHERITE),
    (&["diamond"], Rgb([0.42, 0.88, 0.85])),
    (&["golden", "gold"], Rgb([0.98, 0.8, 0.3])),
    (&["chainmail", "chain"], Rgb([0.58, 0.6, 0.64])),
    (&["copper"], Rgb([0.86, 0.5, 0.32])),
    (&["iron"], Rgb([0.78, 0.78, 0.8])),
    (&["steel", "metal", "plate", "bronze", "silver", "titanium", "knight", "mace", "trident"], OTHER),
];

/// `metalOf`, by the item's id.
fn metal_of(item: Option<&str>) -> Option<Rgb> {
    let id = item?;
    if let Some(told) = crate::api::item_hardness(id) {
        return (told >= 0).then(|| Rgb::hex(told));
    }
    let id = id.split_once(':').map_or(id, |(_, path)| path);
    if SOFT.iter().any(|s| id.contains(s)) {
        return None;
    }
    METALS.iter().find(|(words, _)| words.iter().any(|w| id.contains(w))).map(|(_, metal)| *metal)
}

/// `clash`: something hard struck.
fn clash(source: Option<&Source>, ctx: &HitContext) -> bool {
    if ctx.weapon == Weapon::Arrow {
        return true;
    }
    let Some(Source { attacker: Some(attacker), direct: Some(direct), .. }) = source else { return false };
    let held = attacker.living.as_ref().and_then(|l| l.held.as_ref());
    direct.id == attacker.id && metal_of(held.map(|h| h.id.as_str())).is_some()
}

impl Emitter<'_> {
    /// `ArmorSparks.hit`: how much of the blood comes through. `worn` is the head, chest, legs and feet; `wet` tells
    /// of water at a place.
    pub fn armour_hit(
        &mut self,
        body: &Body,
        ctx: &HitContext,
        source: Option<&Source>,
        worn: &[Option<String>; 4],
        wet: &dyn Fn(V3) -> bool,
    ) -> f32 {
        if matches!(ctx.weapon, Weapon::Explosion | Weapon::Fall) {
            return 1.0;
        }
        let combat = config::get().combat.clone();
        let at = ctx.wound.unwrap_or(body.pos + v3(0.0, body.height * 0.6, 0.0));
        let back = ctx.direction.map_or(v3(0.0, 1.0, 0.0), |d| d * -1.0);
        let projectile = ctx.weapon == Weapon::Arrow;
        let armour = body.armour();
        if body.metal() {
            if clash(source, ctx) {
                if combat.armor_sparks && !wet(at) {
                    self.sparks(at, back, ctx.crit, ctx.damage);
                }
                if combat.armor_clank {
                    self.sounds.push(Sound::Clank { at, projectile, dull: false });
                }
            }
            return 1.0;
        }
        let height = (at.y() - body.pos.y()) / body.height.max(0.1);
        let slot = if height > 0.75 {
            0
        } else if height > 0.45 {
            1
        } else if height > 0.18 {
            2
        } else {
            3
        };
        let metal = metal_of(worn[slot].as_deref()).or((armour == "armor").then_some(OTHER));
        let Some(metal) = metal else { return 1.0 };
        if clash(source, ctx) {
            if combat.armor_sparks && !wet(at) {
                self.sparks(at, back, ctx.crit, ctx.damage);
            }
            if combat.armor_shards {
                self.shards(at, back, metal);
            }
            if combat.armor_clank {
                self.sounds.push(Sound::Clank { at, projectile, dull: metal.0 == NETHERITE.0 });
            }
        }
        combat.armor_bleed.clamp(0, 100) as f32 / 100.0
    }

    fn off(&mut self, back: V3, across: f64, up: f64, more: f64) -> V3 {
        let x = self.rng.half() * across;
        let y = up + self.rng.double() * more;
        let z = self.rng.half() * across;
        (back + v3(x, y, z)).normalize()
    }

    /// `strike`: sparks without a hit; `wet` tells of water there.
    pub fn strike(&mut self, at: V3, towards: Option<V3>, wet: bool) {
        let combat = config::get().combat.clone();
        let back = towards.filter(|d| d.length_sqr() >= 1.0e-8).map_or(v3(0.0, 1.0, 0.0), V3::normalize);
        if combat.armor_sparks && !wet {
            self.sparks(at, back, false, 6.0);
        }
        if combat.armor_clank {
            self.sounds.push(Sound::Clank { at, projectile: false, dull: false });
        }
    }

    fn sparks(&mut self, at: V3, back: V3, crit: bool, damage: f32) {
        let count = 3 + self.rng.int(2) + if crit { 2 } else { 0 } + (damage / 6.0).min(2.0) as i32;
        for _ in 0..count {
            let dir = self.off(back, 1.6, 0.2, 0.6);
            let speed = 0.08 + self.rng.double() * 0.1;
            self.plain(Kind::ArmorSpark, at, dir * speed, 1.0);
        }
    }

    fn shards(&mut self, at: V3, back: V3, metal: Rgb) {
        let count = 1 + self.rng.int(2);
        self.state = State {
            colour: metal,
            kind: BloodKind::Metal,
            paints: false,
            fog: false,
            size: 0.45,
            exact: true,
            life_scale: 0.7,
            ..State::default()
        };
        for _ in 0..count {
            let dir = self.off(back, 1.2, 0.4, 0.5);
            let speed = 0.06 + self.rng.double() * 0.06;
            self.emit(Kind::Drip, at, dir * speed);
        }
    }

    // ---- Giblets ----

    /// `Giblets.hit`, or `death`; `skin` is the middle colour of the body's texture.
    pub fn giblets(&mut self, body: &Body, ctx: Option<&HitContext>, death: bool, skin: &dyn Fn() -> Option<i32>) {
        const PER_DAMAGE: f32 = 0.06;
        let gore = config::get().gore.clone();
        let own = body.giblets();
        if !gore.giblets || body.kind() != BloodKind::Liquid || own == "off" || !body.throws_giblets() {
            return;
        }
        let amount = gore.giblet_amount.max(0) as f32 / 100.0;
        let expected = if death {
            let much = if ctx.is_some_and(|c| c.overkill) { 1.5 } else { 1.0 };
            (2.0 + body.width as f32 * 3.0) * much * amount
        } else {
            ctx.map_or(0.0, |c| c.damage) * PER_DAMAGE * amount
        };
        let whole = expected as i32;
        let rolled = whole + i32::from(self.rng.float() < expected - whole as f32);
        let count = rolled.min(if death { 10 } else { 3 });
        if count <= 0 {
            return;
        }
        let colour = body.colour(self.rng);
        let blood = colour.to_rgb();
        let piece = giblet_parse(Some(&own)).or_else(|| body.giblet_colour()).unwrap_or_else(|| {
            if is_red(blood) { giblet_for_blood(blood) } else { skin().unwrap_or(blood) }
        });
        self.state = State {
            colour,
            piece,
            glows: body.glows(),
            paints: body.stains(),
            exact: true,
            mob_size: body.particle_size(),
            ..State::default()
        };
        let from = ctx.and_then(|c| c.wound).unwrap_or(body.pos + v3(0.0, body.height * 0.6, 0.0));
        let along = ctx.filter(|c| self.is_directional(c)).and_then(|c| c.direction);
        let spread = 0.1 + body.width * 0.15;
        let slow = if body.in_water { 0.3 } else { 1.0 };
        for _ in 0..count {
            let a = match along {
                Some(d) => (-d.z()).atan2(-d.x()) + self.rng.half() * 170f64.to_radians(),
                None => self.rng.double() * std::f64::consts::TAU,
            };
            let out = 0.06 + self.rng.double() * 0.1;
            let up = 0.12 + self.rng.double() * 0.12;
            let at = from + self.around([spread; 3]);
            self.create(Kind::Giblet, at, v3(a.cos() * out, up, a.sin() * out) * slow);
        }
    }

    // ---- CreeperBlast ----

    /// `burst`: a creeper's own blood as it goes off. True when it will splatter too.
    pub fn creeper(&mut self, body: &Body, centre: V3, radius: f32, skin: &dyn Fn() -> Option<i32>) -> Option<i32> {
        let config = config::get();
        if !config.general.mod_enabled || !body.bleeds() {
            return None;
        }
        let colour = body.colour(self.rng);
        if config.particles.death_burst {
            let ctx = HitContext::self_blast(body);
            self.state = State { carry: None, calm: true, ..State::of(body, colour) };
            self.sounds.push(Sound::SplatAt(centre, 1.0));
            self.cloud(centre, radius);
            self.explosion(body, if body.in_water { 0.3 } else { 1.0 }, config.master_amount(), 300.0, 0.5);
            self.giblets(body, Some(&ctx), true, skin);
        }
        let paints = config.surfaces.enabled && body.kind() == BloodKind::Liquid && body.stains();
        paints.then(|| colour.to_rgb())
    }

    fn cloud(&mut self, centre: V3, radius: f32) {
        let wisps = java_round(4.0 * radius * config::get().master_amount().min(1.5)).min(24);
        let (middle, radius) = (centre + v3(0.0, 0.6, 0.0), f64::from(radius));
        for _ in 0..wisps {
            let z = self.rng.double() * 2.0 - 1.0;
            let a = self.rng.double() * std::f64::consts::TAU;
            let r = (1.0 - z * z).sqrt();
            let dir = v3(r * a.cos(), z, r * a.sin());
            let at = middle + dir * (radius * 0.12 * self.rng.double().cbrt());
            let vel = dir * (radius * (0.07 + self.rng.double() * 0.04));
            self.plain(Kind::Mist, at, vel, radius as f32 * 0.6);
        }
    }

    // ---- Coughing ----

    fn cough(&mut self, one: &Player, drops: i32) {
        let colour = one.body.colour(self.rng);
        self.state = State { exact: true, ..State::of(&one.body, colour) };
        let look = one.look;
        let mouth = one.eye + look * 0.3 - v3(0.0, 0.15, 0.0);
        for _ in 0..drops {
            let speed = 0.16 + self.rng.double() * 0.08;
            let stray = v3(gaussian(self.rng), gaussian(self.rng), gaussian(self.rng)) * 0.035;
            self.emit(Kind::Splash, mouth, look * speed + stray - v3(0.0, 0.02, 0.0));
        }
        self.sounds.push(Sound::Cough(mouth));
    }
}

/// `nextGaussian`
fn gaussian(rng: &mut dyn Rng) -> f64 {
    loop {
        let (a, b) = (rng.double() * 2.0 - 1.0, rng.double() * 2.0 - 1.0);
        let s = a * a + b * b;
        if s < 1.0 && s != 0.0 {
            return a * (-2.0 * s.ln() / s).sqrt();
        }
    }
}

/// `CreeperBlast.splatter`: its blood on the blocks around, three ticks later.
pub fn splatter(s: &mut Surfaces, w: &dyn World, rng: &mut dyn Rng, centre: V3, radius: f32, colour: i32) {
    let config = config::get();
    if !config.surfaces.enabled {
        return;
    }
    let side = config.surfaces.resolution;
    let scale = (side * side) as f32 / 256.0 * config.surface_amount();
    let middle = centre + v3(0.0, 0.5, 0.0);
    let reach = f64::from(radius) * 0.9;
    let paint = |s: &mut Surfaces, hit: &Hit, pixels: f32, travel: Option<V3>| {
        let n = java_round(pixels);
        if n >= 2 {
            s.deposit(w, hit, colour, n, travel, false);
        }
    };
    if let Some(core) = s.shapes.trace(w, middle, middle - v3(0.0, reach, 0.0)) {
        paint(s, &core, 120.0 * scale, None);
    }
    for _ in 0..36 {
        let z = rng.double() * 1.4 - 1.0;
        let a = rng.double() * std::f64::consts::TAU;
        let r = (1.0 - z * z).sqrt();
        let dir = v3(r * a.cos(), z, r * a.sin());
        let Some(hit) = s.shapes.trace(w, middle, middle + dir * reach) else { continue };
        let near = (1.0 - (hit.point - middle).length() / (reach + 0.5)) as f32;
        paint(s, &hit, 50.0 * near * near * scale, Some(dir));
    }
}

/// A player who may cough.
#[derive(Clone, Debug)]
pub struct Player {
    pub body: Body,
    pub eye: V3,
    pub look: V3,
    /// `canCough`
    pub able: bool,
}

#[derive(Debug, Default)]
struct Fit {
    next_at: Option<i64>,
    coughs_left: i32,
    seen: i64,
}

#[derive(Debug, Default)]
pub struct Coughing {
    fits: HashMap<i32, Fit>,
    tick: i64,
}

/// `CoughTiming.severity`; None for the healthy.
fn severity(health: f32, max: f32, threshold: f32) -> Option<f32> {
    if max <= 0.0 || threshold <= 0.0 || health / max > threshold {
        return None;
    }
    Some((1.0 - health / max / threshold).clamp(0.0, 1.0))
}

impl Coughing {
    pub fn clear(&mut self) {
        self.fits.clear();
    }
    pub fn wanted() -> bool {
        let config = config::get();
        config.cough.enabled && config.general.mod_enabled && config.player.player_bleed
    }
    pub fn tick(&mut self, players: &[Player], e: &mut Emitter<'_>) {
        const PRUNE_EVERY: i64 = 200;
        let s = config::get().cough.clone();
        self.tick += 1;
        let tick = self.tick;
        for one in players {
            let id = one.body.id;
            let bad = severity(one.body.health, one.body.max_health, s.threshold as f32 / 100.0);
            let Some(bad) = bad.filter(|_| one.able) else {
                if let Some(fit) = self.fits.get_mut(&id) {
                    (fit.next_at, fit.coughs_left) = (None, 0);
                }
                continue;
            };
            let fit = self.fits.entry(id).or_default();
            fit.seen = tick;
            let Some(next) = fit.next_at else {
                fit.next_at = Some(tick + 8 + i64::from(java_round(12.0 * e.rng.float())));
                continue;
            };
            if tick < next {
                continue;
            }
            if fit.coughs_left <= 0 {
                fit.coughs_left = s.fit_length.max(1);
            }
            let amount = s.amount as f32 / 100.0;
            let random = e.rng.float();
            if amount > 0.0 {
                e.cough(one, java_round((3.0 + 4.0 * bad) * amount * (0.75 + 0.5 * random)).max(1));
            }
            fit.coughs_left -= 1;
            let gap = if fit.coughs_left > 0 {
                7
            } else {
                let jitter = 0.7 + 0.6 * e.rng.float();
                java_round((400.0 - 280.0 * bad) * jitter / (s.frequency as f32 / 100.0).max(0.01)).max(20)
            };
            fit.next_at = Some(tick + i64::from(gap));
        }
        if tick % PRUNE_EVERY == 0 {
            self.fits.retain(|_, fit| tick - fit.seen <= PRUNE_EVERY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metals_by_name() {
        let is = |id: &str| metal_of(Some(id)).map(|m| m.0);
        assert_eq!(is("minecraft:netherite_helmet"), Some(NETHERITE.0));
        assert_eq!(is("minecraft:iron_sword"), Some([0.78, 0.78, 0.8]));
        assert_eq!(is("minecraft:mace"), Some(OTHER.0));
        assert_eq!(is("minecraft:leather_boots"), None);
        assert_eq!(is("minecraft:wooden_sword"), None);
        assert_eq!(metal_of(None), None);
    }

    #[test]
    fn only_the_badly_hurt_cough() {
        assert_eq!(severity(20.0, 20.0, 0.3), None);
        assert_eq!(severity(0.0, 20.0, 0.3), Some(1.0));
        assert!((severity(3.0, 20.0, 0.3).unwrap() - 0.5).abs() < 1e-6);
        assert_eq!(severity(1.0, 20.0, 0.0), None);
    }
}
