// Pure Quarry logic for the QuarryPlus slice 1 (standalone crate lib, injected
// as `crate::game::quarryplus`). No game access lives here: the dig area, its
// top-down order, the FE cost of a break, the mining tick and the drop plan.
//
// Upstream keeps a quarry's work as an `Area` (frame bounds), a `targetPos`
// iterator and a `PowerEntity` energy buffer. A plain quarry mines one layer
// at a time from the top down, one block per action, and each break costs
// `hardness * 25 FE` (no enchantments) with a 10,000 FE buffer. This slice
// keeps the arithmetic and drops pure; the block entity and the world calls
// live in `support.rs`.

pub type Pos = [i32; 3];

/// Upstream `PowerMap.Default.QUARRY.maxEnergy`: the plain quarry's buffer.
pub const MAX_ENERGY: i32 = 10_000;
/// Upstream `PowerMap.Default.QUARRY.breakBlockBase`, in FE per hardness.
pub const BREAK_BLOCK_BASE: i32 = 25;
/// Ticks one block takes in this slice: the head's travel plus the break.
pub const MINE_TICKS: i32 = 4;
/// The default horizontal radius: a 3 x 3 shaft.
pub const DEFAULT_RADIUS: i32 = 1;
/// The default depth: a bounded shaft for slice 1.
pub const DEFAULT_DEPTH: i32 = 8;
/// The largest playable radius (the harness command clamps to it).
pub const MAX_RADIUS: i32 = 64;
/// The largest playable depth (the harness command clamps to it).
pub const MAX_DEPTH: i32 = 256;
/// How many targets one tick may inspect. A large area full of air or fluid would
/// otherwise be walked in a single tick; the quarry resumes at the cursor next tick.
pub const MAX_EXAMINED_PER_TICK: usize = 64;
/// How far a player without operator permission may be from a quarry to read it.
pub const INSPECT_RANGE: f64 = 8.0;
/// `Commands.LEVEL_ADMINS`: a permission level that bypasses the reach check (and,
/// in vanilla, a dedicated server's spawn protection).
pub const LEVEL_ADMINS: u8 = 2;
/// Vanilla's `server.properties` default for `spawn-protection`.
pub const VANILLA_SPAWN_PROTECTION: i32 = 16;

/// What the game answers about where the quarry may break a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights {
    /// The operator whose exemption applies; a quarry has no owner, so false.
    pub op: bool,
    /// The acting player may build; a machine's own break does not ask a spectator's.
    pub may_build: bool,
    /// The target is inside the level's world border.
    pub inside_border: bool,
    /// A dedicated server process; an integrated server has no spawn protection.
    pub dedicated: bool,
    /// The server's `spawn-protection` radius, 0 when off.
    pub spawn_protection: i32,
    /// The world's shared spawn (Overworld coordinates, as vanilla keeps one).
    pub spawn: Option<Pos>,
    /// The target is in the Overworld, the only dimension spawn protection covers.
    pub in_overworld: bool,
}

/// Whether a target may be broken: the build permission, the world border and a
/// dedicated server's spawn protection.
pub fn may_mine(pos: Pos, rights: &Rights) -> bool {
    rights.may_build && rights.inside_border && !spawn_protected(pos, rights)
}

/// `DedicatedServer.isSpawnProtected(pos, player)`: a non-operator inside a positive
/// `spawn-protection` radius of the Overworld's shared spawn.
pub fn spawn_protected(pos: Pos, rights: &Rights) -> bool {
    if !rights.dedicated || rights.op || rights.spawn_protection <= 0 || !rights.in_overworld {
        return false;
    }
    let Some(spawn) = rights.spawn else {
        return false;
    };
    let radius = rights.spawn_protection.max(1);
    (pos[0] - spawn[0]).abs() <= radius && (pos[2] - spawn[2]).abs() <= radius
}

/// `server.properties`'s `spawn-protection`, or vanilla's default.
pub fn spawn_protection_from(properties: &str) -> i32 {
    properties
        .lines()
        .filter_map(|line| line.trim().split_once('='))
        .find(|(key, _)| key.trim() == "spawn-protection")
        .and_then(|(_, value)| value.trim().parse::<i32>().ok())
        .unwrap_or(VANILLA_SPAWN_PROTECTION)
}

/// Whether a caller may read a quarry's contents: an operator, or a player in the
/// same level within [`INSPECT_RANGE`] of the block.
pub fn may_inspect(op: bool, same_level: bool, distance: f64) -> bool {
    op || (same_level && distance <= INSPECT_RANGE)
}

/// The per-tick target budget: [`Examined::try_one`] is true while fewer than
/// [`MAX_EXAMINED_PER_TICK`] targets have been inspected this tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Examined(usize);

impl Examined {
    /// No target inspected yet.
    pub const fn new() -> Self {
        Self(0)
    }

    /// Count one target and allow it, or refuse once the budget is spent.
    pub fn try_one(&mut self) -> bool {
        if self.0 >= MAX_EXAMINED_PER_TICK {
            return false;
        }
        self.0 += 1;
        true
    }
}

/// The inclusive box of blocks a quarry mines. Upstream's `Area` bounds the
/// frame and the iterator digs its interior; this slice keeps the dig volume
/// itself, so the box is the exact set of targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub min: Pos,
    pub max: Pos,
}

/// An area whose minimum bound is above its maximum on one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaError {
    pub min: Pos,
    pub max: Pos,
}

impl std::fmt::Display for AreaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "area min {:?} is not at or below max {:?}",
            self.min, self.max
        )
    }
}

impl std::error::Error for AreaError {}

impl Area {
    /// A box from `min` to `max`, both included. Fails when any axis is
    /// inverted (upstream's `Area` constructor does the same).
    pub fn new(min: Pos, max: Pos) -> Result<Self, AreaError> {
        if (0..3).all(|axis| min[axis] <= max[axis]) {
            Ok(Self { min, max })
        } else {
            Err(AreaError { min, max })
        }
    }

    /// The slice's default shaft: a `2 * radius + 1` square below `origin`,
    /// `depth` blocks tall, ending one block under the quarry. Radius and
    /// depth are clamped to `0..=MAX_RADIUS` and `1..=MAX_DEPTH` so the box is
    /// valid and its length cannot overflow.
    pub fn default_at(origin: Pos, radius: i32, depth: i32) -> Self {
        let radius = radius.clamp(0, MAX_RADIUS);
        let depth = depth.clamp(1, MAX_DEPTH);
        Self {
            min: [origin[0] - radius, origin[1] - depth, origin[2] - radius],
            max: [origin[0] + radius, origin[1] - 1, origin[2] + radius],
        }
    }

    /// The number of blocks in the box.
    pub fn len(&self) -> usize {
        let span = |axis: usize| (self.max[axis] - self.min[axis] + 1) as usize;
        span(0) * span(1) * span(2)
    }

    /// A valid [`Area`] always holds at least one block; the method exists so
    /// `len` follows the collection convention and handles a hand-made box.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[allow(dead_code, reason = "pure area API; exercised by the runtime tests")]
    pub fn contains(&self, pos: Pos) -> bool {
        (0..3).all(|axis| self.min[axis] <= pos[axis] && pos[axis] <= self.max[axis])
    }

    /// Whether `pos` is inside the box on X and Z, at any height: upstream
    /// `Area.inAreaXZ` (the pump chain's horizontal bound).
    pub fn contains_xz(&self, pos: Pos) -> bool {
        (self.min[0] <= pos[0] && pos[0] <= self.max[0])
            && (self.min[2] <= pos[2] && pos[2] <= self.max[2])
    }

    /// Whether `pos` lies on the box's XZ perimeter: upstream `Area.isEdge`.
    pub fn is_edge(&self, pos: Pos) -> bool {
        let on_x = pos[0] == self.min[0] || pos[0] == self.max[0];
        let on_z = pos[2] == self.min[2] || pos[2] == self.max[2];
        (on_x && on_z)
            || (on_x && (self.min[2]..=self.max[2]).contains(&pos[2]))
            || (on_z && (self.min[0]..=self.max[0]).contains(&pos[0]))
    }

    /// Target `index` in upstream's serpentine dig order
    /// (`Area.QuarryDigPosIterator`): layers from the top down; within a
    /// layer, columns run from one X edge (chosen by the layer's parity)
    /// to the other, each column walking Z in the direction its column
    /// parity dictates. `None` past the end, which is how the mining tick
    /// knows the work is done.
    pub fn target(&self, index: usize) -> Option<Pos> {
        if index >= self.len() {
            return None;
        }
        let dx = (self.max[0] - self.min[0] + 1) as usize;
        let dz = (self.max[2] - self.min[2] + 1) as usize;
        let per_layer = dx * dz;
        let layer = index / per_layer;
        let within = index % per_layer;
        let y = self.max[1] - layer as i32;
        let even_y = y.rem_euclid(2) == 0;
        let x_start = if even_y { self.min[0] } else { self.max[0] };
        let x_step: i32 = if even_y { 1 } else { -1 };
        let col = (within / dz) as i32;
        let row = (within % dz) as i32;
        let x = x_start + col * x_step;
        let up = (x.rem_euclid(2) == 0) ^ even_y;
        let z = if up {
            self.min[2] + row
        } else {
            self.max[2] - row
        };
        Some([x, y, z])
    }
}

/// Upstream's `markerPlusRange` config default: how far along an axis a
/// marker's link search looks for the next marker.
pub const MARKER_RANGE: i32 = 256;
/// Upstream `Area.assumeY`: a frame shorter than this in Y is extended to it.
pub const FRAME_MIN_Y_DISTANCE: i32 = 4;

/// The dig area inside a marker frame: upstream `Link.area()` (the min/max
/// over the linked marker positions) shrunk by one on X and Z (the dig
/// iterator's interior), with `assumeY` applied to the frame height. A frame
/// narrower than two blocks on X or Z has no interior and yields `None`, as
/// upstream's dig iterator is empty there. Fewer than three distinct corners
/// cannot bound a frame.
///
/// Deviation, recorded with the slice: upstream digs down to the `DigMinY`
/// floor; this port's dig volume is bounded by the frame, the same bounded
/// choice slice 1 makes with its shaft depth, so the dig bottom is the
/// frame's lowest marker layer.
pub fn marker_bounds(corners: &[Pos]) -> Option<Area> {
    let mut distinct: Vec<Pos> = Vec::new();
    for corner in corners {
        if !distinct.contains(corner) {
            distinct.push(*corner);
        }
    }
    if distinct.len() < 3 {
        return None;
    }
    let mut min = distinct[0];
    let mut max = distinct[0];
    for corner in &distinct {
        for axis in 0..3 {
            min[axis] = min[axis].min(corner[axis]);
            max[axis] = max[axis].max(corner[axis]);
        }
    }
    dig_interior(min, max)
}

/// The dig volume inside a frame box `min..=max`: upstream's strict interior
/// (`min+1..=max-1` on X and Z) with `assumeY` extending a frame shorter than
/// four blocks to that height. `None` when either horizontal span leaves no
/// interior, as upstream's dig iterator is empty there.
pub fn dig_interior(min: Pos, max: Pos) -> Option<Area> {
    if i64::from(max[0]) - i64::from(min[0]) < 2 || i64::from(max[2]) - i64::from(min[2]) < 2 {
        return None;
    }
    let frame_top = if max[1] - min[1] < FRAME_MIN_Y_DISTANCE {
        min[1] + FRAME_MIN_Y_DISTANCE
    } else {
        max[1]
    };
    Area::new(
        [min[0] + 1, min[1], min[2] + 1],
        [max[0] - 1, frame_top - 1, max[2] - 1],
    )
    .ok()
}

/// Upstream `flexibleMarkerRange` config default (`QuarryConfigLoader.java:118`,
/// minimum 16): how far from the flexible marker its movable bounds may extend.
pub const FLEXIBLE_RANGE: i32 = 256;

/// One of the flexible marker's five movable sides, upstream
/// `FlexibleMarkerEntity.Movable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movable {
    Up,
    Left,
    Forward,
    Right,
    Down,
}

impl Movable {
    /// The movable a command or GUI button names.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "up" => Some(Self::Up),
            "left" => Some(Self::Left),
            "forward" => Some(Self::Forward),
            "right" => Some(Self::Right),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    /// The name this movable is stored and typed as.
    #[allow(dead_code, reason = "pure API; exercised by the runtime tests")]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Left => "left",
            Self::Forward => "forward",
            Self::Right => "right",
            Self::Down => "down",
        }
    }

    /// The direction this movable acts along for a marker whose plate faces
    /// `direction` (upstream `Movable.getActualFacing`): up and down are
    /// fixed, left and right turn with the plate, forward follows it.
    pub const fn facing(self, direction: Facing) -> Facing {
        match self {
            Self::Up => Facing::Up,
            Self::Left => direction.left(),
            Self::Forward => direction,
            Self::Right => direction.right(),
            Self::Down => Facing::Down,
        }
    }
}

/// The flexible marker's saved bounds: the box it links and the plate
/// direction that orients its movable sides (upstream `FlexibleMarkerEntity`'s
/// `min`/`max`/`direction`). Unlike the normal marker's link, whose area is the
/// min/max over marker positions with a fixed `UP` direction
/// (`NormalMarkerEntity.Link.area`), this one is the marker's own box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlexibleBounds {
    pub min: Pos,
    pub max: Pos,
    pub direction: Facing,
}

impl FlexibleBounds {
    /// Upstream `FlexibleMarkerEntity.init()`: the marker's own cell extended
    /// five blocks left, five right and ten forward of the plate direction.
    pub fn init(origin: Pos, direction: Facing) -> Self {
        let mut bounds = Self {
            min: origin,
            max: origin,
            direction,
        };
        for (movable, amount) in [
            (Movable::Left, 5),
            (Movable::Right, 5),
            (Movable::Forward, 10),
        ] {
            bounds.move_by(origin, movable, amount, FLEXIBLE_RANGE, i32::MIN, i32::MAX);
        }
        bounds
    }

    /// Upstream `FlexibleMarkerEntity.move()`: the movable's actual facing
    /// decides which bound moves and which way; the distance from the marker
    /// clamps to `0..=range`, and Y to the level's build height
    /// `min_y..=max_y - 1` (upstream reads `getMinBuildHeight`/
    /// `getMaxBuildHeight`). Arithmetic saturates where Java would wrap.
    pub fn move_by(
        &mut self,
        origin: Pos,
        movable: Movable,
        amount: i32,
        range: i32,
        min_y: i32,
        max_y: i32,
    ) {
        let facing = movable.facing(self.direction);
        let axis = facing.axis();
        if facing.positive() {
            self.max = relative(self.max, facing, amount);
            let distance = self.max[axis].saturating_sub(origin[axis]);
            if distance > range {
                self.max = limited(self.max, origin, facing, range);
            } else if distance < 0 {
                self.max = limited(self.max, origin, facing, 0);
            }
            if facing == Facing::Up && self.max[1] >= max_y {
                self.max[1] = max_y.saturating_sub(1);
            }
        } else {
            self.min = relative(self.min, facing, amount);
            let distance = origin[axis].saturating_sub(self.min[axis]);
            if distance > range {
                self.min = limited(self.min, origin, facing, range);
            } else if distance < 0 {
                self.min = limited(self.min, origin, facing, 0);
            }
            if facing == Facing::Down && self.min[1] < min_y {
                self.min[1] = min_y;
            }
        }
    }

    /// The frame box the marker links (upstream `FlexibleMarkerLink.area()`
    /// before the quarry's `Area.assumeY`).
    #[allow(dead_code, reason = "pure API; exercised by the runtime tests")]
    pub fn area(&self) -> Option<Area> {
        Area::new(self.min, self.max).ok()
    }
}

/// `pos` moved `amount` along `facing`.
fn relative(mut pos: Pos, facing: Facing, amount: i32) -> Pos {
    let offset = facing.offset();
    for (axis, step) in offset.iter().enumerate() {
        if *step != 0 {
            pos[axis] = pos[axis].saturating_add(step.saturating_mul(amount));
        }
    }
    pos
}

/// Upstream `FlexibleMarkerEntity.getLimited`: `from`'s coordinate on the
/// facing axis set exactly `limit` away from it in the facing direction, the
/// other axes kept from `to`.
fn limited(to: Pos, from: Pos, facing: Facing, limit: i32) -> Pos {
    let axis = facing.axis();
    let mut out = to;
    out[axis] = from[axis];
    relative(out, facing, limit)
}

/// Blocks along one axis of a chunk: the chunk marker's size unit (upstream
/// `ChunkMarkerScreen.CHUNK`).
pub const CHUNK_SIZE: i32 = 16;

/// The largest span the chunk marker accepts. Upstream has no limit (the
/// screen's buttons just add 16); the port clamps a hand-typed command so the
/// dig volume arithmetic cannot overflow.
pub const MAX_CHUNK_SIZE: i32 = 4096;

/// One horizontal direction of a chunk marker's box: upstream
/// `Direction.AxisDirection`, the sign its `getStep` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisDir {
    Positive,
    Negative,
}

impl AxisDir {
    /// Vanilla's `AxisDirection.getStep`: +1 towards positive coordinates.
    pub const fn step(self) -> i32 {
        match self {
            Self::Positive => 1,
            Self::Negative => -1,
        }
    }

    /// The name the block entity saves it under (upstream `name()`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Positive => "POSITIVE",
            Self::Negative => "NEGATIVE",
        }
    }

    /// The direction a saved (or typed) name denotes.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "POSITIVE" => Some(Self::Positive),
            "NEGATIVE" => Some(Self::Negative),
            _ => None,
        }
    }
}

/// The chunk marker's saved box (upstream `ChunkMarkerEntity`: `xDirection`,
/// `zDirection`, `size`, `minY`, `maxY`): one axis direction per horizontal
/// axis, a span, and a Y range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkBounds {
    pub x: AxisDir,
    pub z: AxisDir,
    pub size: i32,
    pub min_y: i32,
    pub max_y: i32,
}

impl Default for ChunkBounds {
    /// Upstream's field defaults: positive directions, size 16, Y zero until a
    /// placement initialises it.
    fn default() -> Self {
        Self {
            x: AxisDir::Positive,
            z: AxisDir::Positive,
            size: CHUNK_SIZE,
            min_y: 0,
            max_y: 0,
        }
    }
}

impl ChunkBounds {
    /// Upstream `ChunkMarkerEntity.init` + `changeSize(size)`: the marker's
    /// own cell, one chunk each way (size 16) and Y on the marker.
    pub fn init(origin: Pos, x: AxisDir, z: AxisDir) -> Self {
        Self {
            x,
            z,
            min_y: origin[1],
            max_y: origin[1],
            ..Self::default()
        }
    }

    /// Upstream `changeSize(size, minY, maxY)`, the screen's six buttons: the
    /// span clamps to the port's limit and the Y pair is ordered and clamped
    /// to the level's build height.
    pub fn set(&mut self, size: i32, min_y: i32, max_y: i32, floor: i32, top: i32) {
        self.size = size.clamp(0, MAX_CHUNK_SIZE);
        let (low, high) = (min_y.min(max_y), min_y.max(max_y));
        self.min_y = low.clamp(floor, top);
        self.max_y = high.clamp(floor, top);
        if self.min_y > self.max_y {
            std::mem::swap(&mut self.min_y, &mut self.max_y);
        }
    }

    /// The box the marker links (upstream `ChunkMarkerEntity.Link.area`):
    /// from the marker cell to `size + 1` blocks along each stored direction,
    /// Y from `min_y` to `max_y`.
    pub fn link_box(&self, origin: Pos) -> (Pos, Pos) {
        let span = self.size.saturating_add(1);
        let far_x = origin[0].saturating_add(self.x.step().saturating_mul(span));
        let far_z = origin[2].saturating_add(self.z.step().saturating_mul(span));
        let min = [
            origin[0].min(far_x),
            self.min_y.min(self.max_y),
            origin[2].min(far_z),
        ];
        let max = [
            origin[0].max(far_x),
            self.min_y.max(self.max_y),
            origin[2].max(far_z),
        ];
        (min, max)
    }

    /// The whole chunks the box covers: what the marker claims, floor divided
    /// so a negative coordinate never rounds towards zero.
    pub fn chunks(&self, origin: Pos) -> ChunkRect {
        let (min, max) = self.link_box(origin);
        ChunkRect {
            min: [chunk_coord(min[0]), chunk_coord(min[2])],
            max: [chunk_coord(max[0]), chunk_coord(max[2])],
        }
    }
}

/// The chunk a block coordinate is in (vanilla `ChunkPos`): floor division.
pub fn chunk_coord(block: i32) -> i32 {
    block.div_euclid(CHUNK_SIZE)
}

/// A rectangle of chunks, both corners included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkRect {
    pub min: [i32; 2],
    pub max: [i32; 2],
}

impl ChunkRect {
    /// The number of chunks in the rectangle.
    #[allow(dead_code, reason = "pure API; exercised by the runtime tests")]
    pub fn len(&self) -> usize {
        let span = |axis: usize| {
            self.max[axis]
                .saturating_sub(self.min[axis])
                .saturating_add(1)
                .max(0) as usize
        };
        span(0) * span(1)
    }

