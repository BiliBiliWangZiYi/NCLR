//! Pure domain rules for Modular Force Field System (`mffs`).
//!
//! Zero Horizon types; deterministically unit-tested in `tests/logic/`.
//! Constants and formulas match MFFS 5.4.44 (`MFFSConfig`, `ModModules`,
//! `CoercionDeriverBlockEntity`, `FortronCapacitorBlockEntity`,
//! `ProjectorBlockEntity`, `InterdictionMatrixBlockEntity`,
//! `BiometricIdentifierBlockEntity`, and `util/projector/*`).

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "mffs";

/// Millibuckets of Fortron per capacity unit (`* 1000` in `ModularBlockEntity`).
pub const FORTRON_UNIT: i32 = 1000;

/// Base tank sizes (in Fortron units, multiplied by `FORTRON_UNIT`).
pub const COERCION_BASE_CAPACITY: i32 = 30;
pub const CAPACITOR_BASE_CAPACITY: i32 = 700;
pub const PROJECTOR_BASE_CAPACITY: i32 = 500;
pub const INTERDICTION_BASE_CAPACITY: i32 = 500;
pub const BIOMETRIC_BASE_CAPACITY: i32 = 500;

/// Capacity boost per `capacity_module` (in Fortron units, multiplied by `FORTRON_UNIT`).
pub const DEFAULT_CAPACITY_BOOST: i32 = 5;
pub const CAPACITOR_CAPACITY_BOOST: i32 = 10;

/// Coercion Deriver FE buffer and transfer defaults.
pub const COERCION_MAX_FE: i32 = 1_500_000;

/// Base block projection rate per tick in `ProjectorBlockEntity.getProjectionSpeed`.
pub const PROJECTOR_BASE_SPEED: i32 = 28;
pub const PROJECTOR_SPEED_PER_MODULE: i32 = 28;

/// Base Fortron Capacitor transmission range (blocks) and rate (mB per transfer cycle).
pub const CAPACITOR_BASE_RANGE: i32 = 15;
pub const CAPACITOR_BASE_TRANSFER_RATE: i32 = 250;
pub const CAPACITOR_TRANSFER_PER_SPEED: i32 = 50;

/// Interdiction Matrix base warning padding beyond action range + warn modules.
pub const INTERDICTION_BASE_WARN_PADDING: i32 = 3;

/// Hard cap on generated field points for a single safety check inside live servers.
pub const SAFE_FIELD_POINT_CAP: usize = 8192;

/// World coordinate tuple `[x, y, z]`.
pub type Pos = [i32; 3];

/// Exact defaults from `dev.su5ed.mffs.MFFSConfig$Common`.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub enable_electricity: bool,
    pub use_cache: bool,
    pub max_ff_gen_per_tick: i32,
    pub allow_op_biometry_override: bool,
    pub interact_creative: bool,
    pub max_custom_mode_scale: i32,
    pub coercion_fe_per_fortron: i32,
    pub coercion_fortron_to_fe_loss: i32,
    pub coercion_fortron_per_tick: i32,
    pub coercion_fortron_per_tick_speed_module: i32,
    pub catalyst_multiplier: f64,
    pub catalyst_burn_time: i32,
    pub interdiction_kill_energy: i32,
    pub disable_ff_effects_for_authorized: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enable_electricity: true,
            use_cache: true,
            max_ff_gen_per_tick: 1_000_000,
            allow_op_biometry_override: true,
            interact_creative: true,
            max_custom_mode_scale: 200,
            coercion_fe_per_fortron: 400,
            coercion_fortron_to_fe_loss: 1,
            coercion_fortron_per_tick: 200,
            coercion_fortron_per_tick_speed_module: 200,
            catalyst_multiplier: 2.0,
            catalyst_burn_time: 200,
            interdiction_kill_energy: 0,
            disable_ff_effects_for_authorized: false,
        }
    }
}

/// Validates a namespaced or local lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Cardinal/vertical direction for directional projector module slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Facing {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Facing {
    pub const ALL: [Facing; 6] = [
        Facing::North,
        Facing::South,
        Facing::East,
        Facing::West,
        Facing::Up,
        Facing::Down,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Facing::North => "north",
            Facing::South => "south",
            Facing::East => "east",
            Facing::West => "west",
            Facing::Up => "up",
            Facing::Down => "down",
        }
    }

    pub fn horizontal_from_str(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Facing::North),
            "south" => Some(Facing::South),
            "east" => Some(Facing::East),
            "west" => Some(Facing::West),
            _ => None,
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Facing::North),
            "south" => Some(Facing::South),
            "east" => Some(Facing::East),
            "west" => Some(Facing::West),
            "up" => Some(Facing::Up),
            "down" => Some(Facing::Down),
            _ => None,
        }
    }

    pub fn vector(self) -> Pos {
        match self {
            Facing::North => [0, 0, -1],
            Facing::South => [0, 0, 1],
            Facing::East => [1, 0, 0],
            Facing::West => [-1, 0, 0],
            Facing::Up => [0, 1, 0],
            Facing::Down => [0, -1, 0],
        }
    }
}

/// All MFFS machine blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MachineKind {
    CoercionDeriver,
    FortronCapacitor,
    Projector,
    BiometricIdentifier,
    InterdictionMatrix,
}

impl MachineKind {
    pub fn block_id(self) -> &'static str {
        match self {
            MachineKind::CoercionDeriver => "mffs:coercion_deriver",
            MachineKind::FortronCapacitor => "mffs:fortron_capacitor",
            MachineKind::Projector => "mffs:projector",
            MachineKind::BiometricIdentifier => "mffs:biometric_identifier",
            MachineKind::InterdictionMatrix => "mffs:interdiction_matrix",
        }
    }

    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "mffs:coercion_deriver" => Some(MachineKind::CoercionDeriver),
            "mffs:fortron_capacitor" => Some(MachineKind::FortronCapacitor),
            "mffs:projector" => Some(MachineKind::Projector),
            "mffs:biometric_identifier" => Some(MachineKind::BiometricIdentifier),
            "mffs:interdiction_matrix" => Some(MachineKind::InterdictionMatrix),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MachineKind::CoercionDeriver => "Coercion Deriver",
            MachineKind::FortronCapacitor => "Fortron Capacitor",
            MachineKind::Projector => "Force Field Projector",
            MachineKind::BiometricIdentifier => "Biometric Identifier",
            MachineKind::InterdictionMatrix => "Interdiction Matrix",
        }
    }

    pub fn base_fortron_units(self) -> i32 {
        match self {
            MachineKind::CoercionDeriver => COERCION_BASE_CAPACITY,
            MachineKind::FortronCapacitor => CAPACITOR_BASE_CAPACITY,
            MachineKind::Projector => PROJECTOR_BASE_CAPACITY,
            MachineKind::BiometricIdentifier => BIOMETRIC_BASE_CAPACITY,
            MachineKind::InterdictionMatrix => INTERDICTION_BASE_CAPACITY,
        }
    }

    pub fn capacity_boost(self) -> i32 {
        match self {
            MachineKind::FortronCapacitor => CAPACITOR_CAPACITY_BOOST,
            _ => DEFAULT_CAPACITY_BOOST,
        }
    }
}

