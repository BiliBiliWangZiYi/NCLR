//! Pure domain rules, geometry, clipping math, graph state, and packet codecs
//! for Strut Your Stuff (`struts`).
//!
//! Zero Horizon types — unit-tested standalone in `tests/logic/`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "struts";

/// Structure block ID registered by `StrutBlocks.GIRDER_STRUT_STRUCTURE`.
pub const STRUCTURE_BLOCK: &str = "struts:girder_strut_structure";

/// Item data component storing the first clicked anchor position.
pub const COMP_GIRDER_STRUT_FROM: &str = "struts:girder_strut_from";

/// Item data component storing the first clicked anchor face.
pub const COMP_GIRDER_STRUT_FROM_FACE: &str = "struts:girder_strut_from_face";

/// Item tag matching wrenches (`data/struts/tags/item/wrenches.json`).
pub const TAG_WRENCHES: &str = "struts:wrenches";

/// Network channel for breaking a targeted strut (`BreakStrutPacket.TYPE`).
pub const BREAK_STRUT_CHANNEL: &str = "struts:break_strut";

/// Network payload registrar protocol version (`StrutPackets.register`).
pub const PROTOCOL_VERSION: &str = "1.0.0";

/// Translation key shown when a player lacks enough strut items (`en_us.json`).
pub const LANG_MISSING_ANCHORS: &str = "message.bits_n_bobs.girder_strut.missing_anchors";

/// Vanilla `MapColor.METAL` numeric id used by `StrutBlocks.GIRDER_STRUT_STRUCTURE`.
pub const MAP_COLOR_METAL: u8 = 6;

/// Sound volume when toggling cable strut tension (`StrutBlock.useItemOn`).
pub const TENSION_SOUND_VOLUME: f32 = 0.5;

/// Sound pitch when tightening cable struts (`StrutBlock.useItemOn`).
pub const TENSION_TIGHT_PITCH: f32 = 1.5;

/// Sound pitch when slackening cable struts (`StrutBlock.useItemOn`).
pub const TENSION_SLACK_PITCH: f32 = 0.8;

/// Maximum straight-line distance in blocks between two connected strut anchors (`StrutBlock.MAX_SPAN`).
pub const MAX_SPAN: i32 = 30;

/// Squared maximum span distance (`MAX_SPAN * MAX_SPAN`).
pub const MAX_SPAN_SQR: f64 = (MAX_SPAN * MAX_SPAN) as f64;

/// Maximum angle in degrees between the strut vector and either anchor's facing normal (`StrutBlockItem.MAX_ANGLE_DEGREES`).
pub const MAX_ANGLE_DEGREES: f64 = 90.0;

/// Offset from block center to the attachment surface (`BlockyStrutLineGeometry.SURFACE_OFFSET`).
pub const SURFACE_OFFSET: f64 = 0.376;

/// Plane offset along the anchor normal used in `SurfaceClippingHelper.surfacePlane`.
pub const CLIP_PLANE_OFFSET: f64 = -0.626;

/// Epsilon used for plane/ray intersections (`SurfaceClippingHelper.INTERSECTION_EPSILON`).
pub const INTERSECTION_EPSILON: f64 = 1.0e-9;

/// Minimum squared segment length (`SurfaceClippingHelper.MIN_LENGTH_SQR`).
pub const MIN_LENGTH_SQR: f64 = 1.0e-12;

/// Ray intersection epsilon (`PositionData.RAY_EPSILON`).
pub const RAY_EPSILON: f64 = 1.0e-7;

/// Surface clipping epsilon used by `DefaultStrutConnectionShape.SURFACE_CLIP_EPSILON`.
pub const SURFACE_CLIP_EPSILON: f64 = 1.0e-4;

/// Default cable connection shape tangent extension (`CableStrutConnectionShape.TANGENT_EXTENSION`).
pub const TANGENT_EXTENSION: f64 = 8.0;

/// Adjacent block tolerance for shadow lighting (`IAntiClippedShadowLighter.ADJACENT_BLOCK_TOLERANCE`).
pub const ADJACENT_BLOCK_TOLERANCE: f32 = 0.3;

/// Default voxel shape resolution in pixels (`StrutModelType.DEFAULT_VOXEL_SHAPE_RESOLUTION`).
pub const DEFAULT_VOXEL_SHAPE_RESOLUTION: i32 = 4;

/// Minimum dot product threshold for `MAX_ANGLE_DEGREES` (`cos(90°)`).
pub fn min_dot_threshold() -> f64 {
    MAX_ANGLE_DEGREES.to_radians().cos()
}

/// Validates a namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Integer 3D block coordinate ordered identically to Minecraft's `Vec3i.compareTo` (Y, then Z, then X).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    /// Create a new block position.
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Convert to a `[i32; 3]` array.
    pub const fn to_array(self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }

    /// Create from a `[i32; 3]` array.
    pub const fn from_array(a: [i32; 3]) -> Self {
        Self { x: a[0], y: a[1], z: a[2] }
    }

    /// Subtract another block position (`self - other`).
    pub const fn subtract(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }

    /// Offset this position by another position or relative delta.
    pub const fn offset(self, delta: Self) -> Self {
        Self {
            x: self.x + delta.x,
            y: self.y + delta.y,
            z: self.z + delta.z,
        }
    }

    /// Step one block in `dir`.
    pub const fn relative(self, dir: Direction) -> Self {
        let [dx, dy, dz] = dir.step();
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    /// Center of this block in world coordinates (`+0.5, +0.5, +0.5`).
    pub fn center(self) -> Vec3 {
        Vec3::new(self.x as f64 + 0.5, self.y as f64 + 0.5, self.z as f64 + 0.5)
    }

    /// Squared Euclidean distance to `other`.
    pub fn dist_sqr(self, other: Self) -> i64 {
        let dx = i64::from(other.x - self.x);
        let dy = i64::from(other.y - self.y);
        let dz = i64::from(other.z - self.z);
        dx * dx + dy * dy + dz * dz
    }

    /// Euclidean distance to `other`.
    pub fn dist(self, other: Self) -> f64 {
        (self.dist_sqr(other) as f64).sqrt()
    }
}

