//! Pure domain rules for Ars Technica (zero Horizon types; unit-tested in `tests/logic`).
//!
//! All numeric defaults and formulas are clean-room Rust implementations matching
//! `ars_technica-1.21.1-2.7.6.jar` (`Config$Common`, `SourceMotorBlockEntity`,
//! `PreciseRelayTile`, `CooldownHelper`, `TransmutationTurretTile`, `ObliterateHelper`,
//! `TechnomancerArmor`, `ATMaterials`, `DamageEvents`, `ItemRegistry`, `GlyphRegistry`).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "ars_technica";

/// Armor config defaults (`Config$Common`).
pub const ARMOR_MAX_MANA_PER_PIECE: i32 = 100;
pub const ARMOR_MAX_MANA_MIN: i32 = 0;
pub const ARMOR_MAX_MANA_MAX: i32 = 10_000;

pub const ARMOR_MANA_REGEN_PER_PIECE: i32 = 4;
pub const ARMOR_MANA_REGEN_MIN: i32 = 0;
pub const ARMOR_MANA_REGEN_MAX: i32 = 100;

pub const SCHEMATIC_CANNON_SPEED_BOOST_ENABLED: bool = true;
pub const SCHEMATIC_CANNON_SPEED_BOOST_RANGE: f64 = 8.0;

/// Source Motor defaults (`SourceMotorBlockEntity` & `Config$Common`).
pub const SOURCE_MOTOR_MAX_SPEED: i32 = 256;
pub const SOURCE_MOTOR_TICK_INTERVAL: u32 = 20;
pub const SOURCE_MOTOR_DEFAULT_MULTIPLIER: f64 = 4.0;
pub const SOURCE_MOTOR_DEFAULT_BASE_CAPACITY: f64 = 256.0;

/// Fuse fluid placement defaults (`Config$Common`).
pub const FLUID_CAN_BE_PLACED: bool = true;
pub const FLUID_SOURCES_CAN_BE_PLACED: bool = true;
pub const FLUID_MAX_PLACEMENTS_PER_FUSE: u32 = 16;

/// Cooldown tweaking defaults (`Config$Common` & `PreciseRelayTile`).
pub const RUNE_MIN_COOLDOWN_TICKS: i32 = 5;
pub const RUNE_MAX_COOLDOWN_TICKS: i32 = 600;
pub const RELAY_MIN_COOLDOWN_TICKS: i32 = 5;
pub const RELAY_MAX_COOLDOWN_TICKS: i32 = 600;
pub const DEFAULT_RELAY_COOLDOWN_TICKS: i32 = 20;
pub const WRENCH_COOLDOWN_STEP_TICKS: i32 = 5;

/// Transmutation Turret defaults (`Config$Common` & `TransmutationTurretTile`).
pub const TRANSMUTATION_TURRET_SOURCE_COST_MULTIPLIER: f64 = 2.0;
pub const TRANSMUTATION_TURRET_SOURCE_RANGE: i32 = 10;

/// Obliterate defaults (`Config$Common` & `ObliterateHelper`).
pub const OBLITERATE_FORTUNE_BASE_CHANCE: f64 = 0.15;

/// Experience gem values (`ItemRegistry`).
pub const GREATER_EXPERIENCE_VALUE: u32 = 12;
pub const GIANT_EXPERIENCE_VALUE: u32 = GREATER_EXPERIENCE_VALUE * 4; // 48
pub const GARGANTUAN_EXPERIENCE_VALUE: u32 = GIANT_EXPERIENCE_VALUE * 4; // 192

/// Block physical defaults (`BlockRegistry`).
pub const BLOCK_HARDNESS: f32 = 1.5;
pub const BLOCK_EXPLOSION_RESISTANCE: f32 = 6.0;

