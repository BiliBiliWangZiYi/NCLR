//! Pure-Rust Fusion Crafting engine with all 39 recipes from Draconic Evolution 3.1.4.633.

use super::TechLevel;

/// Minimum injector distance from the Fusion Crafting Core (`DEConfig.fusionInjectorMinDist`).
pub const INJECTOR_MIN_DIST: i32 = 2;

/// Maximum injector distance from the Fusion Crafting Core (`DEConfig.fusionInjectorRange`).
pub const INJECTOR_MAX_DIST: i32 = 16;

/// Definition of a single Fusion Crafting recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FusionRecipe {
    pub id: &'static str,
    pub tech_level: TechLevel,
    pub total_energy: i64,
    pub catalyst: &'static str,
    pub catalyst_count: u32,
    pub result: &'static str,
    pub result_count: u32,
    pub ingredients: &'static [(&'static str, u32)],
}

impl FusionRecipe {
    /// Total number of injector slots required by this recipe.
    pub fn total_ingredients(&self) -> u32 {
        self.ingredients.iter().map(|(_, c)| *c).sum()
    }
}

/// All 39 Fusion Crafting recipes from Draconic Evolution 3.1.4.633.
pub const FUSION_RECIPES: &[FusionRecipe] = &[
    FusionRecipe {
        id: "awakened_draconium_block",
        tech_level: TechLevel::Wyvern,
        total_energy: 50_000_000,
        catalyst: "draconicevolution:draconium_block",
        catalyst_count: 4,
        result: "draconicevolution:awakened_draconium_block",
        result_count: 4,
        ingredients: &[
            ("draconicevolution:draconium_core", 6),
            ("draconicevolution:dragon_heart", 1),
        ],
    },
    FusionRecipe {
        id: "awakened_core",
        tech_level: TechLevel::Wyvern,
        total_energy: 1_000_000,
        catalyst: "#c:nether_stars",
        catalyst_count: 1,
        result: "draconicevolution:awakened_core",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 4),
            ("draconicevolution:wyvern_core", 4),
        ],
    },
    FusionRecipe {
        id: "chaotic_core",
        tech_level: TechLevel::Draconic,
        total_energy: 100_000_000,
        catalyst: "draconicevolution:large_chaos_frag",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_core",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 4),
            ("draconicevolution:awakened_core", 4),
            ("draconicevolution:large_chaos_frag", 4),
        ],
    },
    FusionRecipe {
        id: "awakened_crafting_injector",
        tech_level: TechLevel::Wyvern,
        total_energy: 256_000,
        catalyst: "draconicevolution:wyvern_crafting_injector",
        catalyst_count: 1,
        result: "draconicevolution:awakened_crafting_injector",
        result_count: 1,
        ingredients: &[
            ("#c:gems/diamond", 4),
            ("#c:storage_blocks/draconium_awakened", 1),
            ("draconicevolution:wyvern_core", 2),
        ],
    },
    FusionRecipe {
        id: "chaotic_crafting_injector",
        tech_level: TechLevel::Draconic,
        total_energy: 8_000_000,
        catalyst: "draconicevolution:awakened_crafting_injector",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_crafting_injector",
        result_count: 1,
        ingredients: &[
            ("#c:gems/diamond", 4),
            ("draconicevolution:large_chaos_frag", 4),
            ("minecraft:dragon_egg", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_relay_crystal",
        tech_level: TechLevel::Draconic,
        total_energy: 128_000,
        catalyst: "draconicevolution:wyvern_relay_crystal",
        catalyst_count: 4,
        result: "draconicevolution:draconic_relay_crystal",
        result_count: 4,
        ingredients: &[
            ("#c:gems/diamond", 4),
            ("draconicevolution:wyvern_core", 1),
            ("draconicevolution:wyvern_energy_core", 4),
        ],
    },
    FusionRecipe {
        id: "draconium_chest",
        tech_level: TechLevel::Draconium,
        total_energy: 2_000_000,
        catalyst: "minecraft:chest",
        catalyst_count: 1,
        result: "draconicevolution:draconium_chest",
        result_count: 1,
        ingredients: &[
            ("#c:storage_blocks/draconium", 1),
            ("draconicevolution:draconium_core", 2),
            ("minecraft:crafting_table", 2),
            ("minecraft:furnace", 5),
        ],
    },
    FusionRecipe {
        id: "reactor_core",
        tech_level: TechLevel::Chaotic,
        total_energy: 64_000_000,
        catalyst: "draconicevolution:chaos_shard",
        catalyst_count: 1,
        result: "draconicevolution:reactor_core",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 3),
            ("#c:ingots/draconium_awakened", 4),
            ("draconicevolution:large_chaos_frag", 2),
        ],
    },
    FusionRecipe {
        id: "reactor_injector",
        tech_level: TechLevel::Chaotic,
        total_energy: 16_000_000,
        catalyst: "draconicevolution:wyvern_core",
        catalyst_count: 1,
        result: "draconicevolution:reactor_injector",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 4),
            ("#c:ingots/iron", 2),
            ("draconicevolution:reactor_prt_in_rotor", 4),
        ],
    },
    FusionRecipe {
        id: "reactor_stabilizer",
        tech_level: TechLevel::Chaotic,
        total_energy: 16_000_000,
        catalyst: "draconicevolution:reactor_prt_stab_frame",
        catalyst_count: 1,
        result: "draconicevolution:reactor_stabilizer",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 3),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:large_chaos_frag", 1),
            ("draconicevolution:reactor_prt_focus_ring", 1),
            ("draconicevolution:reactor_prt_rotor_full", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_crafting_injector",
        tech_level: TechLevel::Draconium,
        total_energy: 32_000,
        catalyst: "draconicevolution:basic_crafting_injector",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_crafting_injector",
        result_count: 1,
        ingredients: &[
            ("#c:gems/diamond", 4),
            ("#c:storage_blocks/draconium", 1),
            ("draconicevolution:draconium_core", 2),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "advanced_dislocator",
        tech_level: TechLevel::Wyvern,
        total_energy: 1_000_000,
        catalyst: "draconicevolution:dislocator",
        catalyst_count: 1,
        result: "draconicevolution:advanced_dislocator",
        result_count: 1,
        ingredients: &[
            ("#c:ender_pearls", 3),
            ("#c:ingots/draconium", 4),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_axe",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_axe",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_axe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_bow",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_bow",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_bow",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_capacitor",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_capacitor",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_capacitor",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 4),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 3),
        ],
    },
    FusionRecipe {
        id: "chaotic_chestpiece",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_chestpiece",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_chestpiece",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_hoe",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_hoe",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_hoe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_pickaxe",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_pickaxe",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_pickaxe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_shovel",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_shovel",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_shovel",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "chaotic_staff",
        tech_level: TechLevel::Chaotic,
        total_energy: 1_024_000_000,
        catalyst: "draconicevolution:chaotic_core",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_staff",
        result_count: 1,
        ingredients: &[
            ("draconicevolution:chaotic_energy_core", 1),
            ("draconicevolution:chaotic_pickaxe", 1),
            ("draconicevolution:chaotic_shovel", 1),
            ("draconicevolution:chaotic_sword", 1),
            ("draconicevolution:medium_chaos_frag", 6),
        ],
    },
    FusionRecipe {
        id: "chaotic_staff_alt",
        tech_level: TechLevel::Chaotic,
        total_energy: 1_024_000_000,
        catalyst: "draconicevolution:draconic_staff",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_staff",
        result_count: 1,
        ingredients: &[
            ("draconicevolution:awakened_core", 2),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 3),
            ("draconicevolution:large_chaos_frag", 2),
            ("draconicevolution:medium_chaos_frag", 2),
        ],
    },
    FusionRecipe {
        id: "chaotic_sword",
        tech_level: TechLevel::Chaotic,
        total_energy: 128_000_000,
        catalyst: "draconicevolution:draconic_sword",
        catalyst_count: 1,
        result: "draconicevolution:chaotic_sword",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:chaotic_core", 1),
            ("draconicevolution:chaotic_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_axe",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_axe",
        catalyst_count: 1,
        result: "draconicevolution:draconic_axe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_bow",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_bow",
        catalyst_count: 1,
        result: "draconicevolution:draconic_bow",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_capacitor",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_capacitor",
        catalyst_count: 1,
        result: "draconicevolution:draconic_capacitor",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 4),
            ("draconicevolution:awakened_core", 1),
            ("draconicevolution:draconic_energy_core", 3),
        ],
    },
    FusionRecipe {
        id: "draconic_chestpiece",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_chestpiece",
        catalyst_count: 1,
        result: "draconicevolution:draconic_chestpiece",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_hoe",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_hoe",
        catalyst_count: 1,
        result: "draconicevolution:draconic_hoe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_pickaxe",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_pickaxe",
        catalyst_count: 1,
        result: "draconicevolution:draconic_pickaxe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_shovel",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_shovel",
        catalyst_count: 1,
        result: "draconicevolution:draconic_shovel",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_staff",
        tech_level: TechLevel::Draconic,
        total_energy: 256_000_000,
        catalyst: "draconicevolution:awakened_core",
        catalyst_count: 1,
        result: "draconicevolution:draconic_staff",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 6),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:draconic_pickaxe", 1),
            ("draconicevolution:draconic_shovel", 1),
            ("draconicevolution:draconic_sword", 1),
        ],
    },
    FusionRecipe {
        id: "draconic_sword",
        tech_level: TechLevel::Draconic,
        total_energy: 32_000_000,
        catalyst: "draconicevolution:wyvern_sword",
        catalyst_count: 1,
        result: "draconicevolution:draconic_sword",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium_awakened", 2),
            ("#c:ingots/netherite", 4),
            ("draconicevolution:draconic_energy_core", 1),
            ("draconicevolution:wyvern_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_axe",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:diamond_axe",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_axe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_bow",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:bow",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_bow",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_capacitor",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "draconicevolution:wyvern_core",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_capacitor",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 4),
            ("draconicevolution:wyvern_energy_core", 4),
        ],
    },
    FusionRecipe {
        id: "wyvern_chestpiece",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:diamond_chestplate",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_chestpiece",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_hoe",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:diamond_hoe",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_hoe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_pickaxe",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:diamond_pickaxe",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_pickaxe",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_shovel",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:diamond_shovel",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_shovel",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
    FusionRecipe {
        id: "wyvern_sword",
        tech_level: TechLevel::Wyvern,
        total_energy: 8_000_000,
        catalyst: "minecraft:diamond_sword",
        catalyst_count: 1,
        result: "draconicevolution:wyvern_sword",
        result_count: 1,
        ingredients: &[
            ("#c:ingots/draconium", 2),
            ("draconicevolution:basic_relay_crystal", 2),
            ("draconicevolution:draconium_core", 1),
            ("draconicevolution:wyvern_energy_core", 1),
        ],
    },
];

