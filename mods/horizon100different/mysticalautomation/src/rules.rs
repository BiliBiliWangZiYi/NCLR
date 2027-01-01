//! Pure domain rules for Mystical Automation (zero Horizon types; unit-tested in `tests/logic`).
//!
//! All constants, slot indices, upgrade multipliers, energy math, scan geometry, and machine
//! state machines match `MysticalAutomation-1.21.1-1.0.8.jar` and Mystical Agriculture's
//! `MachineUpgradeTier` (`MysticalAgriculture-1.21.1-8.0.29.jar`).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "mysticalautomation";

/// Fuel burn time (ticks) to FE multiplier shared by all 7 machines.
pub const FUEL_TICK_MULTIPLIER: i32 = 20;

/// Base internal FE buffer capacity shared by all 7 machines.
pub const BASE_FUEL_CAPACITY: i32 = 80_000;

/// Maximum FE accepted per tick from external cables (equal to max upgraded usage margin).
pub const MAX_ENERGY_RECEIVE: i32 = 4_000;

/// Fertilizer base scan range radius (1 -> 3x3 area).
pub const FERTILIZER_BASE_RANGE: i32 = 1;

/// Fertilizer energy cost per scanned empty/non-growable block.
pub const FERTILIZER_SCAN_FUEL_USAGE: i32 = 10;

/// Number of essences consumed per Infuser operation.
pub const INFUSER_INPUT_COUNT: u32 = 4;

/// Maximum Enchanternator selectable enchantment level.
pub const ENCHANTERNATOR_MIN_LEVEL: i32 = 1;
pub const ENCHANTERNATOR_MAX_LEVEL: i32 = 5;

/// Validate a Horizon/Minecraft namespace or identifier string.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// All 7 machines added by Mystical Automation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MachineKind {
    Infuser,
    Crafter,
    Farmer,
    Fertilizer,
    Enchanternator,
    InfusionAltarnator,
    AwakeningAltarnator,
}

impl MachineKind {
    pub const ALL: [Self; 7] = [
        Self::Infuser,
        Self::Crafter,
        Self::Farmer,
        Self::Fertilizer,
        Self::Enchanternator,
        Self::InfusionAltarnator,
        Self::AwakeningAltarnator,
    ];

