//! Pure domain rules for AE2WTLib and AE2WTLib API (zero Horizon types).
//!
//! Covers every item id, config default, `MagnetMode` bitmask/cycle, `IncludeExclude`
//! pickup/insert filters, `TerminalType`/`TerminalSet` universal terminal composition &
//! cycling, `LinkStatus` quantum bridge validation & power drain/recharge (`22.5 AE/t`),
//! `AngleHelper` radial wheel math, magnet range geometry, restock/stow transfer math,
//! WUT `combine`/`upgrade` recipe rules, and deterministic `TerminalState` serialization.

use std::fmt::Write as _;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "ae2wtlib";
/// Optional upstream companion mod ID used for recipe/advancement gating.
pub const AE2_MOD_ID: &str = "ae2";

// --- Registered AE2WTLib items ---
pub const ITEM_MAGNET_CARD: &str = "ae2wtlib:magnet_card";
pub const ITEM_QUANTUM_BRIDGE_CARD: &str = "ae2wtlib:quantum_bridge_card";
pub const ITEM_PATTERN_ENCODING_TERMINAL: &str = "ae2wtlib:wireless_pattern_encoding_terminal";
pub const ITEM_PATTERN_ACCESS_TERMINAL: &str = "ae2wtlib:wireless_pattern_access_terminal";
pub const ITEM_UNIVERSAL_TERMINAL: &str = "ae2wtlib:wireless_universal_terminal";

/// Upstream AE2 wireless crafting terminal referenced by WUT recipes and Curios tags.
pub const AE2_WIRELESS_CRAFTING_TERMINAL: &str = "ae2:wireless_crafting_terminal";

/// All 5 items declared directly by `ae2wtlib`.
pub const ALL_ITEMS: [&str; 5] = [
    ITEM_MAGNET_CARD,
    ITEM_QUANTUM_BRIDGE_CARD,
    ITEM_PATTERN_ENCODING_TERMINAL,
    ITEM_PATTERN_ACCESS_TERMINAL,
    ITEM_UNIVERSAL_TERMINAL,
];

/// Terminal items declared directly by `ae2wtlib`.
pub const TERMINAL_ITEMS: [&str; 3] = [
    ITEM_PATTERN_ENCODING_TERMINAL,
    ITEM_PATTERN_ACCESS_TERMINAL,
    ITEM_UNIVERSAL_TERMINAL,
];

/// Upgrade card items declared directly by `ae2wtlib`.
pub const CARD_ITEMS: [&str; 2] = [ITEM_MAGNET_CARD, ITEM_QUANTUM_BRIDGE_CARD];

// --- Custom component & recipe serializer IDs ---
pub const COMPONENT_TERMINAL_STATE: &str = "ae2wtlib:terminal_state";
pub const RECIPE_TYPE_COMBINE: &str = "ae2wtlib:combine";
pub const RECIPE_TYPE_UPGRADE: &str = "ae2wtlib:upgrade";

// --- Exact constants recovered from ae2wtlib-19.5.1.jar ---
/// Default `magnet_card_range` from `AE2wtlibConfig.class`.
pub const DEFAULT_MAGNET_CARD_RANGE: f64 = 16.0;
/// Maximum configurable magnet card range (safety clamp).
pub const MAX_MAGNET_CARD_RANGE: f64 = 128.0;
/// Default `always_show_terminal_selector` from `AE2wtlibClientConfig.class`.
pub const DEFAULT_ALWAYS_SHOW_TERMINAL_SELECTOR: bool = false;
/// Idle AE/t power drain while quantum-linked (`WTMenuHost.getPowerDrainPerTick`).
pub const QUANTUM_POWER_DRAIN_PER_TICK: f64 = 22.5;
/// Idle AE/t power drain for a normal wireless access point link (baseline AE2 rate).
pub const BASE_POWER_DRAIN_PER_TICK: f64 = 0.5;
/// Default internal terminal energy buffer matching AE2 `WirelessTerminalItem`.
pub const DEFAULT_TERMINAL_MAX_POWER: f64 = 1_600_000.0;
/// Base energy charge rate matching `ItemWUT.getChargeRate`: `800.0 * (1 + installed + energyCards)`.
pub const DEFAULT_TERMINAL_CHARGE_RATE: f64 = 800.0;
/// Upgrade card stack size matching `AE2wtlibItems` (`new Item.Properties().stacksTo(1)`).
pub const UPGRADE_CARD_MAX_STACK: u8 = 1;
/// Maximum upgrade card count per terminal (1 Quantum Bridge Card + 1 Magnet Card).
pub const MAX_UPGRADE_CARDS: usize = 2;
/// Item tag blocking automatic restocking (`data/ae2wtlib/tags/item/no_restock.json`).
pub const TAG_NO_RESTOCK: &str = "ae2wtlib:no_restock";
/// Entity NBT tag preventing magnet pickup (matches `MagnetHandler`).
pub const TAG_PREVENT_REMOTE_MOVEMENT: &str = "PreventRemoteMovement";

