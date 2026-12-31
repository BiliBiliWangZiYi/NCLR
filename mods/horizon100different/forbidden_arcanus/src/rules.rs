//! Pure domain rules for Forbidden Arcanus (`forbidden_arcanus`).
//!
//! Zero Horizon types — unit-tested standalone in `tests/logic/`.
//! Numeric constants, ritual definitions, enhancer multipliers, residue types,
//! Clibano fire types, tool tiers, armor materials, and multiblock patterns
//! match `forbidden_arcanus-1.21.1-2.6.2.jar` verbatim (clean-room rewrite).

use std::collections::BTreeMap;

/// Mod namespace identifier.
pub const MOD_ID: &str = "forbidden_arcanus";

/// Validate a Horizon resource identifier or bare path segment.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Deterministic xorshift64 PRNG (no OS entropy, no float drift).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed } }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns a value in `0.0..1.0`.
    pub fn next_unit_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }

    /// Returns `true` with probability `chance` clamped to `0.0..=1.0`.
    pub fn roll(&mut self, chance: f64) -> bool {
        if chance <= 0.0 {
            return false;
        }
        if chance >= 1.0 {
            return true;
        }
        self.next_unit_f64() < chance
    }
}

// ---------------------------------------------------------------------------
// 1. Essence & Aureal System
// ---------------------------------------------------------------------------

/// Base player Aureal capacity.
pub const PLAYER_AUREAL_BASE_MAX: u32 = 100;
/// Maximum player corruption value.
pub const PLAYER_CORRUPTION_MAX: u32 = 100;
/// Aureal restored by drinking an Aureal Bottle.
pub const AUREAL_BOTTLE_RESTORE: u32 = 100;
/// Drink duration of an Aureal Bottle in ticks (`AurealBottleItem.USE_DURATION`).
pub const AUREAL_BOTTLE_USE_TICKS: u32 = 32;
/// Default Aureal Tank capacity (`AurealTankItem.DEFAULT_CAPACITY`).
pub const AUREAL_TANK_DEFAULT_CAPACITY: u32 = 100;
/// Maximum Aureal Tank capacity (`AurealTankItem.MAX_CAPACITY`).
pub const AUREAL_TANK_MAX_CAPACITY: u32 = 3000;
/// Maximum Blood stored in a Blood Test Tube (`BloodTestTubeItem.MAX_BLOOD`).
pub const BLOOD_TEST_TUBE_MAX: u32 = 3000;
/// Default Eternal Stella repair charges.
pub const ETERNAL_STELLA_USES: u8 = 3;
/// Ritual lightning counter threshold (`RitualManager.LIGHTNING_COUNTER_THRESHOLD`).
pub const RITUAL_LIGHTNING_THRESHOLD: u32 = 300;
/// Pedestal visual item height constant (`RitualManager.PEDESTAL_ITEM_HEIGHT`).
pub const PEDESTAL_ITEM_HEIGHT: u32 = 140;

/// The four essence types of Forbidden Arcanus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EssenceType {
    Aureal,
    Souls,
    Blood,
    Experience,
}

impl EssenceType {
    pub const ALL: [Self; 4] = [Self::Aureal, Self::Souls, Self::Blood, Self::Experience];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aureal => "aureal",
            Self::Souls => "souls",
            Self::Blood => "blood",
            Self::Experience => "experience",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "aureal" => Some(Self::Aureal),
            "souls" | "soul" => Some(Self::Souls),
            "blood" => Some(Self::Blood),
            "experience" | "xp" => Some(Self::Experience),
            _ => None,
        }
    }
}

/// Four-channel essence pool (used for Hephaestus Forges and ritual costs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EssencePool {
    pub aureal: u32,
    pub souls: u32,
    pub blood: u32,
    pub experience: u32,
}

impl EssencePool {
    pub const ZERO: Self = Self { aureal: 0, souls: 0, blood: 0, experience: 0 };

    pub const fn new(aureal: u32, souls: u32, blood: u32, experience: u32) -> Self {
        Self { aureal, souls, blood, experience }
    }

    pub const fn get(self, ty: EssenceType) -> u32 {
        match ty {
            EssenceType::Aureal => self.aureal,
            EssenceType::Souls => self.souls,
            EssenceType::Blood => self.blood,
            EssenceType::Experience => self.experience,
        }
    }

    pub fn set(&mut self, ty: EssenceType, value: u32) {
        match ty {
            EssenceType::Aureal => self.aureal = value,
            EssenceType::Souls => self.souls = value,
            EssenceType::Blood => self.blood = value,
            EssenceType::Experience => self.experience = value,
        }
    }

    pub fn add_clamped(&mut self, ty: EssenceType, amount: u32, cap: u32) -> u32 {
        let cur = self.get(ty);
        let room = cap.saturating_sub(cur);
        let added = amount.min(room);
        self.set(ty, cur + added);
        added
    }

    pub const fn covers(self, cost: Self) -> bool {
        self.aureal >= cost.aureal
            && self.souls >= cost.souls
            && self.blood >= cost.blood
            && self.experience >= cost.experience
    }

    pub fn subtract(&mut self, cost: Self) -> bool {
        if !self.covers(cost) {
            return false;
        }
        self.aureal -= cost.aureal;
        self.souls -= cost.souls;
        self.blood -= cost.blood;
        self.experience -= cost.experience;
        true
    }
}

/// Per-player Aureal & Corruption state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerAureal {
    pub aureal: u32,
    pub max_aureal: u32,
    pub corruption: u32,
    pub amulet_active: bool,
    pub wardstone_active: bool,
}

impl Default for PlayerAureal {
    fn default() -> Self {
        Self {
            aureal: PLAYER_AUREAL_BASE_MAX,
            max_aureal: PLAYER_AUREAL_BASE_MAX,
            corruption: 0,
            amulet_active: false,
            wardstone_active: false,
        }
    }
}

impl PlayerAureal {
    pub fn add_aureal(&mut self, amount: u32) -> u32 {
        let room = self.max_aureal.saturating_sub(self.aureal);
        let added = amount.min(room);
        self.aureal += added;
        added
    }

    pub fn spend_aureal(&mut self, amount: u32) -> bool {
        if self.aureal < amount {
            return false;
        }
        self.aureal -= amount;
        true
    }

    pub fn add_corruption(&mut self, amount: u32) {
        let effective = if self.wardstone_active { amount / 2 } else { amount };
        self.corruption = self.corruption.saturating_add(effective).min(PLAYER_CORRUPTION_MAX);
    }

    pub fn reduce_corruption(&mut self, amount: u32) {
        self.corruption = self.corruption.saturating_sub(amount);
    }

    /// Passive tick every `interval` ticks (e.g. 200 ticks = 10s).
    pub fn passive_tick(&mut self) {
        if self.wardstone_active {
            self.reduce_corruption(1);
        }
        if self.corruption < 50 && self.aureal < self.max_aureal {
            self.add_aureal(1);
        }
    }

    /// Corruption tier: 0 = pure, 1 = uneasy (>=25), 2 = tainted (>=50), 3 = corrupted (>=75).
    pub const fn corruption_stage(&self) -> u8 {
        if self.corruption >= 75 {
            3
        } else if self.corruption >= 50 {
            2
        } else if self.corruption >= 25 {
            1
        } else {
            0
        }
    }
}

/// Aureal Tank item state (`AurealTankItem`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AurealTank {
    pub amount: u32,
    pub capacity: u32,
}

impl Default for AurealTank {
    fn default() -> Self {
        Self { amount: 0, capacity: AUREAL_TANK_DEFAULT_CAPACITY }
    }
}