impl Ord for BlockPos {
    fn cmp(&self, other: &Self) -> Ordering {
        self.y
            .cmp(&other.y)
            .then_with(|| self.z.cmp(&other.z))
            .then_with(|| self.x.cmp(&other.x))
    }
}

impl PartialOrd for BlockPos {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Double-precision 3D vector for strut geometry and clipping math.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    /// Create a new vector.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Zero vector.
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };

    /// Component-wise addition.
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    /// Component-wise subtraction.
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    /// Scalar multiplication.
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    /// Dot product.
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    /// Cross product.
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    /// Squared length.
    pub fn length_sqr(self) -> f64 {
        self.dot(self)
    }

    /// Euclidean length.
    pub fn length(self) -> f64 {
        self.length_sqr().sqrt()
    }

    /// Squared distance to `other`.
    pub fn dist_sqr(self, other: Self) -> f64 {
        self.sub(other).length_sqr()
    }

    /// Linear interpolation between `self` and `other`.
    pub fn lerp(self, other: Self, t: f64) -> Self {
        self.add(other.sub(self).scale(t))
    }

    /// Return a unit vector if length squared is non-degenerate.
    pub fn normalize(self) -> Option<Self> {
        let len_sq = self.length_sqr();
        if len_sq < MIN_LENGTH_SQR {
            None
        } else {
            let inv = 1.0 / len_sq.sqrt();
            Some(self.scale(inv))
        }
    }

    /// Floor to enclosing integer `BlockPos`.
    pub fn to_block_pos(self) -> BlockPos {
        BlockPos::new(self.x.floor() as i32, self.y.floor() as i32, self.z.floor() as i32)
    }
}

/// Cardinal block face direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Direction {
    /// All six cardinal directions.
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    /// Integer step vector `[dx, dy, dz]`.
    pub const fn step(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }

    /// Unit normal vector for this direction.
    pub const fn normal(self) -> Vec3 {
        let [x, y, z] = self.step();
        Vec3::new(x as f64, y as f64, z as f64)
    }

    /// Opposite direction.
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

    /// Canonical lowercase name matching Minecraft's `Direction.getName()`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    /// Parse a lowercase direction name.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "down" => Some(Self::Down),
            "up" => Some(Self::Up),
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }

    /// Stable numeric index matching Minecraft `Direction.get3DDataValue()`.
    pub const fn id(self) -> u8 {
        match self {
            Self::Down => 0,
            Self::Up => 1,
            Self::North => 2,
            Self::South => 3,
            Self::West => 4,
            Self::East => 5,
        }
    }

    /// Inverse of [`Self::id`].
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Self::Down),
            1 => Some(Self::Up),
            2 => Some(Self::North),
            3 => Some(Self::South),
            4 => Some(Self::West),
            5 => Some(Self::East),
            _ => None,
        }
    }
}

/// Canonical unordered connection key matching `com.cake.struts.content.structure.ConnectionKey`.
/// Always stores `a <= b` according to `BlockPos` (`Vec3i.compareTo`) ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectionKey {
    a: BlockPos,
    b: BlockPos,
}

impl ConnectionKey {
    /// Construct a canonical connection key, swapping endpoints if `first > second`.
    pub fn new(first: BlockPos, second: BlockPos) -> Self {
        if first.cmp(&second) == Ordering::Greater {
            Self { a: second, b: first }
        } else {
            Self { a: first, b: second }
        }
    }

    /// First canonical endpoint (`a <= b`).
    pub const fn a(self) -> BlockPos {
        self.a
    }

    /// Second canonical endpoint (`b >= a`).
    pub const fn b(self) -> BlockPos {
        self.b
    }

    /// Midpoint between the two block centers, used for dropping broken anchor items.
    pub fn midpoint_pos(self) -> BlockPos {
        self.a.center().lerp(self.b.center(), 0.5).to_block_pos()
    }
}

/// Connection entry stored on a strut block entity (`GirderConnectionNode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GirderConnectionNode {
    /// Relative offset from the owning anchor to the peer anchor.
    pub relative_offset: BlockPos,
    /// Facing direction of the peer anchor.
    pub peer_facing: Direction,
}

impl GirderConnectionNode {
    /// Create a node relative to `owner` pointing to `peer` with `peer_facing`.
    pub const fn from_absolute(owner: BlockPos, peer: BlockPos, peer_facing: Direction) -> Self {
        Self {
            relative_offset: peer.subtract(owner),
            peer_facing,
        }
    }

    /// Resolve the absolute peer position from `owner`.
    pub const fn absolute_from(self, owner: BlockPos) -> BlockPos {
        owner.offset(self.relative_offset)
    }
}

