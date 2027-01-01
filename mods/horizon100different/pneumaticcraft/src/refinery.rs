//! Slice 19: the refinery's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `heat.rs` slice 16's,
//! `vortex.rs` slice 17's and `thermal.rs` slice 18's; each slice's pure part is its
//! own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `RefineryControllerBlockEntity`, `RefineryOutputBlockEntity`, `RefineryControllerBlock`,
//! `RefineryOutputBlock`, `RefineryRecipeImpl`, `TemperatureRange`, `PneumaticValues`,
//! read 2026-12-21):
//!
//! * the controller holds one 16,000 mB input tank (`PneumaticValues.NORMAL_TANK_CAPACITY`)
//!   and a heat exchanger; each `refinery_output` stacked above it holds one 16,000 mB
//!   output tank and its own heat exchanger (`MAX_OUTPUTS` = 4);
//! * the controller discovers its outputs: the first `refinery_output` block entity
//!   adjacent to it (never below), then every one stacked upward, so a refinery runs
//!   only with 2 to 4 outputs;
//! * the recipe is the carried one with the most outputs that the stack can hold and
//!   whose input matches the tank: `oil_2` (diesel 4 + lpg 2), `oil_3` (diesel 2 +
//!   kerosene 3 + lpg 2) or `oil_4` (diesel 2 + kerosene 3 + gasoline 3 + lpg 2), each
//!   from 10 mB of `c:crude_oil`, at 373 K or hotter;
//! * a refining step is 20 ticks of work; the heat exchanger's progress is
//!   `((int) T - (min - 30)) / 30`, capped at 5, each tick added to a work timer and
//!   removed from the exchanger as heat, and every whole 20 refines one batch
//!   (all outputs must fit whole, then the input drains 10 mB);
//! * when the output count changes while running, the controller shuffles the tanks'
//!   fluids so each tank holds the fluid its recipe index wants (`redistributeFluids`).

/// The controller's and each output's tank capacity (`PneumaticValues.NORMAL_TANK_CAPACITY`).
pub const TANK_CAPACITY: i32 = 16_000;
/// Up to four output blocks (`RefineryRecipe.MAX_OUTPUTS`).
pub const MAX_OUTPUTS: usize = 4;
/// The carried recipes' temperature floor (`temperature.min` is 373 in every one).
pub const MIN_TEMPERATURE: i32 = 373;
/// `RefineryControllerBlockEntity`: `progress = (temp - (min - 30)) / 30`.
pub const PROGRESS_SPAN: i32 = 30;
/// `Math.min(5, progress)`: the most progress one tick adds.
pub const MAX_PROGRESS: i32 = 5;
/// The work timer's period: `while (workTimer >= 20)` refines one batch.
pub const WORK_PERIOD: i32 = 20;
/// The crude oil the carried `c:crude_oil` tag names
/// (`data/c/tags/fluid/crude_oil.json`: `pneumaticcraft:oil`).
pub const CRUDE_OIL: &str = "pneumaticcraft:oil";

/// One carried refining recipe (`data/pneumaticcraft/recipe/refinery/oil_<n>.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    /// The recipe's id, `pneumaticcraft:refinery/oil_<n>`.
    pub id: &'static str,
    /// The input's amount (`input.amount`, 10 mB in every carried recipe).
    pub input_amount: i32,
    /// The temperature floor (`temperature.min`, 373).
    pub min_temperature: i32,
    /// The outputs in the jar's order: fluid id and amount.
    pub outputs: &'static [(&'static str, i32)],
}

/// The carried recipes with outputs: the jar's `oil_2`, `oil_3` and `oil_4`.
pub const RECIPES: [Recipe; 3] = [
    Recipe {
        id: "pneumaticcraft:refinery/oil_2",
        input_amount: 10,
        min_temperature: MIN_TEMPERATURE,
        outputs: &[("pneumaticcraft:diesel", 4), ("pneumaticcraft:lpg", 2)],
    },
    Recipe {
        id: "pneumaticcraft:refinery/oil_3",
        input_amount: 10,
        min_temperature: MIN_TEMPERATURE,
        outputs: &[
            ("pneumaticcraft:diesel", 2),
            ("pneumaticcraft:kerosene", 3),
            ("pneumaticcraft:lpg", 2),
        ],
    },
    Recipe {
        id: "pneumaticcraft:refinery/oil_4",
        input_amount: 10,
        min_temperature: MIN_TEMPERATURE,
        outputs: &[
            ("pneumaticcraft:diesel", 2),
            ("pneumaticcraft:kerosene", 3),
            ("pneumaticcraft:gasoline", 3),
            ("pneumaticcraft:lpg", 2),
        ],
    },
];

