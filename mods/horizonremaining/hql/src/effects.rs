//! Visual effects left out, each behind a switch of its own, all off to begin with: particles by
//! family, the rain and snow curtain, and the pictures drawn over the view. The server's particles
//! are still read where a feature needs them: only their drawing is skipped.

use crate::{lockable, on};
use mod_api::{BlockScreenEffect, ClientHost, ParticleKey};
use crate::compat::CameraOverlay;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// The switches of the particle families, each with what it takes away.
pub const FAMILIES: [(&str, &[&str]); 10] = [
    ("fx_rain", &["rain"]),
    ("fx_drips", &[
        "dripping_water", "falling_water", "dripping_lava", "falling_lava", "landing_lava", "dripping_honey", "falling_honey",
        "landing_honey", "dripping_obsidian_tear", "falling_obsidian_tear", "landing_obsidian_tear", "dripping_dripstone_water",
        "falling_dripstone_water", "dripping_dripstone_lava", "falling_dripstone_lava",
    ]),
    ("fx_water_bits", &["splash", "bubble", "bubble_pop", "bubble_column_up", "current_down", "underwater"]),
    ("fx_lava", &["lava"]),
    ("fx_flames", &["flame", "small_flame", "soul_fire_flame"]),
    ("fx_smoke", &["smoke", "large_smoke", "white_smoke", "campfire_cosy_smoke", "campfire_signal_smoke"]),
    ("fx_potions", &["effect", "entity_effect", "instant_effect", "witch"]),
    ("fx_hits", &["crit", "enchanted_hit", "damage_indicator", "sweep_attack"]),
    ("fx_blocks", &["block"]),
    ("fx_ambient", &["ash", "white_ash", "crimson_spore", "warped_spore", "spore_blossom_air", "mycelium", "portal"]),
];
/// The switches of what is not a particle.
pub const SCREEN: [&str; 6] = ["fx_fire", "fx_weather", "fx_underwater", "fx_portal", "fx_vignette", "fx_pumpkin"];

/// The particles' numbers, each with the bit of its family.
pub static KINDS: OnceLock<Vec<(ParticleKey, u32)>> = OnceLock::new();
/// The families left out: a particle is made where the settings can't be read.
static HIDDEN: AtomicU32 = AtomicU32::new(0);

/// Each tick: which families are asked for.
pub fn follow(host: &dyn ClientHost) {
    let mask = if lockable(host) {
        FAMILIES.iter().enumerate().filter(|(_, (key, _))| on(host, key)).fold(0, |mask, (n, _)| mask | 1 << n)
    } else {
        0
    };
    HIDDEN.store(mask, Relaxed);
}
/// Whether a particle about to be made is left out.
pub fn clears(kind: ParticleKey) -> bool {
    let mask = HIDDEN.load(Relaxed);
    mask != 0 && KINDS.get().is_some_and(|kinds| kinds.iter().any(|(k, n)| *k == kind && mask & 1 << n != 0))
}
/// Whether the rain and snow curtain is left out.
pub fn weather(host: &dyn ClientHost) -> bool {
    lockable(host) && on(host, "fx_weather")
}
/// Whether an overlay of the first person view is left out. The one of a block the eye is inside
/// stays: without it the walls could be seen through.
pub fn block_overlay(host: &dyn ClientHost, effect: BlockScreenEffect) -> bool {
    let key = match effect {
        BlockScreenEffect::Fire => "fx_fire",
        BlockScreenEffect::Water => "fx_underwater",
        BlockScreenEffect::Block => return false,
    };
    lockable(host) && on(host, key)
}
/// Whether an overlay of the HUD is left out.
pub fn overlay(host: &dyn ClientHost, overlay: CameraOverlay) -> bool {
    let key = match overlay {
        CameraOverlay::Portal => "fx_portal",
        CameraOverlay::Vignette => "fx_vignette",
        CameraOverlay::Equipment => "fx_pumpkin",
        _ => return false,
    };
    lockable(host) && on(host, key)
}

#[cfg(test)]
mod tests {
    use super::{FAMILIES, SCREEN};

    #[test]
    fn every_effect_has_its_own_switch_and_family() {
        let mut keys: Vec<&str> = FAMILIES.iter().map(|f| f.0).chain(SCREEN).collect();
        let mut kinds: Vec<&str> = FAMILIES.iter().flat_map(|f| f.1.iter().copied()).collect();
        for list in [&mut keys, &mut kinds] {
            let all = list.len();
            list.sort_unstable();
            list.dedup();
            assert_eq!(list.len(), all);
        }
        assert!(FAMILIES.len() <= 32);
    }
}