    /// Whether the rectangle holds no chunk: false for every rectangle the
    /// marker derives, true only for a hand-made inverted one.
    #[allow(dead_code, reason = "pure API; exercised by the runtime tests")]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `[x0..x1] x [z0..z1]`, the command's readout.
    pub fn display(&self) -> String {
        format!(
            "[{}..{}] x [{}..{}]",
            self.min[0], self.max[0], self.min[1], self.max[1]
        )
    }
}

/// The chunk marker's two axis directions from a placer's head yaw (upstream
/// `ChunkMarkerBlock.setPlacedBy`: angle = inRange(headYaw, 0, 360), z
/// positive under 90 or from 270, x positive past 180).
pub fn chunk_directions(yaw: f32) -> (AxisDir, AxisDir) {
    let angle = yaw.rem_euclid(360.0);
    let z = if angle < 90.0 || angle >= 270.0 {
        AxisDir::Positive
    } else {
        AxisDir::Negative
    };
    let x = if angle > 180.0 {
        AxisDir::Positive
    } else {
        AxisDir::Negative
    };
    (x, z)
}

/// The plate direction a flexible marker takes from a placer's head yaw:
/// upstream `FlexibleMarkerBlock.setPlacedBy` stores `Direction.fromYRot(yaw)`
/// itself (the quarry stores its opposite). A placer without a direction
/// (yaw 0) reads south, as the dispenser case does upstream.
pub fn marker_direction(yaw: f32) -> Facing {
    // `Direction.fromYRot` is [south, west, north, east][floor(yaw/90 + 0.5) & 3].
    let index = (yaw / 90.0 + 0.5).floor() as i64 & 3;
    match index {
        0 => Facing::South,
        1 => Facing::West,
        2 => Facing::North,
        _ => Facing::East,
    }
}

/// Upstream `PowerMap.Default.QUARRY.makeFrame`: FE per frame block placed.
pub const FRAME_COST_PER_BLOCK: i32 = 15;

/// The frame bounds a bounded dig area came from: the dig box expanded by
/// one on X and Z and by one at the top (the dig top is the frame top minus
/// one, from [`marker_bounds`]' assumeY). Marker digs use this; placement
/// digs carry their own frame bounds from [`placement_bounds`] because the
/// dig extends below the frame to the floor.
pub fn frame_bounds_of(dig: &Area) -> Area {
    Area {
        min: [dig.min[0] - 1, dig.min[1], dig.min[2] - 1],
        max: [dig.max[0] + 1, dig.max[1] + 1, dig.max[2] + 1],
    }
}

/// The frame perimeter cells for a frame box: the bottom and top layers are
/// full rectangle perimeters; layers between them carry only the four
/// corners — upstream `Area.quarryFramePosIterator`'s set.
pub fn frame_cells(frame: &Area) -> Vec<Pos> {
    let min = frame.min;
    let max = frame.max;
    let mut cells = Vec::new();
    for y in min[1]..=max[1] {
        if y == min[1] || y == max[1] {
            for x in min[0]..=max[0] {
                cells.push([x, y, min[2]]);
            }
            for z in (min[2] + 1)..=max[2] {
                cells.push([max[0], y, z]);
            }
            for x in (min[0]..max[0]).rev() {
                cells.push([x, y, max[2]]);
            }
            for z in ((min[2] + 1)..max[2]).rev() {
                cells.push([min[0], y, z]);
            }
        } else {
            cells.push([min[0], y, min[2]]);
            cells.push([max[0], y, min[2]]);
            cells.push([max[0], y, max[2]]);
            cells.push([min[0], y, max[2]]);
        }
    }
    cells
}

/// The frame cells still to place: everything except the quarry's own cell
/// and cells already holding frame.
pub fn frame_place_list(cells: &[Pos], quarry: Pos, existing: &[Pos]) -> Vec<Pos> {
    cells
        .iter()
        .copied()
        .filter(|cell| *cell != quarry && !existing.contains(cell))
        .collect()
}

/// The FE a frame build charges: `15` per pending cell, all-or-nothing —
/// `None` (build nothing this tick) when the buffer cannot pay in full.
pub fn frame_charge(energy: i32, pending: &[Pos]) -> Option<i32> {
    let cost = FRAME_COST_PER_BLOCK.checked_mul(pending.len() as i32)?;
    (energy >= cost).then_some(cost)
}

/// A block facing, as the serialized block state names it. Only the four
/// horizontal facings can adopt a marker link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Facing {
    /// The facing a serialized state name (`facing=north`) denotes.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "east" => Some(Self::East),
            "west" => Some(Self::West),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    /// The serialized property value this facing is stored as
    /// (`facing=north`), the inverse of [`Facing::from_name`].
    pub const fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    /// The unit offset to the neighbour this facing names, as the game's
    /// `Direction.normal()`: north is -Z, south +Z, west -X, east +X, down -Y,
    /// up +Y.
    pub const fn offset(self) -> Pos {
        match self {
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::East => [1, 0, 0],
            Self::West => [-1, 0, 0],
            Self::Up => [0, 1, 0],
            Self::Down => [0, -1, 0],
        }
    }

    /// The axis this facing runs along: 0 X, 1 Y, 2 Z.
    pub const fn axis(self) -> usize {
        match self {
            Self::East | Self::West => 0,
            Self::Up | Self::Down => 1,
            Self::North | Self::South => 2,
        }
    }

    /// Whether this facing points towards increasing coordinates (vanilla's
    /// `AxisDirection.POSITIVE`).
    pub const fn positive(self) -> bool {
        matches!(self, Self::East | Self::South | Self::Up)
    }

    /// A quarter turn to the left, vanilla's `Direction.getCounterClockWise`:
    /// north to west to south to east; the vertical facings do not turn.
    pub const fn left(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
            Self::Up => Self::Up,
            Self::Down => Self::Down,
        }
    }

    /// A quarter turn to the right, vanilla's `Direction.getClockWise`.
    pub const fn right(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
            Self::Up => Self::Up,
            Self::Down => Self::Down,
        }
    }

    /// The neighbour offsets upstream checks at placement, in upstream's
    /// order: opposite, counter-clockwise, clockwise
    /// (`QuarryBlock.setPlacedBy`). `None` for the vertical facings.
    pub const fn adoption_offsets(self) -> Option<[Pos; 3]> {
        Some(match self {
            Self::North => [[0, 0, 1], [-1, 0, 0], [1, 0, 0]],
            Self::South => [[0, 0, -1], [1, 0, 0], [-1, 0, 0]],
            Self::East => [[-1, 0, 0], [0, 0, 1], [0, 0, -1]],
            Self::West => [[1, 0, 0], [0, 0, -1], [0, 0, 1]],
            Self::Up | Self::Down => return None,
        })
    }
}

/// The facing a block takes when a placer places it: upstream
/// `QuarryBlock.getStateForPlacement` sets `facing` to the placer's horizontal
/// direction (`Direction.fromYRot(yaw)`) reversed, so the quarry faces the
/// player; a placer without a direction (a dispenser's context, yaw 0) reads
/// north. Horizontal only: no yaw yields a vertical facing.
pub fn placement_facing(yaw: f32) -> Facing {
    // `Direction.fromYRot` is [south, west, north, east][floor(yaw/90 + 0.5) & 3];
    // the quarry takes its opposite.
    let index = (yaw / 90.0 + 0.5).floor() as i64 & 3;
    match index {
        0 => Facing::North,
        1 => Facing::East,
        2 => Facing::South,
        _ => Facing::West,
    }
}

/// Whether any linked marker sits in one of `quarry`'s adoption cells for
/// `facing`: upstream adopts only from the facing's opposite and side
/// neighbours, never from the cell the quarry faces.
pub fn adoptable_link(quarry: Pos, facing: Facing, link: &[Pos]) -> bool {
    let Some(offsets) = facing.adoption_offsets() else {
        return false;
    };
    offsets
        .iter()
        .any(|o| link.contains(&[quarry[0] + o[0], quarry[1] + o[1], quarry[2] + o[2]]))
}

/// The placement-derived default bounds for a quarry at `pos` facing
/// `facing`: upstream's static area (`QuarryBlock.setPlacedBy` else-branch:
/// base behind the quarry, corners ±5 across and +10 behind, up 4), as
/// `(dig, frame)`. The frame is 11×5×11; the dig interior is its 9×9
/// column from one layer below the frame (`frame.min.y - 1`, upstream's
/// `digFromY` at the default `digFromMaxY=false`) down to `floor_y`
/// (upstream's `DigMinY`: the level's lowest buildable Y + 1, read by the
/// glue from `level.dimension_type().min_y`). A floor above the first dig
/// layer leaves nothing to dig and yields `None`, as do vertical facings.
pub fn placement_bounds(quarry: Pos, facing: Facing, floor_y: i32) -> Option<(Area, Area)> {
    let [opposite, counter_clockwise, clockwise] = facing.adoption_offsets()?;
    let base = [
        quarry[0] + opposite[0],
        quarry[1] + opposite[1],
        quarry[2] + opposite[2],
    ];
    let corner1 = [
        base[0] + clockwise[0] * 5,
        base[1] + 4,
        base[2] + clockwise[2] * 5,
    ];
    let corner2 = [
        base[0] + counter_clockwise[0] * 5 + opposite[0] * 10,
        base[1],
        base[2] + counter_clockwise[2] * 5 + opposite[2] * 10,
    ];
    let frame_min = [
        corner1[0].min(corner2[0]),
        corner1[1].min(corner2[1]),
        corner1[2].min(corner2[2]),
    ];
    let frame_max = [
        corner1[0].max(corner2[0]),
        corner1[1].max(corner2[1]),
        corner1[2].max(corner2[2]),
    ];
    let frame = Area::new(frame_min, frame_max).ok()?;
    let dig_top = frame_min[1] - 1;
    if floor_y > dig_top {
        return None;
    }
    let dig = Area::new(
        [frame_min[0] + 1, floor_y, frame_min[2] + 1],
        [frame_max[0] - 1, dig_top, frame_max[2] - 1],
    )
    .ok()?;
    Some((dig, frame))
}

/// The enchantment levels a quarry breaks with (upstream: the
/// `enchantments` component on the quarry block entity; here: four ints in
/// its saved compound, set by `/quarryplus enchant`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Enchantments {
    pub efficiency: i32,
    pub unbreaking: i32,
    pub fortune: i32,
    pub silk_touch: bool,
}

/// Upstream `PowerMap.Default.QUARRY.breakEfficiencyCoefficient`.
pub const EFFICIENCY_COEFF: f64 = 1.379729661461215;
/// Upstream `PowerMap.Default.QUARRY.breakFortuneCoefficient`.
pub const FORTUNE_COEFF: f64 = 1.5874010519681996;
/// Upstream `PowerMap.Default.QUARRY.breakSilktouchCoefficient`.
pub const SILK_COEFF: f64 = 4.0;

/// The FE a break costs with enchantments: upstream `getBreakEnergy`
/// (`hardness * effCoeff^efficiency / (1 + unbreaking)` times
/// `25 * fortuneCoeff^fortune * silkCoeff^silk`), truncated to whole FE.
/// Levels clamp at zero; the result saturates at `i32::MAX`. `None` for an
/// unbreakable block (negative or infinite hardness); zero hardness and
/// NaN cost nothing, as upstream returns 0 for them.
pub fn break_cost_enchanted(hardness: f32, ench: &Enchantments) -> Option<i32> {
    break_cost_with(BREAK_BLOCK_BASE, hardness, ench)
}

/// [`break_cost_enchanted`] for a machine with its own `PowerMap` break base
/// (the advanced quarry's is 30 FE, the quarry's 25).
fn break_cost_with(base: i32, hardness: f32, ench: &Enchantments) -> Option<i32> {
    if hardness.is_nan() || hardness == 0.0 {
        return Some(0);
    }
    if hardness < 0.0 || hardness.is_infinite() {
        return None;
    }
    let base = f64::from(base)
        * FORTUNE_COEFF.powi(ench.fortune.max(0))
        * if ench.silk_touch { SILK_COEFF } else { 1.0 };
    let coefficient = f64::from(hardness) * EFFICIENCY_COEFF.powi(ench.efficiency.max(0))
        / f64::from(1 + ench.unbreaking.max(0));
    let cost = coefficient * base;
    if cost >= f64::from(i32::MAX) {
        Some(i32::MAX)
    } else {
        Some(cost as i32)
    }
}

/// The energy capacity at an efficiency level: upstream
/// `updateMaxEnergyWithEnchantment` multiplies the plain buffer by
/// `1 + efficiency`.
pub fn capacity_for(efficiency: i32) -> i32 {
    MAX_ENERGY.saturating_mul(efficiency.max(0).saturating_add(1))
}

/// The energy a restored quarry resumes with: the carried amount clamped to
/// the buffer its enchantment levels allow, and never negative. Upstream's
/// capacity is `maxEnergy * (1 + efficiency)`
/// (`QuarryEntity.updateMaxEnergyWithEnchantment`), and a carried save cannot
/// put the machine outside the range a running one keeps.
pub fn restored_energy(carried: i32, efficiency: i32) -> i32 {
    carried.clamp(0, capacity_for(efficiency))
}

/// Upstream `PowerMap.Default.QUARRY.breakBlockFluid`: FE per fluid block the
/// pump removes (or dams at a frame edge).
pub const PUMP_FLUID_COST: i32 = 125;
/// The most fluid cells one pump action drains. Upstream drains the whole
/// connected chain in one action; this cap keeps one tick's work bounded and
/// the rest drains on the next action.
pub const MAX_PUMP_CHAIN: usize = 1024;

/// The fluid cells a pump action would drain and the frame cells it would dam.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PumpPlan {
    pub chain: Vec<Pos>,
    pub edges: Vec<Pos>,
}

impl PumpPlan {
    /// Build a plan from the chain a pump action drains and the fluid frame
    /// edges found around it: each edge outside the chain, once.
    ///
    /// Upstream drains the chain cell by cell and checks that cell's edges
    /// right after, charging an edge only while it still carries fluid
    /// (`QuarryEntity.removeFluid`). Its `Area.getChainBlocks` returns a
    /// `HashSet`, so an edge that is itself a chain cell is charged once or
    /// twice depending on hash order; the port adopts the deterministic
    /// meaning instead - the chain drains first, so an edge it drains is
    /// never charged or written again. This assumes a chain cell's removal
    /// clears its fluid state, which holds for every `removeFluidAt` branch
    /// at this pin (a replacement to air, or a bucket pickup that
    /// un-waterlogs the block).
    pub fn new(chain: Vec<Pos>, edge_candidates: Vec<Pos>) -> Self {
        let drained: std::collections::HashSet<Pos> = chain.iter().copied().collect();
        let mut seen: std::collections::HashSet<Pos> = std::collections::HashSet::new();
        let mut edges: Vec<Pos> = Vec::new();
        for edge in edge_candidates {
            if !drained.contains(&edge) && seen.insert(edge) {
                edges.push(edge);
            }
        }
        Self { chain, edges }
    }

    /// The FE the action costs: [`PUMP_FLUID_COST`] per drained or dammed
    /// cell, or `None` when the count cannot be a cost. `edges` is the
    /// normalised edge set from [`PumpPlan::new`], so a chain cell is never
    /// counted twice.
    pub fn cost(&self) -> Option<i32> {
        let cells = self.chain.len().checked_add(self.edges.len())?;
        i32::try_from(cells).ok()?.checked_mul(PUMP_FLUID_COST)
    }
}

/// The connected fluid cells from `start`, as upstream `Area.getChainBlocks`:
/// a breadth-first search through fluid cells in the four horizontal
/// directions and up (never down), bounded to `frame`'s XZ and to `max_y`
/// (the level's build top), and capped at [`MAX_PUMP_CHAIN`] cells.
pub fn pump_chain(
    frame: &Area,
    start: Pos,
    max_y: i32,
    is_fluid: impl Fn(Pos) -> bool,
) -> Vec<Pos> {
    const DIRECTIONS: [Pos; 5] = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0], [0, 1, 0]];
    let mut counted: Vec<Pos> = Vec::new();
    let mut checked: std::collections::HashSet<Pos> = std::collections::HashSet::new();
    let mut search = vec![start];
    while !search.is_empty() && counted.len() < MAX_PUMP_CHAIN {
        let mut next = Vec::new();
        for pos in search {
            if !checked.insert(pos) {
                continue;
            }
            if !is_fluid(pos) {
                continue;
            }
            counted.push(pos);
            if counted.len() >= MAX_PUMP_CHAIN {
                break;
            }
            for offset in DIRECTIONS {
                let neighbour = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
                if frame.contains_xz(neighbour)
                    && neighbour[1] <= max_y
                    && !checked.contains(&neighbour)
                {
                    next.push(neighbour);
                }
            }
        }
        search = next;
    }
    counted
}

/// The frame cells around `pos` that upstream `Area.getEdgeForPos` returns:
/// the eight horizontal neighbours of a dig-border cell that lie on
/// `frame`'s XZ perimeter. `frame` is the frame box (the dig box grown by one).
pub fn pump_edges(frame: &Area, pos: Pos) -> Vec<Pos> {
    let on_x = pos[0] == frame.min[0] + 1 || pos[0] == frame.max[0] - 1;
    let on_z = pos[2] == frame.min[2] + 1 || pos[2] == frame.max[2] - 1;
    if !on_x && !on_z {
        return Vec::new();
    }
    [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
        [1, 0, 1],
        [-1, 0, 1],
        [-1, 0, -1],
        [1, 0, -1],
    ]
    .iter()
    .map(|offset| [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]])
    .filter(|neighbour| frame.is_edge(*neighbour))
    .collect()
}

/// The value of one property in a serialized block state
/// (`minecraft:oak_slab[waterlogged=true,type=bottom]`), or `None` when the
/// state carries no such property. The name is matched exactly, so `facing`
/// never matches `horizontal_facing`.
pub fn state_property<'a>(state: &'a str, name: &str) -> Option<&'a str> {
    let properties = state.split_once('[')?.1.strip_suffix(']')?;
    properties.split(',').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then_some(value)
    })
}

/// The block id of a serialized block state
/// (`minecraft:oak_slab[type=bottom]` -> `minecraft:oak_slab`).
pub fn state_block_name(state: &str) -> &str {
    state.split_once('[').map_or(state, |(name, _)| name)
}

/// What the pump does to one fluid-bearing cell (upstream `removeFluidAt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluidRemoval {
    /// A liquid block: store one bucket of its source fluid, then write the
    /// replacement state (air in the chain, the damming frame at an edge).
    Liquid,
    /// A `BucketPickup` block (a waterlogged one): pick the fluid up with a
    /// bucket; the block stays, un-waterlogged, and no replacement is written.
    Bucket,
    /// Any other fluid-bearing block: write the replacement state.
    Other,
}

/// Classify a fluid-bearing cell from what the port can read of it: a state
/// carrying a `waterlogged` property is a `BucketPickup` (upstream branches on
/// the block class, and a `SimpleWaterloggedBlock` stays one when dry - its
/// pickup then answers nothing and writes nothing), a source fluid elsewhere is
/// a liquid, and anything else only takes the replacement state.
pub fn fluid_removal(state: &str, source: bool) -> FluidRemoval {
    if state_property(state, "waterlogged").is_some() {
        FluidRemoval::Bucket
    } else if source {
        FluidRemoval::Liquid
    } else {
        FluidRemoval::Other
    }
}

/// A mod fluid tank's saved contents: one fluid and its amount in millibuckets
/// (the engine's `fluids` list entry).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tank {
    pub fluid: Option<String>,
    pub amount: i32,
}

/// Fill `tank` with `amount` of `fluid` up to `capacity`, answering the
/// millibuckets accepted. A tank holds one fluid at a time, so another fluid
/// is refused.
pub fn fill_tank(tank: &mut Tank, fluid: &str, amount: i32, capacity: i32) -> i32 {
    if amount <= 0 || capacity <= 0 {
        return 0;
    }
    if let Some(held) = &tank.fluid
        && held != fluid
    {
        return 0;
    }
    let accepted = amount.min((capacity - tank.amount).max(0));
    if accepted > 0 {
        tank.fluid = Some(fluid.to_owned());
        tank.amount += accepted;
    }
    accepted
}

/// Take up to `amount` millibuckets out of `tank`, answering what left. A tank
/// never gives more than it holds, and an emptied tank forgets its fluid so
/// another one can fill it.
pub fn drain_tank(tank: &mut Tank, amount: i32) -> i32 {
    let taken = amount.clamp(0, tank.amount.max(0));
    tank.amount -= taken;
    if tank.amount == 0 {
        tank.fluid = None;
    }
    taken
}

/// The readout of a tank's contents: its amount and fluid, or `empty`.
pub fn tank_summary(tank: &Tank) -> String {
    match (&tank.fluid, tank.amount) {
        (Some(fluid), amount) if amount > 0 => format!("{amount} mB {fluid}"),
        _ => "empty".to_owned(),
    }
}

// ---- the storage push-out (upstream `MachineStorage.passItems`) ----

