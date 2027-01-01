// Theurgy's accumulation process, as pure data and arithmetic.
//
// The sal ammoniac accumulator (`SalAmmoniacAccumulatorBlockEntity
// .tickServer`) needs no heat (`tickServer(true, hasInput)`): it holds one
// evaporant fluid in a 10-bucket tank (`WaterTank(BUCKET_VOLUME * 10)`) and
// one solute item, and a craft (`AccumulationRecipe.matches` + the crafting
// behaviour's `craft`) drains the recipe's evaporant amount, consumes one
// solute when the recipe names one, and produces the recipe's result fluid
// over 100 ticks. A present solute blocks the solute-less recipe (so water
// plus a crystal takes the crystal recipe, never the plain one).
//
// The topology is upstream's two tanks (0.2.12, correcting 0.2.11's
// recorded one-tank deviation): the result pushes whole into the Sal
// Ammoniac Tank below (2 buckets, any fluid), the evaporant drains from
// the accumulator's own tank, and with no fluid handler below the tick
// does not run at all (`tickServer` returns before the crafting
// behaviour, so progress freezes rather than resetting).
//
// `runtime.rs` stays byte-identical to the retired bundle (the port's
// `AGENTS.md` freeze), so accumulation gets its own pure module and reuses
// `runtime`'s `Ingredient`/`InTag` types, like liquefaction.

use crate::runtime::{InTag, Ingredient};

/// `AccumulationRecipe.DEFAULT_TIME`: the time a recipe that names none takes.
pub const ACCUMULATION_DEFAULT_TIME: u16 = 100;

/// The evaporant fluid both sal ammoniac recipes name (`minecraft:water`).
pub const WATER: &str = "minecraft:water";
/// The result fluid of the two sal ammoniac recipes (`theurgy:sal_ammoniac`).
pub const SAL_AMMONIAC: &str = "theurgy:sal_ammoniac";
/// The result fluid of the crystallized-lava recipe (`minecraft:lava`).
pub const LAVA: &str = "minecraft:lava";
/// The filled water bucket a player clicks into the accumulator.
pub const WATER_BUCKET: &str = "minecraft:water_bucket";
/// The filled lava bucket a player clicks into the accumulator.
pub const LAVA_BUCKET: &str = "minecraft:lava_bucket";
/// The filled sal ammoniac bucket a player clicks into the accumulator.
pub const SAL_BUCKET: &str = "theurgy:sal_ammoniac_bucket";
/// The empty bucket an accumulator click swaps a filled one for, and back.
pub const EMPTY_BUCKET: &str = "minecraft:bucket";

/// `SalAmmoniacAccumulatorBlockEntity`'s `WaterTank(BUCKET_VOLUME * 10)`.
pub const ACCUMULATOR_TANK_CAPACITY_MB: u32 = 10_000;
/// `SalAmmoniacTankBlockEntity`'s `Tank(BUCKET_VOLUME * 2)`: the output tank
/// the accumulator stands on, holding any one fluid.
pub const SAL_AMMONIAC_TANK_CAPACITY_MB: u32 = 2_000;

/// The fluid capability below the accumulator (`getOutputTank` upstream asks
/// the block below for its fluid handler; `Missing` is that answer being
/// absent, which upstream's tick treats as "do not tick at all").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputTank<'a> {
    /// No fluid handler below: the accumulator never ticks or progresses.
    Missing,
    /// A handler below: what its first tank holds, and its capacity.
    Present {
        contents: Option<(&'a str, u32)>,
        capacity_mb: u32,
    },
}

impl OutputTank<'_> {
    /// Whether the whole result fits (`canCraft` simulates the fill and
    /// requires the entire amount accepted).
    #[must_use]
    pub fn accepts(&self, result: &str, result_mb: u32) -> bool {
        match self {
            OutputTank::Missing => false,
            OutputTank::Present {
                contents,
                capacity_mb,
            } => match contents {
                None => result_mb <= *capacity_mb,
                Some((fluid, mb)) => {
                    *fluid == result && mb.saturating_add(result_mb) <= *capacity_mb
                }
            },
        }
    }
}

