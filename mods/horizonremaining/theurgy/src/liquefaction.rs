// Theurgy's liquefaction process, as pure data and arithmetic.
//
// The liquefaction cauldron is the oven's sibling with a solvent tank: one
// input slot, one output slot, heat from the lit pyromantic brazier below,
// and a progress counter — but a craft also needs the recipe's solvent
// (`theurgy:sal_ammoniac`, 10–100 mB by recipe) in the tank, drained when the
// craft completes (`LiquefactionCraftingBehaviour.craft` drains after the
// item is consumed). Its jar recipes (`data/theurgy/recipe/liquefaction/*.json`,
// 358 files) turn one item into one alchemical sulfur. This module is pure
// like `runtime` (no `mod_api` type); `support` answers tag membership from
// the engine's merged tags and reads the tank from the block entity's saved
// `fluids`.
//
// `runtime.rs` stays byte-identical to the retired bundle (the port's
// `AGENTS.md` freeze), so liquefaction gets its own pure module and reuses
// `runtime`'s `Ingredient`/`InTag`/`SLOT_LIMIT` types.

use crate::runtime::{InTag, Ingredient, SLOT_LIMIT};

/// Every jar liquefaction recipe names `time: 100` (`LiquefactionRecipe.DEFAULT_TIME`).
pub const LIQUEFACTION_DEFAULT_TIME: u16 = 100;

/// The one solvent every liquefaction recipe names (`theurgy:sal_ammoniac`).
pub const SAL_AMMONIAC: &str = "theurgy:sal_ammoniac";

/// `LiquefactionStorageBehaviour`'s `SolventTank(FluidType.BUCKET_VOLUME * 2)`:
/// two buckets of solvent.
pub const SOLVENT_TANK_CAPACITY_MB: u32 = 2000;

/// One `theurgy:liquefaction` recipe: one item in, its sulfur out, and the
/// solvent millibuckets the tank must hold (and loses) per craft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiquefactionRecipe {
    pub input: Ingredient,
    pub output: &'static str,
    pub output_count: u32,
    pub time: u16,
    pub solvent_mb: u32,
}

// BEGIN GENERATED LIQUEFACTION RECIPES (tools/gen_recipes.py)

