//! Pure domain rules for Mekanistic Routers (`mekanisticrouters`).
//!
//! Zero Horizon types live here; all math, settings, filter semantics, transfer
//! algorithms, and refill logic are unit-tested independently in `tests/logic`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "mekanisticrouters";

/// Item IDs declared by this mod.
pub const ITEM_MODULE_MK1: &str = "mekanisticrouters:chemical_module_mk1";
pub const ITEM_MODULE_MK2: &str = "mekanisticrouters:chemical_module_mk2";
pub const ITEM_REFILL_MODULE: &str = "mekanisticrouters:chemical_refill_module";
pub const ITEM_UPGRADE: &str = "mekanisticrouters:chemical_upgrade";

pub const ALL_ITEMS: [&str; 4] = [
    ITEM_MODULE_MK1,
    ITEM_MODULE_MK2,
    ITEM_REFILL_MODULE,
    ITEM_UPGRADE,
];

/// Exact upstream tint colors (RGB) from the decompiled item classes.
pub const TINT_MODULE_MK1: [u8; 3] = [219, 149, 249];
pub const TINT_MODULE_MK2: [u8; 3] = [237, 204, 251];
pub const TINT_REFILL_MODULE: [u8; 3] = [175, 114, 249];
pub const TINT_UPGRADE: [u8; 3] = [229, 182, 249];

/// Exact upstream config defaults from `MRConfig`.
pub const DEFAULT_BASE_CHEMICAL_RATE: u32 = 1000;
pub const DEFAULT_MK1_ENERGY_COST: u32 = 0;
pub const DEFAULT_MK2_ENERGY_COST: u32 = 0;
pub const DEFAULT_REFILL_ENERGY_COST: u32 = 0;
pub const DEFAULT_MK2_BASE_RANGE: u32 = 12;
pub const DEFAULT_MK2_MAX_RANGE: u32 = 24;
pub const DEFAULT_MB_PER_UPGRADE: u32 = 200;
pub const DEFAULT_RADIATION_TRANSFER: bool = false;

/// Maximum installed stack limit for `ChemicalUpgrade` (from `getInstalledStackLimit()`).
pub const UPGRADE_INSTALLED_LIMIT: u32 = 35;

/// Standard Minecraft inventory slot counts used by `ChemicalRefillModule.forEachItem`.
pub const HOTBAR_SIZE: usize = 9;
pub const MAIN_INVENTORY_SIZE: usize = 36;
pub const ARMOR_INVENTORY_SIZE: usize = 4;
pub const OFFHAND_INVENTORY_SIZE: usize = 1;

/// Preset max-transfer cycle values (0 means unlimited / use router max).
pub const MAX_TRANSFER_PRESETS: [u32; 6] = [0, 100, 500, 1000, 2000, 4000];

/// Validates a namespaced or path identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Port of `MRConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MrConfig {
    /// Base chemical transfer rate in mB/tick (min 1).
    pub base_chemical_rate: u32,
    /// Energy cost (FE) per Chemical Module Mk1 operation.
    pub mk1_energy_cost: u32,
    /// Energy cost (FE) per Chemical Module Mk2 operation.
    pub mk2_energy_cost: u32,
    /// Energy cost (FE) per Chemical Refill Module operation.
    pub refill_energy_cost: u32,
    /// Base range (blocks) for Chemical Module Mk2 with no range upgrades (min 1).
    pub mk2_base_range: u32,
    /// Hard maximum range (blocks) for Chemical Module Mk2 (min 1).
    pub mk2_max_range: u32,
    /// Extra mB/tick added per Chemical Transfer Upgrade (min 1).
    pub mb_per_upgrade: u32,
    /// Whether irradiated chemicals may be transferred by routers.
    pub radiation_transfer: bool,
}