/// Upstream `MachineStorage.MAX_TRANSFER`: the most successful pushes one
/// tick intends to make. Upstream's check is `if (count++ > MAX_TRANSFER)`,
/// which applies a sixth transfer before it breaks; the port applies the
/// constant's stated cap of four (the off-by-one is recorded in notes.md).
pub const MAX_TRANSFER: usize = 4;

/// The neighbours upstream tries, in its order
/// (`MachineStorage.passItems`: `{SOUTH, WEST, NORTH, EAST, DOWN, UP}`).
pub const PUSH_FACES: [Facing; 6] = [
    Facing::South,
    Facing::West,
    Facing::North,
    Facing::East,
    Facing::Down,
    Facing::Up,
];

/// One tick's push budget: every successful transfer spends one, and the
/// fourth spends the budget (upstream's `count` against `MAX_TRANSFER`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Transfers {
    done: usize,
}

impl Transfers {
    /// A fresh budget.
    pub const fn new() -> Self {
        Self { done: 0 }
    }

    /// Records one successful push (the caller checks [`Transfers::open`]).
    pub fn record(&mut self) {
        self.done += 1;
    }

    /// The pushes recorded so far.
    pub const fn done(&self) -> usize {
        self.done
    }

    /// Whether the budget still has room for another push.
    pub const fn open(&self) -> bool {
        self.done < MAX_TRANSFER
    }
}

/// Upstream `MachineStorage.cantBeStorage`, for the blocks it names by id:
/// the quarry's frame and the creative generator are never push targets.
/// Air is skipped by the caller's `isAir`; an unreadable neighbour is
/// skipped too.
pub fn push_skips(block: Option<&str>, frame: &str, generator: &str) -> bool {
    block.is_none_or(|id| id == frame || id == generator)
}

/// The saved progress of one quarry: its FE buffer, its position in the dig
/// order, the ticks spent on the current block, and the counters the readout
/// prints. The area itself is kept by the caller (it is a placement fact).
/// A machine placed in the world starts with no FE and at the first target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mining {
    pub energy: i32,
    pub progress: i32,
    pub cursor: usize,
    pub mined: u32,
    pub skipped: u32,
    /// Fluid cells the pump has drained (0 while no pump module is installed).
    pub pumped: u32,
    pub finished: bool,
    /// Left upstream's `WAITING` state (the buffer passed 0.5 % of the
    /// capacity at least once): the block's `working` property mirrors
    /// `started && !finished`, as `QuarryState.isWorking` does.
    pub started: bool,
}

/// What one mining tick did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    /// The progress advanced; nothing was broken.
    Working,
    /// The block at `pos` should be destroyed and its drops stored.
    Broke { pos: Pos, cost: i32 },
    /// The target cannot be broken (air, a fluid, unbreakable): skip it.
    Skipped,
    /// The buffer is below the break cost; wait without losing progress.
    NoEnergy,
    /// Every target has been visited.
    Done,
}

/// Upstream `QuarryEntity.waiting()`'s start threshold: the buffer must exceed
/// `getMaxEnergy() / 200` (0.5 % of the capacity) before `WAITING` ends.
pub fn start_threshold(capacity: i32) -> i32 {
    capacity.max(0) / 200
}

/// Whether the quarry's block state should read `working`: upstream
/// `QuarryState.isWorking` - the machine has left `WAITING` and the area is not
/// finished. An active dig keeps working while it waits for FE, because
/// `serverTick` returns before changing the state when `hasEnoughEnergy` is
/// false; `FINISHED` (and the placement `WAITING`) are the non-working states.
pub fn working_state(machine: &Mining) -> bool {
    machine.started && !machine.finished
}

/// Leave upstream's `WAITING` state once the buffer passes [`start_threshold`]
/// (`QuarryEntity.waiting`); the flag is kept for the rest of the dig and
/// saved with it.
pub fn mark_started(machine: &mut Mining, capacity: i32) {
    if !machine.finished && machine.energy > start_threshold(capacity) {
        machine.started = true;
    }
}

/// One tick: advance a target by one tick of progress, spend the FE and
/// report the block to break. `cost` is the target's [`break_cost`], or
/// `None` when the caller wants it skipped.
pub fn tick(machine: &mut Mining, area: &Area, cost: Option<i32>) -> Tick {
    if machine.finished {
        return Tick::Done;
    }
    let Some(pos) = area.target(machine.cursor) else {
        machine.finished = true;
        return Tick::Done;
    };
    let Some(cost) = cost else {
        machine.cursor += 1;
        machine.progress = 0;
        machine.skipped += 1;
        if machine.cursor >= area.len() {
            machine.finished = true;
        }
        return Tick::Skipped;
    };
    if machine.progress + 1 < MINE_TICKS {
        machine.progress += 1;
        return Tick::Working;
    }
    if machine.energy < cost {
        return Tick::NoEnergy;
    }
    machine.energy -= cost;
    machine.progress = 0;
    machine.cursor += 1;
    machine.mined += 1;
    if machine.cursor >= area.len() {
        machine.finished = true;
    }
    Tick::Broke { pos, cost }
}

/// Upstream `PowerMap.Default.ADV_QUARRY.maxEnergy`: the advanced quarry's FE
/// buffer (the plain quarry's is 10,000).
pub const ADV_MAX_ENERGY: i32 = 50_000;
/// Upstream `PowerMap.Default.ADV_QUARRY.breakBlockBase` (the quarry's 25).
pub const ADV_BREAK_BLOCK_BASE: i32 = 30;
/// Upstream `PowerMap.Default.ADV_QUARRY.breakBlockFluid`: FE per fluid cell
/// the advanced quarry drains.
pub const ADV_FLUID_COST: i32 = 125;
/// Upstream `PowerMap.Default.ADV_QUARRY.searchBase` (1.25 FE per block of
/// target Y), in thousandths so the fraction survives.
pub const ADV_SEARCH_MILLI_FE: i32 = 1_250;
/// Upstream `AdvQuarryEntity.cleanUp`'s per-tick budget: the walk stops after
/// this many columns removed something (upstream `count < 32`; a column that
/// removed nothing does not count).
pub const CLEAN_COLUMNS_PER_TICK: u32 = 32;

/// The advanced quarry's buffer capacity: upstream
/// `updateMaxEnergyWithEnchantment` multiplies by `1 + efficiency`.
pub fn adv_capacity(efficiency: i32) -> i32 {
    ADV_MAX_ENERGY.saturating_mul(efficiency.max(0).saturating_add(1))
}

/// The energy a restored advanced quarry resumes with, clamped like
/// [`restored_energy`] to its own buffer.
pub fn adv_restored_energy(carried: i32, efficiency: i32) -> i32 {
    carried.clamp(0, adv_capacity(efficiency))
}

/// The FE searching one target costs: upstream `searchBase * y`. Upstream
/// casts the 1.25 double to `long` before multiplying, so it charges 1 FE per
/// Y; this port keeps the configured 1.25 (recorded as an upstream defect
/// fixed). A negative Y never refunds.
pub fn search_cost(y: i32) -> i32 {
    let y = i64::from(y.max(0));
    i32::try_from(y * i64::from(ADV_SEARCH_MILLI_FE) / 1000).unwrap_or(i32::MAX)
}

/// The FE one advanced-quarry break costs: upstream `getBreakEnergy` with the
/// advanced quarry's 30 FE base (45 FE for stone) and the same enchantment
/// coefficients.
pub fn adv_break_cost(hardness: f32, ench: &Enchantments) -> Option<i32> {
    break_cost_with(ADV_BREAK_BLOCK_BASE, hardness, ench)
}

/// Upstream `WorkConfig`: the three switches of the advanced quarry's screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkConfig {
    pub start_immediately: bool,
    pub place_area_frame: bool,
    pub chunk_by_chunk: bool,
}

impl Default for WorkConfig {
    /// Upstream `WorkConfig.DEFAULT`.
    fn default() -> Self {
        Self {
            start_immediately: true,
            place_area_frame: true,
            chunk_by_chunk: false,
        }
    }
}

impl WorkConfig {
    /// The saved (or defaulted) integer flags.
    pub fn from_flags(start: i32, frame: i32, chunk: i32) -> Self {
        Self {
            start_immediately: start != 0,
            place_area_frame: frame != 0,
            chunk_by_chunk: chunk != 0,
        }
    }
}

/// The number of advanced-quarry targets: one per (x, z) column, the XZ span
/// of the area (Y is the column's dig depth, not a target count).
pub fn adv_footprint(area: &Area) -> usize {
    let span = |axis: usize| (area.max[axis] - area.min[axis] + 1).max(0) as usize;
    span(0) * span(2)
}

/// Target `index` of the advanced quarry's column order at the area's lowest
/// Y. Upstream `AdvQuarryTarget.North` walks +z then -x; `ChunkByChunk`
/// finishes one chunk's columns before the next. `None` past the end.
pub fn adv_target(area: &Area, index: usize, chunk_by_chunk: bool) -> Option<Pos> {
    if index >= adv_footprint(area) {
        return None;
    }
    let (x, z) = if chunk_by_chunk {
        chunk_order(area, index)?
    } else {
        north_order(area, index)
    };
    Some([x, area.min[1], z])
}

/// Upstream `AdvQuarryTarget.North`: x from the maximum down, z from the
/// minimum up.
fn north_order(area: &Area, index: usize) -> (i32, i32) {
    let dz = (area.max[2] - area.min[2] + 1) as usize;
    let column = index / dz;
    let row = index % dz;
    (area.max[0] - column as i32, area.min[2] + row as i32)
}

/// Upstream `AdvQuarryTarget.ChunkByChunk`: chunks in x-then-z order, each
/// chunk's cells in x-then-z order, clipped to the area.
fn chunk_order(area: &Area, index: usize) -> Option<(i32, i32)> {
    let mut remaining = index;
    let min_chunk_x = chunk_coord(area.min[0]);
    let max_chunk_x = chunk_coord(area.max[0]);
    let min_chunk_z = chunk_coord(area.min[2]);
    let max_chunk_z = chunk_coord(area.max[2]);
    for cx in min_chunk_x..=max_chunk_x {
        for cz in min_chunk_z..=max_chunk_z {
            let x0 = area.min[0].max(cx * CHUNK_SIZE);
            let x1 = area.max[0].min(cx * CHUNK_SIZE + CHUNK_SIZE - 1);
            let z0 = area.min[2].max(cz * CHUNK_SIZE);
            let z1 = area.max[2].min(cz * CHUNK_SIZE + CHUNK_SIZE - 1);
            let dz = (z1 - z0 + 1) as usize;
            let cells = ((x1 - x0 + 1) as usize) * dz;
            if remaining < cells {
                return Some((x0 + (remaining / dz) as i32, z0 + (remaining % dz) as i32));
            }
            remaining -= cells;
        }
    }
    None
}

/// The frame-edge XZ columns a target column's fluid sweep reads: upstream
/// `AdvQuarryEntity.removeEdgeFluid` against the frame box. A target on a
/// frame-border column contributes the sides it touches, and a corner when
/// two of them meet; only X and Z are read, so each cell keeps the target's Y.
pub fn adv_edge_cells(frame: &Area, target: Pos) -> Vec<Pos> {
    let x = target[0];
    let z = target[2];
    let min_x = x - 1 == frame.min[0];
    let max_x = x + 1 == frame.max[0];
    let min_z = z - 1 == frame.min[2];
    let max_z = z + 1 == frame.max[2];
    let mut cells: Vec<Pos> = Vec::new();
    for (on, cx, cz) in [
        (min_x, frame.min[0], z),
        (max_x, frame.max[0], z),
        (min_z, x, frame.min[2]),
        (max_z, x, frame.max[2]),
    ] {
        if on {
            cells.push([cx, target[1], cz]);
        }
    }
    for (on_x, cx) in [(min_x, frame.min[0]), (max_x, frame.max[0])] {
        for (on_z, cz) in [(min_z, frame.min[2]), (max_z, frame.max[2])] {
            if on_x && on_z {
                cells.push([cx, target[1], cz]);
            }
        }
    }
    cells
}

/// The frame-edge XZ cell a broken block's own edge check reads: upstream
/// `Area.getEdgeForPos` (`AdvQuarryEntity.breakOneBlock` :488-492). Only a
/// block on the dig interior's boundary - one in from the frame on X or Z -
/// has any: its eight XZ neighbours are filtered to the frame's edge cells
/// (`Area.isEdge`). There is no Y bound; every cell keeps the block's Y.
pub fn adv_block_edge_cells(frame: &Area, target: Pos) -> Vec<Pos> {
    let x = target[0];
    let z = target[2];
    let on_dig_x = x == frame.min[0] + 1 || x == frame.max[0] - 1;
    let on_dig_z = z == frame.min[2] + 1 || z == frame.max[2] - 1;
    if !on_dig_x && !on_dig_z {
        return Vec::new();
    }
    let inside_x = |x: i32| frame.min[0] < x && x < frame.max[0];
    let inside_z = |z: i32| frame.min[2] < z && z < frame.max[2];
    let is_edge = |p: [i32; 2]| {
        let on_x = p[0] == frame.min[0] || p[0] == frame.max[0];
        let on_z = p[1] == frame.min[2] || p[1] == frame.max[2];
        (on_x && on_z) || (on_x && inside_z(p[1])) || (on_z && inside_x(p[0]))
    };
    let mut cells: Vec<Pos> = Vec::new();
    for (dx, dz) in [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (-1, -1),
        (1, -1),
    ] {
        if is_edge([x + dx, z + dz]) {
            cells.push([x + dx, target[1], z + dz]);
        }
    }
    cells
}

/// The box the advanced quarry sweeps at a target column: upstream
/// `AdvQuarryEntity.breakBlocks` reads
/// `new AABB(x - 5, digMinY.getMinY(level) - 5, z - 5,
///          x + 5, getBlockPos().getY() - 1, z + 5)`
/// for the item-entity, falling-block, experience and chest-minecart sweeps.
/// It is the whole column (bounded by the floor and the machine's own Y), not
/// one block's five-block cube, and it runs at **every** target: the advanced
/// quarry has no x/z multiples-of-3 rule (that is the plain quarry's
/// [`sweep_position`]); upstream's `hasEnoughEnergy` gate is the caller's.
pub fn adv_sweep_box(target: Pos, machine_y: i32, floor: i32) -> ([f64; 3], [f64; 3]) {
    let [x, _, z] = target;
    (
        [f64::from(x - 5), f64::from(floor - 5), f64::from(z - 5)],
        [f64::from(x + 5), f64::from(machine_y - 1), f64::from(z + 5)],
    )
}

/// The FE a column costs: every break plus [`ADV_FLUID_COST`] per fluid cell,
/// the column's own and the frame-edge cells its sweep finds, saturating.
pub fn adv_column_charge(breaks: &[i32], fluid_cells: usize, edge_cells: usize) -> i32 {
    let breaks = breaks
        .iter()
        .fold(0i32, |acc, cost| acc.saturating_add(*cost));
    let fluids = i32::try_from(fluid_cells.saturating_add(edge_cells)).unwrap_or(i32::MAX);
    breaks.saturating_add(ADV_FLUID_COST.saturating_mul(fluids))
}

/// One advanced-quarry action on the current column: charge the column and
/// count it, or skip an empty one. Like [`tick`] but with no per-block
/// progress - upstream's advanced quarry handles a whole (x, z) column in one
/// `breakBlocks` call. Reaching the last column does not finish the machine:
/// upstream enters `CLEAN_UP` first and only its end is `FINISHED`, so the
/// caller runs [`clean_columns`] before it sets the flag.
pub fn adv_advance(
    machine: &mut Mining,
    area: &Area,
    chunk_by_chunk: bool,
    charge: Option<i32>,
) -> Tick {
    if machine.finished {
        return Tick::Done;
    }
    let Some(pos) = adv_target(area, machine.cursor, chunk_by_chunk) else {
        return Tick::Done;
    };
    let Some(cost) = charge else {
        machine.cursor += 1;
        machine.progress = 0;
        machine.skipped += 1;
        return Tick::Skipped;
    };
    if machine.energy < cost {
        return Tick::NoEnergy;
    }
    machine.energy -= cost;
    machine.progress = 0;
    machine.cursor += 1;
    machine.mined += 1;
    Tick::Broke { pos, cost }
}

/// What the advanced quarry's clean-up pass does with one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanAction {
    /// Replace the cell with air.
    Remove,
    /// Leave it: a source fluid, air, or any other block.
    Keep,
}

/// Upstream `AdvQuarryEntity.cleanUpFluid` (:642-664): a cell is replaced with
/// air when it holds the soft block, stone, cobblestone or a non-source fluid,
/// and is not air already (`stateAfterBreak` is air). A source fluid is kept:
/// the clean-up is the leftover pass, not a second drain. `fluid_non_source`
/// is the caller's read of the fluid state (non-empty and not a source).
pub fn clean_cell(block: &str, fluid_non_source: bool, soft_block: &str) -> CleanAction {
    let condition = block == soft_block
        || block == "minecraft:stone"
        || block == "minecraft:cobblestone"
        || fluid_non_source;
    if condition && block != "minecraft:air" {
        CleanAction::Remove
    } else {
        CleanAction::Keep
    }
}

/// One column's outcome for the clean-up walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanColumn {
    /// Something was removed; the column counts against the tick's budget.
    Removed,
    /// The column was walked and removed nothing; it does not count.
    Kept,
    /// The column cannot be read this tick (its chunk is not loaded): stop and
    /// resume from it next tick, as the dig iterator waits.
    Stop,
}

/// One tick of the clean-up walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanStep {
    /// Where the next tick resumes.
    pub next: usize,
    /// Columns that removed something.
    pub removed: u32,
    /// The walk reached the end of the footprint.
    pub done: bool,
}

/// Upstream `AdvQuarryEntity.cleanUp`'s loop (:419-436): walk the area's
/// columns from `cursor` while fewer than [`CLEAN_COLUMNS_PER_TICK`] removed
/// something and the footprint is not exhausted.
pub fn clean_columns(
    footprint: usize,
    cursor: usize,
    mut column: impl FnMut(usize) -> CleanColumn,
) -> CleanStep {
    let mut index = cursor;
    let mut removed = 0;
    while index < footprint && removed < CLEAN_COLUMNS_PER_TICK {
        match column(index) {
            CleanColumn::Removed => {
                removed += 1;
                index += 1;
            }
            CleanColumn::Kept => index += 1,
            CleanColumn::Stop => break,
        }
    }
    CleanStep {
        next: index,
        removed,
        done: index >= footprint,
    }
}

/// One pump action: pay the plan's FE, advance past the target and count the
/// drained cells. `None` when the buffer cannot pay (upstream force-charges
/// into the negative; this port waits), leaving the machine untouched.
pub fn pump(machine: &mut Mining, area: &Area, plan: &PumpPlan) -> Option<i32> {
    if machine.finished {
        return None;
    }
    let cost = plan.cost()?;
    if machine.energy < cost {
        return None;
    }
    machine.energy -= cost;
    machine.progress = 0;
    machine.cursor += 1;
    machine.pumped = machine
        .pumped
        .saturating_add(u32::try_from(plan.chain.len()).unwrap_or(u32::MAX));
    if machine.cursor >= area.len() {
        machine.finished = true;
    }
    Some(cost)
}

/// Upstream `PowerMap.getBreakEnergy`'s unbreakable branch multiplies the base
/// break cost by this factor: `200 * breakBlockBase * (efficiency + 1)`.
pub const BEDROCK_BREAK_FACTOR: i32 = 200;

/// The FE one bedrock removal costs with the bedrock module: upstream's
/// unbreakable branch, `200 * breakBlockBase * (efficiency + 1)`. Unbreaking,
/// fortune and silk touch do not enter it.
pub fn bedrock_cost(efficiency: i32) -> i32 {
    BEDROCK_BREAK_FACTOR
        .saturating_mul(BREAK_BLOCK_BASE)
        .saturating_mul(efficiency.max(0).saturating_add(1))
}

/// Whether the bedrock module may remove bedrock at `y` (upstream
/// `QuarryEntity.breakBlockModuleOverride`): only the five layers above the
/// world bottom, and in the Nether (the default config removes no top bedrock)
/// only between Y 122 and 127.
pub fn bedrock_removable(y: i32, min_y: i32, dimension_id: &str) -> bool {
    if y <= min_y || y >= min_y.saturating_add(5) {
        return false;
    }
    if dimension_id == "minecraft:the_nether" {
        return y > 122 && y < 127;
    }
    true
}

/// One bedrock-removal action: pay the module's FE, advance past the target and
/// count it mined. `None` when the buffer cannot pay (upstream force-charges
/// into the negative; this port waits), leaving the machine untouched.
pub fn remove_bedrock(machine: &mut Mining, area: &Area, cost: i32) -> Option<i32> {
    if machine.finished {
        return None;
    }
    if machine.energy < cost {
        return None;
    }
    machine.energy -= cost;
    machine.progress = 0;
    machine.cursor += 1;
    machine.mined = machine.mined.saturating_add(1);
    if machine.cursor >= area.len() {
        machine.finished = true;
    }
    Some(cost)
}

// ---- the advanced pump (upstream `AdvPumpEntity` / `AdvPumpTarget`) ----

