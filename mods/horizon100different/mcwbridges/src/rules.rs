//! Pure domain rules for Macaw's Bridges (`mcwbridges`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "mcwbridges";

/// Furnace burn time (in ticks) for wooden bridge items, piers, and stairs.
pub const FUEL_BURN_TICKS: i32 = 300;

/// Redstone signal emitted by a powered rail bridge (with a redstone torch placed on it).
pub const RAIL_SIGNAL_STRENGTH: i32 = 10;

/// Light level emitted by `bridge_torch` and `bridge_lantern`.
pub const BRIDGE_LIGHT_LEVEL: u8 = 15;

/// Maximum upward scan distance when auto-stacking a bridge pier.
pub const MAX_PIER_STACK_STEPS: i32 = 384;

/// Maximum extension distance in vanilla placement rules (1 block forward).
pub const PLIERS_ITEM_ID: &str = "mcwbridges:pliers";
pub const SHEARS_ITEM_ID: &str = "minecraft:shears";
pub const REDSTONE_TORCH_ITEM_ID: &str = "minecraft:redstone_torch";

/// Return whether `id` is a valid lowercase namespaced identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Cardinal horizontal direction matching Minecraft's coordinate convention:
/// North = -Z, South = +Z, West = -X, East = +X.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    North,
    East,
    South,
    West,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    pub fn as_str(self) -> &'static str {
        match self {
            Dir::North => "north",
            Dir::East => "east",
            Dir::South => "south",
            Dir::West => "west",
        }
    }

    pub fn parse(s: &str) -> Option<Dir> {
        match s {
            "north" => Some(Dir::North),
            "east" => Some(Dir::East),
            "south" => Some(Dir::South),
            "west" => Some(Dir::West),
            _ => None,
        }
    }

    /// 90° clockwise rotation (`NORTH -> EAST -> SOUTH -> WEST -> NORTH`).
    pub fn clockwise(self) -> Dir {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
        }
    }

    /// 90° counter-clockwise rotation (`NORTH -> WEST -> SOUTH -> EAST -> NORTH`).
    pub fn counter_clockwise(self) -> Dir {
        match self {
            Dir::North => Dir::West,
            Dir::West => Dir::South,
            Dir::South => Dir::East,
            Dir::East => Dir::North,
        }
    }

    pub fn opposite(self) -> Dir {
        match self {
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::East => Dir::West,
            Dir::West => Dir::East,
        }
    }

    /// Unit block offset `[dx, dy, dz]`.
    pub fn offset(self) -> [i32; 3] {
        match self {
            Dir::North => [0, 0, -1],
            Dir::East => [1, 0, 0],
            Dir::South => [0, 0, 1],
            Dir::West => [-1, 0, 0],
        }
    }

    /// Convert Minecraft yaw (degrees; 0=South, 90=West, 180/-180=North, -90/270=East)
    /// into horizontal facing direction (`Entity.getDirection`).
    pub fn from_yaw(yaw: f32) -> Dir {
        let mut angle = yaw % 360.0;
        if angle < 0.0 {
            angle += 360.0;
        }
        // Standard MC rounding: floor((yaw / 90.0) + 0.5) & 3 => 0=S, 1=W, 2=N, 3=E
        let idx = ((angle / 90.0) + 0.5).floor() as i32 & 3;
        match idx {
            0 => Dir::South,
            1 => Dir::West,
            2 => Dir::North,
            _ => Dir::East,
        }
    }

    /// Collapse cardinal direction to rope-bridge `FACING_TD` (`north` or `east`).
    pub fn to_axis_td(self) -> Dir {
        match self {
            Dir::North | Dir::South => Dir::North,
            Dir::East | Dir::West => Dir::East,
        }
    }
}

/// Behavioral family of each registered Macaw's Bridges block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    Bridge,
    LogBridge,
    IronBridge,
    RopeBridge,
    BambooBridge,
    Stair,
    Rail,
    Pier,
    Light,
}

impl BlockKind {
    /// True for `Bridge_Block` and its subclasses (`Log_Bridge`, `Iron_Bridge`).
    pub fn is_bridge_family(self) -> bool {
        matches!(self, BlockKind::Bridge | BlockKind::LogBridge | BlockKind::IronBridge)
    }

