//! Complete catalog of all 48 Reliquified Artifacts relic definitions.
//!
//! Pure data module (zero Horizon types). Every ability id, stat id, initial range,
//! target value, and rank modifier (R1/R3/R5) matches `reliquified_artifacts-1.21.1-1.0.9`.

/// Equipment category corresponding to the upstream Artifacts/Curios slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelicCategory {
    Held,
    Bracelet,
    Charm,
    Feet,
    Hands,
    Hat,
    Necklace,
}

impl RelicCategory {
    /// Lowercase canonical name matching package/display categories.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::Bracelet => "bracelet",
            Self::Charm => "charm",
            Self::Feet => "feet",
            Self::Hands => "hands",
            Self::Hat => "hat",
            Self::Necklace => "necklace",
        }
    }

    /// Parse a category name (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "held" => Some(Self::Held),
            "bracelet" => Some(Self::Bracelet),
            "charm" => Some(Self::Charm),
            "feet" => Some(Self::Feet),
            "hands" => Some(Self::Hands),
            "hat" => Some(Self::Hat),
            "necklace" => Some(Self::Necklace),
            _ => None,
        }
    }
}

/// Stat definition using Relics' multiplicative-base scaling from level 0 to `max_level`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatDef {
    pub id: &'static str,
    pub init_min: f64,
    pub init_max: f64,
    pub target_val: f64,
}

impl StatDef {
    /// Midpoint initial roll value (deterministic baseline).
    pub const fn init_mid(&self) -> f64 {
        (self.init_min + self.init_max) * 0.5
    }

    /// Linearly interpolate a rolled base value toward `target_val` as `level / max_level`.
    pub fn value_at(&self, base_roll: f64, level: u32, max_level: u32) -> f64 {
        let clamped_roll = if self.init_min <= self.init_max {
            base_roll.clamp(self.init_min, self.init_max)
        } else {
            base_roll.clamp(self.init_max, self.init_min)
        };
        if max_level == 0 {
            return clamped_roll;
        }
        let t = (level.min(max_level) as f64) / (max_level as f64);
        clamped_roll + (self.target_val - clamped_roll) * t
    }
}

/// Rank milestone unlocked at ability level 1, 3, or 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RankModifier {
    pub rank: u32,
    pub id: &'static str,
}

/// Ability definition belonging to a relic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbilityDef {
    pub id: &'static str,
    pub max_level: u32,
    pub stats: &'static [StatDef],
    pub ranks: &'static [RankModifier],
}

/// One Artifact-as-Relic entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RelicDef {
    pub id: &'static str,
    pub item_id: &'static str,
    pub category: RelicCategory,
    pub abilities: &'static [AbilityDef],
}

const fn stat(id: &'static str, init_min: f64, init_max: f64, target_val: f64) -> StatDef {
    StatDef { id, init_min, init_max, target_val }
}

const fn rank(r: u32, id: &'static str) -> RankModifier {
    RankModifier { rank: r, id }
}

const fn ability(
    id: &'static str,
    max_level: u32,
    stats: &'static [StatDef],
    ranks: &'static [RankModifier],
) -> AbilityDef {
    AbilityDef { id, max_level, stats, ranks }
}

const EVERLASTING_BEEF_ABILITIES: &[AbilityDef] = &[ability(
    "meal",
    10,
    &[
        stat("regeneration", 30.0, 25.0, 10.0025),
        stat("healing", 0.5, 2.5, 5.0025),
        stat("preservation_chance", 0.01, 0.05, 0.14993),
        stat("consume_speed", 0.1, 0.25, 0.50025),
        stat("durability", 1.0, 3.0, 4.995),
    ],
    &[rank(1, "restoration"), rank(3, "preservation"), rank(5, "quick_meal")],
)];

const ETERNAL_STEAK_ABILITIES: &[AbilityDef] = &[ability(
    "meal",
    10,
    &[
        stat("regeneration", 30.0, 25.0, 4.9975),
        stat("healing", 0.5, 2.5, 9.99875),
        stat("preservation_chance", 0.01, 0.05, 0.24985),
        stat("consume_speed", 0.1, 0.25, 0.7505),
        stat("durability", 1.0, 3.0, 10.00035),
    ],
    &[rank(1, "restoration"), rank(3, "preservation"), rank(5, "quick_meal")],
)];

const UMBRELLA_ABILITIES: &[AbilityDef] = &[
    ability(
        "glider",
        10,
        &[
            stat("bounces", 1.0, 3.0, 15.0015),
            stat("strength", 0.5, 0.75, 0.99938),
            stat("vanishing_duration", 1.0, 3.0, 10.0035),
            stat("fall_speed", 0.25, 0.35, 0.15033),
        ],
        &[rank(1, "bounce"), rank(5, "vanishing")],
    ),
    ability(
        "shield",
        10,
        &[
            stat("hits", 2.0, 5.0, 25.0025),
            stat("repel_distance", 0.5, 1.0, 2.001),
            stat("cooldown", 10.0, 15.0, 0.9825),
        ],
        &[rank(3, "repel")],
    ),
];