/// Every `theurgy:liquefaction` recipe the jar ships, from
/// `data/theurgy/recipe/liquefaction/*.json` (358 files, all `time: 100`, all
/// solvent `theurgy:sal_ammoniac`).
#[rustfmt::skip]
pub static LIQUEFACTION_RECIPES: &[LiquefactionRecipe] = &[
    LiquefactionRecipe { input: Ingredient::Item("minecraft:acacia_log"), output: "theurgy:alchemical_sulfur_acacia_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_acacia_log_from_acacia_log.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/allthemodium"), output: "theurgy:alchemical_sulfur_allthemodium", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_allthemodium_from_ingots_allthemodium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/allthemodium"), output: "theurgy:alchemical_sulfur_allthemodium", output_count: 5, time: 100, solvent_mb: 100 }, // alchemical_sulfur_allthemodium_from_ores_allthemodium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/allthemodium"), output: "theurgy:alchemical_sulfur_allthemodium", output_count: 3, time: 100, solvent_mb: 100 }, // alchemical_sulfur_allthemodium_from_raw_materials_allthemodium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/almond"), output: "theurgy:alchemical_sulfur_almond", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_almond_from_crops_almond.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/aluminum"), output: "theurgy:alchemical_sulfur_aluminum", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_aluminum_from_ingots_aluminum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/aluminum"), output: "theurgy:alchemical_sulfur_aluminum", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_aluminum_from_ores_aluminum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/aluminum"), output: "theurgy:alchemical_sulfur_aluminum", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_aluminum_from_raw_materials_aluminum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/amethyst"), output: "theurgy:alchemical_sulfur_amethyst", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_amethyst_from_gems_amethyst.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:andesite"), output: "theurgy:alchemical_sulfur_andesite", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_andesite_from_andesite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/apatite"), output: "theurgy:alchemical_sulfur_apatite", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_apatite_from_gems_apatite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/apatite"), output: "theurgy:alchemical_sulfur_apatite", output_count: 9, time: 100, solvent_mb: 10 }, // alchemical_sulfur_apatite_from_ores_apatite.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:apple"), output: "theurgy:alchemical_sulfur_apple", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_apple_from_apple.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/apricot"), output: "theurgy:alchemical_sulfur_apricot", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_apricot_from_crops_apricot.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/archwood"), output: "theurgy:alchemical_sulfur_archwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_archwood_from_logs_archwood.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:armadillo_scute"), output: "theurgy:alchemical_sulfur_armadillo_scute", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_armadillo_scute_from_armadillo_scute.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:arrow"), output: "theurgy:alchemical_sulfur_arrow", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_arrow_from_arrow.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/artichoke"), output: "theurgy:alchemical_sulfur_artichoke", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_artichoke_from_crops_artichoke.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/ashen"), output: "theurgy:alchemical_sulfur_ashen", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ashen_from_logs_ashen.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/asparagus"), output: "theurgy:alchemical_sulfur_asparagus", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_asparagus_from_crops_asparagus.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/aurum"), output: "theurgy:alchemical_sulfur_aurum", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_aurum_from_logs_aurum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/avocado"), output: "theurgy:alchemical_sulfur_avocado", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_avocado_from_crops_avocado.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/azalea"), output: "theurgy:alchemical_sulfur_azalea", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_azalea_from_logs_azalea.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/azure_silver"), output: "theurgy:alchemical_sulfur_azure_silver", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_azure_silver_from_ingots_azure_silver.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/azure_silver"), output: "theurgy:alchemical_sulfur_azure_silver", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_azure_silver_from_ores_azure_silver.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/azure_silver"), output: "theurgy:alchemical_sulfur_azure_silver", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_azure_silver_from_raw_materials_azure_silver.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/banana"), output: "theurgy:alchemical_sulfur_banana", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_banana_from_crops_banana.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/barley"), output: "theurgy:alchemical_sulfur_barley", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_barley_from_crops_barley.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:basalt"), output: "theurgy:alchemical_sulfur_basalt", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_basalt_from_basalt.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/basil"), output: "theurgy:alchemical_sulfur_basil", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_basil_from_crops_basil.json
    LiquefactionRecipe { input: Ingredient::Tag("c:dusts/bauxite"), output: "theurgy:alchemical_sulfur_bauxite", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_bauxite_from_dusts_bauxite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/bauxite"), output: "theurgy:alchemical_sulfur_bauxite", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_bauxite_from_ores_bauxite.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:beef"), output: "theurgy:alchemical_sulfur_beef", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_beef_from_beef.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:beetroot"), output: "theurgy:alchemical_sulfur_beetroot", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_beetroot_from_beetroot.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/bellpepper"), output: "theurgy:alchemical_sulfur_bellpepper", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_bellpepper_from_crops_bellpepper.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:birch_log"), output: "theurgy:alchemical_sulfur_birch_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_birch_log_from_birch_log.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/blackbean"), output: "theurgy:alchemical_sulfur_blackbean", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_blackbean_from_crops_blackbean.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/blackberry"), output: "theurgy:alchemical_sulfur_blackberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_blackberry_from_crops_blackberry.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:blackstone"), output: "theurgy:alchemical_sulfur_blackstone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_blackstone_from_blackstone.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:blaze_rod"), output: "theurgy:alchemical_sulfur_blaze_rod", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_blaze_rod_from_blaze_rod.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/blueberry"), output: "theurgy:alchemical_sulfur_blueberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_blueberry_from_crops_blueberry.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/bluebright"), output: "theurgy:alchemical_sulfur_bluebright", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_bluebright_from_logs_bluebright.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:bone"), output: "theurgy:alchemical_sulfur_bone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_bone_from_bone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/broccoli"), output: "theurgy:alchemical_sulfur_broccoli", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_broccoli_from_crops_broccoli.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cabbage"), output: "theurgy:alchemical_sulfur_cabbage", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cabbage_from_crops_cabbage.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/calorite"), output: "theurgy:alchemical_sulfur_calorite", output_count: 1, time: 100, solvent_mb: 50 }, // alchemical_sulfur_calorite_from_ingots_calorite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/calorite"), output: "theurgy:alchemical_sulfur_calorite", output_count: 5, time: 100, solvent_mb: 50 }, // alchemical_sulfur_calorite_from_ores_calorite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/calorite"), output: "theurgy:alchemical_sulfur_calorite", output_count: 5, time: 100, solvent_mb: 50 }, // alchemical_sulfur_calorite_from_raw_materials_calorite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/canopy_tree"), output: "theurgy:alchemical_sulfur_canopy_tree", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_canopy_tree_from_logs_canopy_tree.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cantaloupe"), output: "theurgy:alchemical_sulfur_cantaloupe", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cantaloupe_from_crops_cantaloupe.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:carrot"), output: "theurgy:alchemical_sulfur_carrot", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_carrot_from_carrot.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cashew"), output: "theurgy:alchemical_sulfur_cashew", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cashew_from_crops_cashew.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cauliflower"), output: "theurgy:alchemical_sulfur_cauliflower", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cauliflower_from_crops_cauliflower.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/celery"), output: "theurgy:alchemical_sulfur_celery", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_celery_from_crops_celery.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/certus_quartz"), output: "theurgy:alchemical_sulfur_certus_quartz", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_certus_quartz_from_gems_certus_quartz.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/certus_quartz"), output: "theurgy:alchemical_sulfur_certus_quartz", output_count: 6, time: 100, solvent_mb: 15 }, // alchemical_sulfur_certus_quartz_from_ores_certus_quartz.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cherry"), output: "theurgy:alchemical_sulfur_cherry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cherry_from_crops_cherry.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:cherry_log"), output: "theurgy:alchemical_sulfur_cherry_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cherry_log_from_cherry_log.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:chicken"), output: "theurgy:alchemical_sulfur_chicken", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_chicken_from_chicken.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/chile_pepper"), output: "theurgy:alchemical_sulfur_chile_pepper", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_chile_pepper_from_crops_chile_pepper.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/chimerite"), output: "theurgy:alchemical_sulfur_chimerite", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_chimerite_from_gems_chimerite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/cinnabar"), output: "theurgy:alchemical_sulfur_cinnabar", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cinnabar_from_gems_cinnabar.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/cinnabar"), output: "theurgy:alchemical_sulfur_cinnabar", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cinnabar_from_ores_cinnabar.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/cinnabar"), output: "theurgy:alchemical_sulfur_cinnabar", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cinnabar_from_raw_materials_cinnabar.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/cinnamon"), output: "theurgy:alchemical_sulfur_cinnamon", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cinnamon_from_logs_cinnamon.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:clay_ball"), output: "theurgy:alchemical_sulfur_clay_ball", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_clay_ball_from_clay_ball.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:charcoal"), output: "theurgy:alchemical_sulfur_coals", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coals_from_charcoal.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:coal"), output: "theurgy:alchemical_sulfur_coals", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coals_from_coal.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:coal_ore"), output: "theurgy:alchemical_sulfur_coals", output_count: 4, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coals_from_coal_ore.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:deepslate_coal_ore"), output: "theurgy:alchemical_sulfur_coals", output_count: 4, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coals_from_deepslate_coal_ore.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:coarse_dirt"), output: "theurgy:alchemical_sulfur_coarse_dirt", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coarse_dirt_from_coarse_dirt.json
    LiquefactionRecipe { input: Ingredient::Tag("c:cobblestones/deepslate"), output: "theurgy:alchemical_sulfur_cobbled_deepslate", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cobbled_deepslate_from_cobblestones_deepslate.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:cocoa_beans"), output: "theurgy:alchemical_sulfur_cocoa_beans", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cocoa_beans_from_cocoa_beans.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/coconut"), output: "theurgy:alchemical_sulfur_coconut", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coconut_from_crops_coconut.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:cod"), output: "theurgy:alchemical_sulfur_cod", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cod_from_cod.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/coffee_beans"), output: "theurgy:alchemical_sulfur_coffee_beans", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_coffee_beans_from_crops_coffee_beans.json
    LiquefactionRecipe { input: Ingredient::Tag("c:sands/colorless"), output: "theurgy:alchemical_sulfur_colorless", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_colorless_from_sands_colorless.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/comet"), output: "theurgy:alchemical_sulfur_comet", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_comet_from_logs_comet.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/copper"), output: "theurgy:alchemical_sulfur_copper", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_copper_from_ingots_copper.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/copper"), output: "theurgy:alchemical_sulfur_copper", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_copper_from_ores_copper.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/copper"), output: "theurgy:alchemical_sulfur_copper", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_copper_from_raw_materials_copper.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/corn"), output: "theurgy:alchemical_sulfur_corn", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_corn_from_crops_corn.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cranberry"), output: "theurgy:alchemical_sulfur_cranberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cranberry_from_crops_cranberry.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/crimson_iron"), output: "theurgy:alchemical_sulfur_crimson_iron", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_crimson_iron_from_ingots_crimson_iron.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/crimson_iron"), output: "theurgy:alchemical_sulfur_crimson_iron", output_count: 5, time: 100, solvent_mb: 20 }, // alchemical_sulfur_crimson_iron_from_ores_crimson_iron.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/crimson_iron"), output: "theurgy:alchemical_sulfur_crimson_iron", output_count: 3, time: 100, solvent_mb: 20 }, // alchemical_sulfur_crimson_iron_from_raw_materials_crimson_iron.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:crimson_nylium"), output: "theurgy:alchemical_sulfur_crimson_nylium", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crimson_nylium_from_crimson_nylium.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:crimson_stem"), output: "theurgy:alchemical_sulfur_crimson_stem", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crimson_stem_from_crimson_stem.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/fig"), output: "theurgy:alchemical_sulfur_crops_fig", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crops_fig_from_crops_fig.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:crying_obsidian"), output: "theurgy:alchemical_sulfur_crying_obsidian", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crying_obsidian_from_crying_obsidian.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/crystallized"), output: "theurgy:alchemical_sulfur_crystallized", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crystallized_from_logs_crystallized.json
    LiquefactionRecipe { input: Ingredient::Item("theurgy:crystallized_lava"), output: "theurgy:alchemical_sulfur_crystallized_lava", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crystallized_lava_from_crystallized_lava.json
    LiquefactionRecipe { input: Ingredient::Item("theurgy:crystallized_water"), output: "theurgy:alchemical_sulfur_crystallized_water", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_crystallized_water_from_crystallized_water.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/cucumber"), output: "theurgy:alchemical_sulfur_cucumber", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_cucumber_from_crops_cucumber.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/currant"), output: "theurgy:alchemical_sulfur_currant", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_currant_from_crops_currant.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/dark"), output: "theurgy:alchemical_sulfur_dark", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_dark_from_gems_dark.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/dark_gem"), output: "theurgy:alchemical_sulfur_dark", output_count: 6, time: 100, solvent_mb: 15 }, // alchemical_sulfur_dark_from_ores_dark_gem.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:dark_oak_log"), output: "theurgy:alchemical_sulfur_dark_oak_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_dark_oak_log_from_dark_oak_log.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/darkwood"), output: "theurgy:alchemical_sulfur_darkwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_darkwood_from_logs_darkwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/date"), output: "theurgy:alchemical_sulfur_date", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_date_from_crops_date.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/dead"), output: "theurgy:alchemical_sulfur_dead", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_dead_from_logs_dead.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:deepslate"), output: "theurgy:alchemical_sulfur_deepslate", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_deepslate_from_deepslate.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/demonite"), output: "theurgy:alchemical_sulfur_demonite", output_count: 1, time: 100, solvent_mb: 50 }, // alchemical_sulfur_demonite_from_ingots_demonite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/demonite"), output: "theurgy:alchemical_sulfur_demonite", output_count: 3, time: 100, solvent_mb: 50 }, // alchemical_sulfur_demonite_from_raw_materials_demonite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/desh"), output: "theurgy:alchemical_sulfur_desh", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_desh_from_ingots_desh.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/desh"), output: "theurgy:alchemical_sulfur_desh", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_desh_from_ores_desh.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/desh"), output: "theurgy:alchemical_sulfur_desh", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_desh_from_raw_materials_desh.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/diamond"), output: "theurgy:alchemical_sulfur_diamond", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_diamond_from_gems_diamond.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/diamond"), output: "theurgy:alchemical_sulfur_diamond", output_count: 4, time: 100, solvent_mb: 100 }, // alchemical_sulfur_diamond_from_ores_diamond.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:diorite"), output: "theurgy:alchemical_sulfur_diorite", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_diorite_from_diorite.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:dirt"), output: "theurgy:alchemical_sulfur_dirt", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_dirt_from_dirt.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:dragon_egg"), output: "theurgy:alchemical_sulfur_dragon_egg", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_dragon_egg_from_dragon_egg.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/dragonfruit"), output: "theurgy:alchemical_sulfur_dragonfruit", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_dragonfruit_from_crops_dragonfruit.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/dreamwood"), output: "theurgy:alchemical_sulfur_dreamwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_dreamwood_from_logs_dreamwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/dusk"), output: "theurgy:alchemical_sulfur_dusk", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_dusk_from_logs_dusk.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/echo"), output: "theurgy:alchemical_sulfur_echo", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_echo_from_logs_echo.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:egg"), output: "theurgy:alchemical_sulfur_egg", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_egg_from_egg.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/eggplant"), output: "theurgy:alchemical_sulfur_eggplant", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_eggplant_from_crops_eggplant.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/elderberry"), output: "theurgy:alchemical_sulfur_elderberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_elderberry_from_crops_elderberry.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:elytra"), output: "theurgy:alchemical_sulfur_elytra", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_elytra_from_elytra.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/emerald"), output: "theurgy:alchemical_sulfur_emerald", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_emerald_from_gems_emerald.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/emerald"), output: "theurgy:alchemical_sulfur_emerald", output_count: 4, time: 100, solvent_mb: 100 }, // alchemical_sulfur_emerald_from_ores_emerald.json
    LiquefactionRecipe { input: Ingredient::Tag("c:end_stones"), output: "theurgy:alchemical_sulfur_end_stone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_end_stone_from_end_stones.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:ender_pearl"), output: "theurgy:alchemical_sulfur_ender_pearl", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_ender_pearl_from_ender_pearl.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:feather"), output: "theurgy:alchemical_sulfur_feather", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_feather_from_feather.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/fir"), output: "theurgy:alchemical_sulfur_fir", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_fir_from_logs_fir.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/flax"), output: "theurgy:alchemical_sulfur_flax", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_flax_from_crops_flax.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/fluix"), output: "theurgy:alchemical_sulfur_fluix", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_fluix_from_gems_fluix.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/fluorite"), output: "theurgy:alchemical_sulfur_fluorite", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_fluorite_from_gems_fluorite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/fluorite"), output: "theurgy:alchemical_sulfur_fluorite", output_count: 8, time: 100, solvent_mb: 10 }, // alchemical_sulfur_fluorite_from_ores_fluorite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/frostbright"), output: "theurgy:alchemical_sulfur_frostbright", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_frostbright_from_logs_frostbright.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/garlic"), output: "theurgy:alchemical_sulfur_garlic", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_garlic_from_crops_garlic.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:ghast_tear"), output: "theurgy:alchemical_sulfur_ghast_tear", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_ghast_tear_from_ghast_tear.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/ginger"), output: "theurgy:alchemical_sulfur_ginger", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ginger_from_crops_ginger.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/glacian"), output: "theurgy:alchemical_sulfur_glacian", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_glacian_from_logs_glacian.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/glimmering_dreamwood"), output: "theurgy:alchemical_sulfur_glimmering_dreamwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_glimmering_dreamwood_from_logs_glimmering_dreamwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/glimmering_livingwood"), output: "theurgy:alchemical_sulfur_glimmering_livingwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_glimmering_livingwood_from_logs_glimmering_livingwood.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:glow_ink_sac"), output: "theurgy:alchemical_sulfur_glow_ink_sac", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_glow_ink_sac_from_glow_ink_sac.json
    LiquefactionRecipe { input: Ingredient::Tag("c:dusts/glowstone"), output: "theurgy:alchemical_sulfur_glowstone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_glowstone_from_dusts_glowstone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/gold"), output: "theurgy:alchemical_sulfur_gold", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_gold_from_ingots_gold.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/gold"), output: "theurgy:alchemical_sulfur_gold", output_count: 5, time: 100, solvent_mb: 15 }, // alchemical_sulfur_gold_from_ores_gold.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/gold"), output: "theurgy:alchemical_sulfur_gold", output_count: 3, time: 100, solvent_mb: 15 }, // alchemical_sulfur_gold_from_raw_materials_gold.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/golden_oak"), output: "theurgy:alchemical_sulfur_golden_oak", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_golden_oak_from_logs_golden_oak.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:granite"), output: "theurgy:alchemical_sulfur_granite", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_granite_from_granite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/grape"), output: "theurgy:alchemical_sulfur_grape", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_grape_from_crops_grape.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/grapefruit"), output: "theurgy:alchemical_sulfur_grapefruit", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_grapefruit_from_crops_grapefruit.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:grass_block"), output: "theurgy:alchemical_sulfur_grass_block", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_grass_block_from_grass_block.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:gravel"), output: "theurgy:alchemical_sulfur_gravel", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_gravel_from_gravel.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/greenbean"), output: "theurgy:alchemical_sulfur_greenbean", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_greenbean_from_crops_greenbean.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/greenonion"), output: "theurgy:alchemical_sulfur_greenonion", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_greenonion_from_crops_greenonion.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/grongle"), output: "theurgy:alchemical_sulfur_grongle", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_grongle_from_logs_grongle.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:gunpowder"), output: "theurgy:alchemical_sulfur_gunpowder", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_gunpowder_from_gunpowder.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:heart_of_the_sea"), output: "theurgy:alchemical_sulfur_heart_of_the_sea", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_heart_of_the_sea_from_heart_of_the_sea.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/hellbark"), output: "theurgy:alchemical_sulfur_hellbark", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_hellbark_from_logs_hellbark.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/honeydew"), output: "theurgy:alchemical_sulfur_honeydew", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_honeydew_from_crops_honeydew.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/hops"), output: "theurgy:alchemical_sulfur_hops", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_hops_from_crops_hops.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:blue_ice"), output: "theurgy:alchemical_sulfur_ice", output_count: 64, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ice_from_blue_ice.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:ice"), output: "theurgy:alchemical_sulfur_ice", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ice_from_ice.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:packed_ice"), output: "theurgy:alchemical_sulfur_ice", output_count: 9, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ice_from_packed_ice.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/iesnium"), output: "theurgy:alchemical_sulfur_iesnium", output_count: 1, time: 100, solvent_mb: 50 }, // alchemical_sulfur_iesnium_from_ingots_iesnium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/iesnium"), output: "theurgy:alchemical_sulfur_iesnium", output_count: 5, time: 100, solvent_mb: 50 }, // alchemical_sulfur_iesnium_from_ores_iesnium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/iesnium"), output: "theurgy:alchemical_sulfur_iesnium", output_count: 5, time: 100, solvent_mb: 50 }, // alchemical_sulfur_iesnium_from_raw_materials_iesnium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/illwood"), output: "theurgy:alchemical_sulfur_illwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_illwood_from_logs_illwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:cobblestones/infested"), output: "theurgy:alchemical_sulfur_infested", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_infested_from_cobblestones_infested.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:infested_stone"), output: "theurgy:alchemical_sulfur_infested_stone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_infested_stone_from_infested_stone.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:ink_sac"), output: "theurgy:alchemical_sulfur_ink_sac", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_ink_sac_from_ink_sac.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/iridium"), output: "theurgy:alchemical_sulfur_iridium", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_iridium_from_ingots_iridium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/iridium"), output: "theurgy:alchemical_sulfur_iridium", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_iridium_from_ores_iridium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/iridium"), output: "theurgy:alchemical_sulfur_iridium", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_iridium_from_raw_materials_iridium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/iron"), output: "theurgy:alchemical_sulfur_iron", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_iron_from_ingots_iron.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/iron"), output: "theurgy:alchemical_sulfur_iron", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_iron_from_ores_iron.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/iron"), output: "theurgy:alchemical_sulfur_iron", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_iron_from_raw_materials_iron.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/jacaranda"), output: "theurgy:alchemical_sulfur_jacaranda", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_jacaranda_from_logs_jacaranda.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:jungle_log"), output: "theurgy:alchemical_sulfur_jungle_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_jungle_log_from_jungle_log.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/juniper"), output: "theurgy:alchemical_sulfur_juniper", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_juniper_from_crops_juniper.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/kale"), output: "theurgy:alchemical_sulfur_kale", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_kale_from_crops_kale.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/kiwi"), output: "theurgy:alchemical_sulfur_kiwi", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_kiwi_from_crops_kiwi.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/kumquat"), output: "theurgy:alchemical_sulfur_kumquat", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_kumquat_from_crops_kumquat.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/lapis"), output: "theurgy:alchemical_sulfur_lapis", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lapis_from_gems_lapis.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/lapis"), output: "theurgy:alchemical_sulfur_lapis", output_count: 12, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lapis_from_ores_lapis.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/lead"), output: "theurgy:alchemical_sulfur_lead", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lead_from_ingots_lead.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/lead"), output: "theurgy:alchemical_sulfur_lead", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lead_from_ores_lead.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/lead"), output: "theurgy:alchemical_sulfur_lead", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lead_from_raw_materials_lead.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:leather"), output: "theurgy:alchemical_sulfur_leather", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_leather_from_leather.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/leek"), output: "theurgy:alchemical_sulfur_leek", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_leek_from_crops_leek.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/lemon"), output: "theurgy:alchemical_sulfur_lemon", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lemon_from_crops_lemon.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/lettuce"), output: "theurgy:alchemical_sulfur_lettuce", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lettuce_from_crops_lettuce.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/lignite_coal"), output: "theurgy:alchemical_sulfur_lignite_coal", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lignite_coal_from_gems_lignite_coal.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/lime"), output: "theurgy:alchemical_sulfur_lime", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lime_from_crops_lime.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/livingwood"), output: "theurgy:alchemical_sulfur_livingwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_livingwood_from_logs_livingwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/fig"), output: "theurgy:alchemical_sulfur_logs_fig", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_logs_fig_from_logs_fig.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/lunar"), output: "theurgy:alchemical_sulfur_lunar", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_lunar_from_logs_lunar.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/magic"), output: "theurgy:alchemical_sulfur_magic", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_magic_from_logs_magic.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:magma_block"), output: "theurgy:alchemical_sulfur_magma_block", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_magma_block_from_magma_block.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:magma_cream"), output: "theurgy:alchemical_sulfur_magma_cream", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_magma_cream_from_magma_cream.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/mahogany"), output: "theurgy:alchemical_sulfur_mahogany", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mahogany_from_logs_mahogany.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/mandarin"), output: "theurgy:alchemical_sulfur_mandarin", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mandarin_from_crops_mandarin.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/mango"), output: "theurgy:alchemical_sulfur_mango", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mango_from_crops_mango.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:mangrove_log"), output: "theurgy:alchemical_sulfur_mangrove_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mangrove_log_from_mangrove_log.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/maple"), output: "theurgy:alchemical_sulfur_maple", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_maple_from_logs_maple.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/menril"), output: "theurgy:alchemical_sulfur_menril", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_menril_from_logs_menril.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/minewood"), output: "theurgy:alchemical_sulfur_minewood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_minewood_from_logs_minewood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:dusts/monazite"), output: "theurgy:alchemical_sulfur_monazite", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_monazite_from_dusts_monazite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/monazite"), output: "theurgy:alchemical_sulfur_monazite", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_monazite_from_ores_monazite.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:moss_block"), output: "theurgy:alchemical_sulfur_moss_block", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_moss_block_from_moss_block.json
    LiquefactionRecipe { input: Ingredient::Tag("c:cobblestones/mossy"), output: "theurgy:alchemical_sulfur_mossy", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mossy_from_cobblestones_mossy.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:mud"), output: "theurgy:alchemical_sulfur_mud", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mud_from_mud.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:muddy_mangrove_roots"), output: "theurgy:alchemical_sulfur_muddy_mangrove_roots", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_muddy_mangrove_roots_from_muddy_mangrove_roots.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/mustard"), output: "theurgy:alchemical_sulfur_mustard", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mustard_from_crops_mustard.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:mutton"), output: "theurgy:alchemical_sulfur_mutton", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mutton_from_mutton.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:mycelium"), output: "theurgy:alchemical_sulfur_mycelium", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_mycelium_from_mycelium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/nectarine"), output: "theurgy:alchemical_sulfur_nectarine", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_nectarine_from_crops_nectarine.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:nether_star"), output: "theurgy:alchemical_sulfur_nether_star", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_nether_star_from_nether_star.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:nether_wart"), output: "theurgy:alchemical_sulfur_nether_wart", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_nether_wart_from_nether_wart.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/netherite"), output: "theurgy:alchemical_sulfur_netherite", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_netherite_from_ingots_netherite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/netherite_scrap"), output: "theurgy:alchemical_sulfur_netherite", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_netherite_from_ores_netherite_scrap.json
    LiquefactionRecipe { input: Ingredient::Tag("c:netherracks"), output: "theurgy:alchemical_sulfur_netherrack", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_netherrack_from_netherracks.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/netherwood"), output: "theurgy:alchemical_sulfur_netherwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_netherwood_from_logs_netherwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/nickel"), output: "theurgy:alchemical_sulfur_nickel", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_nickel_from_ingots_nickel.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/nickel"), output: "theurgy:alchemical_sulfur_nickel", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_nickel_from_ores_nickel.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/nickel"), output: "theurgy:alchemical_sulfur_nickel", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_nickel_from_raw_materials_nickel.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/niter"), output: "theurgy:alchemical_sulfur_niter", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_niter_from_gems_niter.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/niter"), output: "theurgy:alchemical_sulfur_niter", output_count: 6, time: 100, solvent_mb: 15 }, // alchemical_sulfur_niter_from_ores_niter.json
    LiquefactionRecipe { input: Ingredient::Tag("c:cobblestones/normal"), output: "theurgy:alchemical_sulfur_normal", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_normal_from_cobblestones_normal.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/nutmeg"), output: "theurgy:alchemical_sulfur_nutmeg", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_nutmeg_from_crops_nutmeg.json
    LiquefactionRecipe { input: Ingredient::Tag("minecraft:oak_logs"), output: "theurgy:alchemical_sulfur_oak_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_oak_log_from_oak_logs.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/oat"), output: "theurgy:alchemical_sulfur_oat", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_oat_from_crops_oat.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:obsidian"), output: "theurgy:alchemical_sulfur_obsidian", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_obsidian_from_obsidian.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/olive"), output: "theurgy:alchemical_sulfur_olive", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_olive_from_crops_olive.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/onion"), output: "theurgy:alchemical_sulfur_onion", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_onion_from_crops_onion.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/orange"), output: "theurgy:alchemical_sulfur_orange", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_orange_from_crops_orange.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/osmium"), output: "theurgy:alchemical_sulfur_osmium", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_osmium_from_ingots_osmium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/osmium"), output: "theurgy:alchemical_sulfur_osmium", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_osmium_from_ores_osmium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/osmium"), output: "theurgy:alchemical_sulfur_osmium", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_osmium_from_raw_materials_osmium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/ostrum"), output: "theurgy:alchemical_sulfur_ostrum", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ostrum_from_ingots_ostrum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/ostrum"), output: "theurgy:alchemical_sulfur_ostrum", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ostrum_from_ores_ostrum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/ostrum"), output: "theurgy:alchemical_sulfur_ostrum", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_ostrum_from_raw_materials_ostrum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/otherworld"), output: "theurgy:alchemical_sulfur_otherworld", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_otherworld_from_logs_otherworld.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/palm"), output: "theurgy:alchemical_sulfur_palm", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_palm_from_logs_palm.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/peach"), output: "theurgy:alchemical_sulfur_peach", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_peach_from_crops_peach.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/peanut"), output: "theurgy:alchemical_sulfur_peanut", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_peanut_from_crops_peanut.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/pear"), output: "theurgy:alchemical_sulfur_pear", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_pear_from_crops_pear.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/pecan"), output: "theurgy:alchemical_sulfur_pecan", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_pecan_from_crops_pecan.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/pepper"), output: "theurgy:alchemical_sulfur_pepper", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_pepper_from_crops_pepper.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/peridot"), output: "theurgy:alchemical_sulfur_peridot", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_peridot_from_gems_peridot.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/peridot"), output: "theurgy:alchemical_sulfur_peridot", output_count: 8, time: 100, solvent_mb: 15 }, // alchemical_sulfur_peridot_from_ores_peridot.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/persimmon"), output: "theurgy:alchemical_sulfur_persimmon", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_persimmon_from_crops_persimmon.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:phantom_membrane"), output: "theurgy:alchemical_sulfur_phantom_membrane", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_phantom_membrane_from_phantom_membrane.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/pineapple"), output: "theurgy:alchemical_sulfur_pineapple", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_pineapple_from_crops_pineapple.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/platinum"), output: "theurgy:alchemical_sulfur_platinum", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_platinum_from_ingots_platinum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/platinum"), output: "theurgy:alchemical_sulfur_platinum", output_count: 5, time: 100, solvent_mb: 20 }, // alchemical_sulfur_platinum_from_ores_platinum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/platinum"), output: "theurgy:alchemical_sulfur_platinum", output_count: 3, time: 100, solvent_mb: 20 }, // alchemical_sulfur_platinum_from_raw_materials_platinum.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/plum"), output: "theurgy:alchemical_sulfur_plum", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_plum_from_crops_plum.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:podzol"), output: "theurgy:alchemical_sulfur_podzol", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_podzol_from_podzol.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:porkchop"), output: "theurgy:alchemical_sulfur_porkchop", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_porkchop_from_porkchop.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:potato"), output: "theurgy:alchemical_sulfur_potato", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_potato_from_potato.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/prismarine"), output: "theurgy:alchemical_sulfur_prismarine", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_prismarine_from_gems_prismarine.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:prismarine_shard"), output: "theurgy:alchemical_sulfur_prismarine_shard", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_prismarine_shard_from_prismarine_shard.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:pufferfish"), output: "theurgy:alchemical_sulfur_pufferfish", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_pufferfish_from_pufferfish.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:purpur_block"), output: "theurgy:alchemical_sulfur_purpur_block", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_purpur_block_from_purpur_block.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/quartz"), output: "theurgy:alchemical_sulfur_quartz", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_quartz_from_gems_quartz.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/quartz"), output: "theurgy:alchemical_sulfur_quartz", output_count: 10, time: 100, solvent_mb: 10 }, // alchemical_sulfur_quartz_from_ores_quartz.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:rabbit_foot"), output: "theurgy:alchemical_sulfur_rabbit_foot", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_rabbit_foot_from_rabbit_foot.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:rabbit"), output: "theurgy:alchemical_sulfur_rabbit", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rabbit_from_rabbit.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:rabbit_hide"), output: "theurgy:alchemical_sulfur_rabbit_hide", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_rabbit_hide_from_rabbit_hide.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/radish"), output: "theurgy:alchemical_sulfur_radish", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_radish_from_crops_radish.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/raspberry"), output: "theurgy:alchemical_sulfur_raspberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_raspberry_from_crops_raspberry.json
    LiquefactionRecipe { input: Ingredient::Tag("c:sands/red"), output: "theurgy:alchemical_sulfur_red", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_red_from_sands_red.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:red_sandstone"), output: "theurgy:alchemical_sulfur_red_sandstone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_red_sandstone_from_red_sandstone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:dusts/redstone"), output: "theurgy:alchemical_sulfur_redstone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_redstone_from_dusts_redstone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/redstone"), output: "theurgy:alchemical_sulfur_redstone", output_count: 9, time: 100, solvent_mb: 10 }, // alchemical_sulfur_redstone_from_ores_redstone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/redwood"), output: "theurgy:alchemical_sulfur_redwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_redwood_from_logs_redwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/rhubarb"), output: "theurgy:alchemical_sulfur_rhubarb", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rhubarb_from_crops_rhubarb.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/rice"), output: "theurgy:alchemical_sulfur_rice", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rice_from_crops_rice.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:rooted_dirt"), output: "theurgy:alchemical_sulfur_rooted_dirt", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rooted_dirt_from_rooted_dirt.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:rotten_flesh"), output: "theurgy:alchemical_sulfur_rotten_flesh", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rotten_flesh_from_rotten_flesh.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/rowan"), output: "theurgy:alchemical_sulfur_rowan", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rowan_from_logs_rowan.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/rubberwood"), output: "theurgy:alchemical_sulfur_rubberwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rubberwood_from_logs_rubberwood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/ruby"), output: "theurgy:alchemical_sulfur_ruby", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_ruby_from_gems_ruby.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/ruby"), output: "theurgy:alchemical_sulfur_ruby", output_count: 8, time: 100, solvent_mb: 15 }, // alchemical_sulfur_ruby_from_ores_ruby.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/rutabaga"), output: "theurgy:alchemical_sulfur_rutabaga", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_rutabaga_from_crops_rutabaga.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/saguaro"), output: "theurgy:alchemical_sulfur_saguaro", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_saguaro_from_crops_saguaro.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/sal_ammoniac"), output: "theurgy:alchemical_sulfur_sal_ammoniac", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_sal_ammoniac_from_gems_sal_ammoniac.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/sal_ammoniac"), output: "theurgy:alchemical_sulfur_sal_ammoniac", output_count: 6, time: 100, solvent_mb: 15 }, // alchemical_sulfur_sal_ammoniac_from_ores_sal_ammoniac.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:salmon"), output: "theurgy:alchemical_sulfur_salmon", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_salmon_from_salmon.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:sandstone"), output: "theurgy:alchemical_sulfur_sandstone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_sandstone_from_sandstone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/sapphire"), output: "theurgy:alchemical_sulfur_sapphire", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_sapphire_from_gems_sapphire.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/sapphire"), output: "theurgy:alchemical_sulfur_sapphire", output_count: 8, time: 100, solvent_mb: 15 }, // alchemical_sulfur_sapphire_from_ores_sapphire.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:shulker_shell"), output: "theurgy:alchemical_sulfur_shulker_shell", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_shulker_shell_from_shulker_shell.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/silver"), output: "theurgy:alchemical_sulfur_silver", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_silver_from_ingots_silver.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/silver"), output: "theurgy:alchemical_sulfur_silver", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_silver_from_ores_silver.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/silver"), output: "theurgy:alchemical_sulfur_silver", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_silver_from_raw_materials_silver.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:skeleton_skull"), output: "theurgy:alchemical_sulfur_skeleton_skull", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_skeleton_skull_from_skeleton_skull.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/skyroot"), output: "theurgy:alchemical_sulfur_skyroot", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_skyroot_from_logs_skyroot.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:slime_ball"), output: "theurgy:alchemical_sulfur_slime_ball", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_slime_ball_from_slime_ball.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/smogstem"), output: "theurgy:alchemical_sulfur_smogstem", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_smogstem_from_logs_smogstem.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:snow"), output: "theurgy:alchemical_sulfur_snowball", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_snowball_from_snow.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/sortingwood"), output: "theurgy:alchemical_sulfur_sortingwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_sortingwood_from_logs_sortingwood.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:soul_sand"), output: "theurgy:alchemical_sulfur_soul_sand", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_soul_sand_from_soul_sand.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:soul_soil"), output: "theurgy:alchemical_sulfur_soul_soil", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_soul_soil_from_soul_soil.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/soybean"), output: "theurgy:alchemical_sulfur_soybean", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_soybean_from_crops_soybean.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:spider_eye"), output: "theurgy:alchemical_sulfur_spider_eye", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_spider_eye_from_spider_eye.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/spinach"), output: "theurgy:alchemical_sulfur_spinach", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_spinach_from_crops_spinach.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:spruce_log"), output: "theurgy:alchemical_sulfur_spruce_log", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_spruce_log_from_spruce_log.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/squash"), output: "theurgy:alchemical_sulfur_squash", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_squash_from_crops_squash.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/starlit"), output: "theurgy:alchemical_sulfur_starlit", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_starlit_from_logs_starlit.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:stone"), output: "theurgy:alchemical_sulfur_stone", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_stone_from_stone.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/strawberry"), output: "theurgy:alchemical_sulfur_strawberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_strawberry_from_crops_strawberry.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:string"), output: "theurgy:alchemical_sulfur_string", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_string_from_string.json
    LiquefactionRecipe { input: Ingredient::Tag("c:gems/sulfur"), output: "theurgy:alchemical_sulfur_sulfur", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_sulfur_from_gems_sulfur.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/sulfur"), output: "theurgy:alchemical_sulfur_sulfur", output_count: 6, time: 100, solvent_mb: 10 }, // alchemical_sulfur_sulfur_from_ores_sulfur.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/sweetpotato"), output: "theurgy:alchemical_sulfur_sweetpotato", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_sweetpotato_from_crops_sweetpotato.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/tea_leaves"), output: "theurgy:alchemical_sulfur_tea_leaves", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tea_leaves_from_crops_tea_leaves.json
    LiquefactionRecipe { input: Ingredient::Tag("minecraft:terracotta"), output: "theurgy:alchemical_sulfur_terracotta", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_terracotta_from_terracotta.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/timewood"), output: "theurgy:alchemical_sulfur_timewood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_timewood_from_logs_timewood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/tin"), output: "theurgy:alchemical_sulfur_tin", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tin_from_ingots_tin.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/tin"), output: "theurgy:alchemical_sulfur_tin", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tin_from_ores_tin.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/tin"), output: "theurgy:alchemical_sulfur_tin", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tin_from_raw_materials_tin.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/tomatillo"), output: "theurgy:alchemical_sulfur_tomatillo", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tomatillo_from_crops_tomatillo.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/tomato"), output: "theurgy:alchemical_sulfur_tomato", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tomato_from_crops_tomato.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/transwood"), output: "theurgy:alchemical_sulfur_transwood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_transwood_from_logs_transwood.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:tropical_fish"), output: "theurgy:alchemical_sulfur_tropical_fish", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_tropical_fish_from_tropical_fish.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/trumpet"), output: "theurgy:alchemical_sulfur_trumpet", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_trumpet_from_logs_trumpet.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/turmeric"), output: "theurgy:alchemical_sulfur_turmeric", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_turmeric_from_crops_turmeric.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/turnip"), output: "theurgy:alchemical_sulfur_turnip", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_turnip_from_crops_turnip.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:turtle_scute"), output: "theurgy:alchemical_sulfur_turtle_scute", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_turtle_scute_from_turtle_scute.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/twilight_oak"), output: "theurgy:alchemical_sulfur_twilight_oak", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_twilight_oak_from_logs_twilight_oak.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/umbran"), output: "theurgy:alchemical_sulfur_umbran", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_umbran_from_logs_umbran.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/undead"), output: "theurgy:alchemical_sulfur_undead", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_undead_from_logs_undead.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/unobtainium"), output: "theurgy:alchemical_sulfur_unobtainium", output_count: 1, time: 100, solvent_mb: 100 }, // alchemical_sulfur_unobtainium_from_ingots_unobtainium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/unobtainium"), output: "theurgy:alchemical_sulfur_unobtainium", output_count: 5, time: 100, solvent_mb: 100 }, // alchemical_sulfur_unobtainium_from_ores_unobtainium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/unobtainium"), output: "theurgy:alchemical_sulfur_unobtainium", output_count: 3, time: 100, solvent_mb: 100 }, // alchemical_sulfur_unobtainium_from_raw_materials_unobtainium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/uraninite"), output: "theurgy:alchemical_sulfur_uraninite", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_uraninite_from_ingots_uraninite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/uraninite_dense"), output: "theurgy:alchemical_sulfur_uraninite", output_count: 13, time: 100, solvent_mb: 20 }, // alchemical_sulfur_uraninite_from_ores_uraninite_dense.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/uraninite_poor"), output: "theurgy:alchemical_sulfur_uraninite", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_uraninite_from_ores_uraninite_poor.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/uraninite_regular"), output: "theurgy:alchemical_sulfur_uraninite", output_count: 7, time: 100, solvent_mb: 15 }, // alchemical_sulfur_uraninite_from_ores_uraninite_regular.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/uraninite"), output: "theurgy:alchemical_sulfur_uraninite", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_uraninite_from_raw_materials_uraninite.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/uranium"), output: "theurgy:alchemical_sulfur_uranium", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_uranium_from_ingots_uranium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/uranium"), output: "theurgy:alchemical_sulfur_uranium", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_uranium_from_ores_uranium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/uranium"), output: "theurgy:alchemical_sulfur_uranium", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_uranium_from_raw_materials_uranium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/vanilla"), output: "theurgy:alchemical_sulfur_vanilla", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_vanilla_from_crops_vanilla.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/vibranium"), output: "theurgy:alchemical_sulfur_vibranium", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_vibranium_from_ingots_vibranium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/vibranium"), output: "theurgy:alchemical_sulfur_vibranium", output_count: 5, time: 100, solvent_mb: 20 }, // alchemical_sulfur_vibranium_from_ores_vibranium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/vibranium"), output: "theurgy:alchemical_sulfur_vibranium", output_count: 3, time: 100, solvent_mb: 20 }, // alchemical_sulfur_vibranium_from_raw_materials_vibranium.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/walnut"), output: "theurgy:alchemical_sulfur_walnut", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_walnut_from_logs_walnut.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:warped_nylium"), output: "theurgy:alchemical_sulfur_warped_nylium", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_warped_nylium_from_warped_nylium.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:warped_stem"), output: "theurgy:alchemical_sulfur_warped_stem", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_warped_stem_from_warped_stem.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:wheat"), output: "theurgy:alchemical_sulfur_wheat", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_wheat_from_wheat.json
    LiquefactionRecipe { input: Ingredient::Tag("minecraft:wool"), output: "theurgy:alchemical_sulfur_white_wool", output_count: 1, time: 100, solvent_mb: 15 }, // alchemical_sulfur_white_wool_from_wool.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/wigglewood"), output: "theurgy:alchemical_sulfur_wigglewood", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_wigglewood_from_logs_wigglewood.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/willow"), output: "theurgy:alchemical_sulfur_willow", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_willow_from_logs_willow.json
    LiquefactionRecipe { input: Ingredient::Item("minecraft:wither_skeleton_skull"), output: "theurgy:alchemical_sulfur_wither_skeleton_skull", output_count: 1, time: 100, solvent_mb: 20 }, // alchemical_sulfur_wither_skeleton_skull_from_wither_skeleton_skull.json
    LiquefactionRecipe { input: Ingredient::Tag("c:logs/wolfberry"), output: "theurgy:alchemical_sulfur_wolfberry", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_wolfberry_from_logs_wolfberry.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/yam"), output: "theurgy:alchemical_sulfur_yam", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_yam_from_crops_yam.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ingots/zinc"), output: "theurgy:alchemical_sulfur_zinc", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_zinc_from_ingots_zinc.json
    LiquefactionRecipe { input: Ingredient::Tag("c:ores/zinc"), output: "theurgy:alchemical_sulfur_zinc", output_count: 5, time: 100, solvent_mb: 10 }, // alchemical_sulfur_zinc_from_ores_zinc.json
    LiquefactionRecipe { input: Ingredient::Tag("c:raw_materials/zinc"), output: "theurgy:alchemical_sulfur_zinc", output_count: 3, time: 100, solvent_mb: 10 }, // alchemical_sulfur_zinc_from_raw_materials_zinc.json
    LiquefactionRecipe { input: Ingredient::Tag("c:crops/zucchini"), output: "theurgy:alchemical_sulfur_zucchini", output_count: 1, time: 100, solvent_mb: 10 }, // alchemical_sulfur_zucchini_from_crops_zucchini.json
];
// END GENERATED LIQUEFACTION RECIPES

