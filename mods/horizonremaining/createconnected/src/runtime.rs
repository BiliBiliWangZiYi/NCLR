//! Pure connector rules for the shear pin (slices 1–2).
//!
//! A shear pin is a single-use coaxial connector: seated in a kinetic line it
//! carries the rotation of a neighbour straight through, like a shaft
//! segment. The glue walks each end of the pin ([`walk`]) through any
//! junction in between, reads the kinetic block it lands on and calls
//! [`solve_pin`]; the result is written back as the pin's `speed` class.
//!
//! Slice-2 binds every landed `create_reborn` kinetic node: axial nodes and
//! belt/chain runs by their `axis` property, dispenser-template nodes by
//! their `facing` (the parent's 3x3 water-wheel frame fillers excluded). The
//! parent's machine kinetics bind the same way: the saw, press, basin,
//! deployer and fan by `facing`, the crushing wheel by `axis`, and the
//! millstone around y with no axis property at all.
//!
//! Slice 9 adds the gearbox derivatives as kinetic **junctions**: the cross
//! connector, the parallel gearbox, the six-way gearbox and the kinetic
//! bridge pair. A pin's connection walks through them ([`walk`]) before it
//! lands on a kinetic block, so a shaft on one side of a junction drives a pin
//! on the other exactly as it would drive it directly.
//!
//! Slice 18 carries the bridge source's blocked-front rule
//! ([`bridge_front_action`]): when the position in front of a source cannot
//! take its destination, the source is destroyed **with its drops** (upstream
//! `destroyBlock(pos, true)`), not silently removed.
//!
//! Simplifications recorded in `notes.md`: only the first connected end
//! (positive step first) decides when both sides disagree, and the overstress
//! snap is absent — the parent solver carries speed only, no stress/capacity
//! model exists to snap against.

/// The direction a connector lies along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// The unit step along this axis in the positive direction.
    #[must_use]
    pub const fn step(self) -> [i32; 3] {
        match self {
            Axis::X => [1, 0, 0],
            Axis::Y => [0, 1, 0],
            Axis::Z => [0, 0, 1],
        }
    }

    /// Whether `dir` (a unit step) lies along this axis, either way round.
    #[must_use]
    pub const fn contains(self, dir: [i32; 3]) -> bool {
        match self {
            Axis::X => (dir[0] == 1 || dir[0] == -1) && dir[1] == 0 && dir[2] == 0,
            Axis::Y => dir[0] == 0 && (dir[1] == 1 || dir[1] == -1) && dir[2] == 0,
            Axis::Z => dir[0] == 0 && dir[1] == 0 && (dir[2] == 1 || dir[2] == -1),
        }
    }

    /// The block-state `axis` value for this axis.
    #[must_use]
    pub const fn state(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }
}

/// Rotation speed class, mirroring the parent `create_reborn` block states
/// (`speed=rev|stop|fwd`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedClass {
    Rev,
    Stop,
    Fwd,
}

impl SpeedClass {
    /// RPM this class carries. Mirrors the parent motor's output magnitude
    /// (create_reborn `MOTOR_RPM = 32`); the pin only ever mirrors a
    /// neighbour's class, never introduces a speed of its own.
    #[must_use]
    pub const fn rpm(self) -> i64 {
        match self {
            SpeedClass::Rev => -32,
            SpeedClass::Stop => 0,
            SpeedClass::Fwd => 32,
        }
    }

    /// Parses a block-state `speed` value; anything else is stopped.
    #[must_use]
    pub fn from_state(value: &str) -> Self {
        match value {
            "fwd" => SpeedClass::Fwd,
            "rev" => SpeedClass::Rev,
            _ => SpeedClass::Stop,
        }
    }

    /// The block-state value for this class.
    #[must_use]
    pub const fn state(self) -> &'static str {
        match self {
            SpeedClass::Rev => "rev",
            SpeedClass::Stop => "stop",
            SpeedClass::Fwd => "fwd",
        }
    }
}

/// Our own crank-wheel blocks: player-driven kinetic sources on the parent
/// `create_reborn:hand_crank` surface.
pub const CRANK_WHEELS: [&str; 2] = [
    "createconnected:crank_wheel",
    "createconnected:large_crank_wheel",
];

/// How long a crank wheel keeps turning after the last click, in ticks.
/// Port constant: upstream turns while the button is held; one click is one
/// interaction here, so each click refreshes this window and the wheel stops
/// shortly after release (the parent hand crank uses the same 100).
pub const CRANK_TICKS: u32 = 100;

/// Whether `id` is one of our crank wheels.
#[must_use]
pub fn is_crank_wheel(id: &str) -> bool {
    CRANK_WHEELS.contains(&id)
}

/// The speed class a crank wheel carries with `remaining` ticks left in its
/// turn window: forward while it still turns, stopped at zero. The parent
/// hand crank seeds at its motor magnitude (32 rpm); the wheel mirrors that.
#[must_use]
pub const fn crank_speed(remaining: u32) -> SpeedClass {
    if remaining > 0 {
        SpeedClass::Fwd
    } else {
        SpeedClass::Stop
    }
}

/// One tick of a turn window: the remaining ticks while it still turns,
/// `None` at expiry.
#[must_use]
pub const fn tick_window(remaining: u32) -> Option<u32> {
    let next = remaining.saturating_sub(1);
    if next == 0 { None } else { Some(next) }
}

/// One property value from a block-state string (`id[k=v,...]`), if present.
#[must_use]
pub fn state_property<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let (_, props) = text.split_once('[')?;
    let props = props.strip_suffix(']').unwrap_or(props);
    props.split(',').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}

/// Whether a crank wheel's `waterlogged` state holds water.
#[must_use]
pub fn holds_water(value: Option<&str>) -> bool {
    value == Some("true")
}

/// The `waterlogged` value a crank wheel takes at placement: upstream's
/// `SimpleWaterloggedBlock.getStateForPlacement` sets it when the position's
/// fluid is water.
#[must_use]
pub const fn waterlogged_value(placed_into_water: bool) -> &'static str {
    if placed_into_water { "true" } else { "false" }
}

/// What a held bucket does to a crank wheel's water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketAction {
    /// A water bucket on a dry wheel fills it.
    Fill,
    /// An empty bucket on a waterlogged wheel drains it.
    Drain,
    /// Anything else: the click belongs to the crank.
    None,
}

/// The bucket interaction a wheel's water state and the held item decide.
#[must_use]
pub fn bucket_action(waterlogged: bool, held: Option<&str>) -> BucketAction {
    match (waterlogged, held) {
        (false, Some("minecraft:water_bucket")) => BucketAction::Fill,
        (true, Some("minecraft:bucket")) => BucketAction::Drain,
        _ => BucketAction::None,
    }
}

/// Landed `create_reborn` kinetic blocks whose `axis` property is their
/// rotation axis: a shear pin seated coaxially to any of them carries it.
pub const AXIAL_PARENT: [&str; 16] = [
    "create_reborn:shaft",
    "create_reborn:cogwheel",
    "create_reborn:large_cogwheel",
    "create_reborn:andesite_encased_shaft",
    "create_reborn:brass_encased_shaft",
    "create_reborn:metal_girder_encased_shaft",
    "create_reborn:andesite_encased_large_cogwheel",
    "create_reborn:brass_encased_large_cogwheel",
    "create_reborn:andesite_encased_cogwheel",
    "create_reborn:brass_encased_cogwheel",
    "create_reborn:clutch",
    "create_reborn:gearshift",
    "create_reborn:gearbox",
    "create_reborn:sequenced_gearshift",
    "create_reborn:large_water_wheel",
    "create_reborn:crushing_wheel",
];

/// Landed `create_reborn` kinetic blocks whose rotation axis is derived from
/// `facing`, exactly as the parent reads them (its motor, crank, wheels,
/// gauges and the machines driven from their back: saw, press, basin,
/// deployer, fan).
pub const FACING_PARENT: [&str; 10] = [
    "create_reborn:creative_motor",
    "create_reborn:hand_crank",
    "create_reborn:water_wheel",
    "create_reborn:speedometer",
    "create_reborn:stressometer",
    "create_reborn:mechanical_saw",
    "create_reborn:mechanical_press",
    "create_reborn:basin",
    "create_reborn:deployer",
    "create_reborn:encased_fan",
];

/// Landed `create_reborn` kinetic blocks that carry no axis property: the
/// millstone's grinding stone always turns around the vertical axis (its
/// block declares `speed` only), so a pin above or below it is coaxial.
pub const FIXED_AXIS_PARENT: [&str; 1] = ["create_reborn:millstone"];

/// Landed `create_reborn` kinetic blocks whose `axis` property is a belt or
/// chain **run**: the parent carries speed along that run into a shaft at its
/// end, so a pin seated coaxially at the end mirrors it like any axial node.
pub const RUN_AXIS_PARENT: [&str; 3] = [
    "create_reborn:belt",
    "create_reborn:encased_chain_drive",
    "create_reborn:adjustable_chain_gearshift",
];

/// The rotation axis named by a block-state `axis` property (x, y, else z).
#[must_use]
pub fn axis_property(value: &str) -> Axis {
    match value {
        "x" => Axis::X,
        "y" => Axis::Y,
        _ => Axis::Z,
    }
}

/// The rotation axis named by a block-state `facing` property, as the parent
/// derives it (east/west x, up/down y, else z).
#[must_use]
pub fn axis_facing(value: &str) -> Axis {
    match value {
        "east" | "west" => Axis::X,
        "up" | "down" => Axis::Y,
        _ => Axis::Z,
    }
}

