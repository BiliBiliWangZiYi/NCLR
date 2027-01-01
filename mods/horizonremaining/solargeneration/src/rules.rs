//! Pure domain rules for SolarGeneration (zero Horizon types; unit-tested in tests/logic).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "solargeneration";

/// Block entity NBT key storing panel energy (`SolarPanelBlockEntity.saveAdditional`).
pub const ENERGY_NBT_KEY: &str = "energy";

/// Key inside `minecraft:custom_data` storing item energy (mirrors `solargeneration:energy`).
pub const ITEM_ENERGY_KEY: &str = "solargeneration:energy";

/// Block entity NBT keys tracking last synced values to suppress no-op dirtying.
pub const LAST_ENERGY_NBT_KEY: &str = "last_energy";
pub const LAST_PRODUCTION_NBT_KEY: &str = "last_production";

/// Equipment slot index for the player's head armor slot in Horizon `inventory_tick` / `ItemPlace::PlayerSlot`.
pub const HEAD_ARMOR_SLOT: i32 = 103;

/// Other armor slot indices charged first by `SolarHelmet.sendEnergy` (feet, legs, chest).
pub const OTHER_ARMOR_SLOTS: [i32; 3] = [100, 101, 102];

/// Main inventory slot range charged after armor slots by `SolarHelmet.sendEnergy`.
pub const MAIN_INVENTORY_SLOTS: core::ops::Range<i32> = 0..36;

/// All standalone crafting component item paths (excluding tier items).
pub const COMPONENT_ITEMS: [&str; 2] = ["lapis_shard", "photovoltaic_cell"];

/// Armor material tier matching `SolarPanelLevel.getArmorMaterial()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArmorTier {
    Iron,
    Diamond,
    Netherite,
}

impl ArmorTier {
    /// Vanilla helmet item template used to inherit armor stats, toughness, durability & equippable slot.
    pub const fn helmet_template(self) -> &'static str {
        match self {
            Self::Iron => "minecraft:iron_helmet",
            Self::Diamond => "minecraft:diamond_helmet",
            Self::Netherite => "minecraft:netherite_helmet",
        }
    }

    /// Vanilla equip sound event matching the armor material.
    pub const fn equip_sound(self) -> &'static str {
        match self {
            Self::Iron => "minecraft:item.armor.equip_iron",
            Self::Diamond => "minecraft:item.armor.equip_diamond",
            Self::Netherite => "minecraft:item.armor.equip_netherite",
        }
    }

    /// Display name of the armor tier.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Iron => "Iron",
            Self::Diamond => "Diamond",
            Self::Netherite => "Netherite",
        }
    }
}

/// All 7 SolarGeneration tiers, in exact upstream enum ordinal order (`SolarPanelLevel.java`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SolarPanelLevel {
    Leadstone = 0,
    Hardened = 1,
    Redstone = 2,
    Signalum = 3,
    Resonant = 4,
    Advanced = 5,
    Ultimate = 6,
}

impl SolarPanelLevel {
    /// All tiers ordered from lowest (`Leadstone`) to highest (`Ultimate`).
    pub const ALL: [Self; 7] = [
        Self::Leadstone,
        Self::Hardened,
        Self::Redstone,
        Self::Signalum,
        Self::Resonant,
        Self::Advanced,
        Self::Ultimate,
    ];

    /// Zero-based enum ordinal (`0..=6`).
    pub const fn ordinal(self) -> u32 {
        self as u32
    }