/// The output tank after pushing `recipe`'s whole result into it: `None`
/// when the tank below will not take the whole amount (or is absent).
#[must_use]
pub fn pushed_tank(
    recipe: &AccumulationRecipe,
    output: &OutputTank<'_>,
) -> Option<(&'static str, u32)> {
    if !output.accepts(recipe.result, recipe.result_mb) {
        return None;
    }
    match output {
        OutputTank::Missing => None,
        OutputTank::Present { contents, .. } => Some(match contents {
            None => (recipe.result, recipe.result_mb),
            Some((_, mb)) => (recipe.result, mb + recipe.result_mb),
        }),
    }
}

/// The accumulator's own tank after a craft: the evaporant drained, nothing
/// added (the result went below). A recipe naming no evaporant leaves the
/// tank as it was. Callers only ask on a matched craft, so the evaporant
/// always covers; anything else is left untouched defensively.
#[must_use]
pub fn drained_evaporant<'a>(
    recipe: &AccumulationRecipe,
    fluid: Option<(&'a str, u32)>,
) -> Option<(&'a str, u32)> {
    let (held, held_mb) = fluid?;
    if held_mb == 0 {
        return None;
    }
    match recipe.evaporant {
        None => fluid,
        Some((evaporant_fluid, evaporant_mb)) => {
            if held != evaporant_fluid || held_mb < evaporant_mb {
                return fluid;
            }
            let left_mb = held_mb - evaporant_mb;
            (left_mb > 0).then_some((held, left_mb))
        }
    }
}

/// What a click on the Sal Ammoniac Tank may do (`OneTankFluidHandlerBehaviour`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TankBucketMove {
    /// A filled bucket goes in whole. Carries that fluid's id.
    Fill(&'static str),
    /// An empty bucket draws one whole bucket out. Carries the tank fluid.
    Drain(&'static str),
    /// Sneak with an empty hand: the whole tank drains away.
    VoidAll,
    /// Nothing moves whole.
    Refused,
}

/// Decide a tank click from the held item (or empty hand), the sneak flag and
/// the tank alone. The tank validates any fluid (`e -> true` upstream).
/// Sneak with an empty hand voids the tank; sneak with a held bucket still
/// transfers whole, as upstream's order (void branch first, empty hand only).
#[must_use]
pub fn tank_click_move(
    held_item: Option<&str>,
    sneaking: bool,
    tank: Option<(&str, u32)>,
) -> TankBucketMove {
    let Some(held) = held_item else {
        return if sneaking && tank.is_some_and(|(_, mb)| mb > 0) {
            TankBucketMove::VoidAll
        } else {
            TankBucketMove::Refused
        };
    };
    if held == EMPTY_BUCKET {
        return match tank {
            Some((fluid, mb)) if mb >= BUCKET_MB => match fluid {
                WATER => TankBucketMove::Drain(WATER),
                LAVA => TankBucketMove::Drain(LAVA),
                SAL_AMMONIAC => TankBucketMove::Drain(SAL_AMMONIAC),
                _ => TankBucketMove::Refused,
            },
            _ => TankBucketMove::Refused,
        };
    }
    let fluid = if held == WATER_BUCKET {
        WATER
    } else if held == LAVA_BUCKET {
        LAVA
    } else if held == SAL_BUCKET {
        SAL_AMMONIAC
    } else {
        return TankBucketMove::Refused;
    };
    match tank {
        None => TankBucketMove::Fill(fluid),
        Some((held_fluid, mb))
            if held_fluid == fluid
                && mb.saturating_add(BUCKET_MB) <= SAL_AMMONIAC_TANK_CAPACITY_MB =>
        {
            TankBucketMove::Fill(fluid)
        }
        _ => TankBucketMove::Refused,
    }
}
/// One bucket of fluid, in millibuckets (`FluidType.BUCKET_VOLUME`).
pub const BUCKET_MB: u32 = 1000;

/// One `theurgy:accumulation` recipe: an optional evaporant (fluid id and
/// millibuckets drained on the craft), an optional solute (one item
/// consumed), a result fluid and amount, over `time` ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccumulationRecipe {
    pub evaporant: Option<(&'static str, u32)>,
    pub solute: Option<Ingredient>,
    pub result: &'static str,
    pub result_mb: u32,
    pub time: u16,
}

// BEGIN GENERATED ACCUMULATION RECIPES (tools/gen_recipes.py)

/// Every `theurgy:accumulation` recipe the jar ships, from
/// `data/theurgy/recipe/accumulation/*.json` (4 files, all `time: 100`).
#[rustfmt::skip]
pub static ACCUMULATION_RECIPES: &[AccumulationRecipe] = &[
    AccumulationRecipe { evaporant: None, solute: Some(Ingredient::Item("theurgy:crystallized_lava")), result: "minecraft:lava", result_mb: 1000, time: 100 }, // lava_from_crystallized_lava.json
    AccumulationRecipe { evaporant: Some(("minecraft:water", 1000)), solute: None, result: "theurgy:sal_ammoniac", result_mb: 100, time: 100 }, // sal_ammoniac_from_water.json
    AccumulationRecipe { evaporant: Some(("minecraft:water", 1000)), solute: Some(Ingredient::Tag("c:gems/sal_ammoniac")), result: "theurgy:sal_ammoniac", result_mb: 1000, time: 100 }, // sal_ammoniac_from_water_and_sal_ammoniac_crystal.json
    AccumulationRecipe { evaporant: None, solute: Some(Ingredient::Item("theurgy:crystallized_water")), result: "minecraft:water", result_mb: 1000, time: 100 }, // water_from_crystallized_water.json
];
// END GENERATED ACCUMULATION RECIPES

/// An ingredient's jar name: its item id, or its tag id without the `#`.
#[must_use]
pub fn ingredient_name(ingredient: &Ingredient) -> &'static str {
    match ingredient {
        Ingredient::Item(item) => item,
        Ingredient::Tag(tag) => tag,
    }
}

