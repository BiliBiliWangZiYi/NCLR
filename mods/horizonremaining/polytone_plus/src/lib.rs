//! Polytone Plus — clean-room Horizon native mod extending Horizon's built-in Polytone
//! resource-pack support.
//!
//! No unsafe code, no network access, no filesystem I/O, no external crates.io dependencies.
//! All compatibility transformations operate purely in memory on the active merged resource pack.

#![deny(unsafe_code)]

pub mod block_mods;
pub mod expr_rewrite;
pub mod glsl_compat;
pub mod json;
pub mod pack_compat;
pub mod png_encode;
pub mod target;

use std::collections::BTreeMap;

use mod_api::{self, BlockSoundType, Hooks};

#[derive(Default)]
struct PolytonePlus;

#[mod_api::horizon_mod]
impl Hooks for PolytonePlus {}

/// Entry point called by the `compose_root` RETURN mixin when resource packs load or reload.
pub fn augment_resource_pack<F>(files: &[String], read: F) -> BTreeMap<String, Vec<u8>>
where
    F: Fn(&str) -> Option<Vec<u8>>,
{
    pack_compat::augment_resource_pack(files, read)
}

/// Entry point called by the `sound_type_v2` HEAD mixin to apply Polytone `block_modifiers`
/// `sound_type` overrides.
pub fn apply_sound_override(block_id: &str, sound: &mut BlockSoundType) {
    if let Some(ov) = block_mods::lookup_sound(block_id) {
        sound.volume = ov.volume;
        sound.pitch = ov.pitch;
        sound.break_sound = ov.break_sound;
        sound.step = ov.step;
        sound.place = ov.place;
        sound.hit = ov.hit;
        sound.fall = ov.fall;
    }
}

/// Entry point called by the `map_color_at` HEAD mixin to apply Polytone `block_modifiers`
/// `map_color` overrides, resolving hex colors against Horizon's runtime `MAP_COLORS` palette.
pub fn override_map_color(block_id: &str, palette_rgb: &[u32]) -> Option<u8> {
    block_mods::lookup_map_color(block_id, palette_rgb)
}

/// Entry point called by the `ParticleEngine::add_with` HEAD mixin to honor Polytone's
/// `force_spawn: true`, invisible emitters, and pack custom particles even under
/// `Particles: Minimal` or beyond the 32-block vanilla limiter.
pub fn should_bypass_particle_limiter(particle_id: &str, distance_sq: f64) -> bool {
    pack_compat::should_bypass_particle_limiter(particle_id, distance_sq)
}