/// The first liquefaction recipe the item matches, as the cauldron's cached
/// check picks one.
#[must_use]
pub fn recipe_for_liquefaction(
    item: &str,
    in_tag: InTag<'_>,
) -> Option<&'static LiquefactionRecipe> {
    LIQUEFACTION_RECIPES
        .iter()
        .find(|recipe| recipe.input.accepts(item, in_tag))
}

/// Whether the whole result fits the output slot (`insertItemStacked`).
#[must_use]
pub fn result_fits(recipe: &LiquefactionRecipe, output: Option<(&str, u32)>) -> bool {
    match output {
        None => recipe.output_count <= SLOT_LIMIT,
        Some((item, count)) => {
            item == recipe.output && count.saturating_add(recipe.output_count) <= SLOT_LIMIT
        }
    }
}

/// Whether `solvent` (`fluid id, millibuckets`) covers the recipe's solvent
/// (`SizedFluidIngredient.test` on the tank's first stack): the right fluid,
/// at least the amount.
#[must_use]
pub fn solvent_covers(recipe: &LiquefactionRecipe, solvent: Option<(&str, u32)>) -> bool {
    solvent.is_some_and(|(fluid, mb)| fluid == SAL_AMMONIAC && mb >= recipe.solvent_mb)
}

/// One bucket of solvent, in millibuckets (`FluidType.BUCKET_VOLUME`).
pub const BUCKET_MB: u32 = 1000;