impl Default for MrConfig {
    fn default() -> Self {
        Self {
            base_chemical_rate: DEFAULT_BASE_CHEMICAL_RATE,
            mk1_energy_cost: DEFAULT_MK1_ENERGY_COST,
            mk2_energy_cost: DEFAULT_MK2_ENERGY_COST,
            refill_energy_cost: DEFAULT_REFILL_ENERGY_COST,
            mk2_base_range: DEFAULT_MK2_BASE_RANGE,
            mk2_max_range: DEFAULT_MK2_MAX_RANGE,
            mb_per_upgrade: DEFAULT_MB_PER_UPGRADE,
            radiation_transfer: DEFAULT_RADIATION_TRANSFER,
        }
    }
}

impl MrConfig {
    /// Clamp numeric config values to upstream `defineInRange(..., 1, Integer.MAX_VALUE)` bounds.
    pub fn sanitized(self) -> Self {
        let base_range = self.mk2_base_range.max(1);
        let max_range = self.mk2_max_range.max(base_range);
        Self {
            base_chemical_rate: self.base_chemical_rate.max(1),
            mk2_base_range: base_range,
            mk2_max_range: max_range,
            mb_per_upgrade: self.mb_per_upgrade.max(1),
            ..self
        }
    }
}

/// Transfer direction matching Modular Routers' `TransferDirection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransferDirection {
    /// Pull chemicals from external tank into the router's buffer item.
    #[default]
    ToRouter,
    /// Push chemicals from the router's buffer item into the external tank.
    FromRouter,
}

impl TransferDirection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ToRouter => "to_router",
            Self::FromRouter => "from_router",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::ToRouter => "TO_ROUTER (Pull)",
            Self::FromRouter => "FROM_ROUTER (Push)",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "to_router" | "TO_ROUTER" => Some(Self::ToRouter),
            "from_router" | "FROM_ROUTER" => Some(Self::FromRouter),
            _ => None,
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::ToRouter => Self::FromRouter,
            Self::FromRouter => Self::ToRouter,
        }
    }
}

/// Player inventory section targeted by `ChemicalRefillModule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RefillSection {
    /// All 36 main inventory slots (including hotbar).
    Main,
    /// Main inventory excluding the 9-slot hotbar (slots 9..36).
    MainNoHotbar,
    /// The 4 armor slots (default upstream).
    #[default]
    Armor,
    /// The single offhand slot.
    Offhand,
}

impl RefillSection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::MainNoHotbar => "main_no_hotbar",
            Self::Armor => "armor",
            Self::Offhand => "offhand",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Main => "Main Inventory",
            Self::MainNoHotbar => "Main (No Hotbar)",
            Self::Armor => "Armor",
            Self::Offhand => "Offhand",
        }
    }

    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Main => "modularrouters.guiText.label.playerSect.main",
            Self::MainNoHotbar => "modularrouters.guiText.label.playerSect.main_no_hotbar",
            Self::Armor => "modularrouters.guiText.label.playerSect.armor",
            Self::Offhand => "modularrouters.guiText.label.playerSect.offhand",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "main" | "MAIN" => Some(Self::Main),
            "main_no_hotbar" | "MAIN_NO_HOTBAR" => Some(Self::MainNoHotbar),
            "armor" | "ARMOR" => Some(Self::Armor),
            "offhand" | "OFFHAND" => Some(Self::Offhand),
            _ => None,
        }
    }

    /// Cycle through sections in upstream `ChemicalRefillModule.Section` enum ordinal order.
    pub const fn cycle(self) -> Self {
        match self {
            Self::Main => Self::MainNoHotbar,
            Self::MainNoHotbar => Self::Armor,
            Self::Armor => Self::Offhand,
            Self::Offhand => Self::Main,
        }
    }

    /// Range of indices within the section slice passed to `forEachItem`.
    pub const fn slot_range(self) -> (usize, usize) {
        match self {
            Self::Main => (0, MAIN_INVENTORY_SIZE),
            Self::MainNoHotbar => (HOTBAR_SIZE, MAIN_INVENTORY_SIZE),
            Self::Armor => (0, ARMOR_INVENTORY_SIZE),
            Self::Offhand => (0, OFFHAND_INVENTORY_SIZE),
        }
    }
}

