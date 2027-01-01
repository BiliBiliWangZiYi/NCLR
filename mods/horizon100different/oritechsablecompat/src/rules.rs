//! Pure domain rules for Oritech-Sable Compat (`oritechsablecompat`).
//!
//! Zero Horizon types live here so every algorithm, constant, and state machine
//! can be unit-tested directly in `tests/logic/`.
//!
//! Clean-room Rust rewrite of all 9 mixin behaviors in
//! `oritechsablecompat-0.2.0-RELEASE.jar` (MIT, by mallowwww).

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "oritechsablecompat";

// ---------------------------------------------------------------------------
// Upstream constants
// ---------------------------------------------------------------------------

// AutoPlayingSoundKeyFrameHandlerMixin
pub const SOUND_COOLDOWN_TICKS: i64 = 30;
pub const SOUND_ATTENUATION_DIVISOR: f64 = 4.0;
pub const SOUND_MAX_DISTANCE: f64 = 25.0;
pub const SOUND_MIN_SPEED: f32 = 0.125;
pub const SOUND_MAX_SPEED: f32 = 8.0;
pub const SOUND_VOLUME_SCALE: f64 = 0.5;
pub const SOUND_PITCH_RANDOM_RANGE: f32 = 0.15;

// BlockOutlineRendererMixin
pub const OUTLINE_INFLATE: f64 = 0.005;
pub const OUTLINE_ALPHA: f32 = 0.7;
pub const UNSTABLE_CONTAINER_SOURCE_TAGS: [&str; 3] = [
    "oritech:unstable_container_sources_low",
    "oritech:unstable_container_sources_medium",
    "oritech:unstable_container_sources_high",
];

// EndericLaserBlockEntityMixin
pub const LASER_DIR_MAX_LEN: f64 = 3.2e7;
pub const LASER_DIR_MIN_LEN: f64 = 0.2;
pub const LASER_HEAD_ADVANCE: f64 = 1.25;
pub const LASER_RAY_STEP_EPS: f64 = 0.001;
pub const LASER_MAX_CLIP_ITERS: usize = 64;
pub const LASER_DIST_SQ_EPS: f64 = 1.0e-6;
pub const LASER_MIN_TARGET_DIST: f32 = 1.0;
pub const LASER_FAST_BREAK_DIVISOR: i32 = 8;

// GenericPipeBlockMixin
pub const PIPE_INTERACT_REACH: f64 = 5.0;

// LaserArmRendererMixin
pub const BEAM_START_OFFSET: Vec3 = Vec3 { x: 0.0, y: 1.65, z: 0.0 };
pub const BEAM_LERP_ALPHA: f32 = 0.06;
pub const BEAM_BASE_RADIUS: f64 = 0.03;
pub const BEAM_PULSE_FREQ: f64 = 0.3;
pub const BEAM_PULSE_AMP: f64 = 0.015;
pub const BEAM_CORE_WIDTH_FACTOR: f32 = 0.2;
pub const FULLBRIGHT_LIGHT: i32 = 15_728_880;
/// Outer beam start ARGB color (`-1718947105` in `LaserArmRendererMixin#postRender`).
pub const BEAM_OUTER_COLOR_START: u32 = 0x998A_F2DF;
/// Outer beam end ARGB color (`-1726784688` in `LaserArmRendererMixin#postRender`).
pub const BEAM_OUTER_COLOR_END: u32 = 0x9913_5B50;
pub const DEEPDRILL_OFFSET_SCALE: f32 = 0.5;
pub const IMPACT_PARTICLE_THRESHOLD: f64 = 0.7;
pub const IMPACT_BACK_OFFSET: f64 = 0.6;
pub const IMPACT_JITTER: Vec3 = Vec3 { x: 0.8, y: 0.6, z: 0.8 };
pub const ATOMIC_FORGE_Y_OFFSET: f64 = 0.2;

// NuclearExplosionEntityMixin
pub const NUKE_SPHERE_RADIUS_OFFSET: i32 = 7;
pub const NUKE_SPHERE_STRENGTH: i32 = 200;
pub const NUKE_SOUND_VOLUME: f32 = 30.0;
pub const NUKE_SOUND_PITCH: f32 = 1.0;
/// In `NuclearExplosionEntityMixin`, the shadowed `size` field is initialized to `0`.
pub const NUKE_SHADOWED_DEFAULT_SIZE: i32 = 0;

// NukeBlockMixin
pub const BORING_NUKE_POWER: f32 = 3.0;
pub const BORING_NUKE_FIRE: bool = true;
pub const BORING_NUKE_SOUND_ID: &str = "minecraft:block.lava.pop";
pub const REACTOR_NUKE_SOUND_ID: &str = "minecraft:entity.tnt.primed";
pub const REACTOR_EXPLOSION_MEDIUM_BLOCK_ID: &str = "oritech:reactor_explosion_medium";

// ---------------------------------------------------------------------------
// Basic validation & 3D math
// ---------------------------------------------------------------------------

