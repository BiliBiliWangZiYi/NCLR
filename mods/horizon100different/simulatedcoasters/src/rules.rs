//! Pure domain rules, constants, and math for Create: Coasters Simulated.
//!
//! Zero Horizon types — fully unit-tested independently in `tests/logic/`.
//! Every constant is verified against `simulatedcoasters-0.1.5.jar` bytecode.

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "simulatedcoasters";

// === Block & Item IDs (matching SimulatedCoastersBlocks & upstream lang) ===
pub const BLOCK_ANCHORPOINT: &str = "simulatedcoasters:coaster_anchorpoint";
pub const BLOCK_CART: &str = "simulatedcoasters:coaster_cart";
pub const BLOCK_TRACK_MATERIAL: &str = "simulatedcoasters:coaster_track_material";
pub const BLOCK_RED_BALLOON: &str = "simulatedcoasters:red_balloon";
pub const BLOCK_RIVET: &str = "simulatedcoasters:rivet";

pub const ITEM_ANCHORPOINT: &str = "simulatedcoasters:coaster_anchorpoint";
pub const ITEM_CART: &str = "simulatedcoasters:coaster_cart";
pub const ITEM_TRACK: &str = "simulatedcoasters:coaster_track";
pub const ITEM_INCOMPLETE_TRACK: &str = "simulatedcoasters:incomplete_coaster_track";
pub const ITEM_RED_BALLOON: &str = "simulatedcoasters:red_balloon";
pub const ITEM_RIVET: &str = "simulatedcoasters:rivet";

// === Sound Event IDs (matching SimulatedCoastersSoundEvents & sounds.json) ===
pub const SOUND_RIVET_ROTATE: &str = "simulatedcoasters:rivet.rotate";
pub const SOUND_RIVET_PLACE: &str = "simulatedcoasters:rivet.place";
pub const SOUND_BALLOON_POP: &str = "simulatedcoasters:balloon.pop";

// === Config defaults & ranges (Config.java) ===
pub const DEFAULT_UNIVERSAL_DRAG_COMPENSATION: f64 = 1.0;
pub const MIN_UNIVERSAL_DRAG_COMPENSATION: f64 = 0.0;
pub const MAX_UNIVERSAL_DRAG_COMPENSATION: f64 = 1.0;

pub const DEFAULT_MAX_CHAIN_LIFT_SPAN_BLOCKS: f64 = 64.0;
pub const MIN_CHAIN_LIFT_SPAN_BLOCKS: f64 = 1.0;
pub const MAX_CHAIN_LIFT_SPAN_BLOCKS: f64 = 128.0;

pub const DEFAULT_MAX_TRACK_CONNECTION_SPAN_BLOCKS: i32 = 45;
pub const MIN_TRACK_CONNECTION_SPAN_BLOCKS: i32 = 1;
pub const MAX_TRACK_CONNECTION_SPAN_BLOCKS: i32 = 128;
pub const ANCHOR_MAX_CONNECTIONS: usize = 2;

pub const DEFAULT_MAX_BALLOON_PAYLOAD_MASS: f64 = 48.0;
pub const MIN_BALLOON_PAYLOAD_MASS: f64 = 0.0;
pub const MAX_BALLOON_PAYLOAD_MASS: f64 = 512.0;

// === Chain Lift constants (ChainLiftConfig.java) ===
pub const MAX_SHAFT_RPM: f32 = 256.0;
pub const BLOCKS_PER_SECOND_AT_MAX_RPM: f64 = 16.0;
pub const CHAIN_TEXTURE_WIDTH_BLOCKS: f64 = 0.5;
pub const CHAIN_TEXTURE_LENGTH_BLOCKS: f64 = 0.625;
pub const CHAIN_RIBBON_MAX_RENDER_DISTANCE_BLOCKS: f64 = 128.0;
pub const CART_CHAIN_SPEED_MATCH_ACCEL: f64 = 32.0;
pub const CART_CHAIN_OPPOSE_ACCEL: f64 = 64.0;

// === Cart layout & train link constants ===
pub const BODY_LOWER_ALONG_TRACK_UP_BLOCKS: f64 = 0.1875;
pub const SNAP_OFFSET_ALONG_TRACK_UP_BLOCKS: f64 = 0.3125;
pub const GLUE_SEAM_Y_BLOCKS: f64 = 0.75;