/// The first accumulation recipe whose solute the item is, for
/// `/theurgy recipe` (the accumulator itself also needs its evaporant).
#[must_use]
pub fn recipe_for_accumulation_item(
    item: &str,
    in_tag: InTag<'_>,
) -> Option<&'static AccumulationRecipe> {
    ACCUMULATION_RECIPES.iter().find(|recipe| {
        recipe
            .solute
            .is_some_and(|solute| solute.accepts(item, in_tag))
    })
}

/// The recipe the accumulator's current contents match, as
/// `AccumulationRecipe.matches` decides: the evaporant covers (or the
/// recipe names none — any tank fluid then passes), and the solute slot
/// is empty exactly when the recipe names no solute, or holds an
/// accepted solute when it does. Whether the result fits is the output
/// tank below's question (`canCraft`), not this match's.
#[must_use]
pub fn matching_recipe(
    fluid: Option<(&str, u32)>,
    solute: Option<&str>,
    in_tag: InTag<'_>,
) -> Option<&'static AccumulationRecipe> {
    ACCUMULATION_RECIPES.iter().find(|recipe| {
        let evaporant_ok = match recipe.evaporant {
            None => true,
            Some((fluid_id, mb)) => {
                fluid.is_some_and(|(held, held_mb)| held == fluid_id && held_mb >= mb)
            }
        };
        let solute_ok = match recipe.solute {
            None => solute.is_none(),
            Some(solute_ingredient) => {
                solute.is_some_and(|item| solute_ingredient.accepts(item, in_tag))
            }
        };
        evaporant_ok && solute_ok
    })
}

