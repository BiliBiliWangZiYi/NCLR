// Theurgy's incubation process, as pure data and arithmetic.
//
// The incubator (`IncubatorBlockEntity.tickServer`) sits on a heat provider
// (`HeatConsumerBehaviour`: a lit brazier directly below, sampled every 20
// ticks) with one vessel block entity of each kind adjacent horizontally —
// mercury, salt and sulfur, one input slot each, gated by the
// `theurgy:alchemical_mercuries` / `alchemical_salts` / `alchemical_sulfurs`
// tags. It processes only heated, with a valid multiblock (all three vessel
// kinds present) and every vessel non-empty; a craft matches one mercury, one
// salt and one sulfur ingredient against the three slots
// (`IncubationRecipe.matches`), inserts the result into its one output slot
// and extracts one item from each vessel
// (`IncubatorCraftingBehaviour.craft`), over the recipe's 100 ticks. Its jar
// recipes (`data/theurgy/recipe/incubation/*.json`, 287 files) recombine a
// mercury shard, a typed salt and one of 287 sulfurs into the item (99
// recipes) or the preferred member of a tag (188 recipes, each shipped with a
// `neoforge:not` `tag_empty` condition on its result tag, so a recipe whose
// tag resolves empty in 26.3 is inert — as upstream leaves it without the mod
// that fills the tag).
//
// `runtime.rs` stays byte-identical to the retired bundle (the port's
// `AGENTS.md` freeze), so incubation gets its own pure module and reuses
// `runtime`'s `Ingredient`/`InTag`/`SLOT_LIMIT` types, like digestion.

use crate::runtime::{InTag, Ingredient, SLOT_LIMIT};

/// `IncubationRecipe.DEFAULT_TIME`: the time a recipe that names none takes.
pub const INCUBATION_DEFAULT_TIME: u16 = 100;
/// The mercury every jar incubation recipe names (`theurgy:mercury_shard`).
pub const MERCURY_SHARD: &str = "theurgy:mercury_shard";
/// The item tag the mercury vessel's slot accepts.
pub const MERCURIES_TAG: &str = "theurgy:alchemical_mercuries";
/// The item tag the salt vessel's slot accepts.
pub const SALTS_TAG: &str = "theurgy:alchemical_salts";
/// The item tag the sulfur vessel's slot accepts.
pub const SULFURS_TAG: &str = "theurgy:alchemical_sulfurs";

/// Which of the incubator's three vessels a slot belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VesselKind {
    /// The mercury vessel (north in the book's multiblock picture, but any
    /// horizontal side serves upstream).
    Mercury,
    /// The salt vessel.
    Salt,
    /// The sulfur vessel.
    Sulfur,
}

impl VesselKind {
    /// The item tag this vessel's input slot accepts
    /// (`InputInventory.isItemValid` in each vessel block entity).
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            VesselKind::Mercury => MERCURIES_TAG,
            VesselKind::Salt => SALTS_TAG,
            VesselKind::Sulfur => SULFURS_TAG,
        }
    }

    /// Whether `item` may enter this vessel's slot.
    #[must_use]
    pub fn accepts(self, item: &str, in_tag: InTag<'_>) -> bool {
        in_tag(item, self.tag())
    }
}

/// One `theurgy:incubation` recipe: a mercury, a salt and a sulfur ingredient
/// and its result over `time` heated ticks. A tag result whose tag resolves
/// empty in 26.3 carries `output: ""` and never matches, as upstream's
/// `neoforge:conditions` keeps it unloaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncubationRecipe {
    pub mercury: Ingredient,
    pub salt: Ingredient,
    pub sulfur: Ingredient,
    pub output: &'static str,
    pub output_count: u32,
    pub time: u16,
}

// BEGIN GENERATED INCUBATION RECIPES (tools/gen_recipes.py)