    /// True for `Bridge_Block_Rope` and its subclass (`Bamboo_Bridge`).
    pub fn is_rope_family(self) -> bool {
        matches!(self, BlockKind::RopeBridge | BlockKind::BambooBridge)
    }

    /// Sound event played when auto-extending this bridge/stair/pier by right-click.
    pub fn extension_sound(self) -> &'static str {
        match self {
            BlockKind::LogBridge | BlockKind::RopeBridge | BlockKind::BambooBridge => {
                "minecraft:block.wood.place"
            }
            BlockKind::IronBridge => "minecraft:block.metal.place",
            _ => "minecraft:block.stone.place",
        }
    }
}

/// Return true if `item_id` can toggle/cycle bridge connection states (pliers or shears).
pub fn is_pliers_or_shears(item_id: &str) -> bool {
    item_id == PLIERS_ITEM_ID || item_id == SHEARS_ITEM_ID
}

// ---------------------------------------------------------------------------
// Bridge_Block (11 connection states)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BridgeConnection {
    Base,
    MiddleNs,
    MiddleEw,
    CornerNe,
    CornerNw,
    CornerSe,
    CornerSw,
    SideN,
    SideE,
    SideS,
    SideW,
}

impl BridgeConnection {
    pub const ALL: [BridgeConnection; 11] = [
        BridgeConnection::Base,
        BridgeConnection::MiddleNs,
        BridgeConnection::MiddleEw,
        BridgeConnection::CornerNe,
        BridgeConnection::CornerNw,
        BridgeConnection::CornerSe,
        BridgeConnection::CornerSw,
        BridgeConnection::SideN,
        BridgeConnection::SideE,
        BridgeConnection::SideS,
        BridgeConnection::SideW,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            BridgeConnection::Base => "base",
            BridgeConnection::MiddleNs => "middle_ns",
            BridgeConnection::MiddleEw => "middle_ew",
            BridgeConnection::CornerNe => "corner_ne",
            BridgeConnection::CornerNw => "corner_nw",
            BridgeConnection::CornerSe => "corner_se",
            BridgeConnection::CornerSw => "corner_sw",
            BridgeConnection::SideN => "side_n",
            BridgeConnection::SideE => "side_e",
            BridgeConnection::SideS => "side_s",
            BridgeConnection::SideW => "side_w",
        }
    }

    pub fn parse(s: &str) -> Option<BridgeConnection> {
        BridgeConnection::ALL.into_iter().find(|c| c.as_str() == s)
    }

    /// Exact match of `Bridge_Block.getConnectionStatus(north, east, south, west)`.
    pub fn from_neighbors(north: bool, east: bool, south: bool, west: bool) -> BridgeConnection {
        match (north, east, south, west) {
            (false, false, false, false) => BridgeConnection::MiddleNs,
            (true, false, true, false) => BridgeConnection::MiddleEw,
            (false, true, false, true) => BridgeConnection::MiddleNs,
            (false, false, true, false) => BridgeConnection::MiddleEw,
            (true, false, false, false) => BridgeConnection::MiddleEw,
            (false, false, false, true) => BridgeConnection::MiddleNs,
            (false, true, false, false) => BridgeConnection::MiddleNs,
            (false, false, true, true) => BridgeConnection::CornerSw,
            (false, true, true, false) => BridgeConnection::CornerSe,
            (true, false, false, true) => BridgeConnection::CornerNw,
            (true, true, false, false) => BridgeConnection::CornerNe,
            (false, true, true, true) => BridgeConnection::SideN,
            (true, false, true, true) => BridgeConnection::SideE,
            (true, true, false, true) => BridgeConnection::SideS,
            (true, true, true, false) => BridgeConnection::SideW,
            (true, true, true, true) => BridgeConnection::Base,
        }
    }

    /// Advance to the next enum variant (`BlockState.cycle(CONNECTION)`).
    pub fn cycle(self) -> BridgeConnection {
        let idx = BridgeConnection::ALL
            .iter()
            .position(|c| *c == self)
            .unwrap_or(0);
        BridgeConnection::ALL[(idx + 1) % BridgeConnection::ALL.len()]
    }
}