    /// Short path name (e.g. `"farmer"`).
    pub const fn path(self) -> &'static str {
        match self {
            Self::Infuser => "infuser",
            Self::Crafter => "crafter",
            Self::Farmer => "farmer",
            Self::Fertilizer => "fertilizer",
            Self::Enchanternator => "enchanternator",
            Self::InfusionAltarnator => "infusion_altarnator",
            Self::AwakeningAltarnator => "awakening_altarnator",
        }
    }

    /// Namespaced block/item/menu id (e.g. `"mysticalautomation:farmer"`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Infuser => "mysticalautomation:infuser",
            Self::Crafter => "mysticalautomation:crafter",
            Self::Farmer => "mysticalautomation:farmer",
            Self::Fertilizer => "mysticalautomation:fertilizer",
            Self::Enchanternator => "mysticalautomation:enchanternator",
            Self::InfusionAltarnator => "mysticalautomation:infusion_altarnator",
            Self::AwakeningAltarnator => "mysticalautomation:awakening_altarnator",
        }
    }

    /// Look up machine kind by full id or bare path.
    pub fn parse(s: &str) -> Option<Self> {
        let bare = s.strip_prefix("mysticalautomation:").unwrap_or(s);
        Self::ALL.into_iter().find(|k| k.path() == bare)
    }

    /// Base operation time in ticks (unupgraded).
    pub const fn base_operation_time(self) -> i32 {
        match self {
            Self::Infuser => 100,
            Self::Farmer => 800,
            Self::Crafter
            | Self::Fertilizer
            | Self::Enchanternator
            | Self::InfusionAltarnator
            | Self::AwakeningAltarnator => 200,
        }
    }

    /// Base FE consumed per active tick (unupgraded).
    pub const fn base_fuel_usage(self) -> i32 {
        match self {
            Self::Fertilizer => 40,
            Self::Infuser
            | Self::Crafter
            | Self::Farmer
            | Self::Enchanternator
            | Self::InfusionAltarnator
            | Self::AwakeningAltarnator => 20,
        }
    }

    /// Total container slot count (original slots + 1 upgrade slot at the end).
    pub const fn slot_count(self) -> usize {
        match self {
            Self::Infuser => 10,
            Self::Crafter => 12,
            Self::Farmer => 14,
            Self::Fertilizer => 10,
            Self::Enchanternator => 6,
            Self::InfusionAltarnator => 12,
            Self::AwakeningAltarnator => 12,
        }
    }

    /// Fuel slot index (matches original tile entity constant).
    pub const fn fuel_slot(self) -> usize {
        match self {
            Self::Infuser => 7,
            Self::Crafter | Self::InfusionAltarnator | Self::AwakeningAltarnator => 9,
            Self::Farmer | Self::Enchanternator => 3,
            Self::Fertilizer => 8,
        }
    }

    /// Upgrade slot index (appended after original inventory slots).
    pub const fn upgrade_slot(self) -> usize {
        self.slot_count() - 1
    }

    /// Primary input slot indices.
    pub const fn input_slots(self) -> &'static [usize] {
        match self {
            Self::Infuser => &[1, 2, 3, 4, 5, 6],
            Self::Crafter | Self::InfusionAltarnator | Self::AwakeningAltarnator => {
                &[0, 1, 2, 3, 4, 5, 6, 7, 8]
            }
            Self::Farmer => &[0, 1, 2],
            Self::Fertilizer => &[0, 1, 2, 3, 4, 5, 6, 7],
            Self::Enchanternator => &[0, 1, 2],
        }
    }

    /// Output slot indices.
    pub const fn output_slots(self) -> &'static [usize] {
        match self {
            Self::Infuser => &[8],
            Self::Crafter | Self::InfusionAltarnator | Self::AwakeningAltarnator => &[10],
            Self::Farmer => &[4, 5, 6, 7, 8, 9, 10, 11, 12],
            Self::Fertilizer => &[],
            Self::Enchanternator => &[4],
        }
    }

    /// Optional special slot (Infuser crystal slot = 0).
    pub const fn crystal_slot(self) -> Option<usize> {
        match self {
            Self::Infuser => Some(0),
            _ => None,
        }
    }

    /// Number of menu data slots synced to the client screen.
    pub const fn data_slot_count(self) -> usize {
        match self {
            Self::Infuser => 7,
            Self::Farmer => 7,
            Self::Fertilizer => 6,
            Self::Enchanternator => 6,
            Self::Crafter | Self::InfusionAltarnator | Self::AwakeningAltarnator => 5,
        }
    }

    /// Whether `slot` accepts a player-placed item (outputs never do).
    pub fn is_output_slot(self, slot: usize) -> bool {
        self.output_slots().contains(&slot)
    }

    /// Effective operation time for a given upgrade tier.
    pub fn operation_time(self, tier: UpgradeTier) -> i32 {
        tier.operation_time(self.base_operation_time())
    }

    /// Effective FE/tick usage for a given upgrade tier.
    pub fn fuel_usage(self, tier: UpgradeTier) -> i32 {
        tier.fuel_usage(self.base_fuel_usage())
    }

    /// Effective FE buffer capacity for a given upgrade tier.
    pub fn fuel_capacity(self, tier: UpgradeTier) -> i32 {
        tier.fuel_capacity(BASE_FUEL_CAPACITY)
    }
}

/// Mystical Agriculture machine upgrade tiers (`MachineUpgradeTier.class`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UpgradeTier {
    #[default]
    None,
    Inferium,
    Prudentium,
    Tertium,
    Imperium,
    Supremium,
    AwakenedSupremium,
}