/// Every `theurgy:incubation` recipe the jar ships, from
/// `data/theurgy/recipe/incubation/*.json` (287 files, all `time: 100`; a tag
/// result resolves to its first resolved member, or `output: ""` (inert) when
/// its tag resolves empty in 26.3).
#[rustfmt::skip]
pub static INCUBATION_RECIPES: &[IncubationRecipe] = &[
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_acacia_log"), output: "minecraft:acacia_log", output_count: 1, time: 100 }, // acacia_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_andesite"), output: "minecraft:andesite", output_count: 1, time: 100 }, // andesite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_apple"), output: "minecraft:apple", output_count: 1, time: 100 }, // apple.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_armadillo_scute"), output: "minecraft:armadillo_scute", output_count: 1, time: 100 }, // armadillo_scute.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_arrow"), output: "minecraft:arrow", output_count: 1, time: 100 }, // arrow.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_basalt"), output: "minecraft:basalt", output_count: 1, time: 100 }, // basalt.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_beef"), output: "minecraft:beef", output_count: 1, time: 100 }, // beef.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_beetroot"), output: "minecraft:beetroot", output_count: 1, time: 100 }, // beetroot.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_birch_log"), output: "minecraft:birch_log", output_count: 1, time: 100 }, // birch_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_blackstone"), output: "minecraft:blackstone", output_count: 1, time: 100 }, // blackstone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_blaze_rod"), output: "minecraft:blaze_rod", output_count: 1, time: 100 }, // blaze_rod.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_bone"), output: "minecraft:bone", output_count: 1, time: 100 }, // bone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_carrot"), output: "minecraft:carrot", output_count: 1, time: 100 }, // carrot.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cherry_log"), output: "minecraft:cherry_log", output_count: 1, time: 100 }, // cherry_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_chicken"), output: "minecraft:chicken", output_count: 1, time: 100 }, // chicken.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_clay_ball"), output: "minecraft:clay_ball", output_count: 1, time: 100 }, // clay_ball.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_coals"), output: "minecraft:coal", output_count: 1, time: 100 }, // coal.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_coarse_dirt"), output: "minecraft:coarse_dirt", output_count: 1, time: 100 }, // coarse_dirt.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cobbled_deepslate"), output: "minecraft:cobbled_deepslate", output_count: 1, time: 100 }, // cobbled_deepslate.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_normal"), output: "minecraft:cobblestone", output_count: 1, time: 100 }, // cobblestone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cocoa_beans"), output: "minecraft:cocoa_beans", output_count: 1, time: 100 }, // cocoa_beans.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cod"), output: "minecraft:cod", output_count: 1, time: 100 }, // cod.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crimson_nylium"), output: "minecraft:crimson_nylium", output_count: 1, time: 100 }, // crimson_nylium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crimson_stem"), output: "minecraft:crimson_stem", output_count: 1, time: 100 }, // crimson_stem.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_almond"), output: "", output_count: 1, time: 100 }, // crops_almond_from_alchemical_sulfur_almond.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_apricot"), output: "", output_count: 1, time: 100 }, // crops_apricot_from_alchemical_sulfur_apricot.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_artichoke"), output: "", output_count: 1, time: 100 }, // crops_artichoke_from_alchemical_sulfur_artichoke.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_asparagus"), output: "", output_count: 1, time: 100 }, // crops_asparagus_from_alchemical_sulfur_asparagus.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_avocado"), output: "", output_count: 1, time: 100 }, // crops_avocado_from_alchemical_sulfur_avocado.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_banana"), output: "", output_count: 1, time: 100 }, // crops_banana_from_alchemical_sulfur_banana.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_barley"), output: "", output_count: 1, time: 100 }, // crops_barley_from_alchemical_sulfur_barley.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_basil"), output: "", output_count: 1, time: 100 }, // crops_basil_from_alchemical_sulfur_basil.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_bellpepper"), output: "", output_count: 1, time: 100 }, // crops_bellpepper_from_alchemical_sulfur_bellpepper.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_blackbean"), output: "", output_count: 1, time: 100 }, // crops_blackbean_from_alchemical_sulfur_blackbean.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_blackberry"), output: "", output_count: 1, time: 100 }, // crops_blackberry_from_alchemical_sulfur_blackberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_blueberry"), output: "", output_count: 1, time: 100 }, // crops_blueberry_from_alchemical_sulfur_blueberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_broccoli"), output: "", output_count: 1, time: 100 }, // crops_broccoli_from_alchemical_sulfur_broccoli.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cabbage"), output: "", output_count: 1, time: 100 }, // crops_cabbage_from_alchemical_sulfur_cabbage.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cantaloupe"), output: "", output_count: 1, time: 100 }, // crops_cantaloupe_from_alchemical_sulfur_cantaloupe.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cashew"), output: "", output_count: 1, time: 100 }, // crops_cashew_from_alchemical_sulfur_cashew.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cauliflower"), output: "", output_count: 1, time: 100 }, // crops_cauliflower_from_alchemical_sulfur_cauliflower.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_celery"), output: "", output_count: 1, time: 100 }, // crops_celery_from_alchemical_sulfur_celery.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cherry"), output: "", output_count: 1, time: 100 }, // crops_cherry_from_alchemical_sulfur_cherry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_chile_pepper"), output: "", output_count: 1, time: 100 }, // crops_chile_pepper_from_alchemical_sulfur_chile_pepper.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_coconut"), output: "", output_count: 1, time: 100 }, // crops_coconut_from_alchemical_sulfur_coconut.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_coffee_beans"), output: "", output_count: 1, time: 100 }, // crops_coffee_beans_from_alchemical_sulfur_coffee_beans.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_corn"), output: "", output_count: 1, time: 100 }, // crops_corn_from_alchemical_sulfur_corn.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cranberry"), output: "", output_count: 1, time: 100 }, // crops_cranberry_from_alchemical_sulfur_cranberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cucumber"), output: "", output_count: 1, time: 100 }, // crops_cucumber_from_alchemical_sulfur_cucumber.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_currant"), output: "", output_count: 1, time: 100 }, // crops_currant_from_alchemical_sulfur_currant.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_date"), output: "", output_count: 1, time: 100 }, // crops_date_from_alchemical_sulfur_date.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dragonfruit"), output: "", output_count: 1, time: 100 }, // crops_dragonfruit_from_alchemical_sulfur_dragonfruit.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_eggplant"), output: "", output_count: 1, time: 100 }, // crops_eggplant_from_alchemical_sulfur_eggplant.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_elderberry"), output: "", output_count: 1, time: 100 }, // crops_elderberry_from_alchemical_sulfur_elderberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crops_fig"), output: "", output_count: 1, time: 100 }, // crops_fig_from_alchemical_sulfur_crops_fig.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_flax"), output: "", output_count: 1, time: 100 }, // crops_flax_from_alchemical_sulfur_flax.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_garlic"), output: "", output_count: 1, time: 100 }, // crops_garlic_from_alchemical_sulfur_garlic.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ginger"), output: "", output_count: 1, time: 100 }, // crops_ginger_from_alchemical_sulfur_ginger.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_grape"), output: "", output_count: 1, time: 100 }, // crops_grape_from_alchemical_sulfur_grape.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_grapefruit"), output: "", output_count: 1, time: 100 }, // crops_grapefruit_from_alchemical_sulfur_grapefruit.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_greenbean"), output: "", output_count: 1, time: 100 }, // crops_greenbean_from_alchemical_sulfur_greenbean.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_greenonion"), output: "", output_count: 1, time: 100 }, // crops_greenonion_from_alchemical_sulfur_greenonion.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_honeydew"), output: "", output_count: 1, time: 100 }, // crops_honeydew_from_alchemical_sulfur_honeydew.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_hops"), output: "", output_count: 1, time: 100 }, // crops_hops_from_alchemical_sulfur_hops.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_juniper"), output: "", output_count: 1, time: 100 }, // crops_juniper_from_alchemical_sulfur_juniper.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_kale"), output: "", output_count: 1, time: 100 }, // crops_kale_from_alchemical_sulfur_kale.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_kiwi"), output: "", output_count: 1, time: 100 }, // crops_kiwi_from_alchemical_sulfur_kiwi.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_kumquat"), output: "", output_count: 1, time: 100 }, // crops_kumquat_from_alchemical_sulfur_kumquat.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_leek"), output: "", output_count: 1, time: 100 }, // crops_leek_from_alchemical_sulfur_leek.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lemon"), output: "", output_count: 1, time: 100 }, // crops_lemon_from_alchemical_sulfur_lemon.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lettuce"), output: "", output_count: 1, time: 100 }, // crops_lettuce_from_alchemical_sulfur_lettuce.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lime"), output: "", output_count: 1, time: 100 }, // crops_lime_from_alchemical_sulfur_lime.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mandarin"), output: "", output_count: 1, time: 100 }, // crops_mandarin_from_alchemical_sulfur_mandarin.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mango"), output: "", output_count: 1, time: 100 }, // crops_mango_from_alchemical_sulfur_mango.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mustard"), output: "", output_count: 1, time: 100 }, // crops_mustard_from_alchemical_sulfur_mustard.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_nectarine"), output: "", output_count: 1, time: 100 }, // crops_nectarine_from_alchemical_sulfur_nectarine.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_nutmeg"), output: "", output_count: 1, time: 100 }, // crops_nutmeg_from_alchemical_sulfur_nutmeg.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_oat"), output: "", output_count: 1, time: 100 }, // crops_oat_from_alchemical_sulfur_oat.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_olive"), output: "", output_count: 1, time: 100 }, // crops_olive_from_alchemical_sulfur_olive.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_onion"), output: "", output_count: 1, time: 100 }, // crops_onion_from_alchemical_sulfur_onion.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_orange"), output: "", output_count: 1, time: 100 }, // crops_orange_from_alchemical_sulfur_orange.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_peach"), output: "", output_count: 1, time: 100 }, // crops_peach_from_alchemical_sulfur_peach.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_peanut"), output: "", output_count: 1, time: 100 }, // crops_peanut_from_alchemical_sulfur_peanut.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_pear"), output: "", output_count: 1, time: 100 }, // crops_pear_from_alchemical_sulfur_pear.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_pecan"), output: "", output_count: 1, time: 100 }, // crops_pecan_from_alchemical_sulfur_pecan.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_pepper"), output: "", output_count: 1, time: 100 }, // crops_pepper_from_alchemical_sulfur_pepper.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_persimmon"), output: "", output_count: 1, time: 100 }, // crops_persimmon_from_alchemical_sulfur_persimmon.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_pineapple"), output: "", output_count: 1, time: 100 }, // crops_pineapple_from_alchemical_sulfur_pineapple.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_plum"), output: "", output_count: 1, time: 100 }, // crops_plum_from_alchemical_sulfur_plum.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_radish"), output: "", output_count: 1, time: 100 }, // crops_radish_from_alchemical_sulfur_radish.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_raspberry"), output: "", output_count: 1, time: 100 }, // crops_raspberry_from_alchemical_sulfur_raspberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rhubarb"), output: "", output_count: 1, time: 100 }, // crops_rhubarb_from_alchemical_sulfur_rhubarb.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rice"), output: "", output_count: 1, time: 100 }, // crops_rice_from_alchemical_sulfur_rice.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rutabaga"), output: "", output_count: 1, time: 100 }, // crops_rutabaga_from_alchemical_sulfur_rutabaga.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_saguaro"), output: "", output_count: 1, time: 100 }, // crops_saguaro_from_alchemical_sulfur_saguaro.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_soybean"), output: "", output_count: 1, time: 100 }, // crops_soybean_from_alchemical_sulfur_soybean.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_spinach"), output: "", output_count: 1, time: 100 }, // crops_spinach_from_alchemical_sulfur_spinach.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_squash"), output: "", output_count: 1, time: 100 }, // crops_squash_from_alchemical_sulfur_squash.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_strawberry"), output: "", output_count: 1, time: 100 }, // crops_strawberry_from_alchemical_sulfur_strawberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_sweetpotato"), output: "", output_count: 1, time: 100 }, // crops_sweetpotato_from_alchemical_sulfur_sweetpotato.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_tea_leaves"), output: "", output_count: 1, time: 100 }, // crops_tea_leaves_from_alchemical_sulfur_tea_leaves.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_tomatillo"), output: "", output_count: 1, time: 100 }, // crops_tomatillo_from_alchemical_sulfur_tomatillo.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_tomato"), output: "", output_count: 1, time: 100 }, // crops_tomato_from_alchemical_sulfur_tomato.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_turmeric"), output: "", output_count: 1, time: 100 }, // crops_turmeric_from_alchemical_sulfur_turmeric.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_turnip"), output: "", output_count: 1, time: 100 }, // crops_turnip_from_alchemical_sulfur_turnip.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_vanilla"), output: "", output_count: 1, time: 100 }, // crops_vanilla_from_alchemical_sulfur_vanilla.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_yam"), output: "", output_count: 1, time: 100 }, // crops_yam_from_alchemical_sulfur_yam.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_zucchini"), output: "", output_count: 1, time: 100 }, // crops_zucchini_from_alchemical_sulfur_zucchini.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crying_obsidian"), output: "minecraft:crying_obsidian", output_count: 1, time: 100 }, // crying_obsidian.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crystallized_lava"), output: "theurgy:crystallized_lava", output_count: 1, time: 100 }, // crystallized_lava.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crystallized_water"), output: "theurgy:crystallized_water", output_count: 1, time: 100 }, // crystallized_water.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dark_oak_log"), output: "minecraft:dark_oak_log", output_count: 1, time: 100 }, // dark_oak_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_deepslate"), output: "minecraft:deepslate", output_count: 1, time: 100 }, // deepslate.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_diorite"), output: "minecraft:diorite", output_count: 1, time: 100 }, // diorite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dirt"), output: "minecraft:dirt", output_count: 1, time: 100 }, // dirt.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dragon_egg"), output: "minecraft:dragon_egg", output_count: 1, time: 100 }, // dragon_egg.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_bauxite"), output: "", output_count: 1, time: 100 }, // dusts_bauxite_from_alchemical_sulfur_bauxite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_glowstone"), output: "minecraft:glowstone_dust", output_count: 1, time: 100 }, // dusts_glowstone_from_alchemical_sulfur_glowstone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_monazite"), output: "", output_count: 1, time: 100 }, // dusts_monazite_from_alchemical_sulfur_monazite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_redstone"), output: "minecraft:redstone", output_count: 1, time: 100 }, // dusts_redstone_from_alchemical_sulfur_redstone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_egg"), output: "minecraft:egg", output_count: 1, time: 100 }, // egg.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_elytra"), output: "minecraft:elytra", output_count: 1, time: 100 }, // elytra.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_end_stone"), output: "minecraft:end_stone", output_count: 1, time: 100 }, // end_stone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ender_pearl"), output: "minecraft:ender_pearl", output_count: 1, time: 100 }, // ender_pearl.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_feather"), output: "minecraft:feather", output_count: 1, time: 100 }, // feather.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_amethyst"), output: "minecraft:amethyst_shard", output_count: 1, time: 100 }, // gems_amethyst_from_alchemical_sulfur_amethyst.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_apatite"), output: "", output_count: 1, time: 100 }, // gems_apatite_from_alchemical_sulfur_apatite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_certus_quartz"), output: "", output_count: 1, time: 100 }, // gems_certus_quartz_from_alchemical_sulfur_certus_quartz.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_chimerite"), output: "", output_count: 1, time: 100 }, // gems_chimerite_from_alchemical_sulfur_chimerite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cinnabar"), output: "", output_count: 1, time: 100 }, // gems_cinnabar_from_alchemical_sulfur_cinnabar.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dark"), output: "", output_count: 1, time: 100 }, // gems_dark_from_alchemical_sulfur_dark.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_diamond"), output: "minecraft:diamond", output_count: 1, time: 100 }, // gems_diamond_from_alchemical_sulfur_diamond.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_emerald"), output: "minecraft:emerald", output_count: 1, time: 100 }, // gems_emerald_from_alchemical_sulfur_emerald.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_fluix"), output: "", output_count: 1, time: 100 }, // gems_fluix_from_alchemical_sulfur_fluix.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_fluorite"), output: "", output_count: 1, time: 100 }, // gems_fluorite_from_alchemical_sulfur_fluorite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lapis"), output: "minecraft:lapis_lazuli", output_count: 1, time: 100 }, // gems_lapis_from_alchemical_sulfur_lapis.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lignite_coal"), output: "", output_count: 1, time: 100 }, // gems_lignite_coal_from_alchemical_sulfur_lignite_coal.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_niter"), output: "", output_count: 1, time: 100 }, // gems_niter_from_alchemical_sulfur_niter.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_peridot"), output: "", output_count: 1, time: 100 }, // gems_peridot_from_alchemical_sulfur_peridot.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_prismarine"), output: "minecraft:prismarine_crystals", output_count: 1, time: 100 }, // gems_prismarine_from_alchemical_sulfur_prismarine.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_quartz"), output: "minecraft:quartz", output_count: 1, time: 100 }, // gems_quartz_from_alchemical_sulfur_quartz.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ruby"), output: "", output_count: 1, time: 100 }, // gems_ruby_from_alchemical_sulfur_ruby.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_sal_ammoniac"), output: "theurgy:sal_ammoniac_crystal", output_count: 1, time: 100 }, // gems_sal_ammoniac_from_alchemical_sulfur_sal_ammoniac.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_sapphire"), output: "", output_count: 1, time: 100 }, // gems_sapphire_from_alchemical_sulfur_sapphire.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_sulfur"), output: "", output_count: 1, time: 100 }, // gems_sulfur_from_alchemical_sulfur_sulfur.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ghast_tear"), output: "minecraft:ghast_tear", output_count: 1, time: 100 }, // ghast_tear.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_glow_ink_sac"), output: "minecraft:glow_ink_sac", output_count: 1, time: 100 }, // glow_ink_sac.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_granite"), output: "minecraft:granite", output_count: 1, time: 100 }, // granite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_grass_block"), output: "minecraft:grass_block", output_count: 1, time: 100 }, // grass_block.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_gravel"), output: "minecraft:gravel", output_count: 1, time: 100 }, // gravel.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_gunpowder"), output: "minecraft:gunpowder", output_count: 1, time: 100 }, // gunpowder.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_heart_of_the_sea"), output: "minecraft:heart_of_the_sea", output_count: 1, time: 100 }, // heart_of_the_sea.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ice"), output: "minecraft:ice", output_count: 1, time: 100 }, // ice.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mossy"), output: "minecraft:infested_cobblestone", output_count: 1, time: 100 }, // infested_cobblestone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_infested_stone"), output: "minecraft:infested_stone", output_count: 1, time: 100 }, // infested_stone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_allthemodium"), output: "", output_count: 1, time: 100 }, // ingots_allthemodium_from_alchemical_sulfur_allthemodium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_aluminum"), output: "", output_count: 1, time: 100 }, // ingots_aluminum_from_alchemical_sulfur_aluminum.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_antimony"), output: "", output_count: 1, time: 100 }, // ingots_antimony_from_alchemical_sulfur_antimony.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_azure_silver"), output: "", output_count: 1, time: 100 }, // ingots_azure_silver_from_alchemical_sulfur_azure_silver.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_calorite"), output: "", output_count: 1, time: 100 }, // ingots_calorite_from_alchemical_sulfur_calorite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_copper"), output: "minecraft:copper_ingot", output_count: 1, time: 100 }, // ingots_copper_from_alchemical_sulfur_copper.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crimson_iron"), output: "", output_count: 1, time: 100 }, // ingots_crimson_iron_from_alchemical_sulfur_crimson_iron.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_demonite"), output: "", output_count: 1, time: 100 }, // ingots_demonite_from_alchemical_sulfur_demonite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_desh"), output: "", output_count: 1, time: 100 }, // ingots_desh_from_alchemical_sulfur_desh.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_gold"), output: "minecraft:gold_ingot", output_count: 1, time: 100 }, // ingots_gold_from_alchemical_sulfur_gold.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_iesnium"), output: "", output_count: 1, time: 100 }, // ingots_iesnium_from_alchemical_sulfur_iesnium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_iridium"), output: "", output_count: 1, time: 100 }, // ingots_iridium_from_alchemical_sulfur_iridium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_iron"), output: "minecraft:iron_ingot", output_count: 1, time: 100 }, // ingots_iron_from_alchemical_sulfur_iron.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lead"), output: "", output_count: 1, time: 100 }, // ingots_lead_from_alchemical_sulfur_lead.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_netherite"), output: "minecraft:netherite_ingot", output_count: 1, time: 100 }, // ingots_netherite_from_alchemical_sulfur_netherite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_nickel"), output: "", output_count: 1, time: 100 }, // ingots_nickel_from_alchemical_sulfur_nickel.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_osmium"), output: "", output_count: 1, time: 100 }, // ingots_osmium_from_alchemical_sulfur_osmium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ostrum"), output: "", output_count: 1, time: 100 }, // ingots_ostrum_from_alchemical_sulfur_ostrum.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_platinum"), output: "", output_count: 1, time: 100 }, // ingots_platinum_from_alchemical_sulfur_platinum.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_silver"), output: "", output_count: 1, time: 100 }, // ingots_silver_from_alchemical_sulfur_silver.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_tin"), output: "", output_count: 1, time: 100 }, // ingots_tin_from_alchemical_sulfur_tin.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_titanium"), output: "", output_count: 1, time: 100 }, // ingots_titanium_from_alchemical_sulfur_titanium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_tungsten"), output: "", output_count: 1, time: 100 }, // ingots_tungsten_from_alchemical_sulfur_tungsten.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_unobtainium"), output: "", output_count: 1, time: 100 }, // ingots_unobtainium_from_alchemical_sulfur_unobtainium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_uraninite"), output: "", output_count: 1, time: 100 }, // ingots_uraninite_from_alchemical_sulfur_uraninite.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_uranium"), output: "", output_count: 1, time: 100 }, // ingots_uranium_from_alchemical_sulfur_uranium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_vibranium"), output: "", output_count: 1, time: 100 }, // ingots_vibranium_from_alchemical_sulfur_vibranium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_mineral"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_zinc"), output: "", output_count: 1, time: 100 }, // ingots_zinc_from_alchemical_sulfur_zinc.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ink_sac"), output: "minecraft:ink_sac", output_count: 1, time: 100 }, // ink_sac.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_jungle_log"), output: "minecraft:jungle_log", output_count: 1, time: 100 }, // jungle_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_leather"), output: "minecraft:leather", output_count: 1, time: 100 }, // leather.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_archwood"), output: "", output_count: 1, time: 100 }, // logs_archwood_from_alchemical_sulfur_archwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_ashen"), output: "", output_count: 1, time: 100 }, // logs_ashen_from_alchemical_sulfur_ashen.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_aurum"), output: "", output_count: 1, time: 100 }, // logs_aurum_from_alchemical_sulfur_aurum.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_azalea"), output: "", output_count: 1, time: 100 }, // logs_azalea_from_alchemical_sulfur_azalea.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_bluebright"), output: "", output_count: 1, time: 100 }, // logs_bluebright_from_alchemical_sulfur_bluebright.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_canopy_tree"), output: "", output_count: 1, time: 100 }, // logs_canopy_tree_from_alchemical_sulfur_canopy_tree.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_cinnamon"), output: "", output_count: 1, time: 100 }, // logs_cinnamon_from_alchemical_sulfur_cinnamon.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_comet"), output: "", output_count: 1, time: 100 }, // logs_comet_from_alchemical_sulfur_comet.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_crystallized"), output: "", output_count: 1, time: 100 }, // logs_crystallized_from_alchemical_sulfur_crystallized.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_darkwood"), output: "", output_count: 1, time: 100 }, // logs_darkwood_from_alchemical_sulfur_darkwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dead"), output: "", output_count: 1, time: 100 }, // logs_dead_from_alchemical_sulfur_dead.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dreamwood"), output: "", output_count: 1, time: 100 }, // logs_dreamwood_from_alchemical_sulfur_dreamwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_dusk"), output: "", output_count: 1, time: 100 }, // logs_dusk_from_alchemical_sulfur_dusk.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_echo"), output: "", output_count: 1, time: 100 }, // logs_echo_from_alchemical_sulfur_echo.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_logs_fig"), output: "", output_count: 1, time: 100 }, // logs_fig_from_alchemical_sulfur_logs_fig.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_fir"), output: "", output_count: 1, time: 100 }, // logs_fir_from_alchemical_sulfur_fir.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_frostbright"), output: "", output_count: 1, time: 100 }, // logs_frostbright_from_alchemical_sulfur_frostbright.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_glacian"), output: "", output_count: 1, time: 100 }, // logs_glacian_from_alchemical_sulfur_glacian.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_glimmering_dreamwood"), output: "", output_count: 1, time: 100 }, // logs_glimmering_dreamwood_from_alchemical_sulfur_glimmering_dreamwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_glimmering_livingwood"), output: "", output_count: 1, time: 100 }, // logs_glimmering_livingwood_from_alchemical_sulfur_glimmering_livingwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_golden_oak"), output: "", output_count: 1, time: 100 }, // logs_golden_oak_from_alchemical_sulfur_golden_oak.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_grongle"), output: "", output_count: 1, time: 100 }, // logs_grongle_from_alchemical_sulfur_grongle.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_hellbark"), output: "", output_count: 1, time: 100 }, // logs_hellbark_from_alchemical_sulfur_hellbark.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_illwood"), output: "", output_count: 1, time: 100 }, // logs_illwood_from_alchemical_sulfur_illwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_jacaranda"), output: "", output_count: 1, time: 100 }, // logs_jacaranda_from_alchemical_sulfur_jacaranda.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_livingwood"), output: "", output_count: 1, time: 100 }, // logs_livingwood_from_alchemical_sulfur_livingwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_lunar"), output: "", output_count: 1, time: 100 }, // logs_lunar_from_alchemical_sulfur_lunar.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_magic"), output: "", output_count: 1, time: 100 }, // logs_magic_from_alchemical_sulfur_magic.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mahogany"), output: "", output_count: 1, time: 100 }, // logs_mahogany_from_alchemical_sulfur_mahogany.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_maple"), output: "", output_count: 1, time: 100 }, // logs_maple_from_alchemical_sulfur_maple.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_menril"), output: "", output_count: 1, time: 100 }, // logs_menril_from_alchemical_sulfur_menril.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_minewood"), output: "", output_count: 1, time: 100 }, // logs_minewood_from_alchemical_sulfur_minewood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_netherwood"), output: "", output_count: 1, time: 100 }, // logs_netherwood_from_alchemical_sulfur_netherwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_otherworld"), output: "", output_count: 1, time: 100 }, // logs_otherworld_from_alchemical_sulfur_otherworld.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_palm"), output: "", output_count: 1, time: 100 }, // logs_palm_from_alchemical_sulfur_palm.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_redwood"), output: "", output_count: 1, time: 100 }, // logs_redwood_from_alchemical_sulfur_redwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rowan"), output: "", output_count: 1, time: 100 }, // logs_rowan_from_alchemical_sulfur_rowan.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rubberwood"), output: "", output_count: 1, time: 100 }, // logs_rubberwood_from_alchemical_sulfur_rubberwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_skyroot"), output: "", output_count: 1, time: 100 }, // logs_skyroot_from_alchemical_sulfur_skyroot.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_smogstem"), output: "", output_count: 1, time: 100 }, // logs_smogstem_from_alchemical_sulfur_smogstem.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_sortingwood"), output: "", output_count: 1, time: 100 }, // logs_sortingwood_from_alchemical_sulfur_sortingwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_starlit"), output: "", output_count: 1, time: 100 }, // logs_starlit_from_alchemical_sulfur_starlit.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_timewood"), output: "", output_count: 1, time: 100 }, // logs_timewood_from_alchemical_sulfur_timewood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_transwood"), output: "", output_count: 1, time: 100 }, // logs_transwood_from_alchemical_sulfur_transwood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_trumpet"), output: "", output_count: 1, time: 100 }, // logs_trumpet_from_alchemical_sulfur_trumpet.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_twilight_oak"), output: "", output_count: 1, time: 100 }, // logs_twilight_oak_from_alchemical_sulfur_twilight_oak.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_umbran"), output: "", output_count: 1, time: 100 }, // logs_umbran_from_alchemical_sulfur_umbran.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_undead"), output: "", output_count: 1, time: 100 }, // logs_undead_from_alchemical_sulfur_undead.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_walnut"), output: "", output_count: 1, time: 100 }, // logs_walnut_from_alchemical_sulfur_walnut.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_wigglewood"), output: "", output_count: 1, time: 100 }, // logs_wigglewood_from_alchemical_sulfur_wigglewood.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_willow"), output: "", output_count: 1, time: 100 }, // logs_willow_from_alchemical_sulfur_willow.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_wolfberry"), output: "", output_count: 1, time: 100 }, // logs_wolfberry_from_alchemical_sulfur_wolfberry.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_magma_block"), output: "minecraft:magma_block", output_count: 1, time: 100 }, // magma_block.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_magma_cream"), output: "minecraft:magma_cream", output_count: 1, time: 100 }, // magma_cream.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mangrove_log"), output: "minecraft:mangrove_log", output_count: 1, time: 100 }, // mangrove_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_moss_block"), output: "minecraft:moss_block", output_count: 1, time: 100 }, // moss_block.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_infested"), output: "minecraft:mossy_cobblestone", output_count: 1, time: 100 }, // mossy_cobblestone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mud"), output: "minecraft:mud", output_count: 1, time: 100 }, // mud.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_muddy_mangrove_roots"), output: "minecraft:muddy_mangrove_roots", output_count: 1, time: 100 }, // muddy_mangrove_roots.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mutton"), output: "minecraft:mutton", output_count: 1, time: 100 }, // mutton.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_mycelium"), output: "minecraft:mycelium", output_count: 1, time: 100 }, // mycelium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_nether_star"), output: "minecraft:nether_star", output_count: 1, time: 100 }, // nether_star.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_nether_wart"), output: "minecraft:nether_wart", output_count: 1, time: 100 }, // nether_wart.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_netherrack"), output: "minecraft:netherrack", output_count: 1, time: 100 }, // netherrack.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_oak_log"), output: "minecraft:oak_log", output_count: 1, time: 100 }, // oak_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_obsidian"), output: "minecraft:obsidian", output_count: 1, time: 100 }, // obsidian.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_phantom_membrane"), output: "minecraft:phantom_membrane", output_count: 1, time: 100 }, // phantom_membrane.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_podzol"), output: "minecraft:podzol", output_count: 1, time: 100 }, // podzol.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_porkchop"), output: "minecraft:porkchop", output_count: 1, time: 100 }, // porkchop.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_potato"), output: "minecraft:potato", output_count: 1, time: 100 }, // potato.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_prismarine_shard"), output: "minecraft:prismarine_shard", output_count: 1, time: 100 }, // prismarine_shard.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_pufferfish"), output: "minecraft:pufferfish", output_count: 1, time: 100 }, // pufferfish.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_purpur_block"), output: "minecraft:purpur_block", output_count: 1, time: 100 }, // purpur_block.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rabbit"), output: "minecraft:rabbit", output_count: 1, time: 100 }, // rabbit.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rabbit_foot"), output: "minecraft:rabbit_foot", output_count: 1, time: 100 }, // rabbit_foot.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rabbit_hide"), output: "minecraft:rabbit_hide", output_count: 1, time: 100 }, // rabbit_hide.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_red"), output: "minecraft:red_sand", output_count: 1, time: 100 }, // red_sand.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_red_sandstone"), output: "minecraft:red_sandstone", output_count: 1, time: 100 }, // red_sandstone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rooted_dirt"), output: "minecraft:rooted_dirt", output_count: 1, time: 100 }, // rooted_dirt.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_rotten_flesh"), output: "minecraft:rotten_flesh", output_count: 1, time: 100 }, // rotten_flesh.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_salmon"), output: "minecraft:salmon", output_count: 1, time: 100 }, // salmon.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_colorless"), output: "minecraft:sand", output_count: 1, time: 100 }, // sand.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_sandstone"), output: "minecraft:sandstone", output_count: 1, time: 100 }, // sandstone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_shulker_shell"), output: "minecraft:shulker_shell", output_count: 1, time: 100 }, // shulker_shell.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_skeleton_skull"), output: "minecraft:skeleton_skull", output_count: 1, time: 100 }, // skeleton_skull.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_slime_ball"), output: "minecraft:slime_ball", output_count: 1, time: 100 }, // slime_ball.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_snowball"), output: "minecraft:snowball", output_count: 1, time: 100 }, // snowball.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_soul_sand"), output: "minecraft:soul_sand", output_count: 1, time: 100 }, // soul_sand.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_soul_soil"), output: "minecraft:soul_soil", output_count: 1, time: 100 }, // soul_soil.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_spider_eye"), output: "minecraft:spider_eye", output_count: 1, time: 100 }, // spider_eye.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_spruce_log"), output: "minecraft:spruce_log", output_count: 1, time: 100 }, // spruce_log.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_stone"), output: "minecraft:stone", output_count: 1, time: 100 }, // stone.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_string"), output: "minecraft:string", output_count: 1, time: 100 }, // string.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_terracotta"), output: "minecraft:terracotta", output_count: 1, time: 100 }, // terracotta.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_tropical_fish"), output: "minecraft:tropical_fish", output_count: 1, time: 100 }, // tropical_fish.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_turtle_scute"), output: "minecraft:turtle_scute", output_count: 1, time: 100 }, // turtle_scute.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_strata"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_warped_nylium"), output: "minecraft:warped_nylium", output_count: 1, time: 100 }, // warped_nylium.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_warped_stem"), output: "minecraft:warped_stem", output_count: 1, time: 100 }, // warped_stem.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_plant"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_wheat"), output: "minecraft:wheat", output_count: 1, time: 100 }, // wheat.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_white_wool"), output: "minecraft:white_wool", output_count: 1, time: 100 }, // white_wool.json
    IncubationRecipe { mercury: Ingredient::Item("theurgy:mercury_shard"), salt: Ingredient::Item("theurgy:alchemical_salt_creature"), sulfur: Ingredient::Item("theurgy:alchemical_sulfur_wither_skeleton_skull"), output: "minecraft:wither_skeleton_skull", output_count: 1, time: 100 }, // wither_skeleton_skull.json
];
// END GENERATED INCUBATION RECIPES