// ---------------------------------------------------------------------------
// Bridge_Block_Rope / Bamboo_Bridge (24 connection states)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RopeConnection {
    Base,
    MiddleNs,
    MiddleEw,
    MiddleEndN,
    MiddleEndE,
    MiddleEndS,
    MiddleEndW,
    CornerNe,
    CornerNw,
    CornerSe,
    CornerSw,
    SideN,
    SideE,
    SideS,
    SideW,
    EndNLeft,
    EndNRight,
    EndELeft,
    EndERight,
    EndSLeft,
    EndSRight,
    EndWLeft,
    EndWRight,
    BaseToggled,
}

impl RopeConnection {
    pub const ALL: [RopeConnection; 24] = [
        RopeConnection::Base,
        RopeConnection::MiddleNs,
        RopeConnection::MiddleEw,
        RopeConnection::MiddleEndN,
        RopeConnection::MiddleEndE,
        RopeConnection::MiddleEndS,
        RopeConnection::MiddleEndW,
        RopeConnection::CornerNe,
        RopeConnection::CornerNw,
        RopeConnection::CornerSe,
        RopeConnection::CornerSw,
        RopeConnection::SideN,
        RopeConnection::SideE,
        RopeConnection::SideS,
        RopeConnection::SideW,
        RopeConnection::EndNLeft,
        RopeConnection::EndNRight,
        RopeConnection::EndELeft,
        RopeConnection::EndERight,
        RopeConnection::EndSLeft,
        RopeConnection::EndSRight,
        RopeConnection::EndWLeft,
        RopeConnection::EndWRight,
        RopeConnection::BaseToggled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RopeConnection::Base => "base",
            RopeConnection::MiddleNs => "middle_ns",
            RopeConnection::MiddleEw => "middle_ew",
            RopeConnection::MiddleEndN => "middle_end_n",
            RopeConnection::MiddleEndE => "middle_end_e",
            RopeConnection::MiddleEndS => "middle_end_s",
            RopeConnection::MiddleEndW => "middle_end_w",
            RopeConnection::CornerNe => "corner_ne",
            RopeConnection::CornerNw => "corner_nw",
            RopeConnection::CornerSe => "corner_se",
            RopeConnection::CornerSw => "corner_sw",
            RopeConnection::SideN => "side_n",
            RopeConnection::SideE => "side_e",
            RopeConnection::SideS => "side_s",
            RopeConnection::SideW => "side_w",
            RopeConnection::EndNLeft => "end_n_left",
            RopeConnection::EndNRight => "end_n_right",
            RopeConnection::EndELeft => "end_e_left",
            RopeConnection::EndERight => "end_e_right",
            RopeConnection::EndSLeft => "end_s_left",
            RopeConnection::EndSRight => "end_s_right",
            RopeConnection::EndWLeft => "end_w_left",
            RopeConnection::EndWRight => "end_w_right",
            RopeConnection::BaseToggled => "base_toggled",
        }
    }

    pub fn parse(s: &str) -> Option<RopeConnection> {
        RopeConnection::ALL.into_iter().find(|c| c.as_str() == s)
    }

    /// Exact match of `Bridge_Block_Rope.getConnectionStatus(north, east, south, west)`.
    pub fn from_neighbors(north: bool, east: bool, south: bool, west: bool) -> RopeConnection {
        match (north, east, south, west) {
            (false, false, false, false) => RopeConnection::MiddleNs,
            (true, false, true, false) => RopeConnection::MiddleEw,
            (false, true, false, true) => RopeConnection::MiddleNs,
            (false, false, true, false) => RopeConnection::MiddleEndS,
            (true, false, false, false) => RopeConnection::MiddleEndN,
            (false, false, false, true) => RopeConnection::MiddleEndW,
            (false, true, false, false) => RopeConnection::MiddleEndE,
            (false, false, true, true) => RopeConnection::CornerSw,
            (false, true, true, false) => RopeConnection::CornerSe,
            (true, false, false, true) => RopeConnection::CornerNw,
            (true, true, false, false) => RopeConnection::CornerNe,
            (false, true, true, true) => RopeConnection::SideN,
            (true, false, true, true) => RopeConnection::SideE,
            (true, true, false, true) => RopeConnection::SideS,
            (true, true, true, false) => RopeConnection::SideW,
            (true, true, true, true) => RopeConnection::Base,
        }
    }

    /// Exact match of `Bridge_Block_Rope.useItemOn` pliers/shears tableswitch.
    pub fn pliers_toggle(self) -> RopeConnection {
        match self {
            RopeConnection::Base => RopeConnection::BaseToggled,
            RopeConnection::MiddleNs => RopeConnection::CornerSw,
            RopeConnection::MiddleEw => RopeConnection::MiddleNs,
            RopeConnection::MiddleEndN
            | RopeConnection::MiddleEndE
            | RopeConnection::MiddleEndS
            | RopeConnection::MiddleEndW => RopeConnection::Base,
            RopeConnection::CornerNe => RopeConnection::EndELeft,
            RopeConnection::CornerNw => RopeConnection::EndSLeft,
            RopeConnection::CornerSe => RopeConnection::EndWLeft,
            RopeConnection::CornerSw => RopeConnection::EndNLeft,
            RopeConnection::SideN
            | RopeConnection::SideE
            | RopeConnection::SideS
            | RopeConnection::SideW => RopeConnection::BaseToggled,
            RopeConnection::EndNLeft => RopeConnection::EndSRight,
            RopeConnection::EndNRight => RopeConnection::CornerNe,
            RopeConnection::EndELeft => RopeConnection::EndWRight,
            RopeConnection::EndERight => RopeConnection::BaseToggled,
            RopeConnection::EndSLeft => RopeConnection::EndNRight,
            RopeConnection::EndSRight => RopeConnection::CornerNw,
            RopeConnection::EndWLeft => RopeConnection::EndERight,
            RopeConnection::EndWRight => RopeConnection::CornerSe,
            RopeConnection::BaseToggled => RopeConnection::MiddleEw,
        }
    }

    /// True for states that `Bridge_Block_Rope.updateShape` preserves without recalculating.
    pub fn is_locked(self) -> bool {
        matches!(
            self,
            RopeConnection::BaseToggled
                | RopeConnection::EndNLeft
                | RopeConnection::EndNRight
                | RopeConnection::EndELeft
                | RopeConnection::EndERight
                | RopeConnection::EndSLeft
                | RopeConnection::EndSRight
                | RopeConnection::EndWLeft
                | RopeConnection::EndWRight
        )
    }
}