impl AurealTank {
    pub fn new(amount: u32, capacity: u32) -> Self {
        let cap = capacity.clamp(AUREAL_TANK_DEFAULT_CAPACITY, AUREAL_TANK_MAX_CAPACITY);
        Self { amount: amount.min(cap), capacity: cap }
    }

    pub const fn is_max_tier(&self) -> bool {
        self.capacity >= AUREAL_TANK_MAX_CAPACITY
    }

    /// Fill stage `0..=3` matching `aureal_tank_0..3` item model predicates.
    pub fn fill_stage(&self) -> u8 {
        if self.capacity == 0 || self.amount == 0 {
            0
        } else {
            let pct = (u64::from(self.amount) * 100) / u64::from(self.capacity);
            match pct {
                0..=24 => 0,
                25..=59 => 1,
                60..=94 => 2,
                _ => 3,
            }
        }
    }

    /// `forbidden_arcanus:combine_aureal_tank`: merges stored Aureal and capacity up to `MAX_CAPACITY`.
    pub fn combine(self, other: Self) -> Self {
        let capacity = (self.capacity.saturating_add(other.capacity)).min(AUREAL_TANK_MAX_CAPACITY);
        let amount = (self.amount.saturating_add(other.amount)).min(capacity);
        Self { amount, capacity }
    }
}

/// Blood Test Tube item state (`BloodTestTubeItem`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BloodTestTube {
    pub blood: u32,
}

impl BloodTestTube {
    pub fn new(blood: u32) -> Self {
        Self { blood: blood.min(BLOOD_TEST_TUBE_MAX) }
    }

    pub fn add(&mut self, amount: u32) -> u32 {
        let room = BLOOD_TEST_TUBE_MAX.saturating_sub(self.blood);
        let added = amount.min(room);
        self.blood += added;
        added
    }

    pub fn drain_up_to(&mut self, max: u32) -> u32 {
        let taken = self.blood.min(max);
        self.blood -= taken;
        taken
    }

    /// Fill stage `0..=5` matching `blood_test_tube_0..5`.
    pub fn fill_stage(&self) -> u8 {
        if self.blood == 0 {
            0
        } else {
            let step = (u64::from(self.blood) * 5) / u64::from(BLOOD_TEST_TUBE_MAX);
            (step as u8).clamp(1, 5)
        }
    }
}

/// Blood gained when killing a mob of type `kind` with a Blood Test Tube in inventory.
pub fn mob_blood_yield(kind: &str) -> u32 {
    let name = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match name {
        "ender_dragon" | "wither" | "warden" => 500,
        "elder_guardian" | "ravager" | "iron_golem" => 250,
        "piglin_brute" | "vindicator" | "evoker" | "witch" | "enderman" | "blaze" | "ghast" => 100,
        "zombie" | "skeleton" | "creeper" | "spider" | "cave_spider" | "drowned" | "husk"
        | "stray" | "pillager" | "zombified_piglin" | "piglin" | "magma_cube" | "slime" => 60,
        "bat" | "silverfish" | "endermite" | "chicken" | "rabbit" | "cod" | "salmon" => 20,
        "armor_stand" => 0,
        _ => 40,
    }
}

/// Souls extracted from Soul Sand / Soulless Sand or dropped by mobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoulKind {
    Soul,
    CorruptSoul,
    EnchantedSoul,
}

impl SoulKind {
    pub const fn item_id(self) -> &'static str {
        match self {
            Self::Soul => "forbidden_arcanus:soul",
            Self::CorruptSoul => "forbidden_arcanus:corrupt_soul",
            Self::EnchantedSoul => "forbidden_arcanus:enchanted_soul",
        }
    }

    pub const fn forge_essence_value(self) -> u32 {
        match self {
            Self::Soul => 1,
            Self::CorruptSoul => 2,
            Self::EnchantedSoul => 5,
        }
    }
}

/// Extract a soul kind when using a Soul Extractor on a valid block.
pub fn soul_extractor_result(block_id: &str, rng: &mut DeterministicRng) -> Option<SoulKind> {
    match block_id {
        "minecraft:soul_sand" | "minecraft:soul_soil" => {
            let r = rng.next_unit_f64();
            if r < 0.05 {
                Some(SoulKind::EnchantedSoul)
            } else if r < 0.25 {
                Some(SoulKind::CorruptSoul)
            } else {
                Some(SoulKind::Soul)
            }
        }
        "forbidden_arcanus:soulless_sand" => None,
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 2. Hephaestus Forge Tiers, Enhancers, Rituals & State Machine
// ---------------------------------------------------------------------------

/// Hephaestus Forge tiers 1..=5 with exact essence caps from `HephaestusForgeLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ForgeTier {
    One = 1,
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
}

impl ForgeTier {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::One),
            2 => Some(Self::Two),
            3 => Some(Self::Three),
            4 => Some(Self::Four),
            5 => Some(Self::Five),
            _ => None,
        }
    }

    pub const fn block_id(self) -> &'static str {
        match self {
            Self::One => "forbidden_arcanus:hephaestus_forge_tier_1",
            Self::Two => "forbidden_arcanus:hephaestus_forge_tier_2",
            Self::Three => "forbidden_arcanus:hephaestus_forge_tier_3",
            Self::Four => "forbidden_arcanus:hephaestus_forge_tier_4",
            Self::Five => "forbidden_arcanus:hephaestus_forge_tier_5",
        }
    }

    /// Exact essence storage capacities `(aureal, souls, blood, experience)` from `HephaestusForgeLevel`.
    pub const fn max_essences(self) -> EssencePool {
        match self {
            Self::One => EssencePool::new(1000, 10, 10000, 900),
            Self::Two => EssencePool::new(3000, 50, 15000, 1350),
            Self::Three => EssencePool::new(5000, 100, 30000, 2500),
            Self::Four => EssencePool::new(10000, 500, 50000, 5000),
            Self::Five => EssencePool::new(20000, 1000, 100000, 7500),
        }
    }
}

/// All 7 enhancer definitions from `data/forbidden_arcanus/forbidden_arcanus/enhancer/definition/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Enhancer {
    ArtisanRelic,
    CrescentMoon,
    CrimsonStone,
    DivinePact,
    Elementarium,
    MaledictusPact,
    SoulCrimsonStone,
}

impl Enhancer {
    pub const ALL: [Self; 7] = [
        Self::ArtisanRelic,
        Self::CrescentMoon,
        Self::CrimsonStone,
        Self::DivinePact,
        Self::Elementarium,
        Self::MaledictusPact,
        Self::SoulCrimsonStone,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::ArtisanRelic => "forbidden_arcanus:artisan_relic",
            Self::CrescentMoon => "forbidden_arcanus:crescent_moon",
            Self::CrimsonStone => "forbidden_arcanus:crimson_stone",
            Self::DivinePact => "forbidden_arcanus:divine_pact",
            Self::Elementarium => "forbidden_arcanus:elementarium",
            Self::MaledictusPact => "forbidden_arcanus:maledictus_pact",
            Self::SoulCrimsonStone => "forbidden_arcanus:soul_crimson_stone",
        }
    }

    pub fn from_item_id(item_id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.id() == item_id)
    }

    /// Essence cost multiplier for `essence` given `day_time` (`0..=23999`).
    pub fn essence_cost_multiplier(self, essence: EssenceType, day_time: u64) -> f64 {
        let t = day_time % 24000;
        match (self, essence) {
            (Self::ArtisanRelic, EssenceType::Experience) => 0.75,
            (Self::CrescentMoon, EssenceType::Aureal) => {
                if (13000..=22999).contains(&t) {
                    0.99
                } else {
                    0.9
                }
            }
            (Self::CrimsonStone, EssenceType::Souls) => 0.5,
            (Self::SoulCrimsonStone, _) => 0.0,
            _ => 1.0,
        }
    }

    /// Soul duration multiplier for Clibano/Forge soul fire.
    pub const fn soul_duration_multiplier(self) -> f64 {
        match self {
            Self::CrimsonStone => 1.3,
            _ => 1.0,
        }
    }
}