    /// Lowercase tier suffix (`"leadstone"`, `"hardened"`, etc.).
    pub const fn tier_name(self) -> &'static str {
        match self {
            Self::Leadstone => "leadstone",
            Self::Hardened => "hardened",
            Self::Redstone => "redstone",
            Self::Signalum => "signalum",
            Self::Resonant => "resonant",
            Self::Advanced => "advanced",
            Self::Ultimate => "ultimate",
        }
    }

    /// Human-readable display name for the solar panel block.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Leadstone => "Leadstone Solar Panel",
            Self::Hardened => "Hardened Solar Panel",
            Self::Redstone => "Redstone Solar Panel",
            Self::Signalum => "Signalum Solar Panel",
            Self::Resonant => "Resonant Solar Panel",
            Self::Advanced => "Advanced Solar Panel",
            Self::Ultimate => "Ultimate Solar Panel",
        }
    }

    /// Unprefixed panel block/item/BE path (`"solar_panel_leadstone"`, etc.).
    pub const fn panel_path(self) -> &'static str {
        match self {
            Self::Leadstone => "solar_panel_leadstone",
            Self::Hardened => "solar_panel_hardened",
            Self::Redstone => "solar_panel_redstone",
            Self::Signalum => "solar_panel_signalum",
            Self::Resonant => "solar_panel_resonant",
            Self::Advanced => "solar_panel_advanced",
            Self::Ultimate => "solar_panel_ultimate",
        }
    }

    /// Full namespaced panel block/item/BE id (`"solargeneration:solar_panel_leadstone"`, etc.).
    pub const fn panel_id(self) -> &'static str {
        match self {
            Self::Leadstone => "solargeneration:solar_panel_leadstone",
            Self::Hardened => "solargeneration:solar_panel_hardened",
            Self::Redstone => "solargeneration:solar_panel_redstone",
            Self::Signalum => "solargeneration:solar_panel_signalum",
            Self::Resonant => "solargeneration:solar_panel_resonant",
            Self::Advanced => "solargeneration:solar_panel_advanced",
            Self::Ultimate => "solargeneration:solar_panel_ultimate",
        }
    }

    /// Unprefixed helmet item path (`"solar_helmet_leadstone"`, etc.).
    pub const fn helmet_path(self) -> &'static str {
        match self {
            Self::Leadstone => "solar_helmet_leadstone",
            Self::Hardened => "solar_helmet_hardened",
            Self::Redstone => "solar_helmet_redstone",
            Self::Signalum => "solar_helmet_signalum",
            Self::Resonant => "solar_helmet_resonant",
            Self::Advanced => "solar_helmet_advanced",
            Self::Ultimate => "solar_helmet_ultimate",
        }
    }

    /// Full namespaced helmet item id (`"solargeneration:solar_helmet_leadstone"`, etc.).
    pub const fn helmet_id(self) -> &'static str {
        match self {
            Self::Leadstone => "solargeneration:solar_helmet_leadstone",
            Self::Hardened => "solargeneration:solar_helmet_hardened",
            Self::Redstone => "solargeneration:solar_helmet_redstone",
            Self::Signalum => "solargeneration:solar_helmet_signalum",
            Self::Resonant => "solargeneration:solar_helmet_resonant",
            Self::Advanced => "solargeneration:solar_helmet_advanced",
            Self::Ultimate => "solargeneration:solar_helmet_ultimate",
        }
    }

    /// Unprefixed core item path (`"solar_core_leadstone"`, etc.).
    pub const fn core_path(self) -> &'static str {
        match self {
            Self::Leadstone => "solar_core_leadstone",
            Self::Hardened => "solar_core_hardened",
            Self::Redstone => "solar_core_redstone",
            Self::Signalum => "solar_core_signalum",
            Self::Resonant => "solar_core_resonant",
            Self::Advanced => "solar_core_advanced",
            Self::Ultimate => "solar_core_ultimate",
        }
    }

    /// Full namespaced core item id (`"solargeneration:solar_core_leadstone"`, etc.).
    pub const fn core_id(self) -> &'static str {
        match self {
            Self::Leadstone => "solargeneration:solar_core_leadstone",
            Self::Hardened => "solargeneration:solar_core_hardened",
            Self::Redstone => "solargeneration:solar_core_redstone",
            Self::Signalum => "solargeneration:solar_core_signalum",
            Self::Resonant => "solargeneration:solar_core_resonant",
            Self::Advanced => "solargeneration:solar_core_advanced",
            Self::Ultimate => "solargeneration:solar_core_ultimate",
        }
    }

    /// Armor material matching `SolarPanelLevel.getArmorMaterial()`.
    pub const fn armor_tier(self) -> ArmorTier {
        match self {
            Self::Leadstone | Self::Hardened => ArmorTier::Iron,
            Self::Redstone | Self::Signalum | Self::Resonant | Self::Advanced => ArmorTier::Diamond,
            Self::Ultimate => ArmorTier::Netherite,
        }
    }

    /// Peak FE/t generation: `(int) Math.pow(8.0, ordinal())`.
    pub const fn energy_generation(self) -> u32 {
        8_u32.pow(self.ordinal())
    }

    /// Maximum FE/t export/transfer rate: `getEnergyGeneration() * 2`.
    pub const fn max_transfer(self) -> u32 {
        self.energy_generation() * 2
    }

    /// Internal energy buffer capacity in FE: `getEnergyGeneration() * 1000`.
    pub const fn capacity(self) -> u32 {
        self.energy_generation() * 1000
    }

    /// Parse tier by lowercase tier name (`"leadstone"`, ...).
    pub fn from_tier_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.tier_name() == name)
    }

    /// Resolve tier from a namespaced panel block/item/BE id.
    pub fn from_panel_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.panel_id() == id)
    }

    /// Resolve tier from a namespaced helmet item id.
    pub fn from_helmet_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.helmet_id() == id)
    }

    /// Resolve tier from a namespaced panel OR helmet id (for shared tooltips).
    pub fn from_energy_item_id(id: &str) -> Option<Self> {
        Self::from_panel_id(id).or_else(|| Self::from_helmet_id(id))
    }
}