const ONION_RING_ABILITIES: &[AbilityDef] = &[ability(
    "hunger_mining",
    10,
    &[
        stat("speed_per_hunger", 0.01, 0.05, 0.10005),
        stat("food_boost", 0.1, 0.25, 0.99988),
        stat("food_boost_duration", 3.0, 5.0, 10.005),
        stat("hunger_restore_chance", 0.05, 0.1, 0.50005),
    ],
    &[rank(1, "food_rush"), rank(3, "sustenance"), rank(5, "perfect_focus")],
)];

const WITHERED_BRACELET_ABILITIES: &[AbilityDef] = &[ability(
    "withering",
    10,
    &[
        stat("chance", 0.05, 0.15, 0.99997),
        stat("wither_duration", 3.0, 5.0, 30.0075),
        stat("wither_level", 1.0, 1.0, 5.0005),
        stat("spread_duration", 3.0, 5.0, 10.005),
        stat("spread_radius", 3.0, 5.0, 30.0075),
    ],
    &[rank(1, "resistance"), rank(3, "spread"), rank(5, "leech")],
)];

const ANTIDOTE_VESSEL_ABILITIES: &[AbilityDef] = &[ability(
    "antidote",
    10,
    &[
        stat("duration_reduction", 0.15, 0.25, 0.50025),
        stat("resistance_per_effect", 0.025, 0.05, 0.10005),
        stat("immunity_duration", 3.0, 5.0, 10.005),
    ],
    &[rank(1, "resilience"), rank(3, "recovery"), rank(5, "limiter")],
)];

const CHORUS_TOTEM_ABILITIES: &[AbilityDef] = &[ability(
    "chorus",
    10,
    &[
        stat("cooldown", 75.0, 100.0, 33.5),
        stat("regen_boost", 0.15, 0.4, 1.52),
        stat("regen_boost_duration", 3.0, 5.0, 10.005),
        stat("blind_radius", 3.0, 5.0, 10.005),
        stat("blind_duration", 1.0, 3.0, 10.0035),
        stat("vanishing_duration", 3.0, 5.0, 10.005),
    ],
    &[rank(1, "recovery"), rank(3, "disorient"), rank(5, "vanishing")],
)];

const CLOUD_IN_BOTTLE_ABILITIES: &[AbilityDef] = &[ability(
    "jump",
    10,
    &[
        stat("count", 1.0, 3.0, 10.0035),
        stat("slow_fall_duration", 3.0, 5.0, 10.005),
        stat("updraft_bonus", 0.25, 0.5, 2.50025),
    ],
    &[rank(1, "slow_fall"), rank(3, "updraft"), rank(5, "combat_recovery")],
)];

const CRYSTAL_HEART_ABILITIES: &[AbilityDef] = &[ability(
    "heart",
    10,
    &[
        stat("bonus_health", 2.0, 6.0, 20.007),
        stat("cooldown", 50.0, 60.0, 10.041),
        stat("full_health_resistance", 0.1, 0.25, 0.64988),
        stat("low_health_heal_bonus", 0.15, 0.35, 1.00048),
        stat("heavy_hit_threshold", 0.75, 0.5, 0.24975),
        stat("immortality_duration", 1.0, 3.0, 10.0035),
    ],
    &[rank(1, "bastion"), rank(3, "recuperation"), rank(5, "survival")],
)];

const HELIUM_FLAMINGO_ABILITIES: &[AbilityDef] = &[ability(
    "flying",
    10,
    &[
        stat("time", 5.0, 10.0, 60.015),
        stat("speed_bonus", 0.15, 0.35, 1.00048),
        stat("ranged_damage_bonus", 0.15, 0.35, 1.00048),
        stat("resistance", 0.05, 0.15, 0.50017),
    ],
    &[rank(1, "aerial_archery"), rank(3, "aerial_guard"), rank(5, "efficient_hover")],
)];

const OBSIDIAN_SKULL_ABILITIES: &[AbilityDef] = &[ability(
    "lava",
    10,
    &[
        stat("duration", 5.0, 15.0, 59.9925),
        stat("low_reserve_speed_bonus", 0.15, 0.25, 0.99988),
        stat("damage_reduction", 0.1, 0.25, 0.74963),
    ],
    &[rank(1, "lava_launch"), rank(3, "heat_surge"), rank(5, "obsidian_skin")],
)];

const UNIVERSAL_ATTRACTOR_ABILITIES: &[AbilityDef] = &[ability(
    "magnetism",
    10,
    &[stat("radius", 3.0, 5.0, 10.005)],
    &[rank(1, "experience"), rank(3, "projectiles"), rank(5, "teleport")],
)];