/// Parameters controlling cable strut sag curve sampling (`CableStrutInfo`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CableStrutInfo {
    /// Sag fraction relative to span length.
    pub sag: f32,
    /// Tangent dot threshold for adaptive subdivision.
    pub tangent_dot_threshold: f32,
    /// Minimum curve step distance in blocks.
    pub min_step: f32,
    /// Maximum number of segments.
    pub max_segments: i32,
}

impl CableStrutInfo {
    /// Construct with upstream defaults (`0.995`, `0.5`, `64`).
    pub const fn with_sag(sag: f32) -> Self {
        Self {
            sag,
            tangent_dot_threshold: 0.995,
            min_step: 0.5,
            max_segments: 64,
        }
    }

    /// Return a copy with zero sag (tensioned cable).
    pub const fn with_zero_sag(self) -> Self {
        Self {
            sag: 0.0,
            tangent_dot_threshold: self.tangent_dot_threshold,
            min_step: self.min_step,
            max_segments: self.max_segments,
        }
    }
}

/// Evaluate a point on a sagging cable curve (`CableStrutModelManipulator.sagPoint`).
///
/// `p(t) = start + dir * t + (0, -sag_depth * 4 * t * (1 - t), 0)`
pub fn sag_point(start: Vec3, delta: Vec3, t: f64, sag_depth: f64) -> Vec3 {
    let base = start.add(delta.scale(t));
    let arc = 4.0 * t * (1.0 - t);
    base.add(Vec3::new(0.0, -sag_depth * arc, 0.0))
}

/// Sample points along a cable strut curve (`CableStrutModelManipulator.sampleCurvePoints`).
pub fn sample_cable_curve_points(
    start: Vec3,
    end: Vec3,
    info: CableStrutInfo,
    max_distance: f64,
) -> Vec<Vec3> {
    let delta = end.sub(start);
    let len = delta.length();
    if len <= 1.0e-4 {
        return vec![start, end];
    }
    let clamped = max_distance.clamp(0.0, len);
    if clamped <= 1.0e-4 {
        return vec![start, start];
    }
    let t_max = (clamped / len).min(1.0);
    let sag_depth = f64::from(info.sag) * len;
    let min_step = f64::from(info.min_step).max(0.1);
    let max_segments = info.max_segments.max(1) as f64;
    let step = min_step.max(len / max_segments);
    let dt = t_max.min(step / len).max(1.0e-6);

    let mut points = Vec::new();
    let mut t = 0.0;
    while t < t_max {
        points.push(sag_point(start, delta, t, sag_depth));
        t += dt;
    }
    points.push(sag_point(start, delta, t_max, sag_depth));
    points
}

/// Metadata describing a strut model variant (`StrutModelType`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrutModelType {
    /// Segment model resource location.
    pub segment_model: String,
    /// Cap texture resource location.
    pub cap_texture: String,
    /// Cross-section width in pixels.
    pub shape_size_x_px: i32,
    /// Cross-section height in pixels.
    pub shape_size_y_px: i32,
    /// Voxel shape resolution in pixels.
    pub voxel_shape_resolution_px: i32,
}

impl StrutModelType {
    /// Default beam cross-section width in pixels (`StrutModelType` 2-arg constructor).
    pub const DEFAULT_WIDTH_PX: i32 = 8;

    /// Default beam cross-section height in pixels (`StrutModelType` 2-arg constructor).
    pub const DEFAULT_HEIGHT_PX: i32 = 12;

    /// Construct a model type with default voxel shape resolution (4 px).
    pub fn new(
        segment_model: impl Into<String>,
        cap_texture: impl Into<String>,
        shape_size_x_px: i32,
        shape_size_y_px: i32,
    ) -> Self {
        Self::with_resolution(
            segment_model,
            cap_texture,
            shape_size_x_px,
            shape_size_y_px,
            DEFAULT_VOXEL_SHAPE_RESOLUTION,
        )
    }

    /// Construct a model type with an explicit voxel shape resolution, clamped to `>= 1` (matching upstream).
    pub fn with_resolution(
        segment_model: impl Into<String>,
        cap_texture: impl Into<String>,
        shape_size_x_px: i32,
        shape_size_y_px: i32,
        voxel_shape_resolution_px: i32,
    ) -> Self {
        Self {
            segment_model: segment_model.into(),
            cap_texture: cap_texture.into(),
            shape_size_x_px,
            shape_size_y_px,
            voxel_shape_resolution_px: voxel_shape_resolution_px.max(1),
        }
    }
}

/// Axis-aligned bounding box in pixel units `[0..16]` (may extend outside block bounds like `[-5..21]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttachmentBox {
    pub min_x: f64,
    pub min_y: f64,
    pub min_z: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub max_z: f64,
}