/// Music disc constants (`jukebox_song/pocket_factory.json` & `LootTableEvents`).
pub const POCKET_FACTORY_LENGTH_SECS: f32 = 153.6;
pub const POCKET_FACTORY_COMPARATOR_OUTPUT: u8 = 3;
pub const POCKET_FACTORY_DUNGEON_CHANCE: f32 = 0.5;
pub const SIMPLE_DUNGEON_LOOT_TABLE: &str = "minecraft:chests/simple_dungeon";
pub const POCKET_FACTORY_ITEM_ID: &str = "ars_technica:pocket_factory";

/// Manipulation school discount per armor piece (`TechnomancerArmor.getDiscount`).
pub const MANIPULATION_DISCOUNT_FRACTION: f64 = 0.2;

/// Mechanical damage mana regen effect duration (ticks).
pub const MECHANICAL_DAMAGE_REGEN_DURATION_TICKS: u32 = 200;

/// Registered block ids (without namespace).
pub const BLOCK_IDS: &[&str] = &["source_motor", "precise_relay", "transmutation_turret"];

/// Registered standalone item ids (without namespace, excluding block items and glyphs).
pub const ITEM_IDS: &[&str] = &[
    "technomancer_helmet",
    "technomancer_chestplate",
    "technomancer_leggings",
    "technomancer_boots",
    "artificer_cap",
    "artificer_tunic",
    "artificer_pants",
    "artificer_shoes",
    "machinaguard_helmet",
    "machinaguard_chestplate",
    "machinaguard_leggings",
    "machinaguard_boots",
    "runic_spanner",
    "spy_monocle",
    "transmutation_focus",
    "thread_pressure",
    "mark_of_technomancy",
    "calibrated_precision_mechanism",
    "giant_experience_gem",
    "gargantuan_experience_gem",
    "blank_disc",
    "pocket_factory",
];

/// Validate a Horizon resource identifier or path.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip an optional `ars_technica:` namespace prefix.
pub fn strip_mod_ns(id: &str) -> &str {
    id.strip_prefix("ars_technica:").unwrap_or(id)
}

/// Return the XP points granted by an Ars Technica experience gem item id.
pub fn experience_gem_value(item_id: &str) -> Option<u32> {
    match strip_mod_ns(item_id) {
        "giant_experience_gem" => Some(GIANT_EXPERIENCE_VALUE),
        "gargantuan_experience_gem" => Some(GARGANTUAN_EXPERIENCE_VALUE),
        _ => None,
    }
}

/// Press glyph operating modes (`PressMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressMode {
    Pressing,
    Packing,
    Compacting,
    HeatedCompacting,
    SuperheatedCompacting,
}

impl PressMode {
    pub const ALL: &[PressMode] = &[
        PressMode::Pressing,
        PressMode::Packing,
        PressMode::Compacting,
        PressMode::HeatedCompacting,
        PressMode::SuperheatedCompacting,
    ];

    pub fn id(self) -> &'static str {
        match self {
            PressMode::Pressing => "pressing",
            PressMode::Packing => "packing",
            PressMode::Compacting => "compacting",
            PressMode::HeatedCompacting => "heated_compacting",
            PressMode::SuperheatedCompacting => "superheated_compacting",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PressMode::Pressing => "Press",
            PressMode::Packing => "Pack",
            PressMode::Compacting => "Compact",
            PressMode::HeatedCompacting => "Heated Compact",
            PressMode::SuperheatedCompacting => "Superheated Compact",
        }
    }
}

/// Arcane Fusion heating types (`AllArcaneFusionTypes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FusionType {
    Regular,
    Heated,
    Super,
}

impl FusionType {
    pub fn id(self) -> &'static str {
        match self {
            FusionType::Regular => "regular",
            FusionType::Heated => "heated",
            FusionType::Super => "super",
        }
    }

    pub fn from_augments(has_superheat: bool, has_heat: bool) -> Self {
        if has_superheat {
            FusionType::Super
        } else if has_heat {
            FusionType::Heated
        } else {
            FusionType::Regular
        }
    }
}