impl UpgradeTier {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Inferium,
        Self::Prudentium,
        Self::Tertium,
        Self::Imperium,
        Self::Supremium,
        Self::AwakenedSupremium,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Inferium => "inferium",
            Self::Prudentium => "prudentium",
            Self::Tertium => "tertium",
            Self::Imperium => "imperium",
            Self::Supremium => "supremium",
            Self::AwakenedSupremium => "awakened_supremium",
        }
    }

    /// Multiplier applied to base operation time.
    pub const fn operation_time_multiplier(self) -> f64 {
        match self {
            Self::None => 1.0,
            Self::Inferium => 0.833,
            Self::Prudentium => 0.625,
            Self::Tertium => 0.4,
            Self::Imperium => 0.125,
            Self::Supremium => 0.025,
            Self::AwakenedSupremium => 0.005,
        }
    }

    /// Multiplier applied to base FE/tick usage.
    pub const fn fuel_usage_multiplier(self) -> f64 {
        match self {
            Self::None => 1.0,
            Self::Inferium => 2.0,
            Self::Prudentium => 4.0,
            Self::Tertium => 6.0,
            Self::Imperium => 16.0,
            Self::Supremium => 48.0,
            Self::AwakenedSupremium => 96.0,
        }
    }

    /// Multiplier applied to base FE buffer capacity.
    pub const fn fuel_capacity_multiplier(self) -> f64 {
        match self {
            Self::None => 1.0,
            Self::Inferium => 2.0,
            Self::Prudentium => 3.0,
            Self::Tertium => 4.0,
            Self::Imperium => 5.0,
            Self::Supremium => 6.0,
            Self::AwakenedSupremium => 7.0,
        }
    }

    /// Added scan radius for the Fertilizer.
    pub const fn added_range(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Inferium => 1,
            Self::Prudentium => 2,
            Self::Tertium => 3,
            Self::Imperium => 4,
            Self::Supremium => 5,
            Self::AwakenedSupremium => 6,
        }
    }

    /// Effective operation time (Java `(int)(base * mult)`, clamped to >= 1).
    pub fn operation_time(self, base: i32) -> i32 {
        ((f64::from(base) * self.operation_time_multiplier()) as i32).max(1)
    }

    /// Effective fuel usage per tick (`(int)(base * mult)`).
    pub fn fuel_usage(self, base: i32) -> i32 {
        ((f64::from(base) * self.fuel_usage_multiplier()) as i32).max(1)
    }

    /// Effective fuel capacity (`(int)(base * mult)`).
    pub fn fuel_capacity(self, base: i32) -> i32 {
        (f64::from(base) * self.fuel_capacity_multiplier()) as i32
    }

    /// Fertilizer square radius (`1 + added_range`).
    pub const fn fertilizer_range(self) -> i32 {
        FERTILIZER_BASE_RANGE + self.added_range()
    }

    /// Resolve a Mystical Agriculture machine upgrade item id to its tier.
    pub fn from_item_id(id: &str) -> Option<Self> {
        match id {
            "mysticalagriculture:inferium_machine_upgrade"
            | "mysticalagriculture:inferium_upgrade" => Some(Self::Inferium),
            "mysticalagriculture:prudentium_machine_upgrade"
            | "mysticalagriculture:prudentium_upgrade" => Some(Self::Prudentium),
            "mysticalagriculture:tertium_machine_upgrade"
            | "mysticalagriculture:tertium_upgrade" => Some(Self::Tertium),
            "mysticalagriculture:imperium_machine_upgrade"
            | "mysticalagriculture:imperium_upgrade" => Some(Self::Imperium),
            "mysticalagriculture:supremium_machine_upgrade"
            | "mysticalagriculture:supremium_upgrade" => Some(Self::Supremium),
            "mysticalagriculture:awakened_supremium_machine_upgrade"
            | "mysticalagriculture:awakened_supremium_upgrade" => Some(Self::AwakenedSupremium),
            _ => None,
        }
    }
}

/// Essence tiers used by the Infuser (`EssenceTier.class`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EssenceTier {
    Inferium = 0,
    Prudentium = 1,
    Tertium = 2,
    Imperium = 3,
    Supremium = 4,
    Insanium = 5,
}

impl EssenceTier {
    pub const ALL: [Self; 6] = [
        Self::Inferium,
        Self::Prudentium,
        Self::Tertium,
        Self::Imperium,
        Self::Supremium,
        Self::Insanium,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: usize) -> Option<Self> {
        if i < 6 { Some(Self::ALL[i]) } else { None }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Inferium => "Inferium",
            Self::Prudentium => "Prudentium",
            Self::Tertium => "Tertium",
            Self::Imperium => "Imperium",
            Self::Supremium => "Supremium",
            Self::Insanium => "Insanium",
        }
    }

    pub const fn item_id(self) -> &'static str {
        match self {
            Self::Inferium => "mysticalagriculture:inferium_essence",
            Self::Prudentium => "mysticalagriculture:prudentium_essence",
            Self::Tertium => "mysticalagriculture:tertium_essence",
            Self::Imperium => "mysticalagriculture:imperium_essence",
            Self::Supremium => "mysticalagriculture:supremium_essence",
            Self::Insanium => "mysticalagradditions:insanium_essence",
        }
    }

    /// Next higher essence tier (Infuser output).
    pub const fn next(self) -> Option<Self> {
        Self::from_index(self.index() + 1)
    }

    /// Look up tier from an essence item id.
    pub fn from_item_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.item_id() == id)
    }
}

/// Whether `item_id` is a Mystical Agriculture infusion crystal.
pub fn is_infusion_crystal(item_id: &str) -> bool {
    matches!(
        item_id,
        "mysticalagriculture:infusion_crystal"
            | "mysticalagriculture:master_infusion_crystal"
            | "mysticalagriculture:creative_infusion_crystal"
    )
}