const WARP_DRIVE_ABILITIES: &[AbilityDef] = &[ability(
    "warp",
    10,
    &[
        stat("cooldown", 3.5, 5.0, 0.5025),
        stat("blind_radius", 3.0, 5.0, 10.005),
        stat("blind_duration", 3.0, 5.0, 10.005),
    ],
    &[rank(1, "protection"), rank(3, "disorientation"), rank(5, "weightless")],
)];

const AQUA_DASHERS_ABILITIES: &[AbilityDef] = &[ability(
    "water_dash",
    10,
    &[
        stat("speed_penalty", 0.75, 1.0, -0.001),
        stat("recovery_time", 7.5, 10.0, 0.97),
        stat("jump_bonus", 0.15, 0.35, 1.00048),
    ],
    &[rank(1, "water_jump"), rank(3, "free_dash"), rank(5, "projectile_phase")],
)];

const BUNNY_HOPPERS_ABILITIES: &[AbilityDef] = &[ability(
    "jump",
    10,
    &[
        stat("duration", 0.5, 1.0, 5.0005),
        stat("repel_radius", 1.0, 3.0, 4.995),
        stat("impact_damage_bonus", 0.25, 0.5, 1.49925),
    ],
    &[rank(1, "repel"), rank(3, "safe_landing"), rank(5, "impact")],
)];

const FLIPPERS_ABILITIES: &[AbilityDef] = &[ability(
    "swim",
    10,
    &[
        stat("speed", 0.5, 0.35, 1.00048),
        stat("air_loss_reduction", 0.15, 0.35, 0.49945),
        stat("evasion", 0.05, 0.1, 0.50005),
    ],
    &[rank(1, "buoyancy"), rank(3, "breathing"), rank(5, "evasion")],
)];

const KITTY_SLIPPERS_ABILITIES: &[AbilityDef] = &[
    ability(
        "feline_aura",
        10,
        &[
            stat("radius", 8.0, 16.0, 32.016),
            stat("crouch_speed_bonus", 0.15, 0.35, 1.00048),
            stat("fall_damage_reduction", 0.35, 0.5, 1.0005),
        ],
        &[rank(1, "crouch_speed"), rank(3, "soft_landing")],
    ),
    ability(
        "nine_lives",
        10,
        &[
            stat("survival_chance", 0.025, 0.1, 0.50005),
            stat("evasion_chance", 0.1, 0.25, 0.50025),
        ],
        &[rank(5, "evasion")],
    ),
];

const ROOTED_BOOTS_ABILITIES: &[AbilityDef] = &[ability(
    "devouring",
    10,
    &[
        stat("hunger_restore", 1.0, 2.0, 5.003),
        stat("saturation_restore", 1.0, 2.0, 3.001),
        stat("cooldown", 25.0, 30.0, 5.01),
        stat("restoration_delay", 15.0, 20.0, 5.02),
        stat("healing", 1.0, 2.0, 5.003),
        stat("fertilizer_interval", 15.0, 20.0, 0.96),
    ],
    &[rank(1, "restoration"), rank(3, "healing"), rank(5, "fertilizer")],
)];

const RUNNING_SHOES_ABILITIES: &[AbilityDef] = &[ability(
    "runner",
    10,
    &[
        stat("max_speed_bonus", 0.08, 0.35, 1.00048),
        stat("max_step_bonus", 0.15, 0.45, 1.71),
        stat("jump_charge_bonus", 0.05, 0.1, 0.25015),
    ],
    &[rank(1, "step_up"), rank(3, "jump_boost"), rank(5, "immortality")],
)];

const SNOWSHOES_ABILITIES: &[AbilityDef] = &[ability(
    "snow",
    10,
    &[
        stat("speed_bonus", 0.1, 0.35, 1.00048),
        stat("linger_duration", 3.0, 5.0, 10.005),
    ],
    &[rank(1, "powder_walk"), rank(3, "frost_immunity"), rank(5, "linger")],
)];

const STEADFAST_SPIKES_ABILITIES: &[AbilityDef] = &[
    ability(
        "resistance",
        10,
        &[stat("modifier", 0.15, 0.35, 1.00048)],
        &[rank(3, "crouch"), rank(5, "anchor")],
    ),
    ability(
        "wall_slide",
        10,
        &[stat("damage_resistance", 0.15, 0.35, 1.00048)],
        &[rank(1, "damage_resistance")],
    ),
];

const STRIDER_SHOES_ABILITIES: &[AbilityDef] = &[ability(
    "lava_stride",
    10,
    &[
        stat("speed_penalty", 0.75, 1.0, -0.001),
        stat("recovery_time", 7.5, 10.0, 0.97),
        stat("jump_bonus", 0.15, 0.35, 1.00048),
    ],
    &[rank(1, "lava_jump"), rank(3, "free_stride"), rank(5, "fire_immunity")],
)];