/// Metadata for an Ars Technica spell glyph (`GlyphRegistry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub tier: u8,
    pub mana_cost: i32,
    pub schools: &'static [&'static str],
    pub summary: &'static str,
}

/// Complete catalog of all 11 glyphs in `ars_technica`.
pub const GLYPHS: &[GlyphSpec] = &[
    GlyphSpec {
        id: "glyph_apply",
        name: "Apply",
        tier: 1,
        mana_cost: 80,
        schools: &["manipulation"],
        summary: "Applies held/nearby item onto items or blocks (Create deploying).",
    },
    GlyphSpec {
        id: "glyph_carve",
        name: "Carve",
        tier: 1,
        mana_cost: 10,
        schools: &["manipulation"],
        summary: "Carves stones into slabs, stairs, or walls (Amplify/Dampen).",
    },
    GlyphSpec {
        id: "glyph_fuse",
        name: "Fuse",
        tier: 1,
        mana_cost: 75,
        schools: &["manipulation"],
        summary: "Fuses items with optional heat/superheat mixing recipes.",
    },
    GlyphSpec {
        id: "glyph_insert",
        name: "Insert",
        tier: 1,
        mana_cost: 15,
        schools: &["manipulation"],
        summary: "Inserts nearby item entities into adjacent containers.",
    },
    GlyphSpec {
        id: "glyph_obliterate",
        name: "Obliterate",
        tier: 3,
        mana_cost: 100,
        schools: &["manipulation"],
        summary: "Smashes items with an arcane hammer for crushing recipes.",
    },
    GlyphSpec {
        id: "glyph_pack",
        name: "Pack",
        tier: 1,
        mana_cost: 10,
        schools: &["manipulation"],
        summary: "Compacts items via 2x2/3x3 packing recipes.",
    },
    GlyphSpec {
        id: "glyph_polish",
        name: "Polish",
        tier: 2,
        mana_cost: 120,
        schools: &["manipulation"],
        summary: "Polishes items using Create sandpaper polishing recipes.",
    },
    GlyphSpec {
        id: "glyph_press",
        name: "Press",
        tier: 2,
        mana_cost: 100,
        schools: &["manipulation"],
        summary: "Flattens/compacts items with an arcane press.",
    },
    GlyphSpec {
        id: "glyph_superheat",
        name: "Superheat",
        tier: 3,
        mana_cost: 150,
        schools: &["fire"],
        summary: "Augment that upgrades Fuse/Press to superheated recipes.",
    },
    GlyphSpec {
        id: "glyph_telefeast",
        name: "Telefeast",
        tier: 2,
        mana_cost: 10,
        schools: &["manipulation"],
        summary: "Consumes food or potion remotely into the caster.",
    },
    GlyphSpec {
        id: "glyph_whirl",
        name: "Whirl",
        tier: 2,
        mana_cost: 40,
        schools: &["manipulation", "air"],
        summary: "Summons an arcane whirl for washing/haunting/smoking/blasting.",
    },
];

pub fn find_glyph(id: &str) -> Option<&'static GlyphSpec> {
    let name = strip_mod_ns(id);
    GLYPHS.iter().find(|g| g.id == name)
}

pub fn is_glyph(id: &str) -> bool {
    find_glyph(id).is_some()
}

/// Pure simulation state for a `source_motor` block entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceMotorState {
    pub speed_rpm: i32,
    /// Percentage in `0..=100`.
    pub stress_units_ratio: i32,
    pub fueled: bool,
    pub has_redstone_signal: bool,
    pub over_stressed: bool,
    pub tick_count: u32,
}

impl Default for SourceMotorState {
    fn default() -> Self {
        Self {
            speed_rpm: 16,
            stress_units_ratio: 100,
            fueled: false,
            has_redstone_signal: false,
            over_stressed: false,
            tick_count: 0,
        }
    }
}

/// Outcome returned from stepping a `SourceMotorState` by one server tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotorTickOutcome {
    pub consumed_source: i32,
    pub fueled_changed: bool,
    pub now_fueled: bool,
}