/// What a bucket click on the cauldron may do, decided from the held stack
/// and the tank alone (the glue then moves fluid and swaps the hand in one
/// transaction, as upstream's `FluidUtil` interaction does).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketMove {
    /// A sal ammoniac bucket goes in whole: the tank is empty or holds sal
    /// ammoniac with a bucket of room.
    Fill,
    /// An empty bucket draws one whole bucket of sal ammoniac out.
    Drain,
    /// Nothing moves whole (wrong fluid, a part bucket in the tank, no room):
    /// the click is the tank's, so nothing is poured beside it either.
    Refused,
}

/// Decide a bucket click: `tank` is the tank's `(fluid, millibuckets)`, or
/// nothing for an empty tank.
#[must_use]
pub fn bucket_move(
    held_sal_bucket: bool,
    held_empty_bucket: bool,
    tank: Option<(&str, u32)>,
) -> BucketMove {
    match (held_sal_bucket, held_empty_bucket) {
        (true, false) => match tank {
            None => BucketMove::Fill,
            Some((fluid, mb))
                if fluid == SAL_AMMONIAC && mb + BUCKET_MB <= SOLVENT_TANK_CAPACITY_MB =>
            {
                BucketMove::Fill
            }
            _ => BucketMove::Refused,
        },
        (false, true) => match tank {
            Some((fluid, mb)) if fluid == SAL_AMMONIAC && mb >= BUCKET_MB => BucketMove::Drain,
            _ => BucketMove::Refused,
        },
        _ => BucketMove::Refused,
    }
}

