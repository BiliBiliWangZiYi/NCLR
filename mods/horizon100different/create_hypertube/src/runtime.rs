// Create: Hypertube — the straight-run travel rules (standalone crate lib,
// injected as `crate::game::create_hypertube`). No game access lives here.
//
// Every rule and number below was read from the jar's upstream source
// (PedroRok/CreateHypertubes, `c3b74f52`, Apache-2.0) and is recorded in
// FINDINGS.md:
//
// * `TravelConstants.java:42` — `NEEDED_SPEED = 16` rpm is the least kinetic
//   speed at which an entrance opens and pulls;
// * `TubeUtils.java:160-163` — `travel_speed(rpm) = 0.4333 * min(1, rpm/16) +
//   rpm/240` blocks a tick, so 0.5 blocks a tick at the minimum;
// * `TravelManager.java:82-88` — a run of fewer than three path points is too
//   short to travel;
// * `TravelPathData.java:39-63` — the path is the entrance centre, then each
//   connected cell centre along one axis, with points nearer than sqrt(0.8)
//   dropped;
// * `TravelManager.java:168-200` — the traveller leaves 1.5 blocks past a far
//   entrance's centre, half a block past a plain tube's;
// * `parent/TravelInteractTubeBlockEntity.java:117-127` — the entity is pulled
//   from the cell *behind* the mouth (`pos + opposite(FACING)`);
// * `TravelManager.java:62-79,151-159` — a 2,000 ms re-entry guard after a
//   travel ends;
// * `ServerConfig.java` — `entityListMode` (default `BLACKLIST`) picks who may
//   travel: `TAG_ONLY` reads only `traveller_entities`, `WHITELIST` only its
//   own list, `BLACKLIST` refuses its list, `TAG_WITH_BLACKLIST` takes the tag
//   minus the blacklist; the defaults are the jar's; `speedMultiplier`
//   (default 1.0, range 0.5..99) multiplies a tube's kinetic speed before the
//   speed curve (`TubeUtils.java:160-161`);
// * `TravelManager.java:63` — a spectator never travels;
// * `HyperEntranceBlockEntity.tick` — a traveller holding sneak is not pulled.

/// The least kinetic speed that opens an entrance (`NEEDED_SPEED`); a slice
/// with no kinetic network rides at `travel_speed(NEEDED_SPEED)`, 0.5 blocks a
/// tick to the jar's own precision.
pub const NEEDED_SPEED: f32 = 16.0;
/// A run shorter than this many path points does not travel.
pub const MIN_POINTS: usize = 3;
/// How far past a far entrance's centre the traveller leaves it.
pub const EXIT_PAST_ENTRANCE: f64 = 1.5;
/// How far past a plain tube's centre the traveller leaves it.
pub const EXIT_PAST_TUBE: f64 = 0.5;
/// A start this close to the first point adds no segment of its own, so a
/// traveller already in the mouth leaves forwards rather than backwards.
pub const NEAR_POINT_SQ: f64 = 0.8;
/// Server ticks the entrance stays shut after a travel ends (2,000 ms).
pub const REENTRY_TICKS: i64 = 40;
/// The lowest `speedMultiplier` the jar accepts (`defineInRange(..., 1.0, 0.5, 99.0)`).
pub const SPEED_MULTIPLIER_MIN: f64 = 0.5;
/// The highest `speedMultiplier` the jar accepts.
pub const SPEED_MULTIPLIER_MAX: f64 = 99.0;

/// The jar's travel speed for a tube network's kinetic speed, blocks a tick.
pub fn travel_speed(rpm: f32) -> f64 {
    let rpm = f64::from(if rpm.is_finite() { rpm } else { 0.0 }).max(0.0);
    0.4333 * (rpm / f64::from(NEEDED_SPEED)).min(1.0) + rpm / 240.0
}

/// The speed an entrance rides at with `speedMultiplier` in force, blocks a tick.
///
/// The jar multiplies the tube's **kinetic speed** by the multiplier inside its
/// speed curve (`TubeUtils.calculateTravelSpeed`: `tubeSpeed *= SPEED_MULTIPLIER`,
/// then the curve), so this port - whose stand-in kinetic speed is
/// [`NEEDED_SPEED`] - rides at `travel_speed(NEEDED_SPEED * multiplier)`, not at
/// `travel_speed(NEEDED_SPEED) * multiplier`.
pub fn ride_speed(multiplier: f64) -> f64 {
    travel_speed(NEEDED_SPEED * (clamped_multiplier(multiplier) as f32))
}

/// The velocity a ride leaves its traveller with at the end, blocks a tick: the
/// jar's `TravelManager.finishTravel` sets the delta movement to the last travel
/// direction times `Math.max(speed, 1)`, so a rider is shot out of the far mouth
/// instead of stopping dead at the teleport's zero motion. Only the direction
/// matters (the vector is normalized); a NaN speed keeps the 1.0 floor, as
/// Rust's `f64::max` ignores it.
pub fn exit_velocity(direction: [f64; 3], speed: f64) -> [f64; 3] {
    scale(normalize(direction), speed.max(1.0))
}

/// The direction a player looks, from its rotation (yaw and pitch, degrees):
/// the jar's `finishTravel` forced branch - the escape's exit - turns the look
/// into `lastDir` with `(-sin(yaw)cos(pitch), -sin(pitch), cos(yaw)cos(pitch))`,
/// normalized. Minecraft's angles: yaw 0 faces south (+Z), 90 west, -90 east,
/// and a positive pitch looks down.
pub fn look_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (rad_yaw, rad_pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let (sin_yaw, cos_yaw) = (rad_yaw.sin(), rad_yaw.cos());
    let (sin_pitch, cos_pitch) = (rad_pitch.sin(), rad_pitch.cos());
    normalize([-sin_yaw * cos_pitch, -sin_pitch, cos_yaw * cos_pitch])
}

/// `multiplier` held to the jar's declared range, with the default for a NaN (an
/// unreadable value).
fn clamped_multiplier(multiplier: f64) -> f64 {
    if multiplier.is_nan() {
        1.0
    } else {
        multiplier.clamp(SPEED_MULTIPLIER_MIN, SPEED_MULTIPLIER_MAX)
    }
}

/// Server ticks between two searches of a level's entity list for travellers that are not
/// players.
pub const ENTITY_SWEEP_TICKS: i64 = 10;

/// Whether an entrance may pull a traveller this tick, from the jar's
/// `HyperEntranceBlockEntity.tick`: past the re-entry guard, and the traveller's sneak
/// against the entrance's lock. A locked (manual) entrance takes only a sneaking
/// traveller (`canOpen = isNotLocked || isShiftKeyDown`); an unlocked one refuses the
/// sneak (`isNotLocked && isShiftKeyDown` returns).
pub fn may_pull(now: i64, last_finished: Option<i64>, sneaking: bool, locked: bool) -> bool {
    may_enter(now, last_finished) && if locked { sneaking } else { !sneaking }
}

/// The half-size of the box an entrance looks for a traveller in, the jar's
/// `getNearbyLivingEntities`: `AABB.ofSize(centerPos, RADIUS * 6, …)` with `RADIUS = 1.0`.
pub const NEARBY_RADIUS: f64 = 3.0;

/// Whether a traveller at `feet` is inside the entrance at `entrance`'s nearby box: the
/// jar's `getNearbyLivingEntities` AABB (`AABB.ofSize(centerPos, RADIUS * 6, …)`,
/// `RADIUS = 1.0`) tests an entity's whole box; a feet point within 3.0 of the centre is
/// the narrow reading of it.
pub fn near_entrance(feet: [f64; 3], entrance: [i32; 3]) -> bool {
    let centre = centre(entrance);
    (0..3).all(|axis| (feet[axis] - centre[axis]).abs() <= NEARBY_RADIUS)
}

/// Whether an entrance's mouth opens, the jar's `HyperEntranceBlockEntity.tick`
/// (`canOpen`): a nearby traveller, and either the entrance is unlocked, or the
/// traveller is sneaking, or it is already travelling (`TRAVEL_TAG`).
pub fn can_open(nearby: bool, locked: bool, sneaking: bool, travelling: bool) -> bool {
    nearby && (!locked || sneaking || travelling)
}

/// The `open` state a tick writes, the jar's `isTubeClosed`: `Some(true)` to open a
/// closed entrance, `Some(false)` to close an open one, `None` when the state already
/// matches.
pub fn open_action(can_open: bool, is_open: bool) -> Option<bool> {
    match (can_open, is_open) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// The block ids with no collision shape that a traveller can stand in: air's three
/// states and the two liquid blocks.
const OPEN_CELLS: [&str; 5] = [
    "minecraft:air",
    "minecraft:cave_air",
    "minecraft:void_air",
    "minecraft:water",
    "minecraft:lava",
];

/// Whether `block` fills the cell an entrance's mouth opens into, the jar's
/// `has_block_in_front` (`HyperEntranceBlock.updateInFrontProperty`): it tests the cell's
/// collision shape, and a block part can read only the block's id, so air's states and the
/// two liquid blocks - the collision-less blocks a traveller can stand in - are open and
/// every other block fills it.
pub fn has_block_in_front(block: Option<&str>) -> bool {
    block.is_some_and(|id| !OPEN_CELLS.contains(&id))
}

/// Whether a placement fluid waterlogs the block it is placed into, the jar's
/// `HyperEntranceBlock.getStateForPlacement`: `fluidstate.is(Fluids.WATER)`, so water -
/// still or flowing, source or not - and any amount but empty.
pub fn waterlogs(is_water: bool, amount: u8) -> bool {
    is_water && amount > 0
}

/// One redstone input's effect on an entrance's lock, the jar's
/// `ActionTubeBlock.neighborChanged`: on each edge of `POWERED` it flips
/// `propertyToUpdate()` (the entrance's `LOCKED`), so a signal arriving toggles the lock
/// and the signal leaving toggles it back. Returns the lock and the powered flag to store.
pub fn lock_step(locked: bool, powered: bool, signal: bool) -> (bool, bool) {
    if signal == powered {
        (locked, powered)
    } else {
        (!locked, signal)
    }
}

/// Whether the entity sweep is due at tick `now`, which starts at 1.
pub fn sweep_due(now: i64) -> bool {
    now > 0 && now % ENTITY_SWEEP_TICKS == 0
}

/// The block cell an entity's feet position stands in (`Entity.blockPosition`).
pub fn feet_cell(pos: [f64; 3]) -> [i32; 3] {
    [
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    ]
}

/// The `traveller_entities` entity-type tag (`TravelConstants.TRAVELLER_ENTITIES`):
/// the jar's non-blacklist entity-list modes read it.
pub const TRAVELLER_TAG: &str = "create_hypertube:traveller_entities";

/// The jar's entity-list modes (`ServerConfig.EntityListMode`): which list decides
/// whether a living entity may travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityListMode {
    /// Only entities in `traveller_entities`.
    TagOnly,
    /// Only entities in the whitelist; the tag is ignored.
    Whitelist,
    /// Every entity but the blacklist's.
    Blacklist,
    /// Entities in `traveller_entities` and not in the blacklist.
    TagWithBlacklist,
}

/// The four entity-list modes, in the jar's enum order.
const MODES: [EntityListMode; 4] = [
    EntityListMode::TagOnly,
    EntityListMode::Whitelist,
    EntityListMode::Blacklist,
    EntityListMode::TagWithBlacklist,
];

impl EntityListMode {
    /// The mode's name, as the config file spells it.
    pub fn name(self) -> &'static str {
        match self {
            EntityListMode::TagOnly => "TAG_ONLY",
            EntityListMode::Whitelist => "WHITELIST",
            EntityListMode::Blacklist => "BLACKLIST",
            EntityListMode::TagWithBlacklist => "TAG_WITH_BLACKLIST",
        }
    }

    /// The mode a config value names, in any case; `None` for anything else.
    pub fn from_name(name: &str) -> Option<EntityListMode> {
        let name = name.trim();
        MODES
            .iter()
            .copied()
            .find(|mode| mode.name().eq_ignore_ascii_case(name))
    }
}

/// The entity-list half of the jar's `ServerConfig`, with its defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityListConfig {
    /// Which list decides.
    pub mode: EntityListMode,
    /// The kinds `WHITELIST` lets ride.
    pub whitelist: Vec<String>,
    /// The kinds `BLACKLIST` and `TAG_WITH_BLACKLIST` refuse.
    pub blacklist: Vec<String>,
}

impl Default for EntityListConfig {
    fn default() -> Self {
        EntityListConfig {
            mode: EntityListMode::Blacklist,
            whitelist: own(&[
                "minecraft:player",
                "minecraft:villager",
                "minecraft:wandering_trader",
                "create:package",
            ]),
            blacklist: own(&["minecraft:wither", "minecraft:ender_dragon"]),
        }
    }
}