/// Return whether `id` uses valid Horizon/MC identifier characters.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// 3D double-precision vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length_sq(self) -> f64 {
        self.dot(self)
    }

    pub fn length(self) -> f64 {
        self.length_sq().sqrt()
    }

    pub fn distance_sq(self, o: Self) -> f64 {
        self.sub(o).length_sq()
    }

    pub fn distance(self, o: Self) -> f64 {
        self.distance_sq(o).sqrt()
    }

    pub fn normalize(self) -> Self {
        let len = self.length();
        if len > 1.0e-12 {
            self.scale(1.0 / len)
        } else {
            Self::ZERO
        }
    }

    pub fn floor_block_pos(self) -> BlockPos {
        BlockPos::new(self.x.floor() as i32, self.y.floor() as i32, self.z.floor() as i32)
    }

    pub fn approx_eq(self, o: Self, eps: f64) -> bool {
        (self.x - o.x).abs() <= eps && (self.y - o.y).abs() <= eps && (self.z - o.z).abs() <= eps
    }
}

/// Unit quaternion `(x, y, z, w)` for rigid sublevel orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Quat {
    pub const IDENTITY: Self = Self { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }

    pub fn from_axis_angle(axis: Vec3, radians: f64) -> Self {
        let a = axis.normalize();
        let half = radians * 0.5;
        let (s, c) = half.sin_cos();
        Self::new(a.x * s, a.y * s, a.z * s, c)
    }

    pub fn conjugate(self) -> Self {
        Self::new(-self.x, -self.y, -self.z, self.w)
    }

    /// Rotate vector `v` by quaternion `self` (`q * v * q^-1`).
    pub fn rotate_vec(self, v: Vec3) -> Vec3 {
        let qv = Vec3::new(self.x, self.y, self.z);
        let t = qv.cross(v).scale(2.0);
        v.add(t.scale(self.w)).add(qv.cross(t))
    }

    pub fn rotate_vec_inverse(self, v: Vec3) -> Vec3 {
        self.conjugate().rotate_vec(v)
    }
}

/// Rigid sublevel pose mirroring Sable's `Pose3d` / `Pose3dc`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose3d {
    pub position: Vec3,
    pub orientation: Quat,
    pub rotation_point: Vec3,
    pub scale: Vec3,
}

impl Default for Pose3d {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Pose3d {
    pub const IDENTITY: Self = Self {
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        rotation_point: Vec3::ZERO,
        scale: Vec3 { x: 1.0, y: 1.0, z: 1.0 },
    };

    pub const fn translation(dx: f64, dy: f64, dz: f64) -> Self {
        Self {
            position: Vec3::new(dx, dy, dz),
            orientation: Quat::IDENTITY,
            rotation_point: Vec3::ZERO,
            scale: Vec3::new(1.0, 1.0, 1.0),
        }
    }

    /// Local sublevel space -> world space (`projectOutOfSubLevel`).
    pub fn transform_position(self, local: Vec3) -> Vec3 {
        let centered = local.sub(self.rotation_point);
        let scaled = Vec3::new(
            centered.x * self.scale.x,
            centered.y * self.scale.y,
            centered.z * self.scale.z,
        );
        self.orientation.rotate_vec(scaled).add(self.position)
    }

    /// World space -> local sublevel space (`transformPositionInverse`).
    pub fn transform_position_inverse(self, world: Vec3) -> Vec3 {
        let unrotated = self.orientation.rotate_vec_inverse(world.sub(self.position));
        let unscaled = Vec3::new(
            if self.scale.x.abs() > 1.0e-12 { unrotated.x / self.scale.x } else { unrotated.x },
            if self.scale.y.abs() > 1.0e-12 { unrotated.y / self.scale.y } else { unrotated.y },
            if self.scale.z.abs() > 1.0e-12 { unrotated.z / self.scale.z } else { unrotated.z },
        );
        unscaled.add(self.rotation_point)
    }

    /// Transform a direction/normal from world space into local sublevel space.
    pub fn transform_normal_inverse(self, world_dir: Vec3) -> Vec3 {
        self.orientation.rotate_vec_inverse(world_dir)
    }

    pub fn is_identity_translation(&self) -> bool {
        self.position.length_sq() <= 1.0e-18
            && self.rotation_point.length_sq() <= 1.0e-18
            && (self.orientation.w.abs() - 1.0).abs() <= 1.0e-12
            && (self.scale.x - 1.0).abs() <= 1.0e-12
            && (self.scale.y - 1.0).abs() <= 1.0e-12
            && (self.scale.z - 1.0).abs() <= 1.0e-12
    }
}

/// Integer block coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const ZERO: Self = Self { x: 0, y: 0, z: 0 };

    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn center(self) -> Vec3 {
        Vec3::new(self.x as f64 + 0.5, self.y as f64 + 0.5, self.z as f64 + 0.5)
    }

    pub const fn lower_corner(self) -> Vec3 {
        Vec3::new(self.x as f64, self.y as f64, self.z as f64)
    }

    pub const fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    pub const fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub const fn unit_at(pos: BlockPos) -> Self {
        Self::new(
            Vec3::new(pos.x as f64, pos.y as f64, pos.z as f64),
            Vec3::new(pos.x as f64 + 1.0, pos.y as f64 + 1.0, pos.z as f64 + 1.0),
        )
    }