const DIGGING_CLAWS_ABILITIES: &[AbilityDef] = &[ability(
    "digging",
    10,
    &[
        stat("speed", 0.15, 0.35, 2.49987),
        stat("bare_hands_speed", 0.35, 0.5, 2.50025),
        stat("momentum_per_block", 0.01, 0.05, 0.10005),
        stat("momentum_window", 3.0, 5.0, 10.005),
    ],
    &[rank(1, "bare_hands"), rank(3, "momentum"), rank(5, "mastery")],
)];

const FERAL_CLAWS_ABILITIES: &[AbilityDef] = &[ability(
    "feral",
    10,
    &[
        stat("window", 1.0, 2.5, 5.0025),
        stat("max_charges", 3.0, 5.0, 25.0025),
        stat("attack_speed_per_charge", 0.025, 0.05, 0.10005),
        stat("invulnerability_reduction", 0.05, 0.1, 0.25015),
    ],
    &[rank(1, "retaliation"), rank(3, "linger"), rank(5, "rend")],
)];

const FIRE_GAUNTLET_ABILITIES: &[AbilityDef] = &[ability(
    "flame",
    10,
    &[
        stat("fire_duration", 3.0, 5.0, 30.0075),
        stat("burning_damage_bonus", 0.15, 0.35, 1.00048),
        stat("spread_radius", 3.0, 5.0, 30.0075),
        stat("spread_fire_duration", 3.0, 5.0, 10.005),
        stat("spark_count", 1.0, 3.0, 10.0035),
        stat("spark_damage", 1.0, 3.0, 10.0035),
        stat("spark_fire_duration", 1.0, 4.0, 8.004),
    ],
    &[rank(1, "burning_damage"), rank(3, "spread"), rank(5, "spark")],
)];

const GOLDEN_HOOK_ABILITIES: &[AbilityDef] = &[ability(
    "hook",
    10,
    &[
        stat("experience_bonus", 0.15, 0.35, 2.49987),
        stat("experience_pull_radius", 3.0, 5.0, 10.005),
        stat("entities_pull_radius", 3.0, 5.0, 10.005),
        stat("steal_chance", 0.01, 0.025, 0.05003),
    ],
    &[rank(1, "boat_guard"), rank(3, "crowd_pull"), rank(5, "disarm")],
)];

const PICKAXE_HEATER_ABILITIES: &[AbilityDef] = &[ability(
    "heating",
    10,
    &[
        stat("smelt_chance", 0.15, 0.35, 1.00048),
        stat("ignite_duration", 3.0, 5.0, 30.0075),
        stat("stack_bonus", 0.01, 0.05, 0.10005),
        stat("fortune_chance", 0.05, 0.1, 0.25015),
        stat("fortune_max_casts", 1.0, 3.0, 6.003),
    ],
    &[rank(1, "blazing_strike"), rank(3, "overheat"), rank(5, "molten_luck")],
)];

const POCKET_PISTON_ABILITIES: &[AbilityDef] = &[ability(
    "piston",
    10,
    &[
        stat("range_bonus", 0.25, 0.5, 2.50025),
        stat("empty_hand_knockback", 0.25, 0.5, 2.50025),
        stat("distance_bonus_per_block", 0.01, 0.025, 0.09999),
        stat("stun_duration", 1.0, 2.0, 5.003),
    ],
    &[rank(1, "repulse"), rank(3, "distance_power"), rank(5, "long_reach_stun")],
)];

const POWER_GLOVE_ABILITIES: &[AbilityDef] = &[ability(
    "power",
    10,
    &[
        stat("hits_required", 10.0, 7.0, 3.0065),
        stat("power_damage_bonus", 1.0, 1.5, 5.00175),
        stat("armor_ignore", 0.15, 0.35, 1.00048),
    ],
    &[rank(1, "shield_break"), rank(3, "armor_pierce"), rank(5, "echo_strike")],
)];

const VAMPIRIC_GLOVE_ABILITIES: &[AbilityDef] = &[ability(
    "vampire",
    10,
    &[
        stat("lifesteal", 0.1, 0.25, 0.99988),
        stat("streak_heal_bonus", 0.01, 0.025, 0.07496),
        stat("streak_window", 1.0, 3.0, 4.995),
        stat("max_streak_bonuses", 1.0, 3.0, 4.995),
        stat("kill_heal", 0.1, 0.25, 0.50025),
        stat("overheal_absorption_cap", 2.0, 6.0, 20.007),
    ],
    &[rank(1, "streak"), rank(3, "execution_heal"), rank(5, "overheal_absorption")],
)];

const ANGLERS_HAT_ABILITIES: &[AbilityDef] = &[ability(
    "catch",
    10,
    &[
        stat("chance", 0.1, 0.25, 0.74963),
        stat("heal", 0.5, 2.5, 9.99875),
        stat("treasure_chance", 0.05, 0.1, 0.25015),
        stat("max_casts", 1.0, 5.0, 49.9925),
    ],
    &[rank(1, "quick_bite"), rank(3, "healing"), rank(5, "treasure")],
)];