pub const TRAIN_LINK_MAX_LINKS: usize = 2;
pub const MIN_LINK_DISTANCE: f64 = 0.05;
pub const LINK_SNAP_STEP: f64 = 0.5;
pub const LINK_STEP_MIN_BLOCKS: f64 = 1.5;
pub const LINK_STEP_MAX_BLOCKS: f64 = 6.0;
pub const LINK_SNAP_EPSILON: f64 = 1.0e-6;
pub const TENSION_BREAK_STRETCH_BLOCKS: f64 = 0.5;
pub const TENSION_BREAK_STRETCH_FOR_FORCE_BLOCKS: f64 = 0.07;
pub const TENSION_BREAK_FORCE: f64 = 1800.0;
pub const TENSION_SNAP_VELOCITY_RETAIN: f64 = 0.08;

// === Balloon constants (BalloonTetherController, BalloonPlacement, BalloonCascadePop, data) ===
pub const TETHER_RADIUS_BLOCKS: f64 = 4.0;
pub const BALLOON_LIFT_MULTIPLIER: f64 = 1.75;
pub const BALLOON_SPRING_STIFFNESS: f64 = 160.0;
pub const BALLOON_TETHER_DAMPING: f64 = 14.0;
pub const HOVER_FULL_CLEARANCE: f64 = 3.0;
pub const HOVER_CUTOFF_CLEARANCE: f64 = 4.5;
pub const SWING_ANGULAR_DAMPING: f64 = 0.2;
pub const UPRIGHT_ALIGN_STRENGTH: f64 = 0.4;
pub const VERTICAL_HOVER_DAMPING: f64 = 0.7;
pub const VERTICAL_ALIGNMENT_FORGIVENESS: f64 = 0.55;
pub const BALLOON_STRING_TIE_Y_BLOCKS: f64 = 0.0625;
pub const BALLOON_LIFT_POINT_Y_BLOCKS: f64 = 0.9375;
pub const BALLOON_INITIAL_SPAWN_HEIGHT_BLOCKS: f64 = 2.5;
pub const BALLOON_CASCADE_DELAY_TICKS: u32 = 3;
pub const BALLOON_MASS: f64 = 0.1;
pub const BALLOON_RESTITUTION: f64 = 0.5;
pub const BALLOON_FLOATING_SCALE: f64 = 0.33;
pub const BALLOON_DRAG_FRICTION: f64 = 0.5;

// === Rivet constants (RivetPlacement, physics_block_properties/rivet.json) ===
pub const RIVET_MASS: f64 = 0.25;
pub const RIVET_Y_ROTATION_DEGREES: [i32; 6] = [0, 15, 30, 45, 60, 75];

// === Circular loop placement constants (CoasterCircularLoopPlacement.java) ===
pub const CIRCLE_RADIUS_RELATIVE_TOL: f64 = 0.06;
pub const MIN_CIRCLE_RADIUS_BLOCKS: f64 = 1.25;
pub const PARALLEL_PLANE_NORMAL_DOT: f64 = 0.85;
pub const RADIAL_FACING_DOT: f64 = 0.45;
pub const COPLANAR_HEIGHT_TOL_BLOCKS: f64 = 0.35;

// === Track curve dye muting (CoasterCurveTintColors.java) ===
pub const VISUAL_DESATURATION: f32 = 0.14;

/// Integer block coordinate used across pure rules.
pub type BlockPos = [i32; 3];

/// Validate a Horizon namespaced identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Deterministic 3D vector for Bezier track math and physics calculations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const UP: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn from_block_center(p: BlockPos) -> Self {
        Self::new(p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5)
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

    pub fn distance(self, o: Self) -> f64 {
        self.sub(o).length()
    }

    pub fn normalize(self) -> Self {
        let len = self.length();
        if len <= 1.0e-12 {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }

    pub fn lerp(self, o: Self, t: f64) -> Self {
        self.add(o.sub(self).scale(t))
    }
}

/// Orthonormal track frame along a coaster Bezier curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackFrame {
    pub position: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

/// Cubic Bezier curve connecting two coaster anchorpoints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub p0: Vec3,
    pub p1: Vec3,
    pub p2: Vec3,
    pub p3: Vec3,
}