/// Exact attachment base shape matching `StrutBlock.getAttachmentBaseShape(facing, include_extension)`.
pub const fn get_attachment_base_shape(facing: Direction, include_extension: bool) -> AttachmentBox {
    // Upstream switches on `facing.getOpposite()`.
    match facing.opposite() {
        Direction::Down => AttachmentBox {
            min_x: 3.0,
            min_y: if include_extension { -5.0 } else { 0.0 },
            min_z: 3.0,
            max_x: 13.0,
            max_y: 1.0,
            max_z: 13.0,
        },
        Direction::Up => AttachmentBox {
            min_x: 3.0,
            min_y: 15.0,
            min_z: 3.0,
            max_x: 13.0,
            max_y: if include_extension { 21.0 } else { 16.0 },
            max_z: 13.0,
        },
        Direction::North => AttachmentBox {
            min_x: 3.0,
            min_y: 3.0,
            min_z: if include_extension { -5.0 } else { 0.0 },
            max_x: 13.0,
            max_y: 13.0,
            max_z: 1.0,
        },
        Direction::South => AttachmentBox {
            min_x: 3.0,
            min_y: 3.0,
            min_z: 15.0,
            max_x: 13.0,
            max_y: 13.0,
            max_z: if include_extension { 21.0 } else { 16.0 },
        },
        Direction::West => AttachmentBox {
            min_x: if include_extension { -5.0 } else { 0.0 },
            min_y: 3.0,
            min_z: 3.0,
            max_x: 1.0,
            max_y: 13.0,
            max_z: 13.0,
        },
        Direction::East => AttachmentBox {
            min_x: 15.0,
            min_y: 3.0,
            min_z: 3.0,
            max_x: if include_extension { 21.0 } else { 16.0 },
            max_y: 13.0,
            max_z: 13.0,
        },
    }
}

/// Specific reason a strut connection was accepted or rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationError {
    /// Both endpoints refer to the same block position.
    SamePosition,
    /// Span has non-zero displacement on all 3 axes (3D diagonal struts are disallowed).
    ThreeAxisDiagonal,
    /// Purely vertical span (`dx == 0 && dz == 0 && dy != 0`) is disallowed.
    PurelyVertical,
    /// Straight-line distance exceeds `MAX_SPAN` (30 blocks, distance² > 900).
    ExceedsMaxSpan,
    /// Direction from `from` to `to` exceeds `MAX_ANGLE_DEGREES` (90°) from `from_facing`.
    FromAngleExceeded,
    /// Direction from `to` to `from` exceeds `MAX_ANGLE_DEGREES` (90°) from `to_facing`.
    ToAngleExceeded,
}

/// Check if `dir` lies within `MAX_ANGLE_DEGREES` (90°) of `facing` (`StrutBlockItem.isWithinAngle`).
pub fn is_within_angle(dir: Vec3, facing: Direction) -> bool {
    if dir.length_sqr() < 1.0e-6 {
        return false;
    }
    let Some(unit_dir) = dir.normalize() else { return false };
    let dot = unit_dir.dot(facing.normal());
    dot >= min_dot_threshold()
}

/// Validate a proposed strut connection with detailed reason (`StrutBlockItem.isValidConnection`).
pub fn validate_connection(
    from_pos: BlockPos,
    from_facing: Direction,
    to_pos: BlockPos,
    to_facing: Direction,
) -> Result<(), ValidationError> {
    if from_pos == to_pos {
        return Err(ValidationError::SamePosition);
    }
    let dx = to_pos.x - from_pos.x;
    let dy = to_pos.y - from_pos.y;
    let dz = to_pos.z - from_pos.z;

    let non_zero_axes = usize::from(dx != 0) + usize::from(dy != 0) + usize::from(dz != 0);
    if non_zero_axes >= 3 {
        return Err(ValidationError::ThreeAxisDiagonal);
    }
    if dy != 0 && dx == 0 && dz == 0 {
        return Err(ValidationError::PurelyVertical);
    }
    let dist_sqr = from_pos.dist_sqr(to_pos) as f64;
    if dist_sqr > MAX_SPAN_SQR {
        return Err(ValidationError::ExceedsMaxSpan);
    }

    let from_center = from_pos.center();
    let to_center = to_pos.center();
    if !is_within_angle(to_center.sub(from_center), from_facing) {
        return Err(ValidationError::FromAngleExceeded);
    }
    if !is_within_angle(from_center.sub(to_center), to_facing) {
        return Err(ValidationError::ToAngleExceeded);
    }
    Ok(())
}

/// Boolean helper matching `StrutBlockItem.isValidConnection`.
pub fn is_valid_connection(
    from_pos: BlockPos,
    from_facing: Direction,
    to_pos: BlockPos,
    to_facing: Direction,
) -> bool {
    validate_connection(from_pos, from_facing, to_pos, to_facing).is_ok()
}

/// Count how many new anchor items are required to connect two positions (`0`, `1`, or `2`).
pub const fn required_anchor_count(from_exists: bool, to_exists: bool) -> u32 {
    (!from_exists as u32) + (!to_exists as u32)
}

/// Resolve the anchor placement position matching `StrutBlockItem.resolvePlacementPos`.
///
/// If the clicked block is already this strut block, return `clicked_pos`.
/// Otherwise check the adjacent block along `clicked_face`: if it is replaceable or
/// already this strut block, return that adjacent position; else `None`.
pub const fn resolve_placement_pos(
    clicked_pos: BlockPos,
    clicked_face: Direction,
    clicked_is_strut: bool,
    adj_replaceable_or_strut: bool,
) -> Option<BlockPos> {
    if clicked_is_strut {
        return Some(clicked_pos);
    }
    if adj_replaceable_or_strut {
        Some(clicked_pos.relative(clicked_face))
    } else {
        None
    }
}

/// Result of attempting to complete a strut connection (`StrutBlockItem.ConnectionResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionResult {
    /// Connection succeeded and consumed `consumed` anchor items.
    Success { consumed: u32 },
    /// Connection geometry or placement position was invalid (selection cleared).
    Invalid(ValidationError),
    /// Player lacked `missing` additional strut anchor items (selection kept).
    MissingItems { missing: u32 },
}

