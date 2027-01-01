//! `BloodSounds.java`: which sounds a thing makes, how loud and how high.

use crate::config::{self, Config};
use crate::kinds::BloodKind;
use crate::particle::Cue;
use crate::vec::Rng;

/// `HEAR_RANGE`
pub const HEAR_RANGE: f64 = 14.0;
const MAX_PER_TICK: u32 = 2;
const DRIP_GAP_TICKS: i64 = 12;

/// A sound to play: its event, volume and pitch, the settings already in.
pub type Play = (&'static str, f32, f32);

const DRIP_LAVA: &str = "minecraft:block.pointed_dripstone.drip_lava";
const DRIP_WATER: &str = "minecraft:block.pointed_dripstone.drip_water";
const INTO_CAULDRON: &str = "minecraft:block.pointed_dripstone.drip_water_into_cauldron";
const BONE_HIT: &str = "minecraft:block.bone_block.hit";
const CHAIN_HIT: &str = "minecraft:block.chain.hit";
const SAND_BREAK: &str = "minecraft:block.sand.break";

/// `budget`: two landing sounds a tick.
#[derive(Debug, Default)]
pub struct Budget {
    tick: i64,
    played: u32,
    /// `lastDrip`
    drip: Option<i64>,
}

impl Budget {
    fn take(&mut self, now: i64) -> bool {
        if self.tick != now {
            (self.tick, self.played) = (now, 0);
        }
        self.played += 1;
        self.played <= MAX_PER_TICK
    }
}

/// `channel`: a kind's own volume, None when it is muted.
fn channel(config: &Config, name: &str, volume: i32) -> Option<f32> {
    (!config.audio.muted.iter().any(|m| m == name) && volume > 0).then_some(volume as f32 / 100.0)
}

fn out(config: &Config, channel: f32, plays: Vec<Play>) -> Vec<Play> {
    let (volume, pitch) = (channel * config.sound_volume_multiplier(), config.sound_pitch_multiplier());
    plays.into_iter().map(|(name, v, p)| (name, v * volume, p * pitch)).collect()
}

/// `squelch`: a foot in blood.
pub fn squelch(wetness: f32, tacky: bool, snow: bool, rng: &mut dyn Rng) -> Vec<Play> {
    let config = config::get();
    let audio = &config.audio;
    if !audio.sound_enabled || !audio.footstep_sounds {
        return Vec::new();
    }
    let Some(channel) = channel(&config, "FOOTSTEPS", audio.footstep_volume) else { return Vec::new() };
    let r = rng.float();
    let play = if snow {
        ("minecraft:block.snow.step", 0.10 + 0.08 * wetness, 1.1 + r * 0.2)
    } else if tacky {
        ("minecraft:block.honey_block.step", 0.07 + 0.08 * wetness, 1.3 + r * 0.25)
    } else {
        ("minecraft:block.mud.step", 0.08 + 0.10 * wetness, 1.25 + r * 0.25)
    };
    out(&config, channel, vec![play])
}

/// `tear`: a limb coming off.
pub fn tear_plays(r: &mut dyn FnMut() -> f32) -> Vec<Play> {
    vec![("simpleblood:hit.squelch", 0.45, 0.5 + r() * 0.06), ("simpleblood:slap", 0.16, 0.5 + r() * 0.05)]
}
/// `coughSound`
pub fn cough_plays(r: &mut dyn FnMut() -> f32) -> Vec<Play> {
    vec![("simpleblood:cough", 0.3, 0.92 + r() * 0.16), ("simpleblood:hit.squelch", 0.05, 1.3 + r() * 0.2)]
}

/// `hit`
/// `custom` is another mod's sound for the entity.
pub fn hit(
    kind: BloodKind,
    custom: Option<&'static str>,
    volume: f32,
    death: bool,
    underwater: bool,
    rng: &mut dyn Rng,
) -> Vec<Play> {
    let config = config::get();
    if !config.audio.sound_enabled {
        return Vec::new();
    }
    let Some(channel) = channel(&config, "HITS", config.audio.hit_volume) else { return Vec::new() };
    let p = rng.float();
    if let Some(custom) = custom {
        return if underwater { Vec::new() } else { out(&config, channel, vec![(custom, volume, 0.9 + p * 0.2)]) };
    }
    if underwater {
        let pop = ("minecraft:block.bubble_column.bubble_pop", 0.2 + 0.25 * volume, 0.5 + p * 0.2);
        return if kind == BloodKind::Liquid { out(&config, channel, vec![pop]) } else { Vec::new() };
    }
    let hard = death || volume >= 0.52;
    let mut s: Vec<Play> = Vec::new();
    match kind {
        BloodKind::Liquid => {
            s.push((DRIP_LAVA, volume, 0.9 + p * 0.2));
            if death {
                s.push(("simpleblood:death.splat", 0.3 + 0.25 * volume, 0.9 + p * 0.15));
            } else if hard {
                s.push(("simpleblood:hit.squelch", 0.22 + 0.2 * volume, 0.9 + p * 0.2));
            }
        }
        BloodKind::Bone => {
            s.push((BONE_HIT, 0.3 + 0.3 * volume, 1.25 + p * 0.25));
            if death {
                s.push(("minecraft:block.bone_block.break", 0.35 + 0.25 * volume, 0.9 + p * 0.15));
                s.push((SAND_BREAK, 0.18, 1.5 + p * 0.2));
            }
        }
        BloodKind::Metal => {
            s.push((CHAIN_HIT, 0.2 + 0.25 * volume, 1.6 + p * 0.3));
            if death {
                s.push(("minecraft:block.chain.break", 0.35 + 0.25 * volume, 1.1 + p * 0.2));
            }
        }
        BloodKind::Ember => {
            s.push(("minecraft:block.campfire.crackle", 0.4 + 0.4 * volume, 1.1 + p * 0.25));
            if hard {
                s.push(("minecraft:block.lava.pop", 0.2 + 0.2 * volume, 0.8 + p * 0.3));
            }
        }
        BloodKind::Powder => {
            s.push(("minecraft:block.snow.break", 0.3 + 0.3 * volume, 1.15 + p * 0.2));
            if death {
                s.push(("minecraft:block.powder_snow.break", 0.4 + 0.2 * volume, 0.95 + p * 0.1));
            }
        }
        BloodKind::Wood => {
            s.push(("minecraft:block.wood.hit", 0.3 + 0.3 * volume, 1.05 + p * 0.25));
            if death {
                s.push(("minecraft:block.wood.break", 0.4 + 0.2 * volume, 0.85 + p * 0.15));
            }
        }
        BloodKind::Spirit => {
            s.push(("minecraft:block.amethyst_block.chime", 0.3 + 0.3 * volume, 1.4 + p * 0.4));
            if death {
                s.push(("minecraft:block.small_amethyst_bud.break", 0.5, 1.2 + p * 0.2));
            }
        }
        BloodKind::Wind => {
            let pitch = if death { 0.9 } else { 1.3 + p * 0.3 };
            s.push(("minecraft:entity.breeze.idle_air", 0.2 + 0.25 * volume, pitch));
        }
        _ => {
            s.push(("minecraft:block.gravel.hit", 0.2 + 0.25 * volume, 1.3 + p * 0.25));
            if death {
                s.push((SAND_BREAK, 0.3, 1.2 + p * 0.2));
            }
        }
    }
    out(&config, channel, s)
}

/// `splat`
pub fn splat(size: f32, rng: &mut dyn Rng) -> Vec<Play> {
    let config = config::get();
    match channel(&config, "SLAPS", config.audio.slap_volume).filter(|_| config.audio.sound_enabled) {
        Some(c) => out(&config, c, vec![("simpleblood:slap", 0.3 + 0.35 * size, 0.85 + rng.float() * 0.1)]),
        None => Vec::new(),
    }
}

/// `armorClank`
pub fn clank(projectile: bool, dull: bool, rng: &mut dyn Rng) -> Vec<Play> {
    let config = config::get();
    let audio = &config.audio;
    let Some(channel) = channel(&config, "ARMOR", audio.armor_volume).filter(|_| audio.sound_enabled) else {
        return Vec::new();
    };
    let low = if dull { 0.8 } else { 1.0 };
    let base = if projectile { 1.3 + rng.float() * 0.45 } else { 0.85 + rng.float() * 0.3 };
    let second = (base + 0.08 + rng.float() * 0.1) * low;
    let ring = if projectile { 1.6 + rng.float() * 0.4 } else { 1.5 + rng.float() * 0.35 };
    let anvil = ("minecraft:block.anvil.land", if projectile { 0.32 } else { 0.4 }, ring * low);
    out(&config, channel, vec![(CHAIN_HIT, 0.8, base * low), (CHAIN_HIT, 0.8, second), anvil])
}

/// `cough`
pub fn cough(rng: &mut dyn Rng) -> Vec<Play> {
    let config = config::get();
    match channel(&config, "COUGHS", config.audio.cough_volume).filter(|_| config.audio.sound_enabled) {
        Some(c) => out(&config, c, cough_plays(&mut || rng.float())),
        None => Vec::new(),
    }
}

/// `ClientBloodParticleSpawner.playBloodSound`, for a low-health drip.
pub fn wound_drip(custom: Option<&'static str>, rng: &mut dyn Rng) -> Vec<Play> {
    let config = config::get();
    match channel(&config, "WOUND_DRIPS", config.audio.wound_drip_volume).filter(|_| config.audio.sound_enabled) {
        Some(c) => out(&config, c, vec![(custom.unwrap_or(DRIP_LAVA), 0.3 + 0.3 * 0.2, 0.8 + rng.float() * 0.3)]),
        None => Vec::new(),
    }
}

/// The sounds of a particle or a puddle: `intoWater`, `fizzle`, `sizzle`, `pieceLanded`, `landed`,
/// `drip`, `plop`.
pub fn cue(cue: Cue, now: i64, budget: &mut Budget, rng: &mut dyn Rng) -> Vec<Play> {
    let config = config::get();
    let audio = &config.audio;
    if !audio.sound_enabled || !audio.landing_sounds && cue != Cue::Sizzle {
        return Vec::new();
    }
    let (name, volume, chance) = match cue {
        Cue::IntoWater => ("WATER", audio.water_volume, 0.18),
        Cue::Fizzle => ("WATER", audio.water_volume, 0.3),
        Cue::Sizzle => ("HEAT", audio.heat_volume, 1.0),
        Cue::Piece(kind) => ("PIECES", audio.piece_volume, if kind == BloodKind::Metal { 0.35 } else { 0.25 }),
        Cue::Landed { puddle, splash } => {
            ("LANDING", audio.landing_volume, if splash { 0.30 } else { 0.16 } + if puddle { 0.12 } else { 0.0 })
        }
        Cue::Drip { .. } => ("LEDGE_DRIPS", audio.ledge_drip_volume, 0.3),
        Cue::Plop(_) => ("LANDING", audio.landing_volume, 1.0),
    };
    let Some(channel) = channel(&config, name, volume) else { return Vec::new() };
    let dripped = matches!(cue, Cue::Drip { .. });
    if dripped && budget.drip.is_some_and(|last| (0..DRIP_GAP_TICKS).contains(&(now - last))) {
        return Vec::new();
    }
    if chance < 1.0 && rng.float() > chance || !budget.take(now) {
        return Vec::new();
    }
    if dripped {
        budget.drip = Some(now);
    }
    let r = rng.float();
    let play: Play = match cue {
        Cue::IntoWater => (INTO_CAULDRON, 0.25, 1.0 + r * 0.25),
        Cue::Fizzle => ("minecraft:block.fire.extinguish", 0.05, 1.8 + r * 0.2),
        Cue::Sizzle => ("simpleblood:sizzle", 0.125, 0.9 + r * 0.2),
        Cue::Piece(BloodKind::Metal) => (CHAIN_HIT, 0.12, 1.7 + r * 0.3),
        Cue::Piece(BloodKind::Wood) => ("minecraft:block.bamboo_wood.hit", 0.12, 1.6 + r * 0.3),
        Cue::Piece(BloodKind::Liquid) => ("simpleblood:giblet.land", 0.16, 0.9 + r * 0.25),
        Cue::Piece(_) => (BONE_HIT, 0.14, 1.6 + r * 0.35),
        Cue::Landed { puddle, splash } => {
            let heavy = if splash { 0.15 } else { 0.0 };
            if puddle {
                (INTO_CAULDRON, 0.45 + heavy, 0.70 + r * 0.25)
            } else {
                (DRIP_WATER, 0.35 + heavy, 0.55 + r * 0.25)
            }
        }
        Cue::Drip { puddle } => (if puddle { INTO_CAULDRON } else { DRIP_WATER }, 0.4, 0.45 + r * 0.2),
        Cue::Plop(pixels) => {
            let size = (pixels as f32 / 60.0).min(1.0);
            (INTO_CAULDRON, 0.18 + 0.22 * size, 0.45 + (1.0 - size) * 0.25 + r * 0.1)
        }
    };
    out(&config, channel, vec![play])
}
