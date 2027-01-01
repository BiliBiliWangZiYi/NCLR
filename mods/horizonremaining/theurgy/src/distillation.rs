// Theurgy's distillation process, as pure data and arithmetic.
//
// The distiller is the calcination oven's sibling: one input slot, one output
// slot, heat from the lit pyromantic brazier below, and a progress counter —
// but its jar recipes (`data/theurgy/recipe/distillation/*.json`, 45 files)
// turn sized stacks of ordinary items into `theurgy:mercury_shard`, at the
// jar's counts and tiers. This module is pure like `runtime` (no `mod_api`
// type); `support` answers tag membership from the engine's merged tags.
//
// `runtime.rs` stays byte-identical to the retired bundle (the port's
// `AGENTS.md` freeze), so the second process gets its own pure module and
// reuses `runtime`'s recipe, step and slot-fit types.

use crate::runtime::{InTag, Ingredient, Recipe, Step, output_fits};

/// Every jar distillation recipe names `time: 100`.
pub const DISTILLATION_DEFAULT_TIME: u16 = 100;

/// The one output every distillation recipe produces.
pub const MERCURY_SHARD: &str = "theurgy:mercury_shard";

// BEGIN GENERATED DISTILLATION RECIPES (tools/gen_recipes.py)

/// Every `theurgy:distillation` recipe the jar ships, from
/// `data/theurgy/recipe/distillation/*.json` (45 files, all `time: 100`, all
/// producing `theurgy:mercury_shard`).
#[rustfmt::skip]
pub static DISTILLATION_RECIPES: &[Recipe] = &[
    Recipe { input: Ingredient::Item("minecraft:beef"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // beef.json
    Recipe { input: Ingredient::Item("minecraft:bread"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // bread.json
    Recipe { input: Ingredient::Item("minecraft:chicken"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // chicken.json
    Recipe { input: Ingredient::Tag("c:cobblestones"), count: 10, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cobblestones.json
    Recipe { input: Ingredient::Item("minecraft:cod"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cod.json
    Recipe { input: Ingredient::Item("minecraft:cooked_beef"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cooked_beef.json
    Recipe { input: Ingredient::Item("minecraft:cooked_chicken"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cooked_chicken.json
    Recipe { input: Ingredient::Item("minecraft:cooked_cod"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cooked_cod.json
    Recipe { input: Ingredient::Item("minecraft:cooked_porkchop"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cooked_porkchop.json
    Recipe { input: Ingredient::Item("minecraft:cooked_rabbit"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cooked_rabbit.json
    Recipe { input: Ingredient::Item("minecraft:cooked_salmon"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // cooked_salmon.json
    Recipe { input: Ingredient::Tag("c:crops"), count: 3, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // crops.json
    Recipe { input: Ingredient::Tag("minecraft:dirt"), count: 25, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // dirt.json
    Recipe { input: Ingredient::Tag("c:dyes"), count: 3, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // dyes.json
    Recipe { input: Ingredient::Tag("minecraft:flowers"), count: 3, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // flowers.json
    Recipe { input: Ingredient::Tag("theurgy:gems/mercury/high"), count: 1, output: "theurgy:mercury_shard", output_count: 10, time: 100 }, // gems.mercury.high.json
    Recipe { input: Ingredient::Tag("theurgy:gems/mercury/low"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // gems.mercury.low.json
    Recipe { input: Ingredient::Tag("theurgy:gems/mercury/medium"), count: 1, output: "theurgy:mercury_shard", output_count: 5, time: 100 }, // gems.mercury.medium.json
    Recipe { input: Ingredient::Tag("c:glass_blocks"), count: 10, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // glass_blocks.json
    Recipe { input: Ingredient::Tag("c:gravels"), count: 15, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // gravels.json
    Recipe { input: Ingredient::Tag("minecraft:leaves"), count: 5, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // leaves.json
    Recipe { input: Ingredient::Tag("minecraft:logs"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // logs.json
    Recipe { input: Ingredient::Tag("theurgy:metals/mercury/high"), count: 1, output: "theurgy:mercury_shard", output_count: 10, time: 100 }, // metals.mercury.high.json
    Recipe { input: Ingredient::Tag("theurgy:metals/mercury/low"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // metals.mercury.low.json
    Recipe { input: Ingredient::Tag("theurgy:metals/mercury/medium"), count: 1, output: "theurgy:mercury_shard", output_count: 5, time: 100 }, // metals.mercury.medium.json
    Recipe { input: Ingredient::Tag("theurgy:ores/mercury/high"), count: 1, output: "theurgy:mercury_shard", output_count: 50, time: 100 }, // ores.mercury.high.json
    Recipe { input: Ingredient::Tag("theurgy:ores/mercury/low"), count: 1, output: "theurgy:mercury_shard", output_count: 5, time: 100 }, // ores.mercury.low.json
    Recipe { input: Ingredient::Tag("theurgy:ores/mercury/medium"), count: 1, output: "theurgy:mercury_shard", output_count: 25, time: 100 }, // ores.mercury.medium.json
    Recipe { input: Ingredient::Tag("theurgy:other_minerals/mercury/high"), count: 1, output: "theurgy:mercury_shard", output_count: 10, time: 100 }, // other_minerals.mercury.high.json
    Recipe { input: Ingredient::Tag("theurgy:other_minerals/mercury/low"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // other_minerals.mercury.low.json
    Recipe { input: Ingredient::Tag("theurgy:other_minerals/mercury/medium"), count: 1, output: "theurgy:mercury_shard", output_count: 5, time: 100 }, // other_minerals.mercury.medium.json
    Recipe { input: Ingredient::Tag("minecraft:planks"), count: 8, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // planks.json
    Recipe { input: Ingredient::Item("minecraft:porkchop"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // porkchop.json
    Recipe { input: Ingredient::Item("minecraft:rabbit"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // rabbit.json
    Recipe { input: Ingredient::Tag("theurgy:raw_materials/mercury/high"), count: 1, output: "theurgy:mercury_shard", output_count: 10, time: 100 }, // raw_materials.mercury.high.json
    Recipe { input: Ingredient::Tag("theurgy:raw_materials/mercury/low"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // raw_materials.mercury.low.json
    Recipe { input: Ingredient::Tag("theurgy:raw_materials/mercury/medium"), count: 1, output: "theurgy:mercury_shard", output_count: 5, time: 100 }, // raw_materials.mercury.medium.json
    Recipe { input: Ingredient::Item("minecraft:salmon"), count: 2, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // salmon.json
    Recipe { input: Ingredient::Tag("c:sands"), count: 15, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // sands.json
    Recipe { input: Ingredient::Tag("c:sandstone/blocks"), count: 10, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // sandstone.blocks.json
    Recipe { input: Ingredient::Tag("minecraft:saplings"), count: 3, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // saplings.json
    Recipe { input: Ingredient::Tag("c:seeds"), count: 3, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // seeds.json
    Recipe { input: Ingredient::Tag("minecraft:stone_bricks"), count: 10, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // stone_bricks.json
    Recipe { input: Ingredient::Tag("c:stones"), count: 10, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // stones.json
    Recipe { input: Ingredient::Tag("minecraft:wool"), count: 1, output: "theurgy:mercury_shard", output_count: 1, time: 100 }, // wool.json
];
// END GENERATED DISTILLATION RECIPES

/// The first distillation recipe the item matches, as the distiller's cached
/// check picks one.
#[must_use]
pub fn recipe_for_distillation(item: &str, in_tag: InTag<'_>) -> Option<&'static Recipe> {
    DISTILLATION_RECIPES
        .iter()
        .find(|recipe| recipe.input.accepts(item, in_tag))
}

/// The distiller's persisted counters, as the crystallised behaviour saves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Distiller {
    pub progress: u16,
    pub total: u16,
}

impl Distiller {
    /// A fresh distiller: no progress, the default distillation time.
    #[must_use]
    pub fn new() -> Self {
        Distiller {
            progress: 0,
            total: DISTILLATION_DEFAULT_TIME,
        }
    }

    /// The input slot's item changed: the recipe's time becomes the total, or
    /// the default when the item has no distillation recipe, and the progress
    /// starts over.
    pub fn input_changed(&mut self, item: &str, in_tag: InTag<'_>) {
        self.total =
            recipe_for_distillation(item, in_tag).map_or(DISTILLATION_DEFAULT_TIME, |r| r.time);
        self.progress = 0;
    }

    /// One server tick while heated like the oven's: progress only advances
    /// heated, with a matching recipe, a full sized ingredient and room for
    /// the whole result; anything else resets the progress to 0.
    pub fn tick(
        &mut self,
        heated: bool,
        input: Option<(&str, u32)>,
        output: Option<(&str, u32)>,
        in_tag: InTag<'_>,
    ) -> Step {
        let Some((item, held)) = input else {
            return self.stop();
        };
        let Some(recipe) = recipe_for_distillation(item, in_tag) else {
            return self.stop();
        };
        let craftable = held >= recipe.count && output_fits(recipe, output);
        if !heated || !craftable {
            return self.stop();
        }
        self.progress = self.progress.saturating_add(1);
        if self.progress < self.total {
            return Step::Working;
        }
        self.progress = 0;
        self.total = recipe.time;
        Step::Craft(recipe)
    }

    fn stop(&mut self) -> Step {
        self.progress = 0;
        Step::Stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_tag(item: &str, tag: &str) -> bool {
        let members: &[&str] = match tag {
            "minecraft:dirt" => &["minecraft:dirt", "minecraft:coarse_dirt"],
            "theurgy:ores/mercury/high" => &["minecraft:diamond_ore"],
            "theurgy:ores/mercury/low" => &["minecraft:iron_ore"],
            _ => &[],
        };
        members.contains(&item)
    }

    /// `distillation/*.json`: 45 recipes, all 100 ticks, all one shard kind out.
    #[test]
    fn every_jar_distillation_recipe_is_carried() {
        assert_eq!(DISTILLATION_RECIPES.len(), 45, "the jar ships 45");
        assert!(DISTILLATION_RECIPES.iter().all(|r| r.time == 100));
        assert!(
            DISTILLATION_RECIPES
                .iter()
                .all(|r| r.output == MERCURY_SHARD)
        );
        assert_eq!(
            DISTILLATION_RECIPES
                .iter()
                .filter(|r| matches!(r.input, Ingredient::Tag(_)))
                .count(),
            32,
            "32 recipes name a tag, 13 name an item (beef/bread/chicken/cod/cooked_*/porkchop/rabbit/salmon)"
        );
    }

    /// `bread.json`: 1 bread → 1 mercury shard.
    #[test]
    fn bread_gives_one_shard() {
        let recipe = recipe_for_distillation("minecraft:bread", &|_: &str, _: &str| false)
            .expect("bread distils");
        assert_eq!((recipe.count, recipe.output_count), (1, 1));
    }

    /// `beef.json`: the sized ingredient is 2 raw beef for 1 shard.
    #[test]
    fn beef_needs_two_for_one_shard() {
        let recipe = recipe_for_distillation("minecraft:beef", &|_: &str, _: &str| false)
            .expect("beef distils");
        assert_eq!((recipe.count, recipe.output_count), (2, 1));
        let mut distiller = Distiller::new();
        distiller.input_changed("minecraft:beef", &|_: &str, _: &str| false);
        assert_eq!(
            distiller.tick(
                true,
                Some(("minecraft:beef", 1)),
                None,
                &|_: &str, _: &str| false
            ),
            Step::Stopped,
            "one beef does not progress"
        );
    }

    /// `dirt.json`: 25 of the `#minecraft:dirt` tag for 1 shard.
    #[test]
    fn dirt_tag_needs_twenty_five() {
        let recipe = recipe_for_distillation("minecraft:dirt", &in_tag).expect("dirt distils");
        assert_eq!((recipe.count, recipe.output_count), (25, 1));
    }

    /// `ores.mercury.high.json`: 1 high ore → 50 shards, which still fits a slot.
    #[test]
    fn high_ore_gives_fifty_shards() {
        let recipe =
            recipe_for_distillation("minecraft:diamond_ore", &in_tag).expect("high ore distils");
        assert_eq!((recipe.count, recipe.output_count), (1, 50));
        assert!(output_fits(recipe, None), "50 shards fit an empty slot");
    }

    /// The shard itself is the output, never an input: it has no recipe.
    #[test]
    fn a_shard_is_not_an_input() {
        assert!(recipe_for_distillation(MERCURY_SHARD, &in_tag).is_none());
    }

    /// One distillation takes the recipe's 100 heated ticks, then crafts.
    #[test]
    fn a_craft_takes_a_hundred_heated_ticks() {
        let none = &|_: &str, _: &str| false;
        let mut distiller = Distiller::new();
        distiller.input_changed("minecraft:bread", none);
        let input = Some(("minecraft:bread", 1));
        for _ in 0..DISTILLATION_DEFAULT_TIME - 1 {
            assert_eq!(distiller.tick(true, input, None, none), Step::Working);
        }
        let Step::Craft(recipe) = distiller.tick(true, input, None, none) else {
            panic!("the 100th heated tick crafts");
        };
        assert_eq!(recipe.output, MERCURY_SHARD);
        assert_eq!(distiller.progress, 0);
    }

    /// Cold ticks never progress and throw progress away.
    #[test]
    fn cold_never_progresses() {
        let none = &|_: &str, _: &str| false;
        let mut distiller = Distiller::new();
        distiller.input_changed("minecraft:bread", none);
        for _ in 0..200 {
            assert_eq!(
                distiller.tick(false, Some(("minecraft:bread", 64)), None, none),
                Step::Stopped
            );
        }
        assert_eq!(distiller.progress, 0);
    }
}