/// Whether `item_id` is a reusable (non-consumed) infusion crystal.
pub fn is_reusable_crystal(item_id: &str) -> bool {
    matches!(
        item_id,
        "mysticalagriculture:master_infusion_crystal"
            | "mysticalagriculture:creative_infusion_crystal"
    )
}

/// Exact `InfuserTileEntity.getNextProgressingIndex()` algorithm.
///
/// `input_counts` holds stack sizes for input slots 0..6 (corresponding to container slots 1..=6).
/// Returns `(next_progressing_index, reset_progress)` where `None` means no slot is ready.
pub fn infuser_next_index(
    selected_index: usize,
    progressing_index: Option<usize>,
    progress: i32,
    input_counts: [u32; 6],
) -> (Option<usize>, bool) {
    let mut reset = false;
    if progress > 0 {
        if let Some(idx) = progressing_index
            && idx < 6
            && idx < selected_index
            && input_counts[idx] >= INFUSER_INPUT_COUNT
        {
            return (Some(idx), false);
        }
        reset = true;
    }
    let upper = selected_index.min(5);
    for idx in (0..upper).rev() {
        if input_counts[idx] >= INFUSER_INPUT_COUNT {
            return (Some(idx), reset);
        }
    }
    (None, reset)
}

/// Exact `InfuserTileEntity.tick()` output slot routing.
///
/// When producing the selected target tier (`progressing_index + 1 == selected_index`), routes
/// directly to output slot `8`; otherwise chains into the next essence tier's input slot
/// (`INPUT_SLOTS[progressing_index + 1]` = `2 + progressing_index`).
pub const fn infuser_output_slot(progressing_index: usize, selected_index: usize) -> usize {
    let next_idx = progressing_index + 1;
    if next_idx == selected_index || next_idx >= 6 {
        8
    } else {
        1 + next_idx
    }
}

/// Hit-test the 6 Infuser target tier buttons (GUI-local pixels).
/// Returns menu button id `0..=5` (`EssenceTier` index).
pub fn infuser_button_hit(x: f32, y: f32) -> Option<i32> {
    if !(43.0..=51.0).contains(&y) {
        return None;
    }
    for i in 0..6 {
        let bx = 28.0 + (i as f32) * 18.0;
        if x >= bx && x <= bx + 12.0 {
            return Some(i);
        }
    }
    None
}

/// Menu button IDs for the Enchanternator level `-` / `+` controls.
pub const ENCHANTERNATOR_BTN_DEC: i32 = 10;
pub const ENCHANTERNATOR_BTN_INC: i32 = 11;

/// Hit-test the Enchanternator `-` / `+` buttons (GUI-local pixels).
pub fn enchanternator_button_hit(x: f32, y: f32) -> Option<i32> {
    if !(51.0..=62.0).contains(&y) {
        return None;
    }
    if (88.0..=100.0).contains(&x) {
        return Some(ENCHANTERNATOR_BTN_DEC);
    }
    if (104.0..=116.0).contains(&x) {
        return Some(ENCHANTERNATOR_BTN_INC);
    }
    None
}

/// Horizontal facing direction for machine blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Facing {
    #[default]
    North,
    South,
    East,
    West,
}

impl Facing {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "east" => Some(Self::East),
            "west" => Some(Self::West),
            _ => None,
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
        }
    }

    /// Face toward the player when placed (`opposite` of look direction, defaulting to `North`).
    pub fn for_placement(look_dir: &str) -> Self {
        Self::parse(look_dir).map(Self::opposite).unwrap_or(Self::North)
    }

    /// Convert Minecraft player yaw (degrees) into the horizontal direction the placed machine faces
    /// (facing back toward the player, matching `context.getHorizontalDirection().getOpposite()`).
    pub fn from_player_yaw(yaw: f32) -> Self {
        let sector = ((yaw as f64 / 90.0) + 0.5).floor() as i64;
        match sector.rem_euclid(4) {
            0 => Self::North, // player faces south -> machine faces north
            1 => Self::East,  // player faces west  -> machine faces east
            2 => Self::South, // player faces north -> machine faces south
            _ => Self::West,  // player faces east  -> machine faces west
        }
    }

    /// Unit step `(dx, dz)` for this direction.
    pub const fn step(self) -> (i32, i32) {
        match self {
            Self::North => (0, -1),
            Self::South => (0, 1),
            Self::East => (1, 0),
            Self::West => (-1, 0),
        }
    }
}

