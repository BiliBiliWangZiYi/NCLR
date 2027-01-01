//! Pure-Rust machine state machines and clean-room recipe catalogs for Immersive Engineering.
//!
//! All numeric values match ATM10 Aeronautics `ImmersiveEngineering-1.21.1-12.4.2-194.jar`.
//! Zero Horizon types — unit-tested directly in `tests/logic`.

/// Default IE machine power constants (`IEServerConfig.Machines`).
pub const DYNAMO_BASE_OUTPUT: f64 = 3.0;
pub const THERMOELECTRIC_OUTPUT_MOD: f64 = 1.0;
pub const LIGHTNING_ROD_OUTPUT: u32 = 16_000_000;
pub const DIESEL_GEN_OUTPUT_PER_TICK: u32 = 4096;
pub const EXTERNAL_HEATER_CONSUMPTION: u32 = 8;
pub const EXTERNAL_HEATER_SPEEDUP_CONSUMPTION: u32 = 24;
pub const BLAST_PREHEATER_CONSUMPTION: u32 = 32;
pub const CORE_DRILL_TIME_TICKS: u32 = 200;
pub const CORE_DRILL_CONSUMPTION: u32 = 40;
pub const PUMP_CONSUMPTION: u32 = 250;
pub const WINDMILL_OCEAN_MODIFIER: f64 = 1.15;

// ─── Coke Oven ───────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CokeOvenRecipe {
    pub input: &'static str,
    pub input_count: u32,
    pub output: &'static str,
    pub creosote_mb: u32,
    pub time_ticks: u32,
}

/// Exact recipes from `data/immersiveengineering/recipe/cokeoven/*.json`.
pub const COKE_OVEN_RECIPES: &[CokeOvenRecipe] = &[
    CokeOvenRecipe {
        input: "minecraft:logs_that_burn",
        input_count: 8,
        output: "minecraft:charcoal",
        creosote_mb: 250,
        time_ticks: 3000,
    },
    CokeOvenRecipe {
        input: "minecraft:coal",
        input_count: 16,
        output: "immersiveengineering:coal_coke",
        creosote_mb: 500,
        time_ticks: 6000,
    },
    CokeOvenRecipe {
        input: "minecraft:coal_block",
        input_count: 2,
        output: "immersiveengineering:coke",
        creosote_mb: 5000,
        time_ticks: 6000,
    },
];

pub fn find_coke_oven_recipe(input: &str) -> Option<&'static CokeOvenRecipe> {
    if let Some(r) = COKE_OVEN_RECIPES.iter().find(|r| r.input == input) {
        return Some(r);
    }
    if input.ends_with("_log") || input.ends_with("_wood") {
        return Some(&COKE_OVEN_RECIPES[0]);
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CokeOvenState {
    pub progress: u32,
    pub max_progress: u32,
    pub creosote_mb: u32,
    pub tank_capacity_mb: u32,
    pub active_recipe: Option<&'static str>,
}

impl Default for CokeOvenState {
    fn default() -> Self {
        Self {
            progress: 0,
            max_progress: 0,
            creosote_mb: 0,
            tank_capacity_mb: 12_000,
            active_recipe: None,
        }
    }
}

impl CokeOvenState {
    /// Advance by one tick. Returns `Some((output_item, creosote_added))` on completion.
    pub fn tick(&mut self, input: Option<(&str, u32)>) -> Option<(&'static str, u32)> {
        let (item, count) = input?;
        let recipe = find_coke_oven_recipe(item)?;
        if count < recipe.input_count {
            self.progress = 0;
            self.active_recipe = None;
            return None;
        }
        if self.creosote_mb + recipe.creosote_mb > self.tank_capacity_mb {
            return None;
        }
        if self.active_recipe != Some(recipe.output) {
            self.active_recipe = Some(recipe.output);
            self.max_progress = recipe.time_ticks;
            self.progress = 0;
        }
        self.progress += 1;
        if self.progress >= self.max_progress {
            self.progress = 0;
            self.creosote_mb += recipe.creosote_mb;
            self.active_recipe = None;
            return Some((recipe.output, recipe.creosote_mb));
        }
        None
    }
}

// ─── Blast Furnace ───────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlastFurnaceRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub slag_count: u32,
    pub time_ticks: u32,
}