/// Coercion Deriver operating mode (`EnergyMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnergyMode {
    Derive,
    Integrate,
}

impl EnergyMode {
    pub fn next(self) -> Self {
        match self {
            EnergyMode::Derive => EnergyMode::Integrate,
            EnergyMode::Integrate => EnergyMode::Derive,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            EnergyMode::Derive => "derive",
            EnergyMode::Integrate => "integrate",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "derive" => Some(EnergyMode::Derive),
            "integrate" => Some(EnergyMode::Integrate),
            _ => None,
        }
    }
}

/// Fortron Capacitor transfer strategy (`TransferMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferMode {
    Equalize,
    Distribute,
    Drain,
    Fill,
}

impl TransferMode {
    pub fn next(self) -> Self {
        match self {
            TransferMode::Equalize => TransferMode::Distribute,
            TransferMode::Distribute => TransferMode::Drain,
            TransferMode::Drain => TransferMode::Fill,
            TransferMode::Fill => TransferMode::Equalize,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TransferMode::Equalize => "equalize",
            TransferMode::Distribute => "distribute",
            TransferMode::Drain => "drain",
            TransferMode::Fill => "fill",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "equalize" => Some(TransferMode::Equalize),
            "distribute" => Some(TransferMode::Distribute),
            "drain" => Some(TransferMode::Drain),
            "fill" => Some(TransferMode::Fill),
            _ => None,
        }
    }
}

/// Interdiction Matrix item confiscation strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfiscationMode {
    Blacklist,
    Whitelist,
}

impl ConfiscationMode {
    pub fn next(self) -> Self {
        match self {
            ConfiscationMode::Blacklist => ConfiscationMode::Whitelist,
            ConfiscationMode::Whitelist => ConfiscationMode::Blacklist,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ConfiscationMode::Blacklist => "blacklist",
            ConfiscationMode::Whitelist => "whitelist",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "blacklist" => Some(ConfiscationMode::Blacklist),
            "whitelist" => Some(ConfiscationMode::Whitelist),
            _ => None,
        }
    }
}

/// Security permissions from `dev.su5ed.mffs.api.security.FieldPermission`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldPermission {
    WarpSneak = 0,
    WarpWalk = 1,
    UseBlocks = 2,
    PlaceBlocks = 3,
    ConfigureSecurityCenter = 4,
    BypassDefense = 5,
    BypassConfiscation = 6,
}

impl FieldPermission {
    pub const ALL: [FieldPermission; 7] = [
        FieldPermission::WarpSneak,
        FieldPermission::WarpWalk,
        FieldPermission::UseBlocks,
        FieldPermission::PlaceBlocks,
        FieldPermission::ConfigureSecurityCenter,
        FieldPermission::BypassDefense,
        FieldPermission::BypassConfiscation,
    ];

    pub fn bit(self) -> u8 {
        1u8 << (self as u8)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FieldPermission::WarpSneak => "warp_sneak",
            FieldPermission::WarpWalk => "warp_walk",
            FieldPermission::UseBlocks => "use_blocks",
            FieldPermission::PlaceBlocks => "place_blocks",
            FieldPermission::ConfigureSecurityCenter => "configure_security_center",
            FieldPermission::BypassDefense => "bypass_defense",
            FieldPermission::BypassConfiscation => "bypass_confiscation",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "warp_sneak" => Some(FieldPermission::WarpSneak),
            "warp_walk" => Some(FieldPermission::WarpWalk),
            "use_blocks" => Some(FieldPermission::UseBlocks),
            "place_blocks" => Some(FieldPermission::PlaceBlocks),
            "configure_security_center" => Some(FieldPermission::ConfigureSecurityCenter),
            "bypass_defense" => Some(FieldPermission::BypassDefense),
            "bypass_confiscation" => Some(FieldPermission::BypassConfiscation),
            _ => None,
        }
    }
}

/// Geometric projection modes matching `dev.su5ed.mffs.util.projector.*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProjectorMode {
    Cube,
    Sphere,
    Tube,
    Pyramid,
    Cylinder,
    Custom,
}

impl ProjectorMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjectorMode::Cube => "cube",
            ProjectorMode::Sphere => "sphere",
            ProjectorMode::Tube => "tube",
            ProjectorMode::Pyramid => "pyramid",
            ProjectorMode::Cylinder => "cylinder",
            ProjectorMode::Custom => "custom",
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            ProjectorMode::Cube => "mffs:cube_mode",
            ProjectorMode::Sphere => "mffs:sphere_mode",
            ProjectorMode::Tube => "mffs:tube_mode",
            ProjectorMode::Pyramid => "mffs:pyramid_mode",
            ProjectorMode::Cylinder => "mffs:cylinder_mode",
            ProjectorMode::Custom => "mffs:custom_mode",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let bare = s.strip_prefix("mffs:").unwrap_or(s);
        let bare = bare.strip_suffix("_mode").unwrap_or(bare);
        match bare.to_ascii_lowercase().as_str() {
            "cube" => Some(ProjectorMode::Cube),
            "sphere" => Some(ProjectorMode::Sphere),
            "tube" => Some(ProjectorMode::Tube),
            "pyramid" => Some(ProjectorMode::Pyramid),
            "cylinder" => Some(ProjectorMode::Cylinder),
            "custom" => Some(ProjectorMode::Custom),
            _ => None,
        }
    }

    pub fn fortron_cost(self) -> f32 {
        match self {
            ProjectorMode::Custom => 1.0,
            _ => 0.5,
        }
    }
}