/// Exact `FertilizerTileEntity.findNextPosition(Direction)` scan geometry.
///
/// Advances `last_scan_index` modulo `(2 * range + 1)^2` and returns the next world coordinate.
pub fn fertilizer_next_position(
    origin: [i32; 3],
    facing: Facing,
    tier: UpgradeTier,
    last_scan_index: i32,
) -> (i32, [i32; 3]) {
    let range = tier.fertilizer_range();
    let side = range * 2 + 1;
    let total = side * side;
    let next = if last_scan_index + 1 >= total || last_scan_index < -1 {
        0
    } else {
        last_scan_index + 1
    };
    let dx = (next % side) - range;
    let dz = (next / side) - range;
    let (fx, fz) = facing.step();
    let cx = origin[0] + fx * (range + 1);
    let cy = origin[1];
    let cz = origin[2] + fz * (range + 1);
    let pos = match facing {
        Facing::North => [cx + dx, cy, cz - dz],
        Facing::South => [cx - dx, cy, cz + dz],
        Facing::East => [cx + dz, cy, cz + dx],
        Facing::West => [cx - dz, cy, cz - dx],
    };
    (next, pos)
}

/// Total number of blocks in the Fertilizer's scan square.
pub const fn fertilizer_area_side(tier: UpgradeTier) -> i32 {
    tier.fertilizer_range() * 2 + 1
}

/// Solid-fuel + internal FE energy buffer matching all 7 tile entities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnergyBuffer {
    pub energy: i32,
    pub max_energy: i32,
    pub fuel_left: i32,
    pub fuel_item_value: i32,
}

impl EnergyBuffer {
    pub const fn new(max_energy: i32) -> Self {
        Self {
            energy: 0,
            max_energy,
            fuel_left: 0,
            fuel_item_value: 0,
        }
    }

    /// Resize buffer when machine upgrade tier changes (clamping stored energy if shrunk).
    pub fn set_capacity(&mut self, max_energy: i32) {
        self.max_energy = max_energy.max(1);
        if self.energy > self.max_energy {
            self.energy = self.max_energy;
        }
    }

    /// Run one solid-fuel charging step.
    ///
    /// Returns `true` if one fuel item should be consumed from the fuel slot.
    pub fn charge_from_fuel(&mut self, available_burn_ticks: i32, fuel_usage_per_tick: i32) -> bool {
        let mut consumed = false;
        if self.energy < self.max_energy {
            if self.fuel_left <= 0 && available_burn_ticks > 0 {
                let value = available_burn_ticks.saturating_mul(FUEL_TICK_MULTIPLIER);
                self.fuel_item_value = value;
                self.fuel_left = value;
                consumed = true;
            }
            if self.fuel_left > 0 {
                let max_transfer = fuel_usage_per_tick.saturating_mul(2);
                let room = self.max_energy.saturating_sub(self.energy);
                let transfer = self.fuel_left.min(max_transfer).min(room);
                self.energy += transfer;
                self.fuel_left -= transfer;
                if self.fuel_left <= 0 {
                    self.fuel_left = 0;
                    self.fuel_item_value = 0;
                }
            }
        }
        consumed
    }

    /// Attempt to extract `amount` FE. Returns `true` if enough energy was present.
    pub fn consume(&mut self, amount: i32) -> bool {
        if self.energy >= amount {
            self.energy -= amount;
            true
        } else {
            false
        }
    }

    /// Scaled fuel burn bar (0..=1000 for menu data slot).
    pub fn fuel_permille(self) -> i32 {
        if self.fuel_item_value <= 0 {
            0
        } else {
            ((i64::from(self.fuel_left) * 1000) / i64::from(self.fuel_item_value)).clamp(0, 1000) as i32
        }
    }

    /// Scaled energy bar (0..=1000 for menu data slot).
    pub fn energy_permille(self) -> i32 {
        if self.max_energy <= 0 {
            0
        } else {
            ((i64::from(self.energy) * 1000) / i64::from(self.max_energy)).clamp(0, 1000) as i32
        }
    }
}

