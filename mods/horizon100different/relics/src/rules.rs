//! Pure domain rules for Relics (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Covers:
//! - All 7 Relics scaling models (matching upstream bytecode formulas)
//! - Complete catalog of all 20 relics (slots, loot pools, abilities, stats, scaling)
//! - All 5 misc/food items (with vanilla food nutrition & saturation)
//! - All 10 Relics mob effect identifiers
//! - Relic leveling, XP curves, stat quality (0..=10), ranks, points, reroll, reset
//! - Compact string codec (`v1|...`) for ItemStack persistence
//! - Deterministic SplitMix64 helper for clean-room stat rolls and loot drops
//! - Gameplay math helpers for damage reduction, reflection, heals, jump boost, loot chances

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "relics";

/// Data component id storing serialized [`RelicState`] on relic stacks.
pub const RELIC_DATA_COMPONENT: &str = "relics:relic_data";

/// Maximum stat and relic quality rating (matches Relics `getMaxQuality() == 10`).
pub const MAX_QUALITY: u8 = 10;

/// Default leveling initial XP cost per level.
pub const DEFAULT_INITIAL_COST: f64 = 100.0;

/// Default leveling XP step per level.
pub const DEFAULT_STEP: f64 = 100.0;

/// Default maximum rank per ability.
pub const DEFAULT_MAX_RANK: u32 = 5;

/// Validate a Horizon resource identifier (`[a-z0-9_.-:]`).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// All 7 scaling models from Relics 0.12.11 (`RelicsScalingModels`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalingModel {
    /// `base + modifier * level`
    Additive,
    /// `base + (1 - exp(-level)) * modifier`
    ExponentialDecay,
    /// `base + modifier * (1 - exp(-level * modifier))`
    ExponentialSaturation,
    /// `base * (1 + modifier)^level`
    Exponential,
    /// `base + ln(level + 1) * modifier`
    Logarithmic,
    /// `base * (1 + modifier * level)`
    MultiplicativeBase,
    /// `base + sqrt(level) * modifier`
    Radical,
}

impl ScalingModel {
    /// Evaluate the scaled stat value at `level` given `base` and per-level `modifier`.
    pub fn evaluate(self, base: f64, modifier: f64, level: i32) -> f64 {
        let lvl = level as f64;
        match self {
            Self::Additive => base + modifier * lvl,
            Self::ExponentialDecay => base + (1.0 - (-lvl).exp()) * modifier,
            Self::ExponentialSaturation => base + modifier * (1.0 - (-lvl * modifier).exp()),
            Self::Exponential => base * (1.0 + modifier).powf(lvl),
            Self::Logarithmic => base + (lvl + 1.0).max(1.0).ln() * modifier,
            Self::MultiplicativeBase => base * (1.0 + modifier * lvl),
            Self::Radical => base + lvl.max(0.0).sqrt() * modifier,
        }
    }

    /// Compute the per-level `modifier` that reaches `target` from `base` at `level`.
    pub fn calculate_modifier(self, base: f64, target: f64, level: i32) -> f64 {
        if level <= 0 {
            return 0.0;
        }
        let lvl = level as f64;
        match self {
            Self::Additive => (target - base) / lvl,
            Self::ExponentialDecay => {
                let denom = 1.0 - (-lvl).exp();
                if denom.abs() < f64::EPSILON {
                    0.0
                } else {
                    (target - base) / denom
                }
            }
            Self::ExponentialSaturation => {
                // Upstream uses base ScalingModel default (no closed-form inverse).
                (target - base) / lvl
            }
            Self::Exponential => {
                if base == 0.0 || target / base < 0.0 {
                    0.0
                } else {
                    (target / base).powf(1.0 / lvl) - 1.0
                }
            }
            Self::Logarithmic => (target - base) / (lvl + 1.0).ln(),
            Self::MultiplicativeBase => {
                if base == 0.0 {
                    0.0
                } else {
                    (target / base - 1.0) / lvl
                }
            }
            Self::Radical => (target - base) / lvl.sqrt(),
        }
    }
}

/// Curios/wearable category of a relic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelicSlot {
    Back,
    Belt,
    Charm,
    Feet,
    Head,
    Necklace,
    Ring,
    Hand,
}

impl RelicSlot {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Belt => "belt",
            Self::Charm => "charm",
            Self::Feet => "feet",
            Self::Head => "head",
            Self::Necklace => "necklace",
            Self::Ring => "ring",
            Self::Hand => "hand",
        }
    }
}

/// All 10 mob effects declared by Relics 0.12.11 (`RelicsMobEffects`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobEffectKind {
    Immortality,
    Confusion,
    Paralysis,
    Vanishing,
    AntiHeal,
    Bleeding,
    Glitch,
    Flight,
    Tremor,
    Stun,
}

impl MobEffectKind {
    pub const ALL: [Self; 10] = [
        Self::Immortality,
        Self::Confusion,
        Self::Paralysis,
        Self::Vanishing,
        Self::AntiHeal,
        Self::Bleeding,
        Self::Glitch,
        Self::Flight,
        Self::Tremor,
        Self::Stun,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Immortality => "relics:immortality",
            Self::Confusion => "relics:confusion",
            Self::Paralysis => "relics:paralysis",
            Self::Vanishing => "relics:vanishing",
            Self::AntiHeal => "relics:anti_heal",
            Self::Bleeding => "relics:bleeding",
            Self::Glitch => "relics:glitch",
            Self::Flight => "relics:flight",
            Self::Tremor => "relics:tremor",
            Self::Stun => "relics:stun",
        }
    }
}

/// Loot pool categories from Relics `LootEntries`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LootPool {
    Wildcard,
    Overworld,
    NetherLike,
    TheNether,
    EndLike,
    TheEnd,
    Forest,
    Tropic,
    Aquatic,
    Mountain,
    Village,
    Bastion,
    Cave,
}

