// Theurgy's digestion process, as pure data and arithmetic.
//
// The digestion vat (`DigestionVatBlockEntity.tickServer`) has the
// fermentation vat's shape: three input slots, one output slot, a
// 10-bucket fluid tank, and no heat — it processes only while closed
// (`tickServer(!isOpen, hasInput)`), closing is a shift+empty-hand click
// upstream allows only for a valid, craftable recipe, and it reopens when
// processing stops. A craft matches the recipe's one or two sized
// ingredients against distinct input slots (each stack at least the sized
// count, no extra non-empty stack: `DigestionRecipe.matches`), needs the
// recipe's fluid in the tank, consumes the sized counts from the matched
// slots and drains the fluid (`DigestionCraftingBehaviour.craft`), over
// the recipe's 200 or 400 ticks. Its jar recipes
// (`data/theurgy/recipe/digestion/*.json`, 31 files) convert niters
// between tiers in sal ammoniac (10-50 mB), and make purified gold from a
// gold ingot and an alchemical salt in 1000 mB of water.
//
// `runtime.rs` stays byte-identical to the retired bundle (the port's
// `AGENTS.md` freeze), so digestion gets its own pure module and reuses
// `runtime`'s `Ingredient`/`InTag`/`SLOT_LIMIT` types, like fermentation.

use crate::runtime::{InTag, Ingredient, SLOT_LIMIT};

/// `DigestionRecipe.DEFAULT_TIME`: the time a recipe that names none takes.
pub const DIGESTION_DEFAULT_TIME: u16 = 200;
/// The water the purified-gold recipe names (`minecraft:water`).
pub const WATER: &str = "minecraft:water";
/// The solvent the thirty niter-conversion recipes name.
pub const SAL_AMMONIAC: &str = "theurgy:sal_ammoniac";
/// The filled water bucket a player clicks into the vat.
pub const WATER_BUCKET: &str = "minecraft:water_bucket";
/// The filled sal ammoniac bucket a player clicks into the vat.
pub const SAL_BUCKET: &str = "theurgy:sal_ammoniac_bucket";
/// The empty bucket a vat click swaps a filled one for, and back.
pub const EMPTY_BUCKET: &str = "minecraft:bucket";

/// `DigestionStorageBehaviour`'s `WaterTank(BUCKET_VOLUME * 10)`: ten
/// buckets of one fluid (sal ammoniac, or water for purified gold).
pub const DIGESTION_TANK_CAPACITY_MB: u32 = 10_000;
/// One bucket of fluid, in millibuckets (`FluidType.BUCKET_VOLUME`).
pub const BUCKET_MB: u32 = 1000;
/// The vat's input slots (`InputInventory`'s three slots); slot 3 of the
/// combined inventory is the output.
pub const DIGESTION_INPUT_SLOTS: usize = 3;

/// One sized ingredient of a `theurgy:digestion` recipe: an ingredient and
/// the count one craft takes from its slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizedDigestionIngredient {
    pub ingredient: Ingredient,
    pub count: u32,
}

/// One `theurgy:digestion` recipe: one or two sized ingredients, a sized
/// fluid, and its result over `time` closed ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DigestionRecipe {
    pub ingredients: &'static [SizedDigestionIngredient],
    pub fluid: &'static str,
    pub fluid_mb: u32,
    pub output: &'static str,
    pub output_count: u32,
    pub time: u16,
}

// BEGIN GENERATED DIGESTION RECIPES (tools/gen_recipes.py)