/// Vanilla solid-fuel burn times in ticks (subset of MC furnace fuels; used when host has no query).
pub fn solid_fuel_burn_time(item_id: &str) -> i32 {
    match item_id {
        "minecraft:lava_bucket" => 20_000,
        "minecraft:coal_block" => 16_000,
        "minecraft:dried_kelp_block" => 4_000,
        "minecraft:blaze_rod" => 2_400,
        "minecraft:coal" | "minecraft:charcoal" => 1_600,
        "minecraft:bamboo_mosaic" => 300,
        "minecraft:stick" | "minecraft:bowl" | "minecraft:bamboo" => 100,
        "minecraft:scaffold" | "minecraft:scaffolding" => 50,
        id if id.ends_with("_planks")
            || id.ends_with("_log")
            || id.ends_with("_wood")
            || id.ends_with("_stem")
            || id.ends_with("_hyphae")
            || id.ends_with("_fence")
            || id.ends_with("_fence_gate")
            || id.ends_with("_stairs")
            || id.ends_with("_trapdoor")
            || id.ends_with("_door")
            || id.ends_with("_sign")
            || id.ends_with("_hanging_sign") =>
        {
            300
        }
        id if id.ends_with("_slab") => 150,
        id if id.ends_with("_sapling") || id.ends_with("_wool") || id.ends_with("_carpet") => 100,
        id if id == "mysticalagriculture:inferium_coal" => 2_400,
        id if id == "mysticalagriculture:prudentium_coal" => 4_800,
        id if id == "mysticalagriculture:tertium_coal" => 9_600,
        id if id == "mysticalagriculture:imperium_coal" => 19_200,
        id if id == "mysticalagriculture:supremium_coal" => 38_400,
        id if id == "mysticalagradditions:insanium_coal" => 76_800,
        _ => 0,
    }
}

/// One chance-weighted output of a `mysticalautomation:farmer` recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct FarmerResult {
    pub item_id: String,
    pub count: u32,
    pub chance: f64,
}

/// Parsed `mysticalautomation:farmer` recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct FarmerRecipeData {
    pub seeds: Vec<String>,
    pub soil: Vec<String>,
    pub crux: Vec<String>,
    pub stages: i32,
    pub results: Vec<FarmerResult>,
}

impl FarmerRecipeData {
    /// Whether `(seed_id, soil_id, crux_id)` matches this recipe.
    pub fn matches(&self, seed_id: &str, soil_id: &str, crux_id: Option<&str>) -> bool {
        let seed_ok = self.seeds.iter().any(|s| s == seed_id);
        let soil_ok = self.soil.iter().any(|s| s == soil_id);
        let crux_ok = if self.crux.is_empty() {
            true
        } else {
            crux_id.is_some_and(|c| self.crux.iter().any(|x| x == c))
        };
        seed_ok && soil_ok && crux_ok
    }

    /// Total operation ticks required to complete all stages.
    pub fn total_operation_time(&self, tier: UpgradeTier) -> i32 {
        let per_stage = MachineKind::Farmer.operation_time(tier);
        per_stage.saturating_mul(self.stages.max(1))
    }

    /// Roll outputs deterministically using an xorshift64 stream seeded by `rng_state`.
    pub fn roll_results(&self, rng_state: &mut u64) -> Vec<(String, u32)> {
        let mut out = Vec::new();
        for res in &self.results {
            let hit = if res.chance >= 1.0 {
                true
            } else if res.chance <= 0.0 {
                false
            } else {
                let sample = next_unit_f64(rng_state);
                sample < res.chance
            };
            if hit && res.count > 0 {
                out.push((res.item_id.clone(), res.count));
            }
        }
        out
    }
}

/// Deterministic xorshift64 step returning a float in `[0.0, 1.0)`.
pub fn next_unit_f64(state: &mut u64) -> f64 {
    let mut x = if *state == 0 { 0x9E37_79B9_7F4A_7C15 } else { *state };
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    ((x >> 11) as f64) / ((1u64 << 53) as f64)
}

/// Find the first matching Farmer recipe.
pub fn find_farmer_recipe<'a>(
    recipes: &'a [FarmerRecipeData],
    seed_id: &str,
    soil_id: &str,
    crux_id: Option<&str>,
) -> Option<&'a FarmerRecipeData> {
    recipes.iter().find(|r| r.matches(seed_id, soil_id, crux_id))
}

/// Farmer stage/total progress tracker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FarmerProgress {
    pub progress: i32,
    pub stage_progress: i32,
    pub stages: i32,
}

impl FarmerProgress {
    pub fn reset(&mut self) {
        self.progress = 0;
        self.stage_progress = 0;
        self.stages = 0;
    }

    /// Advance by one tick given `op_time` (per stage) and `stages` (recipe total).
    /// Returns `true` when the full harvest completes.
    pub fn tick(&mut self, op_time: i32, recipe_stages: i32) -> bool {
        let total_stages = recipe_stages.max(1);
        let op = op_time.max(1);
        self.stages = total_stages;
        self.progress += 1;
        self.stage_progress += 1;
        if self.stage_progress >= op {
            self.stage_progress = 0;
        }
        if self.progress >= op.saturating_mul(total_stages) {
            self.progress = 0;
            self.stage_progress = 0;
            true
        } else {
            false
        }
    }

