// Theurgy's fermentation process, as pure data and arithmetic.
//
// The fermentation vat (`FermentationVatBlockEntity.tickServer`) has three
// input slots and one output slot, a 10-bucket fluid tank, and no heat: it
// processes only while closed (`tickServer(!isOpen, hasInput)`), closing is a
// shift+empty-hand click that upstream allows only for a valid, craftable
// recipe, and it reopens when processing stops. A craft matches exactly two
// non-empty input stacks against the recipe's two ingredients without
// double-dipping (`FermentationRecipe.matches`: the non-empty slot count
// must equal the ingredient count), needs the recipe's fluid in the tank,
// consumes one item from each matched slot and drains the fluid
// (`FermentationCraftingBehaviour.craft`), over the recipe's 200 ticks.
// Its jar recipes (`data/theurgy/recipe/fermentation/*.json`, 286 files)
// pair a sulfur (or, for the seven starter recipes, a crop-like tag) with a
// sugar-like tag, in water (125-1000 mB) or, for starters, sal ammoniac.
//
// `runtime.rs` stays byte-identical to the retired bundle (the port's
// `AGENTS.md` freeze), so fermentation gets its own pure module and reuses
// `runtime`'s `Ingredient`/`InTag`/`SLOT_LIMIT` types, like liquefaction.

use crate::runtime::{InTag, Ingredient, SLOT_LIMIT};

/// `FermentationRecipe.DEFAULT_TIME`: the time a recipe that names none takes.
pub const FERMENTATION_DEFAULT_TIME: u16 = 200;

/// The water most fermentation recipes name (`minecraft:water`).
pub const WATER: &str = "minecraft:water";
/// The solvent the seven starter recipes name (`theurgy:sal_ammoniac`).
pub const SAL_AMMONIAC: &str = "theurgy:sal_ammoniac";
/// The filled water bucket a player clicks into the vat.
pub const WATER_BUCKET: &str = "minecraft:water_bucket";
/// The filled sal ammoniac bucket a player clicks into the vat.
pub const SAL_BUCKET: &str = "theurgy:sal_ammoniac_bucket";
/// The empty bucket a vat click swaps a filled one for, and back.
pub const EMPTY_BUCKET: &str = "minecraft:bucket";

/// `FermentationStorageBehaviour`'s `WaterTank(BUCKET_VOLUME * 10)`: ten
/// buckets of one fluid (water, or sal ammoniac for starter batches).
pub const VAT_TANK_CAPACITY_MB: u32 = 10_000;
/// One bucket of fluid, in millibuckets (`FluidType.BUCKET_VOLUME`).
pub const BUCKET_MB: u32 = 1000;
/// The vat's input slots (`InputInventory`'s three slots); slot 3 of the
/// combined inventory is the output.
pub const VAT_INPUT_SLOTS: usize = 3;

/// One `theurgy:fermentation` recipe: two ingredients (one item each per
/// craft), a sized fluid, and its result over `time` closed ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FermentationRecipe {
    pub first: Ingredient,
    pub second: Ingredient,
    pub fluid: &'static str,
    pub fluid_mb: u32,
    pub output: &'static str,
    pub output_count: u32,
    pub time: u16,
}

// BEGIN GENERATED FERMENTATION RECIPES (tools/gen_recipes.py)