/// Apply all active enhancer multipliers to a ritual's base essence cost.
pub fn apply_enhancer_discounts(base: EssencePool, enhancers: &[Enhancer], day_time: u64) -> EssencePool {
    let mut out = base;
    for ess in EssenceType::ALL {
        let mut mult = 1.0;
        for &enh in enhancers {
            mult *= enh.essence_cost_multiplier(ess, day_time);
        }
        let scaled = (f64::from(base.get(ess)) * mult).round().max(0.0) as u32;
        out.set(ess, scaled);
    }
    out
}

/// Ritual result kind from `hephaestus_forge/ritual/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RitualResult {
    CreateItem { item_id: &'static str, count: u32 },
    TransmuteInput { item_id: &'static str },
    UpgradeTier { target_tier: ForgeTier },
}

/// One ritual definition matching the 22 JSON files in `forbidden_arcanus-1.21.1-2.6.2.jar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RitualDef {
    pub id: &'static str,
    pub min_tier: ForgeTier,
    pub exact_tier: bool,
    pub main_ingredient: &'static str,
    pub inputs: &'static [(&'static str, u32)],
    pub required_enhancer: Option<Enhancer>,
    pub essences: EssencePool,
    pub result: RitualResult,
}

/// All 22 Hephaestus Forge rituals from `forbidden_arcanus-1.21.1-2.6.2.jar`.
pub const RITUALS: &[RitualDef] = &[
    RitualDef {
        id: "upgrade_tier_2",
        min_tier: ForgeTier::One,
        exact_tier: true,
        main_ingredient: "forbidden_arcanus:edelwood_planks",
        inputs: &[
            ("forbidden_arcanus:arcane_crystal", 4),
            ("forbidden_arcanus:spawner_scrap", 4),
        ],
        required_enhancer: None,
        essences: EssencePool::new(500, 10, 6000, 0),
        result: RitualResult::UpgradeTier { target_tier: ForgeTier::Two },
    },
    RitualDef {
        id: "upgrade_tier_3",
        min_tier: ForgeTier::Two,
        exact_tier: true,
        main_ingredient: "forbidden_arcanus:chiseled_polished_darkstone",
        inputs: &[
            ("forbidden_arcanus:arcane_crystal", 4),
            ("forbidden_arcanus:deorum_ingot", 4),
        ],
        required_enhancer: None,
        essences: EssencePool::new(1000, 50, 9000, 0),
        result: RitualResult::UpgradeTier { target_tier: ForgeTier::Three },
    },
    RitualDef {
        id: "upgrade_tier_4",
        min_tier: ForgeTier::Three,
        exact_tier: true,
        main_ingredient: "forbidden_arcanus:chiseled_polished_darkstone",
        inputs: &[
            ("forbidden_arcanus:stellarite_piece", 4),
            ("forbidden_arcanus:rune", 4),
        ],
        required_enhancer: None,
        essences: EssencePool::new(2000, 100, 12000, 0),
        result: RitualResult::UpgradeTier { target_tier: ForgeTier::Four },
    },
    RitualDef {
        id: "upgrade_tier_5",
        min_tier: ForgeTier::Four,
        exact_tier: true,
        main_ingredient: "forbidden_arcanus:stellarite_block",
        inputs: &[
            ("minecraft:sculk_catalyst", 4),
            ("forbidden_arcanus:dark_nether_star", 2),
            ("forbidden_arcanus:dragon_scale", 2),
        ],
        required_enhancer: None,
        essences: EssencePool::new(5000, 500, 20000, 0),
        result: RitualResult::UpgradeTier { target_tier: ForgeTier::Five },
    },
    RitualDef {
        id: "eternal_stella",
        min_tier: ForgeTier::Three,
        exact_tier: false,
        main_ingredient: "minecraft:diamond_block",
        inputs: &[
            ("forbidden_arcanus:xpetrified_orb", 3),
            ("forbidden_arcanus:stellarite_piece", 1),
        ],
        required_enhancer: None,
        essences: EssencePool::new(82, 1, 1000, 0),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:eternal_stella", count: 1 },
    },
    RitualDef {
        id: "ferrognetic_mixture",
        min_tier: ForgeTier::One,
        exact_tier: false,
        main_ingredient: "minecraft:lodestone",
        inputs: &[
            ("minecraft:clay_ball", 2),
            ("forbidden_arcanus:wax", 2),
            ("minecraft:slime_ball", 2),
            ("minecraft:iron_ingot", 1),
        ],
        required_enhancer: None,
        essences: EssencePool::new(100, 2, 1250, 0),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:ferrognetic_mixture", count: 1 },
    },
    RitualDef {
        id: "quantum_catcher",
        min_tier: ForgeTier::One,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:quantum_core",
        inputs: &[("forbidden_arcanus:spawner_scrap", 4)],
        required_enhancer: None,
        essences: EssencePool::new(200, 5, 1200, 155),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:quantum_catcher", count: 1 },
    },
    RitualDef {
        id: "boss_catcher",
        min_tier: ForgeTier::Four,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:quantum_catcher",
        inputs: &[
            ("minecraft:nether_star", 1),
            ("forbidden_arcanus:stellarite_piece", 3),
        ],
        required_enhancer: None,
        essences: EssencePool::new(500, 10, 7500, 1200),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:boss_catcher", count: 1 },
    },
    RitualDef {
        id: "quantum_injector",
        min_tier: ForgeTier::Three,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:mundabitur_dust",
        inputs: &[("forbidden_arcanus:quantum_core", 4)],
        required_enhancer: None,
        essences: EssencePool::new(5000, 50, 3000, 1060),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:quantum_injector", count: 1 },
    },
    RitualDef {
        id: "sea_prism",
        min_tier: ForgeTier::Three,
        exact_tier: false,
        main_ingredient: "minecraft:heart_of_the_sea",
        inputs: &[
            ("minecraft:prismarine_shard", 2),
            ("minecraft:turtle_scute", 2),
            ("minecraft:lapis_lazuli", 2),
        ],
        required_enhancer: Some(Enhancer::Elementarium),
        essences: EssencePool::new(1000, 8, 2000, 0),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:sea_prism", count: 1 },
    },
    RitualDef {
        id: "smelter_prism",
        min_tier: ForgeTier::One,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:arcane_crystal_block",
        inputs: &[("minecraft:coal", 2), ("minecraft:blaze_powder", 4)],
        required_enhancer: Some(Enhancer::Elementarium),
        essences: EssencePool::new(200, 4, 1250, 0),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:smelter_prism", count: 1 },
    },
    RitualDef {
        id: "terrastomp_prism",
        min_tier: ForgeTier::Two,
        exact_tier: false,
        main_ingredient: "minecraft:diamond_block",
        inputs: &[
            ("minecraft:flint", 2),
            ("minecraft:dripstone_block", 2),
            ("minecraft:pointed_dripstone", 2),
        ],
        required_enhancer: Some(Enhancer::Elementarium),
        essences: EssencePool::new(300, 9, 1500, 0),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:terrastomp_prism", count: 1 },
    },
    RitualDef {
        id: "whirlwind_prism",
        min_tier: ForgeTier::Three,
        exact_tier: false,
        main_ingredient: "minecraft:white_wool",
        inputs: &[
            ("forbidden_arcanus:bat_wing", 1),
            ("minecraft:feather", 2),
            ("minecraft:phantom_membrane", 3),
        ],
        required_enhancer: Some(Enhancer::Elementarium),
        essences: EssencePool::new(1000, 3, 2250, 0),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:whirlwind_prism", count: 1 },
    },
    RitualDef {
        id: "soul_binding_crystal",
        min_tier: ForgeTier::Four,
        exact_tier: false,
        main_ingredient: "minecraft:quartz",
        inputs: &[
            ("forbidden_arcanus:soul", 1),
            ("forbidden_arcanus:corrupt_soul", 1),
            ("forbidden_arcanus:enchanted_soul", 1),
            ("minecraft:amethyst_shard", 2),
            ("forbidden_arcanus:ender_pearl_fragment", 3),
        ],
        required_enhancer: Some(Enhancer::DivinePact),
        essences: EssencePool::new(1500, 20, 375, 220),
        result: RitualResult::CreateItem { item_id: "forbidden_arcanus:soul_binding_crystal", count: 1 },
    },
    RitualDef {
        id: "draco_arcanus_helmet",
        min_tier: ForgeTier::Two,
        exact_tier: false,
        main_ingredient: "minecraft:netherite_helmet",
        inputs: &[
            ("forbidden_arcanus:dragon_scale", 2),
            ("forbidden_arcanus:obsidiansteel_ingot", 3),
        ],
        required_enhancer: None,
        essences: EssencePool::new(820, 6, 475, 420),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:draco_arcanus_helmet" },
    },
    RitualDef {
        id: "draco_arcanus_chestplate",
        min_tier: ForgeTier::Two,
        exact_tier: false,
        main_ingredient: "minecraft:netherite_chestplate",
        inputs: &[
            ("forbidden_arcanus:dragon_scale", 4),
            ("forbidden_arcanus:obsidiansteel_ingot", 3),
        ],
        required_enhancer: None,
        essences: EssencePool::new(1300, 9, 625, 760),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:draco_arcanus_chestplate" },
    },
    RitualDef {
        id: "draco_arcanus_leggings",
        min_tier: ForgeTier::Two,
        exact_tier: false,
        main_ingredient: "minecraft:netherite_leggings",
        inputs: &[
            ("forbidden_arcanus:dragon_scale", 3),
            ("forbidden_arcanus:obsidiansteel_ingot", 3),
        ],
        required_enhancer: None,
        essences: EssencePool::new(1000, 7, 565, 540),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:draco_arcanus_leggings" },
    },
    RitualDef {
        id: "draco_arcanus_boots",
        min_tier: ForgeTier::Two,
        exact_tier: false,
        main_ingredient: "minecraft:netherite_boots",
        inputs: &[
            ("forbidden_arcanus:dragon_scale", 2),
            ("forbidden_arcanus:obsidiansteel_ingot", 2),
        ],
        required_enhancer: None,
        essences: EssencePool::new(700, 5, 405, 370),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:draco_arcanus_boots" },
    },
    RitualDef {
        id: "tyr_helmet",
        min_tier: ForgeTier::Four,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:draco_arcanus_helmet",
        inputs: &[
            ("forbidden_arcanus:aquatic_dragon_scale", 4),
            ("forbidden_arcanus:golden_dragon_scale", 1),
        ],
        required_enhancer: None,
        essences: EssencePool::new(4820, 40, 5930, 2450),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:tyr_helmet" },
    },
    RitualDef {
        id: "tyr_chestplate",
        min_tier: ForgeTier::Four,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:draco_arcanus_chestplate",
        inputs: &[
            ("forbidden_arcanus:aquatic_dragon_scale", 4),
            ("forbidden_arcanus:golden_dragon_scale", 4),
        ],
        required_enhancer: None,
        essences: EssencePool::new(6300, 60, 8080, 3420),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:tyr_chestplate" },
    },
    RitualDef {
        id: "tyr_leggings",
        min_tier: ForgeTier::Four,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:draco_arcanus_leggings",
        inputs: &[
            ("forbidden_arcanus:aquatic_dragon_scale", 4),
            ("forbidden_arcanus:golden_dragon_scale", 3),
        ],
        required_enhancer: None,
        essences: EssencePool::new(5080, 50, 7620, 3010),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:tyr_leggings" },
    },
    RitualDef {
        id: "tyr_boots",
        min_tier: ForgeTier::Four,
        exact_tier: false,
        main_ingredient: "forbidden_arcanus:draco_arcanus_boots",
        inputs: &[
            ("forbidden_arcanus:aquatic_dragon_scale", 3),
            ("forbidden_arcanus:golden_dragon_scale", 2),
        ],
        required_enhancer: None,
        essences: EssencePool::new(4460, 40, 5620, 2170),
        result: RitualResult::TransmuteInput { item_id: "forbidden_arcanus:tyr_boots" },
    },
];

