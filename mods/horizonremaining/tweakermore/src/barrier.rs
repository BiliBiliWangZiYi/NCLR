//! `barrierParticleAlwaysVisible`: `ClientLevel.animateTick`'s barrier markers, in creative,
//! without a barrier in hand. The game's own particle function can't be hooked, so the mod
//! samples the same way itself.
use std::sync::OnceLock;

use mod_api::{ClientHost, Hand, ParticleKey, ParticleOptions, Registrar};

static MARKER: OnceLock<ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = MARKER.set(r.particle_key("minecraft:block_marker"));
}

pub fn tick(host: &mut dyn ClientHost, seed: &mut u64) {
    let Some(&marker) = MARKER.get() else { return };
    let Some(level) = host.client_session().client_level() else { return };
    let Some(player) = host.local_player() else { return };
    let creative = player.is_creative(host) == Some(true);
    // With a barrier in hand the game shows the markers itself.
    let held = host.local_held_stack(Hand::Main).map(|s| s.item().id(host)).unwrap_or_default();
    if !creative || held == "minecraft:barrier" {
        return;
    }
    let Some(at) = player.entity().position(host) else { return };
    let at = at.map(|v| v.floor() as i32);
    let mut random = |range: i32| {
        *seed = seed.wrapping_mul(0x5DEE_CE66D).wrapping_add(0xB);
        ((*seed >> 17) % range as u64) as i32
    };
    let mut found = Vec::new();
    for _ in 0..667 {
        for range in [16, 32] {
            let pos = at.map(|v| v + random(range) - random(range));
            if level.block_state(host, pos).is_some_and(|s| s.block().id(host) == "minecraft:barrier") {
                found.push(pos);
            }
        }
    }
    let options = ParticleOptions::block(marker, "item/barrier".to_string(), 0x00FF_FFFF);
    for pos in found {
        host.add_particle(&options, pos.map(|v| f64::from(v) + 0.5), [0.0; 3]);
    }
}