/// An ingredient's jar name: its item id, or `#` + its tag id.
#[must_use]
pub fn ingredient_name(ingredient: &Ingredient) -> String {
    match ingredient {
        Ingredient::Item(item) => (*item).to_owned(),
        Ingredient::Tag(tag) => format!("#{tag}"),
    }
}

/// Whether the whole result fits the output slot (`insertItemStacked`).
#[must_use]
pub fn result_fits(recipe: &IncubationRecipe, output: Option<(&str, u32)>) -> bool {
    if recipe.output.is_empty() {
        return false;
    }
    match output {
        None => recipe.output_count <= SLOT_LIMIT,
        Some((item, count)) => {
            item == recipe.output && count.saturating_add(recipe.output_count) <= SLOT_LIMIT
        }
    }
}

/// The recipe the incubator's contents match, as `IncubationRecipe.matches`
/// decides: every vessel non-empty and each slot's item accepted by its own
/// ingredient, with room for the whole (live) result.
#[must_use]
pub fn matching_recipe(
    mercury: Option<(&str, u32)>,
    salt: Option<(&str, u32)>,
    sulfur: Option<(&str, u32)>,
    output: Option<(&str, u32)>,
    in_tag: InTag<'_>,
) -> Option<&'static IncubationRecipe> {
    let held = |slot: Option<(&str, u32)>, ingredient: &Ingredient| {
        slot.is_some_and(|(item, count)| count > 0 && ingredient.accepts(item, in_tag))
    };
    INCUBATION_RECIPES.iter().find(|recipe| {
        result_fits(recipe, output)
            && held(mercury, &recipe.mercury)
            && held(salt, &recipe.salt)
            && held(sulfur, &recipe.sulfur)
    })
}