/// What one server tick of the cauldron did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauldronStep {
    /// No progress this tick (cold, no input, no recipe, no/insufficient
    /// solvent, or the output is full).
    Stopped,
    /// Progress advanced but the recipe has not finished.
    Working,
    /// The recipe finished: consume one input item, drain
    /// `recipe.solvent_mb` of sal ammoniac, insert `recipe.output_count` of
    /// `recipe.output`.
    Craft(&'static LiquefactionRecipe),
}

/// The cauldron's persisted counters, as the crystallised behaviour saves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cauldron {
    pub progress: u16,
    pub total: u16,
}

impl Cauldron {
    /// A fresh cauldron: no progress, the default liquefaction time.
    #[must_use]
    pub fn new() -> Self {
        Cauldron {
            progress: 0,
            total: LIQUEFACTION_DEFAULT_TIME,
        }
    }

    /// The input slot's item changed: the recipe's time becomes the total, or
    /// the default when the item has no liquefaction recipe, and the progress
    /// starts over.
    pub fn input_changed(&mut self, item: &str, in_tag: InTag<'_>) {
        self.total =
            recipe_for_liquefaction(item, in_tag).map_or(LIQUEFACTION_DEFAULT_TIME, |r| r.time);
        self.progress = 0;
    }

    /// One server tick while heated like the oven's: progress only advances
    /// heated, with a matching recipe, one item, enough solvent and room for
    /// the whole result; anything else resets the progress to 0.
    pub fn tick(
        &mut self,
        heated: bool,
        input: Option<(&str, u32)>,
        solvent: Option<(&str, u32)>,
        output: Option<(&str, u32)>,
        in_tag: InTag<'_>,
    ) -> CauldronStep {
        let Some((item, held)) = input else {
            return self.stop();
        };
        if held == 0 {
            return self.stop();
        }
        let Some(recipe) = recipe_for_liquefaction(item, in_tag) else {
            return self.stop();
        };
        let craftable = solvent_covers(recipe, solvent) && result_fits(recipe, output);
        if !heated || !craftable {
            return self.stop();
        }
        self.progress = self.progress.saturating_add(1);
        if self.progress < self.total {
            return CauldronStep::Working;
        }
        self.progress = 0;
        self.total = recipe.time;
        CauldronStep::Craft(recipe)
    }