// ---------------------------------------------------------------------------
// Bridge_Stairs (4 connection states x 4 facings)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StairConnection {
    Base,
    Double,
    Left,
    Right,
}

impl StairConnection {
    pub fn as_str(self) -> &'static str {
        match self {
            StairConnection::Base => "base",
            StairConnection::Double => "double",
            StairConnection::Left => "left",
            StairConnection::Right => "right",
        }
    }

    pub fn parse(s: &str) -> Option<StairConnection> {
        match s {
            "base" => Some(StairConnection::Base),
            "double" => Some(StairConnection::Double),
            "left" => Some(StairConnection::Left),
            "right" => Some(StairConnection::Right),
            _ => None,
        }
    }

    /// Exact match of `Bridge_Stairs.getConnectionStatus(facing, north, east, south, west)`.
    pub fn from_neighbors(
        facing: Dir,
        north: bool,
        east: bool,
        south: bool,
        west: bool,
    ) -> StairConnection {
        let ns = north && south;
        let ew = east && west;
        match facing {
            Dir::North => {
                if ns {
                    StairConnection::Double
                } else if south {
                    StairConnection::Right
                } else if north {
                    StairConnection::Left
                } else {
                    StairConnection::Base
                }
            }
            Dir::South => {
                if ns {
                    StairConnection::Double
                } else if north {
                    StairConnection::Right
                } else if south {
                    StairConnection::Left
                } else {
                    StairConnection::Base
                }
            }
            Dir::East => {
                if ew {
                    StairConnection::Double
                } else if west {
                    StairConnection::Right
                } else if east {
                    StairConnection::Left
                } else {
                    StairConnection::Base
                }
            }
            Dir::West => {
                if ew {
                    StairConnection::Double
                } else if east {
                    StairConnection::Right
                } else if west {
                    StairConnection::Left
                } else {
                    StairConnection::Base
                }
            }
        }
    }
}