    pub fn center(self) -> Vec3 {
        Vec3::new(
            (self.min.x + self.max.x) * 0.5,
            (self.min.y + self.max.y) * 0.5,
            (self.min.z + self.max.z) * 0.5,
        )
    }

    pub fn contains_point(self, p: Vec3) -> bool {
        p.x >= self.min.x
            && p.x <= self.max.x
            && p.y >= self.min.y
            && p.y <= self.max.y
            && p.z >= self.min.z
            && p.z <= self.max.z
    }

    pub fn contains_block(self, pos: BlockPos) -> bool {
        self.contains_point(pos.center())
    }
}

/// Six cardinal directions matching Minecraft's `Direction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Direction {
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    pub const fn normal(self) -> (i32, i32, i32) {
        match self {
            Self::Down => (0, -1, 0),
            Self::Up => (0, 1, 0),
            Self::North => (0, 0, -1),
            Self::South => (0, 0, 1),
            Self::West => (-1, 0, 0),
            Self::East => (1, 0, 0),
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }

    /// Equivalent to `Direction.getNearest(dx, dy, dz)`.
    pub fn nearest(dx: f64, dy: f64, dz: f64) -> Self {
        let mut best = Self::North;
        let mut best_dot = f64::NEG_INFINITY;
        for dir in Self::ALL {
            let (nx, ny, nz) = dir.normal();
            let dot = dx * nx as f64 + dy * ny as f64 + dz * nz as f64;
            if dot > best_dot {
                best_dot = dot;
                best = dir;
            }
        }
        best
    }
}

/// Mirror of Oritech `Geometry.offsetToWorldPosition(facing, offset, origin)`.
pub fn geometry_offset_to_world_pos(facing: Direction, offset: BlockPos, origin: BlockPos) -> BlockPos {
    let rotated = match facing {
        Direction::North => BlockPos::new(offset.x, offset.y, offset.z),
        Direction::South => BlockPos::new(-offset.x, offset.y, -offset.z),
        Direction::East => BlockPos::new(-offset.z, offset.y, offset.x),
        Direction::West => BlockPos::new(offset.z, offset.y, -offset.x),
        Direction::Up => BlockPos::new(offset.x, -offset.z, offset.y),
        Direction::Down => BlockPos::new(offset.x, offset.z, -offset.y),
    };
    origin.add(rotated)
}

/// Mirror of Oritech `Geometry.worldToOffsetPosition(facing, worldPos, origin)`.
pub fn geometry_world_to_offset_pos(facing: Direction, world: Vec3, origin: Vec3) -> Vec3 {
    let rel = world.sub(origin);
    match facing {
        Direction::North => rel,
        Direction::South => Vec3::new(-rel.x, rel.y, -rel.z),
        Direction::East => Vec3::new(rel.z, rel.y, -rel.x),
        Direction::West => Vec3::new(-rel.z, rel.y, rel.x),
        Direction::Up => Vec3::new(rel.x, rel.z, -rel.y),
        Direction::Down => Vec3::new(rel.x, -rel.z, rel.y),
    }
}

// ---------------------------------------------------------------------------
// 1. AutoPlayingSoundKeyFrameHandlerMixin
// ---------------------------------------------------------------------------

/// Parsed GeckoLib sound keyframe `"sound_id|volume|pitch"`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedSoundKeyframe {
    pub sound_id: String,
    pub base_volume: f32,
    pub base_pitch: f32,
}

/// Parse `"ns:sound|vol|pitch"` exactly as `AutoPlayingSoundKeyFrameHandlerMixin#handle`.
pub fn parse_sound_keyframe(raw: &str) -> Option<ParsedSoundKeyframe> {
    let mut parts = raw.split('|');
    let sound_id = parts.next()?.trim();
    if sound_id.is_empty() {
        return None;
    }
    let base_volume = parts
        .next()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(1.0);
    let base_pitch = parts
        .next()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(1.0);
    Some(ParsedSoundKeyframe {
        sound_id: sound_id.to_owned(),
        base_volume,
        base_pitch,
    })
}

/// Distance attenuation `min(1.0, 1.0 / (dist / 4.0))`; returns `None` when `dist > 25.0`.
pub fn sound_attenuation(distance: f64) -> Option<f64> {
    if distance > SOUND_MAX_DISTANCE {
        return None;
    }
    if distance <= 0.0 {
        return Some(1.0);
    }
    Some((1.0 / (distance / SOUND_ATTENUATION_DIVISOR)).min(1.0))
}

/// Clamp animation playback speed into `[0.125, 8.0]`.
pub fn clamp_sound_speed(speed: f32) -> f32 {
    speed.clamp(SOUND_MIN_SPEED, SOUND_MAX_SPEED)
}

/// `1.0 + rand * 0.15` where `rand` is in `[0.0, 1.0)`.
pub fn pitch_random_multiplier(rand01: f32) -> f32 {
    rand01.clamp(0.0, 1.0) * SOUND_PITCH_RANDOM_RANGE + 1.0
}