    fn stop(&mut self) -> CauldronStep {
        self.progress = 0;
        CauldronStep::Stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_tag(item: &str, tag: &str) -> bool {
        let members: &[&str] = match tag {
            "c:dusts/redstone" => &["minecraft:redstone"],
            _ => &[],
        };
        members.contains(&item)
    }

    /// `liquefaction/*.json`: 358 recipes, all 100 ticks, solvent amounts
    /// 279×10 / 37×15 / 18×20 / 8×50 / 16×100 mB of sal ammoniac.
    #[test]
    fn every_jar_liquefaction_recipe_is_carried() {
        assert_eq!(LIQUEFACTION_RECIPES.len(), 358, "the jar ships 358");
        assert!(LIQUEFACTION_RECIPES.iter().all(|r| r.time == 100));
        for (mb, want) in [(10, 279), (15, 37), (20, 18), (50, 8), (100, 16)] {
            assert_eq!(
                LIQUEFACTION_RECIPES
                    .iter()
                    .filter(|r| r.solvent_mb == mb)
                    .count(),
                want,
                "{mb} mB solvent recipes"
            );
        }
        assert_eq!(
            LIQUEFACTION_RECIPES
                .iter()
                .filter(|r| matches!(r.input, Ingredient::Tag(_)))
                .count(),
            265,
            "265 recipes name a tag, 93 name an item"
        );
    }

    /// `alchemical_sulfur_potato_from_potato.json`: 1 potato + 10 mB → 1 sulfur.
    #[test]
    fn potato_gives_its_sulfur_for_ten_mb() {
        let recipe = recipe_for_liquefaction("minecraft:potato", &|_: &str, _: &str| false)
            .expect("potato liquefies");
        assert_eq!(recipe.output, "theurgy:alchemical_sulfur_potato");
        assert_eq!((recipe.output_count, recipe.solvent_mb), (1, 10));
    }

    /// `alchemical_sulfur_dragon_egg_from_dragon_egg.json`: the 100 mB recipe.
    #[test]
    fn dragon_egg_needs_a_hundred_mb() {
        let recipe = recipe_for_liquefaction("minecraft:dragon_egg", &|_: &str, _: &str| false)
            .expect("dragon egg liquefies");
        assert_eq!(recipe.solvent_mb, 100);
        assert!(solvent_covers(recipe, Some((SAL_AMMONIAC, 100))));
        assert!(!solvent_covers(recipe, Some((SAL_AMMONIAC, 99))));
    }

    /// A tag ingredient works through the caller's tag answer.
    #[test]
    fn a_tag_ingredient_matches_through_in_tag() {
        let recipe = recipe_for_liquefaction("minecraft:redstone", &in_tag)
            .expect("redstone matches #c:dusts/redstone");
        assert_eq!(recipe.output, "theurgy:alchemical_sulfur_redstone");
    }

    /// No solvent in the tank: a heated cauldron never progresses.
    #[test]
    fn no_fluid_never_progresses() {
        let none = &|_: &str, _: &str| false;
        let mut cauldron = Cauldron::new();
        cauldron.input_changed("minecraft:potato", none);
        for _ in 0..200 {
            assert_eq!(
                cauldron.tick(true, Some(("minecraft:potato", 1)), None, None, none),
                CauldronStep::Stopped
            );
        }
        assert_eq!(cauldron.progress, 0);
    }

    /// The wrong fluid, or too little of the right one, is no solvent.
    #[test]
    fn wrong_or_thin_solvent_never_progresses() {
        let none = &|_: &str, _: &str| false;
        for solvent in [
            Some(("minecraft:water", 1000)),
            Some((SAL_AMMONIAC, 9)),
            Some(("minecraft:empty", 1000)),
        ] {
            let mut cauldron = Cauldron::new();
            cauldron.input_changed("minecraft:potato", none);
            assert_eq!(
                cauldron.tick(true, Some(("minecraft:potato", 1)), solvent, None, none),
                CauldronStep::Stopped,
                "solvent {solvent:?} must not progress a potato craft"
            );
        }
    }

    /// One liquefaction takes the recipe's 100 heated ticks, then crafts and
    /// reports the solvent to drain.
    #[test]
    fn a_craft_takes_a_hundred_heated_ticks() {
        let none = &|_: &str, _: &str| false;
        let mut cauldron = Cauldron::new();
        cauldron.input_changed("minecraft:potato", none);
        let input = Some(("minecraft:potato", 1));
        let solvent = Some((SAL_AMMONIAC, 1000));
        for _ in 0..LIQUEFACTION_DEFAULT_TIME - 1 {
            assert_eq!(
                cauldron.tick(true, input, solvent, None, none),
                CauldronStep::Working
            );
        }
        let CauldronStep::Craft(recipe) = cauldron.tick(true, input, solvent, None, none) else {
            panic!("the 100th heated tick crafts");
        };
        assert_eq!(recipe.output, "theurgy:alchemical_sulfur_potato");
        assert_eq!(recipe.solvent_mb, 10, "the glue drains this much");
        assert_eq!(cauldron.progress, 0);
    }

    /// Cold ticks never progress, solvent or not.
    #[test]
    fn cold_never_progresses() {
        let none = &|_: &str, _: &str| false;
        let mut cauldron = Cauldron::new();
        cauldron.input_changed("minecraft:potato", none);
        for _ in 0..200 {
            assert_eq!(
                cauldron.tick(
                    false,
                    Some(("minecraft:potato", 64)),
                    Some((SAL_AMMONIAC, SOLVENT_TANK_CAPACITY_MB)),
                    None,
                    none
                ),
                CauldronStep::Stopped
            );
        }
        assert_eq!(cauldron.progress, 0);
    }

    /// Bucket clicks move whole buckets of sal ammoniac only: a full tank, a
    /// foreign fluid or a part-filled tank refuses, and an empty bucket only
    /// drains a whole bucket's worth.
    #[test]
    fn bucket_moves_are_whole_sal_ammoniac_buckets() {
        let sal = SAL_AMMONIAC;
        assert_eq!(bucket_move(true, false, None), BucketMove::Fill);
        assert_eq!(
            bucket_move(true, false, Some((sal, 1000))),
            BucketMove::Fill,
            "1000 in the tank leaves room for one more bucket"
        );
        assert_eq!(
            bucket_move(true, false, Some((sal, 1001))),
            BucketMove::Refused,
            "a bucket needs its whole 1000 mB of room"
        );
        assert_eq!(
            bucket_move(true, false, Some(("minecraft:water", 500))),
            BucketMove::Refused,
            "a foreign fluid in the tank refuses the bucket"
        );
        assert_eq!(
            bucket_move(false, true, Some((sal, 1000))),
            BucketMove::Drain
        );
        assert_eq!(
            bucket_move(false, true, Some((sal, 999))),
            BucketMove::Refused,
            "an empty bucket cannot draw a part bucket"
        );
        assert_eq!(bucket_move(false, true, None), BucketMove::Refused);
        assert_eq!(bucket_move(false, false, None), BucketMove::Refused);
    }

    /// A full output slot blocks the craft even with solvent and heat.
    #[test]
    fn a_full_output_blocks_the_craft() {
        let none = &|_: &str, _: &str| false;
        let mut cauldron = Cauldron::new();
        cauldron.input_changed("minecraft:potato", none);
        assert_eq!(
            cauldron.tick(
                true,
                Some(("minecraft:potato", 1)),
                Some((SAL_AMMONIAC, 1000)),
                Some(("theurgy:alchemical_sulfur_potato", 64)),
                none
            ),
            CauldronStep::Stopped
        );
    }
}