/// Validate a Horizon namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Runtime configuration matching `AE2wtlibConfig` and `AE2wtlibClientConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct WtlibConfig {
    pub magnet_card_range: f64,
    pub always_show_terminal_selector: bool,
}

impl Default for WtlibConfig {
    fn default() -> Self {
        Self {
            magnet_card_range: DEFAULT_MAGNET_CARD_RANGE,
            always_show_terminal_selector: DEFAULT_ALWAYS_SHOW_TERMINAL_SELECTOR,
        }
    }
}

impl WtlibConfig {
    /// Set magnet card range, rejecting NaN/infinite values and clamping to `[0.0, 128.0]`.
    pub fn set_magnet_range(&mut self, range: f64) -> Option<f64> {
        if !range.is_finite() {
            return None;
        }
        let clamped = range.clamp(0.0, MAX_MAGNET_CARD_RANGE);
        self.magnet_card_range = clamped;
        Some(clamped)
    }
}

/// Terminal definitions matching `de.mari_023.ae2wtlib.wut.WTDefinitions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TerminalType {
    Crafting,
    PatternEncoding,
    PatternAccess,
}

impl TerminalType {
    /// Canonical registration order (matches `WTDefinitions` static initializer).
    pub const ALL: [TerminalType; 3] = [
        TerminalType::Crafting,
        TerminalType::PatternEncoding,
        TerminalType::PatternAccess,
    ];

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "crafting" | "wct" => Some(Self::Crafting),
            "pattern_encoding" | "wet" | "encoding" => Some(Self::PatternEncoding),
            "pattern_access" | "wat" | "access" => Some(Self::PatternAccess),
            _ => None,
        }
    }

    pub fn from_item_id(item_id: &str) -> Option<Self> {
        match item_id {
            AE2_WIRELESS_CRAFTING_TERMINAL => Some(Self::Crafting),
            ITEM_PATTERN_ENCODING_TERMINAL => Some(Self::PatternEncoding),
            ITEM_PATTERN_ACCESS_TERMINAL => Some(Self::PatternAccess),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Crafting => "crafting",
            Self::PatternEncoding => "pattern_encoding",
            Self::PatternAccess => "pattern_access",
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Crafting => AE2_WIRELESS_CRAFTING_TERMINAL,
            Self::PatternEncoding => ITEM_PATTERN_ENCODING_TERMINAL,
            Self::PatternAccess => ITEM_PATTERN_ACCESS_TERMINAL,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Crafting => "Wireless Crafting Terminal",
            Self::PatternEncoding => "Wireless Pattern Encoding Terminal",
            Self::PatternAccess => "Wireless Pattern Access Terminal",
        }
    }

    pub const fn bit(self) -> u8 {
        match self {
            Self::Crafting => 1 << 0,
            Self::PatternEncoding => 1 << 1,
            Self::PatternAccess => 1 << 2,
        }
    }
}

/// Compact bitmask of terminals installed inside a Wireless Universal Terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerminalSet(pub u8);

impl TerminalSet {
    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn single(t: TerminalType) -> Self {
        Self(t.bit())
    }

    pub const fn has(self, t: TerminalType) -> bool {
        (self.0 & t.bit()) != 0
    }

    pub fn insert(&mut self, t: TerminalType) {
        self.0 |= t.bit();
    }