impl SourceMotorState {
    pub fn new(speed_rpm: i32, stress_units_ratio: i32) -> Self {
        let mut s = Self::default();
        s.set_speed(speed_rpm);
        s.set_stress_ratio(stress_units_ratio);
        s
    }

    pub fn set_speed(&mut self, rpm: i32) {
        self.speed_rpm = rpm.clamp(-SOURCE_MOTOR_MAX_SPEED, SOURCE_MOTOR_MAX_SPEED);
    }

    pub fn set_stress_ratio(&mut self, ratio_pct: i32) {
        self.stress_units_ratio = ratio_pct.clamp(0, 100);
    }

    pub fn set_powered(&mut self, powered: bool) -> bool {
        let was_active = !self.has_redstone_signal && self.fueled;
        self.has_redstone_signal = powered;
        let is_active = !self.has_redstone_signal && self.fueled;
        was_active != is_active
    }

    /// `generatedStressUnitsRatio / 100.0` (`SourceMotorBlockEntity.getStressCapacityMultiplier`).
    pub fn stress_capacity_multiplier(&self) -> f32 {
        self.stress_units_ratio as f32 / 100.0
    }

    /// `round(base_capacity * ratio / 100.0)` (`SourceMotorBlockEntity.calculateAddedStressCapacity`).
    pub fn added_stress_capacity(&self, base_capacity: f64) -> i32 {
        (self.stress_capacity_multiplier() as f64 * base_capacity).round() as i32
    }

    /// Exact source cost per consumption interval (`SourceMotorBlockEntity.getSourceCost`).
    pub fn source_cost(&self, multiplier_cfg: f64) -> i32 {
        if self.over_stressed {
            return 0;
        }
        let abs_speed = self.speed_rpm.abs() as f64;
        let scaled = abs_speed * multiplier_cfg;
        let ratio = self.stress_capacity_multiplier() as f64;
        if ratio == 0.0 {
            return 0;
        }
        let rounded = (ratio * scaled).round() as i32;
        if rounded == 0 {
            1
        } else {
            rounded
        }
    }

    /// Generated speed (`SourceMotorBlockEntity.getGeneratedSpeed`).
    pub fn generated_speed(&self) -> i32 {
        if !self.fueled || self.has_redstone_signal {
            0
        } else {
            self.speed_rpm
        }
    }

    /// Step the motor by one server tick. Every `SOURCE_MOTOR_TICK_INTERVAL` ticks, when not
    /// powered by redstone, attempts to draw `source_cost(multiplier_cfg)` from `available_source`.
    pub fn step_tick(&mut self, available_source: i32, multiplier_cfg: f64) -> MotorTickOutcome {
        self.tick_count = self.tick_count.wrapping_add(1);
        if self.tick_count % SOURCE_MOTOR_TICK_INTERVAL != 0 || self.has_redstone_signal {
            return MotorTickOutcome {
                consumed_source: 0,
                fueled_changed: false,
                now_fueled: self.fueled,
            };
        }
        let cost = self.source_cost(multiplier_cfg);
        if cost == 0 {
            return MotorTickOutcome {
                consumed_source: 0,
                fueled_changed: false,
                now_fueled: self.fueled,
            };
        }
        let has_enough = available_source >= cost;
        let changed = has_enough != self.fueled;
        self.fueled = has_enough;
        MotorTickOutcome {
            consumed_source: if has_enough { cost } else { 0 },
            fueled_changed: changed,
            now_fueled: self.fueled,
        }
    }
}

/// Pure state for a `precise_relay` block entity (`PreciseRelayTile`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreciseRelayState {
    /// `-1` means default (20 ticks).
    pub custom_cooldown_ticks: i32,
}

impl Default for PreciseRelayState {
    fn default() -> Self {
        Self {
            custom_cooldown_ticks: -1,
        }
    }
}