/// Facing assigned to a newly placed `Bridge_Stairs` or `Rail_Bridge`:
/// `player_dir.clockwise()`.
pub fn clockwise_placement_facing(player_dir: Dir) -> Dir {
    player_dir.clockwise()
}

/// Position of a forward bridge auto-extension (`pos + player_dir`).
pub fn bridge_extension_pos(pos: [i32; 3], player_dir: Dir) -> [i32; 3] {
    let [dx, dy, dz] = player_dir.offset();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// Position of a diagonal upward bridge-stair auto-extension (`pos + player_dir + UP`).
pub fn stair_extension_pos(pos: [i32; 3], player_dir: Dir) -> [i32; 3] {
    let [dx, dy, dz] = player_dir.offset();
    [pos[0] + dx, pos[1] + dy + 1, pos[2] + dz]
}

// ---------------------------------------------------------------------------
// Rail_Bridge
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailAction {
    PowerOn,
    PowerOffDropTorch,
    Pass,
}

/// Exact match of `Rail_Bridge.getSignal`.
pub fn rail_signal(powered: bool) -> i32 {
    if powered { RAIL_SIGNAL_STRENGTH } else { 0 }
}

/// Exact match of `Rail_Bridge.useItemOn`.
pub fn rail_interact(powered: bool, item_id: Option<&str>) -> RailAction {
    match (powered, item_id) {
        (true, None) | (true, Some("minecraft:air")) => RailAction::PowerOffDropTorch,
        (false, Some(REDSTONE_TORCH_ITEM_ID)) => RailAction::PowerOn,
        _ => RailAction::Pass,
    }
}

// ---------------------------------------------------------------------------
// Bridge_Support (Piers)
// ---------------------------------------------------------------------------

/// Find the Y coordinate of the first block above contiguous matching piers starting at `start_y`.
/// Returns `None` if `max_y` is exceeded or scan cap is reached.
pub fn next_pier_y<F>(start_y: i32, max_y: i32, mut is_same_pier_at_y: F) -> Option<i32>
where
    F: FnMut(i32) -> bool,
{
    let mut y = start_y;
    for _ in 0..MAX_PIER_STACK_STEPS {
        let next = y + 1;
        if next >= max_y {
            return None;
        }
        if is_same_pier_at_y(next) {
            y = next;
        } else {
            return Some(next);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Bridge_Torch / Bridge_Lantern placement rules
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightState {
    Bridge,
    Stair,
}

impl LightState {
    pub fn as_str(self) -> &'static str {
        match self {
            LightState::Bridge => "bridge",
            LightState::Stair => "stair",
        }
    }
}

/// Exact match of `Bridge_Torch$LightState.byState`.
pub fn light_state_for_support(kind: BlockKind) -> LightState {
    if kind == BlockKind::Stair {
        LightState::Stair
    } else {
        LightState::Bridge
    }
}

/// Exact match of `Bridge_Torch.handleBridgeBlockPlacement`.
/// Returns `None` to refuse placement on `Base` (no railing).
pub fn light_facing_for_bridge(conn: BridgeConnection) -> Option<Dir> {
    match conn {
        BridgeConnection::Base => None,
        BridgeConnection::SideE => Some(Dir::South),
        BridgeConnection::SideN => Some(Dir::East),
        BridgeConnection::SideS => Some(Dir::West),
        BridgeConnection::SideW => Some(Dir::North),
        BridgeConnection::MiddleEw => Some(Dir::North),
        BridgeConnection::MiddleNs => Some(Dir::East),
        BridgeConnection::CornerNe => Some(Dir::North),
        BridgeConnection::CornerNw => Some(Dir::West),
        BridgeConnection::CornerSe => Some(Dir::North),
        BridgeConnection::CornerSw => Some(Dir::East),
    }
}

/// Exact match of `Bridge_Torch.handleBridgeBlockRopePlacement`.
/// Returns `None` to refuse placement on `Base` or `BaseToggled`.
pub fn light_facing_for_rope(conn: RopeConnection) -> Option<Dir> {
    match conn {
        RopeConnection::Base | RopeConnection::BaseToggled => None,
        RopeConnection::SideE => Some(Dir::South),
        RopeConnection::SideN => Some(Dir::East),
        RopeConnection::SideS => Some(Dir::West),
        RopeConnection::SideW => Some(Dir::North),
        RopeConnection::MiddleEw => Some(Dir::North),
        RopeConnection::MiddleNs => Some(Dir::East),
        RopeConnection::CornerNe => Some(Dir::North),
        RopeConnection::CornerNw => Some(Dir::West),
        RopeConnection::CornerSe => Some(Dir::North),
        RopeConnection::CornerSw => Some(Dir::East),
        RopeConnection::MiddleEndN => Some(Dir::North),
        RopeConnection::MiddleEndE => Some(Dir::East),
        RopeConnection::MiddleEndS => Some(Dir::North),
        RopeConnection::MiddleEndW => Some(Dir::East),
        RopeConnection::EndELeft | RopeConnection::EndERight => Some(Dir::North),
        RopeConnection::EndNLeft | RopeConnection::EndNRight => Some(Dir::South),
        RopeConnection::EndSLeft => Some(Dir::West),
        RopeConnection::EndSRight => Some(Dir::East),
        RopeConnection::EndWLeft => Some(Dir::East),
        RopeConnection::EndWRight => Some(Dir::West),
    }
}

/// Exact match of `Bridge_Torch.handleBridgeStairsPlacement`.
/// Returns `None` to refuse placement on `Double` stairs (no open rail side).
pub fn light_facing_for_stair(conn: StairConnection, stair_facing: Dir) -> Option<Dir> {
    match conn {
        StairConnection::Double => None,
        StairConnection::Left => Some(stair_facing.counter_clockwise()),
        StairConnection::Right | StairConnection::Base => Some(stair_facing.clockwise()),
    }
}

/// Result of updating a bridge light (`bridge_torch` / `bridge_lantern`) when the block below changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightUpdateAction {
    /// Support block below became air — break the light (with drops).
    Break,
    /// Keep light and set its `lightstate` property.
    SetLightState(LightState),
}

/// Compute how a `Bridge_Torch` / `Bridge_Lantern` reacts to a downward shape update.
pub fn light_update_down(below_is_air: bool, below_kind: Option<BlockKind>) -> LightUpdateAction {
    if below_is_air {
        return LightUpdateAction::Break;
    }
    let state = below_kind
        .map(light_state_for_support)
        .unwrap_or(LightState::Bridge);
    LightUpdateAction::SetLightState(state)
}

/// Return true if a horizontal neighbor update should recalculate a `Bridge_Block`'s connection.
/// Matches upstream `Bridge_Block.updateShape`: only horizontal updates from another `Bridge_Block`
/// family block recalculate, preserving pliers-customized shapes next to unrelated blocks.
pub fn bridge_should_update(is_horizontal: bool, neighbor_kind: Option<BlockKind>) -> bool {
    is_horizontal && neighbor_kind.is_some_and(BlockKind::is_bridge_family)
}

/// Return true if placing `kind` directly on top of `below_kind` is refused by upstream rules.
/// `Bridge_Block`, `Bridge_Block_Rope`, and `Bridge_Stairs` refuse stacking directly on their own family.
pub fn placement_blocked_by_below(kind: BlockKind, below_kind: Option<BlockKind>) -> bool {
    let Some(below) = below_kind else {
        return false;
    };
    if kind.is_bridge_family() {
        below.is_bridge_family()
    } else if kind.is_rope_family() {
        below.is_rope_family()
    } else if kind == BlockKind::Stair {
        below == BlockKind::Stair
    } else {
        false
    }
}

/// Helper: format a status summary for `/mcwbridges status`.
pub fn status_summary(block_count: usize, fuel_count: usize) -> String {
    format!(
        "Macaw's Bridges (Horizon port): {} blocks, 1 tool (pliers), {} fuel items, clean-room assets.",
        block_count, fuel_count
    )
}