/// Exact 7-box collision/outline shape of `SolarPanelBlock.createShape()`, normalized to `0.0..=1.0`.
pub const fn solar_panel_shapes() -> [[f64; 6]; 7] {
    [
        // bottom plate: (0, 0, 0) -> (16, 1, 16)
        [0.0, 0.0, 0.0, 1.0, 1.0 / 16.0, 1.0],
        // main pillar: (7, 1, 7) -> (9, 9, 9)
        [7.0 / 16.0, 1.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 9.0 / 16.0, 9.0 / 16.0],
        // pillar 1: (6, 1, 9) -> (7, 9, 10)
        [6.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 10.0 / 16.0],
        // pillar 2: (9, 1, 9) -> (10, 9, 10)
        [9.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0, 10.0 / 16.0, 9.0 / 16.0, 10.0 / 16.0],
        // pillar 3: (9, 1, 6) -> (10, 9, 7)
        [9.0 / 16.0, 1.0 / 16.0, 6.0 / 16.0, 10.0 / 16.0, 9.0 / 16.0, 7.0 / 16.0],
        // pillar 4: (6, 1, 6) -> (7, 9, 7)
        [6.0 / 16.0, 1.0 / 16.0, 6.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 7.0 / 16.0],
        // top panel: (0, 9, 0) -> (16, 12, 16)
        [0.0, 9.0 / 16.0, 0.0, 1.0, 12.0 / 16.0, 1.0],
    ]
}

/// Vanilla MC `DimensionType.timeOfDay(day_time)` expressed as `getSunAngle(1.0)` in radians.
///
/// At noon (`day_time = 6000`), returns `0.0`. At midnight (`day_time = 18000`), returns `PI`.
pub fn sun_angle_from_day_time(day_time: i64) -> f32 {
    let raw = (day_time as f64) / 24_000.0 - 0.25;
    let d0 = raw.rem_euclid(1.0);
    let d1 = 0.5 - (d0 * core::f64::consts::PI).cos() / 2.0;
    let time_of_day = ((d0 * 2.0 + d1) / 3.0) as f32;
    time_of_day * core::f32::consts::TAU
}

/// Exact port of `ProductionSolarPanel.computeSunIntensity`.
///
/// Note the upstream Leadstone quirk: whenever `sun_intensity > 0.0` (daytime under clear sky),
/// Leadstone snaps the base intensity to `1.0` before applying rain (`* 0.4`) and thunder (`* 0.2`).
pub fn compute_sun_intensity(
    can_see_sky: bool,
    sun_angle_rad: f32,
    level: SolarPanelLevel,
    is_raining: bool,
    is_thundering: bool,
) -> f32 {
    if !can_see_sky {
        return 0.0;
    }
    let mut angle = sun_angle_rad;
    if (angle as f64) > core::f64::consts::PI {
        angle = 6.283_184_f32 - angle;
    }
    let mut intensity = 1.5_f32 * (angle / 1.2_f32).cos();
    intensity = intensity.clamp(0.0, 1.0);
    if intensity > 0.0 {
        if level == SolarPanelLevel::Leadstone {
            intensity = 1.0;
        }
        if is_raining {
            intensity = ((intensity as f64) * 0.4) as f32;
        }
        if is_thundering {
            intensity = ((intensity as f64) * 0.2) as f32;
        }
    }
    intensity
}