/// The first live incubation recipe one of whose ingredients the item is, for
/// `/theurgy recipe` (the incubator itself needs all three vessels).
#[must_use]
pub fn recipe_for_incubation_item(
    item: &str,
    in_tag: InTag<'_>,
) -> Option<&'static IncubationRecipe> {
    INCUBATION_RECIPES.iter().find(|recipe| {
        !recipe.output.is_empty()
            && (recipe.mercury.accepts(item, in_tag)
                || recipe.salt.accepts(item, in_tag)
                || recipe.sulfur.accepts(item, in_tag))
    })
}

/// What one server tick of the incubator did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncubationStep {
    /// No progress this tick.
    Stopped,
    /// Progress advanced but the recipe has not finished.
    Working,
    /// The recipe finished: insert the result, take one from each vessel.
    Craft(&'static IncubationRecipe),
}

/// The incubator's persisted counters, as the behaviour saves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Incubator {
    pub progress: u16,
    pub total: u16,
}

impl Incubator {
    /// A fresh incubator: no progress, the default incubation time.
    #[must_use]
    pub fn new() -> Self {
        Incubator {
            progress: 0,
            total: INCUBATION_DEFAULT_TIME,
        }
    }

    /// One server tick (`CraftingBehaviour.tickServer(heated, hasInput)`):
    /// progress only advances heated, with all three vessels filled, a
    /// matching live recipe and room for the whole result; anything else
    /// resets it to 0.
    pub fn tick(
        &mut self,
        heated: bool,
        mercury: Option<(&str, u32)>,
        salt: Option<(&str, u32)>,
        sulfur: Option<(&str, u32)>,
        output: Option<(&str, u32)>,
        in_tag: InTag<'_>,
    ) -> IncubationStep {
        if !heated {
            return self.stop();
        }
        let Some(recipe) = matching_recipe(mercury, salt, sulfur, output, in_tag) else {
            return self.stop();
        };
        self.total = recipe.time;
        self.progress = self.progress.saturating_add(1);
        if self.progress < self.total {
            return IncubationStep::Working;
        }
        self.progress = 0;
        IncubationStep::Craft(recipe)
    }

