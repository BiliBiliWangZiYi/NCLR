//! Clean-room recipe, fluid, fuel, and unit-map tables for Productive Metalworks.
//!
//! Pure Rust with zero Horizon types so `tests/logic` compiles and tests everything directly.

/// Canonical mod identifier.
pub const MOD_ID: &str = "productivemetalworks";

/// The 16 dye color prefixes used by foundry multiblock blocks.
pub const COLORS: &[&str] = &[
    "black",
    "blue",
    "brown",
    "cyan",
    "gray",
    "green",
    "light_blue",
    "light_gray",
    "lime",
    "magenta",
    "orange",
    "pink",
    "purple",
    "red",
    "white",
    "yellow",
];

/// Metadata for one registered fluid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FluidDef {
    pub path: &'static str,
    pub tint: u32,
    pub light_level: u8,
    pub is_molten: bool,
}

/// All 44 Productive Metalworks fluids.
pub const FLUIDS: &[FluidDef] = &[
    FluidDef { path: "meat", tint: 0xFFFD4E67, light_level: 0, is_molten: false },
    FluidDef { path: "molten_aluminum", tint: 0xFFE3E3E3, light_level: 15, is_molten: true },
    FluidDef { path: "molten_amethyst", tint: 0xFFCFA0F3, light_level: 15, is_molten: true },
    FluidDef { path: "molten_ancient_debris", tint: 0xFF4A2C23, light_level: 15, is_molten: true },
    FluidDef { path: "molten_blaze", tint: 0xFFFCC900, light_level: 15, is_molten: true },
    FluidDef { path: "molten_brass", tint: 0xFFF4BA45, light_level: 15, is_molten: true },
    FluidDef { path: "molten_bronze", tint: 0xFFD98A3D, light_level: 15, is_molten: true },
    FluidDef { path: "molten_carbon", tint: 0xFF0C0001, light_level: 15, is_molten: true },
    FluidDef { path: "molten_constantan", tint: 0xFFDAB38E, light_level: 15, is_molten: true },
    FluidDef { path: "molten_copper", tint: 0xFFC66740, light_level: 15, is_molten: true },
    FluidDef { path: "molten_diamond", tint: 0xFF4BEDE6, light_level: 15, is_molten: true },
    FluidDef { path: "molten_electrum", tint: 0xFFEFE5B2, light_level: 15, is_molten: true },
    FluidDef { path: "molten_emerald", tint: 0xFF17DD62, light_level: 15, is_molten: true },
    FluidDef { path: "molten_ender", tint: 0xFF105E51, light_level: 15, is_molten: true },
    FluidDef { path: "molten_enderium", tint: 0xFF0E6464, light_level: 15, is_molten: true },
    FluidDef { path: "molten_glass", tint: 0xFFD0EAE9, light_level: 15, is_molten: true },
    FluidDef { path: "molten_glowstone", tint: 0xFFFBDA74, light_level: 15, is_molten: true },
    FluidDef { path: "molten_gold", tint: 0xFFE2B928, light_level: 15, is_molten: true },
    FluidDef { path: "molten_heavy_core", tint: 0xFF636776, light_level: 15, is_molten: true },
    FluidDef { path: "molten_invar", tint: 0xFFCFCFCF, light_level: 15, is_molten: true },
    FluidDef { path: "molten_iridium", tint: 0xFFC0C0C0, light_level: 15, is_molten: true },
    FluidDef { path: "molten_iron", tint: 0xFFC49C6D, light_level: 15, is_molten: true },
    FluidDef { path: "molten_lapis", tint: 0xFF1C3890, light_level: 15, is_molten: true },
    FluidDef { path: "molten_lead", tint: 0xFF7C8CC6, light_level: 15, is_molten: true },
    FluidDef { path: "molten_lumium", tint: 0xFFFFDA7E, light_level: 15, is_molten: true },
    FluidDef { path: "molten_magma_cream", tint: 0xFFE97823, light_level: 15, is_molten: true },
    FluidDef { path: "molten_netherite", tint: 0xFF262626, light_level: 15, is_molten: true },
    FluidDef { path: "molten_nickel", tint: 0xFFA9A984, light_level: 15, is_molten: true },
    FluidDef { path: "molten_obsidian", tint: 0xFF100C1C, light_level: 15, is_molten: true },
    FluidDef { path: "molten_osmium", tint: 0xFFC0C9DD, light_level: 15, is_molten: true },
    FluidDef { path: "molten_platinum", tint: 0xFFB5B5FF, light_level: 15, is_molten: true },
    FluidDef { path: "molten_quartz", tint: 0xFFEEE6DE, light_level: 15, is_molten: true },
    FluidDef { path: "molten_redstone", tint: 0xFFA41808, light_level: 15, is_molten: true },
    FluidDef { path: "molten_refined_glowstone", tint: 0xFFB1AA56, light_level: 15, is_molten: true },
    FluidDef { path: "molten_refined_obsidian", tint: 0xFF654C89, light_level: 15, is_molten: true },
    FluidDef { path: "molten_shulker_shell", tint: 0xFF956895, light_level: 15, is_molten: true },
    FluidDef { path: "molten_signalum", tint: 0xFFDB7F15, light_level: 15, is_molten: true },
    FluidDef { path: "molten_silver", tint: 0xFFA4E0E7, light_level: 15, is_molten: true },
    FluidDef { path: "molten_slime", tint: 0xFF568F4E, light_level: 15, is_molten: true },
    FluidDef { path: "molten_steel", tint: 0xFF696969, light_level: 15, is_molten: true },
    FluidDef { path: "molten_tin", tint: 0xFF787878, light_level: 15, is_molten: true },
    FluidDef { path: "molten_uranium", tint: 0xFF7EE778, light_level: 15, is_molten: true },
    FluidDef { path: "molten_wax", tint: 0xFFFFB808, light_level: 15, is_molten: true },
    FluidDef { path: "molten_zinc", tint: 0xFFB5B5B5, light_level: 15, is_molten: true },
];