/// Every `theurgy:fermentation` recipe the jar ships, from
/// `data/theurgy/recipe/fermentation/*.json` (286 files, all `time: 200`,
/// water 125-1000 mB or sal ammoniac 100 mB for the starter batches).
#[rustfmt::skip]
pub static FERMENTATION_RECIPES: &[FermentationRecipe] = &[
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_animals_abundant", output_count: 1, time: 200 }, // alchemical_niter_animals_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/common"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_animals_common", output_count: 1, time: 200 }, // alchemical_niter_animals_common_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/animals/rare"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_animals_rare", output_count: 1, time: 200 }, // alchemical_niter_animals_rare_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/crops/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_crops_abundant", output_count: 1, time: 200 }, // alchemical_niter_crops_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_earthen_matters_abundant", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/earthen_matters/common"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_earthen_matters_common", output_count: 1, time: 200 }, // alchemical_niter_earthen_matters_common_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_gems_abundant", output_count: 1, time: 200 }, // alchemical_niter_gems_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/common"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_gems_common", output_count: 1, time: 200 }, // alchemical_niter_gems_common_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/precious"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_gems_precious", output_count: 1, time: 200 }, // alchemical_niter_gems_precious_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/gems/rare"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_gems_rare", output_count: 1, time: 200 }, // alchemical_niter_gems_rare_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/logs/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_logs_abundant", output_count: 1, time: 200 }, // alchemical_niter_logs_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_metals_abundant", output_count: 1, time: 200 }, // alchemical_niter_metals_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/common"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_metals_common", output_count: 1, time: 200 }, // alchemical_niter_metals_common_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/precious"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_metals_precious", output_count: 1, time: 200 }, // alchemical_niter_metals_precious_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/metals/rare"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_metals_rare", output_count: 1, time: 200 }, // alchemical_niter_metals_rare_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_mobs_abundant", output_count: 1, time: 200 }, // alchemical_niter_mobs_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 2, time: 200 }, // alchemical_niter_mobs_commond_from_alchemical_sulfur_skeleton_skull_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/common/automatic_recipes"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_mobs_commond", output_count: 1, time: 200 }, // alchemical_niter_mobs_commond_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 4, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_dragon_egg_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_heart_of_the_sea_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 2, time: 200 }, // alchemical_niter_mobs_precious_from_alchemical_sulfur_nether_star_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/precious/automatic_recipes"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_mobs_precious", output_count: 1, time: 200 }, // alchemical_niter_mobs_precious_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_elytra_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_ghast_tear_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_shulker_shell_using_sugars.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_crops.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_eggs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_flowers.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_logs.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_planks.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_saplings.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_seeds.json
    FermentationRecipe { first: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 2, time: 200 }, // alchemical_niter_mobs_rare_from_alchemical_sulfur_wither_skeleton_skull_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/mobs/rare/automatic_recipes"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_mobs_rare", output_count: 1, time: 200 }, // alchemical_niter_mobs_rare_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/abundant"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 125, output: "theurgy:alchemical_niter_other_minerals_abundant", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_abundant_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/common"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 250, output: "theurgy:alchemical_niter_other_minerals_common", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_common_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/precious"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 1000, output: "theurgy:alchemical_niter_other_minerals_precious", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_precious_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("c:crops"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_crops.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("c:eggs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_eggs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("theurgy:fermentation_starters"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_fermentation_starters.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("minecraft:flowers"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_flowers.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("minecraft:logs"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_logs.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("minecraft:planks"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_planks.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("minecraft:saplings"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_saplings.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("c:seeds"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_seeds.json
    FermentationRecipe { first: Ingredient::Tag("theurgy:alchemical_sulfurs/other_minerals/rare"), second: Ingredient::Tag("c:sugars"), fluid: "minecraft:water", fluid_mb: 500, output: "theurgy:alchemical_niter_other_minerals_rare", output_count: 1, time: 200 }, // alchemical_niter_other_minerals_rare_using_sugars.json
    FermentationRecipe { first: Ingredient::Tag("c:crops"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_crops.json
    FermentationRecipe { first: Ingredient::Tag("c:eggs"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_eggs.json
    FermentationRecipe { first: Ingredient::Tag("minecraft:flowers"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_flowers.json
    FermentationRecipe { first: Ingredient::Tag("minecraft:logs"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_logs.json
    FermentationRecipe { first: Ingredient::Tag("minecraft:planks"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_planks.json
    FermentationRecipe { first: Ingredient::Tag("minecraft:saplings"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_saplings.json
    FermentationRecipe { first: Ingredient::Tag("c:seeds"), second: Ingredient::Tag("c:sugars"), fluid: "theurgy:sal_ammoniac", fluid_mb: 100, output: "theurgy:fermentation_starter", output_count: 20, time: 200 }, // fermentation_starter_from_seeds.json
];
// END GENERATED FERMENTATION RECIPES

/// An ingredient's jar name: its item id, or its tag id without the `#`.
#[must_use]
pub fn ingredient_name(ingredient: &Ingredient) -> &'static str {
    match ingredient {
        Ingredient::Item(item) => item,
        Ingredient::Tag(tag) => tag,
    }
}

/// The first fermentation recipe whose pair the item is one half of, for
/// `/theurgy recipe` (the vat itself needs both halves plus the fluid).
#[must_use]
pub fn recipe_for_fermentation_item(
    item: &str,
    in_tag: InTag<'_>,
) -> Option<&'static FermentationRecipe> {
    FERMENTATION_RECIPES
        .iter()
        .find(|recipe| recipe.first.accepts(item, in_tag) || recipe.second.accepts(item, in_tag))
}

/// The recipe the vat's current contents match, as
/// `FermentationRecipe.matches` decides: exactly two non-empty input
/// stacks, assignable to the two ingredients without double-dipping, and
/// the tank holding at least the recipe's fluid.
#[must_use]
pub fn matching_recipe(
    inputs: &[Option<(&str, u32)>],
    fluid: Option<(&str, u32)>,
    in_tag: InTag<'_>,
) -> Option<&'static FermentationRecipe> {
    FERMENTATION_RECIPES
        .iter()
        .find(|recipe| fluid_covers(recipe, fluid) && assignment(recipe, inputs, in_tag).is_some())
}

/// The two non-empty input slots, assigned to the recipe's two ingredients
/// without double-dipping (`RecipeMatcher`'s shapeless pair check): the
/// slot indices in ingredient order, or `None` unless exactly two stacks
/// are present and one assignment fits. Slot 3 (the output) is never named
/// here; callers pass only the input slots.
fn assignment(
    recipe: &FermentationRecipe,
    inputs: &[Option<(&str, u32)>],
    in_tag: InTag<'_>,
) -> Option<[usize; 2]> {
    let mut present: [usize; 2] = [0, 0];
    let mut count = 0_usize;
    for (slot, stack) in inputs.iter().enumerate() {
        if stack.is_some_and(|(_, held)| held > 0) {
            if count == 2 {
                return None;
            }
            present[count] = slot;
            count += 1;
        }
    }
    if count != 2 {
        return None;
    }
    let item = |slot: usize| inputs[slot].map_or("", |(id, _)| id);
    if recipe.first.accepts(item(present[0]), in_tag)
        && recipe.second.accepts(item(present[1]), in_tag)
    {
        return Some(present);
    }
    if recipe.first.accepts(item(present[1]), in_tag)
        && recipe.second.accepts(item(present[0]), in_tag)
    {
        return Some([present[1], present[0]]);
    }
    None
}

/// Whether the whole result fits the output slot (`insertItemStacked`).
#[must_use]
pub fn result_fits(recipe: &FermentationRecipe, output: Option<(&str, u32)>) -> bool {
    match output {
        None => recipe.output_count <= SLOT_LIMIT,
        Some((item, count)) => {
            item == recipe.output && count.saturating_add(recipe.output_count) <= SLOT_LIMIT
        }
    }
}

/// Whether `fluid` (`fluid id, millibuckets`) covers the recipe's fluid
/// (`SizedFluidIngredient.test` on the tank's stack): the right fluid, at
/// least the amount.
#[must_use]
pub fn fluid_covers(recipe: &FermentationRecipe, fluid: Option<(&str, u32)>) -> bool {
    fluid.is_some_and(|(id, mb)| id == recipe.fluid && mb >= recipe.fluid_mb)
}

/// What a bucket click on the vat may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VatBucketMove {
    /// A filled bucket goes in whole: the tank is empty or holds the same
    /// fluid with a bucket of room. Carries that fluid's id.
    Fill(&'static str),
    /// An empty bucket draws one whole bucket out. Carries the tank fluid.
    Drain(&'static str),
    /// Nothing moves whole (wrong fluid, a part bucket in the tank, no
    /// room, or the held stack is no bucket).
    Refused,
}

/// Decide a bucket click from the held item id and the tank alone (the
/// glue then moves fluid and swaps the hand in one transaction, as
/// upstream's `FluidUtil` interaction does for a bucket).
#[must_use]
pub fn vat_bucket_move(held_item: &str, tank: Option<(&str, u32)>) -> VatBucketMove {
    if held_item == EMPTY_BUCKET {
        return match tank {
            Some((fluid, mb)) if mb >= BUCKET_MB => {
                if fluid == WATER {
                    VatBucketMove::Drain(WATER)
                } else if fluid == SAL_AMMONIAC {
                    VatBucketMove::Drain(SAL_AMMONIAC)
                } else {
                    VatBucketMove::Refused
                }
            }
            _ => VatBucketMove::Refused,
        };
    }
    let fluid = if held_item == WATER_BUCKET {
        WATER
    } else if held_item == SAL_BUCKET {
        SAL_AMMONIAC
    } else {
        return VatBucketMove::Refused;
    };
    match tank {
        None => VatBucketMove::Fill(fluid),
        Some((held, mb))
            if held == fluid && mb.saturating_add(BUCKET_MB) <= VAT_TANK_CAPACITY_MB =>
        {
            VatBucketMove::Fill(fluid)
        }
        _ => VatBucketMove::Refused,
    }
}

/// What one server tick of the vat did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VatStep {
    /// No progress this tick (open, no input, no matching recipe, no or
    /// thin fluid, or the output is full).
    Stopped,
    /// Progress advanced but the recipe has not finished.
    Working,
    /// The recipe finished: consume one item from each input slot in
    /// `slots`, drain `recipe.fluid_mb` of `recipe.fluid`, and insert
    /// `recipe.output_count` of `recipe.output`.
    Craft {
        recipe: &'static FermentationRecipe,
        slots: [usize; 2],
    },
}

/// The vat's persisted counters, as the crystallised behaviour saves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vat {
    pub progress: u16,
    pub total: u16,
}

impl Vat {
    /// A fresh vat: no progress, the default fermentation time.
    #[must_use]
    pub fn new() -> Self {
        Vat {
            progress: 0,
            total: FERMENTATION_DEFAULT_TIME,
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
    ) -> VatStep {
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
            return VatStep::Working;
        }
        self.progress = 0;
        let slots = assignment(recipe, inputs, in_tag)
            .expect("a matching recipe has an assignment for its two stacks");
        VatStep::Craft { recipe, slots }
    }

    fn stop(&mut self) -> VatStep {
        self.progress = 0;
        VatStep::Stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_tag(item: &str, tag: &str) -> bool {
        let members: &[&str] = match tag {
            "theurgy:alchemical_sulfurs/metals/common" => &[
                "theurgy:alchemical_sulfur_iron",
                "theurgy:alchemical_sulfur_zinc",
            ],
            "c:sugars" => &["minecraft:sugar"],
            "c:crops" => &["minecraft:wheat"],
            "theurgy:fermentation_starters" => &["theurgy:fermentation_starter"],
            _ => &[],
        };
        members.contains(&item)
    }

    const IRON: &str = "theurgy:alchemical_sulfur_iron";
    const SUGAR: &str = "minecraft:sugar";

    /// `fermentation/*.json`: 286 recipes, all 200 ticks; water
    /// 72x125 / 63x250 / 81x500 / 63x1000 mB, sal ammoniac 7x100 mB;
    /// output counts 207x1 / 63x2 / 9x4 / 7x20 over 24 distinct outputs.
    #[test]
    fn every_jar_fermentation_recipe_is_carried() {
        assert_eq!(FERMENTATION_RECIPES.len(), 286, "the jar ships 286");
        assert!(FERMENTATION_RECIPES.iter().all(|r| r.time == 200));
        for (fluid, mb, want) in [
            (WATER, 125, 72),
            (WATER, 250, 63),
            (WATER, 500, 81),
            (WATER, 1000, 63),
            (SAL_AMMONIAC, 100, 7),
        ] {
            assert_eq!(
                FERMENTATION_RECIPES
                    .iter()
                    .filter(|r| r.fluid == fluid && r.fluid_mb == mb)
                    .count(),
                want,
                "{fluid} x{mb} mB recipes"
            );
        }
        for (count, want) in [(1, 207), (2, 63), (4, 9), (20, 7)] {
            assert_eq!(
                FERMENTATION_RECIPES
                    .iter()
                    .filter(|r| r.output_count == count)
                    .count(),
                want,
                "output_count {count} recipes"
            );
        }
        let mut outputs: Vec<&str> = Vec::new();
        for recipe in FERMENTATION_RECIPES {
            if !outputs.contains(&recipe.output) {
                outputs.push(recipe.output);
            }
        }
        assert_eq!(outputs.len(), 24, "24 distinct outputs");
    }

    /// `alchemical_niter_metals_common_using_sugars.json`: iron sulfur +
    /// sugar in 250 mB water -> one common metals niter, in either slot
    /// order (the shapeless pair match).
    #[test]
    fn a_sulfur_and_a_sugar_ferment_in_either_order() {
        let fluid = Some((WATER, 1000));
        for inputs in [
            [Some((IRON, 1)), Some((SUGAR, 1)), None],
            [Some((SUGAR, 1)), Some((IRON, 1)), None],
            [None, Some((IRON, 1)), Some((SUGAR, 1))],
        ] {
            let recipe = matching_recipe(&inputs, fluid, &in_tag).expect("the pair ferments");
            assert_eq!(recipe.output, "theurgy:alchemical_niter_metals_common");
            assert_eq!((recipe.output_count, recipe.fluid_mb), (1, 250));
            assert_eq!(recipe.fluid, WATER);
        }
    }

    /// `fermentation_starter_from_crops.json`: wheat + sugar in 100 mB of
    /// sal ammoniac -> 20 fermentation starters, and water will not do.
    #[test]
    fn a_starter_batch_ferments_in_sal_ammoniac() {
        let inputs = [Some(("minecraft:wheat", 1)), Some((SUGAR, 1)), None];
        let recipe = matching_recipe(&inputs, Some((SAL_AMMONIAC, 100)), &in_tag)
            .expect("the starter batch ferments");
        assert_eq!(recipe.output, "theurgy:fermentation_starter");
        assert_eq!(recipe.output_count, 20);
        assert_eq!(recipe.fluid, SAL_AMMONIAC);
        assert!(
            matching_recipe(&inputs, Some((WATER, 1000)), &in_tag).is_none(),
            "water is not the starter solvent"
        );
    }

    /// `FermentationRecipe.matches`: the non-empty slot count must equal
    /// the ingredient count — one stack, or three, is no recipe.
    #[test]
    fn exactly_two_input_stacks_are_required() {
        let fluid = Some((WATER, 1000));
        assert!(
            matching_recipe(&[Some((IRON, 1)), None, None], fluid, &in_tag).is_none(),
            "one stack is half a recipe"
        );
        assert!(
            matching_recipe(
                &[
                    Some((IRON, 1)),
                    Some((SUGAR, 1)),
                    Some(("minecraft:wheat", 1))
                ],
                fluid,
                &in_tag
            )
            .is_none(),
            "three stacks match no two-ingredient recipe"
        );
        assert!(
            matching_recipe(&[None, None, None], fluid, &in_tag).is_none(),
            "an empty vat matches nothing"
        );
    }

    /// No double-dipping: two sugars are not a sulfur-and-sugar pair.
    #[test]
    fn one_stack_cannot_fill_both_ingredients() {
        let inputs = [Some((SUGAR, 1)), Some((SUGAR, 1)), None];
        assert!(
            matching_recipe(&inputs, Some((WATER, 1000)), &in_tag).is_none(),
            "two sugars hold no sulfur"
        );
    }

    /// An open vat never progresses, fluid or not (`tickServer(!isOpen, ...)`).
    #[test]
    fn an_open_vat_never_progresses() {
        let mut vat = Vat::new();
        let inputs = [Some((IRON, 1)), Some((SUGAR, 1)), None];
        for _ in 0..250 {
            assert_eq!(
                vat.tick(false, &inputs, Some((WATER, 1000)), None, &in_tag),
                VatStep::Stopped
            );
        }
        assert_eq!(vat.progress, 0);
    }

    /// A closed but dry (or wrong-fluid, or thin) vat never progresses.
    #[test]
    fn a_dry_vat_never_progresses() {
        let inputs = [Some((IRON, 1)), Some((SUGAR, 1)), None];
        for fluid in [
            None,
            Some((SAL_AMMONIAC, 1000)),
            Some((WATER, 249)),
            Some(("minecraft:empty", 1000)),
        ] {
            let mut vat = Vat::new();
            assert_eq!(
                vat.tick(true, &inputs, fluid, None, &in_tag),
                VatStep::Stopped,
                "fluid {fluid:?} must not progress a closed vat"
            );
            assert_eq!(vat.progress, 0);
        }
    }

    /// One fermentation takes the recipe's 200 closed ticks, then crafts,
    /// naming the two slots to consume one item from each.
    #[test]
    fn a_craft_takes_two_hundred_closed_ticks() {
        let mut vat = Vat::new();
        let inputs = [Some((IRON, 2)), Some((SUGAR, 3)), None];
        let fluid = Some((WATER, 1000));
        for _ in 0..FERMENTATION_DEFAULT_TIME - 1 {
            assert_eq!(
                vat.tick(true, &inputs, fluid, None, &in_tag),
                VatStep::Working
            );
        }
        let VatStep::Craft { recipe, slots } = vat.tick(true, &inputs, fluid, None, &in_tag) else {
            panic!("the 200th closed tick crafts");
        };
        assert_eq!(recipe.output, "theurgy:alchemical_niter_metals_common");
        assert_eq!(recipe.fluid_mb, 250, "the glue drains this much");
        assert_eq!(slots, [0, 1]);
        assert_eq!(vat.progress, 0);
        assert_eq!(vat.total, 200);
    }

    /// Bucket clicks move whole buckets of one fluid only: a filled bucket
    /// of the wrong fluid, a part bucket, or a full tank refuses.
    #[test]
    fn bucket_moves_are_whole_buckets_of_one_fluid() {
        assert_eq!(
            vat_bucket_move(WATER_BUCKET, None),
            VatBucketMove::Fill(WATER)
        );
        assert_eq!(
            vat_bucket_move(WATER_BUCKET, Some((WATER, 9000))),
            VatBucketMove::Fill(WATER)
        );
        assert_eq!(
            vat_bucket_move(WATER_BUCKET, Some((WATER, 9001))),
            VatBucketMove::Refused,
            "a bucket needs its whole 1000 mB of room"
        );
        assert_eq!(
            vat_bucket_move(WATER_BUCKET, Some((SAL_AMMONIAC, 500))),
            VatBucketMove::Refused,
            "water cannot enter a sal ammoniac tank"
        );
        assert_eq!(
            vat_bucket_move(SAL_BUCKET, None),
            VatBucketMove::Fill(SAL_AMMONIAC)
        );
        assert_eq!(
            vat_bucket_move(EMPTY_BUCKET, Some((WATER, 1000))),
            VatBucketMove::Drain(WATER)
        );
        assert_eq!(
            vat_bucket_move(EMPTY_BUCKET, Some((SAL_AMMONIAC, 999))),
            VatBucketMove::Refused,
            "an empty bucket cannot draw a part bucket"
        );
        assert_eq!(vat_bucket_move(EMPTY_BUCKET, None), VatBucketMove::Refused);
        assert_eq!(
            vat_bucket_move("minecraft:sugar", None),
            VatBucketMove::Refused,
            "a non-bucket is no fluid click"
        );
    }

    /// A full output slot blocks the craft even closed and wet.
    #[test]
    fn a_full_output_blocks_the_craft() {
        let mut vat = Vat::new();
        let inputs = [Some((IRON, 1)), Some((SUGAR, 1)), None];
        assert_eq!(
            vat.tick(
                true,
                &inputs,
                Some((WATER, 1000)),
                Some(("theurgy:alchemical_niter_metals_common", 64)),
                &in_tag
            ),
            VatStep::Stopped
        );
    }
}