/// What a bucket click on the accumulator may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccBucketMove {
    /// A filled bucket goes in whole. Carries that fluid's id.
    Fill(&'static str),
    /// An empty bucket draws one whole bucket out. Carries the tank fluid.
    Drain(&'static str),
    /// Nothing moves whole.
    Refused,
}

/// Decide a bucket click from the held item id and the tank alone. Water
/// is the evaporant the tank validates (upstream's `canProcess`); a filled
/// bucket of the fluid already in the tank tops it up; an empty bucket
/// draws any whole bucket of the tank fluid back out.
#[must_use]
pub fn accumulator_bucket_move(held_item: &str, tank: Option<(&str, u32)>) -> AccBucketMove {
    if held_item == EMPTY_BUCKET {
        return match tank {
            Some((fluid, mb)) if mb >= BUCKET_MB => {
                if fluid == WATER {
                    AccBucketMove::Drain(WATER)
                } else if fluid == SAL_AMMONIAC {
                    AccBucketMove::Drain(SAL_AMMONIAC)
                } else if fluid == LAVA {
                    AccBucketMove::Drain(LAVA)
                } else {
                    AccBucketMove::Refused
                }
            }
            _ => AccBucketMove::Refused,
        };
    }
    let fluid = if held_item == WATER_BUCKET {
        WATER
    } else if held_item == LAVA_BUCKET {
        LAVA
    } else if held_item == SAL_BUCKET {
        SAL_AMMONIAC
    } else {
        return AccBucketMove::Refused;
    };
    match tank {
        None => {
            if fluid == WATER {
                AccBucketMove::Fill(fluid)
            } else {
                AccBucketMove::Refused
            }
        }
        Some((held, mb))
            if held == fluid && mb.saturating_add(BUCKET_MB) <= ACCUMULATOR_TANK_CAPACITY_MB =>
        {
            AccBucketMove::Fill(fluid)
        }
        _ => AccBucketMove::Refused,
    }
}

/// What one server tick of the accumulator did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccStep {
    /// No output tank below: upstream returns before ticking, so progress
    /// is neither advanced nor reset — it freezes where it was.
    Frozen,
    /// No progress this tick (no matching recipe, thin evaporant, or the
    /// result does not fit the output tank below).
    Stopped,
    /// Progress advanced but the recipe has not finished.
    Working,
    /// The recipe finished: push its whole result below, consume one
    /// solute when it names one, and drain its evaporant.
    Craft { recipe: &'static AccumulationRecipe },
}

/// The accumulator's persisted counters, as the crafting behaviour saves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accumulator {
    pub progress: u16,
    pub total: u16,
}

impl Accumulator {
    /// A fresh accumulator: no progress, the default accumulation time.
    #[must_use]
    pub fn new() -> Self {
        Accumulator {
            progress: 0,
            total: ACCUMULATION_DEFAULT_TIME,
        }
    }

    /// One server tick, upstream's order: no output tank below returns
    /// before anything (`Frozen`, progress kept); then progress only
    /// advances on a matching recipe whose whole result the output
    /// accepts (`canCraft`); anything else resets it to 0
    /// (`stopProcessing`).
    pub fn tick(
        &mut self,
        fluid: Option<(&str, u32)>,
        solute: Option<&str>,
        in_tag: InTag<'_>,
        output: OutputTank<'_>,
    ) -> AccStep {
        if matches!(output, OutputTank::Missing) {
            return AccStep::Frozen;
        }
        let Some(recipe) = matching_recipe(fluid, solute, in_tag) else {
            self.progress = 0;
            return AccStep::Stopped;
        };
        if !output.accepts(recipe.result, recipe.result_mb) {
            self.progress = 0;
            return AccStep::Stopped;
        }
        self.total = recipe.time;
        self.progress = self.progress.saturating_add(1);
        if self.progress < self.total {
            return AccStep::Working;
        }
        self.progress = 0;
        AccStep::Craft { recipe }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_tag(item: &str, tag: &str) -> bool {
        item == "theurgy:sal_ammoniac_crystal" && tag == "c:gems/sal_ammoniac"
    }

    #[test]
    fn the_table_is_the_jars_four_recipes() {
        assert_eq!(
            ACCUMULATION_RECIPES.len(),
            4,
            "the jar ships 4 accumulation recipes"
        );
        assert!(ACCUMULATION_RECIPES.iter().all(|recipe| recipe.time == 100));
    }

    #[test]
    fn water_alone_makes_100_mb_of_sal_ammoniac() {
        let recipe = matching_recipe(Some((WATER, 1000)), None, &in_tag)
            .expect("water with no solute matches");
        assert_eq!(recipe.result, SAL_AMMONIAC);
        assert_eq!(recipe.result_mb, 100);
        assert_eq!(recipe.evaporant, Some((WATER, 1000)));
        assert_eq!(recipe.solute, None);
    }

    #[test]
    fn water_and_a_crystal_make_1000_mb_of_sal_ammoniac() {
        let recipe = matching_recipe(
            Some((WATER, 1000)),
            Some("theurgy:sal_ammoniac_crystal"),
            &in_tag,
        )
        .expect("water plus a sal ammoniac crystal matches");
        assert_eq!(recipe.result, SAL_AMMONIAC);
        assert_eq!(recipe.result_mb, 1000);
        assert_eq!(recipe.solute, Some(Ingredient::Tag("c:gems/sal_ammoniac")));
    }

    #[test]
    fn crystallized_solutes_make_their_fluid_with_no_evaporant() {
        let water = matching_recipe(None, Some("theurgy:crystallized_water"), &in_tag)
            .expect("crystallized water matches dry");
        assert_eq!((water.result, water.result_mb), (WATER, 1000));
        assert_eq!(water.evaporant, None);
        let lava = matching_recipe(None, Some("theurgy:crystallized_lava"), &in_tag)
            .expect("crystallized lava matches dry");
        assert_eq!((lava.result, lava.result_mb), (LAVA, 1000));
    }

    #[test]
    fn dry_and_wrong_contents_never_match() {
        // The dry control: a crystal with no evaporant water does nothing.
        assert_eq!(
            matching_recipe(None, Some("theurgy:sal_ammoniac_crystal"), &in_tag),
            None
        );
        assert_eq!(matching_recipe(None, None, &in_tag), None);
        assert_eq!(
            matching_recipe(Some((WATER, 999)), None, &in_tag),
            None,
            "thin water never covers the evaporant"
        );
        assert_eq!(
            matching_recipe(Some((WATER, 1000)), Some("minecraft:dirt"), &in_tag),
            None,
            "a wrong solute blocks every recipe"
        );
    }

    #[test]
    fn a_present_solute_blocks_the_solute_less_recipe() {
        // Water holding crystallized water takes that recipe (result adds
        // water to water), never the plain sal ammoniac one.
        let recipe = matching_recipe(
            Some((WATER, 1000)),
            Some("theurgy:crystallized_water"),
            &in_tag,
        )
        .expect("crystallized water in water matches");
        assert_eq!(recipe.result, WATER);
    }

    fn empty_output() -> OutputTank<'static> {
        OutputTank::Present {
            contents: None,
            capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
        }
    }