impl CubicBezier {
    /// Build a smooth default cubic Bezier between two block positions using horizontal tangent hints.
    pub fn between_anchors(a: BlockPos, b: BlockPos) -> Self {
        let p0 = Vec3::from_block_center(a);
        let p3 = Vec3::from_block_center(b);
        let delta = p3.sub(p0);
        let dist = delta.length();
        let handle = (dist * 0.35).max(0.5);
        let dir = if dist > 1.0e-6 {
            delta.scale(1.0 / dist)
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let horiz = Vec3::new(dir.x, 0.0, dir.z);
        let tangent = if horiz.length_sq() > 1.0e-6 {
            horiz.normalize()
        } else {
            dir
        };
        Self {
            p0,
            p1: p0.add(tangent.scale(handle)),
            p2: p3.sub(tangent.scale(handle)),
            p3,
        }
    }

    /// Evaluate curve position at `t` clamped to `[0, 1]`.
    pub fn eval(self, t: f64) -> Vec3 {
        let u = t.clamp(0.0, 1.0);
        let inv = 1.0 - u;
        let b0 = inv * inv * inv;
        let b1 = 3.0 * inv * inv * u;
        let b2 = 3.0 * inv * u * u;
        let b3 = u * u * u;
        self.p0
            .scale(b0)
            .add(self.p1.scale(b1))
            .add(self.p2.scale(b2))
            .add(self.p3.scale(b3))
    }

    /// Evaluate first derivative (unnormalized tangent vector) at `t`.
    pub fn tangent(self, t: f64) -> Vec3 {
        let u = t.clamp(0.0, 1.0);
        let inv = 1.0 - u;
        let d0 = self.p1.sub(self.p0).scale(3.0 * inv * inv);
        let d1 = self.p2.sub(self.p1).scale(6.0 * inv * u);
        let d2 = self.p3.sub(self.p2).scale(3.0 * u * u);
        d0.add(d1).add(d2)
    }

    /// Approximate arc length using uniform chord subdivision.
    pub fn arc_length(self, samples: usize) -> f64 {
        let n = samples.max(4);
        let mut total = 0.0;
        let mut prev = self.eval(0.0);
        for i in 1..=n {
            let t = (i as f64) / (n as f64);
            let cur = self.eval(t);
            total += cur.distance(prev);
            prev = cur;
        }
        total
    }

    /// Find parameter `t` minimizing distance to `point` via coarse scan.
    pub fn nearest_t(self, point: Vec3, samples: usize) -> f64 {
        let n = samples.max(8);
        let mut best_t = 0.0;
        let mut best_d2 = f64::INFINITY;
        for i in 0..=n {
            let t = (i as f64) / (n as f64);
            let d2 = self.eval(t).sub(point).length_sq();
            if d2 < best_d2 {
                best_d2 = d2;
                best_t = t;
            }
        }
        best_t
    }

    /// Compute an orthonormal track frame at `t` with optional roll/bank angle in radians.
    pub fn track_frame(self, t: f64, up_hint: Vec3, bank_rad: f64) -> TrackFrame {
        let position = self.eval(t);
        let mut forward = self.tangent(t).normalize();
        if forward.length_sq() < 1.0e-12 {
            forward = Vec3::new(0.0, 0.0, 1.0);
        }
        let mut right = forward.cross(up_hint).normalize();
        if right.length_sq() < 1.0e-12 {
            right = forward.cross(Vec3::new(1.0, 0.0, 0.0)).normalize();
        }
        let mut up = right.cross(forward).normalize();
        if bank_rad.abs() > 1.0e-9 {
            let (s, c) = bank_rad.sin_cos();
            let banked_right = right.scale(c).add(up.scale(s)).normalize();
            let banked_up = banked_right.cross(forward).normalize();
            right = banked_right;
            up = banked_up;
        }
        TrackFrame {
            position,
            forward,
            right,
            up,
        }
    }
}

/// Check whether two anchorpoints are within `max_span` straight-line distance.
pub fn can_connect_anchors(a: BlockPos, b: BlockPos, max_span: i32) -> bool {
    if a == b || max_span < MIN_TRACK_CONNECTION_SPAN_BLOCKS {
        return false;
    }
    let d = Vec3::from_block_center(a).distance(Vec3::from_block_center(b));
    d > 1.0e-6 && d <= f64::from(max_span)
}

/// Standard cubic Bezier handle length for approximating a circular arc.
pub fn circular_arc_handle_length(radius: f64, arc_radians: f64) -> f64 {
    radius * (4.0 / 3.0) * (arc_radians * 0.25).tan()
}

/// Validate whether a set of radial distances from a circle center fits within upstream tolerances.
pub fn is_valid_circle_fit(radii: &[f64]) -> bool {
    if radii.len() < 3 {
        return false;
    }
    let mean = radii.iter().copied().sum::<f64>() / (radii.len() as f64);
    if mean < MIN_CIRCLE_RADIUS_BLOCKS {
        return false;
    }
    let tol = mean * CIRCLE_RADIUS_RELATIVE_TOL;
    radii.iter().all(|&r| (r - mean).abs() <= tol)
}

/// Convert shaft RPM (`-256..=256`) into chain lift linear speed in blocks/second.
pub fn chain_speed_bps(rpm: f32) -> f64 {
    let clamped = rpm.clamp(-MAX_SHAFT_RPM, MAX_SHAFT_RPM);
    (f64::from(clamped) / f64::from(MAX_SHAFT_RPM)) * BLOCKS_PER_SECOND_AT_MAX_RPM
}

/// Compute chain-lift acceleration magnitude using upstream match/oppose constants.
pub fn chain_drive_accel(cart_speed: f64, target_speed: f64) -> f64 {
    if target_speed.abs() < 1.0e-4 {
        return 0.0;
    }
    if cart_speed * target_speed < 0.0 {
        CART_CHAIN_OPPOSE_ACCEL
    } else {
        CART_CHAIN_SPEED_MATCH_ACCEL
    }
}

/// Advance a cart's along-track speed toward the chain lift target over `dt` seconds.
pub fn step_chain_lift_speed(cart_speed: f64, rpm: f32, dt: f64) -> f64 {
    if dt <= 0.0 {
        return cart_speed;
    }
    let target = chain_speed_bps(rpm);
    let diff = target - cart_speed;
    if diff.abs() <= 1.0e-6 {
        return target;
    }
    let max_delta = chain_drive_accel(cart_speed, target) * dt;
    if diff.abs() <= max_delta {
        target
    } else {
        cart_speed + diff.signum() * max_delta
    }
}

/// Validate whether a chain lift span length fits within `max_span`.
pub fn is_valid_chain_lift_span(span_length_blocks: f64, max_span: f64) -> bool {
    span_length_blocks > 0.0
        && span_length_blocks <= max_span.clamp(MIN_CHAIN_LIFT_SPAN_BLOCKS, MAX_CHAIN_LIFT_SPAN_BLOCKS)
}

/// Exact port of `CoasterCartLinkDistanceEdit.isOnSnapGrid`.
pub fn is_on_link_snap_grid(distance: f64) -> bool {
    let snapped = (distance / LINK_SNAP_STEP).round() * LINK_SNAP_STEP;
    (distance - snapped).abs() < LINK_SNAP_EPSILON
}

/// Exact port of `CoasterCartLinkDistanceEdit.snapToGrid`.
pub fn snap_link_distance_to_grid(distance: f64, decrease: bool) -> f64 {
    let q = distance / LINK_SNAP_STEP;
    let grid = if decrease { q.floor() } else { q.ceil() } * LINK_SNAP_STEP;
    grid.clamp(LINK_STEP_MIN_BLOCKS, LINK_STEP_MAX_BLOCKS)
}

/// Exact port of `CoasterCartLinkDistanceEdit.steppedDistance`.
pub fn stepped_link_distance(distance: f64, decrease: bool) -> f64 {
    if decrease {
        if distance <= LINK_STEP_MIN_BLOCKS + LINK_SNAP_EPSILON {
            distance
        } else {
            LINK_STEP_MIN_BLOCKS.max(distance - LINK_SNAP_STEP)
        }
    } else if distance >= LINK_STEP_MAX_BLOCKS - LINK_SNAP_EPSILON {
        distance
    } else {
        LINK_STEP_MAX_BLOCKS.min(distance + LINK_SNAP_STEP)
    }
}

/// Exact port of tension-break rules in `CoasterCartTrainLinkConstraint`.
pub fn should_break_train_link(stretch_blocks: f64, tension_force: f64) -> bool {
    stretch_blocks >= TENSION_BREAK_STRETCH_BLOCKS
        || (stretch_blocks >= TENSION_BREAK_STRETCH_FOR_FORCE_BLOCKS
            && tension_force >= TENSION_BREAK_FORCE)
}

/// Exact port of `RivetPlacement.cycleYRotationDegrees`.
pub fn cycle_rivet_y_rotation(current: i32) -> i32 {
    for (i, &deg) in RIVET_Y_ROTATION_DEGREES.iter().enumerate() {
        if deg == current {
            return RIVET_Y_ROTATION_DEGREES[(i + 1) % RIVET_Y_ROTATION_DEGREES.len()];
        }
    }
    RIVET_Y_ROTATION_DEGREES[0]
}

/// Wrap any integer degree angle into `[0, 360)`.
pub fn wrap_y_rotation_degrees(deg: i32) -> i32 {
    deg.rem_euclid(360)
}

/// Exact port of `BalloonTetherController.groundHoverFactor`.
pub fn balloon_ground_hover_factor(clearance_blocks: f64) -> f64 {
    if clearance_blocks <= HOVER_FULL_CLEARANCE {
        1.0
    } else if clearance_blocks >= HOVER_CUTOFF_CLEARANCE {
        0.0
    } else {
        let span = HOVER_CUTOFF_CLEARANCE - HOVER_FULL_CLEARANCE;
        1.0 - (clearance_blocks - HOVER_FULL_CLEARANCE) / span
    }
}

/// Spring + damping tether tension force (pulls only when stretched beyond tether radius).
pub fn balloon_tether_spring_force(stretch_blocks: f64, rel_vel_along_tether: f64) -> f64 {
    if stretch_blocks <= 0.0 {
        0.0
    } else {
        (BALLOON_SPRING_STIFFNESS * stretch_blocks + BALLOON_TETHER_DAMPING * rel_vel_along_tether)
            .max(0.0)
    }
}

/// Weight-compensation mass supported by a single red balloon.
pub fn balloon_supported_mass(payload_mass: f64, max_payload_mass: f64) -> f64 {
    payload_mass.clamp(0.0, max_payload_mass.max(0.0))
}

/// Return the vanilla MC diffuse RGB color for a `minecraft:*_dye` item ID.
pub fn dye_rgb_for_item(item_id: &str) -> Option<u32> {
    let rgb = match item_id {
        "minecraft:white_dye" => 0xF9FFFE,
        "minecraft:light_gray_dye" => 0x9D9D97,
        "minecraft:gray_dye" => 0x474F52,
        "minecraft:black_dye" => 0x1D1D21,
        "minecraft:brown_dye" => 0x835432,
        "minecraft:red_dye" => 0xB02E26,
        "minecraft:orange_dye" => 0xF9801D,
        "minecraft:yellow_dye" => 0xFED83D,
        "minecraft:lime_dye" => 0x80C71F,
        "minecraft:green_dye" => 0x5E7C16,
        "minecraft:cyan_dye" => 0x169C9C,
        "minecraft:light_blue_dye" => 0x3AB3DA,
        "minecraft:blue_dye" => 0x3C44AA,
        "minecraft:purple_dye" => 0x8932B8,
        "minecraft:magenta_dye" => 0xC74EBD,
        "minecraft:pink_dye" => 0xF38BAA,
        _ => return None,
    };
    Some(rgb)
}

/// True for vanilla axe items (used to strip dye from connected coaster tracks).
pub fn is_axe_item(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:wooden_axe"
            | "minecraft:stone_axe"
            | "minecraft:copper_axe"
            | "minecraft:iron_axe"
            | "minecraft:golden_axe"
            | "minecraft:diamond_axe"
            | "minecraft:netherite_axe"
    )
}