    pub fn remove(&mut self, t: TerminalType) {
        self.0 &= !t.bit();
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn count(self) -> usize {
        self.0.count_ones() as usize
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Installed terminals in canonical `WTDefinitions` order.
    pub fn list(self) -> Vec<TerminalType> {
        TerminalType::ALL.into_iter().filter(|&t| self.has(t)).collect()
    }

    /// Cycle installed terminals matching `WUTHandler.nextTerminal(stack, backwards)`.
    pub fn next_terminal(self, current: Option<TerminalType>, backwards: bool) -> Option<TerminalType> {
        let installed = self.list();
        if installed.is_empty() {
            return None;
        }
        let Some(cur) = current else {
            return Some(installed[0]);
        };
        let Some(pos) = installed.iter().position(|&t| t == cur) else {
            return Some(installed[0]);
        };
        let len = installed.len();
        let next_pos = if backwards {
            (pos + len - 1) % len
        } else {
            (pos + 1) % len
        };
        Some(installed[next_pos])
    }
}

/// Exact port of `de.mari_023.ae2wtlib.wct.magnet_card.MagnetMode`.
///
/// Bit 0 (`0x01`): pull dropped items toward player.
/// Bit 1 (`0x02`): insert picked-up items directly into ME network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i8)]
pub enum MagnetMode {
    Invalid = -2,
    NoCard = -1,
    Off = 0,
    PickupInventory = 1,
    PickupMeNoMagnet = 2,
    PickupMe = 3,
}

impl MagnetMode {
    pub const fn id(self) -> i8 {
        self as i8
    }

    /// Matches `MagnetMode.fromByte(byte)` (unknown non-negative values default to `Off`).
    pub const fn from_byte(b: i8) -> Self {
        match b {
            -2 => Self::Invalid,
            -1 => Self::NoCard,
            1 => Self::PickupInventory,
            2 => Self::PickupMeNoMagnet,
            3 => Self::PickupMe,
            _ => Self::Off,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "inv" | "inventory" | "pickup_inventory" => Some(Self::PickupInventory),
            "me" | "pickup_me" => Some(Self::PickupMe),
            "me_no_magnet" | "pickup_me_no_magnet" | "no_magnet" => Some(Self::PickupMeNoMagnet),
            _ => None,
        }
    }

    /// Matches `MagnetMode.magnet()`.
    pub const fn magnet(self) -> bool {
        let id = self.id();
        id > 0 && (id & 1) != 0
    }

    /// Matches `MagnetMode.pickupToME()`.
    pub const fn pickup_to_me(self) -> bool {
        let id = self.id();
        id > 0 && (id & 2) != 0
    }

    /// Matches `MagnetMode.set(magnet, pickupToME)`: leaves `Invalid` and `NoCard` untouched.
    pub const fn set(self, magnet: bool, pickup_to_me: bool) -> Self {
        if self.id() < 0 {
            return self;
        }
        let bits = (if magnet { 1 } else { 0 }) + (if pickup_to_me { 2 } else { 0 });
        Self::from_byte(bits)
    }

    /// Exact hotkey cycle order from `MagnetHotkeyAction.java`:
    /// `Off -> PickupInventory -> PickupMe -> PickupMeNoMagnet -> Off`.
    pub const fn cycle_hotkey(self) -> Self {
        match self {
            Self::Off => Self::PickupInventory,
            Self::PickupInventory => Self::PickupMe,
            Self::PickupMe => Self::PickupMeNoMagnet,
            Self::PickupMeNoMagnet => Self::Off,
            Self::Invalid | Self::NoCard => self,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Invalid => "Invalid",
            Self::NoCard => "No Magnet Card",
            Self::Off => "Off",
            Self::PickupInventory => "Pickup to Inventory",
            Self::PickupMe => "Pickup to ME",
            Self::PickupMeNoMagnet => "Magnet Off, Pickup to ME",
        }
    }

    pub const fn lang_key(self) -> &'static str {
        match self {
            Self::Off | Self::NoCard | Self::Invalid => "gui.ae2wtlib.magnetcard.desc.off",
            Self::PickupInventory => "gui.ae2wtlib.magnetcard.desc.inv",
            Self::PickupMe => "gui.ae2wtlib.magnetcard.desc.me",
            Self::PickupMeNoMagnet => "gui.ae2wtlib.magnetcard.desc.me_no_magnet",
        }
    }
}

/// Filter mode matching AE2's `IncludeExclude` used by `MagnetHost`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncludeExclude {
    Whitelist,
    Blacklist,
}

impl IncludeExclude {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Whitelist => "allow",
            Self::Blacklist => "deny",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "allow" | "whitelist" | "include" => Some(Self::Whitelist),
            "deny" | "blacklist" | "exclude" => Some(Self::Blacklist),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Whitelist => "Allow",
            Self::Blacklist => "Deny",
        }
    }
}

/// Check whether `item_id` passes a magnet filter list under `mode`.
pub fn matches_filter(item_id: &str, filter: &[String], mode: IncludeExclude) -> bool {
    let listed = filter.iter().any(|entry| entry == item_id);
    match mode {
        IncludeExclude::Whitelist => listed,
        IncludeExclude::Blacklist => !listed,
    }
}

/// Check whether the magnet entity scan can be skipped immediately (exact `MagnetHandler` check).
pub fn should_skip_magnet_scan(
    sneaking: bool,
    mode: MagnetMode,
    pickup_mode: IncludeExclude,
    pickup_filter_len: usize,
) -> bool {
    sneaking || !mode.magnet() || (pickup_mode == IncludeExclude::Whitelist && pickup_filter_len == 0)
}