    fn stop(&mut self) -> IncubationStep {
        self.progress = 0;
        IncubationStep::Stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Ingredient;

    fn in_tag(item: &str, tag: &str) -> bool {
        let members: &[&str] = match tag {
            MERCURIES_TAG => &[MERCURY_SHARD, "theurgy:mercury_crystal"],
            SALTS_TAG => &[
                "theurgy:alchemical_salt_creature",
                "theurgy:alchemical_salt_mineral",
                "theurgy:alchemical_salt_plant",
                "theurgy:alchemical_salt_strata",
            ],
            SULFURS_TAG => &[
                "theurgy:alchemical_sulfur_iron",
                "theurgy:alchemical_sulfur_slime_ball",
            ],
            _ => &[],
        };
        members.contains(&item)
    }

    const CREATURE: &str = "theurgy:alchemical_salt_creature";
    const PLANT: &str = "theurgy:alchemical_salt_plant";
    const SLIME_SULFUR: &str = "theurgy:alchemical_sulfur_slime_ball";
    const IRON_SULFUR: &str = "theurgy:alchemical_sulfur_iron";

    /// `incubation/*.json`: 287 recipes, all `time: 100`, all `count: 1`;
    /// mercury always `mercury_shard`; salts plant 153 / mineral 53 / strata
    /// 42 / creature 39; 287 distinct sulfurs; 99 item results live, the tag
    /// results live only where their tag resolves in 26.3.
    #[test]
    fn every_jar_incubation_recipe_is_carried() {
        assert_eq!(INCUBATION_RECIPES.len(), 287, "incubation recipe count");
        assert!(
            INCUBATION_RECIPES.iter().all(|recipe| recipe.time == 100),
            "every jar incubation recipe says time 100"
        );
        assert!(
            INCUBATION_RECIPES
                .iter()
                .all(|recipe| recipe.mercury == Ingredient::Item(MERCURY_SHARD)),
            "every recipe names the mercury shard"
        );
        let salts = |item: &'static str| {
            INCUBATION_RECIPES
                .iter()
                .filter(|recipe| recipe.salt == Ingredient::Item(item))
                .count()
        };
        assert_eq!(
            (
                salts(PLANT),
                salts("theurgy:alchemical_salt_mineral"),
                salts("theurgy:alchemical_salt_strata"),
                salts(CREATURE)
            ),
            (153, 53, 42, 39),
            "salt distribution"
        );
        let mut sulfurs: Vec<&str> = INCUBATION_RECIPES
            .iter()
            .filter_map(|recipe| match recipe.sulfur {
                Ingredient::Item(item) => Some(item),
                Ingredient::Tag(_) => None,
            })
            .collect();
        sulfurs.sort_unstable();
        sulfurs.dedup();
        assert_eq!(sulfurs.len(), 287, "distinct sulfur inputs");
        let live = INCUBATION_RECIPES
            .iter()
            .filter(|recipe| !recipe.output.is_empty())
            .count();
        assert_eq!(
            live, 112,
            "99 item results + 13 resolvable tag results (the sal ammoniac crystal's tag resolved once 0.2.11 registered it)"
        );
        assert!(
            INCUBATION_RECIPES
                .iter()
                .all(|recipe| recipe.output_count == 1),
            "every jar result counts one"
        );
    }