/// Non-block standalone items (excluding the 44 auto-generated fluid buckets).
pub const SIMPLE_ITEMS: &[&str] = &[
    "fire_brick",
    "book",
    "meat_ingot",
    "meat_nugget",
    "shiny_meat_ingot",
    "ingot_cast",
    "nugget_cast",
    "gear_cast",
    "gem_cast",
    "plate_cast",
    "rod_cast",
];

/// Look up a fluid definition by full id (`productivemetalworks:molten_iron`) or bare path (`molten_iron`).
pub fn find_fluid(id: &str) -> Option<&'static FluidDef> {
    let path = id.strip_prefix("productivemetalworks:").unwrap_or(id);
    FLUIDS.iter().find(|f| f.path == path)
}

/// Fuel properties matching `data_maps/fluid/fuel_map.json` and `data_maps/block/power_coil_map.json`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuelSpec {
    pub temperature: i32,
    pub speed: f32,
    pub consumption: f32,
}

/// Liquid fuel properties by fluid ID.
pub fn liquid_fuel_spec(fluid_id: &str) -> Option<FuelSpec> {
    match fluid_id {
        "minecraft:lava" => Some(FuelSpec {
            temperature: 1500,
            speed: 0.5,
            consumption: 0.2,
        }),
        "allthemodium:soul_lava" => Some(FuelSpec {
            temperature: 3000,
            speed: 1.0,
            consumption: 0.1,
        }),
        _ => None,
    }
}

/// Power coil properties by block ID.
pub fn power_coil_spec(block_id: &str) -> Option<FuelSpec> {
    let path = block_id.strip_prefix("productivemetalworks:").unwrap_or(block_id);
    match path {
        "powered_heating_coil" => Some(FuelSpec {
            temperature: 1500,
            speed: 0.5,
            consumption: 30.0,
        }),
        "high_powered_heating_coil" => Some(FuelSpec {
            temperature: 3000,
            speed: 1.0,
            consumption: 40.0,
        }),
        _ => None,
    }
}

/// One fluid unit definition for human-readable tank display (`unit_map.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitEntry {
    pub unit: &'static str,
    pub amount: i32,
}