/// Compute axis-aligned bounding box around `player_pos` with radius `range` (blocks).
pub fn magnet_bounds(player_pos: [f64; 3], range: f64) -> ([f64; 3], [f64; 3]) {
    let r = range.max(0.0);
    (
        [player_pos[0] - r, player_pos[1] - r, player_pos[2] - r],
        [player_pos[0] + r, player_pos[1] + r, player_pos[2] + r],
    )
}

/// Check whether an item entity position lies inside the magnet cube (`range`).
pub fn is_within_magnet_range(player_pos: [f64; 3], item_pos: [f64; 3], range: f64) -> bool {
    let (min, max) = magnet_bounds(player_pos, range);
    item_pos[0] >= min[0]
        && item_pos[0] <= max[0]
        && item_pos[1] >= min[1]
        && item_pos[1] <= max[1]
        && item_pos[2] >= min[2]
        && item_pos[2] <= max[2]
}

/// Wireless link validation result matching `de.mari_023.ae2wtlib.api.results.Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStatus {
    Valid,
    NotServer,
    GenericInvalid,
    NotLinked,
    NotPowered,
    NotFound,
    NoUpgrade,
    BridgeNotFound,
    DifferentNetworks,
    NoSingularity,
}

impl LinkStatus {
    pub const fn is_valid(self) -> bool {
        matches!(self, Self::Valid)
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::Valid => "Connected",
            Self::NotServer => "Not on server",
            Self::GenericInvalid => "Invalid terminal state",
            Self::NotLinked => "Not linked to a wireless access point",
            Self::NotPowered => "Network Not Powered",
            Self::NotFound => "Wireless Access Point not found",
            Self::NoUpgrade => "Missing Quantum Bridge Card",
            Self::BridgeNotFound => "Quantum Network Bridge not found. Is it in loaded chunks?",
            Self::DifferentNetworks => "Quantum Bridge and Wireless Access Point are connected to Different Networks",
            Self::NoSingularity => "Missing Singularity",
        }
    }

    pub const fn lang_key(self) -> Option<&'static str> {
        match self {
            Self::NotPowered => Some("chat.ae2wtlib.NetworkNotPowered"),
            Self::NoSingularity => Some("chat.ae2wtlib.SingularityNotPresent"),
            Self::NoUpgrade => Some("chat.ae2wtlib.NoQuantumBridgeCard"),
            Self::BridgeNotFound => Some("chat.ae2wtlib.NoQuantumBridge"),
            Self::DifferentNetworks => Some("chat.ae2wtlib.NetworkMismatch"),
            _ => None,
        }
    }
}

/// Evaluate quantum bridge link validity matching `WTMenuHost.isQuantumLinked()`.
pub fn evaluate_quantum_link(
    has_quantum_card: bool,
    singularity_freq: Option<i64>,
    ap_network_id: Option<u64>,
    bridge_network_id: Option<u64>,
    grid_powered: bool,
    terminal_energy: f64,
) -> LinkStatus {
    if !has_quantum_card {
        return LinkStatus::NoUpgrade;
    }
    if singularity_freq.is_none() {
        return LinkStatus::NoSingularity;
    }
    let Some(ap_net) = ap_network_id else {
        return LinkStatus::NotLinked;
    };
    let Some(bridge_net) = bridge_network_id else {
        return LinkStatus::BridgeNotFound;
    };
    if ap_net != bridge_net {
        return LinkStatus::DifferentNetworks;
    }
    if !grid_powered || terminal_energy <= 0.0 {
        return LinkStatus::NotPowered;
    }
    LinkStatus::Valid
}

/// Compute idle power drain per tick matching `WTMenuHost.getPowerDrainPerTick()`.
pub fn power_drain_per_tick(quantum_status: LinkStatus) -> f64 {
    if matches!(quantum_status, LinkStatus::Valid | LinkStatus::NotPowered) {
        QUANTUM_POWER_DRAIN_PER_TICK
    } else {
        BASE_POWER_DRAIN_PER_TICK
    }
}

/// Apply one tick of quantum link recharge + idle drain.
///
/// Returns `(new_terminal_energy, energy_drawn_from_grid)`.
pub fn quantum_power_tick(
    quantum_status: LinkStatus,
    current_energy: f64,
    max_energy: f64,
    grid_available: f64,
) -> (f64, f64) {
    let max_e = max_energy.max(0.0);
    let mut energy = current_energy.clamp(0.0, max_e);
    let mut drawn = 0.0;

    // When quantum-linked (even if briefly unpowered), attempt to top up from the ME grid.
    if matches!(quantum_status, LinkStatus::Valid | LinkStatus::NotPowered) && grid_available > 0.0 {
        let deficit = (max_e - energy).max(0.0);
        let recharge = deficit.min(grid_available);
        energy += recharge;
        drawn += recharge;
    }

    let drain = power_drain_per_tick(quantum_status);
    energy = (energy - drain).max(0.0);
    (energy, drawn)
}