/// The jar's `ServerConfig` as this port carries it: the entity-list half and the
/// tube speed multiplier.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerConfig {
    /// Who may travel (`entityListMode`, `entityWhitelist`, `entityBlacklist`).
    pub entity_list: EntityListConfig,
    /// `speedMultiplier`: the tube's kinetic speed is multiplied by it before the
    /// jar's speed curve. The jar's default is 1.0, its declared range 0.5..=99.0.
    pub speed_multiplier: f64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            entity_list: EntityListConfig::default(),
            speed_multiplier: 1.0,
        }
    }
}

/// A list of registry ids as owned strings.
fn own(names: &[&str]) -> Vec<String> {
    names.iter().copied().map(str::to_owned).collect()
}

/// Whether a living entity of `kind` may travel under `config`, given whether it
/// is in [`TRAVELLER_TAG`]: the jar's `ServerConfig.canEntityTravel` switch. A
/// spectator never travels.
pub fn may_travel_with(
    config: &EntityListConfig,
    kind: &str,
    in_tag: bool,
    spectator: bool,
) -> bool {
    if spectator {
        return false;
    }
    let listed = |list: &[String]| list.iter().any(|entry| entry.as_str() == kind);
    match config.mode {
        EntityListMode::TagOnly => in_tag,
        EntityListMode::Whitelist => listed(&config.whitelist),
        EntityListMode::Blacklist => !listed(&config.blacklist),
        EntityListMode::TagWithBlacklist => in_tag && !listed(&config.blacklist),
    }
}

/// The config text written when the file is absent, in the jar's key names.
pub fn format_entity_list(config: &EntityListConfig) -> String {
    format!(
        "# Create: Hypertube (Horizon port) server config: who may travel.\n\
         # TAG_ONLY: only entities in {TRAVELLER_TAG}.\n\
         # WHITELIST: only entities in entityWhitelist (the tag is ignored).\n\
         # BLACKLIST: every entity except entityBlacklist.\n\
         # TAG_WITH_BLACKLIST: entities in the tag, except entityBlacklist.\n\
         entityListMode = \"{}\"\n\
         # Entities that CAN travel in WHITELIST mode.\n\
         entityWhitelist = [{}]\n\
         # Entities that CANNOT travel in BLACKLIST and TAG_WITH_BLACKLIST modes.\n\
         entityBlacklist = [{}]\n",
        config.mode.name(),
        quoted(&config.whitelist),
        quoted(&config.blacklist),
    )
}

/// The server config text written when the file is absent, in the jar's key names.
pub fn format_server_config(config: &ServerConfig) -> String {
    format!(
        "{}# Multiplier for the speed of the tubes, applied to their kinetic speed\n\
         # before the speed curve (default 1.0; the jar's range is 0.5 to 99).\n\
         speedMultiplier = {:?}\n",
        format_entity_list(&config.entity_list),
        config.speed_multiplier,
    )
}

/// A list of registry ids as the config writes it: `"a", "b"`.
fn quoted(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The entity-list config in `text` (TOML by convention): the jar's three keys,
/// each keeping its default when absent or unreadable.
pub fn parse_entity_list(text: &str) -> EntityListConfig {
    let mut config = EntityListConfig::default();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "entityListMode" => {
                // The TOML value is quoted: `entityListMode = "WHITELIST"`.
                if let Some(mode) = EntityListMode::from_name(value.trim().trim_matches('"')) {
                    config.mode = mode;
                }
            }
            "entityWhitelist" => {
                if let Some(list) = parse_list(value) {
                    config.whitelist = list;
                }
            }
            "entityBlacklist" => {
                if let Some(list) = parse_list(value) {
                    config.blacklist = list;
                }
            }
            _ => {}
        }
    }
    config
}

/// The server config in `text` (TOML by convention): each key keeps its default
/// when absent or unreadable.
pub fn parse_server_config(text: &str) -> ServerConfig {
    ServerConfig {
        entity_list: parse_entity_list(text),
        speed_multiplier: parse_speed_multiplier(text),
    }
}

/// `speedMultiplier` in `text`, held to the jar's range; 1.0 (the jar's default)
/// when the key is absent or not a number.
fn parse_speed_multiplier(text: &str) -> f64 {
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "speedMultiplier" {
            continue;
        }
        if let Ok(value) = value.trim().parse::<f64>() {
            return clamped_multiplier(value);
        }
    }
    1.0
}

/// A TOML-ish list of quoted ids: `["a", "b"]`. `None` when it is not one.
fn parse_list(value: &str) -> Option<Vec<String>> {
    let inner = value.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut names = Vec::new();
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        names.push(unquote(part)?.to_owned());
    }
    Some(names)
}

/// `text` without the quotes a TOML string has round it, if it has them.
fn unquote(text: &str) -> Option<&str> {
    if let Some(inner) = text.strip_prefix('"') {
        return inner.strip_suffix('"');
    }
    let inner = text.strip_prefix('\'')?;
    inner.strip_suffix('\'')
}

/// One of the six faces a tube runs along, named as a block state names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    North,
    East,
    South,
    West,
    Up,
    Down,
}

impl Dir {
    /// The state value's name, as vanilla's `Direction.getSerializedName`.
    pub fn name(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::East => "east",
            Dir::South => "south",
            Dir::West => "west",
            Dir::Up => "up",
            Dir::Down => "down",
        }
    }

    /// The direction a state value names; `None` for anything else.
    pub fn from_name(name: &str) -> Option<Dir> {
        match name {
            "north" => Some(Dir::North),
            "east" => Some(Dir::East),
            "south" => Some(Dir::South),
            "west" => Some(Dir::West),
            "up" => Some(Dir::Up),
            "down" => Some(Dir::Down),
            _ => None,
        }
    }

    /// One block along this direction, as vanilla places it (north is -Z).
    pub fn step(self) -> [i32; 3] {
        match self {
            Dir::North => [0, 0, -1],
            Dir::East => [1, 0, 0],
            Dir::South => [0, 0, 1],
            Dir::West => [-1, 0, 0],
            Dir::Up => [0, 1, 0],
            Dir::Down => [0, -1, 0],
        }
    }

    /// One block along this direction, as a position offset.
    pub fn offset(self) -> [f64; 3] {
        let [x, y, z] = self.step();
        [f64::from(x), f64::from(y), f64::from(z)]
    }

    /// The face facing this one.
    pub fn opposite(self) -> Dir {
        match self {
            Dir::North => Dir::South,
            Dir::East => Dir::West,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
        }
    }

    /// The side the tube runs along for this face: `north_south`, `east_west` or
    /// `up_down`, as the jar's block state names its three axis booleans.
    pub fn axis(self) -> &'static str {
        match self {
            Dir::North | Dir::South => "north_south",
            Dir::East | Dir::West => "east_west",
            Dir::Up | Dir::Down => "up_down",
        }
    }

    /// The face a player placing a block looks along: yaw in degrees picks the
    /// horizontal face (`Direction.fromYRot`), looking beyond 45 degrees up or
    /// down picks `Up`/`Down` (`HyperEntranceBlock.getStateForPlacement`).
    pub fn from_look(yaw: f32, pitch: f32) -> Dir {
        if pitch < -45.0 {
            return Dir::Up;
        }
        if pitch > 45.0 {
            return Dir::Down;
        }
        // Vanilla's `ROTATION_BY_CLOCKWISE_ORDER`: 0 = south, 90 = west.
        match ((yaw / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
            0 => Dir::South,
            1 => Dir::West,
            2 => Dir::North,
            _ => Dir::East,
        }
    }
}

/// One of the three axes a tube runs along, as its block state names it: the
/// `north_south`/`east_west`/`up_down` booleans, only one of which the jar's
/// `HypertubeBlock.getState` keeps true (`north_south` first, then `east_west`,
/// then `up_down`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    NorthSouth,
    EastWest,
    UpDown,
}

impl Axis {
    /// The two faces of this axis, in the order the jar's `getConnectedFaces`
    /// lists them (north, south; east, west; up, down): a run takes the first
    /// one that continues it.
    pub fn faces(self) -> [Dir; 2] {
        match self {
            Axis::NorthSouth => [Dir::North, Dir::South],
            Axis::EastWest => [Dir::East, Dir::West],
            Axis::UpDown => [Dir::Up, Dir::Down],
        }
    }

    /// The axis a tube's three state booleans name, or `None` for a tube with no
    /// connection (`connected = false`): the jar's precedence.
    pub fn from_state(north_south: bool, east_west: bool, up_down: bool) -> Option<Axis> {
        if north_south {
            Some(Axis::NorthSouth)
        } else if east_west {
            Some(Axis::EastWest)
        } else if up_down {
            Some(Axis::UpDown)
        } else {
            None
        }
    }
}

/// The collision box vanilla gives a tube along `axis`, read from the jar's
/// `HypertubeBlock.getShape` (`SHAPE_EAST_WEST`, `SHAPE_UP_DOWN`,
/// `SHAPE_NORTH_SOUTH`): a thin slab across the tube's own axis, full in the
/// other two, in block units. `None` is the jar's fallthrough for a tube with
/// no connection: the north/south box.
///
/// The jar empties this box for an entity carrying its travel tag; the pin's
/// collision cannot see the entity, so the port declares the box and empties
/// it for a riding player through collision exclusions (see
/// [`exclusion_boxes`]).
pub fn tube_collision(axis: Option<Axis>) -> Vec<[f64; 6]> {
    let at = |face: f64| face / 16.0;
    let one = match axis {
        Some(Axis::EastWest) => [at(5.0), 0.0, 0.0, at(12.0), 1.0, 1.0],
        Some(Axis::UpDown) => [0.0, at(4.0), 0.0, 1.0, at(11.0), 1.0],
        Some(Axis::NorthSouth) | None => [0.0, 0.0, at(4.0), 1.0, 1.0, at(11.0)],
    };
    vec![one]
}

/// The part of an entrance's collision that reaches outside its own cell, in
/// block-local units: the jar's `HyperEntranceBlock.getShape` boxes extend 7 px
/// past the cell on the mouth side (the face opposite `facing`, where the
/// traveller stands) and stay full inside it.
pub fn entrance_mouth(facing: Dir) -> [f64; 6] {
    let at = |face: f64| face / 16.0;
    match facing {
        // The box reaches into the cell opposite the facing, where the
        // traveller stands; the other two axes stay the cell's own.
        Dir::North => [0.0, 0.0, 1.0, 1.0, 1.0, at(23.0)],
        Dir::South => [0.0, 0.0, at(-7.0), 1.0, 1.0, 0.0],
        Dir::East => [at(-7.0), 0.0, 0.0, 0.0, 1.0, 1.0],
        Dir::West => [1.0, 0.0, 0.0, at(23.0), 1.0, 1.0],
        Dir::Up => [0.0, at(-7.0), 0.0, 1.0, 0.0, 1.0],
        Dir::Down => [0.0, 1.0, 0.0, 1.0, at(23.0), 1.0],
    }
}

/// The collision box vanilla gives an entrance facing `facing`, read from the
/// jar's `HyperEntranceBlock.getShape` (`SHAPE_NORTH` .. `SHAPE_DOWN`): the
/// mouth-side 7 px ([`entrance_mouth`]) plus the block's own cell, in block
/// units.
pub fn entrance_collision(facing: Dir) -> Vec<[f64; 6]> {
    let mouth = entrance_mouth(facing);
    let mut one: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    for axis in 0..3 {
        one[axis] = one[axis].min(mouth[axis]);
        one[axis + 3] = one[axis + 3].max(mouth[axis + 3]);
    }
    vec![one]
}

/// What the world holds at one cell, as the run walk needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// A `create_hypertube:hypertube` block and the axis its state names.
    Tube(Axis),
    /// A `create_hypertube:hypertube_entrance` block, and the face it points.
    Entrance(Dir),
    /// Anything else, the air included: the run stops before it.
    Other,
}

/// The blocks a run walk reads. `None` from a read means "not loaded".
pub trait World {
    /// The cell at `pos`.
    fn cell(&mut self, pos: [i32; 3]) -> Cell;
}

/// A run of tubes from an entrance to where it ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Block centres from the entrance outwards, the far entrance included.
    pub points: Vec<[f64; 3]>,
    /// Where the traveller leaves the tube.
    pub exit: [f64; 3],
    /// The entrance block the run was walked from.
    pub entrance: [i32; 3],
    /// Whether the run ends at a second entrance rather than at a bare tube.
    pub ends_at_entrance: bool,
}

/// The centre of a block cell, as `BlockPos.getCenter`.
pub fn centre([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5]
}

