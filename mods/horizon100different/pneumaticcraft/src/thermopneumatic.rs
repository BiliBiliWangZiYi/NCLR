//! Slice 20: the thermopneumatic processing plant's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `heat.rs` slice 16's,
//! `vortex.rs` slice 17's, `thermal.rs` slice 18's and `refinery.rs` slice 19's; each
//! slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `ThermoPlantBlockEntity`, `ThermopneumaticProcessingPlantBlock`,
//! `ThermoPlantRecipeImpl`, `ThermoPlantRecipe`, `TemperatureRange`, read 2026-12-22):
//!
//! * the plant holds one 16,000 mB input tank, one 16,000 mB output tank, one input
//!   item slot and one output item slot (`PneumaticValues.NORMAL_TANK_CAPACITY`);
//! * a recipe matches when the tank holds its input fluid (the amount is ignored
//!   here) and the slot holds its input item; a recipe with no item input needs an
//!   empty slot, one with no fluid input an empty tank (`ThermoPlantRecipe.matches`);
//! * the recipe runs only inside its temperature range, with at least its required
//!   pressure, and with the input tank holding at least the recipe's fluid amount;
//! * each tick adds `min(2.5, T / min) * speed * 100` to a 6,000-unit crafting
//!   progress (`CRAFTING_TIME = 60 * 100`, so 60 ticks at speed 1), spends air when
//!   the recipe needs pressure, drains the exchanger by the recipe's heat, and every
//!   whole 6,000 completes one batch: the output fluid and item must fit whole, then
//!   the input fluid and item are consumed.

use crate::runtime::AMBIENT_TEMPERATURE;

/// `PneumaticValues.NORMAL_TANK_CAPACITY`: each of the two tanks.
pub const TANK_CAPACITY: i32 = 16_000;
/// The air handler's volume (`ThermoPlantBlockEntity`'s constructor: 3,000 mL).
pub const VOLUME: i32 = 3_000;
/// `PressureTier.TIER_ONE_HALF`'s danger pressure.
pub const DANGER_PRESSURE: f32 = 10.0;
/// `PressureTier.TIER_ONE_HALF`'s critical pressure.
pub const CRITICAL_PRESSURE: f32 = 12.0;
/// `heatExchanger.setThermalResistance(10)` in the block entity's constructor.
pub const EXCHANGER_RESISTANCE: f64 = 10.0;
/// `ThermoPlantBlockEntity.CRAFTING_TIME`: `60 * 100` (60 ticks at speed 1).
pub const CRAFTING_TIME: f32 = 6_000.0;
/// `ThermoPlantBlockEntity.MAX_SPEED_UP`: the temperature's speed cap.
pub const MAX_SPEED_UP: f64 = 2.5;
/// `ThermoPlantRecipe.airUsed()`: 50 mL of air per bar of required pressure.
pub const AIR_PER_BAR: i32 = 50;