/// Every `theurgy:digestion` recipe the jar ships, from
/// `data/theurgy/recipe/digestion/*.json` (31 files; sal ammoniac 10-50 mB
/// for the niter conversions, water 1000 mB for purified gold).
#[rustfmt::skip]
pub static DIGESTION_RECIPES: &[DigestionRecipe] = &[
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_animals_common"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_animals_abundant", output_count: 4, time: 200 }, // alchemical_niter_animals_abundant_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_animals_abundant"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 400 }, // alchemical_niter_animals_common_from_abundant.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_animals_rare"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_animals_common", output_count: 4, time: 200 }, // alchemical_niter_animals_common_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_animals_common"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 400 }, // alchemical_niter_animals_rare_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_earthen_matters_common"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 4, time: 200 }, // alchemical_niter_earthen_matters_abundant_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_earthen_matters_abundant"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 400 }, // alchemical_niter_earthen_matters_common_from_abundant.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_gems_common"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_gems_abundant", output_count: 4, time: 200 }, // alchemical_niter_gems_abundant_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_gems_abundant"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 400 }, // alchemical_niter_gems_common_from_abundant.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_gems_rare"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_gems_common", output_count: 4, time: 200 }, // alchemical_niter_gems_common_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_gems_rare"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 400 }, // alchemical_niter_gems_precious_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_gems_common"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 400 }, // alchemical_niter_gems_rare_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_gems_precious"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_gems_rare", output_count: 4, time: 200 }, // alchemical_niter_gems_rare_from_precious.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_metals_common"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_metals_abundant", output_count: 4, time: 200 }, // alchemical_niter_metals_abundant_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_metals_abundant"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 400 }, // alchemical_niter_metals_common_from_abundant.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_metals_rare"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_metals_common", output_count: 4, time: 200 }, // alchemical_niter_metals_common_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_metals_rare"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 400 }, // alchemical_niter_metals_precious_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_metals_common"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 400 }, // alchemical_niter_metals_rare_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_metals_precious"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_metals_rare", output_count: 4, time: 200 }, // alchemical_niter_metals_rare_from_precious.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_mobs_commond"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 4, time: 200 }, // alchemical_niter_mobs_abundant_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_mobs_abundant"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 400 }, // alchemical_niter_mobs_commond_from_abundant.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_mobs_rare"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_mobs_commond", output_count: 8, time: 200 }, // alchemical_niter_mobs_commond_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_mobs_rare"), count: 16 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 400 }, // alchemical_niter_mobs_precious_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_mobs_commond"), count: 8 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 400 }, // alchemical_niter_mobs_rare_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_mobs_precious"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_mobs_rare", output_count: 16, time: 200 }, // alchemical_niter_mobs_rare_from_precious.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_other_minerals_common"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 4, time: 200 }, // alchemical_niter_other_minerals_abundant_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_other_minerals_abundant"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 10, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 400 }, // alchemical_niter_other_minerals_common_from_abundant.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_other_minerals_rare"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 4, time: 200 }, // alchemical_niter_other_minerals_common_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_other_minerals_rare"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 400 }, // alchemical_niter_other_minerals_precious_from_rare.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_other_minerals_common"), count: 4 }, SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:purified_gold"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 15, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 400 }, // alchemical_niter_other_minerals_rare_from_common.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Item("theurgy:alchemical_niter_other_minerals_precious"), count: 1 }], fluid: "theurgy:sal_ammoniac", fluid_mb: 50, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 4, time: 200 }, // alchemical_niter_other_minerals_rare_from_precious.json
    DigestionRecipe { ingredients: &[SizedDigestionIngredient { ingredient: Ingredient::Tag("c:ingots/gold"), count: 1 }, SizedDigestionIngredient { ingredient: Ingredient::Tag("theurgy:alchemical_salts"), count: 1 }], fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:purified_gold", output_count: 20, time: 400 }, // purified_gold.json
];
// END GENERATED DIGESTION RECIPES

/// An ingredient's jar name: its item id, or its tag id without the `#`.
#[must_use]
pub fn ingredient_name(ingredient: &Ingredient) -> &'static str {
    match ingredient {
        Ingredient::Item(item) => item,
        Ingredient::Tag(tag) => tag,
    }
}

/// The first digestion recipe one of whose ingredients the item is, for
/// `/theurgy recipe` (the vat itself needs every ingredient plus fluid).
#[must_use]
pub fn recipe_for_digestion_item(
    item: &str,
    in_tag: InTag<'_>,
) -> Option<&'static DigestionRecipe> {
    DIGESTION_RECIPES.iter().find(|recipe| {
        recipe
            .ingredients
            .iter()
            .any(|sized| sized.ingredient.accepts(item, in_tag))
    })
}