    /// Current 1-based stage being grown (clamped to `1..=stages`).
    pub fn current_stage(self, op_time: i32) -> i32 {
        if self.stages <= 0 {
            return 0;
        }
        let op = op_time.max(1);
        ((self.progress / op) + 1).clamp(1, self.stages)
    }
}

/// Machine status code synced to the client UI (maps to `gui.mysticalautomation.status.*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MachineStatus {
    #[default]
    Idle = 0,
    Running = 1,
    NoFuel = 2,
    NoRecipe = 3,
    NoCrystal = 4,
    OutputFull = 5,
    Scanning = 6,
    RedstonePaused = 7,
    Disabled = 8,
}

impl MachineStatus {
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Running,
            2 => Self::NoFuel,
            3 => Self::NoRecipe,
            4 => Self::NoCrystal,
            5 => Self::OutputFull,
            6 => Self::Scanning,
            7 => Self::RedstonePaused,
            8 => Self::Disabled,
            _ => Self::Idle,
        }
    }

    pub const fn lang_key(self) -> &'static str {
        match self {
            Self::Idle => "gui.mysticalautomation.status.idle",
            Self::Running => "gui.mysticalautomation.status.running",
            Self::NoFuel => "gui.mysticalautomation.status.no_fuel",
            Self::NoRecipe => "gui.mysticalautomation.status.no_recipe",
            Self::NoCrystal => "gui.mysticalautomation.status.no_crystal",
            Self::OutputFull => "gui.mysticalautomation.status.output_full",
            Self::Scanning => "gui.mysticalautomation.status.scanning",
            Self::RedstonePaused => "gui.mysticalautomation.status.redstone",
            Self::Disabled => "gui.mysticalautomation.status.disabled",
        }
    }
}

/// Clamp Enchanternator selectable level into `1..=5` (display helper).
pub fn clamp_enchanternator_level(level: i32) -> i32 {
    level.clamp(ENCHANTERNATOR_MIN_LEVEL, ENCHANTERNATOR_MAX_LEVEL)
}

/// Clamp Enchanternator selectable level into `0..=5` (`0` = disabled, matching upstream Java).
pub fn clamp_enchanternator_level_with_off(level: i32) -> i32 {
    level.clamp(0, ENCHANTERNATOR_MAX_LEVEL)
}

/// Clamp Infuser target essence index into `0..=5`.
pub fn clamp_infuser_index(idx: i32) -> usize {
    idx.clamp(0, 5) as usize
}

/// Upstream `ModConfigs.java` (`mysticalautomation-common.toml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineConfig {
    pub enabled: [bool; 7],
    pub farmer_dynamic_mystical_agriculture_recipes: bool,
}

impl Default for MachineConfig {
    fn default() -> Self {
        Self {
            enabled: [true; 7],
            farmer_dynamic_mystical_agriculture_recipes: true,
        }
    }
}

impl MachineConfig {
    pub const FILE_NAME: &'static str = "mysticalautomation-common.toml";

    const fn kind_index(kind: MachineKind) -> usize {
        match kind {
            MachineKind::Infuser => 0,
            MachineKind::Crafter => 1,
            MachineKind::Farmer => 2,
            MachineKind::Fertilizer => 3,
            MachineKind::Enchanternator => 4,
            MachineKind::InfusionAltarnator => 5,
            MachineKind::AwakeningAltarnator => 6,
        }
    }