    /// `slime_ball.json`: a mercury shard, a creature salt and the slime
    /// sulfur are one slime ball in 100 heated ticks.
    #[test]
    fn slime_ball_incubates_in_100_ticks() {
        let mercury = Some((MERCURY_SHARD, 1));
        let salt = Some((CREATURE, 1));
        let sulfur = Some((SLIME_SULFUR, 1));
        let recipe = matching_recipe(mercury, salt, sulfur, None, &in_tag)
            .expect("the slime ball trio matches");
        assert_eq!(recipe.output, "minecraft:slime_ball");
        assert_eq!(recipe.output_count, 1);
        assert_eq!(recipe.time, 100);
        let mut incubator = Incubator::new();
        for _ in 0..99 {
            assert_eq!(
                incubator.tick(true, mercury, salt, sulfur, None, &in_tag),
                IncubationStep::Working
            );
        }
        assert_eq!(
            incubator.tick(true, mercury, salt, sulfur, None, &in_tag),
            IncubationStep::Craft(recipe),
            "one craft after 100 heated ticks"
        );
        assert_eq!(incubator.progress, 0);
    }

    /// `ingots_iron_from_alchemical_sulfur_iron.json`: the tag result
    /// `#c:ingots/iron` resolves to its one 26.3 member.
    #[test]
    fn iron_ingot_tag_result_resolves() {
        let recipe = matching_recipe(
            Some((MERCURY_SHARD, 1)),
            Some(("theurgy:alchemical_salt_mineral", 1)),
            Some((IRON_SULFUR, 1)),
            None,
            &in_tag,
        )
        .expect("the iron trio matches");
        assert_eq!(recipe.output, "minecraft:iron_ingot");
    }