/// The recipe the vat's current contents match, as
/// `DigestionRecipe.matches` decides.
#[must_use]
pub fn matching_recipe(
    inputs: &[Option<(&str, u32)>],
    fluid: Option<(&str, u32)>,
    in_tag: InTag<'_>,
) -> Option<&'static DigestionRecipe> {
    DIGESTION_RECIPES
        .iter()
        .find(|recipe| fluid_covers(recipe, fluid) && assignment(recipe, inputs, in_tag).is_some())
}

/// The input slots assigned to the recipe's sized ingredients, in
/// ingredient order: the first unvisited slot holding at least the sized
/// count of an accepted item per ingredient, with no other non-empty
/// stack left over (`DigestionRecipe.matches`), or `None`.
fn assignment(
    recipe: &DigestionRecipe,
    inputs: &[Option<(&str, u32)>],
    in_tag: InTag<'_>,
) -> Option<[Option<(usize, u32)>; 2]> {
    let mut taken: [Option<(usize, u32)>; 2] = [None, None];
    let mut visited = vec![false; inputs.len()];
    for (index, sized) in recipe.ingredients.iter().enumerate() {
        let mut found = None;
        for (slot, stack) in inputs.iter().enumerate() {
            if visited[slot] {
                continue;
            }
            if let Some((item, held)) = stack
                && *held >= sized.count
                && sized.ingredient.accepts(item, in_tag)
            {
                found = Some(slot);
                break;
            }
        }
        let slot = found?;
        visited[slot] = true;
        taken[index] = Some((slot, sized.count));
    }
    // No additional ingredients: every non-empty stack must be consumed.
    for (slot, stack) in inputs.iter().enumerate() {
        if !visited[slot] && stack.is_some_and(|(_, held)| held > 0) {
            return None;
        }
    }
    Some(taken)
}

/// Whether the whole result fits the output slot (`insertItemStacked`).
#[must_use]
pub fn result_fits(recipe: &DigestionRecipe, output: Option<(&str, u32)>) -> bool {
    match output {
        None => recipe.output_count <= SLOT_LIMIT,
        Some((item, count)) => {
            item == recipe.output && count.saturating_add(recipe.output_count) <= SLOT_LIMIT
        }
    }
}

/// Whether `fluid` covers the recipe's fluid: the right fluid, at least
/// the amount.
#[must_use]
pub fn fluid_covers(recipe: &DigestionRecipe, fluid: Option<(&str, u32)>) -> bool {
    fluid.is_some_and(|(id, mb)| id == recipe.fluid && mb >= recipe.fluid_mb)
}

/// What a bucket click on the digestion vat may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestionBucketMove {
    /// A filled bucket goes in whole. Carries that fluid's id.
    Fill(&'static str),
    /// An empty bucket draws one whole bucket out. Carries the tank fluid.
    Drain(&'static str),
    /// Nothing moves whole.
    Refused,
}

/// Decide a bucket click from the held item id and the tank alone.
#[must_use]
pub fn digestion_bucket_move(held_item: &str, tank: Option<(&str, u32)>) -> DigestionBucketMove {
    if held_item == EMPTY_BUCKET {
        return match tank {
            Some((fluid, mb)) if mb >= BUCKET_MB => {
                if fluid == WATER {
                    DigestionBucketMove::Drain(WATER)
                } else if fluid == SAL_AMMONIAC {
                    DigestionBucketMove::Drain(SAL_AMMONIAC)
                } else {
                    DigestionBucketMove::Refused
                }
            }
            _ => DigestionBucketMove::Refused,
        };
    }
    let fluid = if held_item == WATER_BUCKET {
        WATER
    } else if held_item == SAL_BUCKET {
        SAL_AMMONIAC
    } else {
        return DigestionBucketMove::Refused;
    };
    match tank {
        None => DigestionBucketMove::Fill(fluid),
        Some((held, mb))
            if held == fluid && mb.saturating_add(BUCKET_MB) <= DIGESTION_TANK_CAPACITY_MB =>
        {
            DigestionBucketMove::Fill(fluid)
        }
        _ => DigestionBucketMove::Refused,
    }
}

/// What one server tick of the digestion vat did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestionStep {
    /// No progress this tick.
    Stopped,
    /// Progress advanced but the recipe has not finished.
    Working,
    /// The recipe finished: take each `(slot, count)` in `taken`, drain
    /// `recipe.fluid_mb` of `recipe.fluid`, insert the result.
    Craft {
        recipe: &'static DigestionRecipe,
        taken: [Option<(usize, u32)>; 2],
    },
}

