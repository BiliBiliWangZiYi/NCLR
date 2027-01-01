//! `client/handler/RayTraceHandler.java`.

use crate::mc::{BlockPos, HitResult, HitResultType, Mth, Vec3};
use mod_api::{ClientHost, ClipBlock, ClipFluid, LevelRef, PlayerRef};

/// `world.clip(new ClipContext(startPos, startPos.add(ray), blockMode, fluidMode, entity))`. A clip
/// Horizon cannot answer (a ray into an unloaded column) is a miss, as an unloaded chunk's air is.
pub fn ray_trace(
    host: &dyn ClientHost,
    world: LevelRef,
    start_pos: Vec3,
    ray: Vec3,
    block_mode: ClipBlock,
    fluid_mode: ClipFluid,
) -> HitResult {
    let end = start_pos.add(ray);
    clip(host, world, start_pos, end, block_mode, fluid_mode)
}

/// `world.clip(context)`.
pub fn clip(
    host: &dyn ClientHost,
    world: LevelRef,
    from: Vec3,
    to: Vec3,
    block_mode: ClipBlock,
    fluid_mode: ClipFluid,
) -> HitResult {
    match world.clip(host, from.to_array(), to.to_array(), block_mode, fluid_mode) {
        Some(hit) if !hit.miss => HitResult {
            kind: HitResultType::Block,
            block_pos: BlockPos::new(hit.block[0], hit.block[1], hit.block[2]),
        },
        Some(hit) => HitResult {
            kind: HitResultType::Miss,
            block_pos: BlockPos::new(hit.block[0], hit.block[1], hit.block[2]),
        },
        None => HitResult { kind: HitResultType::Miss, block_pos: BlockPos::new(0, 0, 0) },
    }
}

/// `getEntityParams(player)`: the eye position and the unit look vector.
pub fn get_entity_params(host: &dyn ClientHost, player: PlayerRef) -> Option<(Vec3, Vec3)> {
    // Get the player's current rotation
    let [yaw, pitch] = host.local_rotation()?;

    // Calculate eye position
    let [x, y, z] = player.entity().position(host)?;
    let pos = Vec3::new(x, y, z);
    let eye_height = player.entity().eye_height(host)?;
    let ray_pos = Vec3::new(pos.x, pos.y + eye_height, pos.z);

    // Calculate look direction vector
    let yaw_rad = yaw * std::f32::consts::PI / 180.0;
    let pitch_rad = pitch * std::f32::consts::PI / 180.0;

    let horizontal_factor = -Mth::cos(f64::from(pitch_rad));
    let x = Mth::sin(f64::from(yaw_rad)) * horizontal_factor;
    let y = -Mth::sin(f64::from(pitch_rad));
    let z = -Mth::cos(f64::from(yaw_rad)) * horizontal_factor;

    let ray = Vec3::new(f64::from(x), f64::from(y), f64::from(z)).normalize();

    Some((ray_pos, ray))
}