/// Look up a ritual by ID.
pub fn find_ritual(id: &str) -> Option<&'static RitualDef> {
    RITUALS.iter().find(|r| r.id == id)
}

/// Active Hephaestus Forge ritual progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveRitual {
    pub ritual_id: &'static str,
    pub progress: u32,
    pub duration: u32,
    pub result: RitualResult,
}

/// Server-side state for one Hephaestus Forge multiblock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeState {
    pub tier: ForgeTier,
    pub essences: EssencePool,
    pub main_item: Option<String>,
    pub enhancers: Vec<Enhancer>,
    pub active: Option<ActiveRitual>,
}

impl ForgeState {
    pub fn new(tier: ForgeTier) -> Self {
        Self {
            tier,
            essences: EssencePool::ZERO,
            main_item: None,
            enhancers: Vec::new(),
            active: None,
        }
    }

    pub fn add_essence(&mut self, ty: EssenceType, amount: u32) -> u32 {
        self.essences.add_clamped(ty, amount, self.tier.max_essences().get(ty))
    }

    /// Find the first ritual matching the current tier, main item, pedestal items, enhancers, and essences.
    pub fn match_ritual(&self, pedestal_items: &[String], day_time: u64) -> Option<(&'static RitualDef, EssencePool)> {
        let main = self.main_item.as_deref()?;
        let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
        for item in pedestal_items {
            *counts.entry(item.as_str()).or_insert(0) += 1;
        }
        for r in RITUALS {
            if r.exact_tier {
                if self.tier != r.min_tier {
                    continue;
                }
            } else if self.tier < r.min_tier {
                continue;
            }
            if main != r.main_ingredient {
                continue;
            }
            if let Some(req) = r.required_enhancer
                && !self.enhancers.contains(&req)
            {
                continue;
            }
            let inputs_ok = r.inputs.iter().all(|&(id, need)| counts.get(id).copied().unwrap_or(0) >= need);
            if !inputs_ok {
                continue;
            }
            let cost = apply_enhancer_discounts(r.essences, &self.enhancers, day_time);
            if self.essences.covers(cost) {
                return Some((r, cost));
            }
        }
        None
    }