/// Whether a fluid is crude oil: the carried `c:crude_oil` tag's member.
#[must_use]
pub fn is_crude_oil(fluid: &str) -> bool {
    fluid == CRUDE_OIL
}

/// The recipe a controller with `output_count` output blocks runs on a tank holding
/// `amount` of `fluid` (`findApplicableRecipe`): the matching recipe with the most
/// outputs, or `None`.
#[must_use]
pub fn find_recipe(fluid: &str, amount: i32, output_count: usize) -> Option<&'static Recipe> {
    if !is_crude_oil(fluid) {
        return None;
    }
    RECIPES
        .iter()
        .filter(|recipe| recipe.outputs.len() <= output_count && amount >= recipe.input_amount)
        .max_by_key(|recipe| recipe.outputs.len())
}

/// The heat exchanger's progress from its temperature:
/// `max(0, ((int) T - (min - 30)) / 30)`, capped at 5.
#[must_use]
pub fn progress(temperature: f64, min_temperature: i32) -> i32 {
    let truncated = temperature as i32;
    ((truncated - (min_temperature - PROGRESS_SPAN)) / PROGRESS_SPAN).clamp(0, MAX_PROGRESS)
}

/// `TemperatureRange.inRange(double)`: the truncated temperature at or above the floor
/// (the carried recipes have no ceiling below `i32::MAX`).
#[must_use]
pub fn in_range(temperature: f64, min_temperature: i32) -> bool {
    (temperature as i32) >= min_temperature
}

/// One fluid tank: what it holds, how much, and its capacity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tank {
    /// The held fluid's id, or `None` when empty.
    pub fluid: Option<String>,
    /// Millibuckets held.
    pub amount: i32,
    /// Millibuckets it can hold.
    pub capacity: i32,
}

impl Tank {
    /// An empty tank of `capacity`.
    #[must_use]
    pub fn new(capacity: i32) -> Self {
        Self {
            fluid: None,
            amount: 0,
            capacity,
        }
    }

    /// A tank holding `fluid` for `amount` (clamped to `capacity`); an empty tank
    /// names no fluid, as upstream's empty `FluidStack` does.
    #[must_use]
    pub fn of(fluid: Option<String>, amount: i32, capacity: i32) -> Self {
        let amount = amount.clamp(0, capacity);
        Self {
            fluid: if amount > 0 { fluid } else { None },
            amount,
            capacity,
        }
    }

    /// Whether a whole `amount` of `fluid` fits: empty or the same fluid, with room.
    #[must_use]
    pub fn can_accept(&self, fluid: &str, amount: i32) -> bool {
        if amount <= 0 {
            return true;
        }
        let same = self.amount == 0 || self.fluid.as_deref() == Some(fluid);
        same && self.amount.saturating_add(amount) <= self.capacity
    }

    /// Fill up to `amount` of `fluid`; answers what went in.
    pub fn fill(&mut self, fluid: &str, amount: i32) -> i32 {
        if amount <= 0 || !self.can_accept(fluid, 1) {
            return 0;
        }
        let accepted = amount.min(self.capacity - self.amount);
        if accepted > 0 {
            self.fluid = Some(fluid.to_owned());
            self.amount += accepted;
        }
        accepted
    }

    /// Take up to `amount` out; answers what left.
    pub fn drain(&mut self, amount: i32) -> i32 {
        let taken = amount.clamp(0, self.amount);
        self.amount -= taken;
        if self.amount == 0 {
            self.fluid = None;
        }
        taken
    }
}

/// What one controller tick did with the tanks and the work timer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refined {
    /// The work timer carried to the next tick.
    pub work_timer: i32,
    /// The progress this tick added (and the heat the exchanger loses).
    pub progress: i32,
    /// Whether an output tank refused a whole output, so no work ran.
    pub blocked: bool,
}