/// Radial selector wheel geometry matching `de.mari_023.ae2wtlib.wut.select.AngleHelper`.
pub mod angle {
    /// Compute bearing angle in degrees `[0, 360)` with `0°` at top (12 o'clock).
    pub fn get_angle(dx: f64, dy: f64) -> f32 {
        let deg = dy.atan2(dx).to_degrees() + 90.0;
        correct_angle(deg as f32)
    }

    /// Normalize angle into `[0, 360]`.
    pub fn correct_angle(mut angle: f32) -> f32 {
        if angle < 0.0 {
            angle += 360.0;
        } else if angle > 360.0 {
            angle -= 360.0;
        }
        angle
    }

    pub fn get_x(angle_deg: i32, radius: i32) -> f32 {
        (f64::from(angle_deg).to_radians().sin() * f64::from(radius)) as f32
    }

    pub fn get_y(angle_deg: i32, radius: i32) -> f32 {
        (f64::from(angle_deg).to_radians().cos() * f64::from(radius)) as f32
    }

    /// Determine which radial sector `[0, count)` the cursor `(dx, dy)` selects.
    pub fn selected_sector(dx: f64, dy: f64, count: usize) -> Option<usize> {
        if count == 0 || (dx == 0.0 && dy == 0.0) {
            return None;
        }
        let sector_size = 360.0 / (count as f32);
        let angle = get_angle(dx, dy);
        let idx = (angle / sector_size).floor() as usize;
        Some(idx.min(count - 1))
    }
}

/// Calculate how many items to pull from ME storage to restock a hotbar/hand stack.
pub fn restock_needed(slot_count: u32, max_stack: u32, available: u64, blacklisted: bool) -> u32 {
    if blacklisted || slot_count == 0 || slot_count >= max_stack || available == 0 {
        return 0;
    }
    let missing = u64::from(max_stack - slot_count);
    missing.min(available) as u32
}

/// Calculate remaining items in hand after stowing `accepted` items into ME storage.
pub fn stow_remaining(hand_count: u32, accepted: u64) -> u32 {
    let taken = accepted.min(u64::from(hand_count)) as u32;
    hand_count - taken
}

/// Complete persistent state carried on any AE2WTLib wireless terminal stack.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalState {
    pub installed: TerminalSet,
    pub current: Option<TerminalType>,
    pub has_quantum_card: bool,
    pub has_magnet_card: bool,
    pub magnet_mode: MagnetMode,
    pub restock: bool,
    pub pick_block: bool,
    pub craft_if_missing: bool,
    pub pickup_mode: IncludeExclude,
    pub insert_mode: IncludeExclude,
    pub pickup_filter: Vec<String>,
    pub insert_filter: Vec<String>,
    pub singularity_id: Option<i64>,
    pub energy: f64,
    pub max_energy: f64,
}

impl Default for TerminalState {
    fn default() -> Self {
        Self {
            installed: TerminalSet::empty(),
            current: None,
            has_quantum_card: false,
            has_magnet_card: false,
            magnet_mode: MagnetMode::NoCard,
            restock: false,
            pick_block: false,
            craft_if_missing: false,
            pickup_mode: IncludeExclude::Whitelist,
            insert_mode: IncludeExclude::Whitelist,
            pickup_filter: Vec::new(),
            insert_filter: Vec::new(),
            singularity_id: None,
            energy: DEFAULT_TERMINAL_MAX_POWER,
            max_energy: DEFAULT_TERMINAL_MAX_POWER,
        }
    }
}

impl TerminalState {
    /// Construct default state appropriate for the given item id.
    pub fn new_for_item(item_id: &str) -> Self {
        let mut s = Self::default();
        if let Some(t) = TerminalType::from_item_id(item_id) {
            s.installed.insert(t);
            s.current = Some(t);
        }
        s
    }

    /// Install an upgrade card. Returns `false` if already installed or not allowed on this terminal.
    pub fn install_upgrade(&mut self, card_item_id: &str) -> bool {
        match card_item_id {
            ITEM_QUANTUM_BRIDGE_CARD => {
                if self.has_quantum_card {
                    return false;
                }
                self.has_quantum_card = true;
                true
            }
            ITEM_MAGNET_CARD => {
                if self.has_magnet_card || !self.installed.has(TerminalType::Crafting) {
                    return false;
                }
                self.has_magnet_card = true;
                if matches!(self.magnet_mode, MagnetMode::NoCard | MagnetMode::Invalid) {
                    self.magnet_mode = MagnetMode::Off;
                }
                true
            }
            _ => false,
        }
    }