/// Return unit breakdown entries (smallest to largest) for a fluid ID.
pub fn fluid_units(fluid_id: &str) -> &'static [UnitEntry] {
    let path = fluid_id.strip_prefix("productivemetalworks:").unwrap_or(fluid_id);
    match path {
        "meat" => &[
            UnitEntry { unit: "nugget", amount: 10 },
            UnitEntry { unit: "hunk", amount: 90 },
            UnitEntry { unit: "block", amount: 720 },
        ],
        "molten_amethyst" | "molten_quartz" | "molten_magma_cream" => &[
            UnitEntry { unit: "gem", amount: 100 },
            UnitEntry { unit: "block", amount: 400 },
        ],
        "molten_ancient_debris" => &[UnitEntry { unit: "scrap", amount: 100 }],
        "molten_blaze" => &[
            UnitEntry { unit: "pile", amount: 100 },
            UnitEntry { unit: "rod", amount: 400 },
        ],
        "molten_carbon" => &[
            UnitEntry { unit: "chunk", amount: 100 },
            UnitEntry { unit: "block", amount: 900 },
        ],
        "molten_diamond" | "molten_emerald" | "molten_lapis" => &[
            UnitEntry { unit: "gem", amount: 100 },
            UnitEntry { unit: "block", amount: 900 },
        ],
        "molten_ender" => &[
            UnitEntry { unit: "pearl", amount: 100 },
            UnitEntry { unit: "block", amount: 900 },
        ],
        "molten_glass" => &[
            UnitEntry { unit: "pane", amount: 375 },
            UnitEntry { unit: "block", amount: 1000 },
        ],
        "molten_glowstone" => &[
            UnitEntry { unit: "pile", amount: 100 },
            UnitEntry { unit: "block", amount: 400 },
        ],
        "molten_obsidian" => &[UnitEntry { unit: "block", amount: 1000 }],
        "molten_redstone" => &[
            UnitEntry { unit: "pile", amount: 100 },
            UnitEntry { unit: "block", amount: 900 },
        ],
        "molten_shulker_shell" => &[UnitEntry { unit: "shell", amount: 100 }],
        "molten_slime" => &[
            UnitEntry { unit: "ball", amount: 100 },
            UnitEntry { unit: "block", amount: 900 },
        ],
        "molten_wax" => &[
            UnitEntry { unit: "pile", amount: 50 },
            UnitEntry { unit: "block", amount: 450 },
        ],
        f if f.starts_with("molten_") => &[
            UnitEntry { unit: "nugget", amount: 10 },
            UnitEntry { unit: "ingot", amount: 90 },
            UnitEntry { unit: "block", amount: 810 },
        ],
        _ => &[],
    }
}

/// One fluid amount in a recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FluidAmount {
    pub fluid: &'static str,
    pub amount: i32,
}

/// Fluid alloying recipe matching `recipe/alloying/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlloyRecipe {
    pub id: &'static str,
    pub inputs: &'static [FluidAmount],
    pub output: FluidAmount,
    pub speed: i32,
}