/// Final computed volume/pitch/position for a sound keyframe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundKeyframeParams {
    pub position: Vec3,
    pub attenuation: f64,
    pub volume: f32,
    pub pitch: f32,
}

/// Compute volume, pitch, and projected sound position for a keyframe event.
pub fn compute_keyframe_sound_params(
    camera_pos: Vec3,
    source_local_pos: Vec3,
    sublevel_pose: Option<Pose3d>,
    speed: f32,
    base_volume: f32,
    base_pitch: f32,
    machine_volume_multiplier: f64,
    rand_vol: f32,
    rand_pitch: f32,
) -> Option<SoundKeyframeParams> {
    let world_pos = match sublevel_pose {
        Some(pose) => pose.transform_position(source_local_pos),
        None => source_local_pos,
    };
    let distance = camera_pos.distance(world_pos);
    let attenuation = sound_attenuation(distance)?;
    let clamped_speed = clamp_sound_speed(speed);
    let vol_rand = pitch_random_multiplier(rand_vol) as f64;
    let pitch_rand = pitch_random_multiplier(rand_pitch);

    let volume = base_volume
        * (machine_volume_multiplier * vol_rand * attenuation * SOUND_VOLUME_SCALE) as f32;
    let pitch = base_pitch * (clamped_speed * pitch_rand);

    Some(SoundKeyframeParams {
        position: world_pos,
        attenuation,
        volume,
        pitch,
    })
}

/// Per-sound-event 30-tick cooldown tracker.
#[derive(Clone, Debug, Default)]
pub struct SoundCooldownTracker {
    last_played_at: BTreeMap<String, i64>,
}

impl SoundCooldownTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` and records `game_time` if cooldown (`>= 30` ticks) elapsed.
    pub fn try_acquire(&mut self, sound_id: &str, game_time: i64) -> bool {
        let last = self.last_played_at.get(sound_id).copied().unwrap_or(0);
        if game_time.saturating_sub(last) < SOUND_COOLDOWN_TICKS {
            return false;
        }
        self.last_played_at.insert(sound_id.to_owned(), game_time);
        true
    }

    pub fn last_played(&self, sound_id: &str) -> Option<i64> {
        self.last_played_at.get(sound_id).copied()
    }
}

// ---------------------------------------------------------------------------
// 2. EndericLaserBlockEntityMixin
// ---------------------------------------------------------------------------

/// Validate raycast direction length (`0.2 <= len <= 3.2e7`).
pub fn valid_ray_direction(dir: Vec3) -> bool {
    let len = dir.length();
    (LASER_DIR_MIN_LEN..=LASER_DIR_MAX_LEN).contains(&len)
}

/// Offset laser start point forward by `1.25` blocks along normalized direction.
pub fn advance_laser_ray(laser_head: Vec3, dir: Vec3) -> Vec3 {
    laser_head.add(dir.normalize().scale(LASER_HEAD_ADVANCE))
}

/// Check if a block should be skipped during laser raycasting.
pub fn should_skip_laser_block(
    is_air: bool,
    has_fluid: bool,
    is_passthrough_tag: bool,
    hunter_addons: i32,
    is_redstone_conductor: bool,
) -> bool {
    is_air || has_fluid || is_passthrough_tag || (hunter_addons > 0 && !is_redstone_conductor)
}

/// Effective area-mining radius capped by `(floor(distance) - 1)`.
pub fn effective_area_size(area_size: i32, distance: f64) -> i32 {
    let max_from_dist = (distance as i32) - 1;
    area_size.min(max_from_dist)
}

/// Upstream `findNextBlockBreakTarget` only expands into area mining when `effective_area_size > 1`.
pub fn should_expand_area_mining(effective_area_size: i32) -> bool {
    effective_area_size > 1
}

/// Redirect a used `MachineCoreBlock` hit to its controller position (`trySetNewTarget` lines 936-960).
pub fn resolve_laser_target_pos(
    is_used_machine_core: bool,
    controller_pos: Option<BlockPos>,
    hit_pos: BlockPos,
) -> BlockPos {
    if is_used_machine_core
        && let Some(ctrl) = controller_pos
    {
        ctrl
    } else {
        hit_pos
    }
}

/// Select the final `basicRaycast` hit: prefer `sublevel_aware_hit` only when `first_hit` is skippable.
pub fn select_basic_raycast_hit<T>(first_hit: T, skip_first: bool, sublevel_aware_hit: T) -> T {
    if skip_first {
        sublevel_aware_hit
    } else {
        first_hit
    }
}

/// Exact distance helper from `EndericLaserBlockEntityMixin#manhattanDist`.
/// Note: upstream literally wrote `abs((b.x - a.x) + (b.y - a.y) + (b.z - a.z))`.
pub fn orig_signed_manhattan_dist(a: Vec3, b: Vec3) -> f32 {
    ((b.x - a.x) + (b.y - a.y) + (b.z - a.z)).abs() as f32
}