/// Port of `ChemicalSettings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChemicalSettings {
    pub direction: TransferDirection,
    /// Per-operation max transfer in mB (`0` = unlimited, capped only by router rate).
    pub max_transfer: u32,
    /// `true` = regulate by absolute mB, `false` = regulate by percentage (0..=100).
    pub regulate_absolute: bool,
}

impl ChemicalSettings {
    /// Exact port of `ChemicalSettings.getEffectiveMaxTransfer(int routerMax)`.
    pub fn effective_max_transfer(self, router_max: u32) -> u32 {
        if self.max_transfer == 0 {
            router_max
        } else {
            self.max_transfer.min(router_max)
        }
    }

    /// Translation key suffix matching `ChemicalModule1.getRegulatorTranslationKey`.
    pub const fn regulator_translation_key(self) -> &'static str {
        if self.regulate_absolute {
            "modularrouters.guiText.tooltip.regulator.labelFluidmB"
        } else {
            "modularrouters.guiText.tooltip.regulator.labelFluidPct"
        }
    }

    /// Cycle `max_transfer` through convenient presets.
    pub fn next_max_transfer_preset(self) -> u32 {
        let pos = MAX_TRANSFER_PRESETS
            .iter()
            .position(|&p| p == self.max_transfer);
        match pos {
            Some(i) => MAX_TRANSFER_PRESETS[(i + 1) % MAX_TRANSFER_PRESETS.len()],
            None => MAX_TRANSFER_PRESETS[0],
        }
    }
}

/// Port of `ChemicalRefillModule.RefillSettings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefillSettings {
    pub section: RefillSection,
}

/// Target block bound to a Chemical Module Mk2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleTarget {
    pub dimension: String,
    pub pos: [i32; 3],
    pub face: [i32; 3],
}

impl ModuleTarget {
    /// Euclidean squared distance between two block positions.
    pub fn dist_sq(a: [i32; 3], b: [i32; 3]) -> i64 {
        let dx = i64::from(a[0]) - i64::from(b[0]);
        let dy = i64::from(a[1]) - i64::from(b[1]);
        let dz = i64::from(a[2]) - i64::from(b[2]);
        dx * dx + dy * dy + dz * dz
    }

    /// Whether `self` is in the same dimension and within `range` blocks of `origin`.
    pub fn is_within_range(&self, origin_dim: &str, origin: [i32; 3], range: u32) -> bool {
        if self.dimension != origin_dim {
            return false;
        }
        let max_sq = i64::from(range).saturating_mul(i64::from(range));
        Self::dist_sq(origin, self.pos) <= max_sq
    }
}

/// Compute router chemical max transfer rate in mB/tick.
///
/// Matches `ChemicalModule1.getRouterMaxTransfer`:
/// `BASE_CHEMICAL_RATE + min(upgrades, UPGRADE_INSTALLED_LIMIT) * CHEMICAL_UPGRADE_MB`.
pub fn get_router_max_transfer(config: MrConfig, upgrade_count: u32) -> u32 {
    let cfg = config.sanitized();
    let clamped = upgrade_count.min(UPGRADE_INSTALLED_LIMIT);
    cfg.base_chemical_rate
        .saturating_add(clamped.saturating_mul(cfg.mb_per_upgrade))
}

/// Compute effective Mk2 range with `range_upgrades` (+1 per upgrade, or -1 if negative).
/// Clamped to `[1, config.mk2_max_range]`.
pub fn effective_mk2_range(config: MrConfig, range_upgrades_delta: i32) -> u32 {
    let cfg = config.sanitized();
    let raw = i64::from(cfg.mk2_base_range) + i64::from(range_upgrades_delta);
    raw.clamp(1, i64::from(cfg.mk2_max_range)) as u32
}

/// A pure-Rust chemical stack mirroring Mekanism's `ChemicalStack`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChemicalStack {
    pub id: String,
    pub amount: u64,
    pub radioactive: bool,
    pub tags: Vec<String>,
}

