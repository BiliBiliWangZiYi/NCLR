//! Mercurial wand pure rules (`content/item/mercurialwand/*`): the wand
//! cycles four modes on its stack (cycle direction, switch logistics
//! enabled, select frequency, set selected frequency), carries a
//! selected frequency a leaf node's frequency is set from, and acts on
//! clicked leaf nodes by toggling their enabled flag, setting their
//! frequency (the sub-network channel, `LeafNodeBehaviour.frequency`),
//! or cycling their direction override. Wire joins are the copper
//! wire's job upstream, not the wand's.

/// The wand item (`ItemRegistry.MERCURIAL_WAND`).
pub const MERCURIAL_WAND: &str = "theurgy:mercurial_wand";

/// Direction 3D data values (`Direction.get3DDataValue`): stored on the
/// leaf as `directionOverride` upstream.
pub const DIR_DOWN: i32 = 0;
/// `Direction.UP` data value.
pub const DIR_UP: i32 = 1;
/// `Direction.NORTH` data value.
pub const DIR_NORTH: i32 = 2;
/// `Direction.SOUTH` data value.
pub const DIR_SOUTH: i32 = 3;
/// `Direction.WEST` data value.
pub const DIR_WEST: i32 = 4;
/// `Direction.EAST` data value.
pub const DIR_EAST: i32 = 5;

/// The readout name for a direction data value (`Direction.getName`).
#[must_use]
pub fn direction_name(value: i32) -> &'static str {
    match value {
        DIR_DOWN => "down",
        DIR_UP => "up",
        DIR_NORTH => "north",
        DIR_SOUTH => "south",
        DIR_WEST => "west",
        DIR_EAST => "east",
        _ => "?",
    }
}

/// Upstream's `nextDirection` table verbatim
/// (`CycleSelectedDirectionMode.nextDirection`).
#[must_use]
pub fn next_direction(current: i32) -> i32 {
    match current {
        DIR_UP => DIR_NORTH,
        DIR_NORTH => DIR_WEST,
        DIR_SOUTH => DIR_EAST,
        DIR_WEST => DIR_SOUTH,
        DIR_EAST => DIR_DOWN,
        // DOWN wraps to UP, and an unknown value takes the same default.
        _ => DIR_UP,
    }
}

/// Upstream's `previousDirection` table verbatim (not the inverse of
/// next: NORTH->UP, SOUTH->DOWN, DOWN->NORTH upstream).
#[must_use]
pub fn previous_direction(current: i32) -> i32 {
    match current {
        DIR_UP => DIR_DOWN,
        DIR_NORTH => DIR_UP,
        DIR_SOUTH => DIR_DOWN,
        DIR_WEST => DIR_NORTH,
        DIR_EAST => DIR_SOUTH,
        // DOWN goes to NORTH, and an unknown value takes the same default.
        _ => DIR_NORTH,
    }
}

/// The stored override after one cycle click: upstream cycles
/// `targetDirection()` (the override when set, else the node's facing)
/// through its next table.
#[must_use]
pub fn cycle_override(current: Option<i32>, facing: i32) -> i32 {
    next_direction(current.unwrap_or(facing))
}

/// The wand's four modes in upstream enum order
/// (`MercurialWandItemMode.Type`); every type is enabled upstream, so
/// shift walks the plain cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WandMode {
    /// Cycle the clicked leaf's target direction.
    #[default]
    CycleDirection,
    /// Toggle the clicked leaf's enabled flag.
    SwitchEnabled,
    /// Select the frequency to apply (use +1, left-click -1 upstream).
    SelectFrequency,
    /// Apply the selected frequency to the clicked leaf.
    SetFrequency,
}

impl WandMode {
    /// The serialized name (`Type.getSerializedName`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CycleDirection => "cycle_direction",
            Self::SwitchEnabled => "switch_logistics_enabled",
            Self::SelectFrequency => "select_frequency",
            Self::SetFrequency => "set_selected_frequency",
        }
    }

    /// The stored int (enum ordinal upstream).
    #[must_use]
    pub fn to_int(self) -> i32 {
        match self {
            Self::CycleDirection => 0,
            Self::SwitchEnabled => 1,
            Self::SelectFrequency => 2,
            Self::SetFrequency => 3,
        }
    }

    /// The mode for a stored int; anything else is the first mode.
    #[must_use]
    pub fn from_int(value: i32) -> Self {
        match value {
            1 => Self::SwitchEnabled,
            2 => Self::SelectFrequency,
            3 => Self::SetFrequency,
            _ => Self::CycleDirection,
        }
    }

    /// One step (`Type.shift`): positive forward, negative back, zero
    /// stays, wrapping through the four enabled types.
    #[must_use]
    pub fn shift(self, shift: i32) -> Self {
        if shift > 0 {
            self.next()
        } else if shift < 0 {
            self.previous()
        } else {
            self
        }
    }

    /// The next mode, wrapping.
    #[must_use]
    pub fn next(self) -> Self {
        Self::from_int((self.to_int() + 1) % 4)
    }

    /// The previous mode, wrapping.
    #[must_use]
    pub fn previous(self) -> Self {
        Self::from_int((self.to_int() + 3) % 4)
    }
}