pub const BLAST_FURNACE_RECIPES: &[BlastFurnaceRecipe] = &[
    BlastFurnaceRecipe {
        input: "minecraft:iron_ingot",
        output: "immersiveengineering:ingot_steel",
        slag_count: 1,
        time_ticks: 1200,
    },
    BlastFurnaceRecipe {
        input: "minecraft:iron_block",
        output: "immersiveengineering:storage_steel",
        slag_count: 9,
        time_ticks: 10800,
    },
];

pub fn blast_furnace_fuel_time(item: &str) -> u32 {
    match item {
        "minecraft:charcoal" => 300,
        "immersiveengineering:coal_coke" => 1200,
        "immersiveengineering:coke" => 12_000,
        "minecraft:charcoal_block" => 3000,
        _ => 0,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlastFurnaceState {
    pub fuel_remaining: u32,
    pub progress: u32,
    pub max_progress: u32,
    pub active_output: Option<&'static str>,
}

impl BlastFurnaceState {
    /// Tick with `preheaters` active (0..=2). Each active preheater adds +100% speed (+1 step/tick).
    pub fn tick(
        &mut self,
        input: Option<&str>,
        fuel: Option<&str>,
        preheaters: u8,
    ) -> Option<(&'static str, u32)> {
        let input_id = input?;
        let recipe = BLAST_FURNACE_RECIPES.iter().find(|r| r.input == input_id)?;
        let speed = 1 + u32::from(preheaters.min(2));
        if self.fuel_remaining == 0 {
            let f = fuel?;
            let burn = blast_furnace_fuel_time(f);
            if burn == 0 {
                return None;
            }
            self.fuel_remaining = burn;
        }
        if self.active_output != Some(recipe.output) {
            self.active_output = Some(recipe.output);
            self.max_progress = recipe.time_ticks;
            self.progress = 0;
        }
        let step = speed.min(self.fuel_remaining);
        self.fuel_remaining = self.fuel_remaining.saturating_sub(step);
        self.progress = self.progress.saturating_add(step);
        if self.progress >= self.max_progress {
            self.progress = 0;
            self.active_output = None;
            return Some((recipe.output, recipe.slag_count));
        }
        None
    }
}

// ─── Alloy Kiln ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlloyRecipe {
    pub input0: &'static str,
    pub count0: u32,
    pub input1: &'static str,
    pub count1: u32,
    pub output: &'static str,
    pub output_count: u32,
}

/// Exact recipes from `data/immersiveengineering/recipe/alloysmelter/*.json`.
pub const ALLOY_RECIPES: &[AlloyRecipe] = &[
    AlloyRecipe {
        input0: "minecraft:copper_ingot",
        count0: 1,
        input1: "immersiveengineering:ingot_nickel",
        count1: 1,
        output: "immersiveengineering:ingot_constantan",
        output_count: 2,
    },
    AlloyRecipe {
        input0: "minecraft:gold_ingot",
        count0: 1,
        input1: "immersiveengineering:ingot_silver",
        count1: 1,
        output: "immersiveengineering:ingot_electrum",
        output_count: 2,
    },
    AlloyRecipe {
        input0: "minecraft:glass",
        count0: 2,
        input1: "immersiveengineering:dust_iron",
        count1: 1,
        output: "immersiveengineering:insulating_glass",
        output_count: 2,
    },
    AlloyRecipe {
        input0: "minecraft:copper_ingot",
        count0: 1,
        input1: "alltheores:zinc_ingot",
        count1: 1,
        output: "alltheores:brass_ingot",
        output_count: 2,
    },
    AlloyRecipe {
        input0: "minecraft:copper_ingot",
        count0: 3,
        input1: "alltheores:tin_ingot",
        count1: 1,
        output: "alltheores:bronze_ingot",
        output_count: 4,
    },
    AlloyRecipe {
        input0: "minecraft:iron_ingot",
        count0: 2,
        input1: "immersiveengineering:ingot_nickel",
        count1: 1,
        output: "alltheores:invar_ingot",
        output_count: 3,
    },
    AlloyRecipe {
        input0: "minecraft:copper_ingot",
        count0: 3,
        input1: "minecraft:gold_ingot",
        count1: 1,
        output: "tconstruct:rose_gold_ingot",
        output_count: 4,
    },
    AlloyRecipe {
        input0: "tconstruct:cobalt_ingot",
        count0: 3,
        input1: "minecraft:netherite_scrap",
        count1: 1,
        output: "tconstruct:manyullyn_ingot",
        output_count: 4,
    },
];

/// Order-independent alloy recipe lookup.
pub fn find_alloy_recipe(a: (&str, u32), b: (&str, u32)) -> Option<&'static AlloyRecipe> {
    ALLOY_RECIPES.iter().find(|r| {
        (a.0 == r.input0 && a.1 >= r.count0 && b.0 == r.input1 && b.1 >= r.count1)
            || (b.0 == r.input0 && b.1 >= r.count0 && a.0 == r.input1 && a.1 >= r.count1)
    })
}