/// Looks up a fusion recipe by bare id (e.g. `"awakened_core"`) or qualified id.
/// Also strips Brigadier's default `minecraft:` namespace prefix from `<recipe:id>`.
pub fn find_recipe(id: &str) -> Option<&'static FusionRecipe> {
    let bare = id
        .strip_prefix("draconicevolution:")
        .or_else(|| id.strip_prefix("minecraft:"))
        .unwrap_or(id);
    FUSION_RECIPES.iter().find(|r| r.id == bare)
}

/// Validates that an injector offset is within DE's allowed range (`2..=16` on any axis).
pub fn valid_injector_offset(core: [i32; 3], injector: [i32; 3]) -> bool {
    let dx = (core[0] - injector[0]).abs();
    let dy = (core[1] - injector[1]).abs();
    let dz = (core[2] - injector[2]).abs();
    let max_d = dx.max(dy).max(dz);
    let non_zero_axes = (dx > 0) as u8 + (dy > 0) as u8 + (dz > 0) as u8;
    non_zero_axes == 1 && max_d >= INJECTOR_MIN_DIST && max_d <= INJECTOR_MAX_DIST
}

/// Phase of a Fusion Crafting Core state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FusionPhase {
    Idle,
    Charging,
    Crafting,
    Complete,
    Aborted,
}