    /// Effective magnet mode accounting for whether a magnet card is installed.
    pub fn effective_magnet_mode(&self) -> MagnetMode {
        if !self.has_magnet_card {
            MagnetMode::NoCard
        } else if matches!(self.magnet_mode, MagnetMode::NoCard | MagnetMode::Invalid) {
            MagnetMode::Off
        } else {
            self.magnet_mode
        }
    }

    /// Set magnet mode (requires installed magnet card).
    pub fn set_magnet_mode(&mut self, mode: MagnetMode) -> bool {
        if !self.has_magnet_card || matches!(mode, MagnetMode::NoCard | MagnetMode::Invalid) {
            return false;
        }
        self.magnet_mode = mode;
        true
    }

    /// Cycle magnet mode using the exact `MagnetHotkeyAction` transition table.
    pub fn cycle_magnet(&mut self) -> Option<MagnetMode> {
        if !self.has_magnet_card {
            return None;
        }
        let next = self.effective_magnet_mode().cycle_hotkey();
        self.magnet_mode = next;
        Some(next)
    }

    pub fn toggle_restock(&mut self) -> bool {
        self.restock = !self.restock;
        self.restock
    }

    pub fn toggle_pick_block(&mut self) -> bool {
        self.pick_block = !self.pick_block;
        self.pick_block
    }

    pub fn toggle_craft_if_missing(&mut self) -> bool {
        self.craft_if_missing = !self.craft_if_missing;
        self.craft_if_missing
    }

    /// Select an installed terminal as current.
    pub fn select_terminal(&mut self, terminal: TerminalType) -> bool {
        if !self.installed.has(terminal) {
            return false;
        }
        self.current = Some(terminal);
        true
    }

    /// Cycle active terminal (returns `None` when fewer than 2 terminals are installed).
    pub fn cycle_terminal(&mut self, backwards: bool) -> Option<TerminalType> {
        if self.installed.count() < 2 {
            return None;
        }
        let next = self.installed.next_terminal(self.current, backwards)?;
        self.current = Some(next);
        Some(next)
    }

    /// Copy pickup filter to insert filter (`gui.ae2wtlib.copy_insert`).
    pub fn copy_pickup_to_insert(&mut self) {
        self.insert_mode = self.pickup_mode;
        self.insert_filter = self.pickup_filter.clone();
    }

    /// Copy insert filter to pickup filter (`gui.ae2wtlib.copy_pickup`).
    pub fn copy_insert_to_pickup(&mut self) {
        self.pickup_mode = self.insert_mode;
        self.pickup_filter = self.insert_filter.clone();
    }

    /// Swap pickup and insert filters (`gui.ae2wtlib.switch`).
    pub fn switch_filters(&mut self) {
        std::mem::swap(&mut self.pickup_mode, &mut self.insert_mode);
        std::mem::swap(&mut self.pickup_filter, &mut self.insert_filter);
    }

    /// Add an item id to the specified filter list (deduplicated, sorted).
    pub fn add_filter_item(&mut self, pickup: bool, item_id: &str) -> bool {
        if !is_valid_id(item_id) {
            return false;
        }
        let list = if pickup {
            &mut self.pickup_filter
        } else {
            &mut self.insert_filter
        };
        if list.iter().any(|x| x == item_id) {
            return false;
        }
        list.push(item_id.to_string());
        list.sort();
        true
    }

    /// Remove an item id from the specified filter list.
    pub fn remove_filter_item(&mut self, pickup: bool, item_id: &str) -> bool {
        let list = if pickup {
            &mut self.pickup_filter
        } else {
            &mut self.insert_filter
        };
        let before = list.len();
        list.retain(|x| x != item_id);
        list.len() != before
    }

    /// Return current fill ratio `[0.0, 1.0]` for the item energy bar.
    pub fn energy_bar_ratio(&self) -> f32 {
        if self.max_energy <= 0.0 {
            return 0.0;
        }
        (self.energy / self.max_energy).clamp(0.0, 1.0) as f32
    }

    /// Current upgrade count (max `MAX_UPGRADE_CARDS = 2`).
    pub fn upgrade_count(&self) -> usize {
        usize::from(self.has_quantum_card) + usize::from(self.has_magnet_card)
    }