/// One controller tick's refining (`RefineryControllerBlockEntity.tickServer`'s work
/// branch): simulate every output fill first, then - only in the recipe's temperature
/// range and with a whole input batch - accumulate progress and refine every whole
/// 20 ticks of it.
pub fn refine(
    input: &mut Tank,
    outputs: &mut [Tank; MAX_OUTPUTS],
    output_count: usize,
    recipe: &Recipe,
    temperature: f64,
    work_timer: i32,
) -> Refined {
    let count = output_count.min(recipe.outputs.len()).min(MAX_OUTPUTS);
    let fits = |outputs: &[Tank; MAX_OUTPUTS]| {
        (0..count).all(|index| {
            let (fluid, amount) = recipe.outputs[index];
            outputs[index].can_accept(fluid, amount)
        })
    };
    if !fits(outputs) {
        return Refined {
            work_timer: 0,
            progress: 0,
            blocked: true,
        };
    }
    let mut work_timer = work_timer;
    let mut progress = 0;
    if in_range(temperature, recipe.min_temperature) && input.amount >= recipe.input_amount {
        progress = self::progress(temperature, recipe.min_temperature);
        work_timer += progress;
        while work_timer >= WORK_PERIOD && input.amount >= recipe.input_amount {
            // Upstream does not re-check the room inside the loop; a full tank
            // would take a partial fill and the drained input would be lost.
            if !fits(outputs) {
                break;
            }
            work_timer -= WORK_PERIOD;
            for (index, (fluid, amount)) in recipe.outputs.iter().enumerate().take(count) {
                outputs[index].fill(fluid, *amount);
            }
            input.drain(recipe.input_amount);
        }
    }
    Refined {
        work_timer,
        progress,
        blocked: false,
    }
}

/// `redistributeFluids`: move each output tank's fluid to the tank its recipe index
/// wants, through temporary tanks so two tanks may swap.
pub fn redistribute(
    outputs: &mut [Tank; MAX_OUTPUTS],
    wanted: &[(&str, i32)],
    output_count: usize,
) {
    let count = output_count.min(wanted.len()).min(MAX_OUTPUTS);
    let mut temporary: [Tank; MAX_OUTPUTS] = std::array::from_fn(|_| Tank::new(TANK_CAPACITY));
    for index in 0..count {
        if outputs[index].amount <= 0 {
            continue;
        }
        let Some(fluid) = outputs[index].fluid.clone() else {
            continue;
        };
        if fluid == wanted[index].0 {
            continue;
        }
        if let Some(target) = (0..count).find(|&other| wanted[other].0 == fluid) {
            move_fluid(&mut outputs[index], &mut temporary[target]);
        }
    }
    for index in 0..count {
        move_fluid(&mut temporary[index], &mut outputs[index]);
    }
}