/// Per-item two-click placement state matching `StrutBlockItem` data components.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlacementState {
    pub from: Option<BlockPos>,
    pub from_face: Option<Direction>,
}

impl PlacementState {
    /// Clear the stored anchor selection (shift-right-click or completion).
    pub fn clear(&mut self) -> bool {
        let had_any = self.from.is_some() || self.from_face.is_some();
        self.from = None;
        self.from_face = None;
        had_any
    }

    /// Record the first clicked anchor.
    pub fn select_from(&mut self, pos: BlockPos, face: Direction) {
        self.from = Some(pos);
        self.from_face = Some(face);
    }

    /// Whether the item should show an enchantment glint (`StrutBlockItem.isFoil`).
    pub const fn is_foil(&self) -> bool {
        self.from.is_some()
    }

    /// Attempt to finalize the connection to `(to_pos, to_face)`.
    pub fn try_complete(
        &mut self,
        to_pos: BlockPos,
        to_face: Direction,
        from_exists: bool,
        to_exists: bool,
        available_items: u32,
        creative: bool,
    ) -> ConnectionResult {
        let Some(from_pos) = self.from else {
            self.select_from(to_pos, to_face);
            return ConnectionResult::Success { consumed: 0 };
        };
        let from_face = self.from_face.unwrap_or_else(|| to_face.opposite());
        if let Err(err) = validate_connection(from_pos, from_face, to_pos, to_face) {
            self.clear();
            return ConnectionResult::Invalid(err);
        }
        let needed = required_anchor_count(from_exists, to_exists);
        if !creative && available_items < needed {
            // Upstream keeps selection on MISSING_ITEMS so the player can grab more struts.
            return ConnectionResult::MissingItems { missing: needed - available_items };
        }
        self.clear();
        ConnectionResult::Success { consumed: if creative { 0 } else { needed } }
    }
}

/// Surface plane defined by a point and unit normal (`SurfaceClippingHelper.SurfacePlane`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePlane {
    pub point: Vec3,
    pub normal: Vec3,
}

/// Result of clipping a 3D line segment against one or more surface planes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClippedSegment {
    pub start: Vec3,
    pub end: Vec3,
    pub clipped: bool,
}

/// Construct the attachment surface plane for `(pos, facing)` (`SurfaceClippingHelper.surfacePlane`).
pub fn surface_plane(pos: BlockPos, facing: Direction) -> SurfacePlane {
    let normal = facing.normal();
    let point = pos.center().add(normal.scale(CLIP_PLANE_OFFSET));
    SurfacePlane { point, normal }
}

/// Signed distance from `point` to `plane`.
pub fn signed_distance(point: Vec3, plane: SurfacePlane) -> f64 {
    point.sub(plane.point).dot(plane.normal)
}

/// Whether `point` is on the inside (positive) half-space of `plane` within `epsilon`.
pub fn is_inside(point: Vec3, plane: SurfacePlane, epsilon: f64) -> bool {
    signed_distance(point, plane) >= -epsilon
}

/// Clip a line segment against a single plane (`SurfaceClippingHelper.clipSegmentToPlane`).
pub fn clip_segment_to_plane(
    start: Vec3,
    end: Vec3,
    plane: SurfacePlane,
    epsilon: f64,
) -> Option<ClippedSegment> {
    let d0 = signed_distance(start, plane);
    let d1 = signed_distance(end, plane);
    let in0 = d0 >= -epsilon;
    let in1 = d1 >= -epsilon;

    if !in0 && !in1 {
        return None;
    }
    if in0 && in1 {
        return Some(ClippedSegment { start, end, clipped: false });
    }
    let denom = d0 - d1;
    if denom.abs() <= MIN_LENGTH_SQR {
        return None;
    }
    let t = (d0 / denom).clamp(0.0, 1.0);
    let hit = start.lerp(end, t);
    let (ns, ne) = if in0 { (start, hit) } else { (hit, end) };
    if ns.dist_sqr(ne) < MIN_LENGTH_SQR {
        return None;
    }
    Some(ClippedSegment { start: ns, end: ne, clipped: true })
}

/// Clip a segment against two planes (`SurfaceClippingHelper.clipSegmentToPlanes`).
pub fn clip_segment_to_planes(
    start: Vec3,
    end: Vec3,
    plane_a: SurfacePlane,
    plane_b: SurfacePlane,
    epsilon: f64,
) -> Option<ClippedSegment> {
    let first = clip_segment_to_plane(start, end, plane_a, epsilon)?;
    let second = clip_segment_to_plane(first.start, first.end, plane_b, epsilon)?;
    Some(ClippedSegment {
        start: second.start,
        end: second.end,
        clipped: first.clipped || second.clipped,
    })
}