pub const ALLOY_KILN_TIME_TICKS: u32 = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlloyKilnState {
    pub fuel_remaining: u32,
    pub progress: u32,
}

impl AlloyKilnState {
    pub fn tick(
        &mut self,
        a: (&str, u32),
        b: (&str, u32),
        fuel_burn_ticks: u32,
    ) -> Option<(&'static str, u32)> {
        let recipe = find_alloy_recipe(a, b)?;
        if self.fuel_remaining == 0 {
            if fuel_burn_ticks == 0 {
                return None;
            }
            self.fuel_remaining = fuel_burn_ticks;
        }
        self.fuel_remaining = self.fuel_remaining.saturating_sub(1);
        self.progress += 1;
        if self.progress >= ALLOY_KILN_TIME_TICKS {
            self.progress = 0;
            return Some((recipe.output, recipe.output_count));
        }
        None
    }
}

// ─── Thermoelectric Generator ────────────────────────────────────────────────

/// Exact Kelvin temperatures from `data/immersiveengineering/recipe/thermoelectric/*.json` + vanilla fluids.
pub fn thermoelectric_kelvin(block_id: &str) -> Option<i32> {
    match block_id {
        "minecraft:blue_ice" => Some(200),
        "minecraft:packed_ice" => Some(240),
        "minecraft:ice" => Some(260),
        "minecraft:snow_block" | "minecraft:snow" | "minecraft:powder_snow" => Some(273),
        "minecraft:water" => Some(300),
        "minecraft:magma_block" => Some(1300),
        "minecraft:lava" => Some(1300),
        "immersiveengineering:storage_uranium" | "alltheores:uranium_block" => Some(2000),
        _ => None,
    }
}

/// Output IF/t for one opposing pair of blocks around a thermoelectric generator.
/// Formula matches IE's `sqrt(|tA - tB|) * 0.5 * output_mod`.
pub fn thermoelectric_pair_output(block_a: &str, block_b: &str) -> u32 {
    let (Some(ta), Some(tb)) = (thermoelectric_kelvin(block_a), thermoelectric_kelvin(block_b)) else {
        return 0;
    };
    let diff = (ta - tb).abs() as f64;
    if diff < 1.0 {
        return 0;
    }
    ((diff.sqrt() * 0.5) * THERMOELECTRIC_OUTPUT_MOD).floor() as u32
}

/// Total output IF/t across the 4 horizontal faces (`[north, south, west, east]`).
pub fn thermoelectric_total_output(faces: [&str; 4]) -> u32 {
    thermoelectric_pair_output(faces[0], faces[1])
        + thermoelectric_pair_output(faces[2], faces[3])
}

// ─── Kinetic Dynamo ──────────────────────────────────────────────────────────