/// All 25 MFFS module types with exact Fortron cost weights from `ModModules.java`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ModuleType {
    Fusion,
    Shock,
    Speed,
    Camouflage,
    Scale,
    Capacity,
    Disintegration,
    Translation,
    Rotation,
    Glow,
    Silence,
    Reinforcement,
    Sponge,
    Dome,
    Collection,
    Stabilization,
    Inverter,
    Warn,
    BlockAccess,
    BlockAlter,
    AntiFriendly,
    AntiHostile,
    AntiPersonnel,
    AntiSpawn,
    Confiscation,
}

impl ModuleType {
    pub fn item_id(self) -> &'static str {
        match self {
            ModuleType::Fusion => "mffs:fusion_module",
            ModuleType::Shock => "mffs:shock_module",
            ModuleType::Speed => "mffs:speed_module",
            ModuleType::Camouflage => "mffs:camouflage_module",
            ModuleType::Scale => "mffs:scale_module",
            ModuleType::Capacity => "mffs:capacity_module",
            ModuleType::Disintegration => "mffs:disintegration_module",
            ModuleType::Translation => "mffs:translation_module",
            ModuleType::Rotation => "mffs:rotation_module",
            ModuleType::Glow => "mffs:glow_module",
            ModuleType::Silence => "mffs:silence_module",
            ModuleType::Reinforcement => "mffs:reinforcement_module",
            ModuleType::Sponge => "mffs:sponge_module",
            ModuleType::Dome => "mffs:dome_module",
            ModuleType::Collection => "mffs:collection_module",
            ModuleType::Stabilization => "mffs:stabilization_module",
            ModuleType::Inverter => "mffs:inverter_module",
            ModuleType::Warn => "mffs:warn_module",
            ModuleType::BlockAccess => "mffs:block_access_module",
            ModuleType::BlockAlter => "mffs:block_alter_module",
            ModuleType::AntiFriendly => "mffs:anti_friendly_module",
            ModuleType::AntiHostile => "mffs:anti_hostile_module",
            ModuleType::AntiPersonnel => "mffs:anti_personnel_module",
            ModuleType::AntiSpawn => "mffs:anti_spawn_module",
            ModuleType::Confiscation => "mffs:confiscation_module",
        }
    }

    pub fn from_item_id(id: &str) -> Option<Self> {
        let bare = id.strip_prefix("mffs:").unwrap_or(id);
        let bare = bare.strip_suffix("_module").unwrap_or(bare);
        match bare {
            "fusion" => Some(ModuleType::Fusion),
            "shock" => Some(ModuleType::Shock),
            "speed" => Some(ModuleType::Speed),
            "camouflage" => Some(ModuleType::Camouflage),
            "scale" => Some(ModuleType::Scale),
            "capacity" => Some(ModuleType::Capacity),
            "disintegration" => Some(ModuleType::Disintegration),
            "translation" => Some(ModuleType::Translation),
            "rotation" => Some(ModuleType::Rotation),
            "glow" => Some(ModuleType::Glow),
            "silence" => Some(ModuleType::Silence),
            "reinforcement" => Some(ModuleType::Reinforcement),
            "sponge" => Some(ModuleType::Sponge),
            "dome" => Some(ModuleType::Dome),
            "collection" => Some(ModuleType::Collection),
            "stabilization" => Some(ModuleType::Stabilization),
            "inverter" => Some(ModuleType::Inverter),
            "warn" => Some(ModuleType::Warn),
            "block_access" => Some(ModuleType::BlockAccess),
            "block_alter" => Some(ModuleType::BlockAlter),
            "anti_friendly" => Some(ModuleType::AntiFriendly),
            "anti_hostile" => Some(ModuleType::AntiHostile),
            "anti_personnel" => Some(ModuleType::AntiPersonnel),
            "anti_spawn" => Some(ModuleType::AntiSpawn),
            "confiscation" => Some(ModuleType::Confiscation),
            _ => None,
        }
    }

    /// Exact Fortron cost per installed module from `ModModules.java`.
    pub fn fortron_cost(self) -> f32 {
        match self {
            ModuleType::Fusion => 1.0,
            ModuleType::Shock => 1.0,
            ModuleType::Speed => 1.0,
            ModuleType::Camouflage => 1.5,
            ModuleType::Scale => 1.2,
            ModuleType::Capacity => 0.5,
            ModuleType::Disintegration => 20.0,
            ModuleType::Translation => 1.6,
            ModuleType::Rotation => 0.1,
            ModuleType::Glow => 0.5,
            ModuleType::Silence => 1.0,
            ModuleType::Reinforcement => 50.0,
            ModuleType::Sponge => 1.0,
            ModuleType::Dome => 0.5,
            ModuleType::Collection => 15.0,
            ModuleType::Stabilization => 20.0,
            ModuleType::Inverter => 15.0,
            ModuleType::Warn => 0.5,
            ModuleType::BlockAccess => 10.0,
            ModuleType::BlockAlter => 15.0,
            ModuleType::AntiFriendly => 0.5,
            ModuleType::AntiHostile => 0.5,
            ModuleType::AntiPersonnel => 0.5,
            ModuleType::AntiSpawn => 10.0,
            ModuleType::Confiscation => 0.5,
        }
    }
}

/// Deterministic module count storage (flat + per-face for Projector).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleBag {
    pub counts: BTreeMap<ModuleType, i32>,
}

impl ModuleBag {
    pub fn add(&mut self, module: ModuleType, count: i32) {
        if count <= 0 {
            return;
        }
        let entry = self.counts.entry(module).or_insert(0);
        *entry = entry.saturating_add(count);
    }

    pub fn remove(&mut self, module: ModuleType, count: i32) -> i32 {
        if count <= 0 {
            return 0;
        }
        let Some(entry) = self.counts.get_mut(&module) else {
            return 0;
        };
        let taken = (*entry).min(count);
        *entry -= taken;
        if *entry == 0 {
            self.counts.remove(&module);
        }
        taken
    }

    pub fn count(&self, module: ModuleType) -> i32 {
        self.counts.get(&module).copied().unwrap_or(0)
    }

    pub fn has(&self, module: ModuleType) -> bool {
        self.count(module) > 0
    }

    pub fn total_modules(&self) -> i32 {
        self.counts.values().copied().sum()
    }