/// Walk the run of tubes from `entrance` along the tubes' own connections.
///
/// A tube is followed along the axis its state names, taking the first face
/// that holds another run cell and was not visited yet (the jar's
/// `TravelPathData` loop over `getConnectedFaces`), so a corner turns the run
/// where the state names the new axis and a bare tube ends it.
///
/// `None` when the run is shorter than [`MIN_POINTS`], as the jar refuses a
/// too-short run.
pub fn plan(entrance: [i32; 3], facing: Dir, world: &mut impl World) -> Option<Run> {
    let mut points = vec![centre(entrance)];
    let mut visited = vec![entrance];
    let mut cell = add(entrance, facing.step());
    let mut direction = facing;
    let mut last_tube = None;
    let mut ends_at_entrance = false;
    let mut exit = None;
    loop {
        match world.cell(cell) {
            Cell::Tube(axis) => {
                points.push(centre(cell));
                visited.push(cell);
                last_tube = Some(cell);
                let next = axis.faces().into_iter().find_map(|dir| {
                    let next = add(cell, dir.step());
                    if visited.contains(&next) {
                        return None;
                    }
                    match world.cell(next) {
                        Cell::Tube(_) | Cell::Entrance(_) => Some((next, dir)),
                        Cell::Other => None,
                    }
                });
                let Some((next, dir)) = next else { break };
                if dir != direction {
                    // The jar joins a turn's tubes with a bezier curve, not a
                    // right angle through the corner's centre: the corner's
                    // centre, just pushed, is replaced by the curve's interior
                    // points between the last straight point and the next cell.
                    points.pop();
                    let from = points.last().copied().unwrap_or_else(|| centre(entrance));
                    points.extend(bezier_points(from, direction, centre(next), dir));
                }
                cell = next;
                direction = dir;
            }
            Cell::Entrance(_) if last_tube.is_some() => {
                points.push(centre(cell));
                ends_at_entrance = true;
                exit = Some(addf(
                    centre(cell),
                    scale(direction.offset(), EXIT_PAST_ENTRANCE),
                ));
                break;
            }
            _ => break,
        }
    }
    if points.len() < MIN_POINTS {
        return None;
    }
    let exit = exit.unwrap_or_else(|| {
        let last = last_tube.unwrap_or(entrance);
        addf(centre(last), scale(direction.offset(), EXIT_PAST_TUBE))
    });
    Some(Run {
        points,
        exit,
        entrance,
        ends_at_entrance,
    })
}

/// The jar's cubic bezier between two tube centres a corner joins: `from` is
/// left along `from_dir` and `to` is arrived at along `to_dir` (both are the
/// travel direction, so the curve is tangent to the two straight parts), with
/// each control point 0.4 of the chord along its end and the cubic sampled
/// `max(3, distance)` times, as `BezierConnection` does. The ends are the
/// tubes' own centres and are not returned: they are run points already.
pub fn bezier_points(from: [f64; 3], from_dir: Dir, to: [f64; 3], to_dir: Dir) -> Vec<[f64; 3]> {
    let chord = distance(from, to);
    let detail = (chord as usize).max(BEZIER_DETAIL_MIN);
    let control = chord * BEZIER_CONTROL;
    let first = addf(from, scale(from_dir.offset(), control));
    let second = addf(to, scale(to_dir.offset(), -control));
    (1..detail)
        .map(|i| cubic(from, first, second, to, i as f64 / detail as f64))
        .collect()
}

/// How far along a connection's own direction each control point sits, as a
/// fraction of the chord: `BezierConnection.createFirstControlPoint` uses
/// `distance * 0.4`.
pub const BEZIER_CONTROL: f64 = 0.4;
/// The fewest segments a connection's curve is sampled with:
/// `BezierConnection.detailLevel = max(3, distance)`.
pub const BEZIER_DETAIL_MIN: usize = 3;

/// One point of a cubic bezier at `t`, as `BezierConnection.cubicBezier`.
fn cubic(from: [f64; 3], first: [f64; 3], second: [f64; 3], to: [f64; 3], t: f64) -> [f64; 3] {
    let u = 1.0 - t;
    let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let corners = [from, first, second, to];
    let mut point = [0.0; 3];
    for (axis, at) in point.iter_mut().enumerate() {
        for (weight, corner) in weights.iter().zip(corners) {
            *at += weight * corner[axis];
        }
    }
    point
}

/// A corner tube's curve: the two run cells it joins and the sampled bezier
/// between their centres.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    /// The run cell on the first face, in [`FACES`] order.
    pub from: [i32; 3],
    /// The run cell on the second face.
    pub to: [i32; 3],
    /// The curve's sampled points, its ends excluded: the same samples the run
    /// path inserts at a turn.
    pub points: Vec<[f64; 3]>,
}

/// The six faces, in the order a tube's neighbours are tried (vanilla's
/// `Direction.values()`: north, east, south, west, up, down).
pub const FACES: [Dir; 6] = [
    Dir::North,
    Dir::East,
    Dir::South,
    Dir::West,
    Dir::Up,
    Dir::Down,
];

impl Corner {
    /// The whole line through the corner: the two joined cells' centres with
    /// the curve between them, which is the polyline a tube is drawn along.
    /// [`Self::points`] alone is the curve's interior samples.
    pub fn path(&self) -> Vec<[f64; 3]> {
        let mut path = Vec::with_capacity(self.points.len() + 2);
        path.push(centre(self.from));
        path.extend(self.points.iter().copied());
        path.push(centre(self.to));
        path
    }
}

/// The curve a corner tube turns through: the two run cells (a tube or an
/// entrance) beside `cell` when exactly two stand there on different axes, as
/// the jar's `HypertubeBlockEntity` renders each `BezierConnection` it holds.
///
/// The points are [`bezier_points`] between the two cells' centres, each end
/// tangent to its own arm - the same samples the run walk inserts at a turn.
/// `None` when the tube is not a corner: no run neighbour, one, a straight
/// pair, or a junction of three or more.
pub fn corner_at(world: &mut impl World, cell: [i32; 3]) -> Option<Corner> {
    let mut joined: Vec<Dir> = Vec::new();
    for dir in FACES {
        if matches!(
            world.cell(add(cell, dir.step())),
            Cell::Tube(_) | Cell::Entrance(_)
        ) {
            joined.push(dir);
        }
    }
    if joined.len() != 2 {
        return None;
    }
    let (a, b) = (joined[0], joined[1]);
    if a.axis() == b.axis() {
        return None;
    }
    let from = add(cell, a.step());
    let to = add(cell, b.step());
    let points = bezier_points(centre(from), a.opposite(), centre(to), b);
    Some(Corner { from, to, points })
}

/// The quads of a tube's surface drawn along `points` (a run's polyline, one
/// ring per point), `radius` blocks from the line: the jar's
/// `BezierTextureRenderer` draws four segments around its tube.
///
/// Each ring is a square perpendicular to the line there, and each segment
/// joins two rings with four quads, so `4 × (points − 1)` quads. Consecutive
/// points closer than a millionth of a block are one point; fewer than two
/// points, a non-finite point, or a radius that is not a positive finite number
/// give no quads.
pub fn tube_quads(points: &[[f64; 3]], radius: f64) -> Vec<[[f64; 3]; 4]> {
    if !radius.is_finite() || radius <= 0.0 {
        return Vec::new();
    }
    let mut line: Vec<[f64; 3]> = Vec::with_capacity(points.len());
    for point in points {
        if !point.iter().all(|at| at.is_finite()) {
            continue;
        }
        if line
            .last()
            .is_some_and(|last| distance_sq(*last, *point) < 1e-12)
        {
            continue;
        }
        line.push(*point);
    }
    if line.len() < 2 {
        return Vec::new();
    }
    let rings: Vec<[[f64; 3]; 4]> = (0..line.len()).map(|i| ring(&line, i, radius)).collect();
    let mut quads = Vec::with_capacity((line.len() - 1) * 4);
    for pair in rings.windows(2) {
        let (current, next) = (pair[0], pair[1]);
        for (side, corner) in current.iter().enumerate() {
            let after = (side + 1) % 4;
            quads.push([*corner, current[after], next[after], next[side]]);
        }
    }
    quads
}

/// The four corners of the square ring at `line[i]`, `radius` from the line:
/// the frame is the line's direction there and the world's up (x for a
/// vertical line, where up is parallel to it).
fn ring(line: &[[f64; 3]], i: usize, radius: f64) -> [[f64; 3]; 4] {
    let tangent = normalize(if i == 0 {
        sub(line[1], line[0])
    } else if i + 1 == line.len() {
        sub(line[i], line[i - 1])
    } else {
        sub(line[i + 1], line[i - 1])
    });
    let reference = if tangent[1].abs() > 0.999 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let side = normalize(cross(tangent, reference));
    let up = cross(side, tangent);
    let at = line[i];
    [
        addf(at, scale(side, radius)),
        addf(at, scale(up, radius)),
        addf(at, scale(side, -radius)),
        addf(at, scale(up, -radius)),
    ]
}

/// How far from the path's line the drawn tube's surface sits, blocks: the
/// jar's `BezierTextureRenderer.TUBE_RADIUS`.
pub const TUBE_RADIUS: f64 = 0.7;

/// The cell an entrance pulls a traveller from: the one behind its mouth.
pub fn entry_cell(entrance: [i32; 3], facing: Dir) -> [i32; 3] {
    add(entrance, facing.opposite().step())
}

/// Whether a traveller standing in `cell` is in `entrance`'s mouth.
pub fn starts_ride(cell: [i32; 3], entrance: [i32; 3], facing: Dir) -> bool {
    entry_cell(entrance, facing) == cell
}

/// Whether an entrance may pull a traveller at server tick `now`, given when
/// the last travel ended (`None` for one that never has).
pub fn may_enter(now: i64, last_finished: Option<i64>) -> bool {
    last_finished.is_none_or(|finished| now - finished >= REENTRY_TICKS)
}

/// One traveller's ride along a run.
#[derive(Clone, Debug, PartialEq)]
pub struct Ride {
    points: Vec<[f64; 3]>,
    segment: usize,
    travelled: f64,
    speed: f64,
    finished: bool,
}

impl Ride {
    /// Start a ride at `from` (where the traveller stands) along `run`, moving
    /// `speed` blocks a tick.
    ///
    /// The path is the traveller's own position, then the run's points, then the
    /// exit: a straight run's points are a block apart, so the jar's near-point
    /// cleanup (which exists for curve points) never drops one here. A start on
    /// the mouth's own centre adds no segment, as the jar's `currentStart` does.
    pub fn start(from: [f64; 3], run: &Run, speed: f64) -> Ride {
        let mut points = vec![from];
        if distance_sq(from, run.points[0]) >= NEAR_POINT_SQ {
            points.extend(run.points.iter().copied());
        } else {
            points.extend(run.points.iter().skip(1).copied());
        }
        points.push(run.exit);
        let speed = if speed.is_finite() {
            speed.max(0.0)
        } else {
            0.0
        };
        Ride {
            finished: points.len() < 2 || speed <= 0.0,
            points,
            segment: 0,
            travelled: 0.0,
            speed,
        }
    }

    /// The traveller's position now, along the path's polyline.
    pub fn position(&self) -> [f64; 3] {
        let Some(start) = self.points.get(self.segment) else {
            return [0.0; 3];
        };
        let Some(end) = self.points.get(self.segment + 1) else {
            return *start;
        };
        let length = distance(*start, *end);
        if length <= f64::EPSILON {
            return *end;
        }
        let t = (self.travelled / length).clamp(0.0, 1.0);
        [
            start[0] + (end[0] - start[0]) * t,
            start[1] + (end[1] - start[1]) * t,
            start[2] + (end[2] - start[2]) * t,
        ]
    }

    /// Move one tick along the path. False once the ride has finished (and on
    /// every later call), true while it is still going.
    pub fn advance(&mut self) -> bool {
        if self.finished {
            return false;
        }
        let mut remaining = self.speed;
        while remaining > 0.0 && self.segment + 1 < self.points.len() {
            let start = self.points[self.segment];
            let end = self.points[self.segment + 1];
            let length = distance(start, end);
            let left = length - self.travelled;
            if remaining < left {
                self.travelled += remaining;
                remaining = 0.0;
            } else {
                remaining -= left.max(0.0);
                self.segment += 1;
                self.travelled = 0.0;
            }
        }
        if self.segment + 1 >= self.points.len() {
            self.finished = true;
        }
        !self.finished
    }

