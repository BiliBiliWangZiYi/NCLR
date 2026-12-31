//! Slice 21: the fluid mixer's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `heat.rs` slice 16's,
//! `vortex.rs` slice 17's, `thermal.rs` slice 18's, `refinery.rs` slice 19's and
//! `thermopneumatic.rs` slice 20's; each slice's pure part is its own small,
//! tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @
//! `0206d00`, `FluidMixerBlockEntity`, `FluidMixerBlock`, `FluidMixerRecipeImpl`,
//! `FluidMixerRecipe`, `PneumaticValues`, read 2026-12-23):
//!
//! * the mixer holds two 16,000 mB input tanks and one 16,000 mB output tank
//!   (`PneumaticValues.NORMAL_TANK_CAPACITY`), one output item slot, and a
//!   3,000 mL tier-one air handler (`VOLUME_FLUID_MIXER`);
//! * a recipe matches when one tank holds its first fluid ingredient and the
//!   other its second, either way round (amounts are ignored for matching);
//! * a working tick needs the handler at or above the recipe's pressure and
//!   both inputs in stock: it adds `100 * (1 + min(p - required, 1.5))` to the
//!   progress (a `time * 100` total) and spends `2.5 * p` mL of air;
//! * once the progress reaches the total, one batch completes when the output
//!   tank and the output slot can take the whole output: the inputs drain and
//!   the outputs are made (this branch needs no pressure).
//!
//! The handler's own tick (dispersion, overpressure, the dead-end vent) is the
//! glue's, as in every machine slice; the numbers here are the mod's.

use crate::thermopneumatic::FluidInput;

/// `PneumaticValues.NORMAL_TANK_CAPACITY`: each of the three tanks.
pub const TANK_CAPACITY: i32 = 16_000;
/// The air handler's volume (`PneumaticValues.VOLUME_FLUID_MIXER`: 3,000 mL).
pub const VOLUME: i32 = 3_000;
/// `PressureTier.TIER_ONE`'s danger pressure.
pub const DANGER_PRESSURE: f32 = 5.0;
/// `PressureTier.TIER_ONE`'s critical pressure.
pub const CRITICAL_PRESSURE: f32 = 7.0;
/// `Math.min(getPressure() - requiredPressure, 1.5f)`: the speed boost's cap.
pub const MAX_SPEED_UP: f32 = 1.5;
/// `airUsed += 2.5f * getPressure()`: millibuckets per bar on a working tick.
pub const AIR_PER_BAR: f32 = 2.5;