/// Standard L1 Manhattan distance (`|dx| + |dy| + |dz|`).
pub fn manhattan_dist_l1(a: Vec3, b: Vec3) -> f32 {
    ((b.x - a.x).abs() + (b.y - a.y).abs() + (b.z - a.z).abs()) as f32
}

/// Compute energy needed to break a target block with the laser arm.
pub fn target_energy_needed(
    base_energy: i32,
    hardness: f32,
    hardness_exp: f64,
    efficiency: f32,
    fast_breaking_tag: bool,
) -> i32 {
    let mut energy =
        (base_energy as f64 * (hardness as f64).powf(hardness_exp) * efficiency as f64) as i32;
    if fast_breaking_tag {
        energy /= LASER_FAST_BREAK_DIVISOR;
    }
    energy
}

/// Result of validating a candidate laser block target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaserTargetDecision {
    pub accepted: bool,
    pub distance: f32,
    pub energy_needed: i32,
}

/// Validate a laser target using exact upstream rules (projected positions).
#[allow(clippy::too_many_arguments)]
pub fn validate_laser_target(
    laser_world_pos: Vec3,
    target_world_pos: Vec3,
    range: i32,
    destroy_time: f32,
    is_air: bool,
    is_laser_arm: bool,
    base_energy: i32,
    hardness_exp: f64,
    efficiency: f32,
    fast_breaking_tag: bool,
) -> LaserTargetDecision {
    let dist = orig_signed_manhattan_dist(target_world_pos, laser_world_pos);
    if dist > range as f32
        || (destroy_time as f64) < 0.0
        || is_air
        || is_laser_arm
        || dist < LASER_MIN_TARGET_DIST
    {
        return LaserTargetDecision {
            accepted: false,
            distance: dist,
            energy_needed: 0,
        };
    }
    LaserTargetDecision {
        accepted: true,
        distance: dist,
        energy_needed: target_energy_needed(
            base_energy,
            destroy_time,
            hardness_exp,
            efficiency,
            fast_breaking_tag,
        ),
    }
}

/// Transform a laser's visual target into sublevel-local space.
pub fn visual_target_in_sublevel(
    hunter_addons: i32,
    living_eye_world: Option<Vec3>,
    block_target_local: BlockPos,
    sublevel_last_pose: Option<Pose3d>,
    sublevel_render_pose: Option<Pose3d>,
) -> Vec3 {
    if hunter_addons > 0
        && let Some(eye) = living_eye_world
    {
        let adjusted = Vec3::new(eye.x - 0.5, eye.y, eye.z - 0.5);
        return match sublevel_last_pose {
            Some(pose) => pose.transform_position_inverse(adjusted),
            None => adjusted,
        };
    }
    let center = block_target_local.center();
    match sublevel_render_pose {
        Some(render_pose) => {
            // Mirror upstream `getVisualTarget`: project local block center out via
            // Sable's logical pose, then invert into the client's `renderPose`.
            let world = match sublevel_last_pose {
                Some(logical_pose) => logical_pose.transform_position(center),
                None => center,
            };
            render_pose.transform_position_inverse(world)
        }
        None => center,
    }
}

/// Sublevel-aware clip loop mirroring `clipIgnoringSubLevelAware` (max 64 iterations).
pub fn clip_ignoring_sublevel_aware<F, P>(
    start: Vec3,
    end: Vec3,
    mut clip_once: F,
    mut should_skip: P,
) -> Option<(BlockPos, Vec3)>
where
    F: FnMut(Vec3, Vec3) -> Option<(BlockPos, Vec3)>,
    P: FnMut(BlockPos) -> bool,
{
    let dir = end.sub(start).normalize();
    let mut cursor = start;
    let mut last_hit = None;
    for _ in 0..LASER_MAX_CLIP_ITERS {
        let hit = clip_once(cursor, end)?;
        last_hit = Some(hit);
        if !should_skip(hit.0) {
            return Some(hit);
        }
        cursor = hit.1.add(dir.scale(LASER_RAY_STEP_EPS));
        if cursor.distance_sq(end) <= LASER_DIST_SQ_EPS {
            break;
        }
    }
    last_hit
}

// ---------------------------------------------------------------------------
// 3. GenericPipeBlockMixin
// ---------------------------------------------------------------------------