impl LootPool {
    /// Returns true if a chest loot table and dimension match this pool.
    pub fn matches(self, dimension: &str, table: &str) -> bool {
        if !table.contains("chests/") {
            return false;
        }
        let dim = dimension.to_ascii_lowercase();
        let tbl = table.to_ascii_lowercase();
        match self {
            Self::Wildcard => true,
            Self::Overworld => dim.contains("overworld"),
            Self::TheNether => dim.contains("the_nether"),
            Self::NetherLike => {
                tbl.contains("ruined_portal")
                    || tbl.contains("nether")
                    || tbl.contains("bastion")
                    || tbl.contains("lava")
                    || tbl.contains("magma")
                    || tbl.contains("fire")
                    || tbl.contains("blaze")
                    || tbl.contains("ember")
            }
            Self::TheEnd => dim.contains("the_end"),
            Self::EndLike => tbl.contains("end") || tbl.contains("stronghold"),
            Self::Forest => {
                tbl.contains("forest")
                    || tbl.contains("wood")
                    || tbl.contains("grove")
                    || tbl.contains("garden")
            }
            Self::Tropic => tbl.contains("jungle") || tbl.contains("bamboo") || tbl.contains("tropic"),
            Self::Aquatic => {
                tbl.contains("ocean")
                    || tbl.contains("shipwreck")
                    || tbl.contains("buried_treasure")
                    || tbl.contains("underwater")
                    || tbl.contains("river")
            }
            Self::Mountain => {
                tbl.contains("mountain")
                    || tbl.contains("pillager_outpost")
                    || tbl.contains("peak")
                    || tbl.contains("summit")
            }
            Self::Village => tbl.contains("village") || tbl.contains("pillager"),
            Self::Bastion => tbl.contains("bastion") || tbl.contains("piglin"),
            Self::Cave => {
                tbl.contains("simple_dungeon")
                    || tbl.contains("abandoned_mineshaft")
                    || tbl.contains("ancient_city")
                    || tbl.contains("cave")
                    || tbl.contains("crypt")
            }
        }
    }
}

/// Specification for a single stat on a relic ability.
#[derive(Clone, Copy, Debug)]
pub struct StatSpec {
    pub name: &'static str,
    pub scaling: ScalingModel,
    pub initial_min: f64,
    pub initial_max: f64,
    pub target_value: f64,
}

impl StatSpec {
    /// Interpolate the level-0 base value from a `quality` in `0..=10`.
    pub fn initial_for_quality(&self, quality: u8) -> f64 {
        let q = quality.min(MAX_QUALITY) as f64 / (MAX_QUALITY as f64);
        self.initial_min + (self.initial_max - self.initial_min) * q
    }

    /// Compute the active stat value at `ability_level` and `quality` (0..=10).
    pub fn value_at(&self, quality: u8, ability_level: u32, max_level: u32) -> f64 {
        let base = self.initial_for_quality(quality);
        if ability_level == 0 || self.target_value == 0.0 || self.initial_max > 1e100 {
            return base;
        }
        let lvl = ability_level as i32;
        let max_l = max_level.max(1) as i32;
        let modifier = self.scaling.calculate_modifier(base, self.target_value, max_l);
        let val = self.scaling.evaluate(base, modifier, lvl);
        if val.is_finite() { val } else { base }
    }
}

/// Specification for a relic ability.
#[derive(Clone, Copy, Debug)]
pub struct AbilitySpec {
    pub name: &'static str,
    pub max_level: u32,
    pub stats: &'static [StatSpec],
}

/// Specification for a relic item.
#[derive(Clone, Copy, Debug)]
pub struct RelicSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub slot: RelicSlot,
    pub loot_pools: &'static [LootPool],
    pub initial_cost: f64,
    pub step: f64,
    pub max_rank: u32,
    pub abilities: &'static [AbilitySpec],
}

impl RelicSpec {
    /// Full namespaced item id (`relics:<id>`).
    pub fn item_id(&self) -> String {
        format!("{MOD_ID}:{}", self.id)
    }

    /// Maximum total relic level (sum of ability max levels, matching `calculateMaxLevel()`).
    pub fn max_level(&self) -> u32 {
        self.abilities.iter().map(|a| a.max_level).sum()
    }

    /// Cumulative XP required to reach `level` from level 0.
    /// Exact bytecode match to `LevelingData.getTotalExperienceForLevel(int)`.
    pub fn total_xp_for_level(&self, level: u32) -> u32 {
        if level == 0 {
            return 0;
        }
        let mut total = 0.0_f64;
        for i in 0..level {
            total += ScalingModel::Additive.evaluate(self.initial_cost, self.step, i as i32);
        }
        total.floor() as u32
    }

    /// XP required to advance from `level` to `level + 1`.
    pub fn xp_for_next_level(&self, level: u32) -> u32 {
        self.total_xp_for_level(level + 1)
            .saturating_sub(self.total_xp_for_level(level))
    }

    /// Find an ability specification by name.
    pub fn ability(&self, name: &str) -> Option<&'static AbilitySpec> {
        self.abilities.iter().find(|a| a.name == name)
    }
}

/// Specification for misc/food items.
#[derive(Clone, Copy, Debug)]
pub struct MiscItemSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub nutrition: Option<u32>,
    pub saturation_modifier: Option<f32>,
}

/// All 5 non-relic items in Relics 0.12.11.
pub const MISC_ITEMS: &[MiscItemSpec] = &[
    MiscItemSpec {
        id: "relic_experience_bottle",
        display_name: "Relic Experience Bottle",
        nutrition: None,
        saturation_modifier: None,
    },
    MiscItemSpec {
        id: "golden_tooth",
        display_name: "Golden Tooth",
        nutrition: None,
        saturation_modifier: None,
    },
    MiscItemSpec {
        id: "pet_bone",
        display_name: "Pet Bone",
        nutrition: None,
        saturation_modifier: None,
    },
    MiscItemSpec {
        id: "raw_meatball",
        display_name: "Raw Meatball",
        nutrition: Some(3),
        saturation_modifier: Some(0.3),
    },
    MiscItemSpec {
        id: "cooked_meatball",
        display_name: "Cooked Meatball",
        nutrition: Some(8),
        saturation_modifier: Some(0.8),
    },
];