const COWBOY_HAT_ABILITIES: &[AbilityDef] = &[ability(
    "riding",
    10,
    &[
        stat("amount", 0.1, 0.25, 2.0),
        stat("reach", 0.15, 0.35, 5.0),
        stat("absorption", 2.0, 6.0, 20.0),
    ],
    &[rank(1, "taming"), rank(3, "reach"), rank(5, "mounted_absorption")],
)];

const DRINKING_HAT_ABILITIES: &[AbilityDef] = &[ability(
    "drinking",
    10,
    &[
        stat("speed", 0.25, 0.5, 2.50025),
        stat("hunger", 1.0, 3.0, 10.0035),
        stat("health", 2.5, 5.0, 19.9975),
        stat("air", 25.0, 75.0, 250.0875),
    ],
    &[rank(1, "breathing"), rank(3, "nutrition"), rank(5, "healing")],
)];

const NIGHT_VISION_GOGGLES_ABILITIES: &[AbilityDef] = &[ability(
    "vision",
    10,
    &[
        stat("amount", 0.05, 0.25, 0.99988),
        stat("miss_chance", 0.05, 0.25, 0.50025),
        stat("damage_bonus", 0.15, 0.35, 2.49987),
    ],
    &[rank(1, "clarity"), rank(3, "evasion"), rank(5, "ambush")],
)];

const SNORKEL_ABILITIES: &[AbilityDef] = &[ability(
    "snorkeling",
    10,
    &[
        stat("water_depth", 1.0, 3.0, 15.0015),
        stat("reserve_duration", 5.0, 10.0, 60.015),
        stat("drowning_resistance", 0.05, 0.25, 0.50025),
    ],
    &[rank(1, "vision"), rank(3, "reserve"), rank(5, "resistance")],
)];

const SUPERSTITIOUS_HAT_ABILITIES: &[AbilityDef] = &[ability(
    "looting",
    10,
    &[
        stat("chance", 0.05, 0.15, 0.75008),
        stat("first_kill_window", 60.0, 50.0, 10.0125),
        stat("first_kill_bonus", 0.1, 0.25, 0.50025),
        stat("animal_bonus", 1.0, 3.0, 10.0035),
        stat("streak_window", 3.0, 5.0, 10.005),
        stat("streak_bonus", 0.025, 0.05, 0.14993),
        stat("streak_max_effects", 1.0, 3.0, 4.995),
        stat("max_casts", 1.0, 5.0, 49.9925),
    ],
    &[rank(1, "first_kill"), rank(3, "beast_hunter"), rank(5, "streak")],
)];

const VILLAGER_HAT_ABILITIES: &[AbilityDef] = &[
    ability(
        "trade_surge",
        10,
        &[
            stat("discount", 0.1, 0.25, 0.74963),
            stat("multicast", 1.0, 3.0, 10.0035),
            stat("preserve_chance", 0.1, 0.25, 0.50025),
        ],
        &[rank(3, "preserve"), rank(5, "multicast")],
    ),
    ability(
        "golem_guard",
        10,
        &[
            stat("damage_reduction_per_golem", 0.05, 0.15, 0.24975),
            stat("radius", 5.0, 10.0, 50.005),
            stat("max_damage_reduction", 0.15, 0.25, 0.74963),
        ],
        &[rank(1, "protection")],
    ),
];

const WHOOPEE_CUSHION_ABILITIES: &[AbilityDef] = &[ability(
    "push",
    10,
    &[
        stat("chance", 0.1, 0.35, 1.00048),
        stat("distance", 1.0, 3.0, 4.995),
        stat("retaliation_chance", 0.1, 0.25, 0.50025),
        stat("paralysis_radius", 1.0, 3.0, 4.995),
        stat("paralysis_duration", 1.0, 3.0, 4.995),
        stat("cloud_spawn_chance", 0.1, 0.25, 0.50025),
        stat("cooldown", 7.5, 10.0, 1.2955),
    ],
    &[rank(1, "retaliation"), rank(3, "toxic_cloud"), rank(5, "paralysis")],
)];

const CHARM_OF_SHRINKING_ABILITIES: &[AbilityDef] = &[ability(
    "size",
    10,
    &[
        stat("min_scale", 1.0, 0.75, 0.25125),
        stat("change_per_second", 0.025, 0.05, 0.25003),
        stat("fall_reduction_per_size", 0.15, 0.35, 1.00048),
        stat("target_loss_chance_per_size", 0.015, 0.25, 0.99988),
        stat("target_loss_radius", 3.0, 5.0, 14.9925),
        stat("evasion_per_size", 0.1, 0.25, 0.50025),
    ],
    &[rank(1, "fall_resistance"), rank(3, "target_escape"), rank(5, "evasion")],
)];