/// Apply `CoasterCurveTintColors.VISUAL_DESATURATION` (14% desaturation toward luma).
pub fn mute_curve_diffuse_rgb(rgb: u32) -> u32 {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let t = VISUAL_DESATURATION;
    let mr = (r + (luma - r) * t).round().clamp(0.0, 255.0) as u32;
    let mg = (g + (luma - g) * t).round().clamp(0.0, 255.0) as u32;
    let mb = (b + (luma - b) * t).round().clamp(0.0, 255.0) as u32;
    (mr << 16) | (mg << 8) | mb
}

/// Rejection reason when coupling two coaster carts into a train.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    SameCart,
    AlreadyLinked,
    ExceedsMaxLinks,
    WouldFormLoop,
}

/// Deterministic train-link graph enforcing `MAX_LINKS = 2` and no loops.
#[derive(Debug, Default, Clone)]
pub struct TrainLinkGraph {
    links: BTreeMap<BlockPos, BTreeSet<BlockPos>>,
}

impl TrainLinkGraph {
    pub fn link(&mut self, a: BlockPos, b: BlockPos) -> Result<(), LinkError> {
        if a == b {
            return Err(LinkError::SameCart);
        }
        if self.are_linked(a, b) {
            return Err(LinkError::AlreadyLinked);
        }
        if self.degree(a) >= TRAIN_LINK_MAX_LINKS || self.degree(b) >= TRAIN_LINK_MAX_LINKS {
            return Err(LinkError::ExceedsMaxLinks);
        }
        if self.would_form_loop(a, b) {
            return Err(LinkError::WouldFormLoop);
        }
        self.links.entry(a).or_default().insert(b);
        self.links.entry(b).or_default().insert(a);
        Ok(())
    }