/// Ray-AABB slab intersection returning `(hit_distance, hit_point)` if hit.
pub fn clip_aabb(aabb: Aabb, origin: Vec3, end: Vec3) -> Option<(f64, Vec3)> {
    let dir = end.sub(origin);
    let mut t_min = 0.0_f64;
    let mut t_max = 1.0_f64;

    let axes = [
        (origin.x, dir.x, aabb.min.x, aabb.max.x),
        (origin.y, dir.y, aabb.min.y, aabb.max.y),
        (origin.z, dir.z, aabb.min.z, aabb.max.z),
    ];

    for (o, d, min_b, max_b) in axes {
        if d.abs() <= 1.0e-12 {
            if o < min_b || o > max_b {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (min_b - o) * inv;
            let mut t2 = (max_b - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }

    let hit = origin.add(dir.scale(t_min));
    Some((hit.distance(origin), hit))
}

/// Port of `GenericPipeBlockMixin#getInteractDirection`.
///
/// Transforms player eye position and view vector into sublevel space via `pose`,
/// ray-casts up to `5.0` blocks against `active_shapes` (local `[0,1]`-relative boxes),
/// skipping the last shape only if an earlier shape was already hit.
pub fn resolve_pipe_interact_direction(
    active_shapes: &[Aabb],
    eye_world: Vec3,
    view_world: Vec3,
    block_pos: BlockPos,
    pose: Pose3d,
) -> Option<Direction> {
    if active_shapes.is_empty() {
        return None;
    }
    let eye_local = pose.transform_position_inverse(eye_world);
    let view_local = pose.transform_normal_inverse(view_world);
    let end_local = eye_local.add(view_local.scale(PIPE_INTERACT_REACH));
    let block_origin = block_pos.lower_corner();

    let last_idx = active_shapes.len() - 1;
    let mut best_shape = active_shapes[0];
    let mut best_dist = f64::MAX;
    let mut best_hit = Vec3::ZERO;

    for (idx, &shape) in active_shapes.iter().enumerate() {
        let world_box = Aabb::new(shape.min.add(block_origin), shape.max.add(block_origin));
        let Some((dist, hit)) = clip_aabb(world_box, eye_local, end_local) else {
            continue;
        };
        if idx == last_idx && best_dist < f64::MAX {
            continue;
        }
        if dist < best_dist {
            best_dist = dist;
            best_shape = shape;
            best_hit = hit;
        }
    }

    let shape_center = best_shape.center();
    let mut offset = shape_center.sub(Vec3::new(0.5, 0.5, 0.5));
    if offset == Vec3::ZERO {
        offset = best_hit.sub(shape_center.add(block_origin));
    }
    Some(Direction::nearest(offset.x, offset.y, offset.z))
}

// ---------------------------------------------------------------------------
// 4. LaserArmRendererMixin
// ---------------------------------------------------------------------------

/// Compute the beam target offset when targeting an Atomic Forge.
pub fn atomic_forge_target_offset(laser_world: Vec3, visual_target: Vec3) -> Vec3 {
    let x_off = if laser_world.x < visual_target.x { -0.5 } else { 0.5 };
    let z_off = if laser_world.z < visual_target.z { -0.5 } else { 0.5 };
    Vec3::new(x_off, ATOMIC_FORGE_Y_OFFSET, z_off)
}

/// Pulsing laser beam thickness `0.03 + sin((game_time + partial_tick) * 0.3) * 0.015`.
pub fn beam_thickness(game_time: i64, partial_tick: f32) -> f32 {
    let t = game_time as f64 + partial_tick as f64;
    (BEAM_BASE_RADIUS + (t * BEAM_PULSE_FREQ).sin() * BEAM_PULSE_AMP) as f32
}

/// Core inner beam thickness (`0.2 * thickness`).
pub fn core_beam_thickness(outer_thickness: f32) -> f32 {
    outer_thickness * BEAM_CORE_WIDTH_FACTOR
}

/// Linear interpolation between two `Vec3` positions.
pub fn lerp_vec3(a: Vec3, b: Vec3, alpha: f32) -> Vec3 {
    let t = alpha as f64;
    Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t)
}

/// Impact flame particle origin: `target + (0.5, 0, 0.5) - dir * 0.6`.
pub fn impact_particle_pos(visual_target: Vec3, beam_dir: Vec3) -> Vec3 {
    visual_target
        .add(Vec3::new(0.5, 0.0, 0.5))
        .sub(beam_dir.normalize().scale(IMPACT_BACK_OFFSET))
}

/// Compute local beam endpoint in renderer frame.
pub fn laser_beam_endpoint(facing: Direction, visual_target: Vec3, laser_world: Vec3) -> Vec3 {
    geometry_world_to_offset_pos(facing, visual_target, laser_world).add(BEAM_START_OFFSET)
}

// ---------------------------------------------------------------------------
// 5. BlockOutlineRendererMixin
// ---------------------------------------------------------------------------

/// Machine category affecting multiblock placement preview orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachinePreviewKind {
    LargeStorage,
    AugmentResearchStation,
    MultiblockMachine,
    RefineryModule,
    Other,
}

/// Resolve multiblock placement preview anchor position (`BlockOutlineRendererMixin` lines 271-285).
/// Unstable containers preview in-place on `hit_pos`; normal block items offset by `hit_direction`.
pub fn resolve_preview_anchor(
    hit_pos: BlockPos,
    hit_direction: Direction,
    is_unstable_container: bool,
) -> BlockPos {
    if is_unstable_container {
        hit_pos
    } else {
        let (dx, dy, dz) = hit_direction.normal();
        hit_pos.add(BlockPos::new(dx, dy, dz))
    }
}

/// Check whether a target block matches any of Oritech's unstable-container source tags.
pub fn is_valid_unstable_container_source(has_low: bool, has_medium: bool, has_high: bool) -> bool {
    has_low || has_medium || has_high
}

/// Port of facing selection in `BlockOutlineRendererMixin#renderBlockPlacementPreviewOutline`.
pub fn resolve_preview_facing(
    kind: MachinePreviewKind,
    state_facing: Direction,
    player_dir: Direction,
    nearest_view_dir: Direction,
) -> Direction {
    match kind {
        MachinePreviewKind::LargeStorage => player_dir.opposite(),
        MachinePreviewKind::AugmentResearchStation => nearest_view_dir,
        MachinePreviewKind::MultiblockMachine | MachinePreviewKind::RefineryModule => state_facing,
        MachinePreviewKind::Other => state_facing.opposite(),
    }
}

/// Build relative unit AABBs for a multiblock preview (always including `(0, 0, 0)`).
pub fn build_preview_boxes(
    core_positions: &[BlockPos],
    facing: Direction,
    origin: BlockPos,
) -> Vec<Aabb> {
    let mut boxes = Vec::with_capacity(core_positions.len() + 1);
    for &core in core_positions {
        let rel = geometry_offset_to_world_pos(facing, core, origin).sub(origin);
        boxes.push(Aabb::unit_at(rel));
    }
    let self_rel = geometry_offset_to_world_pos(facing, BlockPos::ZERO, origin).sub(origin);
    boxes.push(Aabb::unit_at(self_rel));
    boxes
}

// ---------------------------------------------------------------------------
// 6. NukeBlockMixin
// ---------------------------------------------------------------------------

/// Discrete action produced when priming a nuke inside a Sable plot grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NukePrimePlan {
    BoringNuke {
        local_remove_pos: BlockPos,
        explode_world_pos: Vec3,
        power: f32,
        fire: bool,
        sound_id: &'static str,
    },
    ReactorExplosion {
        local_place_pos: BlockPos,
        block_id: &'static str,
        sound_id: &'static str,
    },
}