    /// Attempt to start a matching ritual, deducting its discounted essence cost.
    pub fn try_start_ritual(&mut self, pedestal_items: &[String], day_time: u64) -> Option<&'static RitualDef> {
        if self.active.is_some() {
            return None;
        }
        let (ritual, cost) = self.match_ritual(pedestal_items, day_time)?;
        self.essences.subtract(cost);
        self.main_item = None;
        self.active = Some(ActiveRitual {
            ritual_id: ritual.id,
            progress: 0,
            duration: RITUAL_LIGHTNING_THRESHOLD,
            result: ritual.result,
        });
        Some(ritual)
    }

    /// Advance the active ritual by 1 tick; returns `Some(RitualResult)` when complete.
    pub fn tick(&mut self) -> Option<RitualResult> {
        let active = self.active.as_mut()?;
        active.progress += 1;
        if active.progress >= active.duration {
            let result = active.result;
            self.active = None;
            if let RitualResult::UpgradeTier { target_tier } = result {
                self.tier = target_tier;
            } else if let RitualResult::CreateItem { item_id, .. }
            | RitualResult::TransmuteInput { item_id } = result
            {
                self.main_item = Some(item_id.to_string());
            }
            return Some(result);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// 3. Multiblock Patterns & Mundabitur Dust
// ---------------------------------------------------------------------------

/// Exact 8 pedestal offsets relative to the Hephaestus Forge center block (`ModBlockPatterns`).
pub const PEDESTAL_OFFSETS: [[i32; 3]; 8] = [
    [0, 0, -3],
    [0, 0, 3],
    [-3, 0, 0],
    [3, 0, 0],
    [-2, 0, -2],
    [2, 0, -2],
    [-2, 0, 2],
    [2, 0, 2],
];

/// Exact 9x9 base layer pattern (`BASE_HEPHAESTUS_PATTERN`) directly below the Forge center.
pub const HEPHAESTUS_BASE_PATTERN: [&str; 9] = [
    "***PPP***",
    "*PPPAPPP*",
    "*PAPPPAP*",
    "PPPPCPPPP",
    "PAPCACPAP",
    "PPPPCPPPP",
    "*PAPPPAP*",
    "*PPPAPPP*",
    "***PPP***",
];

/// Expected block ID for a symbol in `HEPHAESTUS_BASE_PATTERN`.
pub const fn hephaestus_symbol_block(c: u8) -> Option<&'static str> {
    match c {
        b'P' => Some("forbidden_arcanus:polished_darkstone"),
        b'C' => Some("forbidden_arcanus:chiseled_arcane_polished_darkstone"),
        b'A' => Some("forbidden_arcanus:gilded_chiseled_polished_darkstone"),
        _ => None,
    }
}

/// Check if a 9x9 block query matches the Hephaestus Forge base layer around `center`.
pub fn matches_hephaestus_base<F>(center: [i32; 3], mut block_at: F) -> bool
where
    F: FnMut([i32; 3]) -> String,
{
    let by = center[1] - 1;
    for (rz, row) in HEPHAESTUS_BASE_PATTERN.iter().enumerate() {
        let dz = rz as i32 - 4;
        for (rx, &sym) in row.as_bytes().iter().enumerate() {
            let Some(expected) = hephaestus_symbol_block(sym) else { continue };
            let dx = rx as i32 - 4;
            if block_at([center[0] + dx, by, center[2] + dz]) != expected {
                return false;
            }
        }
    }
    true
}

/// Check the 1x3 vertical Arcane Crystal Obelisk pattern (`ARCANE_CRYSTAL_OBELISK_PATTERN`).
/// `base_pos` is the bottom `arcane_polished_darkstone` block.
pub fn matches_obelisk<F>(base_pos: [i32; 3], mut block_at: F) -> bool
where
    F: FnMut([i32; 3]) -> String,
{
    let [x, y, z] = base_pos;
    block_at([x, y, z]) == "forbidden_arcanus:arcane_polished_darkstone"
        && block_at([x, y + 1, z]) == "forbidden_arcanus:arcane_crystal_block"
        && block_at([x, y + 2, z]) == "forbidden_arcanus:arcane_crystal_block"
}

/// Exact 3x3x3 Clibano base pattern (`CLIBANO_COMBUSTION_BASE`), layers y = -2, -1, 0 relative to top center.
pub const CLIBANO_BASE_LAYERS: [[&str; 3]; 3] = [
    ["PBP", "BBB", "PBP"], // bottom (dy = -2)
    ["BBB", "BAB", "BBB"], // middle (dy = -1)
    ["PBP", "BCB", "PBP"], // top (dy = 0)
];

pub const fn clibano_symbol_block(c: u8) -> Option<&'static str> {
    match c {
        b'P' => Some("forbidden_arcanus:polished_darkstone"),
        b'B' => Some("forbidden_arcanus:polished_darkstone_bricks"),
        b'C' => Some("forbidden_arcanus:clibano_core"),
        b'A' => Some("minecraft:air"),
        _ => None,
    }
}

/// Check if a 3x3x3 region centered at `core_pos` (top center) matches the Clibano base.
pub fn matches_clibano_base<F>(core_pos: [i32; 3], mut block_at: F) -> bool
where
    F: FnMut([i32; 3]) -> String,
{
    for (ly, layer) in CLIBANO_BASE_LAYERS.iter().enumerate() {
        let dy = ly as i32 - 2;
        for (rz, row) in layer.iter().enumerate() {
            let dz = rz as i32 - 1;
            for (rx, &sym) in row.as_bytes().iter().enumerate() {
                let Some(expected) = clibano_symbol_block(sym) else { continue };
                let dx = rx as i32 - 1;
                if block_at([core_pos[0] + dx, core_pos[1] + dy, core_pos[2] + dz]) != expected {
                    return false;
                }
            }
        }
    }
    true
}

/// Result of using Mundabitur Dust on a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MundabiturAction {
    CreateHephaestusForge,
    CreateObelisk { base_pos: [i32; 3] },
    CreateClibano { core_pos: [i32; 3] },
}

/// Resolve which Mundabitur multiblock transformation (if any) applies at `pos`.
pub fn resolve_mundabitur<F>(pos: [i32; 3], mut block_at: F) -> Option<MundabiturAction>
where
    F: FnMut([i32; 3]) -> String,
{
    let clicked = block_at(pos);
    if clicked == "minecraft:smithing_table" && matches_hephaestus_base(pos, &mut block_at) {
        return Some(MundabiturAction::CreateHephaestusForge);
    }
    if clicked == "forbidden_arcanus:clibano_core" && matches_clibano_base(pos, &mut block_at) {
        return Some(MundabiturAction::CreateClibano { core_pos: pos });
    }
    if clicked == "forbidden_arcanus:arcane_polished_darkstone" && matches_obelisk(pos, &mut block_at) {
        return Some(MundabiturAction::CreateObelisk { base_pos: pos });
    }
    if clicked == "forbidden_arcanus:arcane_crystal_block" {
        for dy in [-1, -2] {
            let base = [pos[0], pos[1] + dy, pos[2]];
            if matches_obelisk(base, &mut block_at) {
                return Some(MundabiturAction::CreateObelisk { base_pos: base });
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 4. Clibano Combustion Multiblock, Fire Types, Residues & Recipes
// ---------------------------------------------------------------------------

/// Clibano fire types with exact light level and cooking speed multiplier (`ClibanoFireType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClibanoFireType {
    Fire,
    SoulFire,
    EnchantedFire,
}

impl ClibanoFireType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fire => "fire",
            Self::SoulFire => "soul_fire",
            Self::EnchantedFire => "enchanted_fire",
        }
    }

    pub const fn light_level(self) -> u8 {
        match self {
            Self::Fire => 13,
            Self::SoulFire => 9,
            Self::EnchantedFire => 14,
        }
    }

    pub const fn speed_multiplier(self) -> f64 {
        match self {
            Self::Fire => 1.0,
            Self::SoulFire => 1.5,
            Self::EnchantedFire => 2.5,
        }
    }
}

/// All 11 real Clibano residue types from `residue_type/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResidueType {
    ArcaneCrystal,
    Coal,
    Copper,
    Deorum,
    Diamond,
    Emerald,
    Gold,
    Iron,
    LapisLazuli,
    Netherite,
    Rune,
}