/// State machine driving one Fusion Crafting operation.
#[derive(Debug, Clone)]
pub struct FusionJob {
    pub recipe_id: &'static str,
    pub injector_tier: TechLevel,
    pub phase: FusionPhase,
    pub required_energy: i64,
    pub injected_energy: i64,
    pub charge_ticks: u32,
    pub charge_duration: u32,
    pub craft_ticks: u32,
    pub craft_duration: u32,
}

impl FusionJob {
    /// Starts a fusion job if `lowest_injector_tier >= recipe.tech_level`.
    pub fn start(recipe: &'static FusionRecipe, lowest_injector_tier: TechLevel) -> Option<Self> {
        if lowest_injector_tier < recipe.tech_level {
            return None;
        }
        Some(Self {
            recipe_id: recipe.id,
            injector_tier: lowest_injector_tier,
            phase: FusionPhase::Charging,
            required_energy: recipe.total_energy,
            injected_energy: 0,
            charge_ticks: 0,
            charge_duration: lowest_injector_tier.fusion_charge_ticks(),
            craft_ticks: 0,
            craft_duration: lowest_injector_tier.fusion_craft_ticks(),
        })
    }

    /// Advances the job by one server tick, supplying up to `energy_available` FE/OP.
    pub fn tick(&mut self, energy_available: i64) -> FusionPhase {
        match self.phase {
            FusionPhase::Charging => {
                let needed = self.required_energy.saturating_sub(self.injected_energy);
                let take = energy_available.max(0).min(needed);
                self.injected_energy = self.injected_energy.saturating_add(take);
                self.charge_ticks = (self.charge_ticks + 1).min(self.charge_duration);
                if self.injected_energy >= self.required_energy && self.charge_ticks >= self.charge_duration {
                    self.phase = FusionPhase::Crafting;
                }
            }
            FusionPhase::Crafting => {
                self.craft_ticks = (self.craft_ticks + 1).min(self.craft_duration);
                if self.craft_ticks >= self.craft_duration {
                    self.phase = FusionPhase::Complete;
                }
            }
            FusionPhase::Idle | FusionPhase::Complete | FusionPhase::Aborted => {}
        }
        self.phase
    }

    /// Cancels an active craft.
    pub fn abort(&mut self) {
        if matches!(self.phase, FusionPhase::Charging | FusionPhase::Crafting) {
            self.phase = FusionPhase::Aborted;
        }
    }

    /// Combined completion percentage in `0.0..=1.0`.
    pub fn progress(&self) -> f64 {
        match self.phase {
            FusionPhase::Idle => 0.0,
            FusionPhase::Complete => 1.0,
            FusionPhase::Aborted => 0.0,
            FusionPhase::Charging => {
                let e = (self.injected_energy as f64 / self.required_energy.max(1) as f64).clamp(0.0, 1.0);
                let t = self.charge_ticks as f64 / self.charge_duration.max(1) as f64;
                0.5 * (e.min(t))
            }
            FusionPhase::Crafting => {
                0.5 + 0.5 * (self.craft_ticks as f64 / self.craft_duration.max(1) as f64)
            }
        }
    }
}