/// One carried fluid-mixer recipe (`data/pneumaticcraft/recipe/fluid_mixer/*.json`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    /// The recipe's id, `pneumaticcraft:fluid_mixer/<name>`.
    pub id: &'static str,
    /// The first fluid ingredient.
    pub input1: FluidInput,
    /// How much of it one batch takes (`input1.amount`).
    pub amount1: i32,
    /// The second fluid ingredient.
    pub input2: FluidInput,
    /// How much of it one batch takes (`input2.amount`).
    pub amount2: i32,
    /// The fluid output: fluid id and amount, when there is one.
    pub output_fluid: Option<(&'static str, i32)>,
    /// The item output: item id and count, when there is one.
    pub output_item: Option<(&'static str, i32)>,
    /// `pressure`, in bar.
    pub pressure: f32,
    /// `time`: the processing time in ticks at speed 1.
    pub time: i32,
}

impl Recipe {
    /// `FluidMixerRecipeImpl.matches`: the two fluids satisfy the two
    /// ingredients in either order; the amounts are ignored.
    #[must_use]
    pub fn matches(&self, fluid1: &str, fluid2: &str) -> bool {
        self.input_amounts(fluid1, fluid2).is_some()
    }

    /// Which amount each tank must give for this pair: `(tank 1, tank 2)`,
    /// following the fluid that matched each ingredient (upstream drains the
    /// tested tank by the tested input's amount).
    #[must_use]
    pub fn input_amounts(&self, fluid1: &str, fluid2: &str) -> Option<(i32, i32)> {
        if self.input1.matches(fluid1) && self.input2.matches(fluid2) {
            Some((self.amount1, self.amount2))
        } else if self.input2.matches(fluid1) && self.input1.matches(fluid2) {
            Some((self.amount2, self.amount1))
        } else {
            None
        }
    }

    /// `maxProgress`: `getProcessingTime() * 100`.
    #[must_use]
    pub fn max_progress(&self) -> f32 {
        self.time as f32 * 100.0
    }
}

/// The two recipes in the pack jar, in resource-path order (the recipe
/// manager's order is unspecified; this table's order is fixed and pinned).
pub const RECIPES: [Recipe; 2] = [
    Recipe {
        id: "pneumaticcraft:fluid_mixer/biodiesel",
        input1: FluidInput::Tag("c:plantoil", &["pneumaticcraft:vegetable_oil"]),
        amount1: 25,
        input2: FluidInput::Tag("c:ethanol", &["pneumaticcraft:ethanol"]),
        amount2: 25,
        output_fluid: Some(("pneumaticcraft:biodiesel", 50)),
        output_item: Some(("pneumaticcraft:glycerol", 1)),
        pressure: 2.0,
        time: 300,
    },
    Recipe {
        id: "pneumaticcraft:fluid_mixer/mix_obsidian",
        input1: FluidInput::Id("minecraft:water"),
        amount1: 1_000,
        input2: FluidInput::Id("minecraft:lava"),
        amount2: 1_000,
        output_fluid: None,
        output_item: Some(("minecraft:obsidian", 1)),
        pressure: 0.5,
        time: 40,
    },
];

/// The first recipe the two tanks' fluids match (`findApplicableRecipe`).
#[must_use]
pub fn find_recipe(fluid1: &str, fluid2: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|recipe| recipe.matches(fluid1, fluid2))
}

/// Whether two fluids are the two sides of some carried recipe
/// (`FluidMixerBlockEntity.isFluidMatch`, its cached fluid pairs).
#[must_use]
pub fn pairs(fluid1: &str, fluid2: &str) -> bool {
    RECIPES.iter().any(|recipe| recipe.matches(fluid1, fluid2))
}

/// The one input tank a fill reaches.
const FIRST: &[usize] = &[0];
/// The second input tank alone.
const SECOND: &[usize] = &[1];
/// Both input tanks, in upstream's try order.
const BOTH: &[usize] = &[0, 1];
/// No tank takes the fluid.
const NOTHING: &[usize] = &[];

/// `MixerFluidHandler.fill`'s routing: the input tank indices a fill tries, in
/// order, for the fluid already held in each input tank. Empty when no carried
/// recipe accepts the fluid.
#[must_use]
pub fn fill_order(held1: Option<&str>, held2: Option<&str>, fluid: &str) -> &'static [usize] {
    // `isFluidAccepted`: some carried recipe names this fluid as an ingredient.
    let accepted = RECIPES
        .iter()
        .any(|recipe| recipe.input1.matches(fluid) || recipe.input2.matches(fluid));
    if !accepted {
        return NOTHING;
    }
    match (held1, held2) {
        // Both empty: the first tank.
        (None, None) => FIRST,
        // Only the second holds a fluid: top up the same one there, else the
        // compatible one in the first tank.
        (None, Some(held)) => {
            if held == fluid {
                SECOND
            } else if pairs(fluid, held) {
                FIRST
            } else {
                NOTHING
            }
        }
        // Only the first holds a fluid: the mirror image.
        (Some(held), None) => {
            if held == fluid {
                FIRST
            } else if pairs(fluid, held) {
                SECOND
            } else {
                NOTHING
            }
        }
        // Both occupied: upstream tries the first tank, then the second.
        (Some(_), Some(_)) => BOTH,
    }
}