impl ResidueType {
    pub const ALL: [Self; 11] = [
        Self::ArcaneCrystal,
        Self::Coal,
        Self::Copper,
        Self::Deorum,
        Self::Diamond,
        Self::Emerald,
        Self::Gold,
        Self::Iron,
        Self::LapisLazuli,
        Self::Netherite,
        Self::Rune,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::ArcaneCrystal => "arcane_crystal",
            Self::Coal => "coal",
            Self::Copper => "copper",
            Self::Deorum => "deorum",
            Self::Diamond => "diamond",
            Self::Emerald => "emerald",
            Self::Gold => "gold",
            Self::Iron => "iron",
            Self::LapisLazuli => "lapis_lazuli",
            Self::Netherite => "netherite",
            Self::Rune => "rune",
        }
    }

    /// `(required_amount, result_item_id, result_count)`.
    pub const fn combine_info(self) -> (u32, &'static str, u32) {
        match self {
            Self::ArcaneCrystal => (9, "forbidden_arcanus:arcane_crystal_block", 1),
            Self::Coal => (9, "minecraft:coal_block", 1),
            Self::Copper => (9, "minecraft:copper_block", 1),
            Self::Deorum => (1, "forbidden_arcanus:deorum_nugget", 2),
            Self::Diamond => (9, "minecraft:diamond_block", 1),
            Self::Emerald => (9, "minecraft:emerald_block", 1),
            Self::Gold => (9, "minecraft:gold_block", 1),
            Self::Iron => (9, "minecraft:iron_block", 1),
            Self::LapisLazuli => (9, "minecraft:lapis_block", 1),
            Self::Netherite => (9, "minecraft:netherite_block", 1),
            Self::Rune => (9, "forbidden_arcanus:rune_block", 1),
        }
    }
}

/// Clibano residue accumulator with exact combine compaction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResidueStorage {
    pub amounts: BTreeMap<ResidueType, u32>,
}

impl ResidueStorage {
    pub fn add(&mut self, ty: ResidueType, amount: u32) {
        if amount > 0 {
            *self.amounts.entry(ty).or_insert(0) += amount;
        }
    }

    pub fn get(&self, ty: ResidueType) -> u32 {
        self.amounts.get(&ty).copied().unwrap_or(0)
    }

    /// Compact all residues that meet their `required_amount` into output items.
    pub fn combine_all(&mut self) -> Vec<(&'static str, u32)> {
        let mut out = Vec::new();
        for ty in ResidueType::ALL {
            let (req, item_id, yield_count) = ty.combine_info();
            let cur = self.get(ty);
            let batches = cur / req;
            if batches > 0 {
                let rem = cur % req;
                if rem == 0 {
                    self.amounts.remove(&ty);
                } else {
                    self.amounts.insert(ty, rem);
                }
                out.push((item_id, batches * yield_count));
            }
        }
        out
    }
}

/// One Clibano combustion recipe matching the 15 JSON files in `recipe/*clibano*.json`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClibanoRecipe {
    pub id: &'static str,
    pub first_input: &'static str,
    pub second_input: Option<&'static str>,
    pub result_item: &'static str,
    pub result_count: u32,
    pub cooking_time: u32,
    pub experience: f32,
    pub required_enhancer: Option<Enhancer>,
    pub residue: ResidueType,
    pub residue_chance: f64,
}

/// All 15 Clibano Combustion recipes from `forbidden_arcanus-1.21.1-2.6.2.jar`.
pub const CLIBANO_RECIPES: &[ClibanoRecipe] = &[
    ClibanoRecipe {
        id: "arcane_crystal_dust_from_clibano_combustion",
        first_input: "forbidden_arcanus:arcane_crystal",
        second_input: None,
        result_item: "forbidden_arcanus:arcane_crystal_dust",
        result_count: 1,
        cooking_time: 80,
        experience: 0.4,
        required_enhancer: None,
        residue: ResidueType::ArcaneCrystal,
        residue_chance: 0.1,
    },
    ClibanoRecipe {
        id: "arcane_crystal_from_clibano_combustion",
        first_input: "#forbidden_arcanus:arcane_crystal_ores",
        second_input: None,
        result_item: "forbidden_arcanus:arcane_crystal",
        result_count: 1,
        cooking_time: 100,
        experience: 1.0,
        required_enhancer: None,
        residue: ResidueType::ArcaneCrystal,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "coal_from_clibano_combustion",
        first_input: "#minecraft:coal_ores",
        second_input: None,
        result_item: "minecraft:coal",
        result_count: 1,
        cooking_time: 100,
        experience: 0.05,
        required_enhancer: None,
        residue: ResidueType::Coal,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "copper_ingot_from_clibano_combusting_raw_copper",
        first_input: "minecraft:raw_copper",
        second_input: None,
        result_item: "minecraft:copper_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.35,
        required_enhancer: None,
        residue: ResidueType::Copper,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "copper_ingot_from_clibano_combustion",
        first_input: "#minecraft:copper_ores",
        second_input: None,
        result_item: "minecraft:copper_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.35,
        required_enhancer: None,
        residue: ResidueType::Copper,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "diamond_from_clibano_combustion",
        first_input: "#minecraft:diamond_ores",
        second_input: None,
        result_item: "minecraft:diamond_block",
        result_count: 1,
        cooking_time: 100,
        experience: 0.5,
        required_enhancer: None,
        residue: ResidueType::Diamond,
        residue_chance: 0.1,
    },
    ClibanoRecipe {
        id: "emerald_from_clibano_combustion",
        first_input: "#minecraft:emerald_ores",
        second_input: None,
        result_item: "minecraft:emerald_block",
        result_count: 1,
        cooking_time: 100,
        experience: 0.5,
        required_enhancer: None,
        residue: ResidueType::Emerald,
        residue_chance: 0.1,
    },
    ClibanoRecipe {
        id: "gold_ingot_from_clibano_combusting_raw_gold",
        first_input: "minecraft:raw_gold",
        second_input: None,
        result_item: "minecraft:gold_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.5,
        required_enhancer: None,
        residue: ResidueType::Gold,
        residue_chance: 0.2,
    },
    ClibanoRecipe {
        id: "gold_ingot_from_clibano_combustion",
        first_input: "#minecraft:gold_ores",
        second_input: None,
        result_item: "minecraft:gold_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.5,
        required_enhancer: None,
        residue: ResidueType::Gold,
        residue_chance: 0.2,
    },
    ClibanoRecipe {
        id: "iron_ingot_from_clibano_combusting_raw_iron",
        first_input: "minecraft:raw_iron",
        second_input: None,
        result_item: "minecraft:iron_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.35,
        required_enhancer: None,
        residue: ResidueType::Iron,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "iron_ingot_from_clibano_combustion",
        first_input: "#minecraft:iron_ores",
        second_input: None,
        result_item: "minecraft:iron_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.35,
        required_enhancer: None,
        residue: ResidueType::Iron,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "lapis_lazuli_from_clibano_combustion",
        first_input: "#minecraft:lapis_ores",
        second_input: None,
        result_item: "minecraft:lapis_lazuli",
        result_count: 1,
        cooking_time: 100,
        experience: 0.1,
        required_enhancer: None,
        residue: ResidueType::LapisLazuli,
        residue_chance: 0.2,
    },
    ClibanoRecipe {
        id: "netherite_scrap_from_clibano_combustion",
        first_input: "minecraft:ancient_debris",
        second_input: None,
        result_item: "minecraft:netherite_scrap",
        result_count: 1,
        cooking_time: 100,
        experience: 1.0,
        required_enhancer: None,
        residue: ResidueType::Netherite,
        residue_chance: 0.05,
    },
    ClibanoRecipe {
        id: "obsidiansteel_ingot_from_clibano_combustion",
        first_input: "minecraft:raw_iron",
        second_input: Some("minecraft:obsidian"),
        result_item: "forbidden_arcanus:obsidiansteel_ingot",
        result_count: 1,
        cooking_time: 100,
        experience: 0.5,
        required_enhancer: Some(Enhancer::ArtisanRelic),
        residue: ResidueType::Copper,
        residue_chance: 0.33,
    },
    ClibanoRecipe {
        id: "rune_from_clibano_combustion",
        first_input: "#forbidden_arcanus:runic_stones",
        second_input: None,
        result_item: "forbidden_arcanus:rune",
        result_count: 1,
        cooking_time: 100,
        experience: 0.5,
        required_enhancer: None,
        residue: ResidueType::Rune,
        residue_chance: 0.1,
    },
];