    pub fn total_fortron_cost(&self, amplifier: f32) -> f32 {
        let mut sum = 0.0f64;
        for (&m, &c) in &self.counts {
            sum += f64::from(m.fortron_cost()) * f64::from(c) * f64::from(amplifier);
        }
        sum as f32
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    pub fn clear(&mut self) {
        self.counts.clear();
    }
}

/// Computes Fortron tank capacity in mB (`(base + boost * capacity_modules) * 1000`).
pub fn fortron_capacity_mb(base_units: i32, capacity_boost: i32, capacity_modules: i32) -> i32 {
    base_units
        .saturating_add(capacity_boost.saturating_mul(capacity_modules.max(0)))
        .saturating_mul(FORTRON_UNIT)
}

/// Returns whether an item ID is accepted as Fortron catalyst fuel.
pub fn is_fortron_fuel(item_id: &str) -> bool {
    matches!(item_id, "minecraft:lapis_lazuli" | "minecraft:quartz")
}

/// Deterministic frequency generator (SplitMix64) bounded to `1..=999_999`.
pub fn generate_frequency(seed: u64) -> i32 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z = z ^ (z >> 31);
    ((z % 999_999) + 1) as i32
}

/// Integer Euclidean distance check between two positions (`dx² + dy² + dz² <= range²`).
pub fn within_range(a: Pos, b: Pos, range: i32) -> bool {
    if range < 0 {
        return false;
    }
    let dx = i64::from(a[0]) - i64::from(b[0]);
    let dy = i64::from(a[1]) - i64::from(b[1]);
    let dz = i64::from(a[2]) - i64::from(b[2]);
    let r = i64::from(range);
    dx * dx + dy * dy + dz * dz <= r * r
}

/// Validate a custom mode bounding box against `max_custom_mode_scale`.
pub fn validate_custom_bounds(primary: Pos, secondary: Pos, max_scale: i32) -> Result<Pos, i32> {
    let dx = (primary[0] - secondary[0]).abs();
    let dy = (primary[1] - secondary[1]).abs();
    let dz = (primary[2] - secondary[2]).abs();
    let max_dim = dx.max(dy).max(dz);
    if max_dim > max_scale {
        Err(max_dim)
    } else {
        Ok([dx + 1, dy + 1, dz + 1])
    }
}

// ---------------------------------------------------------------------------
// Coercion Deriver
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoercionDeriverState {
    pub active: bool,
    pub frequency: i32,
    pub energy_mode: EnergyMode,
    pub fortron_stored: i32,
    pub energy_stored: i32,
    pub catalyst_ticks: i32,
    pub catalyst_count: i32,
    pub fortron_produced_last_tick: i32,
    pub modules: ModuleBag,
}

impl Default for CoercionDeriverState {
    fn default() -> Self {
        Self {
            active: false,
            frequency: 0,
            energy_mode: EnergyMode::Derive,
            fortron_stored: 0,
            energy_stored: 0,
            catalyst_ticks: 0,
            catalyst_count: 0,
            fortron_produced_last_tick: 0,
            modules: ModuleBag::default(),
        }
    }
}

impl CoercionDeriverState {
    pub fn fortron_capacity(&self) -> i32 {
        fortron_capacity_mb(
            COERCION_BASE_CAPACITY,
            DEFAULT_CAPACITY_BOOST,
            self.modules.count(ModuleType::Capacity),
        )
    }

    pub fn max_fe_transfer_rate(&self) -> i32 {
        let base = COERCION_MAX_FE as f32;
        let speed = self.modules.count(ModuleType::Speed).max(0) as f32;
        (base + base * (speed / 8.0)) as i32
    }

    pub fn max_fortron_per_tick(&self, cfg: &Config) -> i32 {
        if !self.active {
            return 0;
        }
        let base = cfg.coercion_fortron_per_tick;
        let speed = self.modules.count(ModuleType::Speed).max(0);
        let raw = base.saturating_add(speed.saturating_mul(cfg.coercion_fortron_per_tick_speed_module));
        if self.catalyst_ticks > 0 {
            (f64::from(raw) * cfg.catalyst_multiplier).round() as i32
        } else {
            raw
        }
    }