/// Energy (FE/t) generated right now by a panel or helmet of `level`.
/// Matches `(int) ((float) energyGeneration * computeSunIntensity(...))`.
pub fn current_energy_produced(
    level: SolarPanelLevel,
    can_see_sky: bool,
    day_time: i64,
    is_raining: bool,
    is_thundering: bool,
) -> u32 {
    let angle = sun_angle_from_day_time(day_time);
    let intensity = compute_sun_intensity(can_see_sky, angle, level, is_raining, is_thundering);
    ((level.energy_generation() as f32) * intensity) as u32
}

/// Pure-Rust mirror of `SolarPanelBattery` (extract-only external energy buffer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SolarPanelBattery {
    energy: u32,
    capacity: u32,
    max_transfer: u32,
}

impl SolarPanelBattery {
    /// Construct a new empty battery.
    pub const fn new(capacity: u32, max_transfer: u32) -> Self {
        Self {
            energy: 0,
            capacity,
            max_transfer,
        }
    }

    /// Construct a battery matching `level`'s capacity and max transfer.
    pub const fn for_level(level: SolarPanelLevel) -> Self {
        Self::new(level.capacity(), level.max_transfer())
    }

    /// Construct a battery initialized to `energy` (clamped to `capacity`).
    pub const fn with_energy(level: SolarPanelLevel, energy: u32) -> Self {
        let cap = level.capacity();
        let clamped = if energy > cap { cap } else { energy };
        Self {
            energy: clamped,
            capacity: cap,
            max_transfer: level.max_transfer(),
        }
    }

    /// Stored energy in FE.
    pub const fn energy(&self) -> u32 {
        self.energy
    }

    /// Maximum buffer capacity in FE.
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Maximum FE/t extract/push rate.
    pub const fn max_transfer(&self) -> u32 {
        self.max_transfer
    }

    /// External insert is disallowed (`super(capacity, 0, maxTransfer)`).
    pub const fn can_receive(&self) -> bool {
        false
    }

    /// External extract is allowed.
    pub const fn can_extract(&self) -> bool {
        true
    }

    /// Set stored energy clamped to `[0, capacity]`.
    pub fn set_energy(&mut self, energy: u32) {
        self.energy = energy.min(self.capacity);
    }

    /// Add generated energy clamped at `capacity` (`SolarPanelBattery.generatePower`).
    pub fn generate_power(&mut self, amount: u32) {
        self.energy = self.energy.saturating_add(amount).min(self.capacity);
    }

    /// Subtract consumed energy floored at `0` (`SolarPanelBattery.consumePower`).
    pub fn consume_power(&mut self, amount: u32) {
        self.energy = self.energy.saturating_sub(amount);
    }

    /// Extract up to `min(amount, max_transfer, energy)` and return the actual amount extracted.
    pub fn extract(&mut self, amount: u32) -> u32 {
        let taken = amount.min(self.max_transfer).min(self.energy);
        self.energy -= taken;
        taken
    }

    /// Whether the battery is full (`energy >= capacity`).
    pub const fn is_full(&self) -> bool {
        self.energy >= self.capacity
    }

    /// Integer percentage `0..=100` of stored energy.
    pub const fn percent(&self) -> u32 {
        if self.capacity == 0 {
            0
        } else {
            ((self.energy as u64 * 100) / self.capacity as u64) as u32
        }
    }

    /// Effective displayed production (matches `SolarPanelBlockEntity.serverTick`: `0` when full).
    pub const fn displayed_production(&self, raw_production: u32) -> u32 {
        if self.is_full() { 0 } else { raw_production }
    }
}

/// Exact port of `SolarHelmet.getBarWidth` (range `0..=13`).
pub fn item_bar_width(energy: u32, capacity: u32) -> i32 {
    if energy == 0 || capacity == 0 {
        return 0;
    }
    let charge = (energy.min(capacity) as f64) / (capacity as f64);
    (1.0 + 12.0 * charge).min(13.0) as i32
}