/// The wand stack's carried state: current mode + selected frequency
/// (`MERCURIAL_WAND_ITEM_MODE` + `SELECTED_FREQUENCY` components).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WandState {
    /// The active wand mode.
    pub mode: WandMode,
    /// The frequency a set-frequency click applies (unbounded upstream).
    pub selected_frequency: i32,
}

impl WandState {
    /// Cycle the mode one step (`changeMode` with scroll shift).
    pub fn cycle_mode(&mut self, shift: i32) {
        self.mode = self.mode.shift(shift);
    }

    /// Adjust the selected frequency (`changeFrequency`: plain addition,
    /// no clamp upstream).
    pub fn select_frequency(&mut self, delta: i32) {
        self.selected_frequency = self.selected_frequency.saturating_add(delta);
    }

    /// The `/theurgy wand` readout words (the harness parses them).
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "mode {}, selected_frequency {}",
            self.mode.as_str(),
            self.selected_frequency
        )
    }
}

/// One logistics leaf's wand-configurable state (`LeafNodeBehaviour`
/// frequency/enabled + the extractor/inserter direction override).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeafConfig {
    /// The sub-network channel; only equal frequencies interact
    /// (default 0 upstream).
    pub frequency: i32,
    /// Whether the leaf extracts/inserts (default true upstream).
    pub enabled: bool,
    /// The capability-context direction override; none = the node's own
    /// facing (`getTargetContext`).
    pub direction_override: Option<i32>,
}

impl Default for LeafConfig {
    fn default() -> Self {
        Self {
            frequency: 0,
            enabled: true,
            direction_override: None,
        }
    }
}

impl LeafConfig {
    /// Toggle the enabled flag (`EnabledSetter.enabled(!enabled())`).
    pub fn toggle_enabled(&mut self) {
        self.enabled = !self.enabled;
    }

    /// Set the sub-network frequency (`FrequencySetter.frequency(n)`).
    pub fn set_frequency(&mut self, frequency: i32) {
        self.frequency = frequency;
    }

    /// Cycle the direction override one click forward, starting from the
    /// node's own facing when no override is stored yet.
    pub fn cycle_direction(&mut self, facing: i32) {
        self.direction_override = Some(cycle_override(self.direction_override, facing));
    }

    /// Whether another leaf may transfer with this one: both enabled
    /// and on the same frequency (`LeafNodeBehaviour.frequency` is part
    /// of the network lookup key; a disabled inserter is refused by
    /// the extractor's tick upstream).
    #[must_use]
    pub fn interacts_with(self, other: Self) -> bool {
        self.enabled && other.enabled && self.frequency == other.frequency
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mode names and ordinals are the upstream serialized forms.
    #[test]
    fn mode_names_and_ordinals() {
        assert_eq!(WandMode::SwitchEnabled.as_str(), "switch_logistics_enabled");
        assert_eq!(WandMode::SelectFrequency.as_str(), "select_frequency");
        assert_eq!(WandMode::from_int(3), WandMode::SetFrequency);
        assert_eq!(WandMode::from_int(99), WandMode::CycleDirection);
        assert_eq!(WandState::default().mode, WandMode::CycleDirection);
    }

    /// A leaf interacts only with an enabled same-frequency peer.
    #[test]
    fn leaf_interaction_needs_enabled_same_frequency() {
        let base = LeafConfig::default();
        assert!(base.interacts_with(LeafConfig::default()));
        assert!(!base.interacts_with(LeafConfig {
            frequency: 1,
            ..LeafConfig::default()
        }));
        let mut disabled = LeafConfig::default();
        disabled.toggle_enabled();
        assert!(!disabled.interacts_with(base));
        assert!(!base.interacts_with(disabled));
    }

    /// Direction cycle from no override starts at the node's facing and
    /// then follows the upstream next table around the full loop.
    #[test]
    fn direction_cycle_from_none_walks_the_table() {
        let mut config = LeafConfig::default();
        // A node facing up (the default) cycles UP -> NORTH -> WEST -> ...
        for want in [
            DIR_NORTH, DIR_WEST, DIR_SOUTH, DIR_EAST, DIR_DOWN, DIR_UP, DIR_NORTH,
        ] {
            config.cycle_direction(DIR_UP);
            assert_eq!(config.direction_override, Some(want));
        }
        assert_eq!(direction_name(DIR_NORTH), "north");
        assert_eq!(direction_name(DIR_DOWN), "down");
    }
}