    /// Whether the traveller has reached the run's end.
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// The speed the ride moves at, blocks a tick: the exit's momentum scales
    /// the direction by `max(speed, 1)`.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// The path point `behind` points back from the segment being travelled
    /// (the first point when the ride has fewer behind it): a point of the run
    /// itself, which is what a ride-following camera anchors on.
    pub fn point_behind(&self, behind: usize) -> [f64; 3] {
        self.points[self.segment.saturating_sub(behind)]
    }

    /// The path points the traveller still crosses, the exit excluded: the
    /// run cells whose collision must be empty for it (a ride's last point is
    /// the exit, which may lie in the wall the run ends at).
    pub fn remaining(&self) -> &[[f64; 3]] {
        let end = self.points.len().saturating_sub(1);
        &self.points[self.segment.min(end)..end]
    }

    /// The velocity this ride leaves its traveller with when it ends
    /// ([`exit_velocity`]): the last path segment's direction at
    /// `max(speed, 1)` blocks a tick. The last segment is the exit's own (the
    /// final run cell to the exit point), so its direction is the jar's
    /// `lastDir` - the travel direction the ride ended in.
    pub fn exit_momentum(&self) -> [f64; 3] {
        let last = self.points.len().saturating_sub(2);
        let direction = match (self.points.get(last), self.points.last()) {
            (Some(from), Some(to)) => sub(*to, *from),
            _ => [0.0; 3],
        };
        exit_velocity(direction, self.speed)
    }
}

/// The pin's most collision-exclusion boxes one player may keep
/// (`EntityRef::set_collision_exclusions` refuses more than 64).
pub const MAX_EXCLUSION_BOXES: usize = 64;

/// The collision-exclusion boxes for a traveller's remaining path: the full
/// cell of each point, in path order, the nearest [`MAX_EXCLUSION_BOXES`]
/// kept and repeats dropped.
///
/// The pin empties a block's collision inside each box for the player, which
/// is how the jar's "empty for a traveller" is expressed here: the boxes cover
/// the run cells the ride crosses, so the tube's thin collision (see
/// [`tube_collision`]) does not stop the traveller.
pub fn exclusion_boxes(points: &[[f64; 3]]) -> Vec<[f64; 6]> {
    let mut boxes: Vec<[f64; 6]> = Vec::new();
    for point in points {
        if !point.iter().all(|at| at.is_finite()) {
            continue;
        }
        let [x, y, z] = [point[0].floor(), point[1].floor(), point[2].floor()];
        let cell = [x, y, z, x + 1.0, y + 1.0, z + 1.0];
        if !boxes.contains(&cell) {
            boxes.push(cell);
        }
        if boxes.len() == MAX_EXCLUSION_BOXES {
            break;
        }
    }
    boxes
}

/// How many path points behind the traveller the detached camera sits.
pub const CAMERA_BEHIND: usize = 3;

/// One frame's detached camera: where the drawn camera is and where it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    /// The camera position, blocks.
    pub position: [f64; 3],
    /// The horizontal look, degrees: 0 faces south (+Z), 90 west, -90 east.
    pub yaw: f32,
    /// The vertical look, degrees: negative looks up, positive down.
    pub pitch: f32,
}

/// The detached camera while the local traveller rides: at the ride's own path
/// point [`CAMERA_BEHIND`] points back, looking at the traveller
/// (`DetachedCameraController`'s orbit around the traveller, anchored on the
/// run instead of on the player's eye).
///
/// `None` when there is nothing to look at: the point and the traveller
/// coincide (the ride's first point is where the traveller stood).
pub fn detached_camera(point: [f64; 3], traveller: [f64; 3]) -> Option<CameraPose> {
    let look = sub(traveller, point);
    let length = distance(look, [0.0; 3]);
    if length <= f64::EPSILON {
        return None;
    }
    // Minecraft's view vector: x = -sin(yaw)cos(pitch), y = -sin(pitch),
    // z = cos(yaw)cos(pitch), read back for the direction to the traveller.
    Some(CameraPose {
        position: point,
        yaw: (-look[0]).atan2(look[2]).to_degrees() as f32,
        pitch: (-look[1] / length).asin().to_degrees() as f32,
    })
}

fn add([x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]) -> [i32; 3] {
    [x + dx, y + dy, z + dz]
}

fn addf([x, y, z]: [f64; 3], [dx, dy, dz]: [f64; 3]) -> [f64; 3] {
    [x + dx, y + dy, z + dz]
}

fn scale([x, y, z]: [f64; 3], by: f64) -> [f64; 3] {
    [x * by, y * by, z * by]
}

fn sub([x, y, z]: [f64; 3], [dx, dy, dz]: [f64; 3]) -> [f64; 3] {
    [x - dx, y - dy, z - dz]
}

/// The cross product, as `Vec3.cross`.
fn cross([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> [f64; 3] {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// A unit vector in the same direction, as `Vec3.normalize` (zero stays zero).
fn normalize(v: [f64; 3]) -> [f64; 3] {
    let length = distance(v, [0.0; 3]);
    if length <= f64::EPSILON {
        [0.0; 3]
    } else {
        scale(v, 1.0 / length)
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    distance_sq(a, b).sqrt()
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// Where one suction particle starts and how fast it leaves, from the entrance's
/// centre, the face the mouth points and three draws in `[0, 1)` (two doubles,
/// then a float, as the jar's `spawnSuctionParticle` takes them):
/// `TravelInteractTubeBlockEntity.spawnSuctionParticle`.
///
/// The particle starts on the mouth's outside, one to two blocks from the
/// centre plus a random offset across the mouth's face (half a block each way),
/// and flies back toward the centre at 0.05 blocks a tick.
pub fn suction_particle(
    centre: [f64; 3],
    facing: Dir,
    offset_a: f64,
    offset_b: f64,
    depth: f64,
) -> ([f64; 3], [f64; 3]) {
    // The particle lives on the mouth's outside: the jar takes the face
    // opposite the entrance's own and works in that face's plane.
    let out = facing.opposite();
    let normal = out.offset();
    // `face.getAxis()`: X faces get the Y axis first, Y and Z faces the X one.
    let tangent_a = match out {
        Dir::East | Dir::West => [0.0, 1.0, 0.0],
        Dir::North | Dir::South | Dir::Up | Dir::Down => [1.0, 0.0, 0.0],
    };
    let tangent_b = normalize(cross(normal, tangent_a));
    // The jar's spread: half a block each way on both tangents.
    let spread = 0.5;
    let start = addf(
        addf(centre, scale(normal, 1.0 + depth)),
        addf(
            scale(tangent_a, (offset_a - 0.5) * 2.0 * spread),
            scale(tangent_b, (offset_b - 0.5) * 2.0 * spread),
        ),
    );
    // Back toward the entrance, slowly: the particle's own tick accelerates it.
    (start, scale(normalize(sub(centre, start)), 0.05))
}

/// One tick of a suction particle: how far it moves along its initial velocity
/// and how opaque it is, from its age and lifetime (`SuctionParticle.tick`).
///
/// The velocity grows with the square of the progress through the lifetime
/// (`ACCELERATION_FACTOR = 5`), and the opacity rises to a half and falls back,
/// scaled to a third at most.
pub fn suction_step(age: i32, lifetime: i32, velocity: [f64; 3]) -> ([f64; 3], f32) {
    let progress = f64::from(age) / f64::from(lifetime.max(1));
    let multiplier = 5.0 * progress * progress;
    let fade = if progress < 0.5 {
        progress
    } else {
        0.5 - (progress - 0.5)
    };
    (scale(velocity, multiplier), (fade / 1.5).max(0.0) as f32)
}

/// The state a started sound reports, as the handle's `state` answers it: the
/// runtime's own copy, so the rule stays free of game types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundPhase {
    /// Not started yet: queued for the next audio update.
    Waiting,
    /// Playing.
    Playing,
    /// Over: it ended, was stopped, or its event is not in the resources.
    Stopped,
}

/// What a loop owner does this tick: start the loop, leave it, stop it, or
/// nothing. Both owned loops (an entrance's suction and a ride's travelling
/// sound) are this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopAction {
    /// The thing the loop belongs to is present and nothing is playing: start it.
    Start,
    /// The loop is waiting or playing: leave it alone.
    Keep,
    /// The thing emptied: stop the loop and drop its handle.
    Stop,
    /// Nothing to do.
    Idle,
}

/// The play/keep/stop rule both owned loops share. `wanted` is whether the thing
/// the loop belongs to is present (a mouth holding a traveller, a ride under
/// way); `phase` is the started loop's state, if one was started.
///
/// A loop that ended is not restarted while the same thing stays present: the
/// event may be missing from the resources, and replaying every tick would do
/// nothing but churn. The next presence starts a fresh one, because an ended
/// presence always stops and drops the handle.
pub fn loop_action(wanted: bool, phase: Option<SoundPhase>) -> LoopAction {
    match (wanted, phase) {
        (true, None) => LoopAction::Start,
        (true, Some(SoundPhase::Waiting | SoundPhase::Playing)) => LoopAction::Keep,
        // It ended (or its event is missing): do not replay every tick. The
        // ended presence below drops the handle, so the next one restarts.
        (true, Some(SoundPhase::Stopped)) => LoopAction::Idle,
        (false, Some(_)) => LoopAction::Stop,
        (false, None) => LoopAction::Idle,
    }
}

/// The state word the sounds readout names: the travelling loop's while its handle
/// exists (a ride is under way or just ended), else the suction loop's.
pub fn sounds_state(travel: Option<SoundPhase>, suction: Option<SoundPhase>) -> &'static str {
    match travel.or(suction) {
        None => "none",
        Some(SoundPhase::Waiting) => "waiting",
        Some(SoundPhase::Playing) => "playing",
        Some(SoundPhase::Stopped) => "stopped",
    }
}

/// The escape key's hold, charged as the jar's `TubeEscapeHandler.onClientTick`
/// charges it: while the player rides with the key held the charge grows by
/// `max(ESCAPE_FLOOR, charge) * ESCAPE_FLOOR` a tick, and a full charge sends the
/// escape packet that ends the ride; released, or with no ride, it decays and
/// can never fire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EscapeCharge {
    /// The charge after this tick, in `0..=1`.
    pub progress: f32,
    /// Whether the hold completed on this tick: the ride must end now.
    pub fired: bool,
}

/// The charge's smallest growth step (`Math.max(.10f, value)` in the jar): under
/// this the charge grows 0.01 a tick, above it by 10 %.
pub const ESCAPE_FLOOR: f32 = 0.10;
/// What a tick without the key held, or without a ride, takes off the charge.
pub const ESCAPE_DECAY: f32 = 0.05;

/// One tick of the escape hold. `held` is whether the registered key is down,
/// `riding` whether the local player is on a ride, `progress` the charge carried
/// from the last tick.
pub fn escape_step(progress: f32, held: bool, riding: bool) -> EscapeCharge {
    let progress = progress.clamp(0.0, 1.0);
    if !held || !riding {
        return EscapeCharge {
            progress: (progress - ESCAPE_DECAY).max(0.0),
            fired: false,
        };
    }
    if progress >= 1.0 {
        // The jar's `packetSent`: a completed hold is not sent again until it resets.
        return EscapeCharge {
            progress,
            fired: false,
        };
    }
    let charged = (progress + progress.max(ESCAPE_FLOOR) * ESCAPE_FLOOR).min(1.0);
    EscapeCharge {
        progress: charged,
        fired: charged >= 1.0,
    }
}

/// How long after a ride ends the traveller's one hit of immunity lasts: the jar's
/// `DEFAULT_TRAVEL_TIME` (2,000 ms) at 20 ticks a second, written by the same
/// `finishTravel` that starts the re-entry guard, so the two windows are one number.
pub const IMMUNITY_TICKS: i64 = 40;

/// What the damage hook does with one incoming hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageVerdict {
    /// Zero the hit's damage (the jar's `setNewDamage(0)`).
    pub zero: bool,
    /// Spend the one-shot immunity: the jar clears `hypertube_immunity` on the
    /// first hit, whether or not its window still lasts.
    pub consume: bool,
}

/// The jar's `ModServerEvents.onEntityHurt`: a traveller still riding is never
/// hurt, and the first hit after a ride is refused while the travel window
/// lasts. `immunity` is when the last ride's window ends (the jar's
/// `LAST_TRAVEL_TIME`), `None` once the hit it covered has been taken.
pub fn damage_verdict(riding: bool, immunity: Option<i64>, now: i64) -> DamageVerdict {
    if riding {
        // The riding branch returns before the tag is read: a hit on a rider
        // neither zeroes by the window nor spends the immunity.
        return DamageVerdict {
            zero: true,
            consume: false,
        };
    }
    match immunity {
        Some(expires) => DamageVerdict {
            zero: now <= expires,
            consume: true,
        },
        None => DamageVerdict {
            zero: false,
            consume: false,
        },
    }
}