/// A recipe's fluid input: one exact fluid, or a tag with the members this port
/// carries for it (the jar's own tag files; a tag the jar does not carry has none
/// and matches nothing, as an unknown tag reference does in the game).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidInput {
    Id(&'static str),
    Tag(&'static str, &'static [&'static str]),
}

impl FluidInput {
    /// Whether a tank holding `fluid` satisfies this input. The amount is the
    /// caller's check, as upstream's `matches` ignores it.
    #[must_use]
    pub fn matches(self, fluid: &str) -> bool {
        match self {
            Self::Id(id) => fluid == id,
            Self::Tag(_, members) => members.contains(&fluid),
        }
    }
}

/// A recipe's item input, with the same tag rule as [`FluidInput`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemInput {
    Id(&'static str),
    Tag(&'static str, &'static [&'static str]),
}

impl ItemInput {
    /// Whether `item` satisfies this input; `None` is an empty slot.
    #[must_use]
    pub fn matches(self, item: Option<&str>) -> bool {
        match self {
            Self::Id(id) => item == Some(id),
            Self::Tag(_, members) => item.is_some_and(|item| members.contains(&item)),
        }
    }
}

/// One carried thermo-plant recipe (`data/pneumaticcraft/recipe/thermo_plant/*.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    /// The recipe's id, `pneumaticcraft:thermo_plant/<name>`.
    pub id: &'static str,
    /// The fluid input, if any.
    pub fluid: Option<FluidInput>,
    /// The fluid input's amount (`inputs.fluid.amount`).
    pub fluid_amount: i32,
    /// The item input, if any.
    pub item: Option<ItemInput>,
    /// How many items one batch consumes (`ThermoPlantRecipe.getInputItemCount`: the
    /// ingredient's first stack count, 1 in every carried recipe).
    pub item_count: i32,
    /// The fluid output: fluid id and amount.
    pub output_fluid: Option<(&'static str, i32)>,
    /// The item output: item id and count.
    pub output_item: Option<(&'static str, i32)>,
    /// The temperature floor (`temperature.min`, default 0).
    pub min_temperature: i32,
    /// The temperature ceiling (`temperature.max`, default `i32::MAX`).
    pub max_temperature: i32,
    /// `pressure`, in bar (default 0).
    pub pressure: f32,
    /// `speed` (default 1).
    pub speed: f32,
    /// `air_use_multiplier` (default 1).
    pub air_use_multiplier: f32,
    /// `exothermic`: the recipe makes heat instead of taking it.
    pub exothermic: bool,
}

impl Recipe {
    /// `ThermoPlantRecipe.matches`: both inputs agree, the tank's fluid (amount
    /// ignored) and the slot's item; an absent input needs the empty side.
    #[must_use]
    pub fn matches(&self, fluid: &str, item: Option<&str>) -> bool {
        let fluid_ok = match self.fluid {
            Some(input) => input.matches(fluid),
            None => fluid.is_empty(),
        };
        let item_ok = match self.item {
            Some(input) => input.matches(item),
            None => item.is_none(),
        };
        fluid_ok && item_ok
    }

    /// The temperature range as upstream truncates it: `(int) T` in `min..=max`.
    #[must_use]
    pub fn in_range(&self, temperature: f64) -> bool {
        let truncated = temperature as i32;
        truncated >= self.min_temperature && truncated <= self.max_temperature
    }

    /// `ThermoPlantRecipe.airUsed()`: 50 mL per bar, truncated as Java's `(int)`.
    #[must_use]
    pub fn air_used(&self) -> i32 {
        (AIR_PER_BAR as f32 * self.pressure) as i32
    }
}

/// The 24 recipes in the pack jar, in resource-path order (upstream's recipe-manager
/// order is unspecified; this table's order is fixed and pinned by a test).
pub const RECIPES: [Recipe; 24] = [
    Recipe {
        id: "pneumaticcraft:thermo_plant/chips",
        fluid: Some(FluidInput::Tag(
            "c:plantoil",
            &["pneumaticcraft:vegetable_oil"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Tag("c:crops/potato", &[])),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:chips", 4)),
        min_temperature: 423,
        max_temperature: i32::MAX,
        pressure: 0.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/compressed_iron_drill_bit",
        fluid: Some(FluidInput::Tag(
            "c:lubricant",
            &["pneumaticcraft:lubricant"],
        )),
        fluid_amount: 4_000,
        item: Some(ItemInput::Tag(
            "c:ingots/compressed_iron",
            &["pneumaticcraft:ingot_iron_compressed"],
        )),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:drill_bit_compressed_iron", 1)),
        min_temperature: 573,
        max_temperature: i32::MAX,
        pressure: 4.0,
        speed: 0.25,
        air_use_multiplier: 5.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/diamond_drill_bit",
        fluid: Some(FluidInput::Tag(
            "c:lubricant",
            &["pneumaticcraft:lubricant"],
        )),
        fluid_amount: 8_000,
        item: Some(ItemInput::Tag("c:storage_blocks/diamond", &[])),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:drill_bit_diamond", 1)),
        min_temperature: 773,
        max_temperature: i32::MAX,
        pressure: 7.5,
        speed: 0.1,
        air_use_multiplier: 10.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/ethanol_from_apple",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:yeast_culture",
            &["pneumaticcraft:yeast_culture"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:apple")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:ethanol", 50)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.25,
        air_use_multiplier: 1.0,
        exothermic: true,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/ethanol_from_melon",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:yeast_culture",
            &["pneumaticcraft:yeast_culture"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:melon_slice")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:ethanol", 10)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.4,
        air_use_multiplier: 1.0,
        exothermic: true,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/ethanol_from_poisonous_potato",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:yeast_culture",
            &["pneumaticcraft:yeast_culture"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:poisonous_potato")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:ethanol", 50)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.25,
        air_use_multiplier: 1.0,
        exothermic: true,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/ethanol_from_potato",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:yeast_culture",
            &["pneumaticcraft:yeast_culture"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Tag("c:crops/potato", &[])),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:ethanol", 25)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.25,
        air_use_multiplier: 1.0,
        exothermic: true,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/ethanol_from_sugar",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:yeast_culture",
            &["pneumaticcraft:yeast_culture"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:sugar")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:ethanol", 50)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.5,
        air_use_multiplier: 1.0,
        exothermic: true,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/ethanol_from_sweet_berries",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:yeast_culture",
            &["pneumaticcraft:yeast_culture"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:sweet_berries")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:ethanol", 20)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.4,
        air_use_multiplier: 1.0,
        exothermic: true,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/gasoline",
        fluid: Some(FluidInput::Tag("c:kerosene", &["pneumaticcraft:kerosene"])),
        fluid_amount: 100,
        item: None,
        item_count: 0,
        output_fluid: Some(("pneumaticcraft:gasoline", 80)),
        output_item: None,
        min_temperature: 573,
        max_temperature: i32::MAX,
        pressure: 2.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/iron_drill_bit",
        fluid: Some(FluidInput::Tag(
            "c:lubricant",
            &["pneumaticcraft:lubricant"],
        )),
        fluid_amount: 2_000,
        item: Some(ItemInput::Tag("c:ingots/iron", &[])),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:drill_bit_iron", 1)),
        min_temperature: 0,
        max_temperature: i32::MAX,
        pressure: 3.0,
        speed: 0.5,
        air_use_multiplier: 2.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/kerosene",
        fluid: Some(FluidInput::Tag("c:diesel", &["pneumaticcraft:diesel"])),
        fluid_amount: 100,
        item: None,
        item_count: 0,
        output_fluid: Some(("pneumaticcraft:kerosene", 80)),
        output_item: None,
        min_temperature: 573,
        max_temperature: i32::MAX,
        pressure: 2.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/lpg",
        fluid: Some(FluidInput::Tag("c:gasoline", &["pneumaticcraft:gasoline"])),
        fluid_amount: 100,
        item: None,
        item_count: 0,
        output_fluid: Some(("pneumaticcraft:lpg", 80)),
        output_item: None,
        min_temperature: 573,
        max_temperature: i32::MAX,
        pressure: 2.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/lubricant_from_biodiesel",
        fluid: Some(FluidInput::Tag(
            "c:biodiesel",
            &["pneumaticcraft:biodiesel"],
        )),
        fluid_amount: 1_000,
        item: Some(ItemInput::Tag("c:dusts/redstone", &[])),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:lubricant", 1_000)),
        output_item: None,
        min_temperature: 373,
        max_temperature: i32::MAX,
        pressure: 0.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/lubricant_from_diesel",
        fluid: Some(FluidInput::Tag("c:diesel", &["pneumaticcraft:diesel"])),
        fluid_amount: 1_000,
        item: Some(ItemInput::Tag("c:dusts/redstone", &[])),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:lubricant", 1_000)),
        output_item: None,
        min_temperature: 373,
        max_temperature: i32::MAX,
        pressure: 0.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/plastic_from_biodiesel",
        fluid: Some(FluidInput::Tag(
            "c:biodiesel",
            &["pneumaticcraft:biodiesel"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:charcoal")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:plastic", 1_000)),
        output_item: None,
        min_temperature: 373,
        max_temperature: i32::MAX,
        pressure: 0.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/plastic_from_lpg",
        fluid: Some(FluidInput::Tag("c:lpg", &["pneumaticcraft:lpg"])),
        fluid_amount: 100,
        item: Some(ItemInput::Id("minecraft:coal")),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:plastic", 1_000)),
        output_item: None,
        min_temperature: 373,
        max_temperature: i32::MAX,
        pressure: 0.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/reinforced_pressure_tube",
        fluid: Some(FluidInput::Tag(
            "pneumaticcraft:plastic",
            &["pneumaticcraft:plastic"],
        )),
        fluid_amount: 50,
        item: Some(ItemInput::Id("pneumaticcraft:pressure_tube")),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:reinforced_pressure_tube", 1)),
        min_temperature: 0,
        max_temperature: i32::MAX,
        pressure: 1.5,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/salmon_tempura",
        fluid: Some(FluidInput::Tag(
            "c:plantoil",
            &["pneumaticcraft:vegetable_oil"],
        )),
        fluid_amount: 100,
        item: Some(ItemInput::Id("pneumaticcraft:raw_salmon_tempura")),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:salmon_tempura", 1)),
        min_temperature: 423,
        max_temperature: i32::MAX,
        pressure: 0.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/spawner_core",
        fluid: Some(FluidInput::Tag(
            "c:experience",
            &["pneumaticcraft:memory_essence"],
        )),
        fluid_amount: 4_000,
        item: Some(ItemInput::Id("pneumaticcraft:spawner_core_shell")),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:spawner_core", 1)),
        min_temperature: 0,
        max_temperature: i32::MAX,
        pressure: 3.0,
        speed: 0.5,
        air_use_multiplier: 3.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/upgrade_matrix",
        fluid: Some(FluidInput::Id("minecraft:water")),
        fluid_amount: 1_000,
        item: Some(ItemInput::Id("minecraft:lapis_lazuli")),
        item_count: 1,
        output_fluid: None,
        output_item: Some(("pneumaticcraft:upgrade_matrix", 4)),
        min_temperature: 273,
        max_temperature: i32::MAX,
        pressure: 2.0,
        speed: 1.0,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/vegetable_oil_from_crops",
        fluid: None,
        fluid_amount: 0,
        item: Some(ItemInput::Tag("c:crops", &[])),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:vegetable_oil", 20)),
        output_item: None,
        min_temperature: 0,
        max_temperature: i32::MAX,
        pressure: 2.0,
        speed: 0.5,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/vegetable_oil_from_seeds",
        fluid: None,
        fluid_amount: 0,
        item: Some(ItemInput::Tag("c:seeds", &[])),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:vegetable_oil", 50)),
        output_item: None,
        min_temperature: 0,
        max_temperature: i32::MAX,
        pressure: 2.0,
        speed: 0.5,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
    Recipe {
        id: "pneumaticcraft:thermo_plant/yeast_culture",
        fluid: Some(FluidInput::Id("minecraft:water")),
        fluid_amount: 1_000,
        item: Some(ItemInput::Tag("c:mushrooms", &[])),
        item_count: 1,
        output_fluid: Some(("pneumaticcraft:yeast_culture", 250)),
        output_item: None,
        min_temperature: 303,
        max_temperature: 333,
        pressure: 0.0,
        speed: 0.1,
        air_use_multiplier: 1.0,
        exothermic: false,
    },
];

/// `findApplicableRecipe`: the first carried recipe whose inputs match, in the
/// table's order (the jar's resource order; upstream's recipe-manager order is
/// unspecified, recorded in `notes.md`).
#[must_use]
pub fn find_recipe(fluid: &str, item: Option<&str>) -> Option<&'static Recipe> {
    RECIPES.iter().find(|recipe| recipe.matches(fluid, item))
}

/// What one plant tick reports about its recipe state (`TPProblem`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Ok,
    NoRecipe,
    NotEnoughFluid,
    TooHot,
    TooCold,
    OutputBlocked,
}

/// The plant's saved working state: upstream's `craftingProgress` and `airUsage`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// `craftingProgress`: 0..=CRAFTING_TIME plus the overshoot of one tick.
    pub progress: f32,
    /// `airUsage`: the fractional air a tick has accrued but not spent yet.
    pub air_usage: f32,
}

/// One tick's outcome: the state to save and the effects the glue applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// The new crafting progress.
    pub progress: f32,
    /// The new fractional air.
    pub air_usage: f32,
    /// Air the recipe took from (negative) or gave to (positive) the handler.
    pub air: i32,
    /// Heat the exchanger gains (positive) or loses (negative).
    pub heat: f64,
    /// One batch completed: the glue fills the outputs and drains the inputs.
    pub completed: bool,
    /// What upstream's GUI would say (`problem`).
    pub problem: Problem,
}

/// `speedBoost = min(MAX_SPEED_UP, T / minTemperature)`, or 1 with no floor.
#[must_use]
pub fn speed_boost(temperature: f64, min_temperature: i32) -> f64 {
    if min_temperature > 0 {
        (temperature / f64::from(min_temperature)).min(MAX_SPEED_UP)
    } else {
        1.0
    }
}

/// `ThermoPlantRecipe.heatUsed(ambient)`: how much heat one unit of progress takes
/// out of the exchanger (negative for an exothermic recipe, which adds it).
#[must_use]
pub fn heat_used(recipe: &Recipe, ambient: f64) -> f64 {
    let min = f64::from(recipe.min_temperature);
    let max = f64::from(recipe.max_temperature);
    if recipe.min_temperature == 0 && recipe.max_temperature == i32::MAX {
        return 0.0;
    }
    let used = if min > ambient {
        (min - ambient) / 10.0
    } else if max < ambient {
        (ambient - max) / 10.0
    } else if recipe.exothermic {
        (max - ambient) / 10.0
    } else {
        (ambient - min) / 10.0
    };
    if recipe.exothermic { -used } else { used }
}

/// One server tick of the recipe logic (`ThermoPlantBlockEntity.tickServer`'s
/// problem checks and `runOneCycle`).
///
/// `input_fluid` is the input tank's amount, `pressure_ok` whether the handler
/// reaches the recipe's required pressure, and `output_fits` whether both output
/// sides can take the whole batch.
#[must_use]
pub fn tick(
    recipe: &Recipe,
    state: State,
    temperature: f64,
    pressure_ok: bool,
    input_fluid: i32,
    output_fits: bool,
) -> Tick {
    let mut out = Tick {
        progress: state.progress,
        air_usage: state.air_usage,
        air: 0,
        heat: 0.0,
        completed: false,
        problem: Problem::Ok,
    };
    if input_fluid < recipe.fluid_amount {
        out.problem = Problem::NotEnoughFluid;
        return out;
    }
    if temperature > f64::from(recipe.max_temperature) {
        out.problem = Problem::TooHot;
        return out;
    }
    if temperature < f64::from(recipe.min_temperature) {
        out.problem = Problem::TooCold;
        return out;
    }
    if !pressure_ok {
        return out;
    }
    let boost = speed_boost(temperature, recipe.min_temperature);
    if out.progress < CRAFTING_TIME {
        let increment = boost * f64::from(recipe.speed) * 100.0;
        out.progress += increment as f32;
        let divider = increment / f64::from(CRAFTING_TIME);
        out.air_usage +=
            recipe.air_used() as f32 * divider as f32 * boost as f32 * recipe.air_use_multiplier;
        if out.air_usage > 1.0 {
            let whole = out.air_usage as i32;
            // A pressure-requiring recipe consumes air; one without makes it.
            out.air = if recipe.pressure > 0.0 { -whole } else { whole };
            out.air_usage -= whole as f32;
        }
        out.heat = -heat_used(recipe, AMBIENT_TEMPERATURE) * boost * 0.75 * divider;
    }
    if out.progress >= CRAFTING_TIME {
        if output_fits {
            out.progress -= CRAFTING_TIME;
            out.completed = true;
        } else {
            out.problem = Problem::OutputBlocked;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(id: &str) -> &'static Recipe {
        RECIPES
            .iter()
            .find(|recipe| recipe.id == id)
            .unwrap_or_else(|| panic!("no carried recipe {id}"))
    }

    #[test]
    fn the_recipe_table_is_the_jars_own() {
        assert_eq!(RECIPES.len(), 24, "the jar carries 24 thermo-plant recipes");
        assert_eq!(
            RECIPES[0].id, "pneumaticcraft:thermo_plant/chips",
            "the table is in resource-path order"
        );
        let plastic = recipe("pneumaticcraft:thermo_plant/plastic_from_lpg");
        assert_eq!(
            plastic.fluid,
            Some(FluidInput::Tag("c:lpg", &["pneumaticcraft:lpg"])),
            "100 mB of c:lpg, whose carried member is pneumaticcraft:lpg"
        );
        assert_eq!(plastic.fluid_amount, 100);
        assert_eq!(plastic.item, Some(ItemInput::Id("minecraft:coal")));
        assert_eq!(
            plastic.output_fluid,
            Some(("pneumaticcraft:plastic", 1_000))
        );
        assert_eq!(plastic.output_item, None);
        assert_eq!(plastic.min_temperature, 373);
        assert_eq!(plastic.max_temperature, i32::MAX);
        assert_eq!(plastic.pressure, 0.0);
        let gasoline = recipe("pneumaticcraft:thermo_plant/gasoline");
        assert_eq!(gasoline.item, None, "a fluid-only recipe");
        assert_eq!(gasoline.fluid_amount, 100);
        assert_eq!(gasoline.output_fluid, Some(("pneumaticcraft:gasoline", 80)));
        assert_eq!(gasoline.pressure, 2.0);
        assert_eq!(gasoline.min_temperature, 573);
        let ethanol = recipe("pneumaticcraft:thermo_plant/ethanol_from_apple");
        assert!(ethanol.exothermic, "fermenting makes heat");
        assert_eq!(
            (ethanol.min_temperature, ethanol.max_temperature),
            (303, 333)
        );
        assert_eq!(ethanol.speed, 0.25);
        assert_eq!(ethanol.output_fluid, Some(("pneumaticcraft:ethanol", 50)));
        let diamond = recipe("pneumaticcraft:thermo_plant/diamond_drill_bit");
        assert_eq!(diamond.pressure, 7.5);
        assert_eq!(diamond.speed, 0.1);
        assert_eq!(diamond.air_use_multiplier, 10.0);
        assert_eq!(diamond.min_temperature, 773);
        for recipe in RECIPES {
            assert!(
                recipe.fluid.is_some() || recipe.item.is_some(),
                "{}: the codec refuses a recipe with no input",
                recipe.id
            );
            assert_eq!(
                recipe.item_count,
                if recipe.item.is_some() { 1 } else { 0 },
                "{}",
                recipe.id
            );
        }
    }

    #[test]
    fn a_recipe_matches_its_fluid_and_item() {
        assert_eq!(
            find_recipe("pneumaticcraft:lpg", Some("minecraft:coal")).map(|recipe| recipe.id),
            Some("pneumaticcraft:thermo_plant/plastic_from_lpg")
        );
        assert_eq!(
            find_recipe("pneumaticcraft:lpg", None),
            None,
            "the plastic recipe needs its item"
        );
        assert_eq!(
            find_recipe("pneumaticcraft:lpg", Some("minecraft:stone")),
            None,
            "a wrong item does not match"
        );
        assert_eq!(
            find_recipe("pneumaticcraft:gasoline", None).map(|recipe| recipe.id),
            Some("pneumaticcraft:thermo_plant/lpg"),
            "the tag matches its carried member"
        );
        assert_eq!(
            find_recipe("pneumaticcraft:kerosene", Some("minecraft:coal")),
            None,
            "a fluid-only recipe needs an empty slot"
        );
        assert_eq!(
            find_recipe("", Some("minecraft:coal")),
            None,
            "an empty tank matches no fluid recipe"
        );
        assert_eq!(
            find_recipe("minecraft:water", None),
            None,
            "water needs an item"
        );
    }

    #[test]
    fn a_tag_matches_only_its_carried_members() {
        let lpg = FluidInput::Tag("c:lpg", &["pneumaticcraft:lpg"]);
        assert!(lpg.matches("pneumaticcraft:lpg"));
        assert!(!lpg.matches("minecraft:water"));
        let redstone = ItemInput::Tag("c:dusts/redstone", &[]);
        assert!(
            !redstone.matches(Some("minecraft:redstone")),
            "no carried members"
        );
        assert!(!redstone.matches(None));
        let compressed = ItemInput::Tag(
            "c:ingots/compressed_iron",
            &["pneumaticcraft:ingot_iron_compressed"],
        );
        assert!(compressed.matches(Some("pneumaticcraft:ingot_iron_compressed")));
    }

    #[test]
    fn the_temperature_band_gates_the_run() {
        let ethanol = recipe("pneumaticcraft:thermo_plant/ethanol_from_apple");
        let state = State::default();
        let cold = tick(ethanol, state, 302.0, true, 1_000, true);
        assert_eq!(cold.problem, Problem::TooCold);
        assert_eq!(cold.progress, 0.0, "no progress outside the band");
        let hot = tick(ethanol, state, 334.0, true, 1_000, true);
        assert_eq!(hot.problem, Problem::TooHot);
        assert_eq!(hot.progress, 0.0);
        let in_band = tick(ethanol, state, 318.0, true, 1_000, true);
        assert_eq!(in_band.problem, Problem::Ok);
        assert!(in_band.progress > 0.0);
        assert!(ethanol.in_range(303.0) && ethanol.in_range(333.0));
        // Both bounds truncate, as upstream's `inRange((int) temp)` does: 302.9 is
        // 302 (below), but 333.9 is 333 (inside the ceiling).
        assert!(!ethanol.in_range(302.9) && ethanol.in_range(333.9));
    }

    #[test]
    fn the_speed_boost_is_capped_at_two_and_a_half() {
        assert_eq!(speed_boost(300.0, 0), 1.0, "no floor, no boost");
        assert_eq!(speed_boost(373.0, 373), 1.0);
        assert_eq!(speed_boost(746.0, 373), 2.0);
        assert_eq!(speed_boost(2_000.0, 373), MAX_SPEED_UP);
    }

    #[test]
    fn sixty_ticks_of_progress_complete_one_cycle() {
        let plastic = recipe("pneumaticcraft:thermo_plant/plastic_from_lpg");
        let mut state = State::default();
        for _ in 0..59 {
            let tick = tick(plastic, state, 373.0, true, 100, true);
            assert!(!tick.completed, "59 ticks is not a batch");
            state.progress = tick.progress;
            state.air_usage = tick.air_usage;
        }
        assert_eq!(state.progress, 5_900.0);
        let last = tick(plastic, state, 373.0, true, 100, true);
        assert!(last.completed, "the 60th tick completes the batch");
        assert_eq!(last.progress, 0.0);
        assert_eq!(last.problem, Problem::Ok);
    }

    #[test]
    fn a_full_output_blocks_the_cycle() {
        let plastic = recipe("pneumaticcraft:thermo_plant/plastic_from_lpg");
        let state = State {
            progress: 5_999.0,
            air_usage: 0.0,
        };
        let blocked = tick(plastic, state, 373.0, true, 100, false);
        assert!(!blocked.completed);
        assert_eq!(blocked.problem, Problem::OutputBlocked);
        assert!(blocked.progress >= CRAFTING_TIME, "the progress is kept");
    }

    #[test]
    fn the_pressure_gate_stops_the_cycle() {
        let gasoline = recipe("pneumaticcraft:thermo_plant/gasoline");
        let state = State::default();
        let no_air = tick(gasoline, state, 600.0, false, 100, true);
        assert_eq!(no_air.progress, 0.0, "no pressure, no progress");
        assert_eq!(no_air.air, 0);
        assert_eq!(
            no_air.problem,
            Problem::Ok,
            "upstream sets no problem for it"
        );
        let fed = tick(gasoline, state, 600.0, true, 100, true);
        assert!(fed.progress > 0.0);
        assert!(fed.air < 0, "a pressure recipe consumes air");
    }

    #[test]
    fn air_is_used_per_bar() {
        assert_eq!(
            recipe("pneumaticcraft:thermo_plant/gasoline").air_used(),
            100,
            "50 mL per bar at 2 bar"
        );
        assert_eq!(
            recipe("pneumaticcraft:thermo_plant/plastic_from_lpg").air_used(),
            0,
            "no pressure, no air"
        );
        // At the floor the boost is 1, so one tick accrues 100 * (100/6000) = 1.6667:
        // one whole mL leaves, 0.6667 stays.
        let gasoline = recipe("pneumaticcraft:thermo_plant/gasoline");
        let tick = tick(gasoline, State::default(), 573.0, true, 100, true);
        assert_eq!(tick.air, -1);
        assert!(
            (tick.air_usage - 0.666_666_7).abs() < 1e-6,
            "{}",
            tick.air_usage
        );
    }

    #[test]
    fn heat_used_follows_the_formula() {
        let plastic = recipe("pneumaticcraft:thermo_plant/plastic_from_lpg");
        assert_eq!(heat_used(plastic, 300.0), 7.3, "(373 - 300) / 10");
        assert_eq!(heat_used(plastic, 400.0), 2.7, "(400 - 373) / 10");
        let ethanol = recipe("pneumaticcraft:thermo_plant/ethanol_from_apple");
        assert_eq!(
            heat_used(ethanol, 318.0),
            -1.5,
            "exothermic: (333 - 318) / -10"
        );
        assert_eq!(heat_used(ethanol, 350.0), -1.7, "above the ceiling");
        assert_eq!(heat_used(ethanol, 250.0), -5.3, "below the floor");
        let tube = recipe("pneumaticcraft:thermo_plant/reinforced_pressure_tube");
        assert_eq!(heat_used(tube, 300.0), 0.0, "the any() range takes no heat");
    }
}