/// Move what a tank holds into another, answering how much moved
/// (`tryMoveFluid`: drain the source's capacity, fill, drain what was taken).
fn move_fluid(from: &mut Tank, to: &mut Tank) -> i32 {
    let Some(fluid) = from.fluid.clone() else {
        return 0;
    };
    let moved = to.fill(&fluid, from.amount);
    from.drain(moved);
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_carried_recipe_table_is_the_jars_own() {
        assert_eq!(
            RECIPES.map(|recipe| recipe.id),
            [
                "pneumaticcraft:refinery/oil_2",
                "pneumaticcraft:refinery/oil_3",
                "pneumaticcraft:refinery/oil_4",
            ],
            "the three carried recipes with outputs, in the jar's output-count order"
        );
        assert_eq!(
            RECIPES.map(|recipe| recipe.outputs.len()),
            [2, 3, 4],
            "oil_2 has two outputs, oil_3 three, oil_4 four"
        );
        assert_eq!(
            RECIPES[0].outputs,
            &[("pneumaticcraft:diesel", 4), ("pneumaticcraft:lpg", 2)],
            "oil_2: diesel 4, lpg 2 from 10 mB"
        );
        assert_eq!(
            RECIPES[1].outputs,
            &[
                ("pneumaticcraft:diesel", 2),
                ("pneumaticcraft:kerosene", 3),
                ("pneumaticcraft:lpg", 2),
            ],
            "oil_3: diesel 2, kerosene 3, lpg 2"
        );
        assert_eq!(
            RECIPES[2].outputs,
            &[
                ("pneumaticcraft:diesel", 2),
                ("pneumaticcraft:kerosene", 3),
                ("pneumaticcraft:gasoline", 3),
                ("pneumaticcraft:lpg", 2),
            ],
            "oil_4: diesel 2, kerosene 3, gasoline 3, lpg 2"
        );
        for recipe in RECIPES {
            assert_eq!(recipe.input_amount, 10, "{}", recipe.id);
            assert_eq!(recipe.min_temperature, 373, "{}", recipe.id);
        }
    }

    #[test]
    fn a_refinery_picks_the_biggest_recipe_its_outputs_can_run() {
        let oil = CRUDE_OIL;
        assert_eq!(find_recipe(oil, 10, 0), None, "no outputs, no recipe");
        assert_eq!(find_recipe(oil, 10, 1), None, "one output cannot run any");
        assert_eq!(
            find_recipe(oil, 10, 2).map(|recipe| recipe.id),
            Some("pneumaticcraft:refinery/oil_2")
        );
        assert_eq!(
            find_recipe(oil, 10, 3).map(|recipe| recipe.id),
            Some("pneumaticcraft:refinery/oil_3")
        );
        assert_eq!(
            find_recipe(oil, 10, 4).map(|recipe| recipe.id),
            Some("pneumaticcraft:refinery/oil_4"),
            "four outputs run the richest recipe"
        );
        assert_eq!(
            find_recipe(oil, 10, 5).map(|recipe| recipe.id),
            Some("pneumaticcraft:refinery/oil_4"),
            "a fifth output changes nothing: the richest recipe is oil_4"
        );
        assert_eq!(
            find_recipe(oil, 9, 4),
            None,
            "a tank under one batch matches nothing (SizedFluidIngredient.test)"
        );
    }

    #[test]
    fn only_the_carried_crude_oil_fits() {
        assert!(is_crude_oil(CRUDE_OIL), "the tag's member is crude oil");
        assert_eq!(CRUDE_OIL, "pneumaticcraft:oil", "the jar's tag value");
        assert!(!is_crude_oil("minecraft:water"), "water is not crude oil");
        assert!(!is_crude_oil("pneumaticcraft:diesel"), "an output is not");
        assert_eq!(find_recipe("minecraft:water", 1_000, 4), None);
    }

    #[test]
    fn progress_needs_the_floor_and_caps_at_five() {
        // 373 K is progress 1: (373 - 343) / 30. The floor itself is in range.
        assert_eq!(progress(373.0, MIN_TEMPERATURE), 1);
        assert_eq!(progress(372.9, MIN_TEMPERATURE), 0, "truncated to 372");
        assert_eq!(progress(402.0, MIN_TEMPERATURE), 1, "59 / 30");
        assert_eq!(progress(403.0, MIN_TEMPERATURE), 2, "60 / 30");
        assert_eq!(progress(600.0, MIN_TEMPERATURE), 5, "capped at 5");
        assert_eq!(progress(100.0, MIN_TEMPERATURE), 0, "never negative");
        assert!(in_range(373.0, MIN_TEMPERATURE));
        assert!(in_range(373.9, MIN_TEMPERATURE), "truncated to 373");
        assert!(!in_range(372.9, MIN_TEMPERATURE));
        assert!(
            in_range(2_000.0, MIN_TEMPERATURE),
            "no ceiling below i32::MAX"
        );
    }

    #[test]
    fn twenty_ticks_of_work_refine_one_batch() {
        let recipe = RECIPES[0];
        let mut input = Tank::of(Some(CRUDE_OIL.to_owned()), 100, TANK_CAPACITY);
        let mut outputs: [Tank; MAX_OUTPUTS] = std::array::from_fn(|_| Tank::new(TANK_CAPACITY));
        // At 373 K progress is 1: one batch after exactly 20 ticks.
        let mut timer = 0;
        for _ in 0..19 {
            timer = refine(&mut input, &mut outputs, 2, &recipe, 373.0, timer).work_timer;
        }
        assert_eq!(timer, 19, "19 ticks of progress 1 is not a batch");
        assert_eq!(input.amount, 100, "nothing refined yet");
        let tick = refine(&mut input, &mut outputs, 2, &recipe, 373.0, timer);
        assert_eq!(tick.work_timer, 0, "the 20th tick spends the timer");
        assert_eq!(tick.progress, 1);
        assert!(!tick.blocked);
        assert_eq!(input.amount, 90, "one batch drains 10 mB");
        assert_eq!(outputs[0].fluid.as_deref(), Some("pneumaticcraft:diesel"));
        assert_eq!(outputs[0].amount, 4);
        assert_eq!(outputs[1].fluid.as_deref(), Some("pneumaticcraft:lpg"));
        assert_eq!(outputs[1].amount, 2);
        assert_eq!(outputs[2].amount, 0, "an unused output stays empty");
        // 600 K is progress 5: four ticks per batch.
        let mut timer = 0;
        for _ in 0..4 {
            timer = refine(&mut input, &mut outputs, 2, &recipe, 600.0, timer).work_timer;
        }
        assert_eq!(
            input.amount, 80,
            "4 ticks at progress 5 refine a second batch"
        );
    }

    #[test]
    fn a_full_output_holds_the_work() {
        let recipe = RECIPES[0];
        let mut input = Tank::of(Some(CRUDE_OIL.to_owned()), 100, TANK_CAPACITY);
        let mut outputs: [Tank; MAX_OUTPUTS] = std::array::from_fn(|_| Tank::new(TANK_CAPACITY));
        outputs[1] = Tank::of(Some("minecraft:water".to_owned()), 16_000, TANK_CAPACITY);
        let tick = refine(&mut input, &mut outputs, 2, &recipe, 600.0, 19);
        assert!(tick.blocked, "the lpg tank holds water, so no step fits");
        assert_eq!(tick.work_timer, 0, "upstream resets the timer when blocked");
        assert_eq!(input.amount, 100, "the input is untouched");
        assert_eq!(outputs[1].fluid.as_deref(), Some("minecraft:water"));
    }

    #[test]
    fn the_recipe_must_be_hot_enough() {
        let recipe = RECIPES[0];
        let mut input = Tank::of(Some(CRUDE_OIL.to_owned()), 100, TANK_CAPACITY);
        let mut outputs: [Tank; MAX_OUTPUTS] = std::array::from_fn(|_| Tank::new(TANK_CAPACITY));
        // Below the floor: no heat is spent, the timer is kept (upstream's else branch
        // resets it only when the simulate or the redstone refuses).
        let tick = refine(&mut input, &mut outputs, 2, &recipe, 372.0, 19);
        assert_eq!(tick.progress, 0);
        assert_eq!(tick.work_timer, 19);
        assert_eq!(input.amount, 100);
        // A tank under one batch is the same: no progress, timer kept.
        let mut small = Tank::of(Some(CRUDE_OIL.to_owned()), 9, TANK_CAPACITY);
        let tick = refine(&mut small, &mut outputs, 2, &recipe, 600.0, 19);
        assert_eq!(tick.progress, 0);
        assert_eq!(tick.work_timer, 19);
        assert_eq!(small.amount, 9);
    }

    #[test]
    fn a_tank_takes_only_the_same_fluid_and_whole_outputs() {
        let mut tank = Tank::new(1_000);
        assert!(tank.can_accept("minecraft:water", 500), "an empty tank");
        assert_eq!(tank.fill("minecraft:water", 500), 500);
        assert_eq!(tank.amount, 500);
        assert_eq!(tank.fluid.as_deref(), Some("minecraft:water"));
        assert!(tank.can_accept("minecraft:water", 500), "exactly its room");
        assert!(
            !tank.can_accept("minecraft:water", 501),
            "one over the room"
        );
        assert!(!tank.can_accept("minecraft:lava", 1), "another fluid");
        assert_eq!(
            tank.fill("minecraft:lava", 100),
            0,
            "a foreign fluid goes nowhere"
        );
        assert_eq!(
            tank.fill("minecraft:water", 600),
            500,
            "fills only the room"
        );
        assert_eq!(tank.amount, 1_000);
        assert_eq!(tank.drain(400), 400);
        assert_eq!(tank.amount, 600);
        assert_eq!(tank.drain(1_000), 600, "drains only what it holds");
        assert_eq!(tank.amount, 0);
        assert_eq!(tank.fluid, None, "an empty tank names no fluid");
    }

    #[test]
    fn redistribution_moves_a_stale_fluid_to_its_wanted_tank() {
        let wanted: &[(&str, i32)] = &[("pneumaticcraft:diesel", 4), ("pneumaticcraft:lpg", 2)];
        let mut tanks: [Tank; MAX_OUTPUTS] = std::array::from_fn(|_| Tank::new(TANK_CAPACITY));
        // The two tanks hold each other's fluid: only temporary tanks can swap them.
        tanks[0] = Tank::of(Some("pneumaticcraft:lpg".to_owned()), 6, TANK_CAPACITY);
        tanks[1] = Tank::of(Some("pneumaticcraft:diesel".to_owned()), 12, TANK_CAPACITY);
        redistribute(&mut tanks, wanted, 2);
        assert_eq!(tanks[0].fluid.as_deref(), Some("pneumaticcraft:diesel"));
        assert_eq!(tanks[0].amount, 12);
        assert_eq!(tanks[1].fluid.as_deref(), Some("pneumaticcraft:lpg"));
        assert_eq!(tanks[1].amount, 6);
        // A fluid no wanted tank names stays where it is.
        let mut tanks: [Tank; MAX_OUTPUTS] = std::array::from_fn(|_| Tank::new(TANK_CAPACITY));
        tanks[0] = Tank::of(Some("minecraft:water".to_owned()), 100, TANK_CAPACITY);
        redistribute(&mut tanks, wanted, 2);
        assert_eq!(tanks[0].fluid.as_deref(), Some("minecraft:water"));
        assert_eq!(tanks[0].amount, 100);
    }
}
