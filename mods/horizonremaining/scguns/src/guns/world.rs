// How the world reacts to a shot: impact sound and chips, bells, targets, TNT, water and noise that alerts mobs.
// Linked to: guns (`fly`, `shoot`), block tags in `data/scguns/tags/block/`.

use super::*;
use std::collections::BTreeSet;

const BELLS: &str = "scguns:bullet_rings";
const TARGETS: &str = "scguns:bullet_targets";
const IGNITES: &str = "scguns:bullet_ignites";
const WATER: &str = "scguns:water";
// How many ticks a hit target gives redstone.
const TARGET_TICKS: u32 = 20;
// Range of a shot's noise and chance of a hostile mob coming after you (the original's values).
const NOISE_RANGE: f64 = 20.0;
const AGGRO_CHANCE: f64 = 0.25;

// Lit targets, with the ticks left until they turn off.
static LIT: Mutex<Vec<([i32; 3], u32)>> = Mutex::new(Vec::new());

// Shot sound on a block, by tag (anything in none sounds like stone).
const SOUNDS: [(&str, &str); 7] = [
    ("scguns:sound_glass", "minecraft:block.glass.hit"),
    ("scguns:sound_metal", "minecraft:block.metal.hit"),
    ("minecraft:wool", "minecraft:block.wool.hit"),
    ("minecraft:leaves", "minecraft:block.grass.hit"),
    ("minecraft:sand", "minecraft:block.sand.hit"),
    ("minecraft:mineable/shovel", "minecraft:block.gravel.hit"),
    ("minecraft:mineable/axe", "minecraft:block.wood.hit"),
];

fn in_tag(host: &dyn Host, level: LevelRef, pos: [i32; 3], tag: &str) -> bool {
    level
        .block(host, pos)
        .is_some_and(|key| host.block_in_tag(key, tag) == Some(true))
}

// The bullet hit block `pos` at point `at`. Returns whether the bullet hole should stay.
pub(super) fn strike(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    at: [f64; 3],
    dimension: &str,
) -> bool {
    let center = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]),
        f64::from(pos[2]) + 0.5,
    ];
    // Candles and campfires go out, with no bullet hole.
    if quirks::put_out(host, level, pos) {
        return false;
    }
    if in_tag(host, level, pos, IGNITES) {
        let _ = level.destroy_block(host, pos, false, None, false);
        let _ = host.summon("minecraft:tnt", dimension, center, Compound::new());
        let _ = level.play_sound(
            host,
            "minecraft:entity.tnt.primed",
            center,
            SoundSource::Blocks,
            1.0,
            1.0,
        );
        return false;
    }
    let sound = SOUNDS
        .iter()
        .find(|(tag, _)| in_tag(host, level, pos, tag))
        .map_or("minecraft:block.stone.hit", |&(_, sound)| sound);
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 0.9, 1.1);
    chips(host, level, pos, at);
    if in_tag(host, level, pos, BELLS) {
        let _ = level.play_sound(
            host,
            "minecraft:block.bell.use",
            center,
            SoundSource::Blocks,
            2.0,
            1.0,
        );
    }
    if in_tag(host, level, pos, TARGETS) && host.set_block_property(pos, "power", "15") {
        LIT.guard().push((pos, TARGET_TICKS));
    }
    true
}

// Block chips: particles of its item.
fn chips(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], at: [f64; 3]) {
    let Some(block) = level.block(host, pos) else {
        return;
    };
    let name = block.id(host);
    let Some(item) = Identifier::parse(&name)
        .ok()
        .and_then(|id| host.item_key(&id))
    else {
        return;
    };
    let Some(key) = particle_key("minecraft:item") else {
        return;
    };
    let _ = level.send_particles(
        host,
        &ParticleOptions::item_stack(key, ItemStack::of(item)),
        None,
        at,
        [0.05; 3],
        0.08,
        6,
    );
}

fn particle_key(name: &str) -> Option<ParticleKey> {
    PARTICLE_KEYS
        .guard()
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, key)| *key)
}

// Turns off targets whose time ran out.
pub(super) fn tick(host: &mut dyn ServerHost) {
    let mut lit = std::mem::take(&mut *LIT.guard());
    lit.retain_mut(|(pos, left)| {
        *left -= 1;
        if *left == 0 {
            let _ = host.set_block_property(*pos, "power", "0");
        }
        *left > 0
    });
    LIT.guard().extend(lit);
}

// Water slows the bullet and splashes where it enters. Returns whether it still has strength to go on.
pub(super) fn water(
    host: &mut dyn ServerHost,
    level: LevelRef,
    bullet: &mut Bullet,
    from: [f64; 3],
    to: [f64; 3],
    dry: &mut BTreeSet<[i32; 3]>,
) -> bool {
    if !bullet.wet {
        let steps = (distance(from, to) / 0.5).ceil().max(1.0) as u32;
        for step in 1..=steps {
            let part = f64::from(step) / f64::from(steps);
            let at: [f64; 3] =
                std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * part);
            let pos = at.map(|value| value.floor() as i32);
            if dry.contains(&pos) {
                continue;
            }
            if !in_tag(host, level, pos, WATER) {
                dry.insert(pos);
            } else {
                bullet.wet = true;
                send_burst(host, level, "minecraft:splash", at, 0.15, 0.2, 14, 0.0);
                let _ = level.play_sound(
                    host,
                    "minecraft:entity.generic.splash",
                    at,
                    SoundSource::Neutral,
                    0.5,
                    1.4,
                );
                break;
            }
        }
    }
    if !bullet.wet {
        return true;
    }
    bullet.velocity = bullet.velocity.map(|value| value * 0.5);
    bullet.velocity.iter().map(|value| value * value).sum::<f64>() > 0.6
}

// The noise of a player's shot: sculk sensors hear it, animals flee and hostile mobs may come.
pub(super) fn noise(host: &mut dyn ServerHost, level: LevelRef, shooter: PlayerRef) {
    let entity = shooter.entity();
    let _ = entity.game_event(host, "minecraft:projectile_shoot");
    let Some(at) = entity.position(host) else {
        return;
    };
    let low = at.map(|value| value - NOISE_RANGE);
    let high = at.map(|value| value + NOISE_RANGE);
    let survival = shooter.has_infinite_materials(host) == Some(false);
    for other in level.entities_in(host, low, high).unwrap_or_default() {
        let Some(mob) = host.mob(other) else {
            continue;
        };
        let Some(kind) = other.kind(host).map(|key| key.id(host)) else {
            continue;
        };
        if host.entity_type_is_animal(&kind) {
            let Some(there) = other.position(host) else {
                continue;
            };
            let away = normalize([there[0] - at[0], 0.0, there[2] - at[2]]);
            let goal = std::array::from_fn(|axis| there[axis] + away[axis] * 12.0);
            let _ = mob.move_to(host, goal, 1.6);
        } else if survival
            && host.entity_type_is_enemy(&kind)
            && mob.target(host).is_none()
            && random() < AGGRO_CHANCE
        {
            if let Some(living) = host.living(entity) {
                let _ = mob.set_target(host, Some(living));
            }
        }
    }
}
