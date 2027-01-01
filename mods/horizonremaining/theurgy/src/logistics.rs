//! Mercurial logistics' pure rules: copper wires join logistics blocks into
//! a graph (`logistics/Wires.java`, `logistics/Logistics.java`), and a leaf
//! extractor moves substance to a leaf inserter in the same graph component
//! (and sub-network: capability + frequency) every 20 ticks — fluids up to
//! 5,000 mB (`LogisticsFluidExtractorBehaviour`), items up to a 64-stack
//! from the first matching slot (`LogisticsItemExtractorBehaviour`). The
//! copper wire item connects two blocks within Manhattan range 32
//! (`ItemRegistry.COPPER_WIRE`, a `WireItem` of max range 32).

use crate::filters::AppliedFilter;

/// A block position in the logistics graph.
pub type Pos = [i32; 3];

/// A logistics node's six-way facing (`DirectionalBlock.FACING`): the face it
/// was placed against, pointing away from the block it interacts with. The
/// node targets the block behind its facing
/// (`Logistics…BlockItem.updateCustomBlockEntityTag` records
/// `pos.relative(FACING.getOpposite())`), and the wand's direction override
/// replaces the direction its target is asked through (`getTargetContext`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Facing {
    /// `facing=down`.
    Down,
    /// `facing=up`: upstream's `registerDefaultState`.
    #[default]
    Up,
    /// `facing=north`.
    North,
    /// `facing=south`.
    South,
    /// `facing=west`.
    West,
    /// `facing=east`.
    East,
}

impl Facing {
    /// Every facing in vanilla's `Direction` declaration order.
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];

    /// The block-state property value.
    #[must_use]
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

    /// A property value back to a facing; anything else is `None`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|facing| facing.as_str() == name)
    }

    /// `Direction.get3DDataValue` (the wand's stored override value).
    #[must_use]
    pub const fn data(self) -> i32 {
        match self {
            Self::Down => 0,
            Self::Up => 1,
            Self::North => 2,
            Self::South => 3,
            Self::West => 4,
            Self::East => 5,
        }
    }

    /// A stored 3D data value back to a facing; anything else is `None`.
    #[must_use]
    pub fn from_data(value: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|facing| facing.data() == value)
    }

    /// The opposite direction.
    #[must_use]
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

    /// The step to the neighbour this facing points into
    /// (`Direction.getUnitVec3i`).
    #[must_use]
    pub const fn offset(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }
}

/// The neighbour `pos` targets: the block behind its facing, exactly where
/// upstream's `BlockItem` records it at placement.
#[must_use]
pub fn target_of(pos: Pos, facing: Facing) -> Pos {
    let step = facing.opposite().offset();
    [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]]
}

/// The direction a target is asked through (`LeafNodeBehaviour.getTargetContext`):
/// the wand's override when one is set, else the node's own facing.
#[must_use]
pub fn target_context(facing: Facing, direction_override: Option<i32>) -> Facing {
    direction_override
        .and_then(Facing::from_data)
        .unwrap_or(facing)
}

/// `DirectionalBlock.getStateForPlacement`: the clicked face becomes the
/// facing, flipped when the block behind it is the same block already facing
/// that way (so two nodes placed back to back point away from each other).
/// `behind` is `(same block, its facing)` when a facing block stands there.
#[must_use]
pub fn placement_facing(clicked: Facing, behind: Option<(bool, Facing)>) -> Facing {
    match behind {
        Some((true, facing)) if facing == clicked => clicked.opposite(),
        _ => clicked,
    }
}

/// Whether a node survives the block behind its facing (upstream
/// `canSurvive`): any block that is not air holds it — the item, fluid and
/// connection node classes all accept a non-solid machine face too. An
/// unreadable state reads as air.
#[must_use]
pub fn survives_behind(behind: Option<&str>) -> bool {
    behind.is_some_and(|id| !is_air(id))
}