/// Port of `NukeBlockMixin#primeTnt` for blocks inside a Sable plot grid.
pub fn plan_nuke_prime(boring_nukes: bool, local_pos: BlockPos, pose: Pose3d) -> NukePrimePlan {
    if boring_nukes {
        NukePrimePlan::BoringNuke {
            local_remove_pos: local_pos,
            explode_world_pos: pose.transform_position(local_pos.center()),
            power: BORING_NUKE_POWER,
            fire: BORING_NUKE_FIRE,
            sound_id: BORING_NUKE_SOUND_ID,
        }
    } else {
        NukePrimePlan::ReactorExplosion {
            local_place_pos: local_pos,
            block_id: REACTOR_EXPLOSION_MEDIUM_BLOCK_ID,
            sound_id: REACTOR_NUKE_SOUND_ID,
        }
    }
}

// ---------------------------------------------------------------------------
// 7. NuclearExplosionEntityMixin + DirectionExplosionWaveMixin
// ---------------------------------------------------------------------------

/// State tracked per ticking nuclear explosion entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NuclearWaveState {
    pub start_time: i64,
    pub size: i32,
    pub wave_generations: u32,
}

impl NuclearWaveState {
    pub const fn new(size: i32) -> Self {
        Self {
            start_time: -1,
            size,
            wave_generations: 0,
        }
    }
}

/// Discrete effects emitted by a single tick of `NuclearExplosionEntityMixin#tick`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NuclearTickAction {
    ExplosionSphere { radius: i32, strength: i32, pos: BlockPos },
    PlaySound { volume: f32, pitch: f32, pos: BlockPos },
    CreateWaves { size: i32 },
    AdvanceWaves,
    ProcessBorderBlocks { count: i32 },
    ClearProjectedCenter { pos: BlockPos },
}

/// Advance the nuclear explosion state machine for one server tick inside a plot grid.
pub fn tick_nuclear_explosion(
    state: &mut NuclearWaveState,
    game_time: i64,
    local_pos: BlockPos,
    pose: Pose3d,
) -> Vec<NuclearTickAction> {
    let projected_pos = pose.transform_position(local_pos.center()).floor_block_pos();
    let mut actions = Vec::new();
    let size = state.size;

    if state.start_time == -1 {
        state.start_time = game_time;
        let radius = size + NUKE_SPHERE_RADIUS_OFFSET;
        actions.push(NuclearTickAction::ExplosionSphere {
            radius,
            strength: NUKE_SPHERE_STRENGTH,
            pos: projected_pos,
        });
        actions.push(NuclearTickAction::ExplosionSphere {
            radius,
            strength: NUKE_SPHERE_STRENGTH,
            pos: local_pos,
        });
        actions.push(NuclearTickAction::PlaySound {
            volume: NUKE_SOUND_VOLUME,
            pitch: NUKE_SOUND_PITCH,
            pos: projected_pos,
        });
    }

    let elapsed = game_time - state.start_time;
    if elapsed == 1 {
        actions.push(NuclearTickAction::CreateWaves { size });
    }
    if elapsed > 1 {
        state.wave_generations = state.wave_generations.saturating_add(1);
        actions.push(NuclearTickAction::AdvanceWaves);
        actions.push(NuclearTickAction::ProcessBorderBlocks { count: size * size });
    }
    if elapsed > (size * 2) as i64 {
        actions.push(NuclearTickAction::ClearProjectedCenter { pos: projected_pos });
    }

    actions
}