/// The axis a direction name lies along (east/west x, up/down y, north/south z).
#[must_use]
pub fn axis_of(direction: &str) -> Axis {
    match direction {
        "east" | "west" => Axis::X,
        "up" | "down" => Axis::Y,
        _ => Axis::Z,
    }
}

/// The six sides of a placement position in vanilla's `Direction.values`
/// order (down, up, north, south, west, east), with their unit steps: upstream's
/// `getPreferredFacing` scans neighbours in exactly this order.
pub const SIDES: [(&str, [i32; 3]); 6] = [
    ("down", [0, -1, 0]),
    ("up", [0, 1, 0]),
    ("north", [0, 0, -1]),
    ("south", [0, 0, 1]),
    ("west", [-1, 0, 0]),
    ("east", [1, 0, 0]),
];

/// Blocks upstream treats as `ICogWheel`: every landed parent cogwheel plus our
/// own crank wheels (`CrankWheelBlock implements ICogWheel`). Their rotation
/// axis is their `axis` property.
pub const COGWHEELS: [&str; 8] = [
    "create_reborn:cogwheel",
    "create_reborn:large_cogwheel",
    "create_reborn:andesite_encased_cogwheel",
    "create_reborn:brass_encased_cogwheel",
    "create_reborn:andesite_encased_large_cogwheel",
    "create_reborn:brass_encased_large_cogwheel",
    "createconnected:crank_wheel",
    "createconnected:large_crank_wheel",
];

/// Whether `id` is a cogwheel-like block for the preferred-axis scan.
#[must_use]
pub fn is_cogwheel(id: &str) -> bool {
    COGWHEELS.contains(&id)
}

/// The nearest looking direction for a player rotation, as
/// `Direction.orderedByNearest(player)[0]` (pitch positive is down).
#[must_use]
pub fn nearest_looking(yaw: f32, pitch: f32) -> &'static str {
    // Horizon's own reading of `Direction.orderedByNearest` at this pin
    // (`horizon-world/src/level/place.rs`): the view vector's absolute
    // components, the horizontal pair first, then vanilla's tie order.
    let yaw = -f64::from(yaw) * (std::f64::consts::PI / 180.0);
    let pitch = f64::from(pitch) * (std::f64::consts::PI / 180.0);
    let (yaw_sin, yaw_cos) = (yaw.sin(), yaw.cos());
    let (pitch_sin, pitch_cos) = (pitch.sin(), pitch.cos());
    let horizontal = (yaw_sin.abs(), yaw_cos.abs());
    let vertical = pitch_sin.abs();
    let (x, z) = (horizontal.0 * pitch_cos, horizontal.1 * pitch_cos);
    let along_x = if yaw_sin > 0.0 { "east" } else { "west" };
    let along_y = if pitch_sin < 0.0 { "up" } else { "down" };
    let along_z = if yaw_cos > 0.0 { "south" } else { "north" };
    if horizontal.0 > horizontal.1 {
        if vertical > x { along_y } else { along_x }
    } else if vertical > z {
        along_y
    } else {
        along_z
    }
}

/// The direction along `axis` whose axis direction is the opposite of `look`'s:
/// upstream `Direction.fromAxisAndDirection(axis,
/// nearestLookingDirection.getOpposite().getAxisDirection())`.
#[must_use]
pub fn facing_opposite(axis: Axis, look: &str) -> &'static str {
    // `AxisDirection` is positive for east/up/south, negative otherwise; the
    // answer takes the opposite sign along the preferred axis.
    let positive_look = matches!(look, "east" | "up" | "south");
    match (axis, positive_look) {
        (Axis::X, true) => "west",
        (Axis::X, false) => "east",
        (Axis::Y, true) => "down",
        (Axis::Y, false) => "up",
        (Axis::Z, true) => "north",
        (Axis::Z, false) => "south",
    }
}

/// Upstream `getPreferredFacing` over six neighbours in [`SIDES`] order: a
/// cogwheel whose rotation axis differs from the side it sits on prefers that
/// axis; two different axes cancel; a cogwheel coaxial with its side is
/// ignored. `None` keeps the clicked face.
#[must_use]
pub fn preferred_axis(neighbours: [Option<Axis>; 6]) -> Option<Axis> {
    let mut preferred = None;
    for (candidate, (side, _)) in neighbours.into_iter().zip(SIDES) {
        let Some(rotation) = candidate else {
            continue;
        };
        if rotation == axis_of(side) {
            continue;
        }
        match preferred {
            Some(seen) if seen != rotation => return None,
            _ => preferred = Some(rotation),
        }
    }
    preferred
}

/// The `(axis, facing)` a crank wheel takes when a neighbour preferred `axis`:
/// the handle side is the direction along it opposite the nearest look.
#[must_use]
pub fn placement_shape_preferred(preferred: Axis, look: &str) -> (Axis, &'static str) {
    (preferred, facing_opposite(preferred, look))
}

/// The `(axis, facing)` a crank wheel is placed in: the clicked face is both
/// the wheel's rotation axis and the handle side, as upstream's
/// `CrankWheelBlock.getStateForPlacement` answers when no cogwheel neighbour
/// prefers another axis. An unknown face falls back to the declared default
/// (`axis=y`, `facing=north`).
#[must_use]
pub fn placement_shape(clicked: &str) -> (Axis, &'static str) {
    match clicked {
        "down" => (Axis::Y, "down"),
        "up" => (Axis::Y, "up"),
        "north" => (Axis::Z, "north"),
        "south" => (Axis::Z, "south"),
        "west" => (Axis::X, "west"),
        "east" => (Axis::X, "east"),
        _ => (Axis::Y, "north"),
    }
}

/// The rotation axis a landed parent `create_reborn` kinetic block reports:
/// the `axis` property for axial nodes and for belt/chain runs (the parent
/// carries speed along the run), the `facing`-derived axis for the
/// dispenser-template nodes (motor, crank, wheels, gauges), and `None` for
/// any non-kinetic id.
///
/// This is the parent's own reading (`ports/create_reborn` `parse_state`),
/// mirrored here; the port binds to the parent ids, never upstream `create:`.
#[must_use]
pub fn parent_axis(id: &str, axis: &str, facing: &str) -> Option<Axis> {
    if AXIAL_PARENT.contains(&id) || RUN_AXIS_PARENT.contains(&id) {
        Some(axis_property(axis))
    } else if FACING_PARENT.contains(&id) {
        Some(axis_facing(facing))
    } else if FIXED_AXIS_PARENT.contains(&id) {
        Some(Axis::Y)
    } else {
        None
    }
}

/// Whether `id` is any landed parent kinetic block, run-axis forms included:
/// those never drive a pin but a change to one still warrants a re-solve.
#[must_use]
pub fn is_parent_kinetic(id: &str) -> bool {
    AXIAL_PARENT.contains(&id)
        || FACING_PARENT.contains(&id)
        || RUN_AXIS_PARENT.contains(&id)
        || FIXED_AXIS_PARENT.contains(&id)
}

/// Our own shear pin block id.
pub const SHEAR_PIN: &str = "createconnected:shear_pin";

/// Our cross connector: a plain block (no block entity upstream) that passes a
/// kinetic connection straight through itself, perpendicular to its axis.
pub const CROSS_CONNECTOR: &str = "createconnected:cross_connector";

/// The andesite-encased cross connector: upstream `EncasedCrossConnectorBlock`,
/// the cross connector with an andesite casing around it. It forwards exactly
/// as the plain one does; only the casing interaction and the look differ.
pub const ANDESITE_ENCASED_CROSS: &str = "createconnected:andesite_encased_cross_connector";

/// The brass-encased cross connector.
pub const BRASS_ENCASED_CROSS: &str = "createconnected:brass_encased_cross_connector";

/// Every encased cross connector variant.
pub const ENCASED_CROSSES: [&str; 2] = [ANDESITE_ENCASED_CROSS, BRASS_ENCASED_CROSS];

/// The parent's andesite casing item: clicking a cross connector with it
/// encases the connector.
pub const ANDESITE_CASING: &str = "create_reborn:andesite_casing";

/// The parent's brass casing item.
pub const BRASS_CASING: &str = "create_reborn:brass_casing";

/// The parent's wrench item: sneak-clicking an encased cross strips the casing.
pub const WRENCH: &str = "create_reborn:wrench";

/// Our parallel gearbox: relays a connection between its shaft faces (the
/// faces perpendicular to its axis), inverting it.
pub const PARALLEL_GEARBOX: &str = "createconnected:parallel_gearbox";

/// Our six-way gearbox: relays between all six faces, inverting on the way.
pub const SIX_WAY_GEARBOX: &str = "createconnected:six_way_gearbox";

/// The parallel gearbox's vertical item variant, upstream
/// `VerticalParallelGearboxItem`: the other item form of the same block.
pub const VERTICAL_PARALLEL_GEARBOX: &str = "createconnected:vertical_parallel_gearbox";

/// The six-way gearbox's vertical item variant, upstream
/// `VerticalSixWayGearboxItem`.
pub const VERTICAL_SIX_WAY_GEARBOX: &str = "createconnected:vertical_six_way_gearbox";

/// Our kinetic bridge source: driven from the shaft on its back face, it feeds
/// the destination it points at.
pub const KINETIC_BRIDGE: &str = "createconnected:kinetic_bridge";

/// The kinetic bridge's destination half: it carries the source's rotation out
/// on its front face.
pub const KINETIC_BRIDGE_DESTINATION: &str = "createconnected:kinetic_bridge_destination";