    #[test]
    fn the_evaporant_drains_and_the_result_pushes_below() {
        let plain = matching_recipe(Some((WATER, 1000)), None, &in_tag).unwrap();
        assert_eq!(
            drained_evaporant(plain, Some((WATER, 1000))),
            None,
            "1000 mB of water evaporates away entirely"
        );
        assert_eq!(
            drained_evaporant(plain, Some((WATER, 2500))),
            Some((WATER, 1500)),
            "only the recipe's evaporant amount drains"
        );
        let crystal = matching_recipe(
            Some((WATER, 1000)),
            Some("theurgy:sal_ammoniac_crystal"),
            &in_tag,
        )
        .unwrap();
        assert_eq!(drained_evaporant(crystal, Some((WATER, 1000))), None);
        assert_eq!(
            pushed_tank(crystal, &empty_output()),
            Some((SAL_AMMONIAC, 1000)),
            "the whole 1000 mB result lands in the empty tank below"
        );
        assert_eq!(
            pushed_tank(
                crystal,
                &OutputTank::Present {
                    contents: Some((SAL_AMMONIAC, 1000)),
                    capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
                },
            ),
            Some((SAL_AMMONIAC, 2000)),
            "the same fluid tops the tank up to its 2-bucket capacity"
        );
        assert_eq!(
            pushed_tank(
                crystal,
                &OutputTank::Present {
                    contents: Some((SAL_AMMONIAC, 1001)),
                    capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
                },
            ),
            None,
            "999 mB of room refuses the whole 1000 mB result"
        );
        assert_eq!(
            pushed_tank(
                crystal,
                &OutputTank::Present {
                    contents: Some((LAVA, 1000)),
                    capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
                },
            ),
            None,
            "a foreign fluid below refuses the push"
        );
        assert_eq!(
            pushed_tank(plain, &OutputTank::Missing),
            None,
            "no tank below, nowhere to push"
        );
        // A solute-only recipe names no evaporant, so the accumulator's own
        // tank fluid (whatever it holds) is untouched by the craft.
        let lava = matching_recipe(None, Some("theurgy:crystallized_lava"), &in_tag).unwrap();
        assert_eq!(
            drained_evaporant(lava, Some((WATER, 1000))),
            Some((WATER, 1000))
        );
        assert_eq!(
            matching_recipe(
                Some((WATER, 1000)),
                Some("theurgy:crystallized_lava"),
                &in_tag
            ),
            Some(lava),
            "matches() upstream: no evaporant named, any tank fluid passes"
        );
    }