impl ChemicalStack {
    pub fn empty() -> Self {
        Self {
            id: String::new(),
            amount: 0,
            radioactive: false,
            tags: Vec::new(),
        }
    }

    pub fn new(id: impl Into<String>, amount: u64) -> Self {
        Self {
            id: id.into(),
            amount,
            radioactive: false,
            tags: Vec::new(),
        }
    }

    pub fn with_radioactive(mut self, radioactive: bool) -> Self {
        self.radioactive = radioactive;
        self
    }

    pub fn with_tags(mut self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.tags = tags.into_iter().map(Into::into).collect();
        self
    }

    pub fn is_empty(&self) -> bool {
        self.amount == 0 || self.id.is_empty()
    }

    pub fn is_same_chemical(&self, other: &Self) -> bool {
        !self.is_empty() && !other.is_empty() && self.id == other.id
    }

    pub fn with_amount(&self, amount: u64) -> Self {
        let mut out = self.clone();
        out.amount = amount;
        out
    }

    pub fn shrink(&mut self, delta: u64) {
        self.amount = self.amount.saturating_sub(delta);
        if self.amount == 0 {
            self.id.clear();
            self.radioactive = false;
            self.tags.clear();
        }
    }
}

/// A single chemical tank slot inside a `ChemicalHandler`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChemicalTank {
    pub capacity: u64,
    pub contents: ChemicalStack,
}

impl ChemicalTank {
    pub fn empty(capacity: u64) -> Self {
        Self {
            capacity,
            contents: ChemicalStack::empty(),
        }
    }

    pub fn with_stack(capacity: u64, contents: ChemicalStack) -> Self {
        let mut clamped = contents;
        if clamped.amount > capacity {
            clamped.amount = capacity;
        }
        Self {
            capacity,
            contents: clamped,
        }
    }

    pub fn space(&self) -> u64 {
        self.capacity.saturating_sub(self.contents.amount)
    }
}

/// Multi-tank chemical handler simulating Mekanism's `IChemicalHandler`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChemicalHandler {
    pub tanks: Vec<ChemicalTank>,
}

impl ChemicalHandler {
    pub fn single(capacity: u64, contents: ChemicalStack) -> Self {
        Self {
            tanks: vec![ChemicalTank::with_stack(capacity, contents)],
        }
    }

    pub fn single_empty(capacity: u64) -> Self {
        Self {
            tanks: vec![ChemicalTank::empty(capacity)],
        }
    }

    pub fn total_amount(&self) -> u64 {
        self.tanks.iter().map(|t| t.contents.amount).sum()
    }

    pub fn total_capacity(&self) -> u64 {
        self.tanks.iter().map(|t| t.capacity).sum()
    }

    /// Exact port of `MekRouters.getStoredChemical(ItemStack)`: returns tank 0 if at least one tank exists.
    pub fn get_stored_chemical(&self) -> Option<&ChemicalStack> {
        self.tanks.first().map(|t| &t.contents)
    }

    /// Extract up to `amount` from the first non-empty tank (matching `extractChemical(long, Action)`).
    pub fn extract_any(&mut self, amount: u64, execute: bool) -> ChemicalStack {
        if amount == 0 {
            return ChemicalStack::empty();
        }
        for tank in &mut self.tanks {
            if !tank.contents.is_empty() {
                let take = tank.contents.amount.min(amount);
                let out = tank.contents.with_amount(take);
                if execute {
                    tank.contents.shrink(take);
                }
                return out;
            }
        }
        ChemicalStack::empty()
    }

    /// Extract up to `stack.amount` of the exact chemical in `stack`.
    pub fn extract_matching(&mut self, stack: &ChemicalStack, execute: bool) -> ChemicalStack {
        if stack.is_empty() {
            return ChemicalStack::empty();
        }
        let mut remaining = stack.amount;
        let mut extracted: Option<ChemicalStack> = None;
        for tank in &mut self.tanks {
            if remaining == 0 {
                break;
            }
            if tank.contents.is_same_chemical(stack) {
                let take = tank.contents.amount.min(remaining);
                if execute {
                    tank.contents.shrink(take);
                }
                remaining -= take;
                match &mut extracted {
                    Some(e) => e.amount += take,
                    None => extracted = Some(stack.with_amount(take)),
                }
            }
        }
        extracted.unwrap_or_else(ChemicalStack::empty)
    }