    /// Runs one server tick of Coercion Deriver logic.
    pub fn tick(&mut self, cfg: &Config) {
        self.fortron_produced_last_tick = 0;
        let cap = self.fortron_capacity();
        if self.fortron_stored > cap {
            self.fortron_stored = cap;
        }
        if !self.active {
            return;
        }
        match self.energy_mode {
            EnergyMode::Integrate => {
                let fe_per_fortron = (cfg.coercion_fe_per_fortron - cfg.coercion_fortron_to_fe_loss).max(1);
                let space_fe = (COERCION_MAX_FE - self.energy_stored).max(0);
                let max_by_fe = space_fe / fe_per_fortron;
                let max_rate = self.max_fortron_per_tick(cfg);
                let extract = self.fortron_stored.min(max_rate).min(max_by_fe);
                if extract > 0 {
                    self.fortron_stored -= extract;
                    self.energy_stored += extract * fe_per_fortron;
                }
            }
            EnergyMode::Derive => {
                if self.fortron_stored >= cap {
                    return;
                }
                let space = cap - self.fortron_stored;
                // Consume catalyst item if needed to keep multiplier active (or run fuel-only when electricity is off).
                let can_use_catalyst = self.catalyst_ticks > 0 || self.catalyst_count > 0;
                if self.catalyst_ticks == 0 && self.catalyst_count > 0 {
                    self.catalyst_count -= 1;
                    self.catalyst_ticks = cfg.catalyst_burn_time.max(1);
                }
                let max_rate = self.max_fortron_per_tick(cfg);
                let produced = if !cfg.enable_electricity {
                    if can_use_catalyst {
                        max_rate.min(space)
                    } else {
                        0
                    }
                } else if self.energy_stored >= cfg.coercion_fe_per_fortron {
                    let by_fe = self.energy_stored / cfg.coercion_fe_per_fortron.max(1);
                    by_fe.min(max_rate).min(space)
                } else if can_use_catalyst {
                    // Catalyst-only fallback in standalone Horizon without external FE mods.
                    max_rate.min(space)
                } else {
                    0
                };
                if produced > 0 {
                    self.fortron_stored += produced;
                    self.fortron_produced_last_tick = produced;
                    if cfg.enable_electricity && self.energy_stored >= produced.saturating_mul(cfg.coercion_fe_per_fortron) {
                        self.energy_stored -= produced * cfg.coercion_fe_per_fortron;
                    }
                    if self.catalyst_ticks > 0 {
                        self.catalyst_ticks -= 1;
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Fortron Capacitor & Network Transfer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FortronNode {
    pub pos: Pos,
    pub stored: i32,
    pub capacity: i32,
}

impl FortronNode {
    pub fn space(&self) -> i32 {
        (self.capacity - self.stored).max(0)
    }

    pub fn insert(&mut self, amount: i32) -> i32 {
        let taken = amount.max(0).min(self.space());
        self.stored += taken;
        taken
    }

    pub fn extract(&mut self, amount: i32) -> i32 {
        let taken = amount.max(0).min(self.stored);
        self.stored -= taken;
        taken
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FortronCapacitorState {
    pub active: bool,
    pub frequency: i32,
    pub fortron_stored: i32,
    pub transfer_mode: TransferMode,
    pub infinite_power: bool,
    pub modules: ModuleBag,
}

impl Default for FortronCapacitorState {
    fn default() -> Self {
        Self {
            active: false,
            frequency: 0,
            fortron_stored: 0,
            transfer_mode: TransferMode::Equalize,
            infinite_power: false,
            modules: ModuleBag::default(),
        }
    }
}

impl FortronCapacitorState {
    pub fn fortron_capacity(&self) -> i32 {
        fortron_capacity_mb(
            CAPACITOR_BASE_CAPACITY,
            CAPACITOR_CAPACITY_BOOST,
            self.modules.count(ModuleType::Capacity),
        )
    }

    pub fn transmission_range(&self) -> i32 {
        CAPACITOR_BASE_RANGE.saturating_add(self.modules.count(ModuleType::Scale).max(0))
    }

    pub fn transmission_rate(&self) -> i32 {
        CAPACITOR_BASE_TRANSFER_RATE
            .saturating_add(CAPACITOR_TRANSFER_PER_SPEED.saturating_mul(self.modules.count(ModuleType::Speed).max(0)))
    }
}

/// Transfers Fortron between `source` and `peers` following MFFS `TransferMode` rules.
///
/// Returns total Fortron moved (always >= 0).
pub fn transfer_fortron(
    source: &mut FortronNode,
    peers: &mut [FortronNode],
    mode: TransferMode,
    rate: i32,
) -> i32 {
    if peers.is_empty() || rate <= 0 {
        return 0;
    }
    let mut moved = 0;
    match mode {
        TransferMode::Distribute => {
            for peer in peers.iter_mut() {
                if source.stored <= 0 {
                    break;
                }
                let want = rate.min(source.stored).min(peer.space());
                if want > 0 {
                    let taken = source.extract(want);
                    peer.insert(taken);
                    moved += taken;
                }
            }
        }
        TransferMode::Drain => {
            for peer in peers.iter_mut() {
                if source.space() <= 0 {
                    break;
                }
                let want = rate.min(peer.stored).min(source.space());
                if want > 0 {
                    let taken = peer.extract(want);
                    source.insert(taken);
                    moved += taken;
                }
            }
        }
        TransferMode::Fill => {
            for peer in peers.iter_mut() {
                if source.stored <= 0 {
                    break;
                }
                let want = rate.min(source.stored).min(peer.space());
                if want > 0 {
                    let taken = source.extract(want);
                    peer.insert(taken);
                    moved += taken;
                }
            }
        }
        TransferMode::Equalize => {
            let total_stored: i64 =
                i64::from(source.stored) + peers.iter().map(|p| i64::from(p.stored)).sum::<i64>();
            let total_cap: i64 =
                i64::from(source.capacity) + peers.iter().map(|p| i64::from(p.capacity)).sum::<i64>();
            if total_cap <= 0 {
                return 0;
            }
            let ratio = total_stored as f64 / total_cap as f64;
            // First pull excess from peers above target ratio.
            for peer in peers.iter_mut() {
                let target = (peer.capacity as f64 * ratio).round() as i32;
                if peer.stored > target && source.space() > 0 {
                    let pull = (peer.stored - target).min(rate).min(source.space());
                    let taken = peer.extract(pull);
                    source.insert(taken);
                    moved += taken;
                }
            }
            // Then push deficit to peers below target ratio.
            for peer in peers.iter_mut() {
                let target = (peer.capacity as f64 * ratio).round() as i32;
                if peer.stored < target && source.stored > 0 {
                    let push = (target - peer.stored).min(rate).min(source.stored);
                    let taken = source.extract(push);
                    peer.insert(taken);
                    moved += taken;
                }
            }
        }
    }
    moved
}

// ---------------------------------------------------------------------------
// Projector & Geometry Modes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectorState {
    pub active: bool,
    pub frequency: i32,
    pub fortron_stored: i32,
    pub mode: ProjectorMode,
    pub scale: i32,
    pub positive_scale: Pos,
    pub negative_scale: Pos,
    pub translation: Pos,
    pub yaw_deg: i32,
    pub pitch_deg: i32,
    pub modules: ModuleBag,
    pub side_modules: BTreeMap<Facing, ModuleBag>,
    pub custom_primary: Option<Pos>,
    pub custom_secondary: Option<Pos>,
}

impl Default for ProjectorState {
    fn default() -> Self {
        Self {
            active: false,
            frequency: 0,
            fortron_stored: 0,
            mode: ProjectorMode::Cube,
            scale: 4,
            positive_scale: [4, 4, 4],
            negative_scale: [4, 4, 4],
            translation: [0, 0, 0],
            yaw_deg: 0,
            pitch_deg: 0,
            modules: ModuleBag::default(),
            side_modules: BTreeMap::new(),
            custom_primary: None,
            custom_secondary: None,
        }
    }
}

impl ProjectorState {
    pub fn fortron_capacity(&self) -> i32 {
        fortron_capacity_mb(
            PROJECTOR_BASE_CAPACITY,
            DEFAULT_CAPACITY_BOOST,
            self.modules.count(ModuleType::Capacity),
        )
    }

    pub fn projection_speed(&self) -> i32 {
        PROJECTOR_BASE_SPEED
            .saturating_add(PROJECTOR_SPEED_PER_MODULE.saturating_mul(self.modules.count(ModuleType::Speed).max(0)))
    }

    /// Exact formula from `ProjectorBlockEntity.getAmplifier`:
    /// `clamp(field_count / 1000, 1, 10)`.
    pub fn amplifier(field_point_count: usize) -> f32 {
        let scaled = (field_point_count / 1000) as i32;
        scaled.clamp(1, 10) as f32
    }

    pub fn fortron_cost(&self, field_point_count: usize) -> i32 {
        let amp = Self::amplifier(field_point_count);
        let total = self.modules.total_fortron_cost(amp) + self.mode.fortron_cost() * amp;
        total.round() as i32
    }

    pub fn effective_bounds(&self) -> (Pos, Pos) {
        let base_s = self.scale.max(1);
        let mut pos = [base_s, base_s, base_s];
        let mut neg = [base_s, base_s, base_s];
        for face in Facing::ALL {
            if let Some(bag) = self.side_modules.get(&face) {
                let s = bag.count(ModuleType::Scale);
                if s > 0 {
                    match face {
                        Facing::East => pos[0] += s,
                        Facing::West => neg[0] += s,
                        Facing::Up => pos[1] += s,
                        Facing::Down => neg[1] += s,
                        Facing::South => pos[2] += s,
                        Facing::North => neg[2] += s,
                    }
                }
            }
        }
        let extra = self.modules.count(ModuleType::Scale);
        if extra > 0 && self.side_modules.is_empty() {
            for i in 0..3 {
                pos[i] = base_s + extra;
                neg[i] = base_s + extra;
            }
        }
        (neg, pos)
    }

    pub fn effective_translation(&self) -> Pos {
        let mut t = self.translation;
        for face in Facing::ALL {
            if let Some(bag) = self.side_modules.get(&face) {
                let n = bag.count(ModuleType::Translation);
                if n > 0 {
                    let v = face.vector();
                    t[0] += v[0] * n;
                    t[1] += v[1] * n;
                    t[2] += v[2] * n;
                }
            }
        }
        t
    }

    pub fn is_shock(&self) -> bool {
        self.modules.has(ModuleType::Shock)
    }

    pub fn shock_damage(&self) -> f32 {
        self.modules.count(ModuleType::Shock).max(0) as f32
    }

    pub fn is_glow(&self) -> bool {
        self.modules.has(ModuleType::Glow)
    }

    pub fn is_reinforced(&self) -> bool {
        self.modules.has(ModuleType::Reinforcement)
    }

    pub fn is_sponge(&self) -> bool {
        self.modules.has(ModuleType::Sponge)
    }

    pub fn is_disintegration(&self) -> bool {
        self.modules.has(ModuleType::Disintegration)
    }

    pub fn is_fusion(&self) -> bool {
        self.modules.has(ModuleType::Fusion)
    }

    pub fn is_dome(&self) -> bool {
        self.modules.has(ModuleType::Dome)
    }

    pub fn is_inverted(&self) -> bool {
        self.modules.has(ModuleType::Inverter)
    }

    /// Computes absolute world positions of the projected force field shell (deterministically ordered).
    pub fn calculate_field_positions(&self, origin: Pos, max_points: usize) -> Vec<Pos> {
        let (neg, pos) = self.effective_bounds();
        let trans = self.effective_translation();
        let dome = self.is_dome();
        let invert = self.is_inverted();
        let cap = max_points.max(1);

        let mut local: BTreeSet<Pos> = BTreeSet::new();
        match self.mode {
            ProjectorMode::Cube => {
                collect_cube(&mut local, neg, pos, invert, cap);
            }
            ProjectorMode::Sphere => {
                let r = pos[0].max(pos[1]).max(pos[2]).max(1);
                collect_sphere(&mut local, r, invert, cap);
            }
            ProjectorMode::Tube => {
                collect_tube(&mut local, neg, pos, invert, cap);
            }
            ProjectorMode::Pyramid => {
                let h = pos[1].max(1);
                let rx = pos[0].max(neg[0]).max(1);
                let rz = pos[2].max(neg[2]).max(1);
                collect_pyramid(&mut local, rx, h, rz, invert, cap);
            }
            ProjectorMode::Cylinder => {
                let r = pos[0].max(pos[2]).max(1);
                collect_cylinder(&mut local, r, neg[1], pos[1], invert, cap);
            }
            ProjectorMode::Custom => {
                if let (Some(a), Some(b)) = (self.custom_primary, self.custom_secondary) {
                    let min_x = a[0].min(b[0]) - origin[0];
                    let max_x = a[0].max(b[0]) - origin[0];
                    let min_y = a[1].min(b[1]) - origin[1];
                    let max_y = a[1].max(b[1]) - origin[1];
                    let min_z = a[2].min(b[2]) - origin[2];
                    let max_z = a[2].max(b[2]) - origin[2];
                    for x in min_x..=max_x {
                        for y in min_y..=max_y {
                            for z in min_z..=max_z {
                                let shell = x == min_x
                                    || x == max_x
                                    || y == min_y
                                    || y == max_y
                                    || z == min_z
                                    || z == max_z;
                                if shell || invert {
                                    local.insert([x, y, z]);
                                    if local.len() >= cap {
                                        break;
                                    }
                                }
                            }
                            if local.len() >= cap {
                                break;
                            }
                        }
                        if local.len() >= cap {
                            break;
                        }
                    }
                } else {
                    collect_cube(&mut local, neg, pos, invert, cap);
                }
            }
        }

        let yaw = f64::from(self.yaw_deg).to_radians();
        let pitch = f64::from(self.pitch_deg).to_radians();
        let rotate = self.yaw_deg != 0 || self.pitch_deg != 0;

        let mut world: BTreeSet<Pos> = BTreeSet::new();
        for p in local {
            if dome && p[1] < 0 {
                continue;
            }
            let r = if rotate {
                rotate_pos(p, yaw, pitch)
            } else {
                p
            };
            let wp = [
                origin[0] + trans[0] + r[0],
                origin[1] + trans[1] + r[1],
                origin[2] + trans[2] + r[2],
            ];
            if wp != origin {
                world.insert(wp);
            }
            if world.len() >= cap {
                break;
            }
        }
        world.into_iter().collect()
    }
}

fn rotate_pos(p: Pos, yaw: f64, pitch: f64) -> Pos {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let x = f64::from(p[0]);
    let y = f64::from(p[1]);
    let z = f64::from(p[2]);
    // Yaw around Y
    let x1 = x * cy - z * sy;
    let z1 = x * sy + z * cy;
    // Pitch around X
    let y2 = y * cp - z1 * sp;
    let z2 = y * sp + z1 * cp;
    [x1.round() as i32, y2.round() as i32, z2.round() as i32]
}

fn collect_cube(out: &mut BTreeSet<Pos>, neg: Pos, pos: Pos, invert: bool, cap: usize) {
    for x in -neg[0]..=pos[0] {
        for y in -neg[1]..=pos[1] {
            for z in -neg[2]..=pos[2] {
                let on_shell = x == -neg[0]
                    || x == pos[0]
                    || y == -neg[1]
                    || y == pos[1]
                    || z == -neg[2]
                    || z == pos[2];
                if on_shell != invert {
                    out.insert([x, y, z]);
                    if out.len() >= cap {
                        return;
                    }
                }
            }
        }
    }
}

fn collect_sphere(out: &mut BTreeSet<Pos>, radius: i32, invert: bool, cap: usize) {
    let r = radius.max(1);
    let r_f = f64::from(r);
    let inner = (r_f - 0.85).max(0.0);
    let outer = r_f + 0.5;
    let inner2 = inner * inner;
    let outer2 = outer * outer;
    for x in -r..=r {
        for y in -r..=r {
            for z in -r..=r {
                let d2 = f64::from(x * x + y * y + z * z);
                let in_sphere = d2 <= outer2;
                let on_shell = in_sphere && d2 >= inner2;
                if (invert && d2 < inner2) || (!invert && on_shell) {
                    out.insert([x, y, z]);
                    if out.len() >= cap {
                        return;
                    }
                }
            }
        }
    }
}

fn collect_tube(out: &mut BTreeSet<Pos>, neg: Pos, pos: Pos, invert: bool, cap: usize) {
    for x in -neg[0]..=pos[0] {
        for y in -neg[1]..=pos[1] {
            for z in -neg[2]..=pos[2] {
                // Hollow tube open on +Z/-Z ends.
                let on_wall = x == -neg[0] || x == pos[0] || y == -neg[1] || y == pos[1];
                let interior = x > -neg[0] && x < pos[0] && y > -neg[1] && y < pos[1];
                if (!invert && on_wall) || (invert && interior) {
                    out.insert([x, y, z]);
                    if out.len() >= cap {
                        return;
                    }
                }
            }
        }
    }
}

fn collect_pyramid(
    out: &mut BTreeSet<Pos>,
    rx: i32,
    height: i32,
    rz: i32,
    invert: bool,
    cap: usize,
) {
    let h = height.max(1);
    for y in 0..=h {
        let t = 1.0 - (f64::from(y) / f64::from(h));
        let half_x = (f64::from(rx) * t).round() as i32;
        let half_z = (f64::from(rz) * t).round() as i32;
        for x in -half_x..=half_x {
            for z in -half_z..=half_z {
                let on_shell = y == 0 || y == h || x == -half_x || x == half_x || z == -half_z || z == half_z;
                if on_shell != invert {
                    out.insert([x, y, z]);
                    if out.len() >= cap {
                        return;
                    }
                }
            }
        }
    }
}

fn collect_cylinder(
    out: &mut BTreeSet<Pos>,
    radius: i32,
    neg_y: i32,
    pos_y: i32,
    invert: bool,
    cap: usize,
) {
    let r = radius.max(1);
    let r_f = f64::from(r);
    let inner2 = (r_f - 0.85).max(0.0).powi(2);
    let outer2 = (r_f + 0.5).powi(2);
    for y in -neg_y..=pos_y {
        for x in -r..=r {
            for z in -r..=r {
                let d2 = f64::from(x * x + z * z);
                let in_disk = d2 <= outer2;
                let on_cap = y == -neg_y || y == pos_y;
                let on_wall = in_disk && d2 >= inner2;
                let shell = (on_cap && in_disk) || on_wall;
                if (!invert && shell) || (invert && d2 < inner2 && !on_cap) {
                    out.insert([x, y, z]);
                    if out.len() >= cap {
                        return;
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Biometric Identifier
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BiometricState {
    pub active: bool,
    pub frequency: i32,
    pub fortron_stored: i32,
    pub master_uuid: Option<u128>,
    pub rights: BTreeMap<u128, u8>,
}

impl BiometricState {
    pub fn grant_all(&mut self, uuid: u128) {
        let mut mask = 0u8;
        for perm in FieldPermission::ALL {
            mask |= perm.bit();
        }
        self.rights.insert(uuid, mask);
    }

    pub fn set_permission(&mut self, uuid: u128, perm: FieldPermission, allowed: bool) {
        let entry = self.rights.entry(uuid).or_insert(0);
        if allowed {
            *entry |= perm.bit();
        } else {
            *entry &= !perm.bit();
        }
    }

    pub fn toggle_permission(&mut self, uuid: u128, perm: FieldPermission) -> bool {
        let entry = self.rights.entry(uuid).or_insert(0);
        *entry ^= perm.bit();
        (*entry & perm.bit()) != 0
    }

    pub fn is_access_granted(
        &self,
        uuid: u128,
        perm: FieldPermission,
        is_op: bool,
        cfg: &Config,
    ) -> bool {
        if !self.active {
            return true;
        }
        if cfg.allow_op_biometry_override && is_op {
            return true;
        }
        if self.master_uuid == Some(uuid) {
            return true;
        }
        self.rights
            .get(&uuid)
            .is_some_and(|mask| (mask & perm.bit()) != 0)
    }
}

// ---------------------------------------------------------------------------
// Interdiction Matrix
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterdictionState {
    pub active: bool,
    pub frequency: i32,
    pub fortron_stored: i32,
    pub confiscation_mode: ConfiscationMode,
    pub banned_items: BTreeSet<String>,
    pub modules: ModuleBag,
}

impl Default for InterdictionState {
    fn default() -> Self {
        Self {
            active: false,
            frequency: 0,
            fortron_stored: 0,
            confiscation_mode: ConfiscationMode::Blacklist,
            banned_items: BTreeSet::new(),
            modules: ModuleBag::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterdictionAction {
    Allow,
    Warn,
    ShockAndKill,
    Confiscate,
    BlockSpawn,
}

impl InterdictionState {
    pub fn fortron_capacity(&self) -> i32 {
        fortron_capacity_mb(
            INTERDICTION_BASE_CAPACITY,
            DEFAULT_CAPACITY_BOOST,
            self.modules.count(ModuleType::Capacity),
        )
    }

    pub fn action_range(&self) -> i32 {
        self.modules.count(ModuleType::Scale).max(0)
    }

    pub fn warning_range(&self) -> i32 {
        self.action_range()
            .saturating_add(self.modules.count(ModuleType::Warn).max(0))
            .saturating_add(INTERDICTION_BASE_WARN_PADDING)
    }

    pub fn amplifier(&self) -> i32 {
        (self.action_range() / 20).min(10) + 1
    }

    pub fn fortron_cost(&self) -> i32 {
        self.modules
            .total_fortron_cost(self.amplifier() as f32)
            .round() as i32
    }

    pub fn should_confiscate(&self, item_id: &str) -> bool {
        if !self.modules.has(ModuleType::Confiscation) {
            return false;
        }
        let listed = self.banned_items.contains(item_id);
        match self.confiscation_mode {
            ConfiscationMode::Blacklist => listed,
            ConfiscationMode::Whitelist => !listed,
        }
    }

    pub fn evaluate_mob_spawn(&self, matrix_pos: Pos, spawn_pos: Pos) -> InterdictionAction {
        if self.active
            && self.modules.has(ModuleType::AntiSpawn)
            && within_range(matrix_pos, spawn_pos, self.action_range())
        {
            InterdictionAction::BlockSpawn
        } else {
            InterdictionAction::Allow
        }
    }

    pub fn evaluate_player(
        &self,
        matrix_pos: Pos,
        player_pos: Pos,
        bypass_defense: bool,
        bypass_confiscation: bool,
        is_creative: bool,
        cfg: &Config,
    ) -> InterdictionAction {
        if !self.active || (is_creative && !cfg.interact_creative) {
            return InterdictionAction::Allow;
        }
        let in_action = within_range(matrix_pos, player_pos, self.action_range());
        let in_warn = within_range(matrix_pos, player_pos, self.warning_range());
        if in_action {
            if !bypass_defense && self.modules.has(ModuleType::AntiPersonnel) {
                return InterdictionAction::ShockAndKill;
            }
            if !bypass_confiscation && self.modules.has(ModuleType::Confiscation) {
                return InterdictionAction::Confiscate;
            }
        }
        if in_warn && !bypass_defense && self.modules.has(ModuleType::Warn) {
            return InterdictionAction::Warn;
        }
        InterdictionAction::Allow
    }
}

// ---------------------------------------------------------------------------
// Frequency Grid (pure in-memory index, synced with world BlockEntities)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridDevice {
    pub kind: MachineKind,
    pub dimension: String,
    pub pos: Pos,
    pub frequency: i32,
    pub active: bool,
    pub range: i32,
    pub has_anti_spawn: bool,
    pub has_block_access: bool,
    pub has_block_alter: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedFieldMeta {
    pub dimension: String,
    pub projector_pos: Pos,
    pub frequency: i32,
    pub shock_damage: f32,
    pub glow: bool,
    pub reinforced: bool,
}

#[derive(Debug, Default)]
pub struct FrequencyGrid {
    pub devices: BTreeMap<(String, Pos), GridDevice>,
    pub biometrics: BTreeMap<(String, Pos), BiometricState>,
    pub interdictions: BTreeMap<(String, Pos), InterdictionState>,
    pub fields: BTreeMap<(String, Pos), ProjectedFieldMeta>,
    pub config: Config,
}

impl FrequencyGrid {
    pub fn upsert_device(&mut self, device: GridDevice) {
        self.devices
            .insert((device.dimension.clone(), device.pos), device);
    }

    pub fn remove_device(&mut self, dimension: &str, pos: Pos) {
        let key = (dimension.to_string(), pos);
        self.devices.remove(&key);
        self.biometrics.remove(&key);
        self.interdictions.remove(&key);
        self.fields
            .retain(|(d, _), meta| !(d == dimension && meta.projector_pos == pos));
    }

    pub fn devices_on_frequency(&self, dimension: &str, origin: Pos, range: i32, freq: i32) -> Vec<GridDevice> {
        if freq == 0 {
            return Vec::new();
        }
        self.devices
            .values()
            .filter(|d| d.dimension == dimension && d.frequency == freq && within_range(origin, d.pos, range))
            .cloned()
            .collect()
    }

    pub fn is_block_spawn_prevented(&self, dimension: &str, spawn_pos: Pos) -> bool {
        self.interdictions.iter().any(|((dim, pos), state)| {
            dim == dimension
                && matches!(
                    state.evaluate_mob_spawn(*pos, spawn_pos),
                    InterdictionAction::BlockSpawn
                )
        })
    }

    pub fn is_protected_field(&self, dimension: &str, pos: Pos) -> bool {
        self.fields.contains_key(&(dimension.to_string(), pos))
    }

    pub fn check_permission(
        &self,
        dimension: &str,
        pos: Pos,
        player_uuid: u128,
        perm: FieldPermission,
        is_op: bool,
    ) -> bool {
        // Check active interdiction matrices enforcing block/defense/confiscation rules.
        for ((dim, ipos), istate) in &self.interdictions {
            if dim != dimension || !istate.active {
                continue;
            }
            let range = match perm {
                FieldPermission::UseBlocks if istate.modules.has(ModuleType::BlockAccess) => {
                    Some(istate.action_range())
                }
                FieldPermission::PlaceBlocks if istate.modules.has(ModuleType::BlockAlter) => {
                    Some(istate.action_range())
                }
                FieldPermission::BypassDefense => Some(istate.warning_range()),
                FieldPermission::BypassConfiscation => Some(istate.action_range()),
                _ => None,
            };
            let Some(r) = range else {
                continue;
            };
            if !within_range(*ipos, pos, r) {
                continue;
            }
            let mut granted = false;
            let mut any_bio = false;
            for ((bdim, _), bstate) in &self.biometrics {
                if bdim == dimension && bstate.active && bstate.frequency == istate.frequency && istate.frequency != 0 {
                    any_bio = true;
                    if bstate.is_access_granted(player_uuid, perm, is_op, &self.config) {
                        granted = true;
                        break;
                    }
                }
            }
            if (!any_bio && !(self.config.allow_op_biometry_override && is_op)) || (any_bio && !granted) {
                return false;
            }
        }
        true
    }

    /// True if two active projectors with `fusion` module share `frequency` and claim `pos`.
    pub fn has_overlapping_fusion(&self, dimension: &str, pos: Pos, frequency: i32, self_origin: Pos) -> bool {
        if frequency == 0 {
            return false;
        }
        self.fields
            .get(&(dimension.to_string(), pos))
            .is_some_and(|meta| meta.frequency == frequency && meta.projector_pos != self_origin)
    }

    pub fn summary(&self) -> (usize, usize, usize) {
        let active_devices = self.devices.values().filter(|d| d.active).count();
        (self.devices.len(), active_devices, self.fields.len())
    }
}