/// Every junction block this port adds.
pub const JUNCTIONS: [&str; 7] = [
    CROSS_CONNECTOR,
    ANDESITE_ENCASED_CROSS,
    BRASS_ENCASED_CROSS,
    PARALLEL_GEARBOX,
    SIX_WAY_GEARBOX,
    KINETIC_BRIDGE,
    KINETIC_BRIDGE_DESTINATION,
];

/// How many junction blocks one pin connection may forward through before the
/// walk gives up: chains are bounded so a loop of connectors is a stop, not a
/// hang.
pub const MAX_FORWARD_DEPTH: usize = 8;

/// Whether `id` is one of our kinetic junction blocks.
#[must_use]
pub fn is_junction(id: &str) -> bool {
    JUNCTIONS.contains(&id)
}

/// Whether `id` is one of the encased cross connector variants.
#[must_use]
pub fn is_encased_cross(id: &str) -> bool {
    ENCASED_CROSSES.contains(&id)
}

/// Whether `id` is a cross connector in any form (plain or encased): every form
/// forwards a connection perpendicular to its axis and isolates the axis.
#[must_use]
pub fn is_cross_like(id: &str) -> bool {
    id == CROSS_CONNECTOR || is_encased_cross(id)
}

/// The encased variant a casing item encases a cross connector into.
#[must_use]
pub fn encased_variant(casing: &str) -> Option<&'static str> {
    match casing {
        ANDESITE_CASING => Some(ANDESITE_ENCASED_CROSS),
        BRASS_CASING => Some(BRASS_ENCASED_CROSS),
        _ => None,
    }
}

/// What a click on a cross connector does to its casing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CasingAction {
    /// Encase the plain cross into this variant.
    Encase(&'static str),
    /// Strip the casing off an encased cross.
    Unencase,
    /// Leave the click to the game.
    None,
}

/// The casing interaction of a click on `block` holding `held`, following
/// upstream: a plain cross connector is encased by a casing item unless the
/// player is sneaking (upstream `CrossConnectorBlock.useItemOn` passes the
/// click while sneaking); an encased cross is stripped by a sneak-click with
/// the wrench (upstream `EncasedCrossConnectorBlock.onSneakWrenched`). An
/// already encased block is never encased again.
#[must_use]
pub fn casing_action(block: &str, held: Option<&str>, secondary_use: bool) -> CasingAction {
    if secondary_use {
        return if is_encased_cross(block) && held == Some(WRENCH) {
            CasingAction::Unencase
        } else {
            CasingAction::None
        };
    }
    match (block == CROSS_CONNECTOR, held.and_then(encased_variant)) {
        (true, Some(target)) => CasingAction::Encase(target),
        _ => CasingAction::None,
    }
}

/// What a wrench click does to a cross connector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrenchAction {
    /// Turn the block's axis to this one.
    Rotate(Axis),
    /// Leave the click to the game.
    None,
}

/// Whether `id` is a block whose pillar `axis` the parent's wrench turns
/// (upstream `IWrenchable.getRotatedBlockState` over `AXIS`): the cross family
/// and the two pillar gearbox derivatives. The bridge pair is a directional
/// block that overrides `onWrenched` to answer PASS, so it never turns.
#[must_use]
pub fn is_wrench_turnable(id: &str) -> bool {
    is_cross_like(id) || id == PARALLEL_GEARBOX || id == SIX_WAY_GEARBOX
}

/// The vertical item variant a gearbox drops when it is horizontal, upstream
/// `ParallelGearboxBlock.getDrops` / `SixWayGearboxBlock.getDrops`: a
/// horizontal block (`axis=x|z`) drops the vertical item, a vertical one
/// (`axis=y`) keeps its own item. None means the loot stays as it is.
#[must_use]
pub fn vertical_gearbox_variant(id: &str, axis: &str) -> Option<&'static str> {
    let horizontal = matches!(axis, "x" | "z");
    match id {
        PARALLEL_GEARBOX if horizontal => Some(VERTICAL_PARALLEL_GEARBOX),
        SIX_WAY_GEARBOX if horizontal => Some(VERTICAL_SIX_WAY_GEARBOX),
        _ => None,
    }
}

/// The axis a wrench turns a cross connector to, upstream
/// `IWrenchable.getRotatedBlockState` on `BlockStateProperties.AXIS`: the
/// pillar axis is turned 90 degrees around the clicked face's axis, so a click
/// on the block's own axis keeps it and any other click swaps in the third
/// axis.
#[must_use]
pub const fn wrench_axis(axis: Axis, clicked: Axis) -> Axis {
    match (axis, clicked) {
        (Axis::X, Axis::X) => Axis::X,
        (Axis::Y, Axis::Y) => Axis::Y,
        (Axis::Z, Axis::Z) => Axis::Z,
        (Axis::X, Axis::Y) | (Axis::Y, Axis::X) => Axis::Z,
        (Axis::X, Axis::Z) | (Axis::Z, Axis::X) => Axis::Y,
        (Axis::Y, Axis::Z) | (Axis::Z, Axis::Y) => Axis::X,
    }
}

/// The wrench interaction of a click on `block` holding `held`: a non-sneak
/// wrench click turns a pillar block's axis (the cross family and the gearbox
/// derivatives, [`is_wrench_turnable`]) around the clicked face; sneaking is
/// the casing/dismantle path and never turns, and any other item leaves the
/// click to the game.
#[must_use]
pub fn wrench_action(
    block: &str,
    held: Option<&str>,
    secondary_use: bool,
    axis: Axis,
    clicked: Axis,
) -> WrenchAction {
    if secondary_use || held != Some(WRENCH) || !is_wrench_turnable(block) {
        return WrenchAction::None;
    }
    WrenchAction::Rotate(wrench_axis(axis, clicked))
}

/// What a sneak wrench click does to the clicked block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DismantleAction {
    /// Destroy the clicked block, giving its drops to the player.
    DestroyWithDrops,
    /// Destroy the clicked block without drops (a creative player).
    DestroyWithoutDrops,
    /// Destroy the bridge source behind the clicked destination, with drops.
    DestroySourceWithDrops,
    /// Destroy the bridge source without drops (a creative player).
    DestroySourceWithoutDrops,
    /// Leave the click to the game.
    None,
}

/// Whether `id` inherits upstream `IWrenchable`'s sneak-wrench default: the
/// plain cross and the gearbox derivatives destroy themselves. The encased
/// cross overrides it to strip its casing, and the bridge destination
/// overrides it to retarget its source, so neither is answered here.
#[must_use]
pub fn is_dismantleable(id: &str) -> bool {
    matches!(
        id,
        CROSS_CONNECTOR
            | PARALLEL_GEARBOX
            | SIX_WAY_GEARBOX
            | KINETIC_BRIDGE
            | KINETIC_BRIDGE_DESTINATION
    )
}

/// The sneak-wrench dismantle of a click on `block` holding `held`: upstream
/// `IWrenchable.onSneakWrenched` destroys the block and gives its drops to a
/// player who is not in creative (`placeItemBackInInventory`). Every junction
/// inherits that default except the encased cross (which strips its casing)
/// and the bridge destination: when its source still stands in front of it
/// (`destination_source`), upstream retargets the click to the source, so the
/// source is destroyed instead and its own removal takes the destination
/// along without a second drop.
#[must_use]
pub fn dismantle_action(
    block: &str,
    held: Option<&str>,
    secondary_use: bool,
    creative: bool,
    destination_source: bool,
) -> DismantleAction {
    if !secondary_use || held != Some(WRENCH) || is_encased_cross(block) {
        return DismantleAction::None;
    }
    if block == KINETIC_BRIDGE_DESTINATION && destination_source {
        return if creative {
            DismantleAction::DestroySourceWithoutDrops
        } else {
            DismantleAction::DestroySourceWithDrops
        };
    }
    if !is_dismantleable(block) {
        return DismantleAction::None;
    }
    if creative {
        DismantleAction::DestroyWithoutDrops
    } else {
        DismantleAction::DestroyWithDrops
    }
}

/// What a bridge source's front check does in one pass (upstream
/// `KineticBridgeBlock.tick`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeFrontAction {
    /// The front already is the destination the source wants.
    Keep,
    /// Write the wanted destination at the front.
    MakeDestination,
    /// Destroy the source: upstream `destroyBlock(pos, true)` drops its loot.
    DestroySourceWithDrops,
}

/// The action for a bridge source whose front is (or is not) the wanted
/// destination. A front that is free, or a destination that can be corrected,
/// gets the destination written; one taken by anything else destroys the
/// source **with drops**, exactly upstream `Level.destroyBlock(pos, true)`.
#[must_use]
pub fn bridge_front_action(front_is_wanted: bool, front_usable: bool) -> BridgeFrontAction {
    if front_is_wanted {
        BridgeFrontAction::Keep
    } else if front_usable {
        BridgeFrontAction::MakeDestination
    } else {
        BridgeFrontAction::DestroySourceWithDrops
    }
}

/// The block id part of a block-state string (`createconnected:shear_pin`).
#[must_use]
pub fn block_name(text: &str) -> &str {
    text.split_once('[').map_or(text, |(name, _)| name)
}

/// One block met while walking a pin's connection outwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Met {
    /// A kinetic block carrying a speed class along an axis.
    Kinetic { axis: Axis, speed: SpeedClass },
    /// Our cross connector, turned around `axis`.
    Cross { axis: Axis },
    /// Our parallel gearbox, turned around `axis`.
    Parallel { axis: Axis },
    /// Our six-way gearbox, turned around `axis`.
    SixWay { axis: Axis },
    /// Our kinetic bridge source, pointing at `facing` (a unit step).
    BridgeSource { facing: [i32; 3] },
    /// Our kinetic bridge destination, pointing at `facing` (a unit step).
    BridgeDestination { facing: [i32; 3] },
    /// Nothing that carries or forwards rotation.
    Nothing,
}