/// Match a Clibano input pattern (exact item ID or known vanilla/mod ore tag).
pub fn clibano_input_matches(pattern: &str, item_id: &str) -> bool {
    match pattern {
        "#forbidden_arcanus:arcane_crystal_ores" => {
            matches!(item_id, "forbidden_arcanus:arcane_crystal_ore" | "forbidden_arcanus:deepslate_arcane_crystal_ore")
        }
        "#forbidden_arcanus:runic_stones" => {
            matches!(
                item_id,
                "forbidden_arcanus:runic_stone"
                    | "forbidden_arcanus:runic_deepslate"
                    | "forbidden_arcanus:runic_darkstone"
            )
        }
        "#minecraft:coal_ores" => matches!(item_id, "minecraft:coal_ore" | "minecraft:deepslate_coal_ore"),
        "#minecraft:copper_ores" => matches!(item_id, "minecraft:copper_ore" | "minecraft:deepslate_copper_ore"),
        "#minecraft:diamond_ores" => matches!(item_id, "minecraft:diamond_ore" | "minecraft:deepslate_diamond_ore"),
        "#minecraft:emerald_ores" => matches!(item_id, "minecraft:emerald_ore" | "minecraft:deepslate_emerald_ore"),
        "#minecraft:gold_ores" => {
            matches!(item_id, "minecraft:gold_ore" | "minecraft:deepslate_gold_ore" | "minecraft:nether_gold_ore")
        }
        "#minecraft:iron_ores" => matches!(item_id, "minecraft:iron_ore" | "minecraft:deepslate_iron_ore"),
        "#minecraft:lapis_ores" => matches!(item_id, "minecraft:lapis_ore" | "minecraft:deepslate_lapis_ore"),
        exact => exact == item_id,
    }
}

/// Find a matching Clibano recipe (supports dual-input order independence).
pub fn match_clibano_recipe(
    first: &str,
    second: Option<&str>,
    enhancer: Option<Enhancer>,
) -> Option<&'static ClibanoRecipe> {
    CLIBANO_RECIPES.iter().find(|r| {
        if let Some(req) = r.required_enhancer
            && enhancer != Some(req)
        {
            return false;
        }
        match r.second_input {
            None => second.is_none() && clibano_input_matches(r.first_input, first),
            Some(sec_pat) => {
                let Some(sec) = second else { return false };
                (clibano_input_matches(r.first_input, first) && clibano_input_matches(sec_pat, sec))
                    || (clibano_input_matches(r.first_input, sec) && clibano_input_matches(sec_pat, first))
            }
        }
    })
}

/// Server-side Clibano combustion state.
#[derive(Clone, Debug, PartialEq)]
pub struct ClibanoState {
    pub fire_type: ClibanoFireType,
    pub enhancer: Option<Enhancer>,
    pub fuel_ticks: u32,
    pub progress_ticks: f64,
    pub active_recipe_id: Option<&'static str>,
    pub residues: ResidueStorage,
    pub rng: DeterministicRng,
}

impl ClibanoState {
    pub fn new(seed: u64) -> Self {
        Self {
            fire_type: ClibanoFireType::Fire,
            enhancer: None,
            fuel_ticks: 0,
            progress_ticks: 0.0,
            active_recipe_id: None,
            residues: ResidueStorage::default(),
            rng: DeterministicRng::new(seed),
        }
    }

    pub fn effective_cooking_time(&self, recipe: &ClibanoRecipe) -> u32 {
        (f64::from(recipe.cooking_time) / self.fire_type.speed_multiplier()).ceil().max(1.0) as u32
    }

    /// Tick one Clibano server tick; returns `(item_id, count, residue_added)` when finished.
    pub fn tick_smelt(
        &mut self,
        first: &str,
        second: Option<&str>,
    ) -> Option<(&'static str, u32, Option<ResidueType>)> {
        let recipe = match_clibano_recipe(first, second, self.enhancer)?;
        if self.fuel_ticks == 0 {
            return None;
        }
        self.fuel_ticks -= 1;
        if self.active_recipe_id != Some(recipe.id) {
            self.active_recipe_id = Some(recipe.id);
            self.progress_ticks = 0.0;
        }
        self.progress_ticks += self.fire_type.speed_multiplier();
        if self.progress_ticks >= f64::from(recipe.cooking_time) {
            self.progress_ticks = 0.0;
            self.active_recipe_id = None;
            let got_residue = if self.rng.roll(recipe.residue_chance) {
                self.residues.add(recipe.residue, 1);
                Some(recipe.residue)
            } else {
                None
            };
            return Some((recipe.result_item, recipe.result_count, got_residue));
        }
        None
    }
}

// ---------------------------------------------------------------------------
// 5. Item Modifiers, Tool Tiers & Armor Materials
// ---------------------------------------------------------------------------

/// All 6 real Item Modifiers from `item_modifier/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemModifier {
    Aquatic,
    Demolishing,
    Eternal,
    Fiery,
    Magnetized,
    Soulbound,
}

impl ItemModifier {
    pub const ALL: [Self; 6] = [
        Self::Aquatic,
        Self::Demolishing,
        Self::Eternal,
        Self::Fiery,
        Self::Magnetized,
        Self::Soulbound,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aquatic => "aquatic",
            Self::Demolishing => "demolishing",
            Self::Eternal => "eternal",
            Self::Fiery => "fiery",
            Self::Magnetized => "magnetized",
            Self::Soulbound => "soulbound",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Aquatic => "forbidden_arcanus:aquatic",
            Self::Demolishing => "forbidden_arcanus:demolishing",
            Self::Eternal => "forbidden_arcanus:eternal",
            Self::Fiery => "forbidden_arcanus:fiery",
            Self::Magnetized => "forbidden_arcanus:magnetized",
            Self::Soulbound => "forbidden_arcanus:soulbound",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let bare = s.strip_prefix("forbidden_arcanus:").unwrap_or(s);
        Self::ALL.into_iter().find(|m| m.as_str() == bare)
    }

    /// Check if this modifier can be applied to `item_id`.
    pub fn applies_to(self, item_id: &str) -> bool {
        let bare = item_id.strip_prefix("minecraft:").or_else(|| item_id.strip_prefix("forbidden_arcanus:")).unwrap_or(item_id);
        let is_pick = bare.ends_with("_pickaxe");
        let is_dig = is_pick || bare.ends_with("_axe") || bare.ends_with("_shovel") || bare.ends_with("_hoe");
        let is_boots = bare.ends_with("_boots");
        let is_helmet = bare.ends_with("_helmet");
        let is_armor = is_boots || is_helmet || bare.ends_with("_chestplate") || bare.ends_with("_leggings");
        let is_tool = is_dig || bare.ends_with("_sword") || bare.ends_with("_gavel") || bare == "shears" || bare == "bow" || bare == "crossbow" || bare == "trident" || bare == "fishing_rod" || bare == "flint_and_steel";
        match self {
            Self::Fiery => is_dig,
            Self::Demolishing => is_dig,
            Self::Magnetized => is_boots,
            Self::Aquatic => is_helmet,
            Self::Eternal => (is_tool || is_armor || bare == "shield") && bare != "elytra",
            Self::Soulbound => is_tool || is_armor || bare == "elytra" || bare == "shield",
        }
    }

    /// Check if `self` conflicts with an existing modifier.
    pub fn conflicts_with(self, other: Self) -> bool {
        self == other
    }
}