// ---------------------------------------------------------------------------
// 8. SubLevelAssemblyHelperMixin
// ---------------------------------------------------------------------------

/// Translation transform between world assembly anchor and plot center block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssemblyTransform {
    pub anchor: BlockPos,
    pub plot_center: BlockPos,
}

impl AssemblyTransform {
    pub const fn new(anchor: BlockPos, plot_center: BlockPos) -> Self {
        Self { anchor, plot_center }
    }

    pub const fn apply(self, world_pos: BlockPos) -> BlockPos {
        self.plot_center.add(world_pos.sub(self.anchor))
    }
}

/// Compute initial assembled sublevel origin, handling nested sublevels and COM.
pub fn compute_assembled_origin(
    anchor: BlockPos,
    plot_center: BlockPos,
    containing_pose: Option<Pose3d>,
    center_of_mass: Option<Vec3>,
) -> Pose3d {
    let mut pose = Pose3d::IDENTITY;
    pose.position = anchor.center();
    if let Some(parent) = containing_pose {
        pose.position = parent.transform_position(pose.position);
        pose.orientation = parent.orientation;
    }

    match center_of_mass {
        Some(com) => {
            pose.position = anchor
                .lower_corner()
                .sub(plot_center.lower_corner())
                .add(com);
        }
        None => {
            pose.rotation_point = plot_center.center();
            pose.position = anchor.lower_corner();
        }
    }
    pose
}

/// Block classification for post-assembly Oritech fixups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyBlockKind {
    Pipe,
    MultiblockController,
    Other,
}

/// Post-assembly server-tick fixup action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyFixup {
    PipeReconnect { target_pos: BlockPos },
    MultiblockReset { controller_pos: BlockPos },
}

/// Plan post-assembly fixups.
///
/// When `match_upstream_early_return` is `true`, reproduces the exact upstream
/// quirk where `SubLevelAssemblyHelperMixin#assembleBlocks` returns immediately
/// after scheduling the first `AbstractPipeBlock` fixup.
pub fn plan_post_assembly_fixups(
    transform: AssemblyTransform,
    blocks: &[(BlockPos, AssemblyBlockKind)],
    match_upstream_early_return: bool,
) -> Vec<AssemblyFixup> {
    let mut out = Vec::new();
    for &(world_pos, kind) in blocks {
        let target = transform.apply(world_pos);
        match kind {
            AssemblyBlockKind::Pipe => {
                out.push(AssemblyFixup::PipeReconnect { target_pos: target });
                if match_upstream_early_return {
                    return out;
                }
            }
            AssemblyBlockKind::MultiblockController => {
                out.push(AssemblyFixup::MultiblockReset { controller_pos: target });
            }
            AssemblyBlockKind::Other => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 9. Runtime Sublevel Plot Registry & Counters
// ---------------------------------------------------------------------------

/// Registered sublevel plot grid entry bridging Sable-style coordinates into Horizon.
#[derive(Clone, Debug, PartialEq)]
pub struct SubLevelPlot {
    pub id: String,
    pub bounds: Aabb,
    pub pose: Pose3d,
}

/// Live interception counters exposed by `/oritechsablecompat status`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompatCounters {
    pub sounds_checked: u64,
    pub sounds_projected: u64,
    pub explosions_checked: u64,
    pub explosions_projected: u64,
    pub commands_run: u64,
}

/// Registry of active sublevel plots for coordinate projection and compat hooks.
#[derive(Clone, Debug, Default)]
pub struct CompatRegistry {
    plots: BTreeMap<String, SubLevelPlot>,
    pub counters: CompatCounters,
}

impl CompatRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, plot: SubLevelPlot) -> Option<SubLevelPlot> {
        self.plots.insert(plot.id.clone(), plot)
    }

    pub fn remove(&mut self, id: &str) -> Option<SubLevelPlot> {
        self.plots.remove(id)
    }

    pub fn clear(&mut self) -> usize {
        let n = self.plots.len();
        self.plots.clear();
        n
    }

    pub fn len(&self) -> usize {
        self.plots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plots.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &SubLevelPlot> {
        self.plots.values()
    }

    /// Find the first registered plot containing `pos`.
    pub fn containing(&self, pos: Vec3) -> Option<&SubLevelPlot> {
        self.plots.values().find(|p| p.bounds.contains_point(pos))
    }

    /// Project a position out of its containing sublevel plot, returning `(plot_id, world_pos)`.
    pub fn project_out(&self, local_pos: Vec3) -> Option<(&str, Vec3)> {
        let plot = self.containing(local_pos)?;
        Some((plot.id.as_str(), plot.pose.transform_position(local_pos)))
    }

    /// Project a world position into a named registered sublevel plot.
    pub fn project_into(&self, plot_id: &str, world_pos: Vec3) -> Option<Vec3> {
        let plot = self.plots.get(plot_id)?;
        Some(plot.pose.transform_position_inverse(world_pos))
    }
}