/// Sutherland-Hodgman polygon clip against a half-space plane (`SurfaceClippingHelper.clipPolygonToPlane`).
pub fn clip_polygon_to_plane(vertices: &[Vec3], plane: SurfacePlane, epsilon: f64) -> Vec<Vec3> {
    if vertices.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(vertices.len() + 1);
    let mut prev = *vertices.last().unwrap();
    let mut prev_d = signed_distance(prev, plane);
    let mut prev_in = prev_d >= -epsilon;

    for &curr in vertices {
        let curr_d = signed_distance(curr, plane);
        let curr_in = curr_d >= -epsilon;
        if curr_in {
            if !prev_in && (prev_d - curr_d).abs() >= INTERSECTION_EPSILON {
                let t = (prev_d / (prev_d - curr_d)).clamp(0.0, 1.0);
                out.push(prev.lerp(curr, t));
            }
            out.push(curr);
        } else if prev_in && (prev_d - curr_d).abs() >= INTERSECTION_EPSILON {
            let t = (prev_d / (prev_d - curr_d)).clamp(0.0, 1.0);
            out.push(prev.lerp(curr, t));
        }
        prev = curr;
        prev_d = curr_d;
        prev_in = curr_in;
    }
    out
}

/// Compute a deterministic unit vector perpendicular to `dir` (`SurfaceClippingHelper.perpendicularUnit`).
pub fn perpendicular_unit(dir: Vec3) -> Vec3 {
    let mut candidate = Vec3::new(0.0, 1.0, 0.0).cross(dir);
    if candidate.length_sqr() < MIN_LENGTH_SQR {
        candidate = Vec3::new(1.0, 0.0, 0.0).cross(dir);
    }
    candidate.normalize().unwrap_or(Vec3::new(1.0, 0.0, 0.0))
}

/// Intersect a ray segment `[origin, end]` with an oriented bounding box (returns `Some(t)` in `[0, 1]`).
#[allow(clippy::too_many_arguments)]
pub fn intersect_ray_with_obb(
    origin: Vec3,
    end: Vec3,
    center: Vec3,
    axis_u: Vec3,
    axis_v: Vec3,
    axis_w: Vec3,
    half_u: f64,
    half_v: f64,
    half_w: f64,
) -> Option<f64> {
    let delta = end.sub(origin);
    let rel = center.sub(origin);
    let mut t_range = [0.0_f64, 1.0_f64];
    let axes = [(axis_u, half_u), (axis_v, half_v), (axis_w, half_w)];
    for (axis, half) in axes {
        let e = axis.dot(rel);
        let f = axis.dot(delta);
        if f.abs() > INTERSECTION_EPSILON {
            let mut t1 = (e + half) / f;
            let mut t2 = (e - half) / f;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            if t1 > t_range[0] {
                t_range[0] = t1;
            }
            if t2 < t_range[1] {
                t_range[1] = t2;
            }
            if t_range[0] > t_range[1] {
                return None;
            }
        } else if -e - half > 0.0 || -e + half < 0.0 {
            return None;
        }
    }
    Some(t_range[0])
}

/// Compute straight-line intermediate voxel positions between `from` and `to` (excluding endpoints),
/// matching `BlockyStrutLineGeometry.straightLine` traversal logic.
pub fn straight_line(from: BlockPos, to: BlockPos) -> Vec<BlockPos> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let dz = to.z - from.z;
    let steps = dx.abs().max(dy.abs()).max(dz.abs());
    if steps <= 1 {
        return Vec::new();
    }
    let sx = dx.signum();
    let sy = dy.signum();
    let sz = dz.signum();
    let mut out = Vec::with_capacity((steps - 1) as usize);
    for i in 1..steps {
        // Exact integer step for axis-aligned/45-degree lines; rounded interpolation otherwise.
        let x = if dx.abs() == steps || dx == 0 {
            from.x + sx * i
        } else {
            (from.x as f64 + (dx as f64) * (i as f64) / (steps as f64)).round() as i32
        };
        let y = if dy.abs() == steps || dy == 0 {
            from.y + sy * i
        } else {
            (from.y as f64 + (dy as f64) * (i as f64) / (steps as f64)).round() as i32
        };
        let z = if dz.abs() == steps || dz == 0 {
            from.z + sz * i
        } else {
            (from.z as f64 + (dz as f64) * (i as f64) / (steps as f64)).round() as i32
        };
        let pos = BlockPos::new(x, y, z);
        if pos != from && pos != to && out.last().copied() != Some(pos) {
            out.push(pos);
        }
    }
    out
}

/// Stored state for one strut anchor block (`StrutBlockEntity`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StrutAnchorState {
    pub facing: Option<Direction>,
    pub connections: BTreeSet<GirderConnectionNode>,
    pub tensioned_offsets: BTreeSet<BlockPos>,
}

impl StrutAnchorState {
    /// Number of connections attached to this anchor.
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Whether any connection on this anchor is currently untensioned.
    pub fn has_any_untensioned(&self) -> bool {
        self.connections
            .iter()
            .any(|node| !self.tensioned_offsets.contains(&node.relative_offset))
    }

    /// Toggle tension on all connections attached to this anchor (`StrutBlockEntity.toggleAllCableTension`).
    /// Returns `true` if cables were tightened (tensioned), `false` if slackened.
    pub fn toggle_all_cable_tension(&mut self) -> bool {
        let tighten = self.has_any_untensioned();
        self.tensioned_offsets.clear();
        if tighten {
            for node in &self.connections {
                self.tensioned_offsets.insert(node.relative_offset);
            }
        }
        tighten
    }

    /// Add a connection node from `owner` to `peer`.
    pub fn add_connection(&mut self, owner: BlockPos, peer: BlockPos, peer_facing: Direction) -> bool {
        if owner == peer {
            return false;
        }
        self.connections.insert(GirderConnectionNode::from_absolute(owner, peer, peer_facing))
    }