    /// A tag result whose tag resolves empty in vanilla (the celery crop
    /// tag) stays inert, as upstream's condition leaves it unloaded.
    #[test]
    fn empty_tag_results_stay_inert() {
        let celery = INCUBATION_RECIPES
            .iter()
            .find(|recipe| recipe.sulfur == Ingredient::Item("theurgy:alchemical_sulfur_celery"))
            .expect("the celery recipe is carried");
        assert_eq!(celery.output, "", "an empty result tag resolves inert");
        assert!(
            matching_recipe(
                Some((MERCURY_SHARD, 1)),
                Some((PLANT, 1)),
                Some(("theurgy:alchemical_sulfur_celery", 1)),
                None,
                &in_tag,
            )
            .is_none(),
            "an inert recipe never matches"
        );
    }

    #[test]
    fn cold_and_missing_vessels_never_progress() {
        let mercury = Some((MERCURY_SHARD, 1));
        let salt = Some((CREATURE, 1));
        let sulfur = Some((SLIME_SULFUR, 1));
        let mut incubator = Incubator::new();
        assert_eq!(
            incubator.tick(false, mercury, salt, sulfur, None, &in_tag),
            IncubationStep::Stopped,
            "a cold incubator never progresses"
        );
        assert_eq!(
            incubator.tick(true, None, salt, sulfur, None, &in_tag),
            IncubationStep::Stopped,
            "no mercury vessel filled: no input"
        );
        assert_eq!(
            incubator.tick(true, mercury, None, sulfur, None, &in_tag),
            IncubationStep::Stopped,
            "no salt vessel filled: no input"
        );
        assert_eq!(
            incubator.tick(true, mercury, salt, None, None, &in_tag),
            IncubationStep::Stopped,
            "no sulfur vessel filled: no input"
        );
        assert_eq!(incubator.progress, 0);
    }