const CHARM_OF_SINKING_ABILITIES: &[AbilityDef] = &[ability(
    "sinking",
    10,
    &[
        stat("air_restore_speed", 1.0, 3.0, 10.0035),
        stat("resistance_per_block", 0.01, 0.025, 0.05003),
        stat("immortality_delay", 10.0, 15.0, 7.4925),
    ],
    &[rank(1, "fluid_collision"), rank(3, "resistance"), rank(5, "immortality")],
)];

const CROSS_NECKLACE_ABILITIES: &[AbilityDef] = &[ability(
    "protection",
    10,
    &[
        stat("invulnerability", 0.05, 0.1, 0.99985),
        stat("fire_duration", 3.0, 5.0, 30.0075),
        stat("undead_damage", 0.1, 0.25, 2.49963),
        stat("survival_chance", 0.05, 0.1, 0.25015),
    ],
    &[rank(1, "holy_fire"), rank(3, "smite"), rank(5, "salvation")],
)];

const FLAME_PENDANT_ABILITIES: &[AbilityDef] = &[ability(
    "fire",
    10,
    &[
        stat("chance", 0.1, 0.2, 0.5003),
        stat("fire_duration", 1.0, 5.0, 30.0075),
        stat("burning_damage_bonus", 0.15, 0.35, 1.00048),
        stat("healing", 0.5, 2.5, 12.50125),
    ],
    &[rank(1, "burning_damage"), rank(3, "resistance"), rank(5, "healing")],
)];

const LUCKY_SCARF_ABILITIES: &[AbilityDef] = &[ability(
    "fortune",
    10,
    &[
        stat("chance", 0.05, 0.15, 0.75008),
        stat("max_casts", 1.0, 5.0, 49.9925),
        stat("pity_per_fail", 0.01, 0.05, 0.14993),
        stat("chain_max_casts_per_proc", 1.0, 3.0, 10.0035),
        stat("vein_efficiency_per_block", 0.01, 0.05, 0.10005),
        stat("chain_max_bonus_casts", 1.0, 5.0, 25.0025),
    ],
    &[rank(1, "pity"), rank(3, "chain"), rank(5, "vein")],
)];

const PANIC_NECKLACE_ABILITIES: &[AbilityDef] = &[ability(
    "panic",
    10,
    &[
        stat("movement", 0.01, 0.025, 0.09999),
        stat("radius", 4.0, 8.0, 31.996),
        stat("max_movement", 0.15, 0.25, 0.99988),
        stat("heal", 3.0, 5.0, 10.005),
        stat("resistance", 0.1, 0.25, 0.74963),
        stat("attack_speed", 0.02, 0.05, 0.19998),
    ],
    &[rank(1, "resistance"), rank(3, "healing"), rank(5, "frenzy")],
)];

const SCARF_OF_INVISIBILITY_ABILITIES: &[AbilityDef] = &[ability(
    "invisibility",
    10,
    &[
        stat("delay", 10.0, 15.0, 7.4925),
        stat("cooldown", 25.0, 30.0, 5.955),
        stat("damage", 0.25, 0.5, 2.50025),
        stat("stun", 1.0, 3.0, 4.995),
        stat("regeneration", 0.1, 0.25, 0.99988),
    ],
    &[rank(1, "strike"), rank(3, "stun"), rank(5, "regeneration")],
)];

const SHOCK_PENDANT_ABILITIES: &[AbilityDef] = &[ability(
    "shock",
    10,
    &[
        stat("chance", 0.1, 0.2, 0.5003),
        stat("distance", 3.0, 5.0, 10.005),
        stat("bounces", 1.0, 3.0, 10.0035),
        stat("damage", 1.0, 5.0, 19.9975),
        stat("damage_modifier", 0.15, 0.35, 1.00048),
        stat("tremor_chance", 0.05, 0.1, 0.25015),
        stat("tremor_duration", 1.0, 3.0, 4.995),
    ],
    &[rank(1, "resistance"), rank(3, "conductor"), rank(5, "tremor")],
)];

const THORN_PENDANT_ABILITIES: &[AbilityDef] = &[ability(
    "poison",
    10,
    &[
        stat("reflect_damage", 0.1, 0.35, 1.00048),
        stat("poison_duration", 1.0, 5.0, 30.0075),
        stat("poison_level", 1.0, 1.0, 5.0005),
        stat("poisoned_damage_bonus", 0.1, 0.35, 1.00048),
    ],
    &[rank(1, "poison"), rank(3, "damage"), rank(5, "resistance")],
)];