/// The digestion vat's persisted counters, as the behaviour saves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DigestionVat {
    pub progress: u16,
    pub total: u16,
}

impl DigestionVat {
    /// A fresh vat: no progress, the default digestion time.
    #[must_use]
    pub fn new() -> Self {
        DigestionVat {
            progress: 0,
            total: DIGESTION_DEFAULT_TIME,
        }
    }

    /// One server tick (`CraftingBehaviour.tickServer(!isOpen, hasInput)`):
    /// progress only advances closed, with a matching recipe, covering
    /// fluid and room for the whole result; anything else resets it to 0.
    pub fn tick(
        &mut self,
        closed: bool,
        inputs: &[Option<(&str, u32)>],
        fluid: Option<(&str, u32)>,
        output: Option<(&str, u32)>,
        in_tag: InTag<'_>,
    ) -> DigestionStep {
        if !closed {
            return self.stop();
        }
        let Some(recipe) = matching_recipe(inputs, fluid, in_tag) else {
            return self.stop();
        };
        if !result_fits(recipe, output) {
            return self.stop();
        }
        self.total = recipe.time;
        self.progress = self.progress.saturating_add(1);
        if self.progress < self.total {
            return DigestionStep::Working;
        }
        self.progress = 0;
        let taken = assignment(recipe, inputs, in_tag)
            .expect("a matching recipe has an assignment for its ingredients");
        DigestionStep::Craft { recipe, taken }
    }