    #[test]
    fn no_output_tank_freezes_progress() {
        // Upstream `tickServer` returns before the crafting behaviour runs
        // when no fluid handler stands below: progress neither advances
        // nor resets — it resumes where it froze once a tank arrives.
        let mut acc = Accumulator::new();
        for _ in 0..50 {
            assert_eq!(
                acc.tick(
                    Some((WATER, 1000)),
                    Some("theurgy:sal_ammoniac_crystal"),
                    &in_tag,
                    empty_output(),
                ),
                AccStep::Working
            );
        }
        assert_eq!(acc.progress, 50);
        for _ in 0..120 {
            assert_eq!(
                acc.tick(
                    Some((WATER, 1000)),
                    Some("theurgy:sal_ammoniac_crystal"),
                    &in_tag,
                    OutputTank::Missing,
                ),
                AccStep::Frozen,
                "no tank below: the tick does not run at all"
            );
        }
        assert_eq!(acc.progress, 50, "frozen, not reset");
        for _ in 0..49 {
            assert_eq!(
                acc.tick(
                    Some((WATER, 1000)),
                    Some("theurgy:sal_ammoniac_crystal"),
                    &in_tag,
                    empty_output(),
                ),
                AccStep::Working
            );
        }
        assert!(matches!(
            acc.tick(
                Some((WATER, 1000)),
                Some("theurgy:sal_ammoniac_crystal"),
                &in_tag,
                empty_output(),
            ),
            AccStep::Craft { .. }
        ));
    }

    #[test]
    fn a_full_or_foreign_output_tank_stops_progress() {
        // `canCraft` simulates the fill below every tick: progress only
        // advances while the output accepts the whole result, and stops
        // (resets) the tick it no longer does.
        let crystal = Some("theurgy:sal_ammoniac_crystal");
        let mut acc = Accumulator::new();
        for _ in 0..10 {
            acc.tick(Some((WATER, 1000)), crystal, &in_tag, empty_output());
        }
        assert_eq!(acc.progress, 10);
        let nearly_full = OutputTank::Present {
            contents: Some((SAL_AMMONIAC, 1500)),
            capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
        };
        assert_eq!(
            acc.tick(Some((WATER, 1000)), crystal, &in_tag, nearly_full),
            AccStep::Stopped,
            "500 mB of room refuses a 1000 mB result"
        );
        assert_eq!(acc.progress, 0, "stopProcessing resets");
        let foreign = OutputTank::Present {
            contents: Some((LAVA, 1000)),
            capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
        };
        assert_eq!(
            acc.tick(Some((WATER, 1000)), None, &in_tag, foreign),
            AccStep::Stopped,
            "even the 100 mB plain result cannot join lava below"
        );
        assert_eq!(acc.progress, 0);
        // Exactly-full acceptance counts: 1000 held + 1000 result = 2000.
        let exact = OutputTank::Present {
            contents: Some((SAL_AMMONIAC, 1000)),
            capacity_mb: SAL_AMMONIAC_TANK_CAPACITY_MB,
        };
        assert_eq!(
            acc.tick(Some((WATER, 1000)), crystal, &in_tag, exact),
            AccStep::Working
        );
    }