    /// Insert `stack`, returning the unaccepted remainder (matching `insertChemical(ChemicalStack, Action)`).
    pub fn insert(&mut self, stack: &ChemicalStack, execute: bool) -> ChemicalStack {
        if stack.is_empty() {
            return ChemicalStack::empty();
        }
        let mut remaining = stack.amount;
        // Pass 1: fill tanks already holding the same chemical.
        for tank in &mut self.tanks {
            if remaining == 0 {
                break;
            }
            if tank.contents.is_same_chemical(stack) {
                let add = tank.space().min(remaining);
                if execute && add > 0 {
                    tank.contents.amount += add;
                }
                remaining -= add;
            }
        }
        // Pass 2: fill empty tanks.
        for tank in &mut self.tanks {
            if remaining == 0 {
                break;
            }
            if tank.contents.is_empty() {
                let add = tank.capacity.min(remaining);
                if execute && add > 0 {
                    tank.contents = stack.with_amount(add);
                }
                remaining -= add;
            }
        }
        if remaining == 0 {
            ChemicalStack::empty()
        } else {
            stack.with_amount(remaining)
        }
    }
}

/// Exact port of `ChemicalModule1.Compiled.checkChemicalInTank`.
///
/// - If `regulate_absolute` is `true`, returns total stored mB across all tanks.
/// - Otherwise returns integer percentage `total_amount * 100 / total_capacity` (`0` when capacity is `0`).
pub fn check_chemical_in_tank(handler: &ChemicalHandler, regulate_absolute: bool) -> u64 {
    let total_amount = handler.total_amount();
    if regulate_absolute {
        total_amount
    } else {
        let total_cap = handler.total_capacity();
        if total_cap == 0 {
            0
        } else {
            total_amount.saturating_mul(100) / total_cap
        }
    }
}

/// Exact port of `MekRouters.tryChemicalTransfer(src, dst, maxAmount, execute)`.
pub fn try_chemical_transfer(
    src: &mut ChemicalHandler,
    dst: &mut ChemicalHandler,
    max_amount: u64,
    execute: bool,
) -> ChemicalStack {
    let simulated_extract = src.extract_any(max_amount, false);
    if simulated_extract.is_empty() {
        return ChemicalStack::empty();
    }
    let sim_remainder = dst.insert(&simulated_extract, false);
    let accepted = simulated_extract.amount.saturating_sub(sim_remainder.amount);
    if accepted == 0 {
        return ChemicalStack::empty();
    }
    let planned = simulated_extract.with_amount(accepted);
    if !execute {
        return planned;
    }
    let mut moved = src.extract_matching(&planned, true);
    if moved.is_empty() {
        return ChemicalStack::empty();
    }
    let exec_remainder = dst.insert(&moved, true);
    moved.shrink(exec_remainder.amount);
    moved
}

/// Module filter flags matching `ModuleFlags`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterFlags {
    pub whitelist: bool,
    pub match_tags: bool,
}

impl Default for FilterFlags {
    fn default() -> Self {
        Self {
            whitelist: false,
            match_tags: false,
        }
    }
}

/// Pure-Rust port of `ChemicalFilter`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChemicalFilter {
    pub chemical_id: String,
    pub chemical_tags: Vec<String>,
}

impl ChemicalFilter {
    pub fn from_stack(stack: &ChemicalStack) -> Self {
        Self {
            chemical_id: stack.id.clone(),
            chemical_tags: stack.tags.clone(),
        }
    }

    /// Mirror of `new ChemicalFilter(ItemStack)` using tank 0 of the item's chemical handler.
    pub fn from_handler(handler: Option<&ChemicalHandler>) -> Self {
        match handler.and_then(ChemicalHandler::get_stored_chemical) {
            Some(stack) if !stack.is_empty() => Self::from_stack(stack),
            _ => Self::from_stack(&ChemicalStack::empty()),
        }
    }