/// Fiery modifier auto-smelt lookup for block/ore drops.
pub fn fiery_smelt_drop(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:raw_iron" | "minecraft:iron_ore" | "minecraft:deepslate_iron_ore" => Some("minecraft:iron_ingot"),
        "minecraft:raw_gold" | "minecraft:gold_ore" | "minecraft:deepslate_gold_ore" => Some("minecraft:gold_ingot"),
        "minecraft:raw_copper" | "minecraft:copper_ore" | "minecraft:deepslate_copper_ore" => Some("minecraft:copper_ingot"),
        "minecraft:ancient_debris" => Some("minecraft:netherite_scrap"),
        "minecraft:cobblestone" => Some("minecraft:stone"),
        "minecraft:cobbled_deepslate" => Some("minecraft:deepslate"),
        "minecraft:sand" | "minecraft:red_sand" => Some("minecraft:glass"),
        "minecraft:clay_ball" => Some("minecraft:brick"),
        "minecraft:netherrack" => Some("minecraft:nether_brick"),
        "minecraft:wet_sponge" => Some("minecraft:sponge"),
        "minecraft:oak_log" | "minecraft:birch_log" | "minecraft:spruce_log" | "minecraft:jungle_log"
        | "minecraft:acacia_log" | "minecraft:dark_oak_log" | "minecraft:mangrove_log" | "minecraft:cherry_log" => Some("minecraft:charcoal"),
        _ => None,
    }
}

/// Exact tool tier specs from `ModTiers`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolTierSpec {
    pub name: &'static str,
    pub durability: u32,
    pub speed: f32,
    pub attack_damage_bonus: f32,
    pub enchantment_value: u32,
}

pub const TOOL_TIERS: &[ToolTierSpec] = &[
    ToolTierSpec { name: "draco_arcanus", durability: 2661, speed: 12.0, attack_damage_bonus: 7.0, enchantment_value: 20 },
    ToolTierSpec { name: "reinforced_deorum", durability: 2561, speed: 9.0, attack_damage_bonus: 3.5, enchantment_value: 26 },
    ToolTierSpec { name: "bone", durability: 131, speed: 4.0, attack_damage_bonus: 1.0, enchantment_value: 5 },
    ToolTierSpec { name: "slimec", durability: 2061, speed: 13.0, attack_damage_bonus: 2.5, enchantment_value: 20 },
];

/// Exact armor material specs from `FAArmorMaterials` `(boots, leggings, chestplate, helmet)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArmorMaterialSpec {
    pub name: &'static str,
    pub defense: [u32; 4],
    pub enchantment_value: u32,
    pub toughness: f32,
    pub knockback_resistance: f32,
}

pub const ARMOR_MATERIALS: &[ArmorMaterialSpec] = &[
    ArmorMaterialSpec { name: "draco_arcanus", defense: [6, 8, 10, 6], enchantment_value: 15, toughness: 2.0, knockback_resistance: 0.0 },
    ArmorMaterialSpec { name: "tyr", defense: [7, 10, 12, 8], enchantment_value: 15, toughness: 3.0, knockback_resistance: 0.1 },
    ArmorMaterialSpec { name: "mortem", defense: [1, 4, 5, 1], enchantment_value: 6, toughness: 1.0, knockback_resistance: 0.0 },
];

// ---------------------------------------------------------------------------
// 6. Special Items & World Objects (Eternal Stella, Black Hole, Quantum Catcher)
// ---------------------------------------------------------------------------

/// Black Hole item-consumer mass tracker (`BlackHoleBlockEntity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlackHoleState {
    pub stored_items: u32,
    pub stored_xp: u32,
}

impl BlackHoleState {
    pub const ITEMS_PER_ORB: u32 = 16;

    /// Consume `count` dropped items; returns how many `xpetrified_orb` items to emit.
    pub fn consume_items(&mut self, count: u32) -> u32 {
        self.stored_items = self.stored_items.saturating_add(count);
        let orbs = self.stored_items / Self::ITEMS_PER_ORB;
        self.stored_items %= Self::ITEMS_PER_ORB;
        orbs
    }
}

/// Check whether a Quantum Catcher (regular vs boss) may capture entity `kind`.
pub fn can_quantum_catch(catcher_id: &str, entity_kind: &str) -> bool {
    let bare = entity_kind.strip_prefix("minecraft:").unwrap_or(entity_kind);
    if bare == "player" {
        return false;
    }
    let is_boss = matches!(bare, "ender_dragon" | "wither" | "warden" | "elder_guardian");
    if catcher_id == "forbidden_arcanus:boss_catcher" {
        true
    } else {
        !is_boss
    }
}

/// Check whether an item ID is any variant of Quantum Catcher or Boss Catcher.
pub fn is_quantum_catcher(item_id: &str) -> bool {
    item_id == "forbidden_arcanus:boss_catcher"
        || item_id == "forbidden_arcanus:quantum_catcher"
        || (item_id.starts_with("forbidden_arcanus:") && item_id.ends_with("_quantum_catcher"))
}

/// Fuel burn duration in ticks for common Clibano fuels.
pub fn clibano_fuel_ticks(item_id: &str) -> Option<u32> {
    match item_id {
        "minecraft:coal" | "minecraft:charcoal" => Some(1600),
        "minecraft:coal_block" => Some(16000),
        "minecraft:blaze_rod" => Some(2400),
        "minecraft:lava_bucket" | "forbidden_arcanus:edelwood_lava_bucket" => Some(20000),
        "forbidden_arcanus:edelwood_oil" => Some(3200),
        "minecraft:dried_kelp_block" => Some(4000),
        _ => None,
    }
}

/// Fire upgrade triggered by adding a soul item to the Clibano.
pub fn clibano_fire_upgrade(item_id: &str) -> Option<ClibanoFireType> {
    match item_id {
        "forbidden_arcanus:soul" | "forbidden_arcanus:corrupt_soul" => Some(ClibanoFireType::SoulFire),
        "forbidden_arcanus:enchanted_soul" => Some(ClibanoFireType::EnchantedFire),
        _ => None,
    }
}

/// Map a smithing addition item ID to its `ItemModifier` (matches `recipe/smithing/apply_*.json`).
pub fn modifier_from_addition(item_id: &str) -> Option<ItemModifier> {
    match item_id {
        "forbidden_arcanus:sea_prism" => Some(ItemModifier::Aquatic),
        "forbidden_arcanus:terrastomp_prism" => Some(ItemModifier::Demolishing),
        "forbidden_arcanus:eternal_stella" => Some(ItemModifier::Eternal),
        "forbidden_arcanus:smelter_prism" => Some(ItemModifier::Fiery),
        "forbidden_arcanus:ferrognetic_mixture" => Some(ItemModifier::Magnetized),
        "forbidden_arcanus:soul_binding_crystal" => Some(ItemModifier::Soulbound),
        _ => None,
    }
}

/// Check whether an item ID is one of the 6 Obsidian Skull variants granting fire resistance.
pub fn is_obsidian_skull(item_id: &str) -> bool {
    matches!(
        item_id,
        "forbidden_arcanus:obsidian_skull"
            | "forbidden_arcanus:aurealic_obsidian_skull"
            | "forbidden_arcanus:cracked_obsidian_skull"
            | "forbidden_arcanus:eternal_obsidian_skull"
            | "forbidden_arcanus:fading_obsidian_skull"
            | "forbidden_arcanus:fragmented_obsidian_skull"
    )
}

/// Repair step for Eternal Stella (`3` uses). Returns `Some(remaining_uses)` if consumed.
pub fn use_eternal_stella(uses_left: u8) -> Option<u8> {
    if uses_left == 0 {
        None
    } else {
        Some(uses_left - 1)
    }
}