/// The kinetic block a walk landed on, with the inversion the path applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landed {
    pub axis: Axis,
    pub speed: SpeedClass,
}

impl SpeedClass {
    /// The class seen from the other side of a gear pair: forward and reverse
    /// swap, stopped stays stopped.
    #[must_use]
    pub const fn invert(self) -> Self {
        match self {
            SpeedClass::Rev => SpeedClass::Fwd,
            SpeedClass::Stop => SpeedClass::Stop,
            SpeedClass::Fwd => SpeedClass::Rev,
        }
    }
}

/// The opposite of a unit step.
#[must_use]
pub const fn negate(step: [i32; 3]) -> [i32; 3] {
    [-step[0], -step[1], -step[2]]
}

/// The axis a unit step lies along, if it is one.
#[must_use]
pub fn step_axis(step: [i32; 3]) -> Option<Axis> {
    match step {
        [x, 0, 0] if x != 0 => Some(Axis::X),
        [0, y, 0] if y != 0 => Some(Axis::Y),
        [0, 0, z] if z != 0 => Some(Axis::Z),
        _ => None,
    }
}

/// The unit step of a direction name (`down` … `east`), as [`SIDES`] lists it.
#[must_use]
pub fn face_step(face: &str) -> Option<[i32; 3]> {
    for (name, step) in SIDES {
        if name == face {
            return Some(step);
        }
    }
    None
}

/// The name of a unit step's direction, if it is one.
#[must_use]
pub fn step_face(step: [i32; 3]) -> Option<&'static str> {
    for (name, side) in SIDES {
        if side == step {
            return Some(name);
        }
    }
    None
}

/// `pos` moved by `step`.
#[must_use]
pub const fn offset(pos: [i32; 3], step: [i32; 3]) -> [i32; 3] {
    [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]]
}

/// One pending path while walking a pin's connection outwards: where it
/// stands (an offset from the walk's start), which way it travels, the
/// inversion it collected and how many blocks it entered.
#[derive(Clone, Copy)]
struct Path {
    pos: [i32; 3],
    heading: [i32; 3],
    invert: bool,
    steps: usize,
}

impl Path {
    /// This path after entering the block at `pos`, same heading, taking
    /// `invert`.
    fn ahead(self, pos: [i32; 3], invert: bool) -> Self {
        Self {
            pos,
            heading: self.heading,
            invert,
            steps: self.steps + 1,
        }
    }

    /// This path after leaving a junction at `pos` through `heading`.
    fn turned(self, pos: [i32; 3], heading: [i32; 3], invert: bool) -> Self {
        Self {
            pos,
            heading,
            invert,
            steps: self.steps + 1,
        }
    }
}

/// One explored walk state: position, heading and collected inversion.
type WalkState = ([i32; 3], [i32; 3], bool);

/// Queue `path` unless the same state was already reached: a junction loop is
/// then a stop, not a hang.
fn enqueue(paths: &mut Vec<Path>, seen: &mut Vec<WalkState>, path: Path) {
    let state = (path.pos, path.heading, path.invert);
    if seen.contains(&state) {
        return;
    }
    seen.push(state);
    paths.push(path);
}

/// Walk a pin's connection from one end in `dir` (a unit step), reading the
/// block at each offset from the start with `at` ([`offset`] by `dir` is the
/// first block), and return the kinetic block it lands on.
///
/// Our junctions forward the connection as they do in game: the cross
/// connector passes it straight through, perpendicular to its axis; the
/// parallel gearbox relays it across its shaft faces inverted by upstream's
/// axis-direction rule; the six-way gearbox relays it on any face, and a
/// kinetic bridge pair passes it along the facing axis. A path longer than
/// `max`, a block that stops it, or nothing at all gives `None`.
#[must_use]
pub fn walk<F: FnMut([i32; 3]) -> Met>(dir: [i32; 3], max: usize, mut at: F) -> Option<Landed> {
    let mut paths = Vec::new();
    let mut seen = Vec::new();
    let start = Path {
        pos: [0; 3],
        heading: dir,
        invert: false,
        steps: 0,
    };
    enqueue(&mut paths, &mut seen, start);
    let mut cursor = 0;
    while cursor < paths.len() {
        let path = paths[cursor];
        cursor += 1;
        if path.steps >= max {
            continue;
        }
        let next = offset(path.pos, path.heading);
        match at(next) {
            Met::Kinetic { axis, speed } => {
                if step_axis(negate(path.heading)) != Some(axis) {
                    // No shaft towards us: this path ends without driving.
                    continue;
                }
                let speed = if path.invert { speed.invert() } else { speed };
                return Some(Landed { axis, speed });
            }
            Met::Cross { axis } => {
                if step_axis(path.heading) != Some(axis) {
                    enqueue(&mut paths, &mut seen, path.ahead(next, path.invert));
                }
            }
            Met::Parallel { axis } => {
                if step_axis(path.heading) == Some(axis) {
                    continue;
                }
                let face = step_face(negate(path.heading)).unwrap_or_default();
                let back = negate(path.heading);
                for (side, step) in SIDES {
                    if step == back || step_axis(step) == Some(axis) {
                        continue;
                    }
                    let invert = path.invert ^ (gearbox_sign(false, axis, face, side) < 0);
                    enqueue(&mut paths, &mut seen, path.turned(next, step, invert));
                }
            }
            Met::SixWay { axis } => {
                let face = step_face(negate(path.heading)).unwrap_or_default();
                let back = negate(path.heading);
                for (side, step) in SIDES {
                    if step == back {
                        continue;
                    }
                    let invert = path.invert ^ (gearbox_sign(true, axis, face, side) < 0);
                    enqueue(&mut paths, &mut seen, path.turned(next, step, invert));
                }
            }
            Met::BridgeSource { facing } | Met::BridgeDestination { facing } => {
                if path.heading == negate(facing) {
                    enqueue(&mut paths, &mut seen, path.ahead(next, path.invert));
                }
            }
            Met::Nothing => {}
        }
    }
    None
}

/// Upstream `SplitShaftBlockEntity.getRotationSpeedModifier(face, source)` for
/// the two gearbox derivatives, as a sign: +1 when the face and the source
/// point the same axis direction, -1 otherwise; the six-way gearbox flips it
/// once more when exactly one of the two lies along the block's own axis, and
/// halves or doubles the magnitude there (the magnitude is not modelled: the
/// pin carries a speed class, not an rpm).
#[must_use]
pub fn gearbox_sign(six_way: bool, block_axis: Axis, face: &str, source: &str) -> i32 {
    let same = positive_face(face) == positive_face(source);
    let mut sign = if same { 1 } else { -1 };
    if six_way {
        let face_on_axis = axis_of(face) == block_axis;
        let source_on_axis = axis_of(source) == block_axis;
        if face_on_axis != source_on_axis {
            sign = -sign;
        }
    }
    sign
}

/// Whether a direction name points the positive way of its axis (east, up,
/// south), as `Direction.AxisDirection` reads it.
fn positive_face(face: &str) -> bool {
    matches!(face, "east" | "up" | "south")
}

/// Whether the block `id` (with its `axis`/`facing` properties) has a kinetic
/// shaft towards `face` (a unit step): the rule each kinetic block follows,
/// ours and the parent's, as the cross connector's placement preference reads
/// it (`IRotate.hasShaftTowards`).
#[must_use]
pub fn shaft_towards(id: &str, axis: &str, facing: &str, face: [i32; 3]) -> bool {
    let face_axis = step_axis(face);
    if is_cross_like(id) || id == PARALLEL_GEARBOX {
        face_axis != Some(axis_property(axis))
    } else if id == SIX_WAY_GEARBOX {
        true
    } else if id == KINETIC_BRIDGE {
        face == negate(face_step(facing).unwrap_or([0, 0, 1]))
    } else if id == KINETIC_BRIDGE_DESTINATION {
        face == face_step(facing).unwrap_or([0, 0, 1])
    } else if AXIAL_PARENT.contains(&id) || RUN_AXIS_PARENT.contains(&id) {
        face_axis == Some(axis_property(axis))
    } else if FACING_PARENT.contains(&id) {
        face_axis == Some(axis_facing(facing))
    } else if FIXED_AXIS_PARENT.contains(&id) {
        face_axis == Some(Axis::Y)
    } else if id == SHEAR_PIN || is_crank_wheel(id) {
        face_axis == Some(axis_property(axis))
    } else {
        false
    }
}

/// The rotation axis one of our junction blocks reports, if `id` is one.
#[must_use]
pub fn junction_axis(id: &str, axis: &str, facing: &str) -> Option<Axis> {
    if is_cross_like(id) || id == PARALLEL_GEARBOX || id == SIX_WAY_GEARBOX {
        Some(axis_property(axis))
    } else if id == KINETIC_BRIDGE || id == KINETIC_BRIDGE_DESTINATION {
        Some(face_step(facing).and_then(step_axis).unwrap_or(Axis::Z))
    } else {
        None
    }
}

/// The `axis` a cross connector takes at placement, upstream's
/// `CrossConnectorBlock.getStateForPlacement`: a neighbouring rotating block
/// with a shaft towards it prefers that axis; when the look direction already
/// lies on it the connector takes the *other* horizontal/vertical axis (the
/// upstream quirk), else the look axis; sneaking keeps the clicked face only
/// when a preference exists.
#[must_use]
pub fn cross_placement_axis(
    preferred: Option<Axis>,
    looking: Axis,
    sneaking: bool,
    clicked: Axis,
) -> Axis {
    match preferred {
        Some(preferred) if !sneaking => {
            if looking == preferred {
                match preferred {
                    Axis::Y => Axis::X,
                    _ => Axis::Y,
                }
            } else {
                looking
            }
        }
        Some(_) => clicked,
        None => looking,
    }
}