    #[test]
    fn wrong_salt_and_full_output_never_match() {
        let mercury = Some((MERCURY_SHARD, 1));
        let sulfur = Some((SLIME_SULFUR, 1));
        assert!(
            matching_recipe(mercury, Some((PLANT, 1)), sulfur, None, &in_tag).is_none(),
            "the slime sulfur takes the creature salt, not the plant salt"
        );
        let mut incubator = Incubator::new();
        let full = Some(("minecraft:slime_ball", SLOT_LIMIT));
        assert_eq!(
            incubator.tick(true, mercury, Some((CREATURE, 1)), sulfur, full, &in_tag),
            IncubationStep::Stopped,
            "no room for the whole result stops the craft"
        );
        assert_eq!(incubator.progress, 0);
    }

    /// Each vessel's slot accepts its own tag only
    /// (`InputInventory.isItemValid` per vessel block entity).
    #[test]
    fn vessels_accept_only_their_own_tag() {
        assert!(VesselKind::Mercury.accepts(MERCURY_SHARD, &in_tag));
        assert!(VesselKind::Mercury.accepts("theurgy:mercury_crystal", &in_tag));
        assert!(!VesselKind::Mercury.accepts(CREATURE, &in_tag));
        assert!(VesselKind::Salt.accepts(CREATURE, &in_tag));
        assert!(!VesselKind::Salt.accepts(MERCURY_SHARD, &in_tag));
        assert!(VesselKind::Sulfur.accepts(SLIME_SULFUR, &in_tag));
        assert!(!VesselKind::Sulfur.accepts(PLANT, &in_tag));
        assert_eq!(VesselKind::Mercury.tag(), MERCURIES_TAG);
        assert_eq!(VesselKind::Salt.tag(), SALTS_TAG);
        assert_eq!(VesselKind::Sulfur.tag(), SULFURS_TAG);
    }

    /// `/theurgy recipe`: the shard names the first live incubation recipe.
    #[test]
    fn recipe_lookup_finds_a_live_recipe_for_the_shard() {
        let recipe =
            recipe_for_incubation_item(MERCURY_SHARD, &in_tag).expect("the shard incubates");
        assert!(!recipe.output.is_empty(), "the named recipe is live");
        assert_eq!(recipe.mercury, Ingredient::Item(MERCURY_SHARD));
    }
}