    fn stop(&mut self) -> DigestionStep {
        self.progress = 0;
        DigestionStep::Stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Ingredient;

    fn in_tag(item: &str, tag: &str) -> bool {
        let members: &[&str] = match tag {
            "c:ingots/gold" => &["minecraft:gold_ingot"],
            "theurgy:alchemical_salts" => &[
                "theurgy:alchemical_salt_mineral",
                "theurgy:alchemical_salt_plant",
            ],
            _ => &[],
        };
        members.contains(&item)
    }

    const COMMON: &str = "theurgy:alchemical_niter_metals_common";
    const RARE: &str = "theurgy:alchemical_niter_metals_rare";
    const GOLD: &str = "theurgy:purified_gold";

    /// `digestion/*.json`: 31 recipes; times 15x200 / 16x400; sal ammoniac
    /// 12x10 / 10x15 / 8x50 mB and water 1x1000 mB; 15 single-ingredient
    /// and 16 two-ingredient recipes; 22 distinct outputs.
    #[test]
    fn every_jar_digestion_recipe_is_carried() {
        assert_eq!(DIGESTION_RECIPES.len(), 31, "digestion recipe count");
        let count = |want_time: u16| {
            DIGESTION_RECIPES
                .iter()
                .filter(|recipe| recipe.time == want_time)
                .count()
        };
        assert_eq!(count(200), 15, "200-tick recipes");
        assert_eq!(count(400), 16, "400-tick recipes");
        let sal = |mb: u32| {
            DIGESTION_RECIPES
                .iter()
                .filter(|recipe| recipe.fluid == SAL_AMMONIAC && recipe.fluid_mb == mb)
                .count()
        };
        assert_eq!(
            (sal(10), sal(15), sal(50)),
            (12, 10, 8),
            "sal ammoniac amounts"
        );
        let singles = DIGESTION_RECIPES
            .iter()
            .filter(|recipe| recipe.ingredients.len() == 1)
            .count();
        assert_eq!(singles, 15, "single-ingredient recipes");
        let mut outputs: Vec<&str> = DIGESTION_RECIPES
            .iter()
            .map(|recipe| recipe.output)
            .collect();
        outputs.sort_unstable();
        outputs.dedup();
        assert_eq!(outputs.len(), 22, "distinct outputs: {outputs:?}");
        let purified = DIGESTION_RECIPES
            .iter()
            .find(|recipe| recipe.output == GOLD)
            .expect("the purified gold recipe is carried");
        assert_eq!(purified.fluid, WATER);
        assert_eq!(purified.fluid_mb, 1000);
        assert_eq!(purified.output_count, 20);
        assert_eq!(purified.time, 400);
        assert_eq!(
            purified.ingredients,
            &[
                SizedDigestionIngredient {
                    ingredient: Ingredient::Tag("c:ingots/gold"),
                    count: 1
                },
                SizedDigestionIngredient {
                    ingredient: Ingredient::Tag("theurgy:alchemical_salts"),
                    count: 1
                },
            ][..],
            "purified gold ingredients"
        );
    }

    fn run_to_craft(
        vat: &mut DigestionVat,
        inputs: &[Option<(&str, u32)>; 3],
        fluid: Option<(&str, u32)>,
        recipe_time: u16,
    ) -> DigestionStep {
        for _ in 0..recipe_time {
            match vat.tick(true, inputs, fluid, None, &in_tag) {
                DigestionStep::Working => {}
                done => return done,
            }
        }
        vat.tick(true, inputs, fluid, None, &in_tag)
    }

    /// `alchemical_niter_metals_rare_from_common.json`: 4 common + 1
    /// purified gold in 15 mB sal ammoniac is 1 rare in 400 ticks.
    #[test]
    fn four_common_and_gold_digest_to_one_rare() {
        let inputs: [Option<(&str, u32)>; 3] = [Some((COMMON, 4)), Some((GOLD, 1)), None];
        let fluid = Some((SAL_AMMONIAC, 15));
        let recipe = matching_recipe(&inputs, fluid, &in_tag).expect("the upgrade matches");
        assert_eq!(recipe.output, RARE);
        assert_eq!(recipe.output_count, 1);
        assert_eq!(recipe.time, 400);
        let mut vat = DigestionVat::new();
        let step = run_to_craft(&mut vat, &inputs, fluid, 400);
        assert_eq!(
            step,
            DigestionStep::Craft {
                recipe,
                taken: [Some((0, 4)), Some((1, 1))],
            },
            "one craft after 400 closed ticks consumes 4 + 1"
        );
    }

    /// `alchemical_niter_metals_common_from_rare.json`: 1 rare in 15 mB
    /// sal ammoniac is 4 common in 200 ticks (the downgrade, no gold).
    #[test]
    fn one_rare_digests_down_to_four_common() {
        let inputs: [Option<(&str, u32)>; 3] = [Some((RARE, 1)), None, None];
        let fluid = Some((SAL_AMMONIAC, 15));
        let recipe = matching_recipe(&inputs, fluid, &in_tag).expect("the downgrade matches");
        assert_eq!(recipe.output, COMMON);
        assert_eq!(recipe.output_count, 4);
        assert_eq!(recipe.time, 200);
        assert_eq!(recipe.ingredients.len(), 1);
    }

    /// `purified_gold.json`: a gold ingot and an alchemical salt in
    /// 1000 mB of water are 20 purified gold in 400 ticks.
    #[test]
    fn gold_and_salt_digest_to_purified_gold_in_water() {
        let inputs: [Option<(&str, u32)>; 3] = [
            Some(("minecraft:gold_ingot", 1)),
            Some(("theurgy:alchemical_salt_mineral", 1)),
            None,
        ];
        let fluid = Some((WATER, 1000));
        let recipe = matching_recipe(&inputs, fluid, &in_tag).expect("purified gold matches");
        assert_eq!(recipe.output, GOLD);
        assert_eq!(recipe.output_count, 20);
        assert_eq!(recipe.time, 400);
    }

    #[test]
    fn too_few_items_and_extra_stacks_never_match() {
        let fluid = Some((SAL_AMMONIAC, 100));
        let thin: [Option<(&str, u32)>; 3] = [Some((COMMON, 3)), Some((GOLD, 1)), None];
        assert!(
            matching_recipe(&thin, fluid, &in_tag).is_none(),
            "three common are not the sized four"
        );
        let extra: [Option<(&str, u32)>; 3] = [
            Some((COMMON, 4)),
            Some((GOLD, 1)),
            Some(("minecraft:sugar", 1)),
        ];
        assert!(
            matching_recipe(&extra, fluid, &in_tag).is_none(),
            "an extra non-empty stack blocks the match"
        );
        let no_gold: [Option<(&str, u32)>; 3] = [Some((COMMON, 4)), None, None];
        let abundant = matching_recipe(&no_gold, fluid, &in_tag)
            .expect("four common alone match the abundant conversion, not the upgrade");
        assert_eq!(abundant.output, "theurgy:alchemical_niter_metals_abundant");
        assert_eq!(abundant.ingredients.len(), 1);
        let no_salt: [Option<(&str, u32)>; 3] = [Some(("minecraft:gold_ingot", 1)), None, None];
        assert!(
            matching_recipe(&no_salt, Some((WATER, 1000)), &in_tag).is_none(),
            "purified gold needs its alchemical salt as well"
        );
    }

    #[test]
    fn open_dry_and_wrong_fluid_never_progress() {
        let inputs: [Option<(&str, u32)>; 3] = [Some((COMMON, 4)), Some((GOLD, 1)), None];
        let fluid = Some((SAL_AMMONIAC, 15));
        let mut vat = DigestionVat::new();
        assert_eq!(
            vat.tick(false, &inputs, fluid, None, &in_tag),
            DigestionStep::Stopped,
            "an open vat never progresses"
        );
        assert_eq!(vat.progress, 0);
        assert_eq!(
            vat.tick(true, &inputs, None, None, &in_tag),
            DigestionStep::Stopped,
            "a dry closed vat never progresses"
        );
        assert_eq!(
            vat.tick(true, &inputs, Some((WATER, 1000)), None, &in_tag),
            DigestionStep::Stopped,
            "water does not cover a sal ammoniac recipe"
        );
        assert_eq!(
            vat.tick(true, &inputs, Some((SAL_AMMONIAC, 14)), None, &in_tag),
            DigestionStep::Stopped,
            "14 mB does not cover 15 mB"
        );
        assert_eq!(vat.progress, 0);
    }

    #[test]
    fn a_full_output_blocks_the_craft() {
        let inputs: [Option<(&str, u32)>; 3] = [Some((RARE, 1)), None, None];
        let fluid = Some((SAL_AMMONIAC, 15));
        let mut vat = DigestionVat::new();
        let full = Some((COMMON, SLOT_LIMIT));
        assert_eq!(
            vat.tick(true, &inputs, fluid, full, &in_tag),
            DigestionStep::Stopped,
            "no room for the whole result stops the craft"
        );
        assert_eq!(vat.progress, 0);
    }

    #[test]
    fn bucket_moves_are_whole_buckets_of_one_fluid() {
        assert_eq!(
            digestion_bucket_move(WATER_BUCKET, None),
            DigestionBucketMove::Fill(WATER)
        );
        assert_eq!(
            digestion_bucket_move(SAL_BUCKET, Some((SAL_AMMONIAC, 1000))),
            DigestionBucketMove::Fill(SAL_AMMONIAC)
        );
        assert_eq!(
            digestion_bucket_move(EMPTY_BUCKET, Some((SAL_AMMONIAC, 1000))),
            DigestionBucketMove::Drain(SAL_AMMONIAC)
        );
        assert_eq!(
            digestion_bucket_move(WATER_BUCKET, Some((SAL_AMMONIAC, 1000))),
            DigestionBucketMove::Refused,
            "a second fluid never enters a non-empty tank"
        );
        assert_eq!(
            digestion_bucket_move(EMPTY_BUCKET, Some((WATER, 500))),
            DigestionBucketMove::Refused,
            "a part bucket cannot be drawn whole"
        );
        assert_eq!(
            digestion_bucket_move(SAL_BUCKET, Some((SAL_AMMONIAC, DIGESTION_TANK_CAPACITY_MB))),
            DigestionBucketMove::Refused,
            "a full tank takes no more"
        );
    }
}