impl PreciseRelayState {
    pub fn effective_cooldown(&self) -> i32 {
        if self.custom_cooldown_ticks < 0 {
            DEFAULT_RELAY_COOLDOWN_TICKS
        } else {
            self.custom_cooldown_ticks
        }
    }

    pub fn set_cooldown(&mut self, ticks: i32, min_ticks: i32, max_ticks: i32) {
        self.custom_cooldown_ticks = ticks.clamp(min_ticks, max_ticks);
    }

    pub fn adjust_cooldown(&mut self, delta: i32, min_ticks: i32, max_ticks: i32) -> i32 {
        let next = (self.effective_cooldown() + delta).clamp(min_ticks, max_ticks);
        self.custom_cooldown_ticks = next;
        next
    }

    /// Animation speed scaling matching `PreciseRelayTile.tick`: `20.0 / max(cooldown, 1)`.
    pub fn animation_speed(&self) -> f64 {
        let denom = if self.custom_cooldown_ticks <= 0 {
            if self.custom_cooldown_ticks == 0 {
                1
            } else {
                DEFAULT_RELAY_COOLDOWN_TICKS
            }
        } else {
            self.custom_cooldown_ticks
        };
        20.0 / denom as f64
    }
}

/// Exact text formatting from `CooldownHelper.getCooldownText`.
pub fn cooldown_text(ticks: i32) -> String {
    if ticks == 0 {
        return "0".to_string();
    }
    let seconds = ticks / 20;
    let rem_ticks = ticks % 20;
    let mut out = String::new();
    if seconds > 0 {
        out.push_str(&format!("{seconds}s"));
    }
    if seconds > 0 && rem_ticks > 0 {
        out.push(' ');
    }
    if rem_ticks != 0 {
        out.push_str(&format!("{rem_ticks}t"));
    }
    out
}

/// Compute Transmutation Turret source cost (`TransmutationTurretTile.getManaCost`).
pub fn transmutation_turret_cost(base_spell_cost: i32, multiplier: f64) -> i32 {
    (base_spell_cost as f64 * multiplier) as i32
}

/// Exact fortune multiplier from `ObliterateHelper.getFortuneChanceMultiplier`.
pub fn obliterate_fortune_multiplier(fortune_level: i32, base_chance: f64) -> f32 {
    if fortune_level <= 0 {
        return 1.0;
    }
    (1.0 + 2.0 * base_chance * (1.0 - 0.5_f64.powi(fortune_level))) as f32
}

/// Check if an Obliterate drop chance is capped (`ObliterateHelper.isChanceCapped`).
pub fn is_obliterate_chance_capped(chance: f32) -> bool {
    chance >= 1.0
}

/// Armor tiers from `ATMaterials`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmorTier {
    /// Artificer's set (light).
    Light,
    /// Technomancer's set (medium).
    Medium,
    /// Machinaguard's set (heavy).
    Heavy,
}

/// Exact armor statistics from `ATMaterials` & `TechnomancerArmor`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorSetStats {
    pub tier: ArmorTier,
    pub name: &'static str,
    /// `[helmet, chestplate, leggings, boots]`.
    pub protection: [u32; 4],
    pub enchantability: u32,
    pub toughness: f32,
    pub knockback_resistance: f32,
    pub durability_multiplier: u32,
    pub min_perk_tier: u8,
}

pub const ARMOR_SETS: &[ArmorSetStats] = &[
    ArmorSetStats {
        tier: ArmorTier::Light,
        name: "Artificer",
        protection: [2, 6, 5, 2],
        enchantability: 50,
        toughness: 1.0,
        knockback_resistance: 0.0,
        durability_multiplier: 30,
        min_perk_tier: 2,
    },
    ArmorSetStats {
        tier: ArmorTier::Medium,
        name: "Technomancer",
        protection: [3, 8, 6, 3],
        enchantability: 40,
        toughness: 2.0,
        knockback_resistance: 0.0,
        durability_multiplier: 30,
        min_perk_tier: 2,
    },
    ArmorSetStats {
        tier: ArmorTier::Heavy,
        name: "Machinaguard",
        protection: [4, 10, 7, 4],
        enchantability: 30,
        toughness: 4.0,
        knockback_resistance: 0.05,
        durability_multiplier: 30,
        min_perk_tier: 2,
    },
];