    /// Upgrade inventory slot count matching `ItemWUT.getUpgrades` (`2 * countInstalledTerminals`).
    pub fn upgrade_slot_count(&self) -> usize {
        self.installed.count().max(1) * MAX_UPGRADE_CARDS
    }

    /// Charge rate matching `ItemWUT.getChargeRate`: `800.0 * (1 + installed + energyCards)`.
    pub fn charge_rate(&self, energy_cards: usize) -> f64 {
        DEFAULT_TERMINAL_CHARGE_RATE * ((1 + self.installed.count() + energy_cards) as f64)
    }

    /// Scaled maximum AE power matching `ItemWUT.onUpgradesChanged`.
    pub fn max_energy_for_cards(&self, energy_cards: usize) -> f64 {
        DEFAULT_TERMINAL_MAX_POWER * ((self.installed.count().max(1) + energy_cards) as f64)
    }

    /// Format the pickup or insert filter list for chat/command output.
    pub fn format_filter_list(&self, pickup: bool) -> String {
        let (mode, list) = if pickup {
            (self.pickup_mode, &self.pickup_filter)
        } else {
            (self.insert_mode, &self.insert_filter)
        };
        if list.is_empty() {
            format!("{} ([empty])", mode.display_name())
        } else {
            format!("{} ({})", mode.display_name(), list.join(", "))
        }
    }

    /// Merge another terminal into this universal terminal (`Common.mergeTerminal`).
    pub fn merge_terminal(&mut self, other: &TerminalState, def: TerminalType) {
        self.installed.insert(def);
        self.installed = self.installed.union(other.installed);
        if self.current.is_none() {
            self.current = Some(def);
        }
        if other.has_quantum_card {
            self.has_quantum_card = true;
        }
        if other.has_magnet_card && self.installed.has(TerminalType::Crafting) {
            self.has_magnet_card = true;
            if matches!(self.magnet_mode, MagnetMode::NoCard | MagnetMode::Invalid) {
                self.magnet_mode = other.effective_magnet_mode();
            }
        }
        if self.singularity_id.is_none() {
            self.singularity_id = other.singularity_id;
        }
        if self.pickup_filter.is_empty() && !other.pickup_filter.is_empty() {
            self.pickup_mode = other.pickup_mode;
            self.pickup_filter = other.pickup_filter.clone();
        }
        if self.insert_filter.is_empty() && !other.insert_filter.is_empty() {
            self.insert_mode = other.insert_mode;
            self.insert_filter = other.insert_filter.clone();
        }
        self.restock |= other.restock;
        self.pick_block |= other.pick_block;
        self.craft_if_missing |= other.craft_if_missing;
        let scaled_max = DEFAULT_TERMINAL_MAX_POWER * (self.installed.count().max(1) as f64);
        self.max_energy = self.max_energy.max(other.max_energy).max(scaled_max);
        // Matches Common.mergeTerminal: inject incoming terminal energy into the WUT buffer.
        self.energy = (self.energy + other.energy).clamp(0.0, self.max_energy);
    }

    /// Evaluate the terminal's current link status (with optional live AE2 network ids).
    pub fn link_status(&self, ap_network_id: Option<u64>, bridge_network_id: Option<u64>, grid_powered: bool) -> LinkStatus {
        if self.has_quantum_card {
            evaluate_quantum_link(
                true,
                self.singularity_id,
                ap_network_id,
                bridge_network_id,
                grid_powered,
                self.energy,
            )
        } else if ap_network_id.is_none() {
            LinkStatus::NotLinked
        } else if !grid_powered || self.energy <= 0.0 {
            LinkStatus::NotPowered
        } else {
            LinkStatus::Valid
        }
    }