    pub fn unlink_all(&mut self, pos: BlockPos) -> usize {
        let Some(partners) = self.links.remove(&pos) else {
            return 0;
        };
        let count = partners.len();
        for p in partners {
            if let Some(set) = self.links.get_mut(&p) {
                set.remove(&pos);
                if set.is_empty() {
                    self.links.remove(&p);
                }
            }
        }
        count
    }

    pub fn are_linked(&self, a: BlockPos, b: BlockPos) -> bool {
        self.links.get(&a).is_some_and(|s| s.contains(&b))
    }

    pub fn degree(&self, pos: BlockPos) -> usize {
        self.links.get(&pos).map_or(0, BTreeSet::len)
    }

    pub fn would_form_loop(&self, a: BlockPos, b: BlockPos) -> bool {
        let mut visited = BTreeSet::new();
        let mut stack = vec![a];
        while let Some(cur) = stack.pop() {
            if cur == b {
                return true;
            }
            if !visited.insert(cur) {
                continue;
            }
            if let Some(partners) = self.links.get(&cur) {
                for &p in partners {
                    if !visited.contains(&p) {
                        stack.push(p);
                    }
                }
            }
        }
        false
    }

    pub fn total_edges(&self) -> usize {
        self.links.values().map(BTreeSet::len).sum::<usize>() / 2
    }
}