/// Upstream `PowerMap.Default.ADV_PUMP.maxEnergy`: the advanced pump's FE
/// buffer (the quarry's is 10,000).
pub const ADV_PUMP_MAX_ENERGY: i32 = 1024;

/// Upstream `PowerMap.Default.ADV_PUMP.fluidCapacity` in mB. The configured
/// 512 is in buckets: `AdvPumpEntity.fluidCapacity` multiplies it by
/// `MachineStorage.ONE_BUCKET` (81,000 droplets, one bucket), so the tank
/// holds 512 buckets, which the port's mB tank reads as 512,000.
pub const ADV_PUMP_FLUID_CAPACITY: i32 = 512 * 1000;

/// Upstream `PowerMap.Default.ADV_PUMP.range`: the circular horizontal search
/// radius at Fortune 0 and no Silk Touch.
pub const ADV_PUMP_RANGE: i32 = 32;

/// Upstream `PowerMap.Default.ADV_PUMP.baseEnergyLevel0..3`: FE per drained
/// fluid source at Unbreaking 0..3.
pub const ADV_PUMP_BASE_ENERGY: [i32; 4] = [100, 80, 50, 20];

/// The FE one drained source costs at an Unbreaking level (clamped to the
/// table's four rows), upstream `AdvPump.baseEnergyFor`.
pub fn adv_pump_energy(unbreaking: i32) -> i32 {
    ADV_PUMP_BASE_ENERGY[unbreaking.clamp(0, 3) as usize]
}

/// The advanced pump's energy capacity at an Efficiency level: upstream
/// `AdvPumpEntity.updateMaxEnergyWithEnchantment` sets
/// `maxEnergy * Math.pow(2, efficiency)`. The port saturates in its i32 domain
/// (a level past 20 exceeds `i32::MAX`).
pub fn adv_pump_capacity(efficiency: i32) -> i32 {
    match efficiency.max(0) {
        0 => ADV_PUMP_MAX_ENERGY,
        shift if shift <= 20 => ADV_PUMP_MAX_ENERGY << shift,
        _ => i32::MAX,
    }
}

/// The pump's search range: upstream `AdvPumpEntity.range` multiplies the
/// configured 32 by `max(fortune, silkTouch ? 3 : 0) + 1`.
pub fn adv_pump_range(fortune: i32, silk_touch: bool) -> i32 {
    let range_level = fortune.max(if silk_touch { 3 } else { 0 });
    ADV_PUMP_RANGE.saturating_mul(range_level.max(0).saturating_add(1))
}

/// Upstream `AdvPumpTarget.inRangePredicate`: a circle of `range` on the
/// horizontal plane around `center`, Y ignored (the radius is exclusive).
pub fn in_pump_range(center: Pos, pos: Pos, range: i32) -> bool {
    let dx = i64::from(center[0]) - i64::from(pos[0]);
    let dz = i64::from(center[2]) - i64::from(pos[2]);
    let range = i64::from(range.max(0));
    dx * dx + dz * dz < range * range
}

/// The Manhattan distance upstream sorts by (`BlockPos.distManhattan`).
fn manhattan(from: Pos, to: Pos) -> i64 {
    (0..3)
        .map(|axis| (i64::from(from[axis]) - i64::from(to[axis])).abs())
        .sum()
}

/// The order upstream sorts a layer's targets in: top first (Y descending),
/// then outside-in (Manhattan distance from the search's origin descending).
/// Upstream's sort is stable over a `HashSet`'s iteration, so equidistant
/// cells have no defined order; the port breaks the tie by x then z so the
/// order is deterministic.
fn pump_order(center: Pos, a: Pos, b: Pos) -> std::cmp::Ordering {
    b[1].cmp(&a[1])
        .then_with(|| manhattan(center, b).cmp(&manhattan(center, a)))
        .then_with(|| a[0].cmp(&b[0]))
        .then_with(|| a[2].cmp(&b[2]))
}

/// One advanced-pump layer search (upstream `AdvPumpTarget.search`): a
/// breadth-first flood from `init` through fluid cells and replacement cells
/// (the placeholder the pump leaves where it drained), bounded to the
/// circular horizontal range around `init` and, with `search_downward`, never
/// below `init`'s Y (up is always searched). The fluid cells it reaches are
/// returned top-outside-in, as upstream sorts them.
pub fn adv_pump_target(
    init: Pos,
    range: i32,
    search_downward: bool,
    is_fluid: impl Fn(Pos) -> bool,
    is_replace: impl Fn(Pos) -> bool,
) -> Vec<Pos> {
    const DIRECTIONS_UP_ONLY: [Pos; 5] = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0], [0, 1, 0]];
    const DIRECTIONS_UP_AND_DOWN: [Pos; 6] = [
        [0, 0, 1],
        [0, 0, -1],
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
    ];
    let directions: &[Pos] = if search_downward {
        &DIRECTIONS_UP_AND_DOWN
    } else {
        &DIRECTIONS_UP_ONLY
    };
    let mut counted: std::collections::HashSet<Pos> = std::collections::HashSet::new();
    let mut checked: std::collections::HashSet<Pos> = std::collections::HashSet::new();
    let mut result: Vec<Pos> = Vec::new();
    let mut search: Vec<Pos> = vec![init];
    while !search.is_empty() {
        let mut next: Vec<Pos> = Vec::new();
        for pos in search {
            checked.insert(pos);
            let fluid = is_fluid(pos);
            if !fluid && !is_replace(pos) {
                continue;
            }
            if !counted.insert(pos) {
                continue;
            }
            if fluid {
                result.push(pos);
            }
            for offset in directions {
                let neighbour = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
                if neighbour[1] < init[1]
                    || !in_pump_range(init, neighbour, range)
                    || checked.contains(&neighbour)
                {
                    continue;
                }
                next.push(neighbour);
            }
        }
        search = next;
    }
    result.sort_by(|a, b| pump_order(init, *a, *b));
    result
}

/// Upstream `AdvPumpEntity.shouldFinish`: the layer below is finished when its
/// centre carries no fluid and is neither air nor a drained placeholder.
pub fn adv_pump_should_finish(is_fluid: bool, air_or_replace: bool) -> bool {
    !is_fluid && !air_or_replace
}

/// The state an advanced pump writes over a drained fluid cell (upstream
/// `AdvPumpEntity.getStateForReplace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpReplace {
    /// The pump's placeholder block (the water family).
    Placeholder,
    /// `minecraft:air` (every other fluid).
    Air,
}

/// Upstream `getStateForReplace`: a fluid in the `minecraft:water` tag - the
/// source and its flowing form alike - is replaced by the pump's placeholder,
/// any other fluid by air. The glue reads the tag; the pure rule cannot know
/// the level's fluid tags.
pub fn pump_replace(in_water_tag: bool) -> PumpReplace {
    if in_water_tag {
        PumpReplace::Placeholder
    } else {
        PumpReplace::Air
    }
}

/// One bounded run of upstream `SoftBlock.ChainBreakTask`: flood the
/// 26-connected placeholder cells reachable from `frontier` and remove at most
/// `budget` of them. Returns the removed cells in flood order and the frontier
/// for the next run - the soft cells the budget left unpaid - which is empty
/// when the chain is exhausted. Upstream reschedules the rest 8-30 ticks later
/// with its persistent checked set; the port persists this frontier in the
/// block entity's saved compound instead, so a chain of any size is removed
/// over successive ticks and a runaway world still costs one budget per tick.
pub fn soft_chain_step(
    frontier: &[Pos],
    is_soft: impl Fn(Pos) -> bool,
    budget: usize,
) -> (Vec<Pos>, Vec<Pos>) {
    let mut seen: std::collections::HashSet<Pos> = std::collections::HashSet::new();
    let mut queue: std::collections::VecDeque<Pos> = std::collections::VecDeque::new();
    for &pos in frontier {
        if seen.insert(pos) {
            queue.push_back(pos);
        }
    }
    let mut removed: Vec<Pos> = Vec::new();
    let mut pending: Vec<Pos> = Vec::new();
    while let Some(pos) = queue.pop_front() {
        if !is_soft(pos) {
            continue;
        }
        if removed.len() >= budget {
            pending.push(pos);
            continue;
        }
        removed.push(pos);
        for neighbour in soft_neighbours(pos) {
            if seen.insert(neighbour) {
                queue.push_back(neighbour);
            }
        }
    }
    (removed, pending)
}

/// The 26 cells around `pos` (every offset of -1..=1 but the centre): the set
/// upstream's `ChainBreakTask` examines once from its removed seed.
pub fn soft_neighbours(pos: Pos) -> Vec<Pos> {
    let mut cells = Vec::with_capacity(26);
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if (dx, dy, dz) != (0, 0, 0) {
                    cells.push([pos[0] + dx, pos[1] + dy, pos[2] + dz]);
                }
            }
        }
    }
    cells
}

/// The whole placeholder chain left after a removal at `seed`, run to its end
/// in one call: [`soft_chain_step`] repeated until no frontier remains, seeded
/// with the removed cell's 26 neighbours, as upstream's
/// `SoftBlock.ChainBreakTask` runs (it examines the seed's neighbours once and
/// then continues through soft cells only, in `CHAIN_MAX` batches with the
/// rest rescheduled). A caller with no block entity to persist a frontier in
/// (a player's removal of a placeholder) runs every batch now instead of
/// truncating the chain.
pub fn soft_chain_all(seed: Pos, is_soft: impl Fn(Pos) -> bool, budget: usize) -> Vec<Pos> {
    let mut removed: Vec<Pos> = Vec::new();
    if budget == 0 {
        return removed;
    }
    let mut gone: std::collections::HashSet<Pos> = std::collections::HashSet::new();
    let mut next: Vec<Pos> = soft_neighbours(seed);
    while !next.is_empty() {
        let (cells, pending) =
            soft_chain_step(&next, |pos| !gone.contains(&pos) && is_soft(pos), budget);
        gone.extend(cells.iter().copied());
        removed.extend(cells);
        next = pending;
    }
    removed
}

/// One drained source's FE debit: `None` when the buffer cannot pay (upstream
/// force-charges into the negative; this port waits), leaving the energy as it
/// was.
pub fn adv_pump_drain(energy: &mut i32, cost: i32) -> Option<i32> {
    if cost < 0 || *energy < cost {
        return None;
    }
    *energy -= cost;
    Some(*energy)
}

/// The largest stack a module item can have (vanilla's 64): the repeat command
/// clamps to it, so one tick runs at most 65 actions.
pub const MAX_REPEAT_STACK: i32 = 64;

/// Upstream `QuarryEntity.repeatCount()`:
/// `RepeatTickModuleItem.stackSize() + 1` state-machine actions per tick. No
/// module (stack 0) is the plain single action.
pub fn repeat_count(stack_size: i32) -> i32 {
    stack_size.clamp(0, MAX_REPEAT_STACK).saturating_add(1)
}

/// The repeat-tick module's action budget for one tick, spent one per
/// productive action (break, pump, bedrock removal) and never past the dig's
/// end: upstream loops its whole state machine `repeatCount()` times, and
/// `Area::target` is `None` once the cursor passes `area.len()`, so a repeat
/// cannot overrun a finished area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeats {
    left: i32,
}

impl Repeats {
    /// The extra actions after the first one: `repeatCount - 1` (0 is the
    /// plain one-action tick).
    pub fn new(stack_size: i32) -> Self {
        Self {
            left: repeat_count(stack_size) - 1,
        }
    }

    /// Take one action when the budget allows and `area` still has a target at
    /// `cursor`; `false` ends the tick's repeat loop.
    pub fn take(&mut self, area: &Area, cursor: usize) -> bool {
        if self.left <= 0 || area.target(cursor).is_none() {
            return false;
        }
        self.left -= 1;
        true
    }
}

/// The filter module's item list: drops whose item id is listed are voided
/// after the break (upstream `FilterModuleItem`'s item-key set, converted by
/// `ItemConverter.ToEmptyConverter`). Upstream's module item holds the list in
/// a component and installs it through the module inventory; this port has
/// neither, so `/quarryplus filter` writes it into the block entity's saved
/// compound - recorded deviation.
pub const MAX_FILTER_ITEMS: usize = 18;

/// One filter module's state: at most [`MAX_FILTER_ITEMS`] distinct item ids,
/// in insertion order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    ids: Vec<String>,
}

impl Filter {
    /// A filter from item ids: duplicates collapse and entries past the cap
    /// are dropped.
    pub fn new<I, S>(ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut filter = Self::default();
        for id in ids {
            let id = id.into();
            filter.push(&id);
        }
        filter
    }

    /// Add `id` when it is absent and there is room; `false` when refused.
    fn push(&mut self, id: &str) -> bool {
        if self.contains(id) || self.ids.len() >= MAX_FILTER_ITEMS {
            return false;
        }
        self.ids.push(id.to_owned());
        true
    }

    /// The ids the filter holds, in insertion order.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|held| held == id)
    }

    /// Upstream's GUI adds an item to the set and refuses a duplicate. The
    /// command surface toggles instead: add when absent (unless the filter is
    /// full), remove when present. Returns whether `id` is held afterwards.
    pub fn toggle(&mut self, id: &str) -> bool {
        if let Some(index) = self.ids.iter().position(|held| held == id) {
            self.ids.remove(index);
            return false;
        }
        self.push(id);
        self.contains(id)
    }

    /// Whether a drop with this item id is kept: upstream's
    /// `ToEmptyConverter` voids exactly the listed items.
    pub fn keeps(&self, id: &str) -> bool {
        !self.contains(id)
    }
}

/// One experience orb as the sweep counts it: the SDK `ExperienceOrb`'s value
/// and count (a merged orb holds `count` orbs each worth `value`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orb {
    pub value: i32,
    pub count: u32,
}

/// Whether a target is one of upstream's orb-sweep positions: `QuarryEntity`
/// sweeps experience only when `x % 3 == 0 && z % 3 == 0`.
pub fn sweep_position(pos: Pos) -> bool {
    pos[0].rem_euclid(3) == 0 && pos[2].rem_euclid(3) == 0
}

/// Whether the gather-drops branch runs at a target: upstream's
/// `hasEnoughEnergy` gate (`enabled && energy > 0`; the port has no redstone
/// control, so enabled is always true) sits before the state machine, and the
/// branch itself checks the x/z multiples of 3.
pub fn sweeps(energy: i32, pos: Pos) -> bool {
    energy > 0 && sweep_position(pos)
}

/// The points one orb is worth: `value` once per merged orb (`count`), which
/// is what picking it up gives. Upstream sums `getValue()` only.
pub fn orb_points(orb: Orb) -> i64 {
    i64::from(orb.value) * i64::from(orb.count)
}

/// The points a sweep collects: every orb's worth, summed.
pub fn sweep_points(orbs: &[Orb]) -> i64 {
    orbs.iter().copied().map(orb_points).sum()
}

/// Add swept points to a quarry's stored experience: saturating at
/// `i32::MAX`, never negative.
pub fn add_exp(stored: i32, points: i64) -> i32 {
    i64::from(stored)
        .saturating_add(points)
        .clamp(0, i64::from(i32::MAX)) as i32
}

/// A falling block's carried `BlockState` tag, as the shapes the game has
/// saved it in: a bare block name (a default state), or a compound that 26.3
/// writes as `{id, properties}` and 1.21 wrote as `{Name, Properties}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarriedState<'a> {
    /// The tag is only the block's name: its default state.
    Named(&'a str),
    /// A compound tag: the modern `id` and/or the legacy `Name`.
    Compound {
        modern: Option<&'a str>,
        legacy: Option<&'a str>,
    },
}

/// The block id a falling block's carried state names, if any. A compound
/// carrying both keys reads the legacy `Name` first, as Horizon's own
/// `state_from_nbt` does (it tries `Name` before the modern `id`).
pub fn carried_block_id(state: CarriedState<'_>) -> Option<&str> {
    match state {
        CarriedState::Named(name) => Some(name),
        CarriedState::Compound { modern, legacy } => legacy.or(modern),
    }
}

/// One item stack as the drop plan counts it (no components: the support
/// copies the original `ItemStack` into an empty slot and only merges equal
/// ids, damage and components).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stack {
    pub item: String,
    pub count: u32,
    pub damage: u32,
}

impl Stack {
    pub fn new(item: &str, count: u32, damage: u32) -> Self {
        Self {
            item: item.to_owned(),
            count,
            damage,
        }
    }
}

/// Where a drop goes: `(slot, amount)` pairs in order, merging into equal
/// partial stacks first and then filling empty slots, at most `max_stack` in
/// each. What the plan does not place is the overflow (the inventory is
/// full); the caller keeps it out of the slots.
pub fn drop_plan(slots: &[Option<Stack>], drop: &Stack, max_stack: u32) -> Vec<(usize, u32)> {
    if drop.count == 0 || max_stack == 0 {
        return Vec::new();
    }
    let mut remaining = drop.count;
    let mut plan = Vec::new();
    for (slot, existing) in slots.iter().enumerate() {
        if remaining == 0 {
            break;
        }
        if let Some(existing) = existing
            && existing.item == drop.item
            && existing.damage == drop.damage
            && existing.count < max_stack
        {
            let put = (max_stack - existing.count).min(remaining);
            if put > 0 {
                plan.push((slot, put));
                remaining -= put;
            }
        }
    }
    for (slot, existing) in slots.iter().enumerate() {
        if remaining == 0 {
            break;
        }
        if existing.is_none() {
            let put = max_stack.min(remaining);
            plan.push((slot, put));
            remaining -= put;
        }
    }
    plan
}

/// Whether the whole drop fits the slots: the drop plan places every item, so
/// a sweep may store it and then remove its source. A partial plan means a full
/// inventory; the source stays in the world instead of losing the overflow
/// (upstream's `MachineStorage` is unbounded - recorded deviation).
pub fn stores_whole(slots: &[Option<Stack>], drop: &Stack, max_stack: u32) -> bool {
    drop.count > 0
        && drop_plan(slots, drop, max_stack)
            .iter()
            .map(|&(_, amount)| amount)
            .sum::<u32>()
            == drop.count
}

/// One stack a chest-minecart sweep would move, with the item's own stack
/// limit (the limit is per item, so a cart of mixed items cannot share one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SweepDrop {
    pub stack: Stack,
    pub max_stack: u32,
}

/// Whether the chest-minecart sweep runs at a target: upstream's gather-drops
/// branch (x/z multiples of 3, while the quarry has FE) and the
/// `removeMinecartWithChest` config it checks (`shouldRemoveMinecarts`, default
/// true; this port has no config file, so `/quarryplus minecart` sets the flag).
pub fn removes_minecarts(energy: i32, pos: Pos, enabled: bool) -> bool {
    enabled && sweeps(energy, pos)
}

/// The slots after storing one cart's whole contents, or `None` when any stack
/// does not fit whole: a cart moves wholly or stays wholly. Upstream's storage
/// is unbounded, so it always stores and kills; these nine slots are not, and
/// leaving the cart keeps its contents instead of losing the overflow
/// (recorded deviation, the item-entity sweep's rule). Stacks the filter voids
/// are not passed here: they take no room.
pub fn minecart_plan(slots: &[Option<Stack>], drops: &[SweepDrop]) -> Option<Vec<Option<Stack>>> {
    let mut current = slots.to_vec();
    for drop in drops {
        if !stores_whole(&current, &drop.stack, drop.max_stack) {
            return None;
        }
        for (slot, amount) in drop_plan(&current, &drop.stack, drop.max_stack) {
            let Some(entry) = current.get_mut(slot) else {
                continue;
            };
            match entry {
                Some(existing) => existing.count = existing.count.saturating_add(amount),
                None => {
                    *entry = Some(Stack {
                        count: amount,
                        ..drop.stack.clone()
                    });
                }
            }
        }
    }
    Some(current)
}

// ---- the quarry's own menu screen (upstream's GeneralScreenHandler) ----

/// The screen panel's width: upstream `ModuleScreen` draws
/// `textures/gui/quarry_module.png`, a vanilla-shaped container panel 176
/// wide.
pub const SCREEN_WIDTH: f32 = 176.0;
/// The panel's height: the player inventory at y 84 (three rows 18 apart)
/// and the hotbar 58 below it, as every 166-tall container screen.
pub const SCREEN_HEIGHT: f32 = 166.0;
/// The player inventory's left column and first row on the screen
/// (upstream `ModuleContainer`: `8 + v * 18`, `84 + h * 18`).
pub const SCREEN_INVENTORY_X: f32 = 8.0;
pub const SCREEN_INVENTORY_Y: f32 = 84.0;
/// The machine slots' grid width: upstream `ModuleContainer` lays slot `i`
/// at `44 + (i % 5) * 18, 27 + (i / 5) * 18`.
pub const SCREEN_SLOT_COLUMNS: usize = 5;
/// The machine slots the screen places (this port's nine-slot container).
pub const SCREEN_SLOTS: usize = 9;