/// Complete catalog of all 20 Relics items from Relics 0.12.11.
pub const RELICS: &[RelicSpec] = &[
    RelicSpec {
        id: "leafy_mantle",
        display_name: "Leafy Mantle",
        slot: RelicSlot::Back,
        loot_pools: &[LootPool::Forest, LootPool::Tropic],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "camouflage",
                max_level: 10,
                stats: &[
                    StatSpec { name: "heal", scaling: ScalingModel::Logarithmic, initial_min: 0.1, initial_max: 0.25, target_value: 2.50009 },
                    StatSpec { name: "absorption", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 3.0, target_value: 19.9995 },
                    StatSpec { name: "cooldown", scaling: ScalingModel::MultiplicativeBase, initial_min: 30.0, initial_max: 20.0, target_value: 15.0 },
                ],
            },
            AbilitySpec {
                name: "revival",
                max_level: 10,
                stats: &[
                    StatSpec { name: "radius", scaling: ScalingModel::Exponential, initial_min: 5.0, initial_max: 10.0, target_value: 24.97833 },
                    StatSpec { name: "heal", scaling: ScalingModel::Logarithmic, initial_min: 0.5, initial_max: 1.0, target_value: 4.99992 },
                    StatSpec { name: "damage", scaling: ScalingModel::Logarithmic, initial_min: 0.5, initial_max: 1.0, target_value: 4.99992 },
                    StatSpec { name: "paralysis", scaling: ScalingModel::Logarithmic, initial_min: 0.5, initial_max: 1.0, target_value: 4.99992 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "midnight_mantle",
        display_name: "Midnight Mantle",
        slot: RelicSlot::Back,
        loot_pools: &[LootPool::TheEnd, LootPool::EndLike],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "phase",
                max_level: 10,
                stats: &[
                    StatSpec { name: "attack_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 2.50008 },
                    StatSpec { name: "attack_speed", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 2.50008 },
                    StatSpec { name: "max_health", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 1.4999 },
                    StatSpec { name: "health_regeneration", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 1.4999 },
                    StatSpec { name: "duration", scaling: ScalingModel::MultiplicativeBase, initial_min: 5.0, initial_max: 10.0, target_value: 120.0 },
                    StatSpec { name: "modifier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.25, target_value: 1.50001 },
                ],
            },
            AbilitySpec {
                name: "invisibility",
                max_level: 10,
                stats: &[
                    StatSpec { name: "brightness", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.0, initial_max: 1.0, target_value: 0.1 },
                    StatSpec { name: "cooldown", scaling: ScalingModel::MultiplicativeBase, initial_min: 30.0, initial_max: 20.0, target_value: 15.0 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 2.50008 },
                ],
            },
            AbilitySpec {
                name: "constellation",
                max_level: 10,
                stats: &[
                    StatSpec { name: "star_chance", scaling: ScalingModel::Logarithmic, initial_min: 0.1, initial_max: 0.2, target_value: 0.0 },
                    StatSpec { name: "constellation_radius", scaling: ScalingModel::MultiplicativeBase, initial_min: 2.0, initial_max: 4.0, target_value: 5.0 },
                    StatSpec { name: "explosion_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 5.0, target_value: 49.99 },
                ],
            },
            AbilitySpec {
                name: "starfall",
                max_level: 10,
                stats: &[
                    StatSpec { name: "chance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.0, initial_max: 1.0, target_value: 0.1 },
                    StatSpec { name: "radius", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 9.997 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 4.999 },
                    StatSpec { name: "stun", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 10.00125 },
                    StatSpec { name: "bounce_chance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.05, initial_max: 0.15, target_value: 0.4998 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "glitchy_mantle",
        display_name: "Glitchy Mantle",
        slot: RelicSlot::Back,
        loot_pools: &[LootPool::EndLike, LootPool::TheEnd],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "distortion",
                max_level: 10,
                stats: &[
                    StatSpec { name: "miss_chance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.25, target_value: 0.5 },
                ],
            },
            AbilitySpec {
                name: "illusion",
                max_level: 10,
                stats: &[
                    StatSpec { name: "interval", scaling: ScalingModel::MultiplicativeBase, initial_min: 15.0, initial_max: 10.0, target_value: 2.5 },
                    StatSpec { name: "duration", scaling: ScalingModel::MultiplicativeBase, initial_min: 2.5, initial_max: 5.0, target_value: 10.0 },
                    StatSpec { name: "stun", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.5, initial_max: 1.0, target_value: 5.0 },
                ],
            },
            AbilitySpec {
                name: "glitch",
                max_level: 10,
                stats: &[
                    StatSpec { name: "stability_time", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 3.0, target_value: 10.0 },
                    StatSpec { name: "fall_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 2.5, initial_max: 2.0, target_value: 0.25 },
                    StatSpec { name: "phase_time", scaling: ScalingModel::MultiplicativeBase, initial_min: 2.5, initial_max: 5.0, target_value: 10.0 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "ghostly_mantle",
        display_name: "Ghostly Mantle",
        slot: RelicSlot::Back,
        loot_pools: &[LootPool::TheNether, LootPool::NetherLike],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "fog",
                max_level: 10,
                stats: &[
                    StatSpec { name: "duration", scaling: ScalingModel::MultiplicativeBase, initial_min: 3.0, initial_max: 5.0, target_value: 15.0 },
                    StatSpec { name: "radius", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.5, initial_max: 1.0, target_value: 2.5 },
                    StatSpec { name: "suffocation_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.25, target_value: 1.0 },
                ],
            },
            AbilitySpec {
                name: "gaze",
                max_level: 10,
                stats: &[
                    StatSpec { name: "range", scaling: ScalingModel::MultiplicativeBase, initial_min: 5.0, initial_max: 10.0, target_value: 30.0 },
                    StatSpec { name: "charges", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 3.0, target_value: 10.0 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.01, initial_max: 0.025, target_value: 0.15 },
                ],
            },
            AbilitySpec {
                name: "spectral_escape",
                max_level: 10,
                stats: &[
                    StatSpec { name: "cooldown", scaling: ScalingModel::MultiplicativeBase, initial_min: 125.0, initial_max: 100.0, target_value: 25.0 },
                    StatSpec { name: "duration", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 3.0, target_value: 10.0 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.5, initial_max: 1.0, target_value: 10.0 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "kinetic_belt",
        display_name: "Kinetic Belt",
        slot: RelicSlot::Belt,
        loot_pools: &[LootPool::TheEnd, LootPool::EndLike],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "slots",
                max_level: 5,
                stats: &[
                    StatSpec { name: "amount", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 2.0, target_value: 12.0 },
                ],
            },
            AbilitySpec {
                name: "gliding",
                max_level: 10,
                stats: &[
                    StatSpec { name: "efficiency", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.35, target_value: 0.0 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.25, target_value: 2.49963 },
                    StatSpec { name: "resistance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.05, initial_max: 0.15, target_value: 0.45 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "hunting_belt",
        display_name: "Hunting Belt",
        slot: RelicSlot::Belt,
        loot_pools: &[LootPool::Village],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "slots",
                max_level: 5,
                stats: &[
                    StatSpec { name: "amount", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 2.0, target_value: 12.0 },
                ],
            },
            AbilitySpec {
                name: "pack",
                max_level: 10,
                stats: &[
                    StatSpec { name: "damage_modifier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 3.00075 },
                    StatSpec { name: "pet_radius", scaling: ScalingModel::MultiplicativeBase, initial_min: 3.0, initial_max: 5.0, target_value: 14.9925 },
                    StatSpec { name: "resistance_per_pet", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.01, initial_max: 0.05, target_value: 0.10005 },
                    StatSpec { name: "revival_cost", scaling: ScalingModel::MultiplicativeBase, initial_min: 10.0, initial_max: 7.5, target_value: 1.00312 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "experience_disperser",
        display_name: "Experience Disperser",
        slot: RelicSlot::Charm,
        loot_pools: &[LootPool::Wildcard],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "dispersion",
                max_level: 10,
                stats: &[
                    StatSpec { name: "distribution_ratio", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.05, initial_max: 0.15, target_value: 0.99997 },
                    StatSpec { name: "same_item_bonus", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.15, initial_max: 0.25, target_value: 0.99988 },
                    StatSpec { name: "player_xp_ratio", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.025, initial_max: 0.05, target_value: 0.49993 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "springy_boot",
        display_name: "Springy Boot",
        slot: RelicSlot::Feet,
        loot_pools: &[LootPool::Mountain],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "bounce",
                max_level: 10,
                stats: &[
                    StatSpec { name: "power", scaling: ScalingModel::Logarithmic, initial_min: 0.5, initial_max: 0.75, target_value: 1.99993 },
                    StatSpec { name: "damage_modifier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.05, initial_max: 0.15, target_value: 0.50017 },
                    StatSpec { name: "radius", scaling: ScalingModel::Logarithmic, initial_min: 1.0, initial_max: 3.0, target_value: 10.00005 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 2.5, initial_max: 5.0, target_value: 30.0075 },
                    StatSpec { name: "stun", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 4.99925 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "roller_skate",
        display_name: "Roller Skate",
        slot: RelicSlot::Feet,
        loot_pools: &[LootPool::Overworld],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "skating",
                max_level: 10,
                stats: &[
                    StatSpec { name: "speed", scaling: ScalingModel::Logarithmic, initial_min: 0.1, initial_max: 0.25, target_value: 2.50009 },
                    StatSpec { name: "step_height", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.6, initial_max: 1.0, target_value: 2.9985 },
                    StatSpec { name: "resistance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.25, target_value: 0.99988 },
                    StatSpec { name: "damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.5, target_value: 9.99875 },
                    StatSpec { name: "ignite", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 10.001 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "cut_glass_boot",
        display_name: "Cut Glass Boot",
        slot: RelicSlot::Feet,
        loot_pools: &[LootPool::Aquatic],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "glass",
                max_level: 10,
                stats: &[
                    StatSpec { name: "capacity", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 5.0, target_value: 50.0 },
                    StatSpec { name: "max_fluids", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 10.0 },
                    StatSpec { name: "speed", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.01, initial_max: 0.05, target_value: 0.1 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "piglin_mask",
        display_name: "Piglin Mask",
        slot: RelicSlot::Head,
        loot_pools: &[LootPool::Bastion],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec { name: "neutrality", max_level: 1, stats: &[] },
            AbilitySpec {
                name: "barter",
                max_level: 10,
                stats: &[
                    StatSpec { name: "trades", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 3.0, target_value: 11.75 },
                    StatSpec { name: "items_count", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 4.0, target_value: 64.004 },
                ],
            },
            AbilitySpec {
                name: "looting",
                max_level: 10,
                stats: &[
                    StatSpec { name: "chance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.15, target_value: 0.75008 },
                    StatSpec { name: "health", scaling: ScalingModel::MultiplicativeBase, initial_min: 10.0, initial_max: 7.5, target_value: 2.5125 },
                    StatSpec { name: "duration", scaling: ScalingModel::Logarithmic, initial_min: 5.0, initial_max: 10.0, target_value: 29.99998 },
                    StatSpec { name: "attack_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.005, initial_max: 0.01, target_value: 0.02999 },
                    StatSpec { name: "attack_speed", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.005, initial_max: 0.01, target_value: 0.06999 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "chef_hat",
        display_name: "Chef's Hat",
        slot: RelicSlot::Head,
        loot_pools: &[LootPool::Village],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "satiety",
                max_level: 10,
                stats: &[
                    StatSpec { name: "chance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.15, target_value: 0.5 },
                    StatSpec { name: "healing", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 10.001 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "reflective_necklace",
        display_name: "Reflective Necklace",
        slot: RelicSlot::Necklace,
        loot_pools: &[LootPool::NetherLike, LootPool::TheNether],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "reflection",
                max_level: 10,
                stats: &[
                    StatSpec { name: "chance", scaling: ScalingModel::Radical, initial_min: 0.1, initial_max: 0.25, target_value: 0.65 },
                    StatSpec { name: "damage", scaling: ScalingModel::Logarithmic, initial_min: 0.25, initial_max: 0.5, target_value: 2.49996 },
                    StatSpec { name: "lifetime", scaling: ScalingModel::Exponential, initial_min: 5.0, initial_max: 10.0, target_value: 60.04761 },
                    StatSpec { name: "piercings", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 3.0, target_value: 19.9995 },
                    StatSpec { name: "stun", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 2.50025 },
                    StatSpec { name: "bounces", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 49.999 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "jellyfish_necklace",
        display_name: "Jellyfish Necklace",
        slot: RelicSlot::Necklace,
        loot_pools: &[LootPool::Aquatic],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "regeneration",
                max_level: 10,
                stats: &[
                    StatSpec { name: "max_health", scaling: ScalingModel::Logarithmic, initial_min: 0.1, initial_max: 0.2, target_value: 1.5001 },
                    StatSpec { name: "regeneration", scaling: ScalingModel::Logarithmic, initial_min: 0.15, initial_max: 0.35, target_value: 1.99985 },
                ],
            },
            AbilitySpec {
                name: "shock",
                max_level: 10,
                stats: &[
                    StatSpec { name: "cooldown", scaling: ScalingModel::Logarithmic, initial_min: 120.0, initial_max: 60.0, target_value: 20.0 },
                    StatSpec { name: "rings", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 2.0, target_value: 6.0 },
                    StatSpec { name: "radius", scaling: ScalingModel::Radical, initial_min: 0.25, initial_max: 0.5, target_value: 4.99977 },
                    StatSpec { name: "damage", scaling: ScalingModel::Logarithmic, initial_min: 2.5, initial_max: 5.0, target_value: 19.99989 },
                    StatSpec { name: "duration", scaling: ScalingModel::Radical, initial_min: 2.5, initial_max: 5.0, target_value: 30.00017 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "ring_of_the_seven_deadly_sins",
        display_name: "Ring of the Seven Deadly Sins",
        slot: RelicSlot::Ring,
        loot_pools: &[LootPool::TheNether, LootPool::NetherLike],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "pride",
                max_level: 10,
                stats: &[
                    StatSpec { name: "multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.025, initial_max: 0.05, target_value: 0.1 },
                ],
            },
            AbilitySpec {
                name: "envy",
                max_level: 10,
                stats: &[
                    StatSpec { name: "outgoing_damage_multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.005, initial_max: 0.015, target_value: 0.025 },
                    StatSpec { name: "incoming_damage_multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.75, initial_max: 0.5, target_value: 0.25 },
                ],
            },
            AbilitySpec {
                name: "wrath",
                max_level: 10,
                stats: &[
                    StatSpec { name: "window", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 5.0 },
                    StatSpec { name: "early_multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.25, target_value: 1.0 },
                    StatSpec { name: "late_multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 0.75, target_value: 0.25 },
                ],
            },
            AbilitySpec {
                name: "sloth",
                max_level: 10,
                stats: &[
                    StatSpec { name: "time", scaling: ScalingModel::MultiplicativeBase, initial_min: 10.0, initial_max: 7.5, target_value: 0.9975 },
                    StatSpec { name: "speed", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 0.75, target_value: 0.24975 },
                ],
            },
            AbilitySpec {
                name: "greed",
                max_level: 10,
                stats: &[
                    StatSpec { name: "luck", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 3.0, target_value: 10.0 },
                    StatSpec { name: "looting", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 3.0, target_value: 10.0 },
                    StatSpec { name: "chance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.075, target_value: 0.00998 },
                ],
            },
            AbilitySpec {
                name: "gluttony",
                max_level: 10,
                stats: &[
                    StatSpec { name: "early_multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.0025, initial_max: 0.005, target_value: 0.1 },
                    StatSpec { name: "late_multiplier", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.1, initial_max: 0.05, target_value: 0.01 },
                ],
            },
            AbilitySpec {
                name: "lust",
                max_level: 10,
                stats: &[
                    StatSpec { name: "amount", scaling: ScalingModel::Additive, initial_min: 1.0, initial_max: 3.0, target_value: 13.0 },
                    StatSpec { name: "time", scaling: ScalingModel::Additive, initial_min: 360.0, initial_max: 420.0, target_value: 720.0 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "chorus_staff",
        display_name: "Chorus Staff",
        slot: RelicSlot::Hand,
        loot_pools: &[LootPool::EndLike, LootPool::TheEnd],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "blink",
                max_level: 10,
                stats: &[
                    StatSpec { name: "distance", scaling: ScalingModel::MultiplicativeBase, initial_min: 10.0, initial_max: 15.0, target_value: 30.0 },
                    StatSpec { name: "max_charge", scaling: ScalingModel::Additive, initial_min: 3.0, initial_max: 5.0, target_value: 40.0 },
                    StatSpec { name: "cooldown", scaling: ScalingModel::MultiplicativeBase, initial_min: 30.0, initial_max: 15.0, target_value: 1.0 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "clot_of_time",
        display_name: "Clot of Time",
        slot: RelicSlot::Hand,
        loot_pools: &[LootPool::TheEnd, LootPool::EndLike],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "rewind",
                max_level: 10,
                stats: &[
                    StatSpec { name: "time", scaling: ScalingModel::MultiplicativeBase, initial_min: 3.0, initial_max: 5.0, target_value: 30.0075 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "rider_flute",
        display_name: "Rider Flute",
        slot: RelicSlot::Hand,
        loot_pools: &[LootPool::Village, LootPool::Cave],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "stable",
                max_level: 10,
                stats: &[
                    StatSpec { name: "max_slots", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 2.0, target_value: 4.286 },
                    StatSpec { name: "heal", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.05, initial_max: 0.1, target_value: 0.5 },
                    StatSpec { name: "resistance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.05, initial_max: 0.1, target_value: 0.5 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "shield_of_retaliation",
        display_name: "Shield of Retaliation",
        slot: RelicSlot::Hand,
        loot_pools: &[LootPool::NetherLike, LootPool::TheNether],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "retaliation",
                max_level: 10,
                stats: &[
                    StatSpec { name: "window", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.5, initial_max: 0.75, target_value: 1.5 },
                    StatSpec { name: "miss_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.0, initial_max: 0.75, target_value: 0.1 },
                    StatSpec { name: "projectile_damage", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.25, initial_max: 0.5, target_value: 2.5 },
                    StatSpec { name: "cooldown", scaling: ScalingModel::MultiplicativeBase, initial_min: 1.5, initial_max: 1.0, target_value: 0.05 },
                    StatSpec { name: "stun", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.5, initial_max: 1.0, target_value: 2.5 },
                ],
            },
        ],
    },
    RelicSpec {
        id: "sphere_of_self_sacrifice",
        display_name: "Sphere of Self-Sacrifice",
        slot: RelicSlot::Hand,
        loot_pools: &[LootPool::TheNether, LootPool::NetherLike],
        initial_cost: DEFAULT_INITIAL_COST,
        step: DEFAULT_STEP,
        max_rank: DEFAULT_MAX_RANK,
        abilities: &[
            AbilitySpec {
                name: "sacrifice",
                max_level: 10,
                stats: &[
                    StatSpec { name: "stacks", scaling: ScalingModel::Logarithmic, initial_min: 1.0, initial_max: 2.0, target_value: 9.99985 },
                    StatSpec { name: "resistance", scaling: ScalingModel::MultiplicativeBase, initial_min: 0.01, initial_max: 0.025, target_value: 0.05003 },
                ],
            },
        ],
    },
];

/// Look up a relic spec by either short id (`leafy_mantle`) or full id (`relics:leafy_mantle`).
pub fn find_relic(id: &str) -> Option<&'static RelicSpec> {
    let short = id.strip_prefix("relics:").unwrap_or(id);
    RELICS.iter().find(|r| r.id == short)
}

/// Deterministic SplitMix64 PRNG for clean-room stat rolls & loot decisions.
pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Action verbs for `/relics` subcommands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandAction {
    Set,
    Add,
    Remove,
}

impl CommandAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "set" => Some(Self::Set),
            "add" => Some(Self::Add),
            "remove" => Some(Self::Remove),
            _ => None,
        }
    }

    pub fn apply_u32(self, current: u32, delta: i32, max: u32) -> u32 {
        match self {
            Self::Set => delta.clamp(0, max as i32) as u32,
            Self::Add => {
                let next = (current as i64) + (delta as i64);
                next.clamp(0, max as i64) as u32
            }
            Self::Remove => {
                let next = (current as i64) - (delta as i64);
                next.clamp(0, max as i64) as u32
            }
        }
    }
}

/// Per-ability persisted state on a relic stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbilityState {
    pub level: u32,
    pub researched: bool,
    /// Quality roll (`0..=10`) keyed by stat name.
    pub stat_qualities: BTreeMap<String, u8>,
}

/// Persisted progression state for a single relic ItemStack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelicState {
    pub level: u32,
    pub experience: u32,
    pub points: u32,
    pub abilities: BTreeMap<String, AbilityState>,
}

impl RelicState {
    /// Roll a fresh state for `spec` using deterministic `seed`.
    pub fn new_rolled(spec: &RelicSpec, mut seed: u64) -> Self {
        let mut abilities = BTreeMap::new();
        for ab in spec.abilities {
            let mut stat_qualities = BTreeMap::new();
            for st in ab.stats {
                let q = (splitmix64(&mut seed) % (MAX_QUALITY as u64 + 1)) as u8;
                stat_qualities.insert(st.name.to_string(), q);
            }
            abilities.insert(
                ab.name.to_string(),
                AbilityState {
                    level: 0,
                    researched: true,
                    stat_qualities,
                },
            );
        }
        Self {
            level: 0,
            experience: 0,
            points: 0,
            abilities,
        }
    }

    /// Ensure all abilities/stats defined in `spec` exist in this state.
    pub fn ensure_schema(&mut self, spec: &RelicSpec, mut seed: u64) {
        for ab in spec.abilities {
            let entry = self
                .abilities
                .entry(ab.name.to_string())
                .or_insert_with(|| AbilityState {
                    level: 0,
                    researched: true,
                    stat_qualities: BTreeMap::new(),
                });
            for st in ab.stats {
                entry
                    .stat_qualities
                    .entry(st.name.to_string())
                    .or_insert_with(|| (splitmix64(&mut seed) % (MAX_QUALITY as u64 + 1)) as u8);
            }
        }
    }

    /// Average quality across all rolled stats (`0..=10`).
    pub fn quality(&self) -> u8 {
        let mut sum = 0u32;
        let mut count = 0u32;
        for ab in self.abilities.values() {
            for &q in ab.stat_qualities.values() {
                sum += q.min(MAX_QUALITY) as u32;
                count += 1;
            }
        }
        if count == 0 {
            MAX_QUALITY
        } else {
            ((sum + count / 2) / count).min(MAX_QUALITY as u32) as u8
        }
    }

    /// Current rank (`0..=max_rank`) computed proportionally from level.
    pub fn rank(&self, spec: &RelicSpec) -> u32 {
        let max_l = spec.max_level();
        if max_l == 0 {
            return spec.max_rank;
        }
        ((self.level.min(max_l) * spec.max_rank) / max_l).min(spec.max_rank)
    }

    /// XP progress fraction in `0.0..=1.0` toward the next level.
    pub fn xp_progress(&self, spec: &RelicSpec) -> f64 {
        let max_l = spec.max_level();
        if self.level >= max_l {
            return 1.0;
        }
        let needed = spec.xp_for_next_level(self.level);
        if needed == 0 {
            return 1.0;
        }
        (self.experience as f64 / needed as f64).clamp(0.0, 1.0)
    }

    /// Add XP and automatically level up + award leveling points. Returns levels gained.
    pub fn add_experience(&mut self, spec: &RelicSpec, amount: u32) -> u32 {
        let max_l = spec.max_level();
        if self.level >= max_l {
            self.experience = 0;
            return 0;
        }
        self.experience = self.experience.saturating_add(amount);
        let mut gained = 0u32;
        while self.level < max_l {
            let needed = spec.xp_for_next_level(self.level);
            if needed == 0 || self.experience < needed {
                break;
            }
            self.experience -= needed;
            self.level += 1;
            self.points = self.points.saturating_add(1);
            gained += 1;
        }
        if self.level >= max_l {
            self.experience = 0;
        }
        gained
    }

    /// Set level explicitly (`0..=max_level`), resetting XP overflow and syncing points floor.
    pub fn set_level(&mut self, spec: &RelicSpec, new_level: u32) {
        let clamped = new_level.min(spec.max_level());
        let old = self.level;
        self.level = clamped;
        self.experience = 0;
        if clamped > old {
            self.points = self.points.saturating_add(clamped - old);
        } else {
            self.points = self.points.min(clamped);
        }
    }

    /// Upgrade an ability by 1 level if points are available.
    pub fn upgrade_ability(&mut self, spec: &RelicSpec, ability_name: &str) -> bool {
        let Some(ab_spec) = spec.ability(ability_name) else {
            return false;
        };
        if self.points == 0 {
            return false;
        }
        let ab = self
            .abilities
            .entry(ability_name.to_string())
            .or_insert_with(|| AbilityState {
                level: 0,
                researched: true,
                stat_qualities: BTreeMap::new(),
            });
        if ab.level >= ab_spec.max_level {
            return false;
        }
        ab.level += 1;
        self.points -= 1;
        true
    }

    /// Reset all ability levels and refund invested points.
    pub fn reset_abilities(&mut self) -> u32 {
        let mut refunded = 0u32;
        for ab in self.abilities.values_mut() {
            refunded = refunded.saturating_add(ab.level);
            ab.level = 0;
        }
        self.points = self.points.saturating_add(refunded);
        refunded
    }

    /// Maximize the relic: set level to max, max out every ability, and clear XP overflow.
    pub fn maximize(&mut self, spec: &RelicSpec) {
        self.level = spec.max_level();
        self.experience = 0;
        self.points = 0;
        for ab in spec.abilities {
            let entry = self
                .abilities
                .entry(ab.name.to_string())
                .or_insert_with(|| AbilityState {
                    level: 0,
                    researched: true,
                    stat_qualities: BTreeMap::new(),
                });
            entry.level = ab.max_level;
            entry.researched = true;
            for st in ab.stats {
                entry.stat_qualities.insert(st.name.to_string(), MAX_QUALITY);
            }
        }
    }

    /// Minimize the relic: set level, XP, points, and all ability levels to 0.
    pub fn minimize(&mut self, spec: &RelicSpec) {
        self.level = 0;
        self.experience = 0;
        self.points = 0;
        for ab in spec.abilities {
            let entry = self
                .abilities
                .entry(ab.name.to_string())
                .or_insert_with(|| AbilityState {
                    level: 0,
                    researched: true,
                    stat_qualities: BTreeMap::new(),
                });
            entry.level = 0;
        }
    }

    /// Reroll every stat's quality (0..=10) using deterministic `seed`.
    pub fn reroll_stats(&mut self, spec: &RelicSpec, mut seed: u64) -> u8 {
        for ab in spec.abilities {
            let entry = self
                .abilities
                .entry(ab.name.to_string())
                .or_insert_with(|| AbilityState {
                    level: 0,
                    researched: true,
                    stat_qualities: BTreeMap::new(),
                });
            for st in ab.stats {
                let q = (splitmix64(&mut seed) % (MAX_QUALITY as u64 + 1)) as u8;
                entry.stat_qualities.insert(st.name.to_string(), q);
            }
        }
        self.quality()
    }

    /// Effective value of a specific stat on a specific ability.
    pub fn stat_value(&self, spec: &RelicSpec, ability_name: &str, stat_name: &str) -> Option<f64> {
        let ab_spec = spec.ability(ability_name)?;
        let st_spec = ab_spec.stats.iter().find(|s| s.name == stat_name)?;
        let ab_state = self.abilities.get(ability_name);
        let q = ab_state
            .and_then(|a| a.stat_qualities.get(stat_name).copied())
            .unwrap_or(0);
        let lvl = ab_state.map(|a| a.level).unwrap_or(0);
        Some(st_spec.value_at(q, lvl, ab_spec.max_level))
    }

    /// Encode into a compact deterministic string (`v1|lvl=..|xp=..|pts=..|ab:name:lvl:r:s=q,...`).
    pub fn encode(&self) -> String {
        let mut out = format!("v1|lvl={}|xp={}|pts={}", self.level, self.experience, self.points);
        for (ab_name, ab) in &self.abilities {
            out.push_str("|ab=");
            out.push_str(ab_name);
            out.push(':');
            out.push_str(&ab.level.to_string());
            out.push(':');
            out.push(if ab.researched { '1' } else { '0' });
            out.push(':');
            for (i, (st_name, q)) in ab.stat_qualities.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(st_name);
                out.push('=');
                out.push_str(&q.to_string());
            }
        }
        out
    }

    /// Decode from the compact string produced by [`Self::encode`].
    pub fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split('|');
        if parts.next()? != "v1" {
            return None;
        }
        let mut level = 0u32;
        let mut experience = 0u32;
        let mut points = 0u32;
        let mut abilities = BTreeMap::new();
        for part in parts {
            if let Some(v) = part.strip_prefix("lvl=") {
                level = v.parse().ok()?;
            } else if let Some(v) = part.strip_prefix("xp=") {
                experience = v.parse().ok()?;
            } else if let Some(v) = part.strip_prefix("pts=") {
                points = v.parse().ok()?;
            } else if let Some(v) = part.strip_prefix("ab=") {
                let segs: Vec<&str> = v.splitn(4, ':').collect();
                if segs.len() < 4 {
                    continue;
                }
                let ab_name = segs[0].to_string();
                let ab_lvl: u32 = segs[1].parse().ok()?;
                let researched = segs[2] != "0";
                let mut stat_qualities = BTreeMap::new();
                if !segs[3].is_empty() {
                    for kv in segs[3].split(',') {
                        if let Some((k, qv)) = kv.split_once('=')
                            && let Ok(q) = qv.parse::<u8>()
                        {
                            stat_qualities.insert(k.to_string(), q.min(MAX_QUALITY));
                        }
                    }
                }
                abilities.insert(
                    ab_name,
                    AbilityState {
                        level: ab_lvl,
                        researched,
                        stat_qualities,
                    },
                );
            }
        }
        Some(Self {
            level,
            experience,
            points,
            abilities,
        })
    }
}

/// Number of relic XP orbs spawned by `ThrownRelicExperienceBottle` (`10 + roll % 10`).
pub fn experience_bottle_orbs(roll: u64) -> u32 {
    10 + (roll % 10) as u32
}

/// Relic XP awarded when using a `RelicExperienceBottle` (`orbs * 10`, range `100..=190`).
pub fn experience_bottle_total_xp(roll: u64) -> u32 {
    experience_bottle_orbs(roll) * 10
}

/// Modified consumption duration for meatballs with Chef Hat (`max(1, ceil(base / mult))`).
pub fn meatball_use_duration(base_ticks: i32, chef_hat_speed_mult: f64) -> i32 {
    if chef_hat_speed_mult <= 1.0 {
        return base_ticks;
    }
    ((base_ticks as f64) / chef_hat_speed_mult).ceil().max(1.0) as i32
}

/// Incoming damage after Kinetic Belt gliding resistance (clamped to `[0.0, damage]`).
pub fn apply_damage_reduction(damage: f32, resistance_fraction: f64) -> f32 {
    let frac = resistance_fraction.clamp(0.0, 0.75) as f32;
    (damage * (1.0 - frac)).max(0.0)
}

/// Incoming damage after Hunting Belt pet-pack resistance.
pub fn hunting_belt_damage(damage: f32, pet_count: u32, resistance_per_pet: f64) -> f32 {
    apply_damage_reduction(damage, pet_count as f64 * resistance_per_pet)
}

/// Reflective Necklace damage reflected back to attacker.
pub fn reflective_necklace_damage(incoming: f32, reflection_mult: f64) -> f32 {
    (incoming as f64 * reflection_mult.max(0.0)).min(incoming as f64 * 2.5) as f32
}

/// Ring of the Seven Deadly Sins damage multiplier (envy + pride).
pub fn ring_incoming_damage(damage: f32, incoming_mult: f64) -> f32 {
    (damage as f64 * incoming_mult.clamp(0.25, 2.0)) as f32
}

/// Chef Hat healing bonus.
pub fn chef_hat_healed_amount(base_heal: f32, bonus_amount: f64) -> f32 {
    base_heal + (bonus_amount.max(0.0) * 0.25) as f32
}

/// Springy Boot jump power multiplier (`1.0 + power * 0.15`, capped cleanly at `1.45`).
pub fn springy_boot_jump_multiplier(power_stat: f64) -> f32 {
    (1.0 + power_stat.clamp(0.0, 3.0) * 0.15) as f32
}

/// Base drop chance for finding a relic in a matching chest loot table.
pub fn relic_chest_drop_chance(table: &str) -> f64 {
    if !table.contains("chests/") {
        return 0.0;
    }
    if table.contains("bastion") || table.contains("ancient_city") || table.contains("end_city") {
        0.18
    } else if table.contains("stronghold") || table.contains("buried_treasure") {
        0.15
    } else {
        0.10
    }
}

/// Candidate relics eligible for a given `(dimension, table)` chest loot roll.
pub fn eligible_relics_for_loot(dimension: &str, table: &str) -> Vec<&'static RelicSpec> {
    RELICS
        .iter()
        .filter(|r| r.loot_pools.iter().any(|p| p.matches(dimension, table)))
        .collect()
}

/// Chance for `greed_loot` bonus drop on mob kill.
pub fn greed_bonus_drop_chance(greed_chance_stat: f64) -> f64 {
    greed_chance_stat.clamp(0.0, 0.5)
}

/// Returns true during Minecraft nighttime (`13000..23000` ticks of the 24000-tick day cycle).
pub fn is_night_time(day_time: i64) -> bool {
    let t = day_time.rem_euclid(24_000);
    (13_000..23_000).contains(&t)
}

/// Fall damage multiplier combining Springy Boot bounce cushion and Glitchy Mantle fall scaling.
/// Returns `0.0` when Springy Boot fully absorbs a fall, otherwise clamped to `[0.0, 1.0]`.
pub fn relic_fall_multiplier(springy_power: f64, glitchy_fall_stat: f64) -> f32 {
    let mut mult = 1.0_f64;
    if springy_power > 0.0 {
        let cushion = (0.35 + springy_power * 0.25).clamp(0.0, 0.9);
        mult *= 1.0 - cushion;
    }
    if glitchy_fall_stat > 0.0 && glitchy_fall_stat < 1.0 {
        mult *= glitchy_fall_stat.clamp(0.1, 1.0);
    }
    mult.clamp(0.0, 1.0) as f32
}

/// Outgoing damage multiplier combining Ring of the Seven Deadly Sins (envy + pride)
/// and Midnight Mantle (`phase.attack_damage`). Clamped cleanly to `[1.0, 2.5]`.
pub fn outgoing_damage_multiplier(
    ring_envy_out: f64,
    ring_pride_mult: f64,
    midnight_attack_bonus: f64,
) -> f32 {
    let bonus = ring_envy_out.max(0.0) + ring_pride_mult.max(0.0) + midnight_attack_bonus.max(0.0) * 0.25;
    (1.0 + bonus).clamp(1.0, 2.5) as f32
}

/// Bonus Relic XP distributed to another relic via Experience Disperser.
pub fn experience_dispersion_share(base_xp: u32, distribution_ratio: f64) -> u32 {
    if base_xp == 0 || distribution_ratio <= 0.0 {
        return 0;
    }
    ((base_xp as f64) * distribution_ratio.clamp(0.05, 1.0)).round() as u32
}

/// Safe upward blink distance for Chorus Staff derived from `blink.distance` stat (capped for open-air).
pub fn chorus_blink_height(distance_stat: f64) -> f64 {
    (2.5 + distance_stat.clamp(0.0, 30.0) * 0.1).clamp(2.5, 5.5)
}

/// Determine whether a Glitchy Mantle distortion dodge triggers (`miss_chance` clamped to `[0.0, 0.5]`).
pub fn glitchy_dodge_triggers(miss_chance: f64, roll_unit: f64) -> bool {
    let p = miss_chance.clamp(0.0, 0.5);
    p > 0.0 && roll_unit >= 0.0 && roll_unit < p
}