pub fn armor_stats_for_tier(tier: ArmorTier) -> &'static ArmorSetStats {
    match tier {
        ArmorTier::Light => &ARMOR_SETS[0],
        ArmorTier::Medium => &ARMOR_SETS[1],
        ArmorTier::Heavy => &ARMOR_SETS[2],
    }
}

pub fn armor_stats_of(item_id: &str) -> Option<&'static ArmorSetStats> {
    armor_tier_of(item_id).map(armor_stats_for_tier)
}

pub fn armor_tier_of(item_id: &str) -> Option<ArmorTier> {
    match strip_mod_ns(item_id) {
        "artificer_cap" | "artificer_tunic" | "artificer_pants" | "artificer_shoes" => {
            Some(ArmorTier::Light)
        }
        "technomancer_helmet"
        | "technomancer_chestplate"
        | "technomancer_leggings"
        | "technomancer_boots" => Some(ArmorTier::Medium),
        "machinaguard_helmet"
        | "machinaguard_chestplate"
        | "machinaguard_leggings"
        | "machinaguard_boots" => Some(ArmorTier::Heavy),
        _ => None,
    }
}

pub fn is_technica_armor(item_id: &str) -> bool {
    armor_tier_of(item_id).is_some()
}

pub fn is_full_set_worn(pieces: usize) -> bool {
    pieces >= 4
}

pub fn armor_max_mana_bonus(pieces: usize) -> i32 {
    pieces as i32 * ARMOR_MAX_MANA_PER_PIECE
}

pub fn armor_mana_regen_bonus(pieces: usize) -> i32 {
    pieces as i32 * ARMOR_MANA_REGEN_PER_PIECE
}

/// Exact spell mana discount from `TechnomancerArmor.getDiscount`:
/// `ceil(sum(0.2 * part_cost for part in spell if part is Manipulation school))`.
pub fn manipulation_mana_discount(parts: &[(i32, bool)]) -> i32 {
    let total: f64 = parts
        .iter()
        .filter(|(_, is_manip)| *is_manip)
        .map(|(cost, _)| MANIPULATION_DISCOUNT_FRACTION * (*cost as f64))
        .sum();
    total.ceil() as i32
}

/// Exact mechanical damage type check from `DamageEvents.isMechanicalDamageSource`.
pub fn is_mechanical_damage(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "create:crush"
            | "create:cuckoo_surprise"
            | "create:drill"
            | "create:roller"
            | "create:saw"
            | "create:run_over"
    )
}

/// Outcome of `DamageEvents.bypassRes`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MechanicalDamageResult {
    pub final_damage: f32,
    pub mana_restored: f32,
    pub mana_regen_duration_ticks: u32,
    pub mana_regen_amplifier: u32,
}

/// Exact mitigation math from `DamageEvents.bypassRes`.
pub fn mechanical_damage_mitigation(pieces_worn: usize, raw_amount: f32) -> MechanicalDamageResult {
    let pieces = pieces_worn.min(4);
    if pieces == 0 {
        return MechanicalDamageResult {
            final_damage: raw_amount,
            mana_restored: 0.0,
            mana_regen_duration_ticks: 0,
            mana_regen_amplifier: 0,
        };
    }
    let mana_restored = if pieces > 3 { raw_amount * 5.0 } else { 0.0 };
    let effective = if pieces == 4 { 8 } else { pieces };
    let final_damage = (raw_amount * (1.0 - effective as f32 / 10.0)).max(0.0);
    MechanicalDamageResult {
        final_damage,
        mana_restored,
        mana_regen_duration_ticks: MECHANICAL_DAMAGE_REGEN_DURATION_TICKS,
        mana_regen_amplifier: (pieces / 2) as u32,
    }
}