/// All 14 base alloying recipes.
pub const ALLOY_RECIPES: &[AlloyRecipe] = &[
    AlloyRecipe {
        id: "molten_brass",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 3 },
            FluidAmount { fluid: "productivemetalworks:molten_zinc", amount: 1 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_brass", amount: 4 },
        speed: 10,
    },
    AlloyRecipe {
        id: "molten_bronze",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 3 },
            FluidAmount { fluid: "productivemetalworks:molten_tin", amount: 1 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_bronze", amount: 4 },
        speed: 10,
    },
    AlloyRecipe {
        id: "molten_constantan",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 1 },
            FluidAmount { fluid: "productivemetalworks:molten_nickel", amount: 1 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_constantan", amount: 2 },
        speed: 10,
    },
    AlloyRecipe {
        id: "molten_electrum",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_silver", amount: 1 },
            FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 1 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_electrum", amount: 2 },
        speed: 10,
    },
    AlloyRecipe {
        id: "molten_enderium",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_lead", amount: 27 },
            FluidAmount { fluid: "productivemetalworks:molten_platinum", amount: 9 },
            FluidAmount { fluid: "productivemetalworks:molten_ender", amount: 20 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_enderium", amount: 36 },
        speed: 1,
    },
    AlloyRecipe {
        id: "molten_invar",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 2 },
            FluidAmount { fluid: "productivemetalworks:molten_nickel", amount: 1 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_invar", amount: 3 },
        speed: 10,
    },
    AlloyRecipe {
        id: "molten_lumium",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_glowstone", amount: 40 },
            FluidAmount { fluid: "productivemetalworks:molten_silver", amount: 9 },
            FluidAmount { fluid: "productivemetalworks:molten_tin", amount: 27 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_lumium", amount: 36 },
        speed: 1,
    },
    AlloyRecipe {
        id: "molten_magma_cream",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_blaze", amount: 1 },
            FluidAmount { fluid: "productivemetalworks:molten_slime", amount: 1 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_magma_cream", amount: 1 },
        speed: 20,
    },
    AlloyRecipe {
        id: "molten_netherite",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_ancient_debris", amount: 40 },
            FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 36 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_netherite", amount: 9 },
        speed: 5,
    },
    AlloyRecipe {
        id: "molten_obsidian",
        inputs: &[
            FluidAmount { fluid: "minecraft:water", amount: 1 },
            FluidAmount { fluid: "minecraft:lava", amount: 2 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_obsidian", amount: 2 },
        speed: 50,
    },
    AlloyRecipe {
        id: "molten_refined_glowstone",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_osmium", amount: 9 },
            FluidAmount { fluid: "productivemetalworks:molten_glowstone", amount: 5 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_refined_glowstone", amount: 9 },
        speed: 10,
    },
    AlloyRecipe {
        id: "molten_refined_obsidian",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_osmium", amount: 90 },
            FluidAmount { fluid: "productivemetalworks:molten_obsidian", amount: 25 },
            FluidAmount { fluid: "productivemetalworks:molten_diamond", amount: 10 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_refined_obsidian", amount: 90 },
        speed: 1,
    },
    AlloyRecipe {
        id: "molten_signalum",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_redstone", amount: 40 },
            FluidAmount { fluid: "productivemetalworks:molten_silver", amount: 9 },
            FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 27 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_signalum", amount: 36 },
        speed: 1,
    },
    AlloyRecipe {
        id: "molten_steel",
        inputs: &[
            FluidAmount { fluid: "productivemetalworks:molten_carbon", amount: 10 },
            FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 9 },
        ],
        output: FluidAmount { fluid: "productivemetalworks:molten_steel", amount: 9 },
        speed: 4,
    },
];

/// Item melting recipe (`productivemetalworks:item_melting`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeltingRecipe {
    pub item: &'static str,
    pub min_temp: i32,
    pub max_temp: i32,
    pub results: &'static [FluidAmount],
}

/// Core vanilla and Productive Metalworks item melting recipes.
pub const MELTING_RECIPES: &[MeltingRecipe] = &[
    // Metals (ingots, nuggets, raw, ores, blocks)
    MeltingRecipe { item: "minecraft:iron_ingot", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 90 }] },
    MeltingRecipe { item: "minecraft:iron_nugget", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 10 }] },
    MeltingRecipe { item: "minecraft:raw_iron", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 120 }] },
    MeltingRecipe { item: "minecraft:iron_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 180 }] },
    MeltingRecipe { item: "minecraft:deepslate_iron_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 180 }] },
    MeltingRecipe { item: "minecraft:iron_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 810 }] },
    MeltingRecipe { item: "minecraft:raw_iron_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 1080 }] },
    MeltingRecipe { item: "minecraft:iron_bars", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 30 }] },
    MeltingRecipe { item: "minecraft:iron_door", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 180 }] },
    MeltingRecipe { item: "minecraft:compass", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_iron", amount: 360 }, FluidAmount { fluid: "productivemetalworks:molten_redstone", amount: 100 }] },

    MeltingRecipe { item: "minecraft:gold_ingot", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 90 }] },
    MeltingRecipe { item: "minecraft:gold_nugget", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 10 }] },
    MeltingRecipe { item: "minecraft:raw_gold", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 120 }] },
    MeltingRecipe { item: "minecraft:gold_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 180 }] },
    MeltingRecipe { item: "minecraft:deepslate_gold_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 180 }] },
    MeltingRecipe { item: "minecraft:nether_gold_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 90 }] },
    MeltingRecipe { item: "minecraft:gold_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 810 }] },
    MeltingRecipe { item: "minecraft:raw_gold_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 1080 }] },
    MeltingRecipe { item: "minecraft:golden_horse_armor", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 540 }] },
    MeltingRecipe { item: "minecraft:clock", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_gold", amount: 360 }, FluidAmount { fluid: "productivemetalworks:molten_redstone", amount: 100 }] },

    MeltingRecipe { item: "minecraft:copper_ingot", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 90 }] },
    MeltingRecipe { item: "minecraft:raw_copper", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 120 }] },
    MeltingRecipe { item: "minecraft:copper_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 180 }] },
    MeltingRecipe { item: "minecraft:deepslate_copper_ore", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 180 }] },
    MeltingRecipe { item: "minecraft:copper_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 810 }] },
    MeltingRecipe { item: "minecraft:exposed_copper", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 810 }] },
    MeltingRecipe { item: "minecraft:cut_copper", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 200 }] },
    MeltingRecipe { item: "minecraft:cut_copper_slab", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 100 }] },
    MeltingRecipe { item: "minecraft:chiseled_copper", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 200 }] },
    MeltingRecipe { item: "minecraft:copper_door", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 180 }] },
    MeltingRecipe { item: "minecraft:copper_trapdoor", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 270 }] },
    MeltingRecipe { item: "minecraft:copper_grate", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 200 }] },
    MeltingRecipe { item: "minecraft:copper_bulb", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_copper", amount: 600 }, FluidAmount { fluid: "productivemetalworks:molten_redstone", amount: 20 }, FluidAmount { fluid: "productivemetalworks:molten_blaze", amount: 100 }] },

    MeltingRecipe { item: "minecraft:netherite_ingot", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_netherite", amount: 90 }] },
    MeltingRecipe { item: "minecraft:netherite_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_netherite", amount: 810 }] },
    MeltingRecipe { item: "minecraft:netherite_scrap", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_ancient_debris", amount: 100 }] },
    MeltingRecipe { item: "minecraft:ancient_debris", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_ancient_debris", amount: 200 }] },

    // Gems, dusts, blocks & misc
    MeltingRecipe { item: "minecraft:diamond_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_diamond", amount: 100 }] },
    MeltingRecipe { item: "minecraft:diamond_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_diamond", amount: 900 }] },
    MeltingRecipe { item: "minecraft:diamond_horse_armor", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_diamond", amount: 600 }] },
    MeltingRecipe { item: "minecraft:emerald_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_emerald", amount: 100 }] },
    MeltingRecipe { item: "minecraft:emerald_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_emerald", amount: 900 }] },
    MeltingRecipe { item: "minecraft:lapis_lazuli", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_lapis", amount: 100 }] },
    MeltingRecipe { item: "minecraft:lapis_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_lapis", amount: 900 }] },
    MeltingRecipe { item: "minecraft:quartz", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_quartz", amount: 100 }] },
    MeltingRecipe { item: "minecraft:quartz_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_quartz", amount: 400 }] },
    MeltingRecipe { item: "minecraft:amethyst_shard", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_amethyst", amount: 100 }] },
    MeltingRecipe { item: "minecraft:amethyst_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_amethyst", amount: 400 }] },
    MeltingRecipe { item: "minecraft:redstone", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_redstone", amount: 100 }] },
    MeltingRecipe { item: "minecraft:redstone_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_redstone", amount: 900 }] },
    MeltingRecipe { item: "minecraft:glowstone_dust", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_glowstone", amount: 100 }] },
    MeltingRecipe { item: "minecraft:glowstone", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_glowstone", amount: 400 }] },
    MeltingRecipe { item: "minecraft:coal", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_carbon", amount: 100 }] },
    MeltingRecipe { item: "minecraft:charcoal", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_carbon", amount: 100 }] },
    MeltingRecipe { item: "minecraft:coal_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_carbon", amount: 900 }] },
    MeltingRecipe { item: "minecraft:sand", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_glass", amount: 1000 }] },
    MeltingRecipe { item: "minecraft:red_sand", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_glass", amount: 1000 }] },
    MeltingRecipe { item: "minecraft:glass", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_glass", amount: 1000 }] },
    MeltingRecipe { item: "minecraft:glass_pane", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_glass", amount: 375 }] },
    MeltingRecipe { item: "minecraft:obsidian", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_obsidian", amount: 1000 }] },
    MeltingRecipe { item: "minecraft:ender_pearl", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_ender", amount: 100 }] },
    MeltingRecipe { item: "minecraft:ender_eye", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_ender", amount: 100 }] },
    MeltingRecipe { item: "minecraft:blaze_powder", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_blaze", amount: 100 }] },
    MeltingRecipe { item: "minecraft:blaze_rod", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_blaze", amount: 400 }] },
    MeltingRecipe { item: "minecraft:slime_ball", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_slime", amount: 100 }] },
    MeltingRecipe { item: "minecraft:slime_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_slime", amount: 900 }] },
    MeltingRecipe { item: "minecraft:magma_cream", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_magma_cream", amount: 100 }] },
    MeltingRecipe { item: "minecraft:magma_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_magma_cream", amount: 400 }] },
    MeltingRecipe { item: "minecraft:shulker_shell", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_shulker_shell", amount: 100 }] },
    MeltingRecipe { item: "minecraft:honeycomb", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_wax", amount: 50 }] },
    MeltingRecipe { item: "minecraft:honeycomb_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:molten_wax", amount: 450 }] },
    MeltingRecipe { item: "minecraft:heavy_core", min_temp: 3000, max_temp: 30000, results: &[FluidAmount { fluid: "productivemetalworks:molten_heavy_core", amount: 810 }] },

    // Self items
    MeltingRecipe { item: "productivemetalworks:meat_ingot", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:meat", amount: 90 }] },
    MeltingRecipe { item: "productivemetalworks:meat_nugget", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:meat", amount: 10 }] },
    MeltingRecipe { item: "productivemetalworks:meat_block", min_temp: 1000, max_temp: 0, results: &[FluidAmount { fluid: "productivemetalworks:meat", amount: 720 }] },
];

/// Find a melting recipe for `item_id` compatible with `fuel_temp`.
pub fn find_melting_recipe(item_id: &str, fuel_temp: i32) -> Option<&'static MeltingRecipe> {
    MELTING_RECIPES.iter().find(|r| {
        r.item == item_id
            && fuel_temp >= r.min_temp
            && (r.max_temp == 0 || fuel_temp <= r.max_temp)
    })
}

/// Item or block casting recipe (`item_casting` / `block_casting`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastingRecipe {
    pub is_basin: bool,
    pub cast: Option<&'static str>,
    pub consume_cast: bool,
    pub fluid: &'static str,
    pub fluid_amount: i32,
    pub result: &'static str,
}

/// Core casting table (`is_basin: false`) and casting basin (`is_basin: true`) recipes.
pub const CASTING_RECIPES: &[CastingRecipe] = &[
    // Creating reusable casts on the Casting Table
    CastingRecipe { is_basin: false, cast: Some("minecraft:iron_ingot"), consume_cast: true, fluid: "productivemetalworks:molten_gold", fluid_amount: 180, result: "productivemetalworks:ingot_cast" },
    CastingRecipe { is_basin: false, cast: Some("minecraft:iron_nugget"), consume_cast: true, fluid: "productivemetalworks:molten_gold", fluid_amount: 180, result: "productivemetalworks:nugget_cast" },
    CastingRecipe { is_basin: false, cast: Some("minecraft:diamond_block"), consume_cast: true, fluid: "productivemetalworks:molten_gold", fluid_amount: 180, result: "productivemetalworks:gem_cast" },
    CastingRecipe { is_basin: false, cast: Some("minecraft:stick"), consume_cast: true, fluid: "productivemetalworks:molten_gold", fluid_amount: 180, result: "productivemetalworks:rod_cast" },

    // Casting Table: ingots
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:ingot_cast"), consume_cast: false, fluid: "productivemetalworks:molten_iron", fluid_amount: 90, result: "minecraft:iron_ingot" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:ingot_cast"), consume_cast: false, fluid: "productivemetalworks:molten_gold", fluid_amount: 90, result: "minecraft:gold_ingot" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:ingot_cast"), consume_cast: false, fluid: "productivemetalworks:molten_copper", fluid_amount: 90, result: "minecraft:copper_ingot" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:ingot_cast"), consume_cast: false, fluid: "productivemetalworks:molten_netherite", fluid_amount: 90, result: "minecraft:netherite_ingot" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:ingot_cast"), consume_cast: false, fluid: "productivemetalworks:meat", fluid_amount: 90, result: "productivemetalworks:meat_ingot" },

    // Casting Table: nuggets
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:nugget_cast"), consume_cast: false, fluid: "productivemetalworks:molten_iron", fluid_amount: 10, result: "minecraft:iron_nugget" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:nugget_cast"), consume_cast: false, fluid: "productivemetalworks:molten_gold", fluid_amount: 10, result: "minecraft:gold_nugget" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:nugget_cast"), consume_cast: false, fluid: "productivemetalworks:meat", fluid_amount: 10, result: "productivemetalworks:meat_nugget" },

    // Casting Table: gems & misc
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:gem_cast"), consume_cast: false, fluid: "productivemetalworks:molten_diamond", fluid_amount: 100, result: "minecraft:diamond_block" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:gem_cast"), consume_cast: false, fluid: "productivemetalworks:molten_emerald", fluid_amount: 100, result: "minecraft:emerald_block" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:gem_cast"), consume_cast: false, fluid: "productivemetalworks:molten_lapis", fluid_amount: 100, result: "minecraft:lapis_lazuli" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:gem_cast"), consume_cast: false, fluid: "productivemetalworks:molten_quartz", fluid_amount: 100, result: "minecraft:quartz" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:gem_cast"), consume_cast: false, fluid: "productivemetalworks:molten_amethyst", fluid_amount: 100, result: "minecraft:amethyst_shard" },
    CastingRecipe { is_basin: false, cast: Some("productivemetalworks:rod_cast"), consume_cast: false, fluid: "productivemetalworks:molten_blaze", fluid_amount: 400, result: "minecraft:blaze_rod" },
    CastingRecipe { is_basin: false, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_ender", fluid_amount: 100, result: "minecraft:ender_pearl" },
    CastingRecipe { is_basin: false, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_slime", fluid_amount: 100, result: "minecraft:slime_ball" },
    CastingRecipe { is_basin: false, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_magma_cream", fluid_amount: 100, result: "minecraft:magma_cream" },
    CastingRecipe { is_basin: false, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_redstone", fluid_amount: 100, result: "minecraft:redstone" },
    CastingRecipe { is_basin: false, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_glowstone", fluid_amount: 100, result: "minecraft:glowstone_dust" },
    CastingRecipe { is_basin: false, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_wax", fluid_amount: 50, result: "minecraft:honeycomb" },

    // Casting Basin: blocks
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_iron", fluid_amount: 810, result: "minecraft:iron_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_gold", fluid_amount: 810, result: "minecraft:gold_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_copper", fluid_amount: 810, result: "minecraft:copper_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_netherite", fluid_amount: 810, result: "minecraft:netherite_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_diamond", fluid_amount: 900, result: "minecraft:diamond_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_emerald", fluid_amount: 900, result: "minecraft:emerald_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_lapis", fluid_amount: 900, result: "minecraft:lapis_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_quartz", fluid_amount: 400, result: "minecraft:quartz_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_amethyst", fluid_amount: 400, result: "minecraft:amethyst_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_redstone", fluid_amount: 900, result: "minecraft:redstone_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_glowstone", fluid_amount: 400, result: "minecraft:glowstone" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_carbon", fluid_amount: 900, result: "minecraft:coal_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_glass", fluid_amount: 1000, result: "minecraft:glass" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_obsidian", fluid_amount: 1000, result: "minecraft:obsidian" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_slime", fluid_amount: 900, result: "minecraft:slime_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_magma_cream", fluid_amount: 400, result: "minecraft:magma_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_wax", fluid_amount: 450, result: "minecraft:honeycomb_block" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:molten_heavy_core", fluid_amount: 810, result: "minecraft:heavy_core" },
    CastingRecipe { is_basin: true, cast: None, consume_cast: false, fluid: "productivemetalworks:meat", fluid_amount: 720, result: "productivemetalworks:meat_block" },
    // Casting Basin: high powered heating coil (cast upgrade)
    CastingRecipe { is_basin: true, cast: Some("productivemetalworks:powered_heating_coil"), consume_cast: true, fluid: "allthemodium:soul_lava", fluid_amount: 1000, result: "productivemetalworks:high_powered_heating_coil" },
];

/// Match a casting recipe for table/basin, optional cast item, and fluid ID.
///
/// Also supports pouring 1000 mB of any fluid into an empty `minecraft:bucket`.
pub fn find_casting_recipe(
    is_basin: bool,
    cast_item: Option<&str>,
    fluid_id: &str,
) -> Option<CastingOutcome> {
    if cast_item == Some("minecraft:bucket") {
        if let Some(f) = find_fluid(fluid_id) {
            return Some(CastingOutcome {
                fluid_amount: 1000,
                consume_cast: true,
                result: format!("{MOD_ID}:{}_bucket", f.path),
            });
        }
        if fluid_id == "minecraft:lava" {
            return Some(CastingOutcome {
                fluid_amount: 1000,
                consume_cast: true,
                result: "minecraft:lava_bucket".to_string(),
            });
        }
        if fluid_id == "minecraft:water" {
            return Some(CastingOutcome {
                fluid_amount: 1000,
                consume_cast: true,
                result: "minecraft:water_bucket".to_string(),
            });
        }
    }
    CASTING_RECIPES
        .iter()
        .find(|r| r.is_basin == is_basin && r.cast == cast_item && r.fluid == fluid_id)
        .map(|r| CastingOutcome {
            fluid_amount: r.fluid_amount,
            consume_cast: r.consume_cast,
            result: r.result.to_string(),
        })
}

/// Resolved casting recipe result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastingOutcome {
    pub fluid_amount: i32,
    pub consume_cast: bool,
    pub result: String,
}

/// Entity melting result (`data_maps/entity_type/entity_melting.json`).
pub fn entity_melting_fluid(entity_id: &str) -> Option<FluidAmount> {
    match entity_id {
        "minecraft:player" => Some(FluidAmount {
            fluid: "productivemetalworks:meat",
            amount: 10,
        }),
        _ => None,
    }
}

/// Resolve a bucket item ID to its fluid ID (and 1000 mB), if known.
pub fn bucket_to_fluid(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:lava_bucket" => return Some("minecraft:lava"),
        "minecraft:water_bucket" => return Some("minecraft:water"),
        _ => {}
    }
    let rest = item_id
        .strip_prefix("productivemetalworks:")?
        .strip_suffix("_bucket")?;
    FLUIDS.iter().find(|f| f.path == rest).map(|f| match f.path {
        "meat" => "productivemetalworks:meat",
        "molten_aluminum" => "productivemetalworks:molten_aluminum",
        "molten_amethyst" => "productivemetalworks:molten_amethyst",
        "molten_ancient_debris" => "productivemetalworks:molten_ancient_debris",
        "molten_blaze" => "productivemetalworks:molten_blaze",
        "molten_brass" => "productivemetalworks:molten_brass",
        "molten_bronze" => "productivemetalworks:molten_bronze",
        "molten_carbon" => "productivemetalworks:molten_carbon",
        "molten_constantan" => "productivemetalworks:molten_constantan",
        "molten_copper" => "productivemetalworks:molten_copper",
        "molten_diamond" => "productivemetalworks:molten_diamond",
        "molten_electrum" => "productivemetalworks:molten_electrum",
        "molten_emerald" => "productivemetalworks:molten_emerald",
        "molten_ender" => "productivemetalworks:molten_ender",
        "molten_enderium" => "productivemetalworks:molten_enderium",
        "molten_glass" => "productivemetalworks:molten_glass",
        "molten_glowstone" => "productivemetalworks:molten_glowstone",
        "molten_gold" => "productivemetalworks:molten_gold",
        "molten_heavy_core" => "productivemetalworks:molten_heavy_core",
        "molten_invar" => "productivemetalworks:molten_invar",
        "molten_iridium" => "productivemetalworks:molten_iridium",
        "molten_iron" => "productivemetalworks:molten_iron",
        "molten_lapis" => "productivemetalworks:molten_lapis",
        "molten_lead" => "productivemetalworks:molten_lead",
        "molten_lumium" => "productivemetalworks:molten_lumium",
        "molten_magma_cream" => "productivemetalworks:molten_magma_cream",
        "molten_netherite" => "productivemetalworks:molten_netherite",
        "molten_nickel" => "productivemetalworks:molten_nickel",
        "molten_obsidian" => "productivemetalworks:molten_obsidian",
        "molten_osmium" => "productivemetalworks:molten_osmium",
        "molten_platinum" => "productivemetalworks:molten_platinum",
        "molten_quartz" => "productivemetalworks:molten_quartz",
        "molten_redstone" => "productivemetalworks:molten_redstone",
        "molten_refined_glowstone" => "productivemetalworks:molten_refined_glowstone",
        "molten_refined_obsidian" => "productivemetalworks:molten_refined_obsidian",
        "molten_shulker_shell" => "productivemetalworks:molten_shulker_shell",
        "molten_signalum" => "productivemetalworks:molten_signalum",
        "molten_silver" => "productivemetalworks:molten_silver",
        "molten_slime" => "productivemetalworks:molten_slime",
        "molten_steel" => "productivemetalworks:molten_steel",
        "molten_tin" => "productivemetalworks:molten_tin",
        "molten_uranium" => "productivemetalworks:molten_uranium",
        "molten_wax" => "productivemetalworks:molten_wax",
        "molten_zinc" => "productivemetalworks:molten_zinc",
        _ => "productivemetalworks:molten_iron",
    })
}

/// Resolve a fluid ID to its bucket item ID, if known.
pub fn fluid_to_bucket(fluid_id: &str) -> Option<String> {
    match fluid_id {
        "minecraft:lava" => Some("minecraft:lava_bucket".to_string()),
        "minecraft:water" => Some("minecraft:water_bucket".to_string()),
        _ => find_fluid(fluid_id).map(|f| format!("{MOD_ID}:{}_bucket", f.path)),
    }
}