/// Vanilla's `BlockState.isAir`: the three air blocks.
fn is_air(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// Whether an `update_shape` drops the node to air: upstream returns air
/// only when the changed neighbour is the block behind the facing
/// (`changed == facing.opposite()`) and that neighbour no longer satisfies
/// [`survives_behind`]; every other direction keeps the node's state.
#[must_use]
pub fn drops_on_update(facing: Facing, changed: Facing, neighbour_is_air: bool) -> bool {
    changed == facing.opposite() && neighbour_is_air
}

/// Whether an applied filter means the node carries one (upstream
/// `HAS_FILTER`: `!filter().isEmpty()`): any configured filter, including an
/// unconfigured attribute filter item (never empty upstream).
#[must_use]
pub fn carries_filter(applied: &AppliedFilter) -> bool {
    !applied.is_empty()
}

/// Upstream's write-on-change rule
/// (`LogisticsItemConnectorBlockEntity.updateBlockStateToMatchFilter`): the
/// new `has_filter` value only when the block state disagrees with the
/// filter, `None` when it already matches (each write is a block update).
#[must_use]
pub fn has_filter_update(current: bool, carries: bool) -> Option<bool> {
    (current != carries).then_some(carries)
}

/// The copper wire's maximum Manhattan range (`new WireItem(..., 32)`).
pub const WIRE_MAX_RANGE: i32 = 32;
/// The extractors' slow tick (`EXTRACTION_EVERY_N_TICKS`): one second.
pub const EXTRACTION_EVERY_N_TICKS: u64 = 20;
/// Fluid moved per extraction tick at most (`MAX_EXTRACTION_AMOUNT`).
pub const FLUID_MAX_EXTRACTION_MB: u32 = 1000 * 5;
/// Items moved per extraction tick at most (`MAX_EXTRACTION_AMOUNT`).
pub const ITEM_MAX_EXTRACTION: u32 = 64;
/// The leaf nodes' default frequency (`LeafNodeBehaviour.frequency = 0`);
/// only equal frequencies interact.
pub const DEFAULT_FREQUENCY: i32 = 0;

/// The Manhattan distance `WireItem.connectWire` allows (`distManhattan`).
#[must_use]
pub fn manhattan(a: Pos, b: Pos) -> i32 {
    (0..3).map(|axis| (a[axis] - b[axis]).abs()).sum()
}

/// Whether a wire may join `a` and `b`: never a block to itself, and never
/// past the wire item's range.
#[must_use]
pub fn can_wire(a: Pos, b: Pos) -> bool {
    a != b && manhattan(a, b) <= WIRE_MAX_RANGE
}

/// Whether an extraction slow tick is due at game tick `now` (upstream adds
/// a per-node random offset under 20; this port checks the bare game tick).
#[must_use]
pub fn extraction_due(now: u64) -> bool {
    now.is_multiple_of(EXTRACTION_EVERY_N_TICKS)
}

/// Toggle the wire `a`–`b` in `edges`: an existing wire is removed (upstream
/// disconnects and refunds one wire), a missing one is added. Returns the
/// new edge count.
pub fn toggle_wire(edges: &mut Vec<(Pos, Pos)>, a: Pos, b: Pos) -> usize {
    match edges
        .iter()
        .position(|&(from, to)| (from == a && to == b) || (from == b && to == a))
    {
        Some(index) => {
            edges.remove(index);
        }
        None => edges.push((a, b)),
    }
    edges.len()
}

/// The copper wires a removed node refunds: one per stored wire edge
/// (upstream `Wires.removeWiresFor(pos)` returns every `Wire` touching the
/// node, and this port stores each edge at both ends), saturating at
/// `u32::MAX` for a stack count.
#[must_use]
pub fn wire_refund(wires: &[Pos]) -> u32 {
    u32::try_from(wires.len()).unwrap_or(u32::MAX)
}

/// A surviving neighbour's wire list once `removed` is gone: every entry
/// equal to it is dropped (upstream's graph is keyed by position, so
/// removing a node removes the whole edge from both ends).
#[must_use]
pub fn wires_after_removal(neighbours: &[Pos], removed: Pos) -> Vec<Pos> {
    neighbours
        .iter()
        .copied()
        .filter(|held| *held != removed)
        .collect()
}

/// Every position reachable from `start` through `edges` (undirected),
/// `start` first, in breadth-first order.
#[must_use]
pub fn reachable_from(start: Pos, edges: &[(Pos, Pos)]) -> Vec<Pos> {
    let mut seen = vec![start];
    let mut frontier = 0;
    while frontier < seen.len() {
        let at = seen[frontier];
        frontier += 1;
        for &(from, to) in edges {
            let next = if from == at {
                Some(to)
            } else if to == at {
                Some(from)
            } else {
                None
            };
            if let Some(next) = next
                && !seen.contains(&next)
            {
                seen.push(next);
            }
        }
    }
    seen
}

/// The round-robin distributor's next target (`RoundRobinDistributor.tick`):
/// advance past the last-used index, wrapping; no targets, no pick.
#[must_use]
pub fn round_robin_next(current: Option<usize>, targets: usize) -> Option<usize> {
    if targets == 0 {
        return None;
    }
    Some(match current {
        None => 0,
        Some(index) => (index + 1) % targets,
    })
}

/// How much fluid one extraction tick moves: the whole derived amount —
/// the least of what the source holds, the per-tick cap and the room the
/// destination has for *this* fluid — and nothing at all when the pair is
/// disconnected, disabled, mismatched in frequency, the source is dry, or
/// the destination already holds a foreign fluid.
#[must_use]
pub fn fluid_extraction(
    source: Option<(&str, u32)>,
    dest_fluid: Option<&str>,
    dest_contents_mb: u32,
    dest_capacity_mb: u32,
    connected: bool,
    enabled: bool,
    same_frequency: bool,
) -> u32 {
    if !connected || !enabled || !same_frequency {
        return 0;
    }
    let Some((fluid, contents_mb)) = source else {
        return 0;
    };
    if dest_fluid.is_some_and(|held| held != fluid) {
        return 0;
    }
    contents_mb
        .min(FLUID_MAX_EXTRACTION_MB)
        .min(dest_capacity_mb.saturating_sub(dest_contents_mb))
}

/// Free room for `item` in a destination slot holding `dest` (an empty slot
/// takes the slot's whole capacity; a like stack tops up; a foreign stack
/// takes nothing).
#[must_use]
pub fn item_space(dest: Option<(&str, u32)>, item: &str, slot_capacity: u32) -> u32 {
    match dest {
        None => slot_capacity,
        Some((held, count)) if held == item => slot_capacity.saturating_sub(count),
        Some(_) => 0,
    }
}

/// How many items one extraction tick moves: the least of the first
/// matching source stack, the 64 cap and the destination's room for that
/// item — nothing when disconnected, disabled or frequency-mismatched.
#[must_use]
pub fn item_extraction(
    source: Option<(&str, u32)>,
    dest_space: u32,
    connected: bool,
    enabled: bool,
    same_frequency: bool,
) -> u32 {
    if !connected || !enabled || !same_frequency {
        return 0;
    }
    let Some((_, count)) = source else {
        return 0;
    };
    count.min(ITEM_MAX_EXTRACTION).min(dest_space)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Pos = [0, 0, 0];
    const B: Pos = [3, 0, 0];
    const C: Pos = [3, 0, 4];
    const D: Pos = [40, 0, 0];

    /// A wire joins distinct blocks within Manhattan 32, never a block to
    /// itself and never past the range.
    #[test]
    fn wires_join_within_manhattan_32() {
        assert!(can_wire(A, B));
        assert!(can_wire(A, [32, 0, 0]));
        assert!(can_wire(A, [16, 16, 0]));
        assert!(!can_wire(A, A), "self-connection is refused upstream");
        assert!(!can_wire(A, D));
        assert!(!can_wire(A, [33, 0, 0]));
        assert_eq!(WIRE_MAX_RANGE, 32);
    }

    /// Toggling adds a wire once and removes it on the second click, in
    /// either direction.
    #[test]
    fn toggling_a_wire_adds_then_removes_it() {
        let mut edges = Vec::new();
        assert_eq!(toggle_wire(&mut edges, A, B), 1);
        assert_eq!(reachable_from(A, &edges), vec![A, B]);
        assert_eq!(
            toggle_wire(&mut edges, B, A),
            1 - 1,
            "second click disconnects"
        );
        assert_eq!(reachable_from(A, &edges), vec![A]);
    }

    /// Reachability walks through connector nodes: A–B–C connects A to C,
    /// while a node with no wire reaches only itself.
    #[test]
    fn reachability_walks_through_connectors() {
        let edges = vec![(A, B), (B, C)];
        assert_eq!(reachable_from(A, &edges), vec![A, B, C]);
        assert_eq!(reachable_from(C, &edges), vec![C, B, A]);
        assert_eq!(reachable_from(D, &edges), vec![D]);
    }

    /// The distributor advances past the last target and wraps.
    #[test]
    fn round_robin_advances_and_wraps() {
        assert_eq!(round_robin_next(None, 0), None);
        assert_eq!(round_robin_next(None, 2), Some(0));
        assert_eq!(round_robin_next(Some(0), 2), Some(1));
        assert_eq!(round_robin_next(Some(1), 2), Some(0));
        assert_eq!(
            round_robin_next(Some(7), 3),
            Some(2),
            "stale index wraps modulo"
        );
    }

    /// A connected pair moves the whole derived amount: source contents,
    /// per-tick cap and destination room, whichever binds.
    #[test]
    fn connected_tanks_move_the_whole_derived_amount() {
        let sal = "theurgy:sal_ammoniac";
        // A bucket in the source, room to spare: the bucket moves whole.
        assert_eq!(
            fluid_extraction(Some((sal, 1000)), Some(sal), 0, 2000, true, true, true),
            1000
        );
        // The 5,000 mB cap binds a deep source.
        assert_eq!(
            fluid_extraction(Some((sal, 9000)), None, 0, 10_000, true, true, true),
            FLUID_MAX_EXTRACTION_MB
        );
        // The destination's remaining room binds.
        assert_eq!(
            fluid_extraction(Some((sal, 9000)), Some(sal), 1500, 2000, true, true, true),
            500
        );
    }

    /// Disconnected, disabled or frequency-mismatched nodes are inert, as
    /// are a dry source, a full destination and a foreign fluid.
    #[test]
    fn disconnected_disabled_and_foreign_never_move() {
        let sal = "theurgy:sal_ammoniac";
        assert_eq!(
            fluid_extraction(Some((sal, 1000)), None, 0, 2000, false, true, true),
            0
        );
        assert_eq!(
            fluid_extraction(Some((sal, 1000)), None, 0, 2000, true, false, true),
            0
        );
        assert_eq!(
            fluid_extraction(Some((sal, 1000)), None, 0, 2000, true, true, false),
            0
        );
        assert_eq!(fluid_extraction(None, None, 0, 2000, true, true, true), 0);
        assert_eq!(
            fluid_extraction(
                Some((sal, 1000)),
                Some("minecraft:lava"),
                10,
                2000,
                true,
                true,
                true
            ),
            0
        );
        assert_eq!(
            fluid_extraction(Some((sal, 1000)), Some(sal), 2000, 2000, true, true, true),
            0
        );
    }

    /// Item room: an empty slot takes its capacity, a like stack tops up,
    /// a foreign stack refuses.
    #[test]
    fn item_space_tops_up_only_like_stacks() {
        assert_eq!(item_space(None, "minecraft:stone", 64), 64);
        assert_eq!(
            item_space(Some(("minecraft:stone", 10)), "minecraft:stone", 64),
            54
        );
        assert_eq!(
            item_space(Some(("minecraft:dirt", 10)), "minecraft:stone", 64),
            0
        );
        assert_eq!(
            item_space(Some(("minecraft:stone", 64)), "minecraft:stone", 64),
            0
        );
    }

    /// Items move by the same derived amount, capped at one 64 stack, and
    /// only while connected, enabled and on one frequency.
    #[test]
    fn items_move_at_most_64_when_connected() {
        assert_eq!(
            item_extraction(Some(("minecraft:stone", 100)), 64, true, true, true),
            64
        );
        assert_eq!(
            item_extraction(Some(("minecraft:stone", 7)), 64, true, true, true),
            7
        );
        assert_eq!(
            item_extraction(Some(("minecraft:stone", 100)), 3, true, true, true),
            3
        );
        assert_eq!(
            item_extraction(Some(("minecraft:stone", 100)), 64, false, true, true),
            0
        );
        assert_eq!(
            item_extraction(Some(("minecraft:stone", 100)), 64, true, false, true),
            0
        );
        assert_eq!(
            item_extraction(Some(("minecraft:stone", 100)), 64, true, true, false),
            0
        );
        assert_eq!(item_extraction(None, 64, true, true, true), 0);
    }

    /// Wand mode cycling wraps through all four upstream modes in enum
    /// order (MercurialWandItemMode.Type), both directions.
    #[test]
    fn wand_mode_shift_wraps() {
        use crate::wand::WandMode;
        assert_eq!(WandMode::CycleDirection.shift(1), WandMode::SwitchEnabled);
        assert_eq!(WandMode::SwitchEnabled.shift(1), WandMode::SelectFrequency);
        assert_eq!(WandMode::SelectFrequency.shift(1), WandMode::SetFrequency);
        assert_eq!(WandMode::SetFrequency.shift(1), WandMode::CycleDirection);
        assert_eq!(WandMode::CycleDirection.shift(-1), WandMode::SetFrequency);
        assert_eq!(WandMode::CycleDirection.shift(0), WandMode::CycleDirection);
        assert_eq!(WandMode::CycleDirection.as_str(), "cycle_direction");
        assert_eq!(WandMode::SetFrequency.as_str(), "set_selected_frequency");
    }

    /// Selected frequency is unbounded upstream (changeFrequency adds
    /// the delta with no clamp): 0 - 1 = -1, and back.
    #[test]
    fn wand_selected_frequency_is_unbounded() {
        use crate::wand::WandState;
        let mut wand = WandState::default();
        assert_eq!(wand.selected_frequency, 0);
        wand.select_frequency(1);
        wand.select_frequency(1);
        assert_eq!(wand.selected_frequency, 2);
        wand.select_frequency(-1);
        wand.select_frequency(-1);
        wand.select_frequency(-1);
        assert_eq!(wand.selected_frequency, -1);
        assert_eq!(
            wand.summary(),
            "mode cycle_direction, selected_frequency -1"
        );
    }

    /// Leaf defaults upstream: frequency 0, enabled true, no direction
    /// override; toggles and setters mutate exactly their own field.
    #[test]
    fn leaf_config_defaults_and_mutations() {
        use crate::wand::LeafConfig;
        let mut config = LeafConfig::default();
        assert_eq!(config.frequency, 0);
        assert!(config.enabled);
        assert_eq!(config.direction_override, None);
        config.toggle_enabled();
        assert!(!config.enabled);
        config.toggle_enabled();
        assert!(config.enabled);
        config.set_frequency(7);
        assert_eq!(config.frequency, 7);
        assert!(config.enabled, "frequency setter leaves enabled alone");
    }

    /// The upstream direction tables verbatim (3D data values
    /// DOWN=0 UP=1 NORTH=2 SOUTH=3 WEST=4 EAST=5): next cycles
    /// UP->NORTH->WEST->SOUTH->EAST->DOWN->UP; previous is the jar's
    /// own (non-inverse) table. A cycle from no override starts at the
    /// node's facing (`getTargetContext`).
    #[test]
    fn wand_direction_tables() {
        use crate::wand::{
            DIR_EAST, DIR_NORTH, DIR_UP, DIR_WEST, cycle_override, direction_name, next_direction,
            previous_direction,
        };
        assert_eq!(direction_name(1), "up");
        assert_eq!(next_direction(1), 2);
        assert_eq!(next_direction(2), 4);
        assert_eq!(next_direction(3), 5);
        assert_eq!(next_direction(4), 3);
        assert_eq!(next_direction(5), 0);
        assert_eq!(next_direction(0), 1);
        assert_eq!(previous_direction(1), 0);
        assert_eq!(previous_direction(2), 1);
        assert_eq!(previous_direction(3), 0);
        assert_eq!(previous_direction(4), 2);
        assert_eq!(previous_direction(5), 3);
        assert_eq!(previous_direction(0), 2);
        assert_eq!(cycle_override(None, DIR_UP), DIR_NORTH);
        assert_eq!(cycle_override(None, DIR_NORTH), DIR_WEST);
        assert_eq!(
            cycle_override(Some(1), DIR_EAST),
            2,
            "a stored override ignores the facing"
        );
        assert_eq!(cycle_override(Some(0), DIR_EAST), 1);
    }

    /// Extraction slow ticks land every 20 game ticks.
    #[test]
    fn extraction_lands_every_twenty_ticks() {
        assert!(extraction_due(0));
        assert!(extraction_due(20));
        assert!(extraction_due(1000));
        assert!(!extraction_due(19));
        assert_eq!(EXTRACTION_EVERY_N_TICKS, 20);
        assert_eq!(FLUID_MAX_EXTRACTION_MB, 5000);
        assert_eq!(ITEM_MAX_EXTRACTION, 64);
        assert_eq!(DEFAULT_FREQUENCY, 0);
    }

    /// A node targets the block behind its facing, whatever the axis.
    #[test]
    fn a_node_targets_the_block_behind_its_facing() {
        assert_eq!(target_of([0, 0, 0], Facing::North), [0, 0, 1]);
        assert_eq!(target_of([0, 0, 0], Facing::South), [0, 0, -1]);
        assert_eq!(target_of([5, 6, 7], Facing::East), [4, 6, 7]);
        assert_eq!(target_of([5, 6, 7], Facing::West), [6, 6, 7]);
        assert_eq!(target_of([5, 6, 7], Facing::Up), [5, 5, 7]);
        assert_eq!(target_of([5, 6, 7], Facing::Down), [5, 7, 7]);
    }

    /// Facing names and data values are vanilla's, round-tripping, and the
    /// data values agree with the wand's `Direction` constants.
    #[test]
    fn facing_names_and_data_values_round_trip() {
        for facing in Facing::ALL {
            assert_eq!(Facing::from_name(facing.as_str()), Some(facing));
            assert_eq!(Facing::from_data(facing.data()), Some(facing));
        }
        assert_eq!(Facing::default(), Facing::Up, "upstream's default state");
        assert_eq!(Facing::from_name("sideways"), None);
        assert_eq!(Facing::from_data(6), None);
        use crate::wand::{DIR_DOWN, DIR_EAST, DIR_NORTH, DIR_SOUTH, DIR_UP, DIR_WEST};
        assert_eq!(
            [
                Facing::Down.data(),
                Facing::Up.data(),
                Facing::North.data(),
                Facing::South.data(),
                Facing::West.data(),
                Facing::East.data()
            ],
            [DIR_DOWN, DIR_UP, DIR_NORTH, DIR_SOUTH, DIR_WEST, DIR_EAST],
            "Direction.get3DDataValue order"
        );
    }

    /// The wand override replaces the direction a target is asked through,
    /// never the target itself; an unknown stored value falls back to facing.
    #[test]
    fn the_target_context_is_the_override_or_the_facing() {
        assert_eq!(target_context(Facing::North, None), Facing::North);
        assert_eq!(
            target_context(Facing::North, Some(Facing::Up.data())),
            Facing::Up
        );
        assert_eq!(target_context(Facing::North, Some(99)), Facing::North);
    }

    /// Upstream's placement rule, including the same-block flip.
    #[test]
    fn stacking_a_node_on_a_node_flips_the_facing() {
        assert_eq!(placement_facing(Facing::East, None), Facing::East);
        assert_eq!(
            placement_facing(Facing::East, Some((true, Facing::East))),
            Facing::West,
            "a node clicked on another's facing side points back at it"
        );
        assert_eq!(
            placement_facing(Facing::East, Some((true, Facing::North))),
            Facing::East
        );
        assert_eq!(
            placement_facing(Facing::East, Some((false, Facing::East))),
            Facing::East
        );
    }

    /// Upstream `canSurvive`: any block that is not air holds a node; the
    /// three air blocks and an unreadable state do not.
    #[test]
    fn a_node_survives_on_any_non_air_block() {
        assert!(survives_behind(Some("minecraft:stone")));
        assert!(survives_behind(Some("minecraft:chest")));
        assert!(
            survives_behind(Some("theurgy:logistics_connector_node")),
            "a node may stand against another node"
        );
        assert!(!survives_behind(Some("minecraft:air")));
        assert!(!survives_behind(Some("minecraft:cave_air")));
        assert!(!survives_behind(Some("minecraft:void_air")));
        assert!(
            !survives_behind(None),
            "an unreadable block state reads as air"
        );
    }

    /// A removed node refunds one copper wire per stored edge, and none
    /// for a node that was never wired.
    #[test]
    fn a_removed_node_refunds_one_wire_per_edge() {
        assert_eq!(wire_refund(&[]), 0);
        assert_eq!(wire_refund(&[B]), 1);
        assert_eq!(wire_refund(&[B, C, D]), 3);
    }

    /// A survivor's list loses exactly the removed node; every other entry
    /// stays, in order.
    #[test]
    fn a_survivor_forgets_only_the_removed_node() {
        assert_eq!(wires_after_removal(&[A, C, A], A), vec![C]);
        assert_eq!(wires_after_removal(&[B, C], A), vec![B, C]);
        assert_eq!(wires_after_removal(&[A], A), Vec::<Pos>::new());
        assert_eq!(wires_after_removal(&[], A), Vec::<Pos>::new());
    }

    /// Upstream `updateShape`: only the direction behind the facing can
    /// drop the node, and only once that neighbour is air; a non-air
    /// neighbour and every other direction keep the node as it is.
    #[test]
    fn update_shape_drops_only_when_the_target_is_air() {
        for facing in Facing::ALL {
            let behind = facing.opposite();
            assert!(drops_on_update(facing, behind, true));
            assert!(!drops_on_update(facing, behind, false));
            for other in Facing::ALL.into_iter().filter(|&dir| dir != behind) {
                assert!(
                    !drops_on_update(facing, other, true),
                    "{facing:?}: a neighbour on the {other:?} side never drops the node"
                );
            }
        }
        assert!(drops_on_update(Facing::East, Facing::West, true));
        assert!(!drops_on_update(Facing::East, Facing::East, true));
    }

    /// Any configured filter is carried; no filter or an empty list is not,
    /// and an attribute filter item counts even unconfigured.
    #[test]
    fn has_filter_follows_the_applied_filter() {
        use crate::filters::{AppliedFilter, AttributeMode, FilterEntry};
        assert!(!carries_filter(&AppliedFilter::None));
        assert!(
            !carries_filter(&AppliedFilter::List {
                entries: Vec::new(),
                deny: false,
                respect: false,
            }),
            "an empty list filter is not applied at all"
        );
        assert!(carries_filter(&AppliedFilter::List {
            entries: vec![FilterEntry {
                item: "minecraft:stone".into(),
                data: String::new(),
            }],
            deny: true,
            respect: false,
        }));
        assert!(
            carries_filter(&AppliedFilter::Attribute {
                tests: Vec::new(),
                mode: AttributeMode::AcceptOr,
            }),
            "an attribute filter item is never empty upstream"
        );
    }

    /// The state is written only when it disagrees with the filter:
    /// applying writes true, taking back writes false, a match writes nothing.
    #[test]
    fn has_filter_is_written_only_on_a_change() {
        assert_eq!(has_filter_update(false, false), None);
        assert_eq!(has_filter_update(true, true), None);
        assert_eq!(
            has_filter_update(false, true),
            Some(true),
            "apply writes true"
        );
        assert_eq!(
            has_filter_update(true, false),
            Some(false),
            "take writes false"
        );
    }
}