/// All 48 reliquified artifacts, matching `mimic_loot` and `mimificable`.
pub const RELICS: &[RelicDef] = &[
    // Held (3)
    RelicDef { id: "umbrella", item_id: "artifacts:umbrella", category: RelicCategory::Held, abilities: UMBRELLA_ABILITIES },
    RelicDef { id: "everlasting_beef", item_id: "artifacts:everlasting_beef", category: RelicCategory::Held, abilities: EVERLASTING_BEEF_ABILITIES },
    RelicDef { id: "eternal_steak", item_id: "artifacts:eternal_steak", category: RelicCategory::Held, abilities: ETERNAL_STEAK_ABILITIES },
    // Bracelet (2)
    RelicDef { id: "onion_ring", item_id: "artifacts:onion_ring", category: RelicCategory::Bracelet, abilities: ONION_RING_ABILITIES },
    RelicDef { id: "withered_bracelet", item_id: "artifacts:withered_bracelet", category: RelicCategory::Bracelet, abilities: WITHERED_BRACELET_ABILITIES },
    // Charm (8)
    RelicDef { id: "antidote_vessel", item_id: "artifacts:antidote_vessel", category: RelicCategory::Charm, abilities: ANTIDOTE_VESSEL_ABILITIES },
    RelicDef { id: "chorus_totem", item_id: "artifacts:chorus_totem", category: RelicCategory::Charm, abilities: CHORUS_TOTEM_ABILITIES },
    RelicDef { id: "cloud_in_a_bottle", item_id: "artifacts:cloud_in_a_bottle", category: RelicCategory::Charm, abilities: CLOUD_IN_BOTTLE_ABILITIES },
    RelicDef { id: "crystal_heart", item_id: "artifacts:crystal_heart", category: RelicCategory::Charm, abilities: CRYSTAL_HEART_ABILITIES },
    RelicDef { id: "helium_flamingo", item_id: "artifacts:helium_flamingo", category: RelicCategory::Charm, abilities: HELIUM_FLAMINGO_ABILITIES },
    RelicDef { id: "obsidian_skull", item_id: "artifacts:obsidian_skull", category: RelicCategory::Charm, abilities: OBSIDIAN_SKULL_ABILITIES },
    RelicDef { id: "universal_attractor", item_id: "artifacts:universal_attractor", category: RelicCategory::Charm, abilities: UNIVERSAL_ATTRACTOR_ABILITIES },
    RelicDef { id: "warp_drive", item_id: "artifacts:warp_drive", category: RelicCategory::Charm, abilities: WARP_DRIVE_ABILITIES },
    // Feet (9)
    RelicDef { id: "aqua_dashers", item_id: "artifacts:aqua_dashers", category: RelicCategory::Feet, abilities: AQUA_DASHERS_ABILITIES },
    RelicDef { id: "bunny_hoppers", item_id: "artifacts:bunny_hoppers", category: RelicCategory::Feet, abilities: BUNNY_HOPPERS_ABILITIES },
    RelicDef { id: "flippers", item_id: "artifacts:flippers", category: RelicCategory::Feet, abilities: FLIPPERS_ABILITIES },
    RelicDef { id: "kitty_slippers", item_id: "artifacts:kitty_slippers", category: RelicCategory::Feet, abilities: KITTY_SLIPPERS_ABILITIES },
    RelicDef { id: "rooted_boots", item_id: "artifacts:rooted_boots", category: RelicCategory::Feet, abilities: ROOTED_BOOTS_ABILITIES },
    RelicDef { id: "running_shoes", item_id: "artifacts:running_shoes", category: RelicCategory::Feet, abilities: RUNNING_SHOES_ABILITIES },
    RelicDef { id: "snowshoes", item_id: "artifacts:snowshoes", category: RelicCategory::Feet, abilities: SNOWSHOES_ABILITIES },
    RelicDef { id: "steadfast_spikes", item_id: "artifacts:steadfast_spikes", category: RelicCategory::Feet, abilities: STEADFAST_SPIKES_ABILITIES },
    RelicDef { id: "strider_shoes", item_id: "artifacts:strider_shoes", category: RelicCategory::Feet, abilities: STRIDER_SHOES_ABILITIES },
    // Hands (8)
    RelicDef { id: "digging_claws", item_id: "artifacts:digging_claws", category: RelicCategory::Hands, abilities: DIGGING_CLAWS_ABILITIES },
    RelicDef { id: "feral_claws", item_id: "artifacts:feral_claws", category: RelicCategory::Hands, abilities: FERAL_CLAWS_ABILITIES },
    RelicDef { id: "fire_gauntlet", item_id: "artifacts:fire_gauntlet", category: RelicCategory::Hands, abilities: FIRE_GAUNTLET_ABILITIES },
    RelicDef { id: "golden_hook", item_id: "artifacts:golden_hook", category: RelicCategory::Hands, abilities: GOLDEN_HOOK_ABILITIES },
    RelicDef { id: "pickaxe_heater", item_id: "artifacts:pickaxe_heater", category: RelicCategory::Hands, abilities: PICKAXE_HEATER_ABILITIES },
    RelicDef { id: "pocket_piston", item_id: "artifacts:pocket_piston", category: RelicCategory::Hands, abilities: POCKET_PISTON_ABILITIES },
    RelicDef { id: "power_glove", item_id: "artifacts:power_glove", category: RelicCategory::Hands, abilities: POWER_GLOVE_ABILITIES },
    RelicDef { id: "vampiric_glove", item_id: "artifacts:vampiric_glove", category: RelicCategory::Hands, abilities: VAMPIRIC_GLOVE_ABILITIES },
    // Hat (9)
    RelicDef { id: "anglers_hat", item_id: "artifacts:anglers_hat", category: RelicCategory::Hat, abilities: ANGLERS_HAT_ABILITIES },
    RelicDef { id: "cowboy_hat", item_id: "artifacts:cowboy_hat", category: RelicCategory::Hat, abilities: COWBOY_HAT_ABILITIES },
    RelicDef { id: "plastic_drinking_hat", item_id: "artifacts:plastic_drinking_hat", category: RelicCategory::Hat, abilities: DRINKING_HAT_ABILITIES },
    RelicDef { id: "novelty_drinking_hat", item_id: "artifacts:novelty_drinking_hat", category: RelicCategory::Hat, abilities: DRINKING_HAT_ABILITIES },
    RelicDef { id: "night_vision_goggles", item_id: "artifacts:night_vision_goggles", category: RelicCategory::Hat, abilities: NIGHT_VISION_GOGGLES_ABILITIES },
    RelicDef { id: "snorkel", item_id: "artifacts:snorkel", category: RelicCategory::Hat, abilities: SNORKEL_ABILITIES },
    RelicDef { id: "superstitious_hat", item_id: "artifacts:superstitious_hat", category: RelicCategory::Hat, abilities: SUPERSTITIOUS_HAT_ABILITIES },
    RelicDef { id: "villager_hat", item_id: "artifacts:villager_hat", category: RelicCategory::Hat, abilities: VILLAGER_HAT_ABILITIES },
    RelicDef { id: "whoopee_cushion", item_id: "artifacts:whoopee_cushion", category: RelicCategory::Hat, abilities: WHOOPEE_CUSHION_ABILITIES },
    // Necklace (9)
    RelicDef { id: "charm_of_shrinking", item_id: "artifacts:charm_of_shrinking", category: RelicCategory::Necklace, abilities: CHARM_OF_SHRINKING_ABILITIES },
    RelicDef { id: "charm_of_sinking", item_id: "artifacts:charm_of_sinking", category: RelicCategory::Necklace, abilities: CHARM_OF_SINKING_ABILITIES },
    RelicDef { id: "cross_necklace", item_id: "artifacts:cross_necklace", category: RelicCategory::Necklace, abilities: CROSS_NECKLACE_ABILITIES },
    RelicDef { id: "flame_pendant", item_id: "artifacts:flame_pendant", category: RelicCategory::Necklace, abilities: FLAME_PENDANT_ABILITIES },
    RelicDef { id: "lucky_scarf", item_id: "artifacts:lucky_scarf", category: RelicCategory::Necklace, abilities: LUCKY_SCARF_ABILITIES },
    RelicDef { id: "panic_necklace", item_id: "artifacts:panic_necklace", category: RelicCategory::Necklace, abilities: PANIC_NECKLACE_ABILITIES },
    RelicDef { id: "scarf_of_invisibility", item_id: "artifacts:scarf_of_invisibility", category: RelicCategory::Necklace, abilities: SCARF_OF_INVISIBILITY_ABILITIES },
    RelicDef { id: "shock_pendant", item_id: "artifacts:shock_pendant", category: RelicCategory::Necklace, abilities: SHOCK_PENDANT_ABILITIES },
    RelicDef { id: "thorn_pendant", item_id: "artifacts:thorn_pendant", category: RelicCategory::Necklace, abilities: THORN_PENDANT_ABILITIES },
];

