//! The vanilla value types the Java sources use (`BlockPos`, `Direction`, `Vec3`, `InteractionHand`,
//! `InteractionResult`, `BlockHitResult`, `SlabType`, `Mth.sin`/`cos`), with the members they call.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }
    pub fn get_x(self) -> i32 {
        self.x
    }
    pub fn get_y(self) -> i32 {
        self.y
    }
    pub fn get_z(self) -> i32 {
        self.z
    }
    pub fn offset(self, x: i32, y: i32, z: i32) -> Self {
        Self::new(self.x + x, self.y + y, self.z + z)
    }
    pub fn below(self) -> Self {
        self.offset(0, -1, 0)
    }
    pub fn above(self) -> Self {
        self.offset(0, 1, 0)
    }
    pub fn relative(self, dir: Direction) -> Self {
        let [x, y, z] = dir.normal();
        self.offset(x, y, z)
    }
    pub fn to_array(self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Direction {
    /// `Direction.VALUES`, in declaration order.
    pub const VALUES: [Direction; 6] = [Self::Down, Self::Up, Self::North, Self::South, Self::West, Self::East];
    /// `Direction.BY_2D_DATA`.
    const BY_2D_DATA: [Direction; 4] = [Self::South, Self::West, Self::North, Self::East];

    pub fn normal(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }
    pub fn get_step_x(self) -> i32 {
        self.normal()[0]
    }
    pub fn get_step_z(self) -> i32 {
        self.normal()[2]
    }
    pub fn get_axis(self) -> Axis {
        match self {
            Self::Down | Self::Up => Axis::Y,
            Self::North | Self::South => Axis::Z,
            Self::West | Self::East => Axis::X,
        }
    }
    pub fn get_opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }
    /// `Direction.fromYRot(yRot)`: `from2DDataValue(Mth.floor(yRot / 90.0 + 0.5) & 3)`.
    pub fn from_y_rot(y_rot: f64) -> Self {
        Self::BY_2D_DATA[((y_rot / 90.0 + 0.5).floor() as i64 & 3) as usize]
    }
    /// `Direction.getNearest(int x, int y, int z, Direction orElse)`.
    pub fn get_nearest(x: i32, y: i32, z: i32, or_else: Self) -> Self {
        let mut result = or_else;
        let mut highest_dot = f32::from_bits(1); // Float.MIN_VALUE
        for direction in Self::VALUES {
            let [nx, ny, nz] = direction.normal();
            let dot = (x * nx + y * ny + z * nz) as f32;
            if dot > highest_dot {
                highest_dot = dot;
                result = direction;
            }
        }
        result
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub fn add(self, o: Vec3) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    pub fn add_xyz(self, x: f64, y: f64, z: f64) -> Self {
        Self::new(self.x + x, self.y + y, self.z + z)
    }
    pub fn subtract(self, x: f64, y: f64, z: f64) -> Self {
        self.add_xyz(-x, -y, -z)
    }
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    /// `Vec3.normalize`: a length below 1.0E-5 gives the zero vector.
    pub fn normalize(self) -> Self {
        let dist = (self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if dist < 1.0e-5 { Self::new(0.0, 0.0, 0.0) } else { Self::new(self.x / dist, self.y / dist, self.z / dist) }
    }
    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InteractionHand {
    MainHand,
    OffHand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractionResult {
    Success,
    Consume,
    Fail,
    Pass,
}

impl InteractionResult {
    pub fn consumes_action(self) -> bool {
        matches!(self, Self::Success | Self::Consume)
    }
}

/// `new BlockHitResult(location, direction, blockPos, inside)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockHitResult {
    pub location: Vec3,
    pub direction: Direction,
    pub block_pos: BlockPos,
    pub inside: bool,
}

/// `HitResult.Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitResultType {
    Miss,
    Block,
}

/// The `HitResult` of a block clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitResult {
    pub kind: HitResultType,
    pub block_pos: BlockPos,
}

impl HitResult {
    pub fn get_type(&self) -> HitResultType {
        self.kind
    }
    pub fn get_block_pos(&self) -> BlockPos {
        self.block_pos
    }
}

/// `SlabType`, as `BlockStateProperties.SLAB_TYPE` serializes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabType {
    Top,
    Bottom,
}

impl SlabType {
    pub fn serialized_name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

/// `Mth.SIN`: 65536 samples of `Math.sin`, as floats.
fn sin_table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| (0..65536).map(|i| (f64::from(i) * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32).collect())
}

pub struct Mth;

impl Mth {
    /// `Mth.sin(double)`: `SIN[(int)((long)(value * 10430.378350470453) & 65535L)]`.
    pub fn sin(value: f64) -> f32 {
        sin_table()[((value * 10430.378350470453) as i64 & 65535) as usize]
    }
    /// `Mth.cos(double)`: `SIN[(int)((long)(value * 10430.378350470453 + 16384.0) & 65535L)]`.
    pub fn cos(value: f64) -> f32 {
        sin_table()[((value * 10430.378350470453 + 16384.0) as i64 & 65535) as usize]
    }
}