    /// Mirror of `ChemicalFilter.matchItem(ItemStack, IModuleFlags)`.
    pub fn match_item(&self, handler: Option<&ChemicalHandler>, flags: FilterFlags) -> bool {
        let Some(stack) = handler.and_then(ChemicalHandler::get_stored_chemical) else {
            return false;
        };
        self.match_chemical(stack, flags)
    }

    pub fn match_chemical(&self, stack: &ChemicalStack, flags: FilterFlags) -> bool {
        if stack.is_empty() || self.chemical_id.is_empty() {
            return false;
        }
        if stack.id == self.chemical_id {
            return true;
        }
        if flags.match_tags {
            return stack
                .tags
                .iter()
                .any(|t| self.chemical_tags.iter().any(|ft| ft == t));
        }
        false
    }
}

/// Exact port of `ChemicalModule1.isItemValidForFilter(ItemStack)`.
///
/// Empty slots and Modular Routers smart filters are always accepted; otherwise the stack
/// must have count `<= 1` and hold a non-empty chemical in tank 0.
pub fn is_item_valid_for_filter(
    stack_count: u32,
    is_smart_filter: bool,
    handler: Option<&ChemicalHandler>,
) -> bool {
    if stack_count == 0 || is_smart_filter {
        return true;
    }
    if stack_count > 1 {
        return false;
    }
    handler
        .and_then(ChemicalHandler::get_stored_chemical)
        .is_some_and(|s| !s.is_empty())
}

/// Result of `ChemicalRefillModule.doModuleValidation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefillValidation {
    Ok,
    BadDimension,
}

impl RefillValidation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::BadDimension => "bad_dimension",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::BadDimension => "Dimension blacklisted",
        }
    }
}

/// Validate a player's current dimension against Modular Routers' dimension blacklist.
pub fn validate_refill_dimension(player_dim: &str, dim_blacklist: &[&str]) -> RefillValidation {
    if dim_blacklist.contains(&player_dim) {
        RefillValidation::BadDimension
    } else {
        RefillValidation::Ok
    }
}

/// Exact port of `ChemicalFilter.testFilter(Filter, ChemicalStack)`.
pub fn test_chemical_filter(
    matchers: &[ChemicalFilter],
    stack: &ChemicalStack,
    flags: FilterFlags,
) -> bool {
    for matcher in matchers {
        if matcher.match_chemical(stack, flags) {
            return flags.whitelist;
        }
    }
    !flags.whitelist
}

/// Outcome of a Chemical Module Mk1/Mk2 execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferOutcome {
    Transferred(ChemicalStack),
    BlockedByRegulation,
    BlockedByRadiation,
    BlockedByFilter,
    NothingToTransfer,
}

impl TransferOutcome {
    pub fn transferred_amount(&self) -> u64 {
        match self {
            Self::Transferred(s) => s.amount,
            _ => 0,
        }
    }

    pub fn succeeded(&self) -> bool {
        matches!(self, Self::Transferred(s) if !s.is_empty())
    }
}