/// Vanilla `Item.getBarColor` RGB gradient (red at 0% -> yellow at 50% -> green at 100%).
pub fn item_bar_color(energy: u32, capacity: u32) -> u32 {
    if capacity == 0 {
        return 0xFF0000;
    }
    let charge = ((energy as f64) / (capacity as f64)).clamp(0.0, 1.0);
    // HSV(h = charge / 3.0, s = 1.0, v = 1.0)
    let h = charge * 2.0; // maps [0, 1] -> [0, 2] sectors (red -> yellow -> green)
    let (r, g, b): (f64, f64, f64) = if h <= 1.0 {
        (1.0, h, 0.0)
    } else {
        (2.0 - h, 1.0, 0.0)
    };
    let ri = (r * 255.0).round() as u32;
    let gi = (g * 255.0).round() as u32;
    let bi = (b * 255.0).round() as u32;
    (ri << 16) | (gi << 8) | bi
}

/// Maximum energy transferred per step by `SolarHelmet.chargeItem`.
pub const fn helmet_transfer_step(helmet_energy: u32, max_transfer: u32, receiver_accepts: u32) -> u32 {
    let a = if helmet_energy < max_transfer {
        helmet_energy
    } else {
        max_transfer
    };
    if a < receiver_accepts { a } else { receiver_accepts }
}

/// Slot iteration order used by `SolarHelmet.sendEnergy`: armor slots first, then main inventory.
pub fn helmet_charge_slots() -> Vec<i32> {
    let mut slots = Vec::with_capacity(OTHER_ARMOR_SLOTS.len() + MAIN_INVENTORY_SLOTS.len());
    slots.extend_from_slice(&OTHER_ARMOR_SLOTS);
    slots.extend(MAIN_INVENTORY_SLOTS);
    slots
}

/// Plain tooltip lines mirroring `Tooltip.java` for solar panels and solar helmets.
/// Each tuple is `(text, rgb_color)` (`u32::MAX` keeps embedded/default colour).
pub fn tooltip_lines(
    level: SolarPanelLevel,
    energy: u32,
    shift_down: bool,
    ctrl_down: bool,
) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    if energy > 0 {
        if ctrl_down {
            out.push((format!("Stored energy: {energy} FE"), 0xFF_AAAAAA));
        } else {
            out.push(("Hold Ctrl for stored energy".to_owned(), 0xFF_AAAAAA));
        }
    }
    if shift_down {
        out.push((format!("Generation: {} FE/t", level.energy_generation()), 0xFF_AAAAAA));
        out.push((format!("Transfer: {} FE/t", level.max_transfer()), 0xFF_AAAAAA));
        out.push((format!("Capacity: {} FE", level.capacity()), 0xFF_AAAAAA));
    } else {
        out.push(("Hold Shift for details".to_owned(), 0xFF_AAAAAA));
    }
    out
}

/// Format live panel telemetry shown on right-click and `/solargen panel`.
pub fn format_panel_status(level: SolarPanelLevel, energy: u32, raw_production: u32) -> String {
    let bat = SolarPanelBattery::with_energy(level, energy);
    let shown_prod = bat.displayed_production(raw_production);
    format!(
        "{} — Energy: {}% ({}/{} FE) | Generation: {} FE/t | Transfer: {} FE/t",
        level.display_name(),
        bat.percent(),
        bat.energy(),
        bat.capacity(),
        shown_prod,
        bat.max_transfer(),
    )
}

/// Validate a Horizon resource identifier path/name.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Parsed `/solargen` subcommand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SolargenCommand {
    Info,
    Stats,
    Sun,
    Panel([i32; 3]),
}

/// Parse a mod command string (with or without leading `/`).
pub fn parse_command(raw: &str) -> Option<SolargenCommand> {
    let trimmed = raw.trim().strip_prefix('/').unwrap_or(raw.trim());
    let mut parts = trimmed.split_whitespace();
    let root = parts.next()?;
    if root != "solargen" && root != "solargeneration" {
        return None;
    }
    match parts.next() {
        None | Some("info") => Some(SolargenCommand::Info),
        Some("stats") => Some(SolargenCommand::Stats),
        Some("sun") => Some(SolargenCommand::Sun),
        Some("panel") => {
            let x = parts.next()?.parse::<i32>().ok()?;
            let y = parts.next()?.parse::<i32>().ok()?;
            let z = parts.next()?.parse::<i32>().ok()?;
            Some(SolargenCommand::Panel([x, y, z]))
        }
        Some(_) => None,
    }
}