/// The jar's `ModServerEvents.playerBreakBlock`: a player who is travelling
/// breaks no block (the jar cancels every `BlockEvent.BreakEvent` of one
/// carrying the travel tag).
pub fn break_refused(riding: bool) -> bool {
    riding
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight line of cells: `cells` maps a position to what it holds.
    struct Row {
        cells: Vec<([i32; 3], Cell)>,
    }

    impl Row {
        fn new(cells: Vec<([i32; 3], Cell)>) -> Row {
            Row { cells }
        }
    }

    impl World for Row {
        fn cell(&mut self, pos: [i32; 3]) -> Cell {
            self.cells
                .iter()
                .find(|(at, _)| *at == pos)
                .map_or(Cell::Other, |(_, cell)| *cell)
        }
    }

    /// The speed the glue rides at: the jar's own number at the minimum speed.
    const SPEED: f64 = 0.5;

    fn tubes(from_x: i32, count: i32) -> Vec<([i32; 3], Cell)> {
        (from_x..from_x + count)
            .map(|x| ([x, 5, 0], Cell::Tube(Axis::EastWest)))
            .collect()
    }

    #[test]
    fn speed_is_the_jars_curve() {
        assert!((travel_speed(NEEDED_SPEED) - 0.5).abs() < 1e-4);
        assert!((travel_speed(32.0) - 0.5667).abs() < 1e-3);
        // The jar's 0.4333 constant leaves 256 rpm at 1.49997, not exactly 1.5.
        assert!((travel_speed(256.0) - 1.5).abs() < 1e-3);
        assert!((travel_speed(8.0) - 0.25).abs() < 1e-3);
        // Below the minimum, an entrance never opens: the curve still answers.
        assert!(travel_speed(0.0) < 1e-6);
        assert_eq!(travel_speed(f32::NAN), 0.0);
    }

    #[test]
    fn dir_names_round_trip() {
        for dir in [
            Dir::North,
            Dir::East,
            Dir::South,
            Dir::West,
            Dir::Up,
            Dir::Down,
        ] {
            assert_eq!(Dir::from_name(dir.name()), Some(dir));
            assert_eq!(Dir::from_name(dir.name()).unwrap().step(), dir.step());
            assert_eq!(dir.opposite().opposite(), dir);
        }
        assert_eq!(Dir::from_name("northeast"), None);
    }

    #[test]
    fn placement_facing_follows_the_look() {
        // Yaw 0 looks south (+Z); 90 west; 180 north; 270 east.
        assert_eq!(Dir::from_look(0.0, 0.0), Dir::South);
        assert_eq!(Dir::from_look(90.0, 0.0), Dir::West);
        assert_eq!(Dir::from_look(-90.0, 0.0), Dir::East);
        assert_eq!(Dir::from_look(180.0, 0.0), Dir::North);
        assert_eq!(Dir::from_look(-180.0, 0.0), Dir::North);
        assert_eq!(Dir::from_look(0.0, -60.0), Dir::Up);
        assert_eq!(Dir::from_look(0.0, 60.0), Dir::Down);
        // 22.5 degrees rounds to south, 67.5 to west.
        assert_eq!(Dir::from_look(22.5, 0.0), Dir::South);
        assert_eq!(Dir::from_look(67.5, 0.0), Dir::West);
    }

    #[test]
    fn a_run_of_tubes_ends_at_the_last_tube() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 4));
        let run = plan(entrance, Dir::East, &mut world).expect("a four-tube run");
        assert_eq!(run.points.len(), 5);
        assert_eq!(run.points[0], centre(entrance));
        assert_eq!(run.points[4], centre([3, 5, 0]));
        assert!(!run.ends_at_entrance);
        assert_eq!(run.exit, [3.5 + EXIT_PAST_TUBE, 5.5, 0.5]);
    }

    #[test]
    fn a_run_between_two_entrances_leaves_past_the_far_one() {
        let entrance = [-1, 5, 0];
        let mut cells = tubes(0, 2);
        cells.push(([2, 5, 0], Cell::Entrance(Dir::West)));
        let mut world = Row::new(cells);
        let run = plan(entrance, Dir::East, &mut world).expect("a run with a far entrance");
        assert_eq!(run.points.len(), 4);
        assert!(run.ends_at_entrance);
        assert_eq!(run.points[3], centre([2, 5, 0]));
        // 1.5 blocks past the far entrance's centre, along the travel direction.
        assert_eq!(run.exit, [2.5 + EXIT_PAST_ENTRANCE, 5.5, 0.5]);
    }

    #[test]
    fn a_too_short_run_does_not_travel() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 1));
        assert_eq!(plan(entrance, Dir::East, &mut world), None);
        // Two entrances face to face with nothing between them: still too short.
        let mut world = Row::new(vec![([0, 5, 0], Cell::Entrance(Dir::West))]);
        assert_eq!(plan(entrance, Dir::East, &mut world), None);
        // A mouth facing the air.
        let mut world = Row::new(Vec::new());
        assert_eq!(plan(entrance, Dir::East, &mut world), None);
    }

    #[test]
    fn a_solid_wall_stops_the_run() {
        let entrance = [-1, 5, 0];
        let mut cells = tubes(0, 2);
        cells.push(([2, 5, 0], Cell::Other));
        cells.push(([3, 5, 0], Cell::Tube(Axis::EastWest)));
        let mut world = Row::new(cells);
        let run = plan(entrance, Dir::East, &mut world).expect("two tubes before the wall");
        assert_eq!(run.points.len(), 3);
        assert_eq!(run.points[2], centre([1, 5, 0]));
        assert_eq!(run.exit, [1.5 + EXIT_PAST_TUBE, 5.5, 0.5]);
    }

    #[test]
    fn a_tube_is_followed_only_along_its_axis() {
        let entrance = [-1, 5, 0];
        let mut cells = tubes(0, 2);
        // A corner tube one block south of the run: its state names north/south,
        // so the east/west run is not followed into it.
        cells.push(([2, 5, 1], Cell::Tube(Axis::NorthSouth)));
        cells.push(([2, 5, 0], Cell::Tube(Axis::EastWest)));
        let mut world = Row::new(cells);
        let run = plan(entrance, Dir::East, &mut world).expect("the straight part");
        assert_eq!(run.points.len(), 4);
        assert_eq!(run.points[3], centre([2, 5, 0]));
        assert_eq!(run.exit, [2.5 + EXIT_PAST_TUBE, 5.5, 0.5]);
    }

    #[test]
    fn a_run_follows_a_corner() {
        // An L like the in-game leg: entrance at x=-1 facing east, six tubes east,
        // a corner tube, six tubes south, a far entrance facing north.
        let entrance = [-1, 5, 0];
        let mut cells: Vec<([i32; 3], Cell)> = (0..6)
            .map(|x| ([x, 5, 0], Cell::Tube(Axis::EastWest)))
            .collect();
        cells.push(([6, 5, 0], Cell::Tube(Axis::NorthSouth)));
        cells.extend((1..7).map(|z| ([6, 5, z], Cell::Tube(Axis::NorthSouth))));
        cells.push(([6, 5, 7], Cell::Entrance(Dir::North)));
        let mut world = Row::new(cells);
        let run = plan(entrance, Dir::East, &mut world).expect("the L run");
        // entrance + 6 tubes east + the corner's two curve points + 6 tubes
        // south + far entrance.
        assert_eq!(run.points.len(), 16);
        assert!(
            !run.points.contains(&centre([6, 5, 0])),
            "the corner's centre is not a path point: the curve rounds it"
        );
        assert_eq!(
            run.points[9],
            centre([6, 5, 1]),
            "the first tube after the turn"
        );
        assert_eq!(run.points[15], centre([6, 5, 7]), "the far entrance");
        assert!(run.ends_at_entrance);
        // 1.5 past the far entrance's centre, along the last direction (south).
        assert_eq!(run.exit, [6.5, 5.5, 7.5 + EXIT_PAST_ENTRANCE]);
    }

    #[test]
    fn a_corner_takes_the_first_face_of_its_axis() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(vec![
            ([0, 5, 0], Cell::Tube(Axis::EastWest)),
            ([1, 5, 0], Cell::Tube(Axis::NorthSouth)),
            ([1, 5, -1], Cell::Tube(Axis::NorthSouth)),
            ([1, 5, 1], Cell::Tube(Axis::NorthSouth)),
        ]);
        let run = plan(entrance, Dir::East, &mut world).expect("the corner");
        // The jar lists north before south, so the run leaves north, not south.
        // The last point is the tube it leaves into; the corner's own centre is
        // replaced by the curve's two points.
        assert_eq!(run.points.len(), 5);
        assert_eq!(run.points.last(), Some(&centre([1, 5, -1])));
        assert!(!run.points.contains(&centre([1, 5, 0])));
        assert_eq!(run.exit, [1.5, 5.5, -0.5 - EXIT_PAST_TUBE]);
    }

    #[test]
    fn a_tubes_axis_is_the_first_state_flag_the_jar_keeps() {
        assert_eq!(Axis::from_state(false, false, false), None);
        assert_eq!(Axis::from_state(true, false, false), Some(Axis::NorthSouth));
        // north/south outranks east/west, which outranks up/down (the jar's precedence).
        assert_eq!(Axis::from_state(true, true, true), Some(Axis::NorthSouth));
        assert_eq!(Axis::from_state(false, true, true), Some(Axis::EastWest));
        assert_eq!(Axis::from_state(false, false, true), Some(Axis::UpDown));
        // The two faces of an axis, in the order the jar lists them.
        assert_eq!(Axis::NorthSouth.faces(), [Dir::North, Dir::South]);
        assert_eq!(Axis::EastWest.faces(), [Dir::East, Dir::West]);
        assert_eq!(Axis::UpDown.faces(), [Dir::Up, Dir::Down]);
    }

    #[test]
    fn a_vertical_run_exits_downwards() {
        let entrance = [0, 20, 0];
        let mut cells: Vec<([i32; 3], Cell)> = (0..2)
            .map(|i| ([0, 19 - i, 0], Cell::Tube(Axis::UpDown)))
            .collect();
        cells.push(([0, 17, 0], Cell::Entrance(Dir::Up)));
        let mut world = Row::new(cells);
        let run = plan(entrance, Dir::Down, &mut world).expect("a downward run");
        assert_eq!(run.points.len(), 4);
        assert_eq!(run.exit, [0.5, 17.5 - EXIT_PAST_ENTRANCE, 0.5]);
    }

    #[test]
    fn a_ride_advances_the_jars_speed_a_tick() {
        let entrance = [-1, 5, 0];
        let mut cells = tubes(0, 2);
        cells.push(([2, 5, 0], Cell::Entrance(Dir::West)));
        let mut world = Row::new(cells);
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        // A traveller already in the mouth: the path is the three tubes plus the
        // 1.5-block exit, 4.5 blocks at 0.5 a tick.
        let mut ride = Ride::start(centre(entrance), &run, SPEED);
        assert!(!ride.finished());
        assert!(ride.advance());
        let after_one = ride.position();
        assert!((after_one[0] - 0.0).abs() < 1e-9, "{after_one:?}");
        assert!((after_one[1] - 5.5).abs() < 1e-9, "{after_one:?}");
        let mut ticks = 1;
        loop {
            ticks += 1;
            if !ride.advance() {
                break;
            }
            assert!(ticks < 1000, "the ride never finished");
        }
        assert_eq!(ticks, 9, "4.5 blocks at 0.5 a tick");
        assert_eq!(ride.position(), run.exit);
        assert!(ride.finished());
        // Finished rides stay finished.
        assert!(!ride.advance());
        assert_eq!(ride.position(), run.exit);
    }

    #[test]
    fn a_ride_never_overshoots_its_end() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 3));
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        let mut ride = Ride::start(centre(entrance), &run, 100.0);
        assert!(!ride.advance());
        assert!(ride.finished());
        assert_eq!(ride.position(), run.exit);
    }

    #[test]
    fn a_finished_ride_leaves_the_jars_exit_momentum() {
        // TravelManager.finishTravel: setDeltaMovement(lastDir * max(speed, 1)).
        let east = Dir::East.offset();
        assert_eq!(
            exit_velocity(east, SPEED),
            [1.0, 0.0, 0.0],
            "0.5 floors at 1"
        );
        assert_eq!(exit_velocity(east, 1.0), [1.0, 0.0, 0.0]);
        // Above 1 the ride's own speed is kept.
        assert_eq!(exit_velocity(east, 1.5), [1.5, 0.0, 0.0]);
        // Only the direction matters: a longer segment is normalized.
        let long = exit_velocity([3.0, 4.0, 0.0], SPEED);
        assert!(
            (long[0] - 0.6).abs() < 1e-12 && (long[1] - 0.8).abs() < 1e-12,
            "{long:?}"
        );
        // A degenerate direction leaves no momentum.
        assert_eq!(exit_velocity([0.0; 3], SPEED), [0.0; 3]);
        // A real ride: east along the run, so its exit pushes east, and a
        // faster ride leaves faster.
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 3));
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        let mut ride = Ride::start(centre(entrance), &run, SPEED);
        while ride.advance() {}
        assert_eq!(ride.exit_momentum(), [1.0, 0.0, 0.0]);
        let mut fast = Ride::start(centre(entrance), &run, 2.0);
        while fast.advance() {}
        assert_eq!(fast.exit_momentum(), [2.0, 0.0, 0.0]);
    }

    #[test]
    fn an_escape_shoots_the_traveller_where_they_look() {
        // TravelManager.finishTravel(forced) - the escape's exit - takes
        // lastDir from the player's look, not from the run's direction, and
        // then leaves with `lastDir * max(speed, 1)` as every exit does.
        let close =
            |got: [f64; 3], want: [f64; 3]| got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9);
        // Yaw 0 faces south (+Z), -90 east, 180 north; pitch 90 looks down.
        assert!(close(look_vector(0.0, 0.0), [0.0, 0.0, 1.0]));
        assert!(close(look_vector(-90.0, 0.0), [1.0, 0.0, 0.0]));
        assert!(close(look_vector(180.0, 0.0), [0.0, 0.0, -1.0]));
        assert!(close(look_vector(0.0, 90.0), [0.0, -1.0, 0.0]));
        assert!(close(look_vector(0.0, -90.0), [0.0, 1.0, 0.0]));
        // A diagonal look is normalized, not left at its raw components.
        let southeast = f64::sqrt(0.5);
        assert!(close(look_vector(-45.0, 0.0), [southeast, 0.0, southeast]));
        // The exit keeps the jar's 1.0 floor: the look at 0.5 a tick.
        assert!(close(
            exit_velocity(look_vector(-90.0, 0.0), SPEED),
            [1.0, 0.0, 0.0]
        ));
    }

    #[test]
    fn a_traveller_behind_the_mouth_starts_from_where_they_stand() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 3));
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        // The entry cell's centre: one block behind the mouth, feet on the floor.
        let start = centre(entry_cell(entrance, Dir::East));
        let start = [start[0], 5.0, start[2]];
        let mut ride = Ride::start(start, &run, SPEED);
        assert_eq!(ride.position(), start);
        assert!(ride.advance());
        let after_one = ride.position();
        // 0.5 of the 1.118-block pull to the mouth, along it: x rises, y rises.
        assert!(after_one[0] > start[0] && after_one[0] < centre(entrance)[0]);
        assert!(after_one[1] > start[1] && after_one[1] < centre(entrance)[1]);
    }

    #[test]
    fn a_ride_at_no_speed_does_not_hang() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 3));
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        let mut ride = Ride::start(centre(entrance), &run, 0.0);
        assert!(ride.finished());
        assert!(!ride.advance());
    }

    #[test]
    fn a_ride_names_the_point_behind_its_traveller() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 4));
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        let mut ride = Ride::start(centre(entrance), &run, SPEED);
        // Before it moves, the ride's first point is the one behind it.
        assert_eq!(ride.point_behind(CAMERA_BEHIND), centre(entrance));
        // Eight ticks at 0.5: four segments done, so the traveller is at tube 3
        // and three points back is tube 0.
        for _ in 0..8 {
            ride.advance();
        }
        assert_eq!(ride.position(), centre([3, 5, 0]));
        assert_eq!(ride.point_behind(CAMERA_BEHIND), centre([0, 5, 0]));
    }

    #[test]
    fn a_detached_camera_looks_from_the_path_at_the_traveller() {
        // A straight run along +X, the traveller ahead of the anchor: the look
        // is east, level (yaw -90, pitch 0).
        let pose = detached_camera([1.5, 5.5, 0.5], [4.0, 5.5, 0.5]).expect("a pose");
        assert_eq!(pose.position, [1.5, 5.5, 0.5]);
        assert!((pose.yaw + 90.0).abs() < 1e-4, "{pose:?}");
        assert!(pose.pitch.abs() < 1e-4, "{pose:?}");
        // A traveller below the anchor: yaw 0, pitch +90 (looking down).
        let down = detached_camera([0.5, 10.5, 0.5], [0.5, 7.5, 0.5]).expect("a pose");
        assert!(down.yaw.abs() < 1e-4, "{down:?}");
        assert!((down.pitch - 90.0).abs() < 1e-4, "{down:?}");
        // After a corner, looking south along the new axis: yaw 0.
        let south = detached_camera([6.5, 5.5, 0.5], [6.5, 5.5, 3.0]).expect("a pose");
        assert!(south.yaw.abs() < 1e-4, "{south:?}");
        // Nothing to look at: the anchor is the traveller.
        assert_eq!(detached_camera([1.0, 2.0, 3.0], [1.0, 2.0, 3.0]), None);
    }

    #[test]
    fn the_mouth_is_the_cell_behind_the_entrance() {
        let entrance = [4, 6, 4];
        assert_eq!(entry_cell(entrance, Dir::East), [3, 6, 4]);
        assert_eq!(entry_cell(entrance, Dir::North), [4, 6, 5]);
        assert_eq!(entry_cell(entrance, Dir::Down), [4, 7, 4]);
        assert!(starts_ride([3, 6, 4], entrance, Dir::East));
        assert!(!starts_ride([5, 6, 4], entrance, Dir::East));
    }

    #[test]
    fn the_reentry_guard_lasts_two_seconds() {
        assert!(may_enter(0, None));
        assert!(!may_enter(10, Some(0)));
        assert!(!may_enter(39, Some(0)));
        assert!(may_enter(40, Some(0)));
    }

    #[test]
    fn the_tube_axis_names_match_the_block_state() {
        assert_eq!(Dir::North.axis(), "north_south");
        assert_eq!(Dir::South.axis(), "north_south");
        assert_eq!(Dir::East.axis(), "east_west");
        assert_eq!(Dir::West.axis(), "east_west");
        assert_eq!(Dir::Up.axis(), "up_down");
        assert_eq!(Dir::Down.axis(), "up_down");
    }

    #[test]
    fn the_default_blacklist_lets_every_kind_but_two_travel() {
        let config = EntityListConfig::default();
        for kind in [
            "minecraft:player",
            "minecraft:villager",
            "minecraft:wandering_trader",
            "minecraft:cow",
            "minecraft:armor_stand",
        ] {
            assert!(
                may_travel_with(&config, kind, false, false),
                "{kind} must travel"
            );
        }
        for kind in ["minecraft:wither", "minecraft:ender_dragon"] {
            assert!(
                !may_travel_with(&config, kind, false, false),
                "{kind} must stay"
            );
        }
        // A blacklist names exact registry ids: another namespace's `wither`, or a kind no
        // list mentions, still travels.
        assert!(may_travel_with(&config, "other:wither", false, false));
    }

    #[test]
    fn the_entity_sweep_runs_every_ten_ticks() {
        assert_eq!(ENTITY_SWEEP_TICKS, 10);
        assert!(!sweep_due(0), "the tick counter starts at 1");
        assert!(!sweep_due(ENTITY_SWEEP_TICKS - 1));
        assert!(sweep_due(ENTITY_SWEEP_TICKS));
        assert!(!sweep_due(ENTITY_SWEEP_TICKS + 1));
        assert!(sweep_due(3 * ENTITY_SWEEP_TICKS));
    }

    #[test]
    fn the_lock_and_the_sneak_decide_the_pull() {
        // Unlocked (the entrance's automatic mode): a standing traveller is pulled and
        // a sneaking one is refused.
        assert!(may_pull(0, None, false, false));
        assert!(!may_pull(0, None, true, false), "sneak refuses the pull");
        // Locked (manual mode): only a sneaking traveller enters.
        assert!(
            !may_pull(0, None, false, true),
            "a locked entrance takes no standing traveller"
        );
        assert!(may_pull(0, None, true, true));
        // The re-entry guard applies in both modes.
        assert!(!may_pull(REENTRY_TICKS - 1, Some(0), false, false));
        assert!(!may_pull(REENTRY_TICKS - 1, Some(0), true, true));
        assert!(may_pull(REENTRY_TICKS, Some(0), false, false));
        assert!(may_pull(REENTRY_TICKS, Some(0), true, true));
    }

    #[test]
    fn an_entrance_opens_for_a_nearby_traveller() {
        // The jar's nearby box is AABB.ofSize(center, 6, 6, 6): 3 blocks each way.
        assert!(
            near_entrance([200.5, 101.5, 0.5], [200, 101, 0]),
            "the mouth's own cell"
        );
        assert!(
            near_entrance([203.5, 101.5, 0.5], [200, 101, 0]),
            "3 blocks east: the box's face"
        );
        assert!(
            !near_entrance([203.51, 101.5, 0.5], [200, 101, 0]),
            "past the box"
        );
        assert!(
            !near_entrance([200.5, 104.51, 0.5], [200, 101, 0]),
            "above the box"
        );
        // The jar's canOpen: a nearby traveller, and the entrance unlocked, the
        // traveller sneaking, or the traveller already travelling.
        assert!(!can_open(false, false, false, false), "nobody nearby");
        assert!(can_open(true, false, false, false), "unlocked");
        assert!(
            !can_open(true, true, false, false),
            "locked refuses a standing traveller"
        );
        assert!(
            can_open(true, true, true, false),
            "a sneak opens a locked one"
        );
        assert!(
            can_open(true, true, false, true),
            "a travel tag keeps it open"
        );
    }

    #[test]
    fn the_open_state_follows_the_jars_transitions() {
        assert_eq!(open_action(true, false), Some(true), "closed with someone");
        assert_eq!(open_action(true, true), None, "already open");
        assert_eq!(open_action(false, true), Some(false), "open with nobody");
        assert_eq!(open_action(false, false), None, "already closed");
    }

    #[test]
    fn a_mouth_is_filled_by_a_block_and_open_to_air_and_fluids() {
        // An unloaded cell holds nothing.
        assert!(!has_block_in_front(None));
        // Air's states and the liquids have no collision shape: a traveller can stand
        // in them, so they are open.
        for open in [
            "minecraft:air",
            "minecraft:cave_air",
            "minecraft:void_air",
            "minecraft:water",
            "minecraft:lava",
        ] {
            assert!(!has_block_in_front(Some(open)), "{open}");
        }
        for filled in [
            "create_hypertube:hypertube",
            "create_hypertube:hypertube_entrance",
            "minecraft:stone",
        ] {
            assert!(has_block_in_front(Some(filled)), "{filled}");
        }
    }

    #[test]
    fn water_waterlogs_and_anything_else_does_not() {
        assert!(waterlogs(true, 8));
        assert!(waterlogs(true, 1), "a flowing water is still water");
        assert!(!waterlogs(true, 0), "the empty fluid is not water");
        assert!(!waterlogs(false, 8), "lava does not waterlog");
    }

    #[test]
    fn a_signal_edge_toggles_the_entrance_lock() {
        // A fresh entrance is locked and unpowered (the jar's LOCKED true, POWERED false):
        // the signal's arrival unlocks it and marks it powered.
        assert_eq!(lock_step(true, false, true), (false, true));
        // A second update with the same signal changes nothing: the edge decides, not
        // the level (the update runs many times per setBlock).
        assert_eq!(lock_step(false, true, true), (false, true));
        // The signal leaving toggles it back, and a quiet block stays as it is.
        assert_eq!(lock_step(false, true, false), (true, false));
        assert_eq!(lock_step(true, false, false), (true, false));
    }

    #[test]
    fn an_entity_stands_in_the_cell_its_feet_are_in() {
        assert_eq!(feet_cell([199.5, 101.0, 0.5]), [199, 101, 0]);
        // Negative coordinates floor downwards, as `BlockPos.containing` does.
        assert_eq!(feet_cell([-0.5, 64.2, -0.5]), [-1, 64, -1]);
        assert_eq!(feet_cell([3.0, 5.99, 7.0]), [3, 5, 7]);
    }

    /// The jar's entity-list defaults with one mode.
    fn with_mode(mode: EntityListMode) -> EntityListConfig {
        EntityListConfig {
            mode,
            ..EntityListConfig::default()
        }
    }

    #[test]
    fn the_entity_list_modes_are_the_jars() {
        use EntityListMode::*;
        for mode in [TagOnly, Whitelist, Blacklist, TagWithBlacklist] {
            assert_eq!(EntityListMode::from_name(mode.name()), Some(mode));
        }
        // The config writes the constant's name; a player may type it in any case.
        assert_eq!(EntityListMode::from_name(" whitelist "), Some(Whitelist));
        assert_eq!(
            EntityListMode::from_name("TAG_WITH_BLACKLIST"),
            Some(TagWithBlacklist)
        );
        assert_eq!(EntityListMode::from_name("EVERYTHING"), None);
    }

    #[test]
    fn the_whitelist_mode_takes_only_listed_kinds() {
        let mut config = with_mode(EntityListMode::Whitelist);
        config.whitelist = vec!["minecraft:villager".to_owned()];
        let travels = |kind: &str, in_tag: bool| may_travel_with(&config, kind, in_tag, false);
        // The tag does not matter in this mode.
        assert!(travels("minecraft:villager", false));
        assert!(travels("minecraft:villager", true));
        assert!(!travels("minecraft:cow", true), "not whitelisted");
    }

    #[test]
    fn the_blacklist_mode_refuses_only_listed_kinds() {
        let config = EntityListConfig::default();
        let travels = |kind: &str| may_travel_with(&config, kind, false, false);
        assert!(!travels("minecraft:wither"));
        assert!(travels("minecraft:cow"));
        // The blacklist names exact registry ids, not a suffix.
        assert!(travels("other:wither"));
    }

    #[test]
    fn the_tag_modes_read_the_traveller_tag() {
        let tag_only = with_mode(EntityListMode::TagOnly);
        assert!(may_travel_with(&tag_only, "minecraft:cow", true, false));
        assert!(
            !may_travel_with(&tag_only, "minecraft:zombie", false, false),
            "TAG_ONLY rides tag members only, whatever the blacklist says"
        );
        let tag_and_blacklist = with_mode(EntityListMode::TagWithBlacklist);
        assert!(may_travel_with(
            &tag_and_blacklist,
            "minecraft:cow",
            true,
            false
        ));
        assert!(
            !may_travel_with(&tag_and_blacklist, "minecraft:wither", true, false),
            "the blacklist still refuses a tag member"
        );
        assert!(
            !may_travel_with(&tag_and_blacklist, "minecraft:zombie", false, false),
            "the tag still refuses a non-member"
        );
    }

    #[test]
    fn a_spectator_never_travels_in_any_mode() {
        for mode in [
            EntityListMode::TagOnly,
            EntityListMode::Whitelist,
            EntityListMode::Blacklist,
            EntityListMode::TagWithBlacklist,
        ] {
            let config = with_mode(mode);
            assert!(
                !may_travel_with(&config, "minecraft:player", true, true),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn a_config_parses_its_jars_keys() {
        let text = r#"
            # a comment
            [Travel Settings]
            entityListMode = "WHITELIST"
            entityWhitelist = ["minecraft:villager", "minecraft:cow"]
            entityBlacklist = ["minecraft:pig"]
            speedMultiplier = 2.0
        "#;
        let config = parse_entity_list(text);
        assert_eq!(config.mode, EntityListMode::Whitelist);
        assert_eq!(
            config.whitelist,
            vec!["minecraft:villager".to_owned(), "minecraft:cow".to_owned()]
        );
        assert_eq!(config.blacklist, vec!["minecraft:pig".to_owned()]);
        let default = EntityListConfig::default();
        // Missing keys keep the jar's defaults.
        assert_eq!(parse_entity_list(""), default);
        // A mode or list that cannot be read keeps the default too.
        let bad_mode = parse_entity_list("entityListMode = \"SIDEWAYS\"");
        assert_eq!(bad_mode.mode, EntityListMode::Blacklist);
        let bad_list = parse_entity_list("entityWhitelist = [oops");
        assert_eq!(bad_list.whitelist, default.whitelist);
    }

    #[test]
    fn the_default_config_is_written_and_read_back() {
        let default = EntityListConfig::default();
        let text = format_entity_list(&default);
        let mode_line = "entityListMode = \"BLACKLIST\"";
        assert!(text.contains(mode_line), "{text}");
        assert_eq!(
            parse_entity_list(&text),
            default,
            "the written file reads back as the default"
        );
        let other = EntityListConfig {
            mode: EntityListMode::TagOnly,
            whitelist: vec!["minecraft:salmon".to_owned()],
            ..EntityListConfig::default()
        };
        assert_eq!(parse_entity_list(&format_entity_list(&other)), other);
    }

    #[test]
    fn a_speed_multiplier_scales_the_tubes_kinetic_speed() {
        assert!((ride_speed(1.0) - 0.5).abs() < 1e-4);
        // The jar multiplies the kinetic speed before its curve, so 2x is
        // travel_speed(32), not twice the ride: the curve's first term saturates.
        assert!((ride_speed(2.0) - travel_speed(2.0 * NEEDED_SPEED)).abs() < 1e-6);
        assert!((ride_speed(2.0) - 0.5667).abs() < 1e-3);
        assert!(
            ride_speed(2.0) < 1.0,
            "the multiplier is applied before the curve"
        );
        // The jar's declared range (0.5..=99) is what a value is held to.
        assert_eq!(ride_speed(0.1), ride_speed(0.5));
        assert_eq!(ride_speed(1_000.0), ride_speed(99.0));
        assert_eq!(ride_speed(f64::NAN), ride_speed(1.0));
    }

    #[test]
    fn the_speed_multiplier_is_read_and_written() {
        let config = parse_server_config("speedMultiplier = 2.0");
        assert_eq!(config.speed_multiplier, 2.0);
        assert_eq!(config.entity_list, EntityListConfig::default());
        // Absent or unreadable keeps the jar's default.
        assert_eq!(parse_server_config("").speed_multiplier, 1.0);
        assert_eq!(
            parse_server_config("speedMultiplier = oops").speed_multiplier,
            1.0
        );
        // The jar's declared range is enforced on a read value.
        assert_eq!(
            parse_server_config("speedMultiplier = 0.1").speed_multiplier,
            0.5
        );
        assert_eq!(
            parse_server_config("speedMultiplier = 1000").speed_multiplier,
            99.0
        );
        // The written file carries it, and reads back.
        let other = ServerConfig {
            speed_multiplier: 2.5,
            ..ServerConfig::default()
        };
        let text = format_server_config(&other);
        assert!(text.contains("speedMultiplier = 2.5"), "{text}");
        assert_eq!(parse_server_config(&text), other);
        assert!(
            format_server_config(&ServerConfig::default()).contains("speedMultiplier = 1.0"),
            "the default file names the jar's default"
        );
    }

    #[test]
    fn a_suction_particle_starts_outside_the_mouth_and_flies_in() {
        let centre = [10.5, 5.5, 0.5];
        // An entrance facing east: the mouth opens west, so the particle starts
        // west of the centre, and the middle draws leave it on the axis.
        let (start, motion) = suction_particle(centre, Dir::East, 0.5, 0.5, 0.0);
        assert_eq!(start, [9.5, 5.5, 0.5]);
        assert!((motion[0] - 0.05).abs() < 1e-12, "{motion:?}");
        assert!(
            motion[1].abs() < 1e-12 && motion[2].abs() < 1e-12,
            "{motion:?}"
        );
        // The two draws spread it across the mouth's face: half a block up and
        // half a block along the face's second tangent, and the depth draw adds
        // a whole block to the distance.
        let (start, _) = suction_particle(centre, Dir::East, 1.0, 0.0, 0.5);
        assert!((start[0] - 9.0).abs() < 1e-12, "{start:?}");
        assert!((start[1] - 6.0).abs() < 1e-12, "{start:?}");
        assert!((start[2] - 1.0).abs() < 1e-12, "{start:?}");
        // A mouth pointing down opens up: the particle starts above the centre
        // and falls toward it. For a vertical face the jar's first tangent is X.
        let (start, motion) = suction_particle(centre, Dir::Down, 0.5, 0.5, 0.0);
        assert_eq!(start, [10.5, 6.5, 0.5]);
        assert!((motion[1] + 0.05).abs() < 1e-12, "{motion:?}");
    }

    #[test]
    fn a_suction_particle_accelerates_and_fades_by_its_age() {
        let velocity = [0.05, 0.0, 0.0];
        // A new particle has not moved and is invisible.
        let (delta, alpha) = suction_step(0, 15, velocity);
        assert_eq!(delta, [0.0; 3]);
        assert_eq!(alpha, 0.0);
        // Halfway through: 5 * 0.5^2 = 1.25 times the velocity, at its most opaque
        // (0.5 of the way up the fade, over the 1.5 scale).
        let (delta, alpha) = suction_step(15, 30, [0.04, 0.0, 0.0]);
        assert!((delta[0] - 0.05).abs() < 1e-12, "{delta:?}");
        assert!((alpha - 1.0 / 3.0).abs() < 1e-6, "{alpha}");
        // At the end: five times the velocity, fully transparent again.
        let (delta, alpha) = suction_step(15, 15, velocity);
        assert!((delta[0] - 0.25).abs() < 1e-12, "{delta:?}");
        assert_eq!(alpha, 0.0);
        // Past the end the game removes it; the fade clamps at zero, never negative.
        let (_, alpha) = suction_step(20, 15, velocity);
        assert_eq!(alpha, 0.0);
    }

    #[test]
    fn a_loop_plays_while_wanted_and_stops_when_it_ends() {
        // A wanted loop with nothing playing starts...
        assert_eq!(loop_action(true, None), LoopAction::Start);
        // ... and a waiting or playing loop is left alone, never restarted.
        assert_eq!(
            loop_action(true, Some(SoundPhase::Waiting)),
            LoopAction::Keep
        );
        assert_eq!(
            loop_action(true, Some(SoundPhase::Playing)),
            LoopAction::Keep
        );
        // A loop that ended is not restarted while the same thing stays present.
        assert_eq!(
            loop_action(true, Some(SoundPhase::Stopped)),
            LoopAction::Idle
        );
        // The thing ended: a waiting, playing or already-over loop is stopped
        // (and its handle dropped), and with no handle there is nothing to do.
        for phase in [
            Some(SoundPhase::Waiting),
            Some(SoundPhase::Playing),
            Some(SoundPhase::Stopped),
        ] {
            assert_eq!(loop_action(false, phase), LoopAction::Stop, "{phase:?}");
        }
        assert_eq!(loop_action(false, None), LoopAction::Idle);
    }

    #[test]
    fn the_travelling_sound_names_the_readout_while_it_exists() {
        // Nothing playing: the readout names no loop.
        assert_eq!(sounds_state(None, None), "none");
        // The suction loop alone, as the entrance's leg reads it.
        assert_eq!(sounds_state(None, Some(SoundPhase::Waiting)), "waiting");
        assert_eq!(sounds_state(None, Some(SoundPhase::Playing)), "playing");
        // The travelling loop outranks it while its handle exists: a ride's
        // sound is what the readout names, whatever the entrance loop does.
        let playing = Some(SoundPhase::Playing);
        assert_eq!(sounds_state(Some(SoundPhase::Playing), None), "playing");
        assert_eq!(sounds_state(playing, playing), "playing");
        assert_eq!(sounds_state(Some(SoundPhase::Stopped), playing), "stopped");
    }

    #[test]
    fn a_corner_is_a_bezier_not_a_right_angle() {
        // The L of `a_corner_takes_the_first_face_of_its_axis`: the run comes in
        // east at (0.5, 5.5, 0.5) and leaves north from (1.5, 5.5, -0.5). The
        // jar's `BezierConnection` puts each control point 0.4 of the chord
        // along its end's travel direction and samples the cubic
        // max(3, distance) times.
        let from = centre([0, 5, 0]);
        let to = centre([1, 5, -1]);
        let points = bezier_points(from, Dir::East, to, Dir::North);
        // A 1.414-block chord samples at 3 segments: two interior points.
        assert_eq!(points.len(), 2);
        // Hand-computed from the cubic with control points
        // (1.0656854249492382, 5.5, 0.5) and (1.5, 5.5, 0.06568542494923812):
        let want = [
            [1.010675003681143, 5.5, 0.36644861295168263],
            [1.3664486129516824, 5.5, 0.010675003681142908],
        ];
        for (got, want) in points.iter().zip(want) {
            for i in 0..3 {
                assert!((got[i] - want[i]).abs() < 1e-9, "{got:?} != {want:?}");
            }
        }
        // The ends are run points already: the curve returns neither.
        assert!(points.iter().all(|point| *point != from && *point != to));
        // The curve rounds the corner: no sampled point sits on the
        // right-angle corner point the straight walk goes through.
        let corner = centre([1, 5, 0]);
        for point in &points {
            assert!(distance(*point, corner) > 0.2, "{point:?} is at the corner");
        }
        // A longer chord samples more: distance 4 is 4 segments, 3 points.
        let long = bezier_points(centre([0, 5, 0]), Dir::East, centre([4, 5, 0]), Dir::North);
        assert_eq!(long.len(), 3);
    }

    #[test]
    fn a_corner_joins_two_axes_with_a_curve() {
        // The L's corner cell: a tube west and a tube south of it.
        let mut world = Row::new(vec![
            ([0, 5, 0], Cell::Tube(Axis::EastWest)),
            ([1, 5, 1], Cell::Tube(Axis::NorthSouth)),
        ]);
        let corner = corner_at(&mut world, [1, 5, 0]).expect("a corner");
        // The faces are tried north, east, south, west, up, down: south first.
        assert_eq!(corner.from, [1, 5, 1]);
        assert_eq!(corner.to, [0, 5, 0]);
        // The same cubic the run walk inserts, traversed the other way.
        let from = centre([0, 5, 0]);
        let to = centre([1, 5, 1]);
        let want = bezier_points(from, Dir::East, to, Dir::South);
        let mut got = corner.points.clone();
        got.reverse();
        assert_eq!(got.len(), want.len());
        for (got, want) in got.iter().zip(&want) {
            assert!(distance(*got, *want) < 1e-9, "{got:?} != {want:?}");
        }
        // The drawn line is the two ends with the curve between them.
        let path = corner.path();
        assert_eq!(path.len(), corner.points.len() + 2);
        assert_eq!(path[0], centre(corner.from));
        assert_eq!(*path.last().expect("a path"), centre(corner.to));
        // A straight pair of tubes is not a corner, and neither is a junction.
        let mut straight = Row::new(vec![
            ([0, 5, 0], Cell::Tube(Axis::EastWest)),
            ([2, 5, 0], Cell::Tube(Axis::EastWest)),
        ]);
        assert_eq!(corner_at(&mut straight, [1, 5, 0]), None);
        let mut junction = Row::new(vec![
            ([0, 5, 0], Cell::Tube(Axis::EastWest)),
            ([2, 5, 0], Cell::Tube(Axis::EastWest)),
            ([1, 5, 1], Cell::Tube(Axis::NorthSouth)),
        ]);
        assert_eq!(corner_at(&mut junction, [1, 5, 0]), None);
        // An entrance is a run cell too.
        let mut with_entrance = Row::new(vec![
            ([0, 5, 1], Cell::Entrance(Dir::East)),
            ([1, 5, 2], Cell::Tube(Axis::NorthSouth)),
        ]);
        assert!(corner_at(&mut with_entrance, [1, 5, 1]).is_some());
    }

    #[test]
    fn a_tube_surface_follows_the_line() {
        let line = [[0.5, 5.5, 0.5], [1.5, 5.5, 0.5], [2.5, 5.5, 0.5]];
        let quads = tube_quads(&line, 0.5);
        assert_eq!(quads.len(), 8, "four sides for each of two segments");
        // The ring at the first point runs +z, +y, -z, -y around it, and the
        // first quad joins it to the next ring along the line.
        assert_eq!(quads[0][0], [0.5, 5.5, 1.0]);
        assert_eq!(quads[0][1], [0.5, 6.0, 0.5]);
        assert_eq!(quads[0][2], [1.5, 6.0, 0.5]);
        assert_eq!(quads[0][3], [1.5, 5.5, 1.0]);
        // Degenerate input draws nothing rather than a NaN ring.
        assert!(tube_quads(&[], 0.5).is_empty());
        assert!(tube_quads(&[[1.0, 2.0, 3.0]], 0.5).is_empty());
        assert!(tube_quads(&line, 0.0).is_empty());
        assert!(tube_quads(&line, f64::NAN).is_empty());
        // A repeated point is one point, not a zero-length segment.
        let repeated = [[0.5, 5.5, 0.5], [0.5, 5.5, 0.5], [1.5, 5.5, 0.5]];
        assert_eq!(tube_quads(&repeated, 0.5).len(), 4);
        // A curved surface has finite corners, four quads a segment.
        let from = centre([0, 5, 0]);
        let to = centre([1, 5, -1]);
        let curve = bezier_points(from, Dir::East, to, Dir::North);
        let curved = tube_quads(&curve, TUBE_RADIUS);
        assert_eq!(curved.len(), (curve.len() - 1) * 4);
        for quad in curved {
            for at in quad {
                assert!(at.iter().all(|v| v.is_finite()), "{at:?}");
            }
        }
    }

    #[test]
    fn the_escape_hold_charges_while_riding_and_fires_once() {
        // Released, or with no ride, nothing charges and nothing fires - even
        // from a full charge, which the no-ride tick takes a decay off.
        let released = escape_step(0.4, false, true);
        assert!(released.progress < 0.4, "{}", released.progress);
        assert!(!released.fired);
        let no_ride = escape_step(1.0, true, false);
        assert!(
            (no_ride.progress - 0.95).abs() < 1e-6,
            "{}",
            no_ride.progress
        );
        assert!(!no_ride.fired);
        // The first held tick adds the jar's floor: max(.10, 0) * .10.
        let first = escape_step(0.0, true, true);
        assert!((first.progress - 0.01).abs() < 1e-6, "{}", first.progress);
        assert!(!first.fired);
        // The jar's charge reaches 1 on the 35th held tick (0.01 a tick to 0.1,
        // then 10 % growth; its lerped display and next-tick packet are the
        // jar's smoothing, not this rule), and exactly the 35th fires.
        let mut charge = first;
        for tick in 2..=34 {
            charge = escape_step(charge.progress, true, true);
            assert!(!charge.fired, "fired on held tick {tick}");
        }
        charge = escape_step(charge.progress, true, true);
        assert!(
            charge.fired,
            "the 35th held tick must fire: {}",
            charge.progress
        );
        assert_eq!(charge.progress, 1.0);
        // The jar's `packetSent`: the same hold does not fire again.
        assert!(!escape_step(charge.progress, true, true).fired);
        // Letting go decays it to zero, and a new hold fires again.
        let mut charge = escape_step(charge.progress, false, true);
        for _ in 0..19 {
            charge = escape_step(charge.progress, false, true);
        }
        assert!(charge.progress < 1e-6, "{}", charge.progress);
        let mut fired = false;
        for _ in 0..40 {
            charge = escape_step(charge.progress, true, true);
            if charge.fired {
                fired = true;
                break;
            }
        }
        assert!(fired, "the second hold never fired");
    }

    #[test]
    fn a_tube_is_a_thin_box_along_its_axis() {
        // The jar's three SHAPE_* boxes, in block units.
        assert_eq!(
            tube_collision(Some(Axis::NorthSouth)),
            [[0.0, 0.0, 0.25, 1.0, 1.0, 0.6875]]
        );
        assert_eq!(
            tube_collision(Some(Axis::EastWest)),
            [[0.3125, 0.0, 0.0, 0.75, 1.0, 1.0]]
        );
        assert_eq!(
            tube_collision(Some(Axis::UpDown)),
            [[0.0, 0.25, 0.0, 1.0, 0.6875, 1.0]]
        );
        // A tube with no connection falls through to the north/south box.
        assert_eq!(tube_collision(None), tube_collision(Some(Axis::NorthSouth)));
    }

    #[test]
    fn an_entrance_extends_toward_its_mouth() {
        // The jar's six SHAPE_* boxes, in block units: the mouth side (opposite
        // the facing) reaches 7 px past the cell, the other two axes are full.
        assert_eq!(
            entrance_collision(Dir::North),
            [[0.0, 0.0, 0.0, 1.0, 1.0, 1.4375]]
        );
        assert_eq!(
            entrance_collision(Dir::South),
            [[0.0, 0.0, -0.4375, 1.0, 1.0, 1.0]]
        );
        assert_eq!(
            entrance_collision(Dir::East),
            [[-0.4375, 0.0, 0.0, 1.0, 1.0, 1.0]]
        );
        assert_eq!(
            entrance_collision(Dir::West),
            [[0.0, 0.0, 0.0, 1.4375, 1.0, 1.0]]
        );
        assert_eq!(
            entrance_collision(Dir::Up),
            [[0.0, -0.4375, 0.0, 1.0, 1.0, 1.0]]
        );
        assert_eq!(
            entrance_collision(Dir::Down),
            [[0.0, 0.0, 0.0, 1.0, 1.4375, 1.0]]
        );
        // The mouth box is exactly the part outside the cell.
        assert_eq!(
            entrance_mouth(Dir::North),
            [0.0, 0.0, 1.0, 1.0, 1.0, 1.4375]
        );
        assert_eq!(
            entrance_mouth(Dir::South),
            [0.0, 0.0, -0.4375, 1.0, 1.0, 0.0]
        );
        assert_eq!(
            entrance_mouth(Dir::East),
            [-0.4375, 0.0, 0.0, 0.0, 1.0, 1.0]
        );
        assert_eq!(entrance_mouth(Dir::West), [1.0, 0.0, 0.0, 1.4375, 1.0, 1.0]);
        assert_eq!(entrance_mouth(Dir::Up), [0.0, -0.4375, 0.0, 1.0, 0.0, 1.0]);
        assert_eq!(entrance_mouth(Dir::Down), [0.0, 1.0, 0.0, 1.0, 1.4375, 1.0]);
    }

    #[test]
    fn a_rides_exclusions_cover_its_remaining_run() {
        let entrance = [-1, 5, 0];
        let mut world = Row::new(tubes(0, 4));
        let run = plan(entrance, Dir::East, &mut world).expect("a run");
        let mut ride = Ride::start(centre(entrance), &run, SPEED);
        // From the mouth: its own cell then the four tubes, the exit excluded.
        let boxes = exclusion_boxes(ride.remaining());
        assert_eq!(
            boxes,
            vec![
                [-1.0, 5.0, 0.0, 0.0, 6.0, 1.0],
                [0.0, 5.0, 0.0, 1.0, 6.0, 1.0],
                [1.0, 5.0, 0.0, 2.0, 6.0, 1.0],
                [2.0, 5.0, 0.0, 3.0, 6.0, 1.0],
                [3.0, 5.0, 0.0, 4.0, 6.0, 1.0],
            ]
        );
        // The exit's cell (x 4) is not excluded: it may be the wall that ends the run.
        assert!(!boxes.contains(&[4.0, 5.0, 0.0, 5.0, 6.0, 1.0]));
        // One block along at 0.5 a tick: the first cell is behind the traveller.
        ride.advance();
        ride.advance();
        let after = exclusion_boxes(ride.remaining());
        assert_eq!(after.len(), 4, "{after:?}");
        assert_eq!(after[0], [0.0, 5.0, 0.0, 1.0, 6.0, 1.0]);
        // A point that is not finite is no cell at all.
        assert!(exclusion_boxes(&[[f64::NAN, 0.0, 0.0]]).is_empty());
        // The pin takes at most 64 boxes: a long run keeps the nearest ones.
        let long: Vec<[f64; 3]> = (0..100).map(|x| [f64::from(x) + 0.5, 5.5, 0.5]).collect();
        let capped = exclusion_boxes(&long);
        assert_eq!(capped.len(), MAX_EXCLUSION_BOXES);
        assert_eq!(capped[0], [0.0, 5.0, 0.0, 1.0, 6.0, 1.0]);
        assert_eq!(capped[MAX_EXCLUSION_BOXES - 1][0], 63.0);
    }

    #[test]
    fn a_rides_immunity_refuses_the_first_hit_inside_its_window() {
        // finishTravel writes the immunity window and the re-entry guard from
        // one constant (DEFAULT_TRAVEL_TIME), so they last the same 40 ticks.
        assert_eq!(IMMUNITY_TICKS, REENTRY_TICKS);
        let verdict = |riding, immunity, now| {
            let verdict = damage_verdict(riding, immunity, now);
            (verdict.zero, verdict.consume)
        };
        // Riding: every hit is zeroed and the one-shot immunity is not spent.
        assert_eq!(verdict(true, Some(50), 100), (true, false));
        // Nothing owed: the hit lands.
        assert_eq!(verdict(false, None, 100), (false, false));
        // Inside the window (its last tick included): zeroed and spent.
        assert_eq!(verdict(false, Some(100), 100), (true, true));
        assert_eq!(verdict(false, Some(101), 100), (true, true));
        // Past it: the jar clears its tag first, then lets the hit through.
        assert_eq!(verdict(false, Some(99), 100), (false, true));
        // One hit only: the spent verdict leaves nothing for the next.
        assert_eq!(verdict(false, None, 100), (false, false));
    }

    #[test]
    fn a_travelling_player_breaks_no_block() {
        assert!(break_refused(true), "a rider's break is refused");
        assert!(!break_refused(false), "a standing player breaks");
    }
}