/// Deterministic queue for cascading red balloon pops (3-tick delay within 4.0 blocks).
#[derive(Debug, Default, Clone)]
pub struct BalloonCascadeQueue {
    pending: BTreeMap<BlockPos, u32>,
}

impl BalloonCascadeQueue {
    /// Schedule a balloon at `pos` to pop in `BALLOON_CASCADE_DELAY_TICKS` (3) ticks.
    pub fn schedule(&mut self, pos: BlockPos) -> bool {
        use std::collections::btree_map::Entry;
        match self.pending.entry(pos) {
            Entry::Vacant(e) => {
                e.insert(BALLOON_CASCADE_DELAY_TICKS);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    /// Schedule all balloons in `known` within `TETHER_RADIUS_BLOCKS` (4.0) of `origin`.
    pub fn schedule_neighbors(&mut self, origin: BlockPos, known: &[BlockPos]) -> usize {
        let o = Vec3::from_block_center(origin);
        let r2 = TETHER_RADIUS_BLOCKS * TETHER_RADIUS_BLOCKS;
        let mut added = 0;
        for &pos in known {
            if pos != origin && Vec3::from_block_center(pos).sub(o).length_sq() <= r2 {
                if self.schedule(pos) {
                    added += 1;
                }
            }
        }
        added
    }

    /// Advance by one server tick and return all balloon positions ready to pop.
    pub fn tick(&mut self) -> Vec<BlockPos> {
        let mut due = Vec::new();
        let mut remaining = BTreeMap::new();
        for (pos, ticks) in std::mem::take(&mut self.pending) {
            if ticks <= 1 {
                due.push(pos);
            } else {
                remaining.insert(pos, ticks - 1);
            }
        }
        self.pending = remaining;
        due
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

/// Deterministic per-dimension queue for cascading red balloon pops (3-tick delay within 4.0 blocks).
#[derive(Debug, Default, Clone)]
pub struct DimensionCascadeQueue {
    pending: BTreeMap<(String, BlockPos), u32>,
}

impl DimensionCascadeQueue {
    /// Schedule a balloon at `(dimension, pos)` to pop in `BALLOON_CASCADE_DELAY_TICKS` (3) ticks.
    pub fn schedule(&mut self, dimension: impl Into<String>, pos: BlockPos) -> bool {
        use std::collections::btree_map::Entry;
        match self.pending.entry((dimension.into(), pos)) {
            Entry::Vacant(e) => {
                e.insert(BALLOON_CASCADE_DELAY_TICKS);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    /// Advance by one server tick and return all `(dimension, pos)` entries ready to pop.
    pub fn tick(&mut self) -> Vec<(String, BlockPos)> {
        let mut due = Vec::new();
        let mut remaining = BTreeMap::new();
        for (key, ticks) in std::mem::take(&mut self.pending) {
            if ticks <= 1 {
                due.push(key);
            } else {
                remaining.insert(key, ticks - 1);
            }
        }
        self.pending = remaining;
        due
    }

    /// Remove all pending cascade pops in a single dimension.
    pub fn clear_dimension(&mut self, dimension: &str) {
        self.pending.retain(|(dim, _), _| dim != dimension);
    }

    /// Remove all pending cascade pops across all dimensions.
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

/// Rejection reason when connecting two coaster anchorpoints with track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorLinkError {
    SameAnchor,
    AlreadyConnected,
    OutOfRange,
    ExceedsMaxConnections,
}

/// Deterministic track/cart/rivet/balloon runtime model held inside the mod state.
#[derive(Debug, Default)]
pub struct CoasterNetwork {
    pub anchor_edges: BTreeSet<(BlockPos, BlockPos)>,
    pub anchor_edge_dyes: BTreeMap<(BlockPos, BlockPos), u32>,
    pub selected_anchor: BTreeMap<u128, BlockPos>,
    pub selected_cart: BTreeMap<u128, BlockPos>,
    pub train_links: TrainLinkGraph,
    pub rivet_angles: BTreeMap<BlockPos, i32>,
    pub balloon_positions: BTreeSet<BlockPos>,
    pub balloon_cascade: BalloonCascadeQueue,
    pub dim_balloon_cascade: DimensionCascadeQueue,
}

impl CoasterNetwork {
    fn canonical_edge(a: BlockPos, b: BlockPos) -> (BlockPos, BlockPos) {
        if a <= b { (a, b) } else { (b, a) }
    }

    /// Clear all runtime links, dyes, selections, rivet angles, and pending balloon pops.
    pub fn clear_all(&mut self) {
        self.anchor_edges.clear();
        self.anchor_edge_dyes.clear();
        self.selected_anchor.clear();
        self.selected_cart.clear();
        self.train_links = TrainLinkGraph::default();
        self.rivet_angles.clear();
        self.balloon_positions.clear();
        self.balloon_cascade = BalloonCascadeQueue::default();
        self.dim_balloon_cascade.clear();
    }

    /// Look up the muted dye RGB tint for the edge connecting `a` and `b`, if any.
    pub fn edge_dye(&self, a: BlockPos, b: BlockPos) -> Option<u32> {
        self.anchor_edge_dyes.get(&Self::canonical_edge(a, b)).copied()
    }

    /// Count how many track spans currently attach to `pos`.
    pub fn anchor_degree(&self, pos: BlockPos) -> usize {
        self.anchor_edges
            .iter()
            .filter(|&&(a, b)| a == pos || b == pos)
            .count()
    }

    /// Connect two anchorpoints enforcing `ANCHOR_MAX_CONNECTIONS = 2` and max span distance.
    pub fn connect_anchors(&mut self, a: BlockPos, b: BlockPos) -> Result<f64, AnchorLinkError> {
        if a == b {
            return Err(AnchorLinkError::SameAnchor);
        }
        let edge = Self::canonical_edge(a, b);
        if self.anchor_edges.contains(&edge) {
            return Err(AnchorLinkError::AlreadyConnected);
        }
        if !can_connect_anchors(a, b, DEFAULT_MAX_TRACK_CONNECTION_SPAN_BLOCKS) {
            return Err(AnchorLinkError::OutOfRange);
        }
        if self.anchor_degree(a) >= ANCHOR_MAX_CONNECTIONS
            || self.anchor_degree(b) >= ANCHOR_MAX_CONNECTIONS
        {
            return Err(AnchorLinkError::ExceedsMaxConnections);
        }
        self.anchor_edges.insert(edge);
        Ok(CubicBezier::between_anchors(a, b).arc_length(32))
    }

    /// Disconnect all track spans touching `pos` and clear stale player selections.
    /// Returns the removed peer positions.
    pub fn disconnect_anchor(&mut self, pos: BlockPos) -> Vec<BlockPos> {
        self.selected_anchor.retain(|_, &mut p| p != pos);
        let mut peers = Vec::new();
        self.anchor_edges.retain(|&(a, b)| {
            if a == pos {
                peers.push(b);
                self.anchor_edge_dyes.remove(&(a, b));
                false
            } else if b == pos {
                peers.push(a);
                self.anchor_edge_dyes.remove(&(a, b));
                false
            } else {
                true
            }
        });
        peers
    }

    /// Unlink all train couplings attached to `pos` and clear stale player selections.
    pub fn unlink_cart(&mut self, pos: BlockPos) -> usize {
        self.selected_cart.retain(|_, &mut p| p != pos);
        self.train_links.unlink_all(pos)
    }

    /// Tint all track spans attached to `pos` with a muted dye RGB color.
    /// Returns the number of spans updated.
    pub fn dye_anchor_edges(&mut self, pos: BlockPos, rgb: u32) -> usize {
        let muted = mute_curve_diffuse_rgb(rgb);
        let mut count = 0;
        for &edge in self.anchor_edges.iter() {
            if edge.0 == pos || edge.1 == pos {
                self.anchor_edge_dyes.insert(edge, muted);
                count += 1;
            }
        }
        count
    }

    /// Remove dye tint from all track spans attached to `pos`. Returns the number cleared.
    pub fn undye_anchor_edges(&mut self, pos: BlockPos) -> usize {
        let mut count = 0;
        self.anchor_edge_dyes.retain(|&(a, b), _| {
            if a == pos || b == pos {
                count += 1;
                false
            } else {
                true
            }
        });
        count
    }

    pub fn is_anchor_connected(&self, pos: BlockPos) -> bool {
        self.anchor_degree(pos) > 0
    }

    /// Cycle a rivet's Y rotation angle through `[0, 15, 30, 45, 60, 75]`.
    pub fn cycle_rivet(&mut self, pos: BlockPos) -> i32 {
        let next = self
            .rivet_angles
            .get(&pos)
            .copied()
            .map(cycle_rivet_y_rotation)
            .unwrap_or(15);
        self.rivet_angles.insert(pos, next);
        next
    }

    /// Read a rivet's stored Y rotation angle (defaults to `0`).
    pub fn rivet_angle(&self, pos: BlockPos) -> i32 {
        self.rivet_angles.get(&pos).copied().unwrap_or(0)
    }

    /// Remove a rivet's stored Y rotation angle when broken.
    pub fn remove_rivet(&mut self, pos: BlockPos) -> bool {
        self.rivet_angles.remove(&pos).is_some()
    }

    /// Record a placed red balloon position.
    pub fn track_balloon(&mut self, pos: BlockPos) {
        self.balloon_positions.insert(pos);
    }

    /// Remove a balloon and schedule cascade pops for known balloons within 4.0 blocks.
    pub fn pop_balloon(&mut self, pos: BlockPos) -> usize {
        self.balloon_positions.remove(&pos);
        let known: Vec<BlockPos> = self.balloon_positions.iter().copied().collect();
        self.balloon_cascade.schedule_neighbors(pos, &known)
    }
}