    /// Remove the connection node pointing to `peer`.
    pub fn remove_connection(&mut self, owner: BlockPos, peer: BlockPos) -> bool {
        let offset = peer.subtract(owner);
        self.tensioned_offsets.remove(&offset);
        let target = self
            .connections
            .iter()
            .copied()
            .find(|n| n.relative_offset == offset);
        if let Some(node) = target {
            self.connections.remove(&node)
        } else {
            false
        }
    }
}

/// Side effects produced when breaking a strut connection (`StrutBreakerHelper` / `GirderStrutStructureRestoreHandler`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BreakOutcome {
    /// Connections removed (usually 1 for targeted break, possibly many when a structure block is destroyed).
    pub removed_connections: Vec<ConnectionKey>,
    /// Anchor block positions whose connection count reached 0 and should be destroyed.
    pub destroyed_anchors: Vec<BlockPos>,
    /// Intermediate structure block positions that no longer carry any connection and should be cleared.
    pub cleared_structures: Vec<BlockPos>,
    /// Anchor item drops generated when not in creative mode.
    pub drop_count: usize,
    /// When `true` (wrench break in survival), drops go to player inventory first before falling back to `drop_pos`.
    pub deliver_to_inventory: bool,
    /// Midpoint position where non-wrench drops (or overflow wrench drops) spawn.
    pub drop_pos: Option<BlockPos>,
}

/// Deterministic server-side graph of strut anchors, connections, and structure voxels.
/// Mirrors `StrutBlockEntity`, `GirderStrutStructureShapes`, `PositionData`, `StrutBreakerHelper`,
/// and `GirderStrutStructureRestoreHandler`.
#[derive(Clone, Debug, Default)]
pub struct StrutGraph {
    anchors: BTreeMap<BlockPos, StrutAnchorState>,
    connections: BTreeSet<ConnectionKey>,
    /// Maps each intermediate structure block voxel to all connections passing through it.
    structures: BTreeMap<BlockPos, BTreeSet<ConnectionKey>>,
    /// Maps each connection to the structure voxels it occupies.
    connection_structures: BTreeMap<ConnectionKey, Vec<BlockPos>>,
}

impl StrutGraph {
    /// Create an empty strut graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of tracked anchor positions.
    pub fn anchor_count(&self) -> usize {
        self.anchors.len()
    }

    /// Number of active connections.
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Number of occupied intermediate structure block positions.
    pub fn structure_block_count(&self) -> usize {
        self.structures.len()
    }

    /// Borrow anchor state at `pos`.
    pub fn anchor(&self, pos: BlockPos) -> Option<&StrutAnchorState> {
        self.anchors.get(&pos)
    }

    /// Connections passing through structure block `pos`.
    pub fn connections_at(&self, pos: BlockPos) -> BTreeSet<ConnectionKey> {
        self.structures.get(&pos).cloned().unwrap_or_default()
    }

    /// Intermediate structure positions registered for `key`.
    pub fn structure_positions_for(&self, key: ConnectionKey) -> Vec<BlockPos> {
        self.connection_structures.get(&key).cloned().unwrap_or_default()
    }

    /// Connect two anchors after validating geometry, returning the created `ConnectionKey`
    /// and the intermediate structure positions to populate.
    pub fn connect(
        &mut self,
        from_pos: BlockPos,
        from_facing: Direction,
        to_pos: BlockPos,
        to_facing: Direction,
    ) -> Result<(ConnectionKey, Vec<BlockPos>), ValidationError> {
        validate_connection(from_pos, from_facing, to_pos, to_facing)?;
        let key = ConnectionKey::new(from_pos, to_pos);

        let a = self.anchors.entry(from_pos).or_default();
        a.facing = Some(from_facing);
        a.add_connection(from_pos, to_pos, to_facing);

        let b = self.anchors.entry(to_pos).or_default();
        b.facing = Some(to_facing);
        b.add_connection(to_pos, from_pos, from_facing);

        self.connections.insert(key);

        let positions = straight_line(key.a(), key.b());
        for &p in &positions {
            self.structures.entry(p).or_default().insert(key);
        }
        self.connection_structures.insert(key, positions.clone());
        Ok((key, positions))
    }

    /// Toggle tension on all cables attached to `anchor_pos` and sync the new state to each peer
    /// anchor (`StrutBlockEntity.toggleAllCableTension` + `syncTensionToPeer`).
    /// Returns `Some(tightened)` if `anchor_pos` is a tracked anchor.
    pub fn toggle_all_cable_tension(&mut self, anchor_pos: BlockPos) -> Option<bool> {
        let (tighten, peers) = {
            let anchor = self.anchors.get_mut(&anchor_pos)?;
            let tightened = anchor.toggle_all_cable_tension();
            let peer_list: Vec<BlockPos> = anchor
                .connections
                .iter()
                .map(|n| n.absolute_from(anchor_pos))
                .collect();
            (tightened, peer_list)
        };
        for peer_pos in peers {
            if let Some(peer) = self.anchors.get_mut(&peer_pos) {
                let back_offset = anchor_pos.subtract(peer_pos);
                if tighten {
                    peer.tensioned_offsets.insert(back_offset);
                } else {
                    peer.tensioned_offsets.remove(&back_offset);
                }
            }
        }
        Some(tighten)
    }

    /// Break a single connection (`StrutBreakerHelper.breakStrut`), dropping items at midpoint in survival.
    pub fn break_strut(&mut self, key: ConnectionKey, creative: bool) -> BreakOutcome {
        self.break_strut_with_mode(key, creative, false)
    }