/// The speed class a shear pin carries into the line: the first connected
/// end's class (positive step first), or `Stop` when neither end connects.
/// Each end is already resolved through [`walk`], which drops blocks without
/// a shaft towards the connection, so a junction-relayed source counts even
/// when its own axis differs from the pin's (the gearbox turns the rotation).
#[must_use]
pub fn solve_pin(neighbours: [Option<SpeedClass>; 2]) -> SpeedClass {
    neighbours[0].or(neighbours[1]).unwrap_or(SpeedClass::Stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landed_forward_neighbour_drives_the_pin_forward() {
        assert_eq!(
            solve_pin([Some(SpeedClass::Fwd), None]),
            SpeedClass::Fwd,
            "pin with a fwd connection at +step"
        );
    }

    #[test]
    fn a_landed_reverse_neighbour_on_the_negative_side_drives_it_reverse() {
        assert_eq!(solve_pin([None, Some(SpeedClass::Rev)]), SpeedClass::Rev);
    }

    #[test]
    fn a_pin_with_no_connections_is_stopped() {
        assert_eq!(solve_pin([None, None]), SpeedClass::Stop);
    }

    #[test]
    fn the_positive_step_wins_when_both_sides_disagree() {
        let got = solve_pin([Some(SpeedClass::Rev), Some(SpeedClass::Fwd)]);
        assert_eq!(got, SpeedClass::Rev, "recorded first-wins simplification");
    }

    #[test]
    fn a_stopped_neighbour_leaves_the_pin_stopped() {
        let stopped = solve_pin([Some(SpeedClass::Stop), None]);
        assert_eq!(stopped, SpeedClass::Stop);
    }

    #[test]
    fn speed_classes_carry_the_parent_rpm_magnitude() {
        assert_eq!(SpeedClass::Fwd.rpm(), 32);
        assert_eq!(SpeedClass::Stop.rpm(), 0);
        assert_eq!(SpeedClass::Rev.rpm(), -32);
        assert_eq!(SpeedClass::from_state("fwd"), SpeedClass::Fwd);
        assert_eq!(SpeedClass::from_state("rev"), SpeedClass::Rev);
        assert_eq!(SpeedClass::from_state("anything"), SpeedClass::Stop);
        assert_eq!(SpeedClass::Fwd.state(), "fwd");
    }

    #[test]
    fn axes_report_their_steps_and_membership() {
        assert_eq!(Axis::X.step(), [1, 0, 0]);
        assert_eq!(Axis::Y.step(), [0, 1, 0]);
        assert_eq!(Axis::Z.step(), [0, 0, 1]);
        assert!(Axis::X.contains([-1, 0, 0]));
        assert!(!Axis::X.contains([0, 1, 0]));
        assert!(Axis::Z.contains([0, 0, -1]));
    }

    #[test]
    fn the_pin_binds_every_landed_parent_kinetic_block() {
        for id in AXIAL_PARENT {
            assert_eq!(
                parent_axis(id, "y", ""),
                Some(Axis::Y),
                "{id} reads its axis property"
            );
        }
        for id in FACING_PARENT {
            assert_eq!(
                parent_axis(id, "", "west"),
                Some(Axis::X),
                "{id} reads facing west as x"
            );
        }
        for id in RUN_AXIS_PARENT {
            assert_eq!(
                parent_axis(id, "x", "west"),
                Some(Axis::X),
                "{id} runs along its axis and carries speed there"
            );
        }
    }

    #[test]
    fn a_turned_crank_wheel_carries_forward_and_an_idle_one_stops() {
        assert_eq!(
            crank_speed(CRANK_TICKS),
            SpeedClass::Fwd,
            "a turned crank drives"
        );
        assert_eq!(
            crank_speed(CRANK_TICKS).rpm(),
            32,
            "the parent hand-crank magnitude"
        );
        assert_eq!(
            crank_speed(0),
            SpeedClass::Stop,
            "an expired window does not"
        );
    }

    #[test]
    fn both_crank_wheels_are_recognised_and_other_blocks_are_not() {
        assert!(is_crank_wheel("createconnected:crank_wheel"));
        assert!(is_crank_wheel("createconnected:large_crank_wheel"));
        assert!(!is_crank_wheel("createconnected:shear_pin"));
        assert!(!is_crank_wheel("create_reborn:cogwheel"));
    }

    #[test]
    fn the_turn_window_ticks_down_and_expires() {
        assert_eq!(tick_window(CRANK_TICKS), Some(CRANK_TICKS - 1));
        assert_eq!(tick_window(2), Some(1));
        assert_eq!(tick_window(1), None);
        assert_eq!(tick_window(0), None);
    }

    #[test]
    fn facings_map_to_the_parents_axes() {
        assert_eq!(axis_facing("east"), Axis::X);
        assert_eq!(axis_facing("west"), Axis::X);
        assert_eq!(axis_facing("up"), Axis::Y);
        assert_eq!(axis_facing("down"), Axis::Y);
        assert_eq!(axis_facing("north"), Axis::Z);
        assert_eq!(axis_facing("south"), Axis::Z);
    }

    #[test]
    fn only_landed_parent_kinetics_are_recognised() {
        assert!(is_parent_kinetic("create_reborn:gearbox"));
        assert!(is_parent_kinetic("create_reborn:belt"));
        assert!(!is_parent_kinetic("create_reborn:andesite_casing"));
        assert!(!is_parent_kinetic("create:shaft"));
    }

    #[test]
    fn a_clicked_face_sets_the_wheels_axis_and_handle_side() {
        for (face, axis) in [
            ("east", Axis::X),
            ("west", Axis::X),
            ("up", Axis::Y),
            ("down", Axis::Y),
            ("north", Axis::Z),
            ("south", Axis::Z),
        ] {
            assert_eq!(placement_shape(face), (axis, face), "{face}");
        }
    }

    #[test]
    fn the_handle_side_lies_along_the_wheels_axis() {
        for face in ["down", "up", "north", "south", "west", "east"] {
            let (axis, facing) = placement_shape(face);
            assert_eq!(axis_of(facing), axis, "{facing} must lie along {axis:?}");
            assert_eq!(axis_of(face), axis, "{face} names the same axis");
        }
    }

    #[test]
    fn a_neighbouring_cogwheel_prefers_its_axis_over_the_clicked_side() {
        // Clicked east face (support to the west) beside a cogwheel rotating
        // around y: the handle side follows y, not the clicked side's x.
        let neighbours = [None, None, None, None, Some(Axis::Y), None];
        assert_eq!(preferred_axis(neighbours), Some(Axis::Y));
        assert_eq!(
            placement_shape_preferred(Axis::Y, "west"),
            (Axis::Y, "up"),
            "looking west, the handle side on y is up"
        );
        // Without a cogwheel the clicked face decides, as in slice 5.
        assert_eq!(preferred_axis([None; 6]), None);
        assert_eq!(placement_shape("east"), (Axis::X, "east"));
    }

    #[test]
    fn the_preferred_handle_side_is_opposite_the_nearest_look_direction() {
        assert_eq!(facing_opposite(Axis::Y, "west"), "up");
        assert_eq!(facing_opposite(Axis::Y, "down"), "up");
        assert_eq!(facing_opposite(Axis::Y, "up"), "down");
        assert_eq!(facing_opposite(Axis::X, "east"), "west");
        assert_eq!(facing_opposite(Axis::X, "north"), "east");
        assert_eq!(facing_opposite(Axis::Z, "north"), "south");
        assert_eq!(facing_opposite(Axis::Z, "up"), "north");
    }

    #[test]
    fn two_cogwheels_on_different_axes_cancel_the_preference() {
        // Both sit on x-facing sides, so neither is coaxial with its side:
        // west reports z, east reports y -> two different axes cancel.
        let conflicting = [None, None, None, None, Some(Axis::Z), Some(Axis::Y)];
        assert_eq!(preferred_axis(conflicting), None);
        let agreeing = [None, None, None, None, Some(Axis::Y), Some(Axis::Y)];
        assert_eq!(preferred_axis(agreeing), Some(Axis::Y));
    }

    #[test]
    fn a_cogwheel_coaxial_with_its_side_prefers_nothing() {
        // The west side lies on x: a cogwheel rotating around x is ignored.
        assert_eq!(
            preferred_axis([None, None, None, None, Some(Axis::X), None]),
            None
        );
        // The up side lies on y, same rule.
        assert_eq!(
            preferred_axis([None, Some(Axis::Y), None, None, None, None]),
            None
        );
    }

    #[test]
    fn the_nearest_looking_direction_snaps_to_the_dominant_axis() {
        assert_eq!(nearest_looking(0.0, 0.0), "south");
        assert_eq!(nearest_looking(90.0, 0.0), "west");
        assert_eq!(nearest_looking(180.0, 0.0), "north");
        assert_eq!(nearest_looking(-90.0, 0.0), "east");
        assert_eq!(nearest_looking(0.0, -90.0), "up");
        assert_eq!(nearest_looking(0.0, 90.0), "down");
        assert_eq!(nearest_looking(30.0, 0.0), "south");
    }

    #[test]
    fn only_cogwheel_blocks_count_for_the_preference() {
        assert!(is_cogwheel("create_reborn:cogwheel"));
        assert!(is_cogwheel("create_reborn:large_cogwheel"));
        assert!(is_cogwheel("createconnected:crank_wheel"));
        assert!(is_cogwheel("createconnected:large_crank_wheel"));
        assert!(!is_cogwheel("create_reborn:shaft"));
        assert!(!is_cogwheel("create_reborn:gearbox"));
    }

    #[test]
    fn a_wheel_placed_into_water_starts_waterlogged() {
        assert_eq!(waterlogged_value(true), "true", "water at the position");
        assert_eq!(waterlogged_value(false), "false", "a dry position");
        assert!(holds_water(Some("true")));
        assert!(!holds_water(Some("false")));
        assert!(
            !holds_water(None),
            "a state without the property holds none"
        );
    }

    #[test]
    fn a_bucket_fills_a_dry_wheel_and_drains_a_waterlogged_one() {
        assert_eq!(
            bucket_action(false, Some("minecraft:water_bucket")),
            BucketAction::Fill
        );
        assert_eq!(
            bucket_action(true, Some("minecraft:bucket")),
            BucketAction::Drain
        );
        assert_eq!(
            bucket_action(true, Some("minecraft:water_bucket")),
            BucketAction::None,
            "a wheel already holding water takes no more"
        );
        assert_eq!(
            bucket_action(false, Some("minecraft:bucket")),
            BucketAction::None,
            "an empty bucket has nothing to take from a dry wheel"
        );
        assert_eq!(
            bucket_action(false, None),
            BucketAction::None,
            "an empty hand turns the crank"
        );
        assert_eq!(
            bucket_action(false, Some("minecraft:iron_pickaxe")),
            BucketAction::None
        );
    }

    #[test]
    fn the_parents_machine_kinetics_bind_by_their_own_state_shape() {
        // The machines landed after slice 2: the saw, press, basin, deployer
        // and fan are driven from their back along `facing` (the parent reads
        // the facing axis), the crushing wheel carries `axis`, and the
        // millstone turns around y with no axis property at all.
        for id in [
            "create_reborn:mechanical_saw",
            "create_reborn:mechanical_press",
            "create_reborn:basin",
            "create_reborn:deployer",
            "create_reborn:encased_fan",
        ] {
            assert_eq!(
                parent_axis(id, "", "east"),
                Some(Axis::X),
                "{id} facing east is x"
            );
            assert_eq!(
                parent_axis(id, "", "up"),
                Some(Axis::Y),
                "{id} facing up is y"
            );
        }
        assert_eq!(
            parent_axis("create_reborn:crushing_wheel", "y", ""),
            Some(Axis::Y),
            "the crushing wheel is driven along its axis"
        );
        assert_eq!(
            parent_axis("create_reborn:millstone", "", ""),
            Some(Axis::Y),
            "the millstone turns around y without an axis property"
        );
        assert_eq!(
            parent_axis("create_reborn:andesite_casing", "x", "east"),
            None,
            "a non-kinetic parent block stays unbound"
        );
    }

    #[test]
    fn block_state_properties_are_read_by_name() {
        let state = "createconnected:crank_wheel[axis=x,facing=east,speed=fwd,waterlogged=true]";
        assert_eq!(state_property(state, "waterlogged"), Some("true"));
        assert_eq!(state_property(state, "axis"), Some("x"));
        assert_eq!(state_property(state, "facing"), Some("east"));
        assert_eq!(state_property(state, "powered"), None);
        assert_eq!(state_property("minecraft:stone", "waterlogged"), None);
    }

    fn kinetic(axis: Axis, speed: SpeedClass) -> Met {
        Met::Kinetic { axis, speed }
    }

    fn landed(axis: Axis, speed: SpeedClass) -> Option<Landed> {
        Some(Landed { axis, speed })
    }

    /// A block reader over `entries`: the listed offsets answer their block,
    /// every other offset is empty.
    fn path<const N: usize>(entries: [([i32; 3], Met); N]) -> impl FnMut([i32; 3]) -> Met {
        move |offset| {
            for (at, met) in entries {
                if at == offset {
                    return met;
                }
            }
            Met::Nothing
        }
    }

    #[test]
    fn a_cross_connector_passes_perpendicular_and_stops_on_its_axis() {
        let mut across = path([
            ([1, 0, 0], Met::Cross { axis: Axis::Y }),
            ([2, 0, 0], kinetic(Axis::X, SpeedClass::Fwd)),
        ]);
        let got = walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut across);
        let want = landed(Axis::X, SpeedClass::Fwd);
        assert_eq!(got, want, "perpendicular passes");
        let mut along = path([
            ([1, 0, 0], Met::Cross { axis: Axis::X }),
            ([2, 0, 0], kinetic(Axis::X, SpeedClass::Fwd)),
        ]);
        let got = walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut along);
        assert_eq!(got, None, "a connection along the axis is isolated");
    }

    #[test]
    fn a_directly_perpendicular_neighbour_is_not_a_connection() {
        // The block must have a shaft towards the pin: a z shaft east of an
        // x connection is dropped by the walk, so the pin stops.
        let mut at = path([([1, 0, 0], kinetic(Axis::Z, SpeedClass::Fwd))]);
        assert_eq!(walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut at), None);
    }

    #[test]
    fn a_parallel_gearbox_inverts_along_its_shaft_faces() {
        let mut across = path([
            ([1, 0, 0], Met::Parallel { axis: Axis::Y }),
            ([2, 0, 0], kinetic(Axis::X, SpeedClass::Fwd)),
        ]);
        let got = walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut across);
        assert_eq!(got, landed(Axis::X, SpeedClass::Rev));
        let mut on_axis = path([
            ([1, 0, 0], Met::Parallel { axis: Axis::X }),
            ([2, 0, 0], kinetic(Axis::X, SpeedClass::Fwd)),
        ]);
        let got = walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut on_axis);
        assert_eq!(got, None, "there is no shaft on the axis face");
    }

    #[test]
    fn a_six_way_gearbox_inverts_on_every_face() {
        let mut at = path([
            ([0, 1, 0], Met::SixWay { axis: Axis::Y }),
            ([0, 2, 0], kinetic(Axis::Y, SpeedClass::Rev)),
        ]);
        let got = walk([0, 1, 0], MAX_FORWARD_DEPTH, &mut at);
        let want = landed(Axis::Y, SpeedClass::Fwd);
        assert_eq!(got, want, "the axis face relays");
        let mut side = path([
            ([1, 0, 0], Met::SixWay { axis: Axis::Y }),
            ([2, 0, 0], kinetic(Axis::X, SpeedClass::Rev)),
        ]);
        let got = walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut side);
        assert_eq!(got, landed(Axis::X, SpeedClass::Fwd));
    }

    #[test]
    fn a_six_way_relays_laterally_between_side_faces() {
        // A pin south of the six-way (axis y) and a source shaft west: the
        // connection turns a corner inside the gearbox. Entry south, exit
        // west: the axis directions differ and neither face lies on the
        // block axis, so upstream inverts.
        let mut at = path([
            ([0, 0, -1], Met::SixWay { axis: Axis::Y }),
            ([-1, 0, -1], kinetic(Axis::X, SpeedClass::Fwd)),
        ]);
        assert_eq!(
            walk([0, 0, -1], MAX_FORWARD_DEPTH, &mut at),
            landed(Axis::X, SpeedClass::Rev),
            "south in, west out relays across the six-way"
        );
    }

    #[test]
    fn a_parallel_gearbox_relays_laterally_by_the_axis_direction_rule() {
        // Entry west; exit north (both negative axis directions) is not
        // inverted, exit south (positive) is: upstream
        // `ParallelGearboxBlockEntity.getRotationSpeedModifier` compares only
        // the two `AxisDirection`s.
        let mut same = path([
            ([1, 0, 0], Met::Parallel { axis: Axis::Y }),
            ([1, 0, -1], kinetic(Axis::Z, SpeedClass::Fwd)),
        ]);
        assert_eq!(
            walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut same),
            landed(Axis::Z, SpeedClass::Fwd),
            "west in, north out: same axis direction"
        );
        let mut differ = path([
            ([1, 0, 0], Met::Parallel { axis: Axis::Y }),
            ([1, 0, 1], kinetic(Axis::Z, SpeedClass::Fwd)),
        ]);
        assert_eq!(
            walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut differ),
            landed(Axis::Z, SpeedClass::Rev),
            "west in, south out: opposite axis direction"
        );
    }

    #[test]
    fn a_cross_connector_does_not_turn_a_corner() {
        // Upstream `CrossConnectorBlock.forwardConnection` keeps the
        // direction: a connection entering west leaves east, never north.
        let mut at = path([
            ([1, 0, 0], Met::Cross { axis: Axis::Y }),
            ([1, 0, -1], kinetic(Axis::Z, SpeedClass::Fwd)),
        ]);
        assert_eq!(walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut at), None);
    }

    #[test]
    fn the_kinetic_bridge_forwards_along_its_facing_axis() {
        let entries = [
            ([-1, 0, 0], Met::BridgeDestination { facing: [1, 0, 0] }),
            ([-2, 0, 0], Met::BridgeSource { facing: [1, 0, 0] }),
            ([-3, 0, 0], kinetic(Axis::X, SpeedClass::Fwd)),
        ];
        let mut at = path(entries);
        let got = walk([-1, 0, 0], MAX_FORWARD_DEPTH, &mut at);
        assert_eq!(got, landed(Axis::X, SpeedClass::Fwd));
        let mut at = path(entries);
        assert_eq!(walk([0, 1, 0], MAX_FORWARD_DEPTH, &mut at), None);
        let mut at = path(entries);
        assert_eq!(walk([1, 0, 0], MAX_FORWARD_DEPTH, &mut at), None);
    }

    #[test]
    fn a_forwarded_chain_stops_at_the_depth_limit() {
        let mut endless = |offset: [i32; 3]| match offset {
            [x, 0, 0] if x < 0 => Met::Cross { axis: Axis::Y },
            _ => Met::Nothing,
        };
        assert_eq!(
            walk([-1, 0, 0], MAX_FORWARD_DEPTH, &mut endless),
            None,
            "too deep"
        );
        let limit = MAX_FORWARD_DEPTH as i32;
        let mut deep = |offset: [i32; 3]| match offset {
            [x, 0, 0] if x == -limit => kinetic(Axis::X, SpeedClass::Fwd),
            [x, 0, 0] if x < 0 => Met::Cross { axis: Axis::Y },
            _ => Met::Nothing,
        };
        assert_eq!(
            walk([-1, 0, 0], MAX_FORWARD_DEPTH, &mut deep),
            landed(Axis::X, SpeedClass::Fwd),
            "the limit still lands"
        );
    }

    #[test]
    fn the_split_shaft_modifier_follows_the_upstream_signs() {
        assert_eq!(gearbox_sign(false, Axis::Y, "east", "east"), 1);
        assert_eq!(gearbox_sign(false, Axis::Y, "east", "west"), -1);
        assert_eq!(gearbox_sign(false, Axis::Y, "east", "up"), 1);
        assert_eq!(gearbox_sign(true, Axis::Y, "up", "east"), -1);
        assert_eq!(gearbox_sign(true, Axis::Y, "up", "down"), -1);
        assert_eq!(gearbox_sign(true, Axis::Y, "east", "west"), -1);
        assert_eq!(gearbox_sign(true, Axis::Y, "east", "south"), 1);
    }

    #[test]
    fn a_cross_connector_is_placed_by_the_looking_axis() {
        let no_pref = cross_placement_axis(None, Axis::X, false, Axis::Y);
        assert_eq!(no_pref, Axis::X, "no preference takes the look axis");
        let sneak = cross_placement_axis(Some(Axis::Y), Axis::X, true, Axis::Z);
        assert_eq!(sneak, Axis::Z, "sneak keeps the click");
        let quirk = cross_placement_axis(Some(Axis::Y), Axis::Y, false, Axis::X);
        assert_eq!(quirk, Axis::X, "look on the axis flips");
        let quirk = cross_placement_axis(Some(Axis::Z), Axis::Z, false, Axis::X);
        assert_eq!(quirk, Axis::Y);
        let pref = cross_placement_axis(Some(Axis::Y), Axis::X, false, Axis::Z);
        assert_eq!(pref, Axis::X, "otherwise the look wins");
        let sneak = cross_placement_axis(None, Axis::Z, true, Axis::Y);
        assert_eq!(sneak, Axis::Z, "no preference: still the look axis");
    }

    #[test]
    fn a_kinetic_shaft_face_follows_each_blocks_own_rule() {
        assert!(shaft_towards("create_reborn:shaft", "x", "", [1, 0, 0]));
        assert!(!shaft_towards("create_reborn:shaft", "x", "", [0, 1, 0]));
        assert!(shaft_towards(CROSS_CONNECTOR, "y", "", [1, 0, 0]));
        assert!(!shaft_towards(CROSS_CONNECTOR, "y", "", [0, 1, 0]));
        assert!(shaft_towards(SIX_WAY_GEARBOX, "y", "", [0, 1, 0]));
        assert!(shaft_towards(KINETIC_BRIDGE, "", "east", [-1, 0, 0]));
        assert!(!shaft_towards(KINETIC_BRIDGE, "", "east", [1, 0, 0]));
        assert!(shaft_towards(
            KINETIC_BRIDGE_DESTINATION,
            "",
            "east",
            [1, 0, 0]
        ));
        assert!(!shaft_towards(
            KINETIC_BRIDGE_DESTINATION,
            "",
            "east",
            [-1, 0, 0]
        ));
        assert!(!shaft_towards("minecraft:stone", "", "", [1, 0, 0]));
    }

    #[test]
    fn every_junction_reports_its_rotation_axis() {
        assert_eq!(junction_axis(CROSS_CONNECTOR, "x", ""), Some(Axis::X));
        assert_eq!(junction_axis(PARALLEL_GEARBOX, "z", ""), Some(Axis::Z));
        assert_eq!(junction_axis(SIX_WAY_GEARBOX, "y", ""), Some(Axis::Y));
        assert_eq!(junction_axis(KINETIC_BRIDGE, "", "east"), Some(Axis::X));
        let dest = junction_axis(KINETIC_BRIDGE_DESTINATION, "", "north");
        assert_eq!(dest, Some(Axis::Z));
        assert_eq!(junction_axis("create_reborn:shaft", "x", ""), None);
    }

    #[test]
    fn a_casing_encases_the_cross_connector() {
        assert_eq!(
            encased_variant(ANDESITE_CASING),
            Some(ANDESITE_ENCASED_CROSS),
            "andesite casing"
        );
        assert_eq!(
            encased_variant(BRASS_CASING),
            Some(BRASS_ENCASED_CROSS),
            "brass casing"
        );
        assert_eq!(encased_variant("create_reborn:shaft"), None);
        assert_eq!(encased_variant("minecraft:andesite"), None);
    }

    #[test]
    fn the_cross_family_is_cross_like_and_forwards_like_the_plain_one() {
        for id in [CROSS_CONNECTOR, ANDESITE_ENCASED_CROSS, BRASS_ENCASED_CROSS] {
            assert!(is_cross_like(id), "{id} is cross-like");
            assert!(is_junction(id), "{id} is a junction");
            assert_eq!(junction_axis(id, "y", ""), Some(Axis::Y), "{id}");
            assert!(
                shaft_towards(id, "y", "", [1, 0, 0]),
                "{id} has a shaft perpendicular to its axis"
            );
            assert!(
                !shaft_towards(id, "y", "", [0, 1, 0]),
                "{id} isolates its axis"
            );
        }
        assert!(!is_cross_like("create_reborn:shaft"));
        assert!(is_encased_cross(ANDESITE_ENCASED_CROSS));
        assert!(!is_encased_cross(CROSS_CONNECTOR));
    }

    #[test]
    fn the_casing_action_follows_the_upstream_click_rules() {
        let casing = Some(ANDESITE_CASING);
        assert_eq!(
            casing_action(CROSS_CONNECTOR, casing, false),
            CasingAction::Encase(ANDESITE_ENCASED_CROSS)
        );
        assert_eq!(
            casing_action(CROSS_CONNECTOR, casing, true),
            CasingAction::None,
            "sneaking passes the click on"
        );
        assert_eq!(
            casing_action(ANDESITE_ENCASED_CROSS, Some(WRENCH), true),
            CasingAction::Unencase,
            "sneak + wrench strips the casing"
        );
        assert_eq!(
            casing_action(ANDESITE_ENCASED_CROSS, Some(WRENCH), false),
            CasingAction::None,
            "the plain wrench click is not the removal"
        );
        assert_eq!(
            casing_action(ANDESITE_ENCASED_CROSS, casing, false),
            CasingAction::None,
            "an encased block is not encased again"
        );
        assert_eq!(
            casing_action(CROSS_CONNECTOR, Some(WRENCH), true),
            CasingAction::None,
            "a plain cross has no casing to strip"
        );
    }

    #[test]
    fn a_wrench_turns_the_cross_axis_around_the_clicked_face() {
        // Upstream IWrenchable.getRotatedBlockState: the pillar axis turned 90
        // degrees around the clicked face's axis. A click on the block's own
        // axis keeps it; any other click swaps in the third axis.
        for (axis, clicked, want) in [
            (Axis::X, Axis::X, Axis::X),
            (Axis::Y, Axis::Y, Axis::Y),
            (Axis::Z, Axis::Z, Axis::Z),
            (Axis::X, Axis::Y, Axis::Z),
            (Axis::Y, Axis::X, Axis::Z),
            (Axis::Y, Axis::Z, Axis::X),
            (Axis::Z, Axis::Y, Axis::X),
            (Axis::X, Axis::Z, Axis::Y),
            (Axis::Z, Axis::X, Axis::Y),
        ] {
            assert_eq!(
                wrench_axis(axis, clicked),
                want,
                "{axis:?} clicked {clicked:?}"
            );
        }
    }

    #[test]
    fn a_sneak_wrench_dismantles_only_the_plain_cross() {
        assert_eq!(
            dismantle_action(CROSS_CONNECTOR, Some(WRENCH), true, false, false),
            DismantleAction::DestroyWithDrops,
            "a sneak wrench click destroys the plain cross"
        );
        assert_eq!(
            dismantle_action(CROSS_CONNECTOR, Some(WRENCH), false, false, false),
            DismantleAction::None,
            "a non-sneak wrench click turns it instead"
        );
        assert_eq!(
            dismantle_action(ANDESITE_ENCASED_CROSS, Some(WRENCH), true, false, false),
            DismantleAction::None,
            "the encased cross strips its casing instead"
        );
        assert_eq!(
            dismantle_action(CROSS_CONNECTOR, Some("minecraft:stick"), true, false, false),
            DismantleAction::None,
            "only the wrench dismantles"
        );
        assert_eq!(
            dismantle_action("create_reborn:shaft", Some(WRENCH), true, false, false),
            DismantleAction::None,
            "the wrench's dismantle is the cross's own"
        );
    }

    #[test]
    fn a_survival_player_gets_the_dismantled_drops_and_a_creative_one_does_not() {
        assert_eq!(
            dismantle_action(CROSS_CONNECTOR, Some(WRENCH), true, false, false),
            DismantleAction::DestroyWithDrops,
            "a survival player's drops go to them (upstream placeItemBackInInventory)"
        );
        assert_eq!(
            dismantle_action(CROSS_CONNECTOR, Some(WRENCH), true, true, false),
            DismantleAction::DestroyWithoutDrops,
            "a creative player gets no drops (upstream !player.isCreative())"
        );
    }

    #[test]
    fn every_junction_inherits_the_sneak_wrench_destroy() {
        // Upstream IWrenchable.onSneakWrenched is inherited by every one of
        // these (RotatedPillarKineticBlock for the gearboxes, Directional
        // KineticBlock for the bridge pair); none overrides it except the
        // destination, exercised below with its source.
        for id in [
            CROSS_CONNECTOR,
            PARALLEL_GEARBOX,
            SIX_WAY_GEARBOX,
            KINETIC_BRIDGE,
            KINETIC_BRIDGE_DESTINATION,
        ] {
            assert!(is_dismantleable(id), "{id} is dismantleable");
            assert_eq!(
                dismantle_action(id, Some(WRENCH), true, false, false),
                DismantleAction::DestroyWithDrops,
                "{id}: a survival player gets the drops"
            );
            assert_eq!(
                dismantle_action(id, Some(WRENCH), true, true, false),
                DismantleAction::DestroyWithoutDrops,
                "{id}: a creative player gets none"
            );
        }
    }

    #[test]
    fn the_encased_cross_strips_its_casing_instead_of_dismantling() {
        for id in ENCASED_CROSSES {
            assert!(!is_dismantleable(id), "{id} answers the casing path");
            assert_eq!(
                dismantle_action(id, Some(WRENCH), true, false, false),
                DismantleAction::None,
                "{id}: the sneak wrench strips the casing"
            );
        }
    }

    #[test]
    fn only_a_sneak_wrench_click_dismantles_a_junction() {
        assert_eq!(
            dismantle_action(PARALLEL_GEARBOX, Some(WRENCH), false, false, false),
            DismantleAction::None,
            "a non-sneak click never dismantles"
        );
        assert_eq!(
            dismantle_action(
                PARALLEL_GEARBOX,
                Some("minecraft:stick"),
                true,
                false,
                false
            ),
            DismantleAction::None,
            "only the wrench dismantles"
        );
        assert_eq!(
            dismantle_action("create_reborn:shaft", Some(WRENCH), true, false, false),
            DismantleAction::None,
            "the parent's blocks are not ours to dismantle"
        );
        assert_eq!(
            dismantle_action(ANDESITE_ENCASED_CROSS, Some(WRENCH), true, false, true),
            DismantleAction::None,
            "the source flag does not change the encased cross"
        );
    }

    #[test]
    fn a_blocked_bridge_front_destroys_its_source_with_drops() {
        // Upstream KineticBridgeBlock.tick: the wanted destination stays; a
        // free (or correctable) front gets the destination written; anything
        // else destroys the source - destroyBlock(pos, true), which drops the
        // source's own loot as item entities.
        assert_eq!(
            bridge_front_action(true, true),
            BridgeFrontAction::Keep,
            "a correct front stays"
        );
        assert_eq!(
            bridge_front_action(true, false),
            BridgeFrontAction::Keep,
            "the wanted destination wins over the free test"
        );
        assert_eq!(
            bridge_front_action(false, true),
            BridgeFrontAction::MakeDestination,
            "a free front gets the destination"
        );
        assert_eq!(
            bridge_front_action(false, false),
            BridgeFrontAction::DestroySourceWithDrops,
            "a blocked front destroys the source with drops (upstream destroyBlock(pos, true))"
        );
    }

    #[test]
    fn the_bridge_destination_retargets_a_still_valid_source() {
        // Upstream KineticBridgeDestinationBlock.onSneakWrenched destroys the
        // source instead of the destination; the source's onRemove then takes
        // the destination without a second drop.
        assert_eq!(
            dismantle_action(KINETIC_BRIDGE_DESTINATION, Some(WRENCH), true, false, true),
            DismantleAction::DestroySourceWithDrops,
            "a survival player gets the source's drops"
        );
        assert_eq!(
            dismantle_action(KINETIC_BRIDGE_DESTINATION, Some(WRENCH), true, true, true),
            DismantleAction::DestroySourceWithoutDrops,
            "a creative player gets none"
        );
        assert_eq!(
            dismantle_action(KINETIC_BRIDGE_DESTINATION, Some(WRENCH), true, false, false),
            DismantleAction::DestroyWithDrops,
            "without a valid source the destination is dismantled itself"
        );
        assert_eq!(
            dismantle_action(PARALLEL_GEARBOX, Some(WRENCH), true, false, true),
            DismantleAction::DestroyWithDrops,
            "the source flag only matters for the destination"
        );
    }

    #[test]
    fn the_wrench_action_turns_crosses_only_without_sneaking() {
        assert_eq!(
            wrench_action(CROSS_CONNECTOR, Some(WRENCH), false, Axis::Y, Axis::X),
            WrenchAction::Rotate(Axis::Z),
            "a wrench click on the plain cross turns it"
        );
        assert_eq!(
            wrench_action(
                ANDESITE_ENCASED_CROSS,
                Some(WRENCH),
                false,
                Axis::Y,
                Axis::X
            ),
            WrenchAction::Rotate(Axis::Z),
            "the encased cross inherits the turn"
        );
        assert_eq!(
            wrench_action(BRASS_ENCASED_CROSS, Some(WRENCH), false, Axis::Z, Axis::Y),
            WrenchAction::Rotate(Axis::X)
        );
        assert_eq!(
            wrench_action(CROSS_CONNECTOR, Some(WRENCH), true, Axis::Y, Axis::X),
            WrenchAction::None,
            "sneaking is the casing path, not the turn"
        );
        assert_eq!(
            wrench_action(CROSS_CONNECTOR, None, false, Axis::Y, Axis::X),
            WrenchAction::None,
            "an empty hand does not turn"
        );
        assert_eq!(
            wrench_action(
                CROSS_CONNECTOR,
                Some("minecraft:stick"),
                false,
                Axis::Y,
                Axis::X
            ),
            WrenchAction::None,
            "a non-wrench item does not turn"
        );
        assert_eq!(
            wrench_action("create_reborn:shaft", Some(WRENCH), false, Axis::Y, Axis::X),
            WrenchAction::None,
            "the wrench turn is the cross connector's own"
        );
    }

    #[test]
    fn a_wrench_turns_the_gearboxes_too() {
        // Upstream IRotate extends IWrenchable, so the pillar gearbox
        // derivatives inherit IWrenchable.getRotatedBlockState over AXIS:
        // the same 90-degree turn around the clicked face as the cross family.
        assert_eq!(
            wrench_action(PARALLEL_GEARBOX, Some(WRENCH), false, Axis::Y, Axis::X),
            WrenchAction::Rotate(Axis::Z),
            "an east click turns the parallel gearbox y -> z"
        );
        assert_eq!(
            wrench_action(SIX_WAY_GEARBOX, Some(WRENCH), false, Axis::Z, Axis::Y),
            WrenchAction::Rotate(Axis::X),
            "an up click turns the six-way z -> x"
        );
        assert_eq!(
            wrench_action(PARALLEL_GEARBOX, Some(WRENCH), false, Axis::Y, Axis::Y),
            WrenchAction::Rotate(Axis::Y),
            "a click on the gearbox's own axis keeps it"
        );
        assert_eq!(
            wrench_action(SIX_WAY_GEARBOX, Some(WRENCH), true, Axis::Y, Axis::X),
            WrenchAction::None,
            "sneaking is the dismantle path, not the turn"
        );
        assert_eq!(
            wrench_action(
                PARALLEL_GEARBOX,
                Some("minecraft:stick"),
                false,
                Axis::Y,
                Axis::X
            ),
            WrenchAction::None,
            "only the wrench turns"
        );
        // Upstream KineticBridgeBlock and its destination override
        // onWrenched to answer PASS: a directional block never turns.
        assert_eq!(
            wrench_action(KINETIC_BRIDGE, Some(WRENCH), false, Axis::X, Axis::Y),
            WrenchAction::None,
            "the bridge passes the wrench click"
        );
        assert_eq!(
            wrench_action(
                KINETIC_BRIDGE_DESTINATION,
                Some(WRENCH),
                false,
                Axis::Z,
                Axis::X
            ),
            WrenchAction::None,
            "the bridge destination passes it too"
        );
    }

    #[test]
    fn a_horizontal_gearbox_drops_its_vertical_item() {
        // Upstream ParallelGearboxBlock/SixWayGearboxBlock.getDrops map a
        // horizontal block (axis x or z) to the vertical item variant; a
        // vertical block (axis y) keeps the loot table's own item.
        for (id, vertical) in [
            (PARALLEL_GEARBOX, VERTICAL_PARALLEL_GEARBOX),
            (SIX_WAY_GEARBOX, VERTICAL_SIX_WAY_GEARBOX),
        ] {
            assert_eq!(
                vertical_gearbox_variant(id, "x"),
                Some(vertical),
                "{id} on x"
            );
            assert_eq!(
                vertical_gearbox_variant(id, "z"),
                Some(vertical),
                "{id} on z"
            );
            assert_eq!(
                vertical_gearbox_variant(id, "y"),
                None,
                "{id} keeps itself on y"
            );
        }
        assert_eq!(vertical_gearbox_variant(CROSS_CONNECTOR, "x"), None);
        assert_eq!(vertical_gearbox_variant(SHEAR_PIN, "y"), None);
    }
}