/// Full execution of `ChemicalModule1.Compiled.doTransfer`.
#[allow(clippy::too_many_arguments)]
pub fn execute_chemical_module(
    config: MrConfig,
    settings: ChemicalSettings,
    regulation_amount: u64,
    upgrade_count: u32,
    filter_matchers: &[ChemicalFilter],
    filter_flags: FilterFlags,
    router_buffer: &mut ChemicalHandler,
    external_tank: &mut ChemicalHandler,
) -> TransferOutcome {
    let (src, dst) = match settings.direction {
        TransferDirection::ToRouter => (external_tank, router_buffer),
        TransferDirection::FromRouter => (router_buffer, external_tank),
    };

    if regulation_amount > 0 {
        match settings.direction {
            TransferDirection::ToRouter => {
                if check_chemical_in_tank(src, settings.regulate_absolute) <= regulation_amount {
                    return TransferOutcome::BlockedByRegulation;
                }
            }
            TransferDirection::FromRouter => {
                if check_chemical_in_tank(dst, settings.regulate_absolute) >= regulation_amount {
                    return TransferOutcome::BlockedByRegulation;
                }
            }
        }
    }

    let router_max = get_router_max_transfer(config, upgrade_count);
    let max_transfer = u64::from(settings.effective_max_transfer(router_max));

    let sim = try_chemical_transfer(src, dst, max_transfer, false);
    if sim.is_empty() {
        return TransferOutcome::NothingToTransfer;
    }
    if sim.radioactive && !config.radiation_transfer {
        return TransferOutcome::BlockedByRadiation;
    }
    if !test_chemical_filter(filter_matchers, &sim, filter_flags) {
        return TransferOutcome::BlockedByFilter;
    }

    let moved = try_chemical_transfer(src, dst, sim.amount, true);
    if moved.is_empty() {
        TransferOutcome::NothingToTransfer
    } else {
        TransferOutcome::Transferred(moved)
    }
}

/// A refillable inventory slot entry for `execute_refill_module`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefillSlot {
    pub item_id: String,
    pub handler: Option<ChemicalHandler>,
}

/// Outcome of a `ChemicalRefillModule.Compiled.execute` pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefillOutcome {
    pub total_transferred: u64,
    pub slots_refilled: usize,
    pub blocked_by_dimension: bool,
    pub blocked_by_radiation: bool,
}

/// Full execution of `ChemicalRefillModule.Compiled.execute`.
///
/// Shares one transfer budget (`get_router_max_transfer`) across matching slots
/// in the selected `RefillSection`, respecting dimension blacklists and radiation config.
///
/// Note on upstream 1.2.0 parity: the Java bytecode subtracts `(sim - transferred)` from
/// the remaining budget (always 0 when the full simulated amount transfers) and always
/// returns `false` from `execute()`. This port intentionally subtracts `moved.amount`
/// to enforce the shared per-operation budget and reports exact `RefillOutcome` counts.
#[allow(clippy::too_many_arguments)]
pub fn execute_refill_module(
    config: MrConfig,
    upgrade_count: u32,
    section: RefillSection,
    router_dim: &str,
    player_dim: &str,
    dim_blacklist: &[&str],
    router_buffer: &mut ChemicalHandler,
    section_slots: &mut [RefillSlot],
    item_allows: impl Fn(&str) -> bool,
) -> RefillOutcome {
    if dim_blacklist.contains(&router_dim) || dim_blacklist.contains(&player_dim) {
        return RefillOutcome {
            total_transferred: 0,
            slots_refilled: 0,
            blocked_by_dimension: true,
            blocked_by_radiation: false,
        };
    }

    let mut remaining = u64::from(get_router_max_transfer(config, upgrade_count));
    let mut total_transferred = 0u64;
    let mut slots_refilled = 0usize;
    let mut blocked_by_radiation = false;

    let (start, end) = section.slot_range();
    let end = end.min(section_slots.len());
    let start = start.min(end);

    for slot in &mut section_slots[start..end] {
        if remaining == 0 {
            break;
        }
        if slot.item_id.is_empty() || !item_allows(&slot.item_id) {
            continue;
        }
        let Some(target) = slot.handler.as_mut() else {
            continue;
        };
        let sim = try_chemical_transfer(router_buffer, target, remaining, false);
        if sim.is_empty() {
            continue;
        }
        if sim.radioactive && !config.radiation_transfer {
            blocked_by_radiation = true;
            continue;
        }
        let moved = try_chemical_transfer(router_buffer, target, sim.amount, true);
        if !moved.is_empty() {
            remaining = remaining.saturating_sub(moved.amount);
            total_transferred += moved.amount;
            slots_refilled += 1;
        }
    }

    RefillOutcome {
        total_transferred,
        slots_refilled,
        blocked_by_dimension: false,
        blocked_by_radiation,
    }
}