    #[test]
    fn the_tank_takes_whole_buckets_of_any_fluid() {
        // The tank's validator is `e -> true` upstream: any fluid fills it,
        // one whole bucket or nothing, into its 2000 mB.
        assert_eq!(
            tank_click_move(Some(WATER_BUCKET), false, None),
            TankBucketMove::Fill(WATER)
        );
        assert_eq!(
            tank_click_move(Some(LAVA_BUCKET), false, None),
            TankBucketMove::Fill(LAVA),
            "lava fills the tank too, unlike the accumulator's evaporant"
        );
        assert_eq!(
            tank_click_move(Some(SAL_BUCKET), false, Some((SAL_AMMONIAC, 1000))),
            TankBucketMove::Fill(SAL_AMMONIAC)
        );
        assert_eq!(
            tank_click_move(Some(WATER_BUCKET), false, Some((SAL_AMMONIAC, 1000))),
            TankBucketMove::Refused,
            "a foreign fluid already inside refuses the fill"
        );
        assert_eq!(
            tank_click_move(Some(WATER_BUCKET), false, Some((WATER, 1500))),
            TankBucketMove::Refused,
            "no room for a whole bucket"
        );
        assert_eq!(
            tank_click_move(Some(EMPTY_BUCKET), false, Some((SAL_AMMONIAC, 1000))),
            TankBucketMove::Drain(SAL_AMMONIAC)
        );
        assert_eq!(
            tank_click_move(Some(EMPTY_BUCKET), false, Some((SAL_AMMONIAC, 100))),
            TankBucketMove::Refused,
            "a part bucket cannot be drawn"
        );
        assert_eq!(
            tank_click_move(Some("minecraft:stone"), false, None),
            TankBucketMove::Refused
        );
        // Sneak with an empty hand voids the tank (`OneTankFluidHandlerBehaviour`);
        // a held bucket still transfers normally while sneaking.
        assert_eq!(
            tank_click_move(None, true, Some((SAL_AMMONIAC, 1500))),
            TankBucketMove::VoidAll
        );
        assert_eq!(
            tank_click_move(Some(WATER_BUCKET), true, None),
            TankBucketMove::Fill(WATER)
        );
        assert_eq!(
            tank_click_move(None, false, Some((WATER, 1000))),
            TankBucketMove::Refused,
            "an empty hand does nothing to the tank"
        );
    }

    #[test]
    fn dry_ticks_never_progress_and_a_wet_craft_takes_100_ticks() {
        let mut acc = Accumulator::new();
        for _ in 0..150 {
            assert_eq!(
                acc.tick(
                    None,
                    Some("theurgy:sal_ammoniac_crystal"),
                    &in_tag,
                    empty_output()
                ),
                AccStep::Stopped
            );
        }
        assert_eq!(acc.progress, 0, "the dry control stays at progress 0");
        for _ in 0..99 {
            assert_eq!(
                acc.tick(
                    Some((WATER, 1000)),
                    Some("theurgy:sal_ammoniac_crystal"),
                    &in_tag,
                    empty_output(),
                ),
                AccStep::Working
            );
        }
        assert!(matches!(
            acc.tick(
                Some((WATER, 1000)),
                Some("theurgy:sal_ammoniac_crystal"),
                &in_tag,
                empty_output(),
            ),
            AccStep::Craft { .. }
        ));
        assert_eq!(acc.progress, 0, "progress resets after the craft");
    }

    #[test]
    fn bucket_moves_are_whole_buckets() {
        assert_eq!(
            accumulator_bucket_move(WATER_BUCKET, None),
            AccBucketMove::Fill(WATER)
        );
        assert_eq!(
            accumulator_bucket_move(WATER_BUCKET, Some((WATER, 9000))),
            AccBucketMove::Fill(WATER)
        );
        assert_eq!(
            accumulator_bucket_move(WATER_BUCKET, Some((WATER, 9500))),
            AccBucketMove::Refused,
            "no room for a whole bucket"
        );
        assert_eq!(
            accumulator_bucket_move(LAVA_BUCKET, None),
            AccBucketMove::Refused,
            "the tank validates the evaporant, water"
        );
        assert_eq!(
            accumulator_bucket_move(EMPTY_BUCKET, Some((SAL_AMMONIAC, 1000))),
            AccBucketMove::Drain(SAL_AMMONIAC)
        );
        assert_eq!(
            accumulator_bucket_move(EMPTY_BUCKET, Some((SAL_AMMONIAC, 100))),
            AccBucketMove::Refused,
            "a part bucket cannot be drawn"
        );
        assert_eq!(
            accumulator_bucket_move("minecraft:stone", None),
            AccBucketMove::Refused
        );
    }

    #[test]
    fn a_crystal_is_a_solute_the_recipe_command_names() {
        let recipe = recipe_for_accumulation_item("theurgy:sal_ammoniac_crystal", &in_tag)
            .expect("the crystal is a solute");
        assert_eq!(recipe.result_mb, 1000);
        assert_eq!(
            recipe_for_accumulation_item("minecraft:dirt", &in_tag),
            None
        );
    }
}