/// Where the quarry's own screen shows machine slot `index`, or `None` past
/// the nine slots: upstream `ModuleContainer`'s slot grid, applied to this
/// port's nine storage slots.
pub fn screen_slot(index: usize) -> Option<[f32; 2]> {
    if index >= SCREEN_SLOTS {
        return None;
    }
    Some([
        44.0 + (index % SCREEN_SLOT_COLUMNS) as f32 * 18.0,
        27.0 + (index / SCREEN_SLOT_COLUMNS) as f32 * 18.0,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_area_is_three_by_three_by_depth() {
        let area = Area::default_at([10, 100, -4], DEFAULT_RADIUS, DEFAULT_DEPTH);
        assert_eq!(area.len(), 3 * 3 * DEFAULT_DEPTH as usize);
        assert_eq!(area.min, [9, 100 - DEFAULT_DEPTH, -5]);
        assert_eq!(area.max, [11, 99, -3]);
        assert!(area.contains([9, 92, -5]));
        assert!(
            !area.contains([10, 100, -4]),
            "the quarry itself is not dug"
        );
        assert!(!area.contains([12, 99, -4]), "outside the radius");
    }

    #[test]
    fn the_default_area_clamps_its_size() {
        let area = Area::default_at([0, 100, 0], i32::MAX, i32::MAX);
        assert_eq!(area.max[0] - area.min[0] + 1, 2 * MAX_RADIUS + 1);
        assert_eq!(area.max[2] - area.min[2] + 1, 2 * MAX_RADIUS + 1);
        assert_eq!(area.max[1] - area.min[1] + 1, MAX_DEPTH);
    }

    #[test]
    fn marker_bounds_derives_the_dig_interior_of_the_frame() {
        let corners = [[0, 10, 0], [4, 10, 0], [0, 10, 4], [4, 10, 4]];
        let area = marker_bounds(&corners).expect("a four-corner frame has an interior");
        assert_eq!(area.min, [1, 10, 1]);
        // assumeY extends the one-layer frame to minY+4, so the dig top is 13.
        assert_eq!(area.max, [3, 13, 3]);
        assert_eq!(area.len(), 3 * 4 * 3);
        assert!(area.contains([1, 13, 1]));
        assert!(
            !area.contains([0, 10, 0]),
            "the marker corner itself is not dug"
        );
        assert!(!area.contains([4, 12, 4]), "the frame shell is not dug");
    }

    #[test]
    fn marker_bounds_needs_three_corners_and_an_interior_span() {
        assert_eq!(marker_bounds(&[]), None);
        assert_eq!(marker_bounds(&[[0, 10, 0], [4, 10, 4]]), None);
        // Span of one in X leaves no interior column.
        assert_eq!(marker_bounds(&[[0, 10, 0], [1, 10, 0], [0, 10, 3]]), None);
        // Span of one in Z leaves no interior row.
        assert_eq!(marker_bounds(&[[0, 10, 0], [3, 10, 0], [0, 10, 1]]), None);
        // Duplicates do not count as corners.
        let dup = [[0, 10, 0], [0, 10, 0], [3, 10, 0], [0, 10, 3]];
        let area = marker_bounds(&dup).expect("three distinct corners suffice");
        assert_eq!(area.min, [1, 10, 1]);
        assert_eq!(area.max, [2, 13, 2]);
    }

    #[test]
    fn marker_bounds_extends_short_frames_in_y_and_keeps_tall_ones() {
        let short = [[0, 10, 0], [3, 12, 0], [0, 10, 3]];
        let area = marker_bounds(&short).expect("a short frame still bounds a dig area");
        assert_eq!(area.min[1], 10);
        assert_eq!(
            area.max[1], 13,
            "distanceY 2 is extended to 4, dig top is one below"
        );
        let tall = [[0, 10, 0], [3, 20, 0], [0, 10, 3]];
        let area = marker_bounds(&tall).expect("a tall frame keeps its height");
        assert_eq!(area.max[1], 19);
    }

    #[test]
    fn flexible_init_extends_five_left_five_right_ten_forward() {
        let north = FlexibleBounds::init([0, 10, 0], Facing::North);
        assert_eq!(north.min, [-5, 10, -10]);
        assert_eq!(north.max, [5, 10, 0]);
        let east = FlexibleBounds::init([0, 10, 0], Facing::East);
        assert_eq!(east.min, [0, 10, -5]);
        assert_eq!(east.max, [10, 10, 5]);
    }

    #[test]
    fn flexible_move_follows_the_plate_direction() {
        let origin = [0, 10, 0];
        let mut east = FlexibleBounds::init(origin, Facing::East);
        east.move_by(
            origin,
            Movable::Forward,
            1,
            FLEXIBLE_RANGE,
            i32::MIN,
            i32::MAX,
        );
        assert_eq!(east.max, [11, 10, 5], "forward extends X for an east plate");
        east.move_by(origin, Movable::Left, 1, FLEXIBLE_RANGE, i32::MIN, i32::MAX);
        assert_eq!(
            east.min,
            [0, 10, -6],
            "left extends -Z (north) for an east plate"
        );
        let mut north = FlexibleBounds::init(origin, Facing::North);
        north.move_by(
            origin,
            Movable::Forward,
            1,
            FLEXIBLE_RANGE,
            i32::MIN,
            i32::MAX,
        );
        assert_eq!(
            north.min,
            [-5, 10, -11],
            "forward extends -Z for a north plate"
        );
    }

    #[test]
    fn flexible_move_clamps_to_the_range_and_the_build_height() {
        let origin = [0, 0, 0];
        let mut bounds = FlexibleBounds::init(origin, Facing::South);
        bounds.move_by(
            origin,
            Movable::Forward,
            1_000,
            FLEXIBLE_RANGE,
            i32::MIN,
            i32::MAX,
        );
        assert_eq!(
            bounds.max[2], FLEXIBLE_RANGE,
            "clamped to the range from the marker"
        );
        bounds.move_by(
            origin,
            Movable::Forward,
            -10_000,
            FLEXIBLE_RANGE,
            i32::MIN,
            i32::MAX,
        );
        assert_eq!(bounds.min[2], 0, "never past the marker itself");
        let mut vertical = FlexibleBounds {
            min: [0, 310, 0],
            max: [0, 310, 0],
            direction: Facing::North,
        };
        vertical.move_by([0, 310, 0], Movable::Up, 100, FLEXIBLE_RANGE, -64, 320);
        assert_eq!(
            vertical.max[1], 319,
            "the top is the build height minus one"
        );
        let mut deep = FlexibleBounds {
            min: [0, -60, 0],
            max: [0, -60, 0],
            direction: Facing::North,
        };
        deep.move_by([0, -60, 0], Movable::Down, 100, FLEXIBLE_RANGE, -64, 320);
        assert_eq!(deep.min[1], -64, "the bottom is the minimum build height");
    }

    #[test]
    fn marker_direction_is_the_placers_direction_not_its_opposite() {
        assert_eq!(marker_direction(0.0), Facing::South);
        assert_eq!(marker_direction(90.0), Facing::West);
        assert_eq!(marker_direction(180.0), Facing::North);
        assert_eq!(marker_direction(-90.0), Facing::East);
        // The quarry takes the opposite of the same yaw.
        assert_eq!(placement_facing(0.0), Facing::North);
        assert_eq!(placement_facing(-90.0), Facing::West);
    }

    #[test]
    fn a_flexible_markers_dig_interior_is_its_box_interior() {
        let bounds = FlexibleBounds::init([0, 10, 0], Facing::North);
        let area = bounds.area().expect("the init box is valid");
        let dig = dig_interior(area.min, area.max).expect("an 11 x 11 box has an interior");
        assert_eq!(dig.min, [-4, 10, -9]);
        assert_eq!(dig.max, [4, 13, -1]);
        assert_eq!(dig.len(), 9 * 4 * 9);
        // The normal marker link with the same corners bounds the same interior.
        let corners = [
            area.min,
            [area.max[0], area.min[1], area.min[2]],
            [area.min[0], area.min[1], area.max[2]],
            area.max,
        ];
        assert_eq!(marker_bounds(&corners), Some(dig));
    }

    #[test]
    fn movable_names_round_trip_and_turn_with_the_plate() {
        for movable in [
            Movable::Up,
            Movable::Left,
            Movable::Forward,
            Movable::Right,
            Movable::Down,
        ] {
            assert_eq!(Movable::from_name(movable.name()), Some(movable));
        }
        assert_eq!(Movable::from_name("sideways"), None);
        assert_eq!(Movable::Forward.facing(Facing::North), Facing::North);
        assert_eq!(Movable::Left.facing(Facing::North), Facing::West);
        assert_eq!(Movable::Right.facing(Facing::North), Facing::East);
        assert_eq!(Movable::Up.facing(Facing::North), Facing::Up);
        assert_eq!(Movable::Down.facing(Facing::North), Facing::Down);
    }

    #[test]
    fn north_facing_adoption_cells_are_opposite_counter_clockwise_clockwise() {
        assert_eq!(
            Facing::North.adoption_offsets(),
            Some([[0, 0, 1], [-1, 0, 0], [1, 0, 0]])
        );
        assert_eq!(
            Facing::South.adoption_offsets(),
            Some([[0, 0, -1], [1, 0, 0], [-1, 0, 0]])
        );
        assert_eq!(
            Facing::East.adoption_offsets(),
            Some([[-1, 0, 0], [0, 0, 1], [0, 0, -1]])
        );
        assert_eq!(
            Facing::West.adoption_offsets(),
            Some([[1, 0, 0], [0, 0, -1], [0, 0, 1]])
        );
        assert_eq!(Facing::Up.adoption_offsets(), None);
        assert_eq!(Facing::Down.adoption_offsets(), None);
    }

    #[test]
    fn adoption_needs_a_linked_marker_in_a_facing_cell() {
        let quarry = [29, 100, -2];
        // East cell: the clockwise neighbour for a north-facing quarry.
        assert!(adoptable_link(quarry, Facing::North, &[[30, 100, -2]]));
        // South (opposite) and West (counter-clockwise) cells adopt too.
        assert!(adoptable_link(quarry, Facing::North, &[[29, 100, -1]]));
        assert!(adoptable_link(quarry, Facing::North, &[[28, 100, -2]]));
        // The north cell is the quarry's own facing side: upstream never
        // adopts from there, and an empty or far link never adopts.
        assert!(!adoptable_link(quarry, Facing::North, &[[29, 100, -3]]));
        assert!(!adoptable_link(quarry, Facing::North, &[[40, 100, -2]]));
        assert!(!adoptable_link(quarry, Facing::North, &[]));
        assert!(!adoptable_link(
            quarry,
            Facing::Up,
            &[[30, 100, -2], [29, 101, -2]]
        ));
    }

    #[test]
    fn facing_names_parse_and_unknown_names_do_not() {
        assert_eq!(Facing::from_name("north"), Some(Facing::North));
        assert_eq!(Facing::from_name("south"), Some(Facing::South));
        assert_eq!(Facing::from_name("east"), Some(Facing::East));
        assert_eq!(Facing::from_name("west"), Some(Facing::West));
        assert_eq!(Facing::from_name("up"), Some(Facing::Up));
        assert_eq!(Facing::from_name("down"), Some(Facing::Down));
        assert_eq!(Facing::from_name("sideways"), None);
        for facing in [
            Facing::North,
            Facing::South,
            Facing::East,
            Facing::West,
            Facing::Up,
            Facing::Down,
        ] {
            assert_eq!(
                Facing::from_name(facing.name()),
                Some(facing),
                "every facing serializes to a name it parses back"
            );
        }
    }

    #[test]
    fn a_placed_quarry_faces_the_placer() {
        // Upstream `QuarryBlock.getStateForPlacement`: the quarry faces the
        // placer, the opposite of `Direction.fromYRot(yaw)` - looking south
        // faces north, west east, north south, east west.
        assert_eq!(placement_facing(0.0), Facing::North);
        assert_eq!(placement_facing(90.0), Facing::East);
        assert_eq!(placement_facing(180.0), Facing::South);
        assert_eq!(placement_facing(270.0), Facing::West);
        // Quadrants round at vanilla's +45 degree edges and wrap below zero
        // (`floor(yaw / 90 + 0.5) & 3` over [south, west, north, east]).
        assert_eq!(placement_facing(44.9), Facing::North);
        assert_eq!(placement_facing(45.0), Facing::East);
        assert_eq!(placement_facing(134.9), Facing::East);
        assert_eq!(placement_facing(135.0), Facing::South);
        assert_eq!(placement_facing(-90.0), Facing::West);
        assert_eq!(placement_facing(359.0), Facing::North);
        // A quarry is always placed flat: no yaw yields a vertical facing.
        for yaw in [0.0, 90.0, 180.0, 270.0, -450.0, 720.0] {
            assert!(matches!(
                placement_facing(yaw),
                Facing::North | Facing::South | Facing::East | Facing::West
            ));
        }
    }

    #[test]
    fn the_marker_refund_merges_like_any_drop() {
        let slots = vec![Some(Stack::new("quarryplus:marker", 60, 0)), None];
        let refund = Stack::new("quarryplus:marker", 4, 0);
        assert_eq!(drop_plan(&slots, &refund, 64), vec![(0, 4)]);
        let full = vec![Some(Stack::new("quarryplus:marker", 64, 0))];
        assert_eq!(drop_plan(&full, &refund, 64), Vec::new());
    }

    #[test]
    fn frame_cells_are_the_perimeter_layers_and_corner_columns() {
        let frame = Area::new([46, 100, -2], [50, 104, 2]).expect("a valid frame area");
        let cells = frame_cells(&frame);
        // Frame [46,100,-2]..[50,104,2]: two full perimeters of 16 plus
        // three corner-only layers of 4.
        assert_eq!(cells.len(), 44);
        let unique: std::collections::HashSet<Pos> = cells.iter().copied().collect();
        assert_eq!(unique.len(), 44, "no cell twice");
        assert!(unique.contains(&[46, 100, -2]), "bottom corner");
        assert!(unique.contains(&[50, 104, 2]), "top corner");
        assert!(unique.contains(&[48, 100, -2]), "bottom edge midpoint");
        assert!(unique.contains(&[46, 102, -2]), "middle corner column");
        assert!(
            !unique.contains(&[48, 102, 0]),
            "the dig interior is not frame"
        );
        assert!(!unique.contains(&[45, 100, -2]), "outside the frame");
        assert_eq!(cells[0], [46, 100, -2]);
        assert_eq!(*cells.last().expect("cells"), [46, 104, -1]);
    }

    #[test]
    fn frame_place_list_skips_the_quarry_and_existing_frame() {
        let frame = Area::new([46, 100, -2], [50, 104, 2]).expect("a valid frame area");
        let cells = frame_cells(&frame);
        let quarry = [46, 100, -2];
        let existing = [[48, 100, -2]];
        let pending = frame_place_list(&cells, quarry, &existing);
        assert_eq!(pending.len(), 42);
        assert!(!pending.contains(&quarry));
        assert!(!pending.contains(&[48, 100, -2]));
    }

    #[test]
    fn frame_charges_all_or_nothing_at_fifteen_fe_per_cell() {
        assert_eq!(FRAME_COST_PER_BLOCK, 15);
        let pending: Vec<Pos> = (0..44).map(|i| [i, 100, 0]).collect();
        assert_eq!(frame_charge(0, &pending), None, "no FE builds none");
        assert_eq!(frame_charge(659, &pending), None);
        assert_eq!(frame_charge(660, &pending), Some(660));
        assert_eq!(frame_charge(0, &[]), Some(0));
    }

    #[test]
    fn placement_bounds_north_is_the_11x5x11_frame_with_9x9_interior() {
        let (dig, frame) = placement_bounds([60, 100, 0], Facing::North, -63)
            .expect("a north quarry bounds an area");
        assert_eq!(frame.min, [55, 100, 1]);
        assert_eq!(frame.max, [65, 104, 11]);
        assert_eq!(dig.min, [56, -63, 2]);
        assert_eq!(dig.max, [64, 99, 10]);
        assert_eq!(dig.len(), 9 * 163 * 9);
        assert!(dig.contains([60, -63, 6]), "the floor layer is dug");
        assert!(!dig.contains([60, -64, 6]), "below the floor is not dug");
        assert!(!dig.contains([60, 100, 6]), "the frame layer is not dug");
        assert_eq!(frame_cells(&frame).len(), 92);
    }

    #[test]
    fn placement_bounds_rotate_with_facing() {
        let (dig, frame) = placement_bounds([60, 100, 0], Facing::South, -63)
            .expect("a south quarry bounds an area");
        assert_eq!(frame.min, [55, 100, -11]);
        assert_eq!(frame.max, [65, 104, -1]);
        assert_eq!(dig.len(), 9 * 163 * 9);
        let (dig, frame) = placement_bounds([60, 100, 0], Facing::East, -63)
            .expect("an east quarry bounds an area");
        assert_eq!(frame.min, [49, 100, -5]);
        assert_eq!(frame.max, [59, 104, 5]);
        assert_eq!(dig.len(), 9 * 163 * 9);
        let (dig, frame) = placement_bounds([60, 100, 0], Facing::West, -63)
            .expect("a west quarry bounds an area");
        assert_eq!(frame.min, [61, 100, -5]);
        assert_eq!(frame.max, [71, 104, 5]);
        assert_eq!(dig.len(), 9 * 163 * 9);
        assert_eq!(placement_bounds([60, 100, 0], Facing::Up, -63), None);
        assert_eq!(placement_bounds([60, 100, 0], Facing::Down, -63), None);
    }

    #[test]
    fn an_area_rejects_inverted_bounds() {
        assert!(Area::new([1, 0, 0], [0, 0, 0]).is_err());
        assert!(Area::new([0, 1, 0], [0, 0, 0]).is_err());
        assert!(Area::new([0, 0, 1], [0, 0, 0]).is_err());
        assert!(Area::new([0, 0, 0], [0, 0, 0]).is_ok());
    }

    #[test]
    fn targets_serpentine_per_layer_from_the_top() {
        let area = Area::new([0, 0, 0], [1, 1, 1]).expect("a valid area");
        let got: Vec<[i32; 3]> = (0..area.len()).filter_map(|i| area.target(i)).collect();
        assert_eq!(
            got,
            vec![
                [1, 1, 1],
                [1, 1, 0],
                [0, 1, 0],
                [0, 1, 1],
                [0, 0, 1],
                [0, 0, 0],
                [1, 0, 0],
                [1, 0, 1],
            ]
        );
        assert_eq!(area.target(area.len()), None);
    }

    #[test]
    fn serpentine_starts_at_the_far_corner_on_odd_negative_layers() {
        let area = Area::new([56, -63, 2], [64, -63, 10]).expect("a valid area");
        assert_eq!(area.target(0), Some([64, -63, 2]));
        assert_eq!(area.target(1), Some([64, -63, 3]));
        assert_eq!(area.target(80), Some([56, -63, 10]));
    }

    #[test]
    fn every_target_is_unique_and_inside_the_area() {
        let area = Area::default_at([3, 64, 3], 1, 3);
        let mut seen = std::collections::HashSet::new();
        for index in 0..area.len() {
            let pos = area.target(index).expect("a target for every index");
            assert!(area.contains(pos), "{pos:?} is not inside the area");
            assert!(seen.insert(pos), "{pos:?} is visited twice");
        }
        assert_eq!(seen.len(), area.len());
    }

    #[test]
    fn break_costs_follow_the_no_enchantment_formula() {
        let plain = Enchantments::default();
        assert_eq!(break_cost_enchanted(1.5, &plain), Some(37));
        assert_eq!(break_cost_enchanted(3.0, &plain), Some(75));
        assert_eq!(break_cost_enchanted(0.0, &plain), Some(0));
        assert_eq!(break_cost_enchanted(f32::NAN, &plain), Some(0));
        assert_eq!(break_cost_enchanted(-1.0, &plain), None);
        assert_eq!(break_cost_enchanted(f32::INFINITY, &plain), None);
        assert_eq!(break_cost_enchanted(f32::NEG_INFINITY, &plain), None);
    }

    #[test]
    fn enchanted_costs_match_the_upstream_coefficients() {
        let stone = 1.5;
        let plain = Enchantments::default();
        assert_eq!(break_cost_enchanted(stone, &plain), Some(37));
        let eff5 = Enchantments {
            efficiency: 5,
            ..plain
        };
        assert_eq!(break_cost_enchanted(stone, &eff5), Some(187));
        let unb3 = Enchantments {
            unbreaking: 3,
            ..plain
        };
        assert_eq!(break_cost_enchanted(stone, &unb3), Some(9));
        let fort3 = Enchantments {
            fortune: 3,
            ..plain
        };
        assert_eq!(break_cost_enchanted(stone, &fort3), Some(150));
        let silk = Enchantments {
            silk_touch: true,
            ..plain
        };
        assert_eq!(break_cost_enchanted(stone, &silk), Some(150));
        let combined = Enchantments {
            efficiency: 5,
            unbreaking: 3,
            fortune: 3,
            silk_touch: false,
        };
        assert_eq!(break_cost_enchanted(stone, &combined), Some(187));
    }

    #[test]
    fn enchanted_cost_edges_clamp_and_saturate() {
        let plain = Enchantments::default();
        assert_eq!(break_cost_enchanted(f32::NAN, &plain), Some(0));
        assert_eq!(break_cost_enchanted(0.0, &plain), Some(0));
        assert_eq!(break_cost_enchanted(-1.0, &plain), None);
        assert_eq!(break_cost_enchanted(f32::INFINITY, &plain), None);
        let negative = Enchantments {
            efficiency: -2,
            unbreaking: -1,
            fortune: -1,
            silk_touch: false,
        };
        assert_eq!(break_cost_enchanted(1.5, &negative), Some(37));
        let huge = Enchantments {
            efficiency: 1000,
            ..plain
        };
        assert_eq!(break_cost_enchanted(1.5, &huge), Some(i32::MAX));
    }

    #[test]
    fn a_restored_buffer_is_clamped_to_what_its_enchantments_allow() {
        // The plain buffer is 10,000 FE; efficiency 5 multiplies it to 60,000
        // (upstream updateMaxEnergyWithEnchantment), so a carried amount over
        // either capacity is cut and a negative one reads as none.
        assert_eq!(restored_energy(5_000, 0), 5_000);
        assert_eq!(restored_energy(12_000, 0), MAX_ENERGY);
        assert_eq!(restored_energy(-3, 0), 0);
        assert_eq!(restored_energy(50_000, 5), 50_000);
        assert_eq!(restored_energy(70_000, 5), 60_000);
        assert_eq!(restored_energy(60_001, 5), 60_000);
    }

    #[test]
    fn capacity_multiplies_by_one_plus_efficiency() {
        assert_eq!(capacity_for(0), 10_000);
        assert_eq!(capacity_for(5), 60_000);
        assert_eq!(capacity_for(-3), 10_000);
        assert_eq!(capacity_for(i32::MAX), i32::MAX);
    }

    #[test]
    fn mining_takes_four_ticks_and_charges_the_break() {
        let area = Area::new([0, 0, 0], [0, 0, 0]).expect("a valid area");
        let mut machine = Mining {
            energy: MAX_ENERGY,
            ..Mining::default()
        };
        assert_eq!(tick(&mut machine, &area, Some(37)), Tick::Working);
        assert_eq!(tick(&mut machine, &area, Some(37)), Tick::Working);
        assert_eq!(tick(&mut machine, &area, Some(37)), Tick::Working);
        assert_eq!(machine.progress, MINE_TICKS - 1);
        assert_eq!(machine.energy, MAX_ENERGY);
        assert_eq!(
            tick(&mut machine, &area, Some(37)),
            Tick::Broke {
                pos: [0, 0, 0],
                cost: 37
            }
        );
        assert_eq!(machine.energy, MAX_ENERGY - 37);
        assert_eq!(machine.mined, 1);
        assert!(machine.finished);
        assert_eq!(tick(&mut machine, &area, Some(37)), Tick::Done);
    }

    #[test]
    fn mining_waits_without_energy_then_breaks_when_fed() {
        let area = Area::new([0, 0, 0], [0, 0, 0]).expect("a valid area");
        let mut machine = Mining {
            energy: 10,
            ..Mining::default()
        };
        for _ in 0..MINE_TICKS - 1 {
            assert_eq!(tick(&mut machine, &area, Some(37)), Tick::Working);
        }
        assert_eq!(tick(&mut machine, &area, Some(37)), Tick::NoEnergy);
        assert_eq!(machine.progress, MINE_TICKS - 1);
        assert_eq!(machine.energy, 10);
        machine.energy = 50;
        assert_eq!(
            tick(&mut machine, &area, Some(37)),
            Tick::Broke {
                pos: [0, 0, 0],
                cost: 37
            }
        );
        assert_eq!(machine.energy, 13);
    }

    #[test]
    fn unbreakable_or_empty_targets_are_skipped() {
        let area = Area::new([0, 0, 0], [1, 0, 0]).expect("a valid area");
        let mut machine = Mining::default();
        assert_eq!(tick(&mut machine, &area, None), Tick::Skipped);
        assert_eq!(machine.skipped, 1);
        assert_eq!(machine.cursor, 1);
        assert_eq!(machine.progress, 0);
        assert_eq!(
            tick(&mut machine, &area, Some(37)),
            Tick::Working,
            "the next target starts its own four ticks"
        );
    }

    #[test]
    fn the_machine_finishes_after_the_last_target() {
        let area = Area::new([0, 0, 0], [0, 0, 0]).expect("a valid area");
        let mut machine = Mining::default();
        for _ in 0..MINE_TICKS {
            tick(&mut machine, &area, Some(0));
        }
        assert!(machine.finished);
        assert_eq!(machine.cursor, 1);
        assert_eq!(tick(&mut machine, &area, Some(0)), Tick::Done);
        assert_eq!(machine.mined, 1);
    }

    #[test]
    fn the_working_flag_follows_upstreams_waiting_threshold() {
        // Upstream `waiting()`: WAITING -> BREAK_INSIDE_FRAME only when
        // getEnergy() > getMaxEnergy()/200 (0.5 %), strictly greater.
        assert_eq!(start_threshold(MAX_ENERGY), 50);
        assert_eq!(start_threshold(60_000), 300);
        let mut machine = Mining::default();
        assert!(
            !working_state(&machine),
            "a fresh quarry waits, like upstream's WAITING state"
        );
        machine.energy = 50;
        mark_started(&mut machine, MAX_ENERGY);
        assert!(
            !working_state(&machine),
            "exactly 0.5 % does not leave WAITING"
        );
        machine.energy = 51;
        mark_started(&mut machine, MAX_ENERGY);
        assert!(working_state(&machine));
    }

    #[test]
    fn a_started_quarry_keeps_working_without_energy_until_it_finishes() {
        let mut machine = Mining {
            energy: 74,
            ..Mining::default()
        };
        mark_started(&mut machine, MAX_ENERGY);
        assert!(working_state(&machine));
        machine.energy = 0;
        assert!(
            working_state(&machine),
            "an active dig waiting for FE stays working upstream"
        );
        machine.finished = true;
        assert!(!working_state(&machine), "FINISHED is not working");
    }

    #[test]
    fn drop_plan_merges_then_uses_empty_slots() {
        let slots = vec![
            Some(Stack::new("minecraft:cobblestone", 60, 0)),
            None,
            Some(Stack::new("minecraft:dirt", 1, 0)),
        ];
        let drop = Stack::new("minecraft:cobblestone", 10, 0);
        assert_eq!(drop_plan(&slots, &drop, 64), vec![(0, 4), (1, 6)]);
    }

    #[test]
    fn drop_plan_leaves_overflow_out_of_a_full_inventory() {
        let slots = vec![Some(Stack::new("minecraft:cobblestone", 64, 0))];
        let drop = Stack::new("minecraft:cobblestone", 3, 0);
        assert_eq!(drop_plan(&slots, &drop, 64), Vec::new());
    }

    #[test]
    fn drop_plan_does_not_merge_stacks_with_other_damage() {
        let slots = vec![Some(Stack::new("minecraft:iron_pickaxe", 1, 1)), None];
        let drop = Stack::new("minecraft:iron_pickaxe", 1, 2);
        assert_eq!(drop_plan(&slots, &drop, 1), vec![(1, 1)]);
    }

    fn rights() -> Rights {
        Rights {
            op: false,
            may_build: true,
            inside_border: true,
            dedicated: false,
            spawn_protection: 0,
            spawn: Some([0, 64, 0]),
            in_overworld: true,
        }
    }

    #[test]
    fn an_unprotected_target_may_be_mined() {
        assert!(may_mine([1000, 64, 1000], &rights()));
    }

    #[test]
    fn a_dedicated_servers_spawn_protection_refuses_a_target() {
        let mut server = rights();
        server.dedicated = true;
        server.spawn_protection = 16;
        assert!(!may_mine([4, 60, 4], &server), "inside the radius");
        assert!(may_mine([17, 60, 17], &server), "one block outside");
        let mut op = server;
        op.op = true;
        assert!(may_mine([4, 60, 4], &op), "an operator is exempt");
        let mut off = server;
        off.spawn_protection = 0;
        assert!(may_mine([4, 60, 4], &off), "protection off");
        let mut nether = server;
        nether.in_overworld = false;
        assert!(may_mine([4, 60, 4], &nether), "another dimension");
        let mut border = server;
        border.inside_border = false;
        assert!(!may_mine([100, 60, 100], &border), "outside the border");
    }

    #[test]
    fn the_spawn_protection_radius_is_the_servers_own() {
        assert_eq!(spawn_protection_from("spawn-protection=8\n"), 8);
        assert_eq!(spawn_protection_from("spawn-protection=0\n"), 0);
        assert_eq!(
            spawn_protection_from("spawn-protection=abc\n"),
            VANILLA_SPAWN_PROTECTION
        );
        assert_eq!(
            spawn_protection_from("max-players=20\n"),
            VANILLA_SPAWN_PROTECTION
        );
    }

    #[test]
    fn an_inspection_needs_an_operator_reach_or_the_same_block() {
        assert!(may_inspect(true, false, f64::MAX), "an operator");
        assert!(may_inspect(false, true, 7.0), "a player in reach");
        assert!(!may_inspect(false, true, 8.5), "out of reach");
        assert!(!may_inspect(false, false, 1.0), "another level");
    }

    #[test]
    fn one_tick_examines_at_most_the_budget() {
        let mut examined = Examined::new();
        let mut allowed = 0;
        while examined.try_one() {
            allowed += 1;
        }
        assert_eq!(allowed, MAX_EXAMINED_PER_TICK);
        assert!(!examined.try_one(), "the budget never grows");
    }

    fn fluid_set(cells: &[Pos]) -> impl Fn(Pos) -> bool + '_ {
        move |pos| cells.contains(&pos)
    }

    #[test]
    fn pump_chain_floods_connected_fluid_without_going_down() {
        // The frame around a 3x3 dig: the chain's XZ bounds are the frame's.
        let frame = Area::new([0, 10, 0], [4, 14, 4]).expect("a valid frame");
        let fluid = [
            [2, 10, 2], // start
            [2, 10, 3], // +Z
            [2, 10, 1], // -Z
            [2, 11, 3], // +Y from a fluid cell
            [2, 9, 2],  // below the start: the chain never expands DOWN
            [6, 10, 2], // outside the frame's XZ bounds
            [2, 12, 3], // above max_y
        ];
        let chain = pump_chain(&frame, [2, 10, 2], 11, fluid_set(&fluid));
        assert_eq!(chain.len(), 4, "chain: {chain:?}");
        assert!(chain.contains(&[2, 10, 2]));
        assert!(chain.contains(&[2, 10, 3]));
        assert!(chain.contains(&[2, 10, 1]));
        assert!(chain.contains(&[2, 11, 3]));
        assert!(!chain.contains(&[2, 9, 2]), "no DOWN direction");
        assert!(!chain.contains(&[6, 10, 2]), "outside the area's XZ");
        assert!(!chain.contains(&[2, 12, 3]), "above max_y");
    }

    #[test]
    fn pump_chain_is_bounded_by_the_action_cap() {
        let frame = Area::new([0, 0, 0], [100, 0, 10]).expect("a wide frame");
        let chain = pump_chain(&frame, [50, 0, 5], 0, |p| {
            (0..=100).contains(&p[0]) && (0..=10).contains(&p[2]) && p[1] == 0
        });
        assert_eq!(chain.len(), MAX_PUMP_CHAIN);
    }

    #[test]
    fn pump_edges_are_the_frame_perimeter_neighbours() {
        let frame = Area::new([0, 10, 0], [4, 14, 4]).expect("a valid frame");
        let edges = pump_edges(&frame, [1, 10, 1]);
        assert_eq!(edges.len(), 5, "edges: {edges:?}");
        for expected in [[0, 10, 0], [0, 10, 1], [0, 10, 2], [1, 10, 0], [2, 10, 0]] {
            assert!(
                edges.contains(&expected),
                "missing {expected:?} in {edges:?}"
            );
        }
        assert!(pump_edges(&frame, [2, 10, 2]).is_empty(), "interior cell");
    }

    #[test]
    fn pump_plan_costs_125_fe_a_cell() {
        let plan = PumpPlan {
            chain: vec![[0, 0, 0]; 10],
            edges: vec![[1, 0, 0]],
        };
        assert_eq!(plan.cost(), Some(1375));
        assert_eq!(PumpPlan::default().cost(), Some(0));
    }

    #[test]
    fn a_chain_drained_edge_is_charged_once() {
        // Upstream drains a chain cell before it checks that cell's edges, so
        // an edge that is itself a chain cell is never charged again; its
        // HashSet order can still charge it twice. The plan keeps it out.
        let plan = PumpPlan::new(vec![[340, 99, 0], [341, 99, 0]], vec![[341, 99, 0]]);
        assert_eq!(plan.chain, vec![[340, 99, 0], [341, 99, 0]]);
        assert!(plan.edges.is_empty(), "edges: {:?}", plan.edges);
        assert_eq!(plan.cost(), Some(250), "2 charged cells");
    }

    #[test]
    fn an_edge_outside_the_chain_is_kept_once() {
        let plan = PumpPlan::new(vec![[0, 0, 0]], vec![[1, 0, 0], [1, 0, 0], [0, 0, 1]]);
        assert_eq!(plan.edges, vec![[1, 0, 0], [0, 0, 1]], "deduped, in order");
        assert_eq!(plan.cost(), Some(375), "1 chain + 2 edges");
    }

    #[test]
    fn pumping_charges_advances_and_counts() {
        let area = Area::new([0, 0, 0], [2, 0, 0]).expect("a valid area");
        let plan = PumpPlan {
            chain: vec![[0, 0, 0], [1, 0, 0]],
            edges: vec![[0, 0, 1]],
        };
        let mut machine = Mining {
            energy: 1000,
            ..Mining::default()
        };
        assert_eq!(pump(&mut machine, &area, &plan), Some(375));
        assert_eq!(machine.energy, 625);
        assert_eq!(machine.cursor, 1);
        assert_eq!(machine.pumped, 2);
        let mut poor = Mining {
            energy: 100,
            ..Mining::default()
        };
        assert_eq!(pump(&mut poor, &area, &plan), None);
        assert_eq!(
            poor,
            Mining {
                energy: 100,
                ..Mining::default()
            },
            "nothing changes without the FE"
        );
    }

    #[test]
    fn a_tank_keeps_one_fluid_and_clamps_to_its_capacity() {
        let mut tank = Tank::default();
        assert_eq!(fill_tank(&mut tank, "minecraft:water", 1000, 16000), 1000);
        assert_eq!(tank.amount, 1000);
        assert_eq!(fill_tank(&mut tank, "minecraft:water", 500, 16000), 500);
        assert_eq!(tank.amount, 1500);
        assert_eq!(
            fill_tank(&mut tank, "minecraft:lava", 1000, 16000),
            0,
            "one fluid per tank"
        );
        assert_eq!(tank.fluid.as_deref(), Some("minecraft:water"));
        assert_eq!(fill_tank(&mut tank, "minecraft:water", 20000, 16000), 14500);
        assert_eq!(tank.amount, 16000);
    }

    #[test]
    fn a_tank_drains_no_more_than_it_holds() {
        // The cauldron leg: an empty water cauldron takes exactly 1000 mB
        // (its three thirds), so a 2000 mB tank keeps 1000 mB of water; a
        // full cauldron takes nothing and the tank is untouched; an emptied
        // tank forgets its fluid so another one can fill it.
        let mut tank = Tank {
            fluid: Some("minecraft:water".to_owned()),
            amount: 2000,
        };
        assert_eq!(drain_tank(&mut tank, 1000), 1000);
        assert_eq!(
            tank,
            Tank {
                fluid: Some("minecraft:water".to_owned()),
                amount: 1000,
            }
        );
        assert_eq!(
            drain_tank(&mut tank, 5000),
            1000,
            "never more than it holds"
        );
        assert_eq!(tank, Tank::default(), "an emptied tank forgets its fluid");
        assert_eq!(drain_tank(&mut tank, 1000), 0);
        assert_eq!(drain_tank(&mut tank, -5), 0, "a negative ask takes nothing");
    }

    #[test]
    fn a_tank_summary_names_its_contents_or_says_empty() {
        let water = Tank {
            fluid: Some("minecraft:water".to_owned()),
            amount: 1000,
        };
        assert_eq!(tank_summary(&water), "1000 mB minecraft:water");
        assert_eq!(tank_summary(&Tank::default()), "empty");
        assert_eq!(
            tank_summary(&Tank {
                fluid: Some("minecraft:water".to_owned()),
                amount: 0,
            }),
            "empty",
            "a zero amount is no contents"
        );
    }

    #[test]
    fn the_bedrock_module_costs_upstreams_unbreakable_formula() {
        // 200 x breakBlockBase(25) x (efficiency + 1).
        assert_eq!(bedrock_cost(0), 5000);
        assert_eq!(bedrock_cost(1), 10000);
        assert_eq!(bedrock_cost(5), 30000);
        assert_eq!(
            bedrock_cost(-3),
            5000,
            "a negative level clamps like the other formulas"
        );
    }

    #[test]
    fn bedrock_is_removable_only_in_upstreams_windows() {
        // Overworld, min_y -64: only the five layers above the bottom window.
        assert!(!bedrock_removable(-64, -64, "minecraft:overworld"));
        assert!(bedrock_removable(-63, -64, "minecraft:overworld"));
        assert!(bedrock_removable(-60, -64, "minecraft:overworld"));
        assert!(!bedrock_removable(-59, -64, "minecraft:overworld"));
        // Nether, min_y 0: the default config also needs 122 < y < 127, so the
        // bottom window (1..4) is excluded and nothing is removable by default.
        for y in [1, 2, 4, 123, 126, 127, 128] {
            assert!(
                !bedrock_removable(y, 0, "minecraft:the_nether"),
                "y {y} in the nether"
            );
        }
        // A dimension whose bottom sits just below the top window shows both
        // conditions applying together.
        assert!(bedrock_removable(124, 120, "minecraft:the_nether"));
    }

    #[test]
    fn removing_bedrock_charges_all_or_nothing_and_counts_it() {
        let area = Area::new([0, -61, 0], [0, -61, 0]).expect("a one-block area");
        let mut machine = Mining {
            energy: 4999,
            ..Mining::default()
        };
        assert_eq!(remove_bedrock(&mut machine, &area, 5000), None);
        assert_eq!(
            machine,
            Mining {
                energy: 4999,
                ..Mining::default()
            },
            "nothing changes without the FE"
        );
        machine.energy = 5000;
        assert_eq!(remove_bedrock(&mut machine, &area, 5000), Some(5000));
        assert_eq!(machine.energy, 0);
        assert_eq!(machine.mined, 1);
        assert!(machine.finished);
    }

    #[test]
    fn repeat_count_is_one_plus_the_module_stack() {
        assert_eq!(repeat_count(0), 1, "no module is the plain single action");
        assert_eq!(repeat_count(1), 2);
        assert_eq!(repeat_count(5), 6);
        assert_eq!(repeat_count(-3), 1, "a negative stack clamps to none");
        assert_eq!(repeat_count(i32::MAX), MAX_REPEAT_STACK + 1);
    }

    #[test]
    fn repeats_allow_one_extra_action_per_stack_within_the_area() {
        let area = Area::new([0, 0, 0], [9, 0, 0]).expect("a ten-block area");
        let mut none = Repeats::new(0);
        assert!(!none.take(&area, 0), "no module grants no extra action");
        let mut one = Repeats::new(1);
        assert!(one.take(&area, 1), "a stack of one is one extra action");
        assert!(!one.take(&area, 2), "and only one");
        let mut many = Repeats::new(5);
        let mut extra = 0;
        while many.take(&area, 3) {
            extra += 1;
        }
        assert_eq!(extra, 5, "a stack of five is five extra actions");
    }

    #[test]
    fn a_repeat_never_passes_a_finished_area() {
        let area = Area::new([0, 0, 0], [0, 0, 0]).expect("a one-block area");
        let mut repeats = Repeats::new(5);
        assert!(repeats.take(&area, 0));
        assert!(
            !repeats.take(&area, area.len()),
            "past the end, even with budget left"
        );
    }

    #[test]
    fn a_filter_matches_only_its_listed_items() {
        let filter = Filter::new(["minecraft:cobblestone", "minecraft:dirt"]);
        assert!(filter.contains("minecraft:cobblestone"));
        assert!(filter.contains("minecraft:dirt"));
        assert!(!filter.contains("minecraft:stone"));
        assert!(filter.keeps("minecraft:stone"), "an unlisted drop is kept");
        assert!(
            !filter.keeps("minecraft:cobblestone"),
            "a listed drop is voided"
        );
        assert_eq!(filter.len(), 2);
    }

    #[test]
    fn toggling_an_item_adds_then_removes_it() {
        let mut filter = Filter::default();
        assert!(filter.toggle("minecraft:cobblestone"), "first toggle adds");
        assert!(filter.contains("minecraft:cobblestone"));
        assert!(
            !filter.toggle("minecraft:cobblestone"),
            "second toggle removes"
        );
        assert!(filter.is_empty());
        assert!(filter.toggle("minecraft:dirt"));
        assert!(filter.toggle("minecraft:cobblestone"));
        assert_eq!(filter.len(), 2, "one entry per id");
        assert_eq!(
            filter.ids().join(","),
            "minecraft:dirt,minecraft:cobblestone"
        );
    }

    #[test]
    fn the_filter_holds_at_most_the_upstream_gui_rows() {
        let mut filter = Filter::default();
        for i in 0..MAX_FILTER_ITEMS {
            assert!(filter.toggle(&format!("minecraft:test_{i}")), "{i}");
        }
        assert_eq!(filter.len(), MAX_FILTER_ITEMS);
        assert!(
            !filter.toggle("minecraft:one_too_many"),
            "an absent id is refused at the cap"
        );
        assert_eq!(filter.len(), MAX_FILTER_ITEMS);
        assert!(
            !filter.toggle("minecraft:test_0"),
            "a present id still toggles off at the cap"
        );
        assert_eq!(filter.len(), MAX_FILTER_ITEMS - 1);
    }

    #[test]
    fn a_filtered_drop_is_voided_and_others_kept() {
        let mut filter = Filter::default();
        filter.toggle("minecraft:cobblestone");
        let drops = [
            "minecraft:cobblestone",
            "minecraft:dirt",
            "minecraft:cobblestone",
        ];
        let kept: Vec<&str> = drops.into_iter().filter(|id| filter.keeps(id)).collect();
        assert_eq!(
            kept,
            ["minecraft:dirt"],
            "the two cobblestone drops are voided"
        );
    }

    #[test]
    fn sweep_positions_are_the_multiples_of_three() {
        assert!(sweep_position([0, 0, 0]));
        assert!(sweep_position([102, 99, 0]));
        assert!(sweep_position([-3, 5, 9]));
        assert!(!sweep_position([1, 0, 0]));
        assert!(!sweep_position([0, 0, 2]));
        assert!(!sweep_position([-1, 0, 0]));
    }

    #[test]
    fn the_sweep_needs_energy_and_a_multiple_of_three() {
        assert!(sweeps(1, [0, 0, 0]));
        assert!(sweeps(10_000, [102, 99, 0]));
        assert!(
            !sweeps(0, [0, 0, 0]),
            "no FE, no action: upstream returns first"
        );
        assert!(!sweeps(-37, [0, 0, 0]));
        assert!(!sweeps(1000, [1, 0, 0]));
    }

    #[test]
    fn a_merged_orb_is_worth_its_value_per_count() {
        assert_eq!(orb_points(Orb { value: 5, count: 1 }), 5);
        assert_eq!(orb_points(Orb { value: 3, count: 4 }), 12);
        assert_eq!(
            orb_points(Orb {
                value: -2,
                count: 3
            }),
            -6
        );
    }

    #[test]
    fn a_sweep_adds_up_every_orb() {
        assert_eq!(sweep_points(&[]), 0);
        let orbs = [Orb { value: 3, count: 1 }, Orb { value: 1, count: 2 }];
        assert_eq!(sweep_points(&orbs), 5);
    }

    #[test]
    fn stored_experience_saturates_and_never_goes_negative() {
        assert_eq!(add_exp(0, 5), 5);
        assert_eq!(add_exp(5, 7), 12);
        assert_eq!(add_exp(i32::MAX, 5), i32::MAX);
        assert_eq!(add_exp(5, -10), 0);
    }

    #[test]
    fn a_falling_blocks_carried_state_names_its_block() {
        // A default state is saved as the bare block name.
        assert_eq!(
            carried_block_id(CarriedState::Named("minecraft:stone")),
            Some("minecraft:stone")
        );
        // 26.3 writes a compound with `id` (and `properties`).
        assert_eq!(
            carried_block_id(CarriedState::Compound {
                modern: Some("minecraft:oak_slab"),
                legacy: None,
            }),
            Some("minecraft:oak_slab")
        );
        // A legacy 1.21 save writes `Name`.
        assert_eq!(
            carried_block_id(CarriedState::Compound {
                modern: None,
                legacy: Some("minecraft:dirt"),
            }),
            Some("minecraft:dirt")
        );
        // Both keys: the legacy `Name` wins, as the game's own reader tries it first.
        assert_eq!(
            carried_block_id(CarriedState::Compound {
                modern: Some("minecraft:stone"),
                legacy: Some("minecraft:dirt"),
            }),
            Some("minecraft:dirt")
        );
        // Neither key: nothing to resolve.
        assert_eq!(
            carried_block_id(CarriedState::Compound {
                modern: None,
                legacy: None,
            }),
            None
        );
    }

    #[test]
    fn a_drop_that_fits_is_stored_whole() {
        let empty = [None, None];
        assert!(stores_whole(
            &empty,
            &Stack::new("minecraft:diamond", 3, 0),
            64
        ));
        // a merge into an existing partial stack plus a fresh slot
        let slots = [
            Some(Stack::new("minecraft:diamond", 60, 0)),
            None,
            Some(Stack::new("minecraft:dirt", 64, 0)),
        ];
        assert!(stores_whole(
            &slots,
            &Stack::new("minecraft:diamond", 9, 0),
            64
        ));
    }

    #[test]
    fn a_drop_a_full_inventory_cannot_hold_is_not_stored_whole() {
        let full = [
            Some(Stack::new("minecraft:cobblestone", 64, 0)),
            Some(Stack::new("minecraft:dirt", 64, 0)),
        ];
        assert!(!stores_whole(
            &full,
            &Stack::new("minecraft:diamond", 1, 0),
            64
        ));
        // a partial merge is not whole either
        let partial = [
            Some(Stack::new("minecraft:diamond", 62, 0)),
            Some(Stack::new("minecraft:dirt", 64, 0)),
        ];
        assert!(!stores_whole(
            &partial,
            &Stack::new("minecraft:diamond", 3, 0),
            64
        ));
        assert!(stores_whole(
            &partial,
            &Stack::new("minecraft:diamond", 2, 0),
            64
        ));
    }

    #[test]
    fn an_empty_drop_is_never_stored_whole() {
        assert!(!stores_whole(
            &[None],
            &Stack::new("minecraft:diamond", 0, 0),
            64
        ));
    }

    #[test]
    fn a_cart_moves_only_when_its_whole_contents_fit() {
        let diamonds = SweepDrop {
            stack: Stack::new("minecraft:diamond", 3, 0),
            max_stack: 64,
        };
        // One stack lands in the first empty slot.
        assert_eq!(
            minecart_plan(&[None, None], std::slice::from_ref(&diamonds)),
            Some(vec![Some(Stack::new("minecraft:diamond", 3, 0)), None])
        );
        // An empty cart always moves, even with a full inventory.
        let full = [
            Some(Stack::new("minecraft:iron_ingot", 64, 0)),
            Some(Stack::new("minecraft:iron_ingot", 64, 0)),
        ];
        assert_eq!(minecart_plan(&full, &[]), Some(full.to_vec()));
        // A full inventory refuses a cart carrying anything.
        assert_eq!(minecart_plan(&full, std::slice::from_ref(&diamonds)), None);
        // Two drops: the second one leaving no room refuses the whole cart.
        let two = [
            SweepDrop {
                stack: Stack::new("minecraft:diamond", 32, 0),
                max_stack: 64,
            },
            SweepDrop {
                stack: Stack::new("minecraft:emerald", 32, 0),
                max_stack: 64,
            },
        ];
        assert_eq!(minecart_plan(&[None], &two), None);
        // ... while two empty slots hold both.
        assert_eq!(
            minecart_plan(&[None, None], &two),
            Some(vec![
                Some(Stack::new("minecraft:diamond", 32, 0)),
                Some(Stack::new("minecraft:emerald", 32, 0))
            ])
        );
        // A damaged stack never merges with an undamaged one.
        let damaged = SweepDrop {
            stack: Stack::new("minecraft:diamond_sword", 1, 7),
            max_stack: 1,
        };
        assert_eq!(
            minecart_plan(
                &[Some(Stack::new("minecraft:diamond_sword", 1, 0))],
                &[damaged]
            ),
            None
        );
        // A merge into a partial stack plus a fresh slot fits.
        assert_eq!(
            minecart_plan(
                &[Some(Stack::new("minecraft:diamond", 60, 0)), None],
                &[SweepDrop {
                    stack: Stack::new("minecraft:diamond", 9, 0),
                    max_stack: 64,
                }]
            ),
            Some(vec![
                Some(Stack::new("minecraft:diamond", 64, 0)),
                Some(Stack::new("minecraft:diamond", 5, 0))
            ])
        );
    }

    #[test]
    fn the_minecart_sweep_needs_the_flag_energy_and_a_multiple_of_three() {
        assert!(removes_minecarts(1, [0, 0, 0], true));
        assert!(removes_minecarts(10_000, [102, 99, 0], true));
        assert!(!removes_minecarts(1, [0, 0, 0], false));
        assert!(!removes_minecarts(0, [0, 0, 0], true));
        assert!(!removes_minecarts(-37, [0, 0, 0], true));
        assert!(!removes_minecarts(1000, [1, 0, 0], true));
        assert!(!removes_minecarts(1000, [0, 0, 2], true));
    }

    #[test]
    fn the_screen_places_the_nine_slots_on_upstreams_module_grid() {
        // Upstream ModuleContainer: x = 44 + (i % 5) * 18, y = 27 + (i / 5) * 18.
        assert_eq!(screen_slot(0), Some([44.0, 27.0]));
        assert_eq!(screen_slot(4), Some([116.0, 27.0]));
        assert_eq!(screen_slot(5), Some([44.0, 45.0]));
        assert_eq!(screen_slot(8), Some([98.0, 45.0]));
        assert_eq!(screen_slot(9), None);
    }

    #[test]
    fn the_push_budget_stops_after_four_transfers() {
        // Upstream MachineStorage.MAX_TRANSFER = 4. Its own check is
        // `if (count++ > MAX_TRANSFER)`, which lets a sixth transfer through;
        // the port applies the constant's stated cap and records the
        // off-by-one (notes.md).
        let mut transfers = Transfers::new();
        assert_eq!(transfers.done(), 0);
        assert!(transfers.open());
        transfers.record();
        assert!(transfers.open(), "the first push leaves room");
        transfers.record();
        assert!(transfers.open(), "the second push leaves room");
        transfers.record();
        assert!(transfers.open(), "the third push leaves room");
        transfers.record();
        assert!(!transfers.open(), "the fourth push spends the budget");
        assert_eq!(transfers.done(), MAX_TRANSFER);
    }

    #[test]
    fn the_push_faces_follow_upstreams_direction_order() {
        // MachineStorage.passItems: {SOUTH, WEST, NORTH, EAST, DOWN, UP}.
        assert_eq!(
            PUSH_FACES,
            [
                Facing::South,
                Facing::West,
                Facing::North,
                Facing::East,
                Facing::Down,
                Facing::Up,
            ]
        );
        assert_eq!(Facing::South.offset(), [0, 0, 1]);
        assert_eq!(Facing::West.offset(), [-1, 0, 0]);
        assert_eq!(Facing::North.offset(), [0, 0, -1]);
        assert_eq!(Facing::East.offset(), [1, 0, 0]);
        assert_eq!(Facing::Down.offset(), [0, -1, 0]);
        assert_eq!(Facing::Up.offset(), [0, 1, 0]);
    }

    #[test]
    fn a_serialized_state_exposes_exactly_its_properties() {
        // `/setblock`'s own spelling: block, then each property in name order.
        let slab = "minecraft:oak_slab[waterlogged=true,type=bottom]";
        assert_eq!(state_property(slab, "waterlogged"), Some("true"));
        assert_eq!(state_property(slab, "type"), Some("bottom"));
        assert_eq!(
            state_property(slab, "facing"),
            None,
            "a property the state does not carry is none"
        );
        assert_eq!(
            state_property("minecraft:stone", "waterlogged"),
            None,
            "a state with no properties carries none"
        );
        assert_eq!(
            state_property("[waterlogged=false]", "waterlogged"),
            Some("false")
        );
        // The name is matched exactly, never as a suffix of another property.
        assert_eq!(state_property("[horizontal_facing=east]", "facing"), None);
        assert_eq!(state_property("[facing=east]", "facing"), Some("east"));
    }

    #[test]
    fn a_waterlogged_cell_is_picked_up_and_other_fluids_take_the_replacement() {
        // Upstream `removeFluidAt`: a BucketPickup (a waterlogged block) is picked
        // up with a bucket and the block stays; a liquid source stores its fluid
        // and takes the replacement state; anything else takes the replacement.
        assert_eq!(
            fluid_removal("[waterlogged=true]", false),
            FluidRemoval::Bucket,
            "a waterlogged block is a BucketPickup whatever its fluid's source flag"
        );
        assert_eq!(
            fluid_removal("[waterlogged=true]", true),
            FluidRemoval::Bucket
        );
        assert_eq!(
            fluid_removal("[waterlogged=false]", true),
            FluidRemoval::Bucket,
            "upstream checks LiquidBlock by class first, and a waterlogged block is never one: \
             the BucketPickup branch wins even beside a source flag"
        );
        assert_eq!(fluid_removal("[level=0]", true), FluidRemoval::Liquid);
        assert_eq!(
            fluid_removal("[level=7]", false),
            FluidRemoval::Other,
            "a flowing fluid is set to the replacement without storing"
        );
        assert_eq!(fluid_removal("", false), FluidRemoval::Other);
    }

    #[test]
    fn a_dry_waterlogged_block_is_still_a_bucket_pickup() {
        // Upstream `removeFluidAt` branches on the block class, not on the
        // property value: a SimpleWaterloggedBlock is a BucketPickup even once
        // its water is gone, and `pickupBlock` then answers nothing without
        // writing any replacement state. The pump's frame-edge pass runs after
        // the chain already un-waterlogged the cell, so writing the damming
        // state there would replace a block upstream leaves alone.
        assert_eq!(
            fluid_removal("[waterlogged=false]", false),
            FluidRemoval::Bucket,
            "a dry waterlogged block is still a BucketPickup"
        );
        assert_eq!(
            fluid_removal("[waterlogged=false,type=bottom]", false),
            FluidRemoval::Bucket
        );
    }

    #[test]
    fn the_frame_and_the_generator_are_skipped_as_push_targets() {
        // Upstream MachineStorage.cantBeStorage names the frame and the
        // generator block; air is skipped by the caller's isAir.
        assert!(push_skips(
            Some("quarryplus:frame"),
            "quarryplus:frame",
            "quarryplus:creative_generator"
        ));
        assert!(push_skips(
            Some("quarryplus:creative_generator"),
            "quarryplus:frame",
            "quarryplus:creative_generator"
        ));
        assert!(push_skips(
            None,
            "quarryplus:frame",
            "quarryplus:creative_generator"
        ));
        assert!(!push_skips(
            Some("minecraft:chest"),
            "quarryplus:frame",
            "quarryplus:creative_generator"
        ));
        assert!(!push_skips(
            Some("minecraft:hopper"),
            "quarryplus:frame",
            "quarryplus:creative_generator"
        ));
    }

    #[test]
    fn chunk_directions_follow_upstreams_angle_rule() {
        // Upstream `ChunkMarkerBlock.setPlacedBy`: angle = inRange(headYaw, 0, 360),
        // z positive under 90 or from 270, x positive past 180.
        use AxisDir::{Negative, Positive};
        assert_eq!(chunk_directions(0.0), (Negative, Positive));
        assert_eq!(chunk_directions(89.9), (Negative, Positive));
        assert_eq!(chunk_directions(90.0), (Negative, Negative));
        assert_eq!(chunk_directions(180.0), (Negative, Negative));
        assert_eq!(chunk_directions(181.0), (Positive, Negative));
        assert_eq!(chunk_directions(270.0), (Positive, Positive));
        assert_eq!(chunk_directions(359.9), (Positive, Positive));
        // Negative and over-turned yaws are normalised into 0..360.
        assert_eq!(chunk_directions(-90.0), (Positive, Positive));
        assert_eq!(chunk_directions(450.0), (Negative, Negative));
    }

    #[test]
    fn chunk_bounds_init_is_one_chunk_each_way_at_the_marker_height() {
        let bounds = ChunkBounds::init([100, 64, -3], AxisDir::Positive, AxisDir::Negative);
        assert_eq!(
            bounds.size, CHUNK_SIZE,
            "upstream's size field starts at 16"
        );
        assert_eq!(
            (bounds.min_y, bounds.max_y),
            (64, 64),
            "init sets Y to the marker"
        );
        let (min, max) = bounds.link_box([100, 64, -3]);
        assert_eq!(min, [100, 64, -20]);
        assert_eq!(max, [117, 64, -3]);
    }

    #[test]
    fn chunk_bounds_set_orders_and_clamps() {
        let mut bounds = ChunkBounds::init([0, 10, 0], AxisDir::Positive, AxisDir::Positive);
        bounds.set(4, 102, 98, -64, 320);
        assert_eq!((bounds.size, bounds.min_y, bounds.max_y), (4, 98, 102));
        bounds.set(-5, -100, 400, -64, 320);
        assert_eq!(bounds.size, 0, "a negative size clamps to none");
        assert_eq!(
            (bounds.min_y, bounds.max_y),
            (-64, 320),
            "Y clamps to the build height"
        );
        bounds.set(MAX_CHUNK_SIZE + 1, 0, 0, -64, 320);
        assert_eq!(bounds.size, MAX_CHUNK_SIZE);
    }

    #[test]
    fn a_chunk_markers_chunk_rectangle_covers_its_box() {
        let bounds = ChunkBounds::init([440, 100, 0], AxisDir::Negative, AxisDir::Negative);
        let (min, max) = bounds.link_box([440, 100, 0]);
        assert_eq!(min, [423, 100, -17]);
        assert_eq!(max, [440, 100, 0]);
        let chunks = bounds.chunks([440, 100, 0]);
        assert_eq!(chunks.min, [26, -2], "floor division, never truncation");
        assert_eq!(chunks.max, [27, 0]);
        assert_eq!(chunks.len(), 2 * 3);
        assert_eq!(chunks.display(), "[26..27] x [-2..0]");
    }

    #[test]
    fn a_chunk_markers_dig_interior_is_the_inside_of_its_box() {
        let mut bounds = ChunkBounds::init([440, 100, 0], AxisDir::Negative, AxisDir::Negative);
        bounds.set(4, 98, 102, -64, 320);
        let (min, max) = bounds.link_box([440, 100, 0]);
        assert_eq!((min, max), ([435, 98, -5], [440, 102, 0]));
        let dig = dig_interior(min, max).expect("a 6 x 6 x 5 box has an interior");
        assert_eq!(dig.min, [436, 98, -4]);
        assert_eq!(dig.max, [439, 101, -1]);
        assert_eq!(dig.len(), 64);
    }

    #[test]
    fn the_adv_search_cost_is_one_and_a_quarter_fe_per_y() {
        // Upstream `AdvQuarryEntity.breakBlock`: `searchBase * ONE_FE * y`
        // with `searchBase` 1.25 FE. Java's `(long)` cast on the double
        // truncates it to 1 FE per Y; this port keeps the configured 1.25
        // (recorded as an upstream defect fixed).
        assert_eq!(search_cost(0), 0);
        assert_eq!(search_cost(4), 5);
        assert_eq!(search_cost(99), 123);
        assert_eq!(search_cost(-5), 0, "a negative Y never refunds energy");
    }

    #[test]
    fn the_adv_break_cost_uses_the_thirty_fe_base() {
        let plain = Enchantments::default();
        assert_eq!(adv_break_cost(1.5, &plain), Some(45));
        assert_eq!(adv_break_cost(0.0, &plain), Some(0));
        assert_eq!(adv_break_cost(f32::NAN, &plain), Some(0));
        assert_eq!(adv_break_cost(-1.0, &plain), None);
        assert_eq!(
            break_cost_enchanted(1.5, &plain),
            Some(37),
            "the plain quarry keeps its 25 FE base"
        );
        let enchanted = Enchantments {
            unbreaking: 3,
            ..Enchantments::default()
        };
        assert!(
            adv_break_cost(1.5, &enchanted) < Some(45),
            "unbreaking divides the 30 FE base like the quarry's formula"
        );
    }

    #[test]
    fn the_adv_footprint_is_the_xz_span() {
        let area = Area::new([0, 10, 0], [2, 10, 2]).expect("valid");
        assert_eq!(adv_footprint(&area), 9, "Y does not add targets");
        let one = Area::new([5, 10, 5], [5, 10, 5]).expect("valid");
        assert_eq!(adv_footprint(&one), 1);
        let flat = Area::new([0, 10, 0], [4, 10, 1]).expect("valid");
        assert_eq!(adv_footprint(&flat), 10);
    }

    #[test]
    fn the_adv_north_target_walks_z_then_x_from_the_far_corner() {
        // Upstream `AdvQuarryTarget.North`: first (maxX, minZ), +z to maxZ,
        // then x-1 and z back to minZ.
        let area = Area::new([0, 10, 0], [2, 10, 2]).expect("valid");
        let seen: Vec<Pos> = (0..adv_footprint(&area))
            .filter_map(|i| adv_target(&area, i, false))
            .collect();
        assert_eq!(
            seen,
            vec![
                [2, 10, 0],
                [2, 10, 1],
                [2, 10, 2],
                [1, 10, 0],
                [1, 10, 1],
                [1, 10, 2],
                [0, 10, 0],
                [0, 10, 1],
                [0, 10, 2],
            ]
        );
        assert_eq!(adv_target(&area, 9, false), None);
    }

    #[test]
    fn the_adv_chunk_target_walks_one_chunk_at_a_time() {
        // A 4 x 3 footprint across the x=16 chunk border and the z=16 one:
        // every cell of chunk (0,0) finishes before chunk (1,0), and a chunk
        // edge clips the walk (z=16 belongs to the next chunk).
        let area = Area::new([14, 10, 14], [17, 10, 16]).expect("valid");
        assert_eq!(adv_footprint(&area), 12);
        let seen: Vec<Pos> = (0..adv_footprint(&area))
            .filter_map(|i| adv_target(&area, i, true))
            .collect();
        assert_eq!(
            seen,
            vec![
                [14, 10, 14],
                [14, 10, 15],
                [15, 10, 14],
                [15, 10, 15],
                [14, 10, 16],
                [15, 10, 16],
                [16, 10, 14],
                [16, 10, 15],
                [17, 10, 14],
                [17, 10, 15],
                [16, 10, 16],
                [17, 10, 16],
            ]
        );
    }

    #[test]
    fn the_adv_column_charge_adds_the_breaks_and_the_fluid_cells() {
        assert_eq!(adv_column_charge(&[45, 45], 0, 0), 90);
        assert_eq!(adv_column_charge(&[], 2, 0), 250);
        assert_eq!(adv_column_charge(&[45], 1, 0), 170);
        assert_eq!(
            adv_column_charge(&[45], 0, 1),
            170,
            "an edge fluid is one fluid cell"
        );
        assert_eq!(adv_column_charge(&[], 0, 3), 375);
        assert_eq!(
            adv_column_charge(&[i32::MAX], 1, 1),
            i32::MAX,
            "the charge saturates"
        );
    }

    #[test]
    fn the_adv_edge_cells_are_the_frame_columns_of_a_border_target() {
        // The one-column dig at (500, 0): the frame is 499..501 x -1..1, so
        // the target sits on all four edges and the scan reads the eight
        // cells around it - four sides and four corners, in upstream's order.
        let frame = Area::new([499, 99, -1], [501, 100, 1]).expect("valid");
        assert_eq!(
            adv_edge_cells(&frame, [500, 99, 0]),
            vec![
                [499, 99, 0],
                [501, 99, 0],
                [500, 99, -1],
                [500, 99, 1],
                [499, 99, -1],
                [499, 99, 1],
                [501, 99, -1],
                [501, 99, 1],
            ]
        );
        // A 3 x 3 dig's frame is 499..503 x -1..3: the west-border target
        // reads only its west side, the centre reads no edge, and the far
        // corner target reads two sides plus the corner.
        let frame3 = Area::new([499, 99, -1], [503, 100, 3]).expect("valid");
        assert_eq!(adv_edge_cells(&frame3, [500, 99, 1]), vec![[499, 99, 1]]);
        assert!(adv_edge_cells(&frame3, [501, 99, 1]).is_empty());
        assert_eq!(
            adv_edge_cells(&frame3, [502, 99, 2]),
            vec![[503, 99, 2], [502, 99, 3], [503, 99, 3]]
        );
    }

    #[test]
    fn the_adv_block_edge_cells_are_the_frame_cells_of_a_boundary_block() {
        // Upstream `Area.getEdgeForPos` (`AdvQuarryEntity.breakOneBlock`
        // :488-492): only a block on the dig interior's boundary has edge
        // cells, and its eight XZ neighbours are filtered to the frame's edge
        // (the corner, or one axis on the boundary and the other strictly
        // inside). No Y bound: each cell keeps the broken block's Y.
        let frame = Area::new([499, 99, -1], [501, 100, 1]).expect("valid");
        // The one-column dig: every block is on the boundary, so all eight
        // neighbours are frame cells.
        assert_eq!(
            adv_block_edge_cells(&frame, [500, 99, 0]),
            vec![
                [501, 99, 0],
                [499, 99, 0],
                [500, 99, 1],
                [500, 99, -1],
                [501, 99, 1],
                [499, 99, 1],
                [499, 99, -1],
                [501, 99, -1],
            ]
        );
        // A 3 x 3 dig's frame is 499..503 x -1..3: the west-boundary block
        // reads the three west cells, the centre block reads none (it is not
        // on the dig boundary), and a boundary corner reads five cells.
        let frame3 = Area::new([499, 99, -1], [503, 100, 3]).expect("valid");
        assert_eq!(
            adv_block_edge_cells(&frame3, [500, 99, 1]),
            vec![[499, 99, 1], [499, 99, 2], [499, 99, 0]]
        );
        assert!(adv_block_edge_cells(&frame3, [501, 99, 1]).is_empty());
        assert_eq!(
            adv_block_edge_cells(&frame3, [500, 99, 0]),
            vec![
                [499, 99, 0],
                [500, 99, -1],
                [499, 99, 1],
                [499, 99, -1],
                [501, 99, -1],
            ]
        );
    }

    #[test]
    fn the_adv_sweep_box_is_the_column_box_of_the_target() {
        // Upstream `AdvQuarryEntity.breakBlocks` sweeps
        // `new AABB(x - 5, digMinY.getMinY(...) - 5, z - 5,
        //          x + 5, getBlockPos().getY() - 1, z + 5)`:
        // the whole target column, not one block's five-block cube.
        let (min, max) = adv_sweep_box([500, 99, 0], 100, 98);
        assert_eq!(min, [495.0, 93.0, -5.0]);
        assert_eq!(max, [505.0, 99.0, 5.0]);
        let (min, max) = adv_sweep_box([-3, 5, 9], 6, -64);
        assert_eq!(min, [-8.0, -69.0, 4.0]);
        assert_eq!(max, [2.0, 5.0, 14.0]);
    }

    #[test]
    fn the_adv_advance_breaks_a_column_and_counts_it() {
        let area = Area::new([5, 10, 5], [5, 10, 5]).expect("valid");
        let mut machine = Mining {
            energy: 500,
            ..Mining::default()
        };
        assert_eq!(
            adv_advance(&mut machine, &area, false, Some(213)),
            Tick::Broke {
                pos: [5, 10, 5],
                cost: 213
            }
        );
        assert_eq!(machine.energy, 287);
        assert_eq!(machine.mined, 1);
        assert!(
            !machine.finished,
            "the dig's last column only enters CLEAN_UP; the clean-up walk finishes it"
        );
        assert_eq!(
            adv_advance(&mut machine, &area, false, Some(45)),
            Tick::Done
        );
    }

    #[test]
    fn the_adv_advance_waits_without_losing_the_target_when_the_buffer_is_short() {
        let area = Area::new([5, 10, 5], [5, 10, 5]).expect("valid");
        let mut machine = Mining {
            energy: 100,
            ..Mining::default()
        };
        assert_eq!(
            adv_advance(&mut machine, &area, false, Some(213)),
            Tick::NoEnergy
        );
        assert_eq!(machine.cursor, 0, "the target is not consumed");
        assert_eq!(machine.energy, 100);
    }

    #[test]
    fn the_adv_advance_skips_an_empty_column_without_counting_it() {
        let area = Area::new([5, 10, 5], [5, 10, 5]).expect("valid");
        let mut machine = Mining::default();
        assert_eq!(adv_advance(&mut machine, &area, false, None), Tick::Skipped);
        assert_eq!(machine.cursor, 1);
        assert_eq!(machine.mined, 0, "an empty column is no mined target");
        assert!(!machine.finished, "the clean-up walk finishes the machine");
    }

    #[test]
    fn the_clean_cell_removes_only_the_soft_stone_cobble_and_flowing_fluid() {
        let soft = "quarryplus:soft_block";
        assert_eq!(clean_cell(soft, false, soft), CleanAction::Remove);
        assert_eq!(
            clean_cell("minecraft:stone", false, soft),
            CleanAction::Remove
        );
        assert_eq!(
            clean_cell("minecraft:cobblestone", false, soft),
            CleanAction::Remove
        );
        // A non-source fluid is removed whatever block carries it.
        assert_eq!(
            clean_cell("minecraft:water", true, soft),
            CleanAction::Remove
        );
        // A source fluid is left for the dig's own drain path.
        assert_eq!(
            clean_cell("minecraft:water", false, soft),
            CleanAction::Keep
        );
        assert_eq!(clean_cell("minecraft:dirt", false, soft), CleanAction::Keep);
        assert_eq!(clean_cell("minecraft:air", false, soft), CleanAction::Keep);
        assert_eq!(
            clean_cell("quarryplus:frame", false, soft),
            CleanAction::Keep
        );
    }

    #[test]
    fn the_clean_walk_counts_only_successful_columns_and_caps_at_32() {
        // Every column removes something: the walk stops after 32.
        let step = clean_columns(100, 0, |_| CleanColumn::Removed);
        assert_eq!(
            step,
            CleanStep {
                next: 32,
                removed: 32,
                done: false
            }
        );
        // A column that removes nothing does not count: over 100 columns where
        // only the even ones succeed, the 32nd success is column 62.
        let step = clean_columns(100, 0, |index| {
            if index % 2 == 0 {
                CleanColumn::Removed
            } else {
                CleanColumn::Kept
            }
        });
        assert_eq!(
            step,
            CleanStep {
                next: 63,
                removed: 32,
                done: false
            }
        );
        // A short area with nothing to remove is walked whole in one tick.
        let step = clean_columns(9, 0, |_| CleanColumn::Kept);
        assert_eq!(
            step,
            CleanStep {
                next: 9,
                removed: 0,
                done: true
            }
        );
        // A resumed walk starts where it stopped; an unreadable column stops
        // it without being skipped.
        let step = clean_columns(9, 4, |index| {
            if index == 6 {
                CleanColumn::Stop
            } else {
                CleanColumn::Kept
            }
        });
        assert_eq!(
            step,
            CleanStep {
                next: 6,
                removed: 0,
                done: false
            }
        );
        // An empty area is done at once.
        let step = clean_columns(0, 0, |_| CleanColumn::Removed);
        assert_eq!(
            step,
            CleanStep {
                next: 0,
                removed: 0,
                done: true
            }
        );
    }

    #[test]
    fn the_adv_work_config_reads_its_flags() {
        assert_eq!(
            WorkConfig::default(),
            WorkConfig {
                start_immediately: true,
                place_area_frame: true,
                chunk_by_chunk: false,
            }
        );
        assert_eq!(
            WorkConfig::from_flags(0, 0, 1),
            WorkConfig {
                start_immediately: false,
                place_area_frame: false,
                chunk_by_chunk: true,
            }
        );
    }

    #[test]
    fn the_adv_pump_energy_table_follows_unbreaking() {
        // Upstream `PowerMap.Default.ADV_PUMP.baseEnergyLevel0..3`.
        assert_eq!(adv_pump_energy(0), 100);
        assert_eq!(adv_pump_energy(1), 80);
        assert_eq!(adv_pump_energy(2), 50);
        assert_eq!(adv_pump_energy(3), 20);
        assert_eq!(adv_pump_energy(4), 20, "clamped to the table");
        assert_eq!(adv_pump_energy(-1), 100);
    }

    #[test]
    fn the_adv_pump_capacity_doubles_with_efficiency() {
        // Upstream `AdvPumpEntity.updateMaxEnergyWithEnchantment`:
        // `maxEnergy * Math.pow(2, efficiency)`.
        assert_eq!(adv_pump_capacity(0), 1024);
        assert_eq!(adv_pump_capacity(1), 2048);
        assert_eq!(adv_pump_capacity(5), 32768);
        assert_eq!(adv_pump_capacity(-3), 1024);
        assert_eq!(adv_pump_capacity(20), 1024 << 20);
        assert_eq!(adv_pump_capacity(21), i32::MAX);
        assert_eq!(adv_pump_capacity(i32::MAX), i32::MAX);
    }

    #[test]
    fn the_adv_pump_range_grows_with_fortune_and_silk_touch() {
        // Upstream `AdvPumpEntity.range`: 32 x (max(fortune, silk ? 3 : 0) + 1).
        assert_eq!(adv_pump_range(0, false), 32);
        assert_eq!(adv_pump_range(1, false), 64);
        assert_eq!(adv_pump_range(0, true), 128);
        assert_eq!(adv_pump_range(2, true), 128);
        assert_eq!(adv_pump_range(5, false), 192);
    }

    #[test]
    fn the_pump_range_is_a_circle_ignoring_y() {
        assert!(in_pump_range([0, 0, 0], [31, 90, 0], 32));
        assert!(
            !in_pump_range([0, 0, 0], [32, 0, 0], 32),
            "the radius is exclusive"
        );
        assert!(
            !in_pump_range([0, 0, 0], [23, 0, 23], 32),
            "a corner is outside the circle"
        );
        assert!(in_pump_range([0, 0, 0], [0, 1000, 31], 32), "Y is ignored");
    }

    #[test]
    fn the_adv_pump_target_floods_through_fluid_and_replacements() {
        let water = [[0, 9, 0], [0, 9, 1], [2, 9, 1]];
        let soft = [[1, 9, 1]];
        let fluid = |p: Pos| water.contains(&p);
        let replace = |p: Pos| soft.contains(&p);
        let found = adv_pump_target([0, 9, 0], 32, false, fluid, replace);
        assert_eq!(found.len(), 3);
        assert!(
            found.contains(&[2, 9, 1]),
            "the flood crosses the placeholder: {found:?}"
        );
    }

    #[test]
    fn the_adv_pump_target_sorts_top_outside_in() {
        let plane = |p: Pos| (0..3).contains(&p[0]) && (0..3).contains(&p[2]) && p[1] == 5;
        let found = adv_pump_target([1, 5, 1], 32, false, plane, |_| false);
        assert_eq!(found.len(), 9);
        assert_eq!(found[0], [0, 5, 0], "a corner is farthest from the centre");
        assert_eq!(found[8], [1, 5, 1], "the centre is nearest");
        let two = |p: Pos| p == [0, 5, 0] || p == [0, 6, 0];
        assert_eq!(
            adv_pump_target([0, 5, 0], 32, false, two, |_| false),
            vec![[0, 6, 0], [0, 5, 0]],
            "the upper cell comes first"
        );
    }

    #[test]
    fn the_adv_pump_target_steps_down_only_when_asked() {
        // A water staircase: the dip at [0, 5, 2] is reachable only by a DOWN
        // step from [0, 6, 2], and never below the layer's own Y.
        let water = [[0, 5, 0], [0, 6, 0], [0, 6, 1], [0, 6, 2], [0, 5, 2]];
        let stair = |p: Pos| water.contains(&p);
        let up = adv_pump_target([0, 5, 0], 32, false, stair, |_| false);
        assert_eq!(up.len(), 4, "down is not searched: {up:?}");
        assert!(!up.contains(&[0, 5, 2]));
        let down = adv_pump_target([0, 5, 0], 32, true, stair, |_| false);
        assert_eq!(down.len(), 5);
        assert!(down.contains(&[0, 5, 2]), "down is searched when asked");
    }

    #[test]
    fn the_adv_pump_target_stays_inside_the_circle() {
        let row = |p: Pos| p[1] == 0 && p[2] == 0;
        let found = adv_pump_target([0, 0, 0], 2, false, row, |_| false);
        assert_eq!(
            found.len(),
            3,
            "x = -1..=1 only (the init counts): {found:?}"
        );
        assert!(!found.contains(&[2, 0, 0]), "x = 2 is outside radius 2");
    }

    #[test]
    fn the_adv_pump_finishes_on_a_solid_floor_only() {
        assert!(
            !adv_pump_should_finish(true, false),
            "fluid below keeps going"
        );
        assert!(
            !adv_pump_should_finish(false, true),
            "air or a placeholder keeps descending"
        );
        assert!(adv_pump_should_finish(false, false));
    }

    #[test]
    fn the_soft_chain_steps_remove_the_whole_sheet_across_budgeted_runs() {
        // Upstream SoftBlock.ChainBreakTask removes at most CHAIN_MAX per run
        // and reschedules the rest: the whole connected sheet goes, however
        // big it is. The world is the set: a removed placeholder reads air,
        // so the predicate stops matching it (the glue reads the block).
        let mut sheet: std::collections::HashSet<Pos> = std::collections::HashSet::new();
        for x in 0..6 {
            for y in 0..6 {
                for z in 0..6 {
                    sheet.insert([x, y, z]);
                }
            }
        }
        sheet.insert([20, 20, 20]); // detached: never reached
        let mut frontier = vec![[0, 0, 0]];
        let mut steps = 0;
        while !frontier.is_empty() {
            let (gone, next) = soft_chain_step(&frontier, |p| sheet.contains(&p), 37);
            assert!(
                gone.len() <= 37,
                "one step removes at most its budget: {}",
                gone.len()
            );
            for cell in gone {
                assert!(sheet.remove(&cell), "a cell is removed twice: {cell:?}");
            }
            frontier = next;
            steps += 1;
            assert!(steps < 100, "the walk terminates");
        }
        assert_eq!(sheet.len(), 1);
        assert!(
            sheet.contains(&[20, 20, 20]),
            "only the detached cell stays"
        );
    }

    #[test]
    fn a_soft_chain_step_stops_at_its_budget_and_keeps_the_frontier() {
        // A ten-cell line: a budget of three removes three and the fourth waits.
        let mut line: std::collections::HashSet<Pos> = (0..10).map(|x| [x, 0, 0]).collect();
        let (gone, next) = soft_chain_step(&[[0, 0, 0]], |p| line.contains(&p), 3);
        assert_eq!(gone.len(), 3);
        assert_eq!(gone[0], [0, 0, 0]);
        assert!(
            next.contains(&[3, 0, 0]),
            "the unpaid cell waits in the frontier: {next:?}"
        );
        for cell in &gone {
            line.remove(cell);
        }
        let (rest, after) = soft_chain_step(&next, |p| line.contains(&p), 100);
        assert_eq!(gone.len() + rest.len(), 10);
        assert!(after.is_empty(), "the line is done: {after:?}");
        // A zero budget removes nothing and keeps the frontier as it was.
        let (none, same) = soft_chain_step(&[[0, 0, 0]], |p| p == [0, 0, 0], 0);
        assert!(none.is_empty());
        assert_eq!(same, vec![[0, 0, 0]]);
        // A repeated frontier entry is removed once.
        let (once, _) = soft_chain_step(&[[0, 0, 0], [0, 0, 0]], |p| p == [0, 0, 0], 10);
        assert_eq!(once.iter().filter(|p| **p == [0, 0, 0]).count(), 1);
    }

    #[test]
    fn the_whole_chain_after_a_removal_is_removed_in_one_call() {
        // Upstream SoftBlock.ChainBreakTask runs from the removed position:
        // its 26 neighbours are examined once, and the walk then continues
        // through soft cells only, in CHAIN_MAX batches with the rest
        // rescheduled. The port runs every batch now; the seed itself is
        // already gone (measured in game: a frontier seeded with the broken
        // cell reached nothing, because a non-soft cell does not expand).
        let mut sheet: std::collections::HashSet<Pos> = std::collections::HashSet::new();
        for x in 0..6 {
            for y in 0..6 {
                for z in 0..6 {
                    sheet.insert([x, y, z]);
                }
            }
        }
        sheet.remove(&[0, 0, 0]); // the seed cell was removed by the break
        sheet.insert([20, 20, 20]); // detached: never reached
        let removed = soft_chain_all([0, 0, 0], |p| sheet.contains(&p), 37);
        assert_eq!(removed.len(), 215, "the whole sheet goes");
        let unique: std::collections::HashSet<Pos> = removed.iter().copied().collect();
        assert_eq!(unique.len(), removed.len(), "no cell is removed twice");
        assert!(
            !removed.contains(&[20, 20, 20]),
            "the detached cell stays: {:?}",
            removed
        );
        // A zero budget removes nothing and does not loop.
        assert!(soft_chain_all([0, 0, 0], |_| true, 0).is_empty());
    }

    #[test]
    fn a_state_name_is_read_before_its_properties() {
        assert_eq!(
            state_block_name("quarryplus:soft_block"),
            "quarryplus:soft_block"
        );
        assert_eq!(
            state_block_name("minecraft:oak_slab[type=bottom,waterlogged=true]"),
            "minecraft:oak_slab"
        );
    }

    #[test]
    fn the_adv_pump_drain_pays_or_waits() {
        let mut energy = 1024;
        assert_eq!(adv_pump_drain(&mut energy, 100), Some(924));
        let mut poor = 50;
        assert_eq!(
            adv_pump_drain(&mut poor, 100),
            None,
            "the port waits for FE"
        );
        assert_eq!(poor, 50, "nothing is charged on a short buffer");
    }

    #[test]
    fn a_water_cell_leaves_the_placeholder_even_when_flowing() {
        // Upstream `AdvPumpEntity.getStateForReplace` branches on
        // `FluidTags.WATER`, which holds the source and its flowing form: both
        // take the placeholder, any other fluid takes air.
        assert_eq!(pump_replace(true), PumpReplace::Placeholder);
        assert_eq!(pump_replace(false), PumpReplace::Air);
    }
}