/// The mixer's saved working state: the crafting progress and the fractional
/// air spent (upstream's `craftingProgress` and `airUsed` fields).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// Progress in hundredths of a tick's worth of work.
    pub progress: f32,
    /// Air accrued but not yet spent (a whole mL leaves when it passes 1).
    pub air_usage: f32,
}

/// What one mixer tick did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    /// The progress carried to the next tick.
    pub progress: f32,
    /// The air carry to the next tick.
    pub air_usage: f32,
    /// Whole mL this tick adds to the handler (negative: it spends).
    pub air: i32,
    /// Whether the tick advanced the progress (`didWork`).
    pub did_work: bool,
    /// Whether a batch completed: the glue drains the inputs and makes the outputs.
    pub completed: bool,
}

/// One server tick of the recipe logic (`FluidMixerBlockEntity.tickServer`'s
/// progress branch).
///
/// `pressure` is the handler's pressure this tick, `inputs_ok` whether both
/// tanks hold what the recipe asks (upstream's `takeInputIngredients(SIMULATE)`),
/// and `output_fits` whether the output tank and slot can take the whole batch.
#[must_use]
pub fn tick(
    recipe: &Recipe,
    state: State,
    pressure: f32,
    inputs_ok: bool,
    output_fits: bool,
) -> Tick {
    let mut out = Tick {
        progress: state.progress,
        air_usage: state.air_usage,
        air: 0,
        did_work: false,
        completed: false,
    };
    if state.progress < recipe.max_progress() {
        if pressure >= recipe.pressure && inputs_ok {
            out.progress += 100.0 * (1.0 + (pressure - recipe.pressure).min(MAX_SPEED_UP));
            out.did_work = true;
            out.air_usage += AIR_PER_BAR * pressure;
            // Upstream tests `> 1f`: exactly one mL stays as the carry.
            if out.air_usage > 1.0 {
                let whole = out.air_usage as i32;
                out.air = -whole;
                out.air_usage -= whole as f32;
            }
        }
    } else if output_fits && inputs_ok {
        // No pressure check and no air here: upstream's else branch has neither.
        out.progress -= recipe.max_progress();
        out.completed = true;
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
        assert_eq!(RECIPES.len(), 2, "the jar carries 2 fluid-mixer recipes");
        assert_eq!(
            RECIPES[0].id, "pneumaticcraft:fluid_mixer/biodiesel",
            "the table is in resource-path order"
        );
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        assert_eq!(
            biodiesel.input1,
            FluidInput::Tag("c:plantoil", &["pneumaticcraft:vegetable_oil"]),
            "25 mB of c:plantoil, whose carried member is pneumaticcraft:vegetable_oil"
        );
        assert_eq!(biodiesel.amount1, 25);
        assert_eq!(
            biodiesel.input2,
            FluidInput::Tag("c:ethanol", &["pneumaticcraft:ethanol"])
        );
        assert_eq!(biodiesel.amount2, 25);
        assert_eq!(
            biodiesel.output_fluid,
            Some(("pneumaticcraft:biodiesel", 50))
        );
        assert_eq!(biodiesel.output_item, Some(("pneumaticcraft:glycerol", 1)));
        assert_eq!(biodiesel.pressure, 2.0);
        assert_eq!(biodiesel.time, 300);
        let obsidian = recipe("pneumaticcraft:fluid_mixer/mix_obsidian");
        assert_eq!(obsidian.input1, FluidInput::Id("minecraft:water"));
        assert_eq!(obsidian.amount1, 1_000);
        assert_eq!(obsidian.input2, FluidInput::Id("minecraft:lava"));
        assert_eq!(obsidian.amount2, 1_000);
        assert_eq!(obsidian.output_fluid, None, "an item-only recipe");
        assert_eq!(obsidian.output_item, Some(("minecraft:obsidian", 1)));
        assert_eq!(obsidian.pressure, 0.5);
        assert_eq!(obsidian.time, 40);
        assert_eq!(biodiesel.max_progress(), 30_000.0, "300 ticks x 100");
        assert_eq!(obsidian.max_progress(), 4_000.0, "40 ticks x 100");
    }

    #[test]
    fn a_pair_matches_either_order() {
        assert!(pairs(
            "pneumaticcraft:vegetable_oil",
            "pneumaticcraft:ethanol"
        ));
        assert!(pairs(
            "pneumaticcraft:ethanol",
            "pneumaticcraft:vegetable_oil"
        ));
        assert!(pairs("minecraft:water", "minecraft:lava"));
        assert!(!pairs("minecraft:water", "pneumaticcraft:ethanol"));
        assert!(!pairs("minecraft:water", "minecraft:water"));
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        assert_eq!(
            biodiesel.input_amounts("pneumaticcraft:ethanol", "pneumaticcraft:vegetable_oil"),
            Some((25, 25)),
            "the amount follows the fluid that matched each ingredient"
        );
        assert_eq!(
            biodiesel.input_amounts("pneumaticcraft:ethanol", "minecraft:lava"),
            None
        );
        assert_eq!(
            find_recipe("pneumaticcraft:vegetable_oil", "pneumaticcraft:ethanol")
                .map(|recipe| recipe.id),
            Some("pneumaticcraft:fluid_mixer/biodiesel")
        );
        assert_eq!(
            find_recipe("minecraft:lava", "minecraft:water").map(|recipe| recipe.id),
            Some("pneumaticcraft:fluid_mixer/mix_obsidian"),
            "the tank order does not matter"
        );
        assert_eq!(find_recipe("minecraft:water", "minecraft:stone"), None);
    }

    #[test]
    fn a_fill_routes_like_upstream() {
        // Both empty: the first tank.
        assert_eq!(fill_order(None, None, "minecraft:water"), &[0]);
        // A fluid no recipe accepts goes nowhere.
        assert!(fill_order(None, None, "pneumaticcraft:biodiesel").is_empty());
        // One tank holding the same fluid: that tank.
        assert_eq!(
            fill_order(Some("minecraft:water"), None, "minecraft:water"),
            &[0]
        );
        // One tank holding its partner: the other tank.
        assert_eq!(
            fill_order(Some("minecraft:water"), None, "minecraft:lava"),
            &[1]
        );
        assert_eq!(
            fill_order(None, Some("minecraft:lava"), "minecraft:water"),
            &[0]
        );
        // One tank holding an unrelated fluid: refused.
        assert!(fill_order(Some("minecraft:water"), None, "pneumaticcraft:ethanol").is_empty());
        // Both tanks: the first, then the second.
        assert_eq!(
            fill_order(
                Some("minecraft:water"),
                Some("minecraft:lava"),
                "minecraft:water"
            ),
            &[0, 1]
        );
    }

    #[test]
    fn pressure_sets_the_progress_rate() {
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        let state = State::default();
        let slow = tick(biodiesel, state, 1.0, true, true);
        assert_eq!(slow.progress, 0.0, "below the required pressure, no work");
        assert!(!slow.did_work);
        let at_floor = tick(biodiesel, state, 2.0, true, true);
        assert_eq!(at_floor.progress, 100.0, "at the floor, one unit a tick");
        assert!(at_floor.did_work);
        let boosted = tick(biodiesel, state, 3.0, true, true);
        assert_eq!(boosted.progress, 200.0, "100 * (1 + 1)");
        let capped = tick(biodiesel, state, 4.0, true, true);
        assert_eq!(capped.progress, 250.0, "the boost caps at 1.5");
    }

    #[test]
    fn air_is_used_per_bar() {
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        // At 2 bar: 5 mL a tick, so the first tick spends the whole 5...
        let first = tick(biodiesel, State::default(), 2.0, true, true);
        assert_eq!(first.air_usage, 0.0, "5 accrued, 5 spent, nothing carried");
        assert_eq!(first.air, -5);
        // A carry of 0.5 plus 5 spends 5 and keeps 0.5.
        let carried = tick(
            biodiesel,
            State {
                progress: 0.0,
                air_usage: 0.5,
            },
            2.0,
            true,
            true,
        );
        assert_eq!(carried.air, -5);
        assert!((carried.air_usage - 0.5).abs() < 1e-6);
        // At the obsidian recipe's 0.5 bar floor 1.25 mL accrues: one whole mL leaves,
        // 0.25 stays as the carry.
        let obsidian = recipe("pneumaticcraft:fluid_mixer/mix_obsidian");
        let tiny = tick(obsidian, State::default(), 0.5, true, true);
        assert_eq!(tiny.air, -1);
        assert!((tiny.air_usage - 0.25).abs() < 1e-6);
    }

    #[test]
    fn three_hundred_ticks_reach_the_batch_then_the_next_completes_it() {
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        let mut state = State::default();
        for tick_number in 1..=300 {
            let out = tick(biodiesel, state, 2.0, true, true);
            state.progress = out.progress;
            state.air_usage = out.air_usage;
            assert!(
                !out.completed,
                "tick {tick_number} completed before the progress was full"
            );
        }
        assert_eq!(state.progress, 30_000.0, "300 ticks x 100");
        let last = tick(biodiesel, state, 2.0, true, true);
        assert!(last.completed, "the tick after the full progress completes");
        assert_eq!(last.progress, 0.0);
        assert_eq!(last.air, 0, "the completion branch spends no air");
    }

    #[test]
    fn the_overshoot_carries_into_the_next_batch() {
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        let state = State {
            progress: 29_950.0,
            air_usage: 0.0,
        };
        let over = tick(biodiesel, state, 3.0, true, true);
        assert_eq!(over.progress, 30_150.0, "200 progress over the total");
        assert!(!over.completed, "the increment branch does not complete");
        let carried = State {
            progress: over.progress,
            air_usage: over.air_usage,
        };
        let complete = tick(biodiesel, carried, 3.0, true, true);
        assert!(complete.completed);
        assert_eq!(complete.progress, 150.0, "the overshoot stays");
    }

    #[test]
    fn a_full_output_keeps_the_progress() {
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        let state = State {
            progress: 30_100.0,
            air_usage: 0.0,
        };
        let blocked = tick(biodiesel, state, 3.0, true, false);
        assert!(!blocked.completed);
        assert_eq!(blocked.progress, 30_100.0, "the progress is kept");
        let allowed = tick(biodiesel, state, 3.0, true, true);
        assert!(allowed.completed);
    }

    #[test]
    fn the_completion_branch_needs_no_pressure() {
        // Upstream's else branch tests only the output space and the inputs.
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        let state = State {
            progress: 30_000.0,
            air_usage: 0.0,
        };
        let done = tick(biodiesel, state, 0.0, true, true);
        assert!(done.completed);
        assert_eq!(done.air, 0);
        assert!(!done.did_work, "the completion branch does not set didWork");
    }

    #[test]
    fn the_inputs_gate_the_run() {
        let biodiesel = recipe("pneumaticcraft:fluid_mixer/biodiesel");
        let out = tick(biodiesel, State::default(), 3.0, false, true);
        assert_eq!(out.progress, 0.0);
        assert!(!out.did_work);
        assert_eq!(out.air, 0, "no air is spent without the inputs");
        // The completion branch needs them too: a full progress with no inputs stays.
        let full = State {
            progress: 30_000.0,
            air_usage: 0.0,
        };
        let stuck = tick(biodiesel, full, 3.0, false, true);
        assert!(!stuck.completed);
        assert_eq!(stuck.progress, 30_000.0);
    }
}