    const fn section_name(kind: MachineKind) -> &'static str {
        match kind {
            MachineKind::Infuser => "Machines.Infuser",
            MachineKind::Crafter => "Machines.Crafter",
            MachineKind::Farmer => "Machines.Farmer",
            MachineKind::Fertilizer => "Machines.Fertilizer",
            MachineKind::Enchanternator => "Machines.Enchanternator",
            MachineKind::InfusionAltarnator => "Machines.Infusion Altarnator",
            MachineKind::AwakeningAltarnator => "Machines.Awakening Altarnator",
        }
    }

    pub fn is_enabled(&self, kind: MachineKind) -> bool {
        self.enabled[Self::kind_index(kind)]
    }

    pub fn set_enabled(&mut self, kind: MachineKind, value: bool) {
        self.enabled[Self::kind_index(kind)] = value;
    }

    pub fn default_toml() -> String {
        Self::default().to_toml()
    }

    pub fn to_toml(&self) -> String {
        let mut out = String::from("# Mystical Automation common configuration\n");
        for kind in MachineKind::ALL {
            let section = Self::section_name(kind);
            let en = self.is_enabled(kind);
            out.push_str(&format!("\n[{section}]\nenabled = {en}\n"));
            if kind == MachineKind::Farmer {
                out.push_str(&format!(
                    "dynamicMysticalAgricultureRecipes = {}\n",
                    self.farmer_dynamic_mystical_agriculture_recipes
                ));
            }
        }
        out
    }

    /// Minimal deterministic TOML parser for `mysticalautomation-common.toml`.
    pub fn parse_toml(text: &str) -> Self {
        let mut cfg = Self::default();
        let mut section = String::new();
        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = rest.trim().trim_matches('"').to_string();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = match v.trim() {
                "true" => true,
                "false" => false,
                _ => continue,
            };
            match (section.as_str(), key) {
                ("Machines.Infuser", "enabled") => cfg.set_enabled(MachineKind::Infuser, val),
                ("Machines.Crafter", "enabled") => cfg.set_enabled(MachineKind::Crafter, val),
                ("Machines.Farmer", "enabled") => cfg.set_enabled(MachineKind::Farmer, val),
                ("Machines.Farmer", "dynamicMysticalAgricultureRecipes") => {
                    cfg.farmer_dynamic_mystical_agriculture_recipes = val;
                }
                ("Machines.Fertilizer", "enabled") => cfg.set_enabled(MachineKind::Fertilizer, val),
                ("Machines.Enchanternator", "enabled") => {
                    cfg.set_enabled(MachineKind::Enchanternator, val);
                }
                ("Machines.Infusion Altarnator", "enabled") => {
                    cfg.set_enabled(MachineKind::InfusionAltarnator, val);
                }
                ("Machines.Awakening Altarnator", "enabled") => {
                    cfg.set_enabled(MachineKind::AwakeningAltarnator, val);
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn summary(&self) -> String {
        let flags: Vec<String> = MachineKind::ALL
            .iter()
            .map(|&k| format!("{}={}", k.path(), if self.is_enabled(k) { "on" } else { "off" }))
            .collect();
        format!(
            "Config ({}): {}, dynamicMA={}",
            Self::FILE_NAME,
            flags.join(", "),
            self.farmer_dynamic_mystical_agriculture_recipes
        )
    }
}

/// Overlay keys for cross-mod recipes gated on optional dependencies.
pub fn optional_recipe_keys(has_mystical_agriculture: bool, has_mystical_agradditions: bool) -> Vec<&'static str> {
    if !has_mystical_agriculture {
        return Vec::new();
    }
    let mut keys = vec![
        "recipe/mysticalautomation:awakening_altarnator",
        "recipe/mysticalautomation:crafter",
        "recipe/mysticalautomation:enchanternator",
        "recipe/mysticalautomation:farmer",
        "recipe/mysticalautomation:fertilizer",
        "recipe/mysticalautomation:infuser",
        "recipe/mysticalautomation:infusion_altarnator",
        "recipe/mysticalautomation:farmer/inferium_seeds_tier_0",
        "recipe/mysticalautomation:farmer/inferium_seeds_tier_1",
        "recipe/mysticalautomation:farmer/inferium_seeds_tier_2",
        "recipe/mysticalautomation:farmer/inferium_seeds_tier_3",
        "recipe/mysticalautomation:farmer/inferium_seeds_tier_4",
        "recipe/mysticalautomation:farmer/inferium_seeds_tier_5",
    ];
    if has_mystical_agradditions {
        keys.push("recipe/mysticalautomation:farmer/inferium_seeds_tier_6");
    }
    keys
}

/// Vanilla crop max age lookup for Fertilizer growth stepping.
pub fn vanilla_crop_max_age(block_id: &str) -> Option<i32> {
    match block_id {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" | "minecraft:melon_stem"
        | "minecraft:pumpkin_stem" => Some(7),
        "minecraft:beetroots" | "minecraft:nether_wart" | "minecraft:sweet_berry_bush" => Some(3),
        "minecraft:cocoa" => Some(2),
        "minecraft:torchflower_crop" => Some(1),
        _ => None,
    }
}

/// Check if an item id can act as a Fertilizer input (when tag lookup is unavailable in tests).
pub fn is_known_fertilizer(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:bone_meal"
            | "mysticalagriculture:fertilized_essence"
            | "mysticalagriculture:mystical_fertilizer"
    )
}