/// Format `/ars_technica glyphs` output.
pub fn format_glyphs_summary() -> String {
    let mut lines = Vec::with_capacity(GLYPHS.len() + 1);
    lines.push(format!("Ars Technica glyphs ({}):", GLYPHS.len()));
    for g in GLYPHS {
        lines.push(format!(
            "  {} (T{}, {} mana, [{}])",
            g.id,
            g.tier,
            g.mana_cost,
            g.schools.join(", ")
        ));
    }
    lines.join("\n")
}

/// Format `/ars_technica armor` output.
pub fn format_armor_summary() -> String {
    let mut lines = Vec::with_capacity(ARMOR_SETS.len() + 2);
    lines.push("Ars Technica armor sets (mech dmg: -10%/pc, -80% full + 5x mana):".to_string());
    for set in ARMOR_SETS {
        let total_prot: u32 = set.protection.iter().sum();
        lines.push(format!(
            "  {} ({:?}): prot {:?} ({}), tough {}, kb {}, ench {}",
            set.name,
            set.tier,
            set.protection,
            total_prot,
            set.toughness,
            set.knockback_resistance,
            set.enchantability
        ));
    }
    lines.push(format!(
        "  Mana bonus per piece: +{} max mana, +{} regen/sec",
        ARMOR_MAX_MANA_PER_PIECE, ARMOR_MANA_REGEN_PER_PIECE
    ));
    lines.join("\n")
}

/// Format `/ars_technica motor <rpm> <ratio>` calculation.
pub fn format_motor_calc(rpm: i32, ratio_pct: i32) -> String {
    let state = SourceMotorState::new(rpm, ratio_pct);
    let cap = state.added_stress_capacity(SOURCE_MOTOR_DEFAULT_BASE_CAPACITY);
    let cost = state.source_cost(SOURCE_MOTOR_DEFAULT_MULTIPLIER);
    format!(
        "Source Motor: {} RPM @ {}% ratio => {} SU capacity, {} source/sec (mul={:.1})",
        state.speed_rpm, state.stress_units_ratio, cap, cost, SOURCE_MOTOR_DEFAULT_MULTIPLIER
    )
}

/// Format `/ars_technica obliterate <fortune_level>` calculation.
pub fn format_obliterate_calc(fortune_level: i32) -> String {
    let mult = obliterate_fortune_multiplier(fortune_level, OBLITERATE_FORTUNE_BASE_CHANCE);
    format!(
        "Obliterate Fortune {}: multiplier={:.3}x (base_chance={:.2})",
        fortune_level, mult, OBLITERATE_FORTUNE_BASE_CHANCE
    )
}

/// Format `/ars_technica damage <pieces> <amount>` calculation.
pub fn format_damage_calc(pieces_worn: i32, raw_amount: f64) -> String {
    let pieces = pieces_worn.clamp(0, 4) as usize;
    let raw = raw_amount.max(0.0) as f32;
    let outcome = mechanical_damage_mitigation(pieces, raw);
    format!(
        "Mechanical damage ({} pc, raw {:.2}): final={:.2}, mana_restored={:.2}, regen={}t amp={}",
        pieces,
        raw,
        outcome.final_damage,
        outcome.mana_restored,
        outcome.mana_regen_duration_ticks,
        outcome.mana_regen_amplifier
    )
}