/// IF/t output for a kinetic dynamo given rotor rotation speed (0..=1.0+ modifier).
pub fn dynamo_output_per_tick(rotation_speed: f64, ocean_biome: bool, is_windmill: bool) -> u32 {
    let biome_mod = if is_windmill && ocean_biome {
        WINDMILL_OCEAN_MODIFIER
    } else {
        1.0
    };
    (rotation_speed.max(0.0) * DYNAMO_BASE_OUTPUT * biome_mod * 10.0).round() as u32
}

// ─── Diesel Generator ────────────────────────────────────────────────────────

/// Exact burn times in ticks per 1000mB bucket from `data/immersiveengineering/recipe/generator_fuel/*.json`.
pub fn diesel_fuel_burn_time(fluid_id: &str) -> u32 {
    match fluid_id {
        "immersiveengineering:creosote" => 20,
        "immersiveengineering:biodiesel" => 250,
        "immersiveengineering:high_power_biodiesel" => 275,
        _ => 0,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DieselGeneratorState {
    pub active_ticks: u32,
    pub total_generated: u64,
}

impl DieselGeneratorState {
    /// Load 1000mB of fuel if idle. Returns true if accepted.
    pub fn load_fuel(&mut self, fluid_id: &str) -> bool {
        if self.active_ticks > 0 {
            return false;
        }
        let bt = diesel_fuel_burn_time(fluid_id);
        if bt == 0 {
            return false;
        }
        self.active_ticks = bt;
        true
    }

    /// Tick once. Returns IF generated this tick (`4096` while running).
    pub fn tick(&mut self) -> u32 {
        if self.active_ticks == 0 {
            return 0;
        }
        self.active_ticks -= 1;
        self.total_generated += u64::from(DIESEL_GEN_OUTPUT_PER_TICK);
        DIESEL_GEN_OUTPUT_PER_TICK
    }
}

// ─── Fluid Processing (Squeezer, Fermenter, Refinery, Mixer) ─────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SqueezerRecipe {
    pub input: &'static str,
    pub input_count: u32,
    pub fluid: Option<(&'static str, u32)>,
    pub output_item: Option<&'static str>,
    pub energy: u32,
}

pub const SQUEEZER_RECIPES: &[SqueezerRecipe] = &[
    SqueezerRecipe { input: "immersiveengineering:seed", input_count: 1, fluid: Some(("immersiveengineering:plantoil", 120)), output_item: None, energy: 6400 },
    SqueezerRecipe { input: "minecraft:wheat_seeds", input_count: 1, fluid: Some(("immersiveengineering:plantoil", 80)), output_item: None, energy: 6400 },
    SqueezerRecipe { input: "minecraft:beetroot_seeds", input_count: 1, fluid: Some(("immersiveengineering:plantoil", 60)), output_item: None, energy: 6400 },
    SqueezerRecipe { input: "minecraft:pumpkin_seeds", input_count: 1, fluid: Some(("immersiveengineering:plantoil", 40)), output_item: None, energy: 6400 },
    SqueezerRecipe { input: "minecraft:melon_seeds", input_count: 1, fluid: Some(("immersiveengineering:plantoil", 20)), output_item: None, energy: 6400 },
    SqueezerRecipe { input: "immersiveengineering:dust_coke", input_count: 8, fluid: None, output_item: Some("immersiveengineering:dust_hop_graphite"), energy: 19200 },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FermenterRecipe {
    pub input: &'static str,
    pub ethanol_mb: u32,
    pub byproduct: Option<&'static str>,
    pub energy: u32,
}

pub const FERMENTER_RECIPES: &[FermenterRecipe] = &[
    FermenterRecipe { input: "minecraft:honey_bottle", ethanol_mb: 250, byproduct: Some("minecraft:glass_bottle"), energy: 6400 },
    FermenterRecipe { input: "minecraft:glow_berries", ethanol_mb: 100, byproduct: None, energy: 6400 },
    FermenterRecipe { input: "minecraft:apple", ethanol_mb: 80, byproduct: None, energy: 6400 },
    FermenterRecipe { input: "minecraft:potato", ethanol_mb: 80, byproduct: None, energy: 6400 },
    FermenterRecipe { input: "minecraft:sugar_cane", ethanol_mb: 80, byproduct: None, energy: 6400 },
    FermenterRecipe { input: "minecraft:sweet_berries", ethanol_mb: 50, byproduct: None, energy: 6400 },
    FermenterRecipe { input: "minecraft:beetroot", ethanol_mb: 40, byproduct: None, energy: 6400 },
    FermenterRecipe { input: "minecraft:melon_slice", ethanol_mb: 20, byproduct: None, energy: 6400 },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefineryRecipe {
    pub input0: (&'static str, u32),
    pub input1: Option<(&'static str, u32)>,
    pub catalyst: Option<&'static str>,
    pub result: (&'static str, u32),
    pub energy: u32,
}

pub const REFINERY_RECIPES: &[RefineryRecipe] = &[
    RefineryRecipe {
        input0: ("immersiveengineering:plantoil", 8),
        input1: Some(("immersiveengineering:ethanol", 8)),
        catalyst: Some("immersiveengineering:dust_saltpeter"),
        result: ("immersiveengineering:biodiesel", 16),
        energy: 80,
    },
    RefineryRecipe {
        input0: ("immersiveengineering:ethanol", 8),
        input1: None,
        catalyst: Some("immersiveengineering:plate_silver"),
        result: ("immersiveengineering:acetaldehyde", 8),
        energy: 120,
    },
    RefineryRecipe {
        input0: ("immersiveengineering:acetaldehyde", 12),
        input1: Some(("immersiveengineering:creosote", 8)),
        catalyst: None,
        result: ("immersiveengineering:phenolic_resin", 8),
        energy: 240,
    },
    RefineryRecipe {
        input0: ("immersiveengineering:biodiesel", 95),
        input1: Some(("immersiveengineering:potion", 5)),
        catalyst: None,
        result: ("immersiveengineering:high_power_biodiesel", 100),
        energy: 80,
    },
];

/// Exact Mixer recipes from `data/immersiveengineering/recipe/mixer/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MixerRecipe {
    pub fluid_in: (&'static str, u32),
    pub inputs: &'static [(&'static str, u32)],
    pub fluid_out: (&'static str, u32),
    pub energy: u32,
}

pub const MIXER_RECIPES: &[MixerRecipe] = &[
    MixerRecipe {
        fluid_in: ("minecraft:water", 500),
        inputs: &[("c:sands", 2), ("c:gravels", 1), ("c:clay", 1)],
        fluid_out: ("immersiveengineering:concrete", 500),
        energy: 3200,
    },
    MixerRecipe {
        fluid_in: ("immersiveengineering:ethanol", 500),
        inputs: &[("immersiveengineering:dust_sulfur", 1), ("immersiveengineering:dust_copper", 1)],
        fluid_out: ("immersiveengineering:herbicide", 500),
        energy: 3200,
    },
    MixerRecipe {
        fluid_in: ("minecraft:water", 250),
        inputs: &[("minecraft:redstone", 1)],
        fluid_out: ("immersiveengineering:redstone_acid", 250),
        energy: 1600,
    },
];

// ─── Garden Cloche Fertilizer ────────────────────────────────────────────────

/// Exact growth modifier from `data/immersiveengineering/recipe/fertilizer/*.json`.
pub fn cloche_fertilizer_modifier(item_id: &str) -> f64 {
    match item_id {
        "immersiveengineering:fertilizer" => 1.6,
        "minecraft:bone_meal" | "immersiveengineering:slag" => 1.3,
        "immersiveengineering:dust_saltpeter" => 1.2,
        "immersiveengineering:dust_sulfur" => 1.1,
        _ => 1.0,
    }
}

// ─── Core Sample Drill ───────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreDrillState {
    pub energy: u32,
    pub progress: u32,
    pub complete: bool,
}

impl CoreDrillState {
    pub fn capacity(&self) -> u32 {
        32_000
    }

    pub fn insert_energy(&mut self, amount: u32) -> u32 {
        let room = self.capacity().saturating_sub(self.energy);
        let moved = amount.min(room);
        self.energy += moved;
        moved
    }

    /// Tick once. Returns `true` on the tick sampling finishes.
    pub fn tick(&mut self) -> bool {
        if self.complete || self.energy < CORE_DRILL_CONSUMPTION {
            return false;
        }
        self.energy -= CORE_DRILL_CONSUMPTION;
        self.progress += 1;
        if self.progress >= CORE_DRILL_TIME_TICKS {
            self.progress = CORE_DRILL_TIME_TICKS;
            self.complete = true;
            return true;
        }
        false
    }

    pub fn reset(&mut self) {
        self.progress = 0;
        self.complete = false;
    }
}

// ─── Crusher (Core Clean-Room Ore/Material Doubling) ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrusherRecipe {
    pub input: &'static str,
    pub output: &'static str,
    pub output_count: u32,
    pub secondary: Option<(&'static str, f32)>,
    pub energy: u32,
}

pub const CORE_CRUSHER_RECIPES: &[CrusherRecipe] = &[
    CrusherRecipe { input: "minecraft:raw_iron", output: "immersiveengineering:dust_iron", output_count: 2, secondary: None, energy: 6000 },
    CrusherRecipe { input: "minecraft:raw_gold", output: "immersiveengineering:dust_gold", output_count: 2, secondary: None, energy: 6000 },
    CrusherRecipe { input: "minecraft:raw_copper", output: "immersiveengineering:dust_copper", output_count: 2, secondary: Some(("immersiveengineering:dust_gold", 0.1)), energy: 6000 },
    CrusherRecipe { input: "immersiveengineering:raw_lead", output: "immersiveengineering:dust_lead", output_count: 2, secondary: Some(("immersiveengineering:dust_silver", 0.1)), energy: 6000 },
    CrusherRecipe { input: "immersiveengineering:raw_silver", output: "immersiveengineering:dust_silver", output_count: 2, secondary: Some(("immersiveengineering:dust_lead", 0.1)), energy: 6000 },
    CrusherRecipe { input: "immersiveengineering:raw_nickel", output: "immersiveengineering:dust_nickel", output_count: 2, secondary: Some(("immersiveengineering:dust_iron", 0.1)), energy: 6000 },
    CrusherRecipe { input: "immersiveengineering:raw_aluminum", output: "immersiveengineering:dust_aluminum", output_count: 2, secondary: None, energy: 6000 },
    CrusherRecipe { input: "immersiveengineering:raw_uranium", output: "immersiveengineering:dust_uranium", output_count: 2, secondary: Some(("immersiveengineering:dust_lead", 0.1)), energy: 6000 },
    CrusherRecipe { input: "minecraft:cobblestone", output: "minecraft:gravel", output_count: 1, secondary: Some(("minecraft:sand", 0.1)), energy: 3200 },
    CrusherRecipe { input: "minecraft:gravel", output: "minecraft:sand", output_count: 1, secondary: Some(("minecraft:flint", 0.1)), energy: 3200 },
    CrusherRecipe { input: "immersiveengineering:coal_coke", output: "immersiveengineering:dust_coke", output_count: 1, secondary: None, energy: 2400 },
    CrusherRecipe { input: "minecraft:iron_ingot", output: "immersiveengineering:dust_iron", output_count: 1, secondary: None, energy: 3000 },
    CrusherRecipe { input: "minecraft:copper_ingot", output: "immersiveengineering:dust_copper", output_count: 1, secondary: None, energy: 3000 },
    CrusherRecipe { input: "minecraft:gold_ingot", output: "immersiveengineering:dust_gold", output_count: 1, secondary: None, energy: 3000 },
    CrusherRecipe { input: "immersiveengineering:ingot_steel", output: "immersiveengineering:dust_steel", output_count: 1, secondary: None, energy: 3000 },
];

pub fn find_crusher_recipe(input: &str) -> Option<&'static CrusherRecipe> {
    CORE_CRUSHER_RECIPES.iter().find(|r| r.input == input)
}