    /// Deterministic compact text encoding for NBT storage without external crates.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "installed={}", self.installed.0);
        if let Some(cur) = self.current {
            let _ = writeln!(out, "current={}", cur.id());
        }
        let _ = writeln!(out, "quantum={}", u8::from(self.has_quantum_card));
        let _ = writeln!(out, "magnet_card={}", u8::from(self.has_magnet_card));
        let _ = writeln!(out, "magnet_mode={}", self.magnet_mode.id());
        let _ = writeln!(out, "restock={}", u8::from(self.restock));
        let _ = writeln!(out, "pick_block={}", u8::from(self.pick_block));
        let _ = writeln!(out, "craft_missing={}", u8::from(self.craft_if_missing));
        let _ = writeln!(out, "pickup_mode={}", self.pickup_mode.as_str());
        let _ = writeln!(out, "insert_mode={}", self.insert_mode.as_str());
        let _ = writeln!(out, "pickup_filter={}", self.pickup_filter.join(","));
        let _ = writeln!(out, "insert_filter={}", self.insert_filter.join(","));
        if let Some(sig) = self.singularity_id {
            let _ = writeln!(out, "singularity={sig}");
        }
        let _ = writeln!(out, "energy={:.2}", self.energy);
        let _ = writeln!(out, "max_energy={:.2}", self.max_energy);
        out
    }

    /// Decode a string produced by [`Self::encode`], falling back to defaults for missing keys.
    pub fn decode(raw: &str, fallback_item_id: &str) -> Self {
        let mut s = Self::new_for_item(fallback_item_id);
        for line in raw.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k {
                "installed" => {
                    if let Ok(bits) = v.parse::<u8>() {
                        s.installed = TerminalSet(bits & 0b111);
                    }
                }
                "current" => {
                    s.current = TerminalType::from_id(v);
                }
                "quantum" => s.has_quantum_card = v == "1",
                "magnet_card" => s.has_magnet_card = v == "1",
                "magnet_mode" => {
                    if let Ok(b) = v.parse::<i8>() {
                        s.magnet_mode = MagnetMode::from_byte(b);
                    }
                }
                "restock" => s.restock = v == "1",
                "pick_block" => s.pick_block = v == "1",
                "craft_missing" => s.craft_if_missing = v == "1",
                "pickup_mode" => {
                    if let Some(m) = IncludeExclude::from_str(v) {
                        s.pickup_mode = m;
                    }
                }
                "insert_mode" => {
                    if let Some(m) = IncludeExclude::from_str(v) {
                        s.insert_mode = m;
                    }
                }
                "pickup_filter" => {
                    s.pickup_filter = v
                        .split(',')
                        .filter(|entry| !entry.is_empty())
                        .map(ToOwned::to_owned)
                        .collect();
                }
                "insert_filter" => {
                    s.insert_filter = v
                        .split(',')
                        .filter(|entry| !entry.is_empty())
                        .map(ToOwned::to_owned)
                        .collect();
                }
                "singularity" => s.singularity_id = v.parse::<i64>().ok(),
                "energy" => {
                    if let Ok(e) = v.parse::<f64>()
                        && e.is_finite()
                        && e >= 0.0
                    {
                        s.energy = e;
                    }
                }
                "max_energy" => {
                    if let Ok(m) = v.parse::<f64>()
                        && m.is_finite()
                        && m > 0.0
                    {
                        s.max_energy = m;
                    }
                }
                _ => {}
            }
        }
        if s.energy > s.max_energy {
            s.energy = s.max_energy;
        }
        if s.current.is_some_and(|c| !s.installed.has(c)) {
            s.current = s.installed.list().first().copied();
        }
        if s.has_magnet_card && matches!(s.magnet_mode, MagnetMode::NoCard | MagnetMode::Invalid) {
            s.magnet_mode = MagnetMode::Off;
        }
        if !s.has_magnet_card {
            s.magnet_mode = MagnetMode::NoCard;
        }
        s
    }
}

/// Pure recipe matching rules for `ae2wtlib:combine` and `ae2wtlib:upgrade`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WutCombineRule {
    pub terminal_a_item: String,
    pub terminal_b_item: String,
    pub terminal_a: TerminalType,
    pub terminal_b: TerminalType,
}

impl WutCombineRule {
    /// Returns `(a_idx, b_idx)` when the non-empty grid slots contain exactly A and B.
    pub fn match_items(&self, non_empty_items: &[&str]) -> Option<(usize, usize)> {
        if non_empty_items.len() != 2 {
            return None;
        }
        let first = non_empty_items[0];
        let second = non_empty_items[1];
        if first == self.terminal_a_item && second == self.terminal_b_item {
            Some((0, 1))
        } else if first == self.terminal_b_item && second == self.terminal_a_item {
            Some((1, 0))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WutUpgradeRule {
    pub terminal_item: String,
    pub terminal: TerminalType,
}

impl WutUpgradeRule {
    /// Returns `(wut_idx, terminal_idx)` when grid has exactly 1 WUT missing `self.terminal` and 1 matching terminal.
    pub fn match_items(&self, non_empty: &[(&str, TerminalSet)]) -> Option<(usize, usize)> {
        if non_empty.len() != 2 {
            return None;
        }
        let (item0, set0) = non_empty[0];
        let (item1, set1) = non_empty[1];
        if item0 == ITEM_UNIVERSAL_TERMINAL && item1 == self.terminal_item && !set0.has(self.terminal) {
            Some((0, 1))
        } else if item1 == ITEM_UNIVERSAL_TERMINAL && item0 == self.terminal_item && !set1.has(self.terminal) {
            Some((1, 0))
        } else {
            None
        }
    }
}