/// Clean-room tooltip lines for any Ars Technica item or block item id.
pub fn tooltip_lines(item_id: &str) -> Vec<String> {
    let name = strip_mod_ns(item_id);
    if let Some(g) = find_glyph(name) {
        return vec![
            format!(
                "Tier {} | {} mana | [{}]",
                g.tier,
                g.mana_cost,
                g.schools.join(", ")
            ),
            g.summary.to_string(),
        ];
    }
    if let Some(set) = armor_stats_of(name) {
        let total_prot: u32 = set.protection.iter().sum();
        return vec![
            format!(
                "{} set ({:?}): total prot {}, tough {}, kb {}, ench {}",
                set.name, set.tier, total_prot, set.toughness, set.knockback_resistance, set.enchantability
            ),
            format!(
                "+{} max mana, +{} regen/s per piece; -10%/pc mech dmg (-80% full + 5x mana)",
                ARMOR_MAX_MANA_PER_PIECE, ARMOR_MANA_REGEN_PER_PIECE
            ),
        ];
    }
    match name {
        "source_motor" => vec![
            format!(
                "Generates up to {} RPM (base {} SU, {:.1}x source cost)",
                SOURCE_MOTOR_MAX_SPEED, SOURCE_MOTOR_DEFAULT_BASE_CAPACITY, SOURCE_MOTOR_DEFAULT_MULTIPLIER
            ),
            "Right-click with Arcane Wrench to adjust speed (sneak to decrease).".to_string(),
        ],
        "precise_relay" => vec![
            format!(
                "Configurable relay cooldown: {}t-{}t (default {}t)",
                RELAY_MIN_COOLDOWN_TICKS, RELAY_MAX_COOLDOWN_TICKS, DEFAULT_RELAY_COOLDOWN_TICKS
            ),
            "Right-click with Arcane Wrench to step by 5t (sneak to decrease).".to_string(),
        ],
        "transmutation_turret" => vec![
            format!(
                "Spell turret: {:.1}x source cost, {} block range",
                TRANSMUTATION_TURRET_SOURCE_COST_MULTIPLIER, TRANSMUTATION_TURRET_SOURCE_RANGE
            ),
            "Full casting requires Ars Nouveau spell network.".to_string(),
        ],
        "runic_spanner" => vec![
            "Adjusts Source Motor RPM and Precise Relay cooldown.".to_string(),
            "Right-click block to increase, sneak + right-click to decrease.".to_string(),
        ],
        "spy_monocle" => vec![
            "Optical zoom accessory (Curios slot pending Horizon API).".to_string(),
        ],
        "transmutation_focus" => vec![
            "Adds Fortune augment to transmutation spells (Curios pending).".to_string(),
        ],
        "thread_pressure" => vec![
            "Armor thread storing pressurized air for technomancy tools.".to_string(),
        ],
        "mark_of_technomancy" => vec![
            "High-tier crafting sigil for technomancer armor upgrades.".to_string(),
        ],
        "calibrated_precision_mechanism" => vec![
            "Arcane-calibrated clockwork core used in Source Motors.".to_string(),
        ],
        "giant_experience_gem" => vec![
            format!("Use to absorb +{} experience points.", GIANT_EXPERIENCE_VALUE),
        ],
        "gargantuan_experience_gem" => vec![
            format!("Use to absorb +{} experience points.", GARGANTUAN_EXPERIENCE_VALUE),
        ],
        "blank_disc" => vec![
            "Unrecorded music disc used to craft Pocket Factory.".to_string(),
        ],
        "pocket_factory" => vec![
            format!(
                "Length {:.1}s | comparator {} | dungeon loot {:.0}%",
                POCKET_FACTORY_LENGTH_SECS,
                POCKET_FACTORY_COMPARATOR_OUTPUT,
                POCKET_FACTORY_DUNGEON_CHANCE * 100.0
            ),
            "Plays vanilla cat fallback until local jar audio is layered.".to_string(),
        ],
        _ => Vec::new(),
    }
}

/// Format `/ars_technica info <item:id>` output for any registered block, item, or glyph.
pub fn format_item_info(item_id: &str) -> String {
    let name = strip_mod_ns(item_id);
    let full = format!("{MOD_ID}:{name}");
    let known = BLOCK_IDS.contains(&name) || ITEM_IDS.contains(&name) || is_glyph(name);
    if !known {
        return format!("Unknown ars_technica id '{item_id}'.");
    }
    let lines = tooltip_lines(name);
    if lines.is_empty() {
        full
    } else {
        format!("{full}: {}", lines.join(" | "))
    }
}