/// Look up a relic by bare id (`"crystal_heart"`), normalized `"minecraft:crystal_heart"`,
/// or full item id (`"artifacts:crystal_heart"`).
pub fn find_relic(id: &str) -> Option<&'static RelicDef> {
    let bare = id
        .strip_prefix("artifacts:")
        .or_else(|| id.strip_prefix("reliquified_artifacts:"))
        .or_else(|| id.strip_prefix("minecraft:"))
        .unwrap_or(id);
    RELICS.iter().find(|r| r.id == bare || r.item_id == id)
}

/// Filter relics belonging to a category.
pub fn relics_in_category(cat: RelicCategory) -> impl Iterator<Item = &'static RelicDef> {
    RELICS.iter().filter(move |r| r.category == cat)
}

/// Return true if `item_id` is in the `mimificable` list (all 48 artifacts).
pub fn is_mimificable(item_id: &str) -> bool {
    RELICS.iter().any(|r| r.item_id == item_id)
}

/// Return rank modifiers unlocked at `level` (upstream unlocks ranks at levels 1, 3, 5).
pub fn unlocked_ranks(ability: &AbilityDef, level: u32) -> Vec<&'static str> {
    ability.ranks.iter().filter(|rk| level >= rk.rank).map(|rk| rk.id).collect()
}