    /// Break a single connection with explicit wrench delivery semantics (`StrutBreakerHelper.breakStrut`).
    pub fn break_strut_with_mode(
        &mut self,
        key: ConnectionKey,
        creative: bool,
        is_wrench: bool,
    ) -> BreakOutcome {
        let mut outcome = BreakOutcome::default();
        if !self.connections.remove(&key) {
            return outcome;
        }
        outcome.removed_connections.push(key);
        outcome.drop_pos = Some(key.midpoint_pos());

        self.unregister_structures_for(key, &mut outcome.cleared_structures);

        for (endpoint, peer) in [(key.a(), key.b()), (key.b(), key.a())] {
            if let Some(anchor) = self.anchors.get_mut(&endpoint) {
                anchor.remove_connection(endpoint, peer);
                if anchor.connection_count() == 0 {
                    self.anchors.remove(&endpoint);
                    outcome.destroyed_anchors.push(endpoint);
                }
            }
        }
        if !creative {
            outcome.drop_count = outcome.destroyed_anchors.len();
            outcome.deliver_to_inventory = is_wrench && outcome.drop_count > 0;
        }
        outcome
    }

    /// Handle direct destruction of a `struts:girder_strut_structure` block (`GirderStrutStructureRestoreHandler`).
    pub fn on_structure_block_broken(&mut self, pos: BlockPos, creative: bool) -> BreakOutcome {
        let keys: Vec<ConnectionKey> = self.connections_at(pos).into_iter().collect();
        let mut outcome = BreakOutcome::default();
        for key in keys {
            let partial = self.break_strut(key, creative);
            outcome.removed_connections.extend(partial.removed_connections);
            outcome.destroyed_anchors.extend(partial.destroyed_anchors);
            outcome.cleared_structures.extend(partial.cleared_structures);
            outcome.drop_count += partial.drop_count;
            if outcome.drop_pos.is_none() {
                outcome.drop_pos = partial.drop_pos;
            }
        }
        outcome.cleared_structures.sort();
        outcome.cleared_structures.dedup();
        outcome.destroyed_anchors.sort();
        outcome.destroyed_anchors.dedup();
        outcome
    }

    /// Handle destruction of an anchor block, removing all connections attached to it.
    pub fn on_anchor_broken(&mut self, anchor_pos: BlockPos, creative: bool) -> BreakOutcome {
        let Some(anchor) = self.anchors.get(&anchor_pos) else {
            return BreakOutcome::default();
        };
        let keys: Vec<ConnectionKey> = anchor
            .connections
            .iter()
            .map(|n| ConnectionKey::new(anchor_pos, n.absolute_from(anchor_pos)))
            .collect();
        let mut outcome = BreakOutcome::default();
        for key in keys {
            let partial = self.break_strut(key, creative);
            outcome.removed_connections.extend(partial.removed_connections);
            outcome.destroyed_anchors.extend(partial.destroyed_anchors);
            outcome.cleared_structures.extend(partial.cleared_structures);
            outcome.drop_count += partial.drop_count;
            if outcome.drop_pos.is_none() {
                outcome.drop_pos = partial.drop_pos;
            }
        }
        outcome.cleared_structures.sort();
        outcome.cleared_structures.dedup();
        outcome.destroyed_anchors.sort();
        outcome.destroyed_anchors.dedup();
        outcome
    }

    /// Clear all tracked state.
    pub fn clear(&mut self) {
        self.anchors.clear();
        self.connections.clear();
        self.structures.clear();
        self.connection_structures.clear();
    }

    fn unregister_structures_for(&mut self, key: ConnectionKey, cleared: &mut Vec<BlockPos>) {
        if let Some(positions) = self.connection_structures.remove(&key) {
            for pos in positions {
                if let Some(set) = self.structures.get_mut(&pos) {
                    set.remove(&key);
                    if set.is_empty() {
                        self.structures.remove(&pos);
                        cleared.push(pos);
                    }
                }
            }
        }
    }
}

/// Network payload matching `com.cake.struts.network.BreakStrutPacket`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakStrutPayload {
    pub target: ConnectionKey,
    pub is_wrench: bool,
}

impl BreakStrutPayload {
    /// Serialized byte length: 6 × i32 big-endian + 1 bool byte = 25 bytes.
    pub const ENCODED_LEN: usize = 25;

    /// Encode to fixed-size deterministic bytes.
    pub fn encode(&self) -> [u8; Self::ENCODED_LEN] {
        let mut out = [0u8; Self::ENCODED_LEN];
        let a = self.target.a();
        let b = self.target.b();
        let coords = [a.x, a.y, a.z, b.x, b.y, b.z];
        for (i, c) in coords.into_iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&c.to_be_bytes());
        }
        out[24] = u8::from(self.is_wrench);
        out
    }

    /// Decode from bytes; returns `None` if length is not `ENCODED_LEN` or flag byte is invalid.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::ENCODED_LEN {
            return None;
        }
        let read_i32 = |i: usize| -> i32 {
            i32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]])
        };
        let a = BlockPos::new(read_i32(0), read_i32(4), read_i32(8));
        let b = BlockPos::new(read_i32(12), read_i32(16), read_i32(20));
        let is_wrench = match bytes[24] {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Self {
            target: ConnectionKey::new(a, b),
            is_wrench,
        })
    }
}
