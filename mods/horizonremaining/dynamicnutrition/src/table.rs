//! What every item is worth. In order: values from a data file, a nutrient tag, the item's recipe,
//! its food tags, the name of another food it is a serving of, the words in its name.
use std::collections::{HashMap, HashSet};

use crate::nutrient::{ALL, COUNT, NOTHING, Set, Values, scaled, total};
use crate::words;

const MOST: i32 = 32;
const COOKED: f32 = 1.25;
const LEAST_SIZE: f32 = 4.0;
const SIZE_SCALE: f32 = 2.5;
const DEEPEST: usize = 20;
/// How many ingredients a tooltip names.
const NAMED: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct ItemFacts {
    pub id: String,
    /// Hunger and saturation, for anything with food in it.
    pub food: Option<(i32, f32)>,
    /// Can be consumed.
    pub consumable: bool,
    pub single: bool,
    /// Wears out with use.
    pub damageable: bool,
    pub leaves_remainder: bool,
    pub tags: Vec<String>,
}

impl ItemFacts {
    fn names(&self) -> (&str, &str) {
        self.id.split_once(':').unwrap_or(("minecraft", &self.id))
    }

    pub fn edible(&self) -> bool {
        self.food.is_some() && self.consumable
    }

    /// Something a recipe uses rather than eats. A whole pie or cake may also come one to a slot, so
    /// what is named after food only counts as a tool when it wears out.
    fn tool(&self) -> bool {
        let empty = ["minecraft:glass_bottle", "minecraft:bowl", "minecraft:bucket"];
        empty.contains(&self.id.as_str())
            || !self.edible()
                && self.single
                && !self.leaves_remainder
                && (self.damageable || words::of_name(self.names().1) == 0)
    }
}

/// Items are named by their place in the catalog.
#[derive(Clone, Debug, Default)]
pub struct RecipeFacts {
    pub id: String,
    pub cooks: bool,
    /// For each place, the items that fit it.
    pub ingredients: Vec<Vec<usize>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    None,
    Explicit,
    Tag,
    Recipe,
    Heuristic,
    Name,
    Words,
}

impl Source {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Explicit,
        Self::Tag,
        Self::Recipe,
        Self::Heuristic,
        Self::Name,
        Self::Words,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Explicit => "explicit",
            Self::Tag => "tag",
            Self::Recipe => "recipe",
            Self::Heuristic => "heuristic",
            Self::Name => "name",
            Self::Words => "words",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worth {
    pub values: Values,
    pub source: Source,
    /// The items the values came from.
    pub from: Vec<usize>,
    set: Set,
    shape: Shape,
}

/// Shares of the five, adding up to one or to nothing.
type Shape = [f32; COUNT];

fn normalised(sum: Shape) -> Shape {
    let total: f32 = sum.iter().sum();
    if total <= 0.0 { [0.0; COUNT] } else { sum.map(|share| share / total) }
}

fn even(set: Set) -> Shape {
    normalised(std::array::from_fn(|n| f32::from(set >> n & 1)))
}

fn add(sum: &mut Shape, shape: &Shape) {
    sum.iter_mut().zip(shape).for_each(|(sum, share)| *sum += share);
}

/// The nutrients a food has a quarter as much of as of its strongest, or more.
fn strongest(values: &Values) -> Set {
    let max = values.iter().copied().max().unwrap_or(0);
    let strong = |n: &usize| values[*n] > 0 && values[*n] * 4 >= max;
    (0..COUNT).filter(strong).fold(0, |set, n| set | 1 << n)
}

#[derive(Default)]
pub struct Table {
    items: Vec<ItemFacts>,
    by_id: HashMap<String, usize>,
    by_path: HashMap<String, Vec<usize>>,
    /// By what they make, in the order of their ids.
    recipes: HashMap<usize, Vec<RecipeFacts>>,
    explicit: HashMap<usize, Values>,
    known: HashMap<usize, Worth>,
    resolving: HashSet<usize>,
}

impl Table {
    /// `recipes` come with the item each makes.
    pub fn new(items: Vec<ItemFacts>, recipes: Vec<(usize, RecipeFacts)>) -> Self {
        let mut table = Self::default();
        for (index, item) in items.iter().enumerate() {
            table.by_id.insert(item.id.clone(), index);
            table.by_path.entry(item.names().1.to_owned()).or_default().push(index);
        }
        table.items = items;
        for (makes, recipe) in recipes {
            table.recipes.entry(makes).or_default().push(recipe);
        }
        for recipes in table.recipes.values_mut() {
            recipes.sort_by(|a, b| a.id.cmp(&b.id));
        }
        table
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    pub fn item(&self, index: usize) -> &ItemFacts {
        &self.items[index]
    }

    pub fn foods(&self) -> impl Iterator<Item = usize> {
        (0..self.items.len()).filter(|index| self.items[*index].edible())
    }

    pub fn explicit_len(&self) -> usize {
        self.explicit.len()
    }

    pub fn known_len(&self) -> usize {
        self.known.len()
    }

    /// Values that win over anything worked out. A later call for the same item wins.
    pub fn set_explicit(&mut self, id: &str, values: Values) {
        if let Some(index) = self.index(id)
            && total(&values) > 0
        {
            self.explicit.insert(index, values);
            self.known.clear();
        }
    }

    pub fn worth(&mut self, item: usize) -> Worth {
        self.resolve(item, 0)
    }

    fn resolve(&mut self, item: usize, depth: usize) -> Worth {
        if let Some(known) = self.known.get(&item) {
            return known.clone();
        }
        if let Some(values) = self.explicit.get(&item) {
            let values = values.map(|value| value.clamp(0, MOST));
            let worth = Worth {
                values,
                source: Source::Explicit,
                from: Vec::new(),
                set: strongest(&values),
                shape: normalised(values.map(|value| value as f32)),
            };
            self.known.insert(item, worth.clone());
            return worth;
        }
        let edible = self.items[item].edible();
        let path = self.items[item].names().1.to_owned();
        // Cut short by a loop or by depth: the answer is not kept.
        let mut limited = false;
        let mut worth = Worth { set: self.nutrient_tags(item), ..Worth::default() };
        let mut shape = None;
        if worth.set != 0 {
            worth.source = Source::Tag;
        } else if depth >= DEEPEST || !self.resolving.insert(item) {
            limited = true;
        } else {
            let made = self.from_recipes(item, depth);
            self.resolving.remove(&item);
            if let Some((set, mix, from)) = made {
                worth = Worth { set, from, source: Source::Recipe, ..worth };
                shape = Some(mix);
            }
        }
        if worth.set == 0 && !limited {
            worth.set = words::of_tags(&self.items[item].tags, &path, edible);
            worth.source = Source::Heuristic;
        }
        let mut same_food = None;
        if worth.set == 0 && !limited && depth < DEEPEST && edible && self.resolving.insert(item) {
            if let Some((stem, of)) = self.stem(item, depth) {
                worth.set = of.set;
                worth.source = Source::Name;
                worth.from = vec![stem];
                let stem_path = self.items[stem].names().1;
                if total(&of.values) > 0 && words::is_serving(&path, stem_path) {
                    same_food = self.same_food(item, stem, of.values);
                }
                if same_food.is_none() {
                    let own = words::of_name(&path);
                    worth.set |= own;
                    let mut both = of.shape;
                    add(&mut both, &even(own));
                    shape = Some(normalised(both));
                }
            }
            self.resolving.remove(&item);
        }
        if worth.set == 0 && !limited && edible {
            worth.set = words::of_name(&path);
            worth.source = Source::Words;
        }
        worth.shape = match same_food {
            Some(values) => normalised(values.map(|value| value as f32)),
            None => shape.unwrap_or_else(|| even(worth.set)),
        };
        worth.values = same_food.unwrap_or_else(|| {
            let size = self.size(item, worth.set.count_ones());
            worth.shape.map(|share| (size * share).round() as i32)
        });
        if self.is_cooked(item) {
            worth.values = scaled(worth.values, COOKED);
        }
        worth.values = worth.values.map(|value| value.min(MOST));
        if worth.set == 0 {
            worth.source = Source::None;
        }
        if !limited {
            self.known.insert(item, worth.clone());
        }
        worth
    }

    fn nutrient_tags(&self, item: usize) -> Set {
        let own = self.items[item].tags.iter();
        own.filter_map(|tag| tag.strip_prefix("dynamicnutrition:nutrient/"))
            .filter_map(|name| ALL.iter().position(|nutrient| nutrient.name == name))
            .fold(0, |set, n| set | 1 << n)
    }

    /// The mod's own recipes speak for its food, then the game's, then anybody's.
    fn tier(recipe: &str, own: &str) -> usize {
        match recipe.split_once(':').map_or("minecraft", |(namespace, _)| namespace) {
            namespace if namespace == own => 0,
            "minecraft" => 1,
            _ => 2,
        }
    }

    fn from_recipes(&mut self, item: usize, depth: usize) -> Option<(Set, Shape, Vec<usize>)> {
        let own = self.items[item].names().0.to_owned();
        let edible = self.items[item].edible();
        let recipes = self.recipes.get(&item)?.clone();
        for tier in 0..3 {
            let mut found = 0;
            let mut from = Vec::new();
            let mut mix = [0.0; COUNT];
            let mut made = false;
            for recipe in recipes.iter().filter(|recipe| Self::tier(&recipe.id, &own) == tier) {
                made = true;
                let mut of_recipe = [0.0; COUNT];
                for fits in &recipe.ingredients {
                    let Some(ingredient) = self.pick(fits, &own) else {
                        continue;
                    };
                    let it = &self.items[ingredient];
                    // A stranger's recipe that turns food into something else says nothing about it.
                    let skipped = ingredient == item || it.tool() || !edible && tier == 2 && it.edible();
                    if skipped {
                        continue;
                    }
                    let worth = self.resolve(ingredient, depth + 1);
                    if worth.set == 0 {
                        continue;
                    }
                    if !from.contains(&ingredient) {
                        from.push(ingredient);
                    }
                    found |= worth.set;
                    add(&mut of_recipe, &worth.shape);
                }
                add(&mut mix, &normalised(of_recipe));
            }
            if found != 0 {
                from.truncate(NAMED);
                return Some((found, normalised(mix), from));
            }
            if !edible && made && tier < 2 {
                return None;
            }
        }
        None
    }

    /// Which of the items that fit stands for the ingredient: the game's own, then food, seeds last.
    fn pick(&self, fits: &[usize], own: &str) -> Option<usize> {
        fits.iter().copied().min_by_key(|index| {
            let item = &self.items[*index];
            let (namespace, path) = item.names();
            let vanilla = namespace == "minecraft";
            let ours = usize::from(namespace != own);
            match (is_seed(path), item.edible()) {
                (false, _) if vanilla => 0,
                (_, true) => 1 + ours,
                (false, _) => 3 + ours,
                (true, _) => 5 + usize::from(!vanilla),
            }
        })
    }

    /// Another food this one is named after: from its own mod or the game first, and from any mod
    /// when the name is more than one word.
    fn stem(&mut self, item: usize, depth: usize) -> Option<(usize, Worth)> {
        let (namespace, path) = self.items[item].names();
        let mut found: Vec<usize> = Vec::new();
        for stem in words::stems(path) {
            let named = self.by_path.get(&stem).map_or(&[][..], Vec::as_slice);
            let of = |index: &usize| self.items[*index].names().0;
            let near = [namespace, "minecraft"].into_iter();
            let near = near.flat_map(|from| named.iter().filter(move |index| of(index) == from));
            let any = named.iter().filter(|_| stem.find('_').is_some_and(|at| at > 0));
            for index in near.chain(any) {
                if *index != item && !found.contains(index) {
                    found.push(*index);
                }
            }
        }
        found.into_iter().find_map(|stem| {
            let worth = self.resolve(stem, depth + 1);
            (worth.set != 0).then_some((stem, worth))
        })
    }

    /// `values` of one food, for another size of it.
    fn same_food(&self, item: usize, stem: usize, values: Values) -> Option<Values> {
        let [own, of] = [item, stem].map(|index| self.size(index, COUNT as u32));
        if own <= 0.0 || of <= 0.0 {
            return None;
        }
        Some(scaled(values, own / of)).filter(|values| *values != NOTHING)
    }

    /// How much there is to share out, by how much hunger the food fills.
    fn size(&self, item: usize, nutrients: u32) -> f32 {
        let Some((nutrition, saturation)) = self.items[item].food else {
            return 0.0;
        };
        let size = (nutrition as f32 + saturation).max(LEAST_SIZE) * SIZE_SCALE;
        size.min(MOST as f32 * nutrients as f32)
    }

    fn is_cooked(&self, item: usize) -> bool {
        let own = self.items[item].names().0;
        let recipes = self.recipes.get(&item).map_or(&[][..], Vec::as_slice);
        recipes.iter().filter(|recipe| recipe.cooks).any(|recipe| {
            let mut inputs = recipe.ingredients.iter();
            inputs.any(|fits| self.pick(fits, own).is_some_and(|i| self.items[i].food.is_some()))
        })
    }
}

fn is_seed(path: &str) -> bool {
    path.split('_').any(|word| {
        word == "seed" || word == "seeds" || word.ends_with("seeditem") || word.ends_with("seedsitem")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct World {
        items: Vec<ItemFacts>,
        recipes: Vec<(usize, RecipeFacts)>,
    }

    impl World {
        fn new() -> Self {
            Self { items: Vec::new(), recipes: Vec::new() }
        }

        fn food(mut self, id: &str, food: (i32, f32), tags: &[&str]) -> Self {
            let tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
            let food = Some(food).filter(|food| food.0 > 0);
            let consumable = food.is_some();
            self.items.push(ItemFacts { id: id.into(), food, consumable, tags, ..ItemFacts::default() });
            self
        }

        fn thing(self, id: &str, tags: &[&str]) -> Self {
            self.food(id, (0, 0.0), tags)
        }

        fn at(&self, id: &str) -> usize {
            self.items.iter().position(|item| item.id == id).unwrap()
        }

        fn recipe(mut self, id: &str, makes: &str, ingredients: &[&str], cooks: bool) -> Self {
            let ingredients = ingredients
                .iter()
                .map(|fits| fits.split('|').map(|id| self.at(id)).collect())
                .collect();
            let recipe = RecipeFacts { id: id.into(), cooks, ingredients };
            self.recipes.push((self.at(makes), recipe));
            self
        }

        fn table(self) -> Table {
            Table::new(self.items, self.recipes)
        }
    }

    fn worth(table: &mut Table, id: &str) -> Worth {
        let index = table.index(id).unwrap();
        table.worth(index)
    }

    /// Against the Java edition's own export of these foods without its data file.
    #[test]
    fn the_numbers_are_the_java_editions() {
        let mut table = World::new()
            .thing("minecraft:wheat", &["c:crops/wheat"])
            .thing("minecraft:cocoa_beans", &["c:crops/cocoa_bean"])
            .food("minecraft:apple", (4, 2.4), &["c:foods/fruit"])
            .food("minecraft:beef", (3, 1.8), &["c:foods/raw_meat"])
            .food("minecraft:cooked_beef", (8, 12.8), &["c:foods/cooked_meat"])
            .food("minecraft:bread", (5, 6.0), &["c:foods/bread"])
            .food("minecraft:cookie", (2, 0.4), &["c:foods/cookie"])
            .food("minecraft:cod", (2, 0.4), &["c:foods/raw_fish"])
            .food("minecraft:mushroom_stew", (6, 7.2), &["c:foods/soup"])
            .food("minecraft:cooked_cod", (5, 6.0), &["c:foods/cooked_fish"])
            .recipe("minecraft:bread", "minecraft:bread", &["minecraft:wheat"; 3], false)
            .recipe(
                "minecraft:cookie",
                "minecraft:cookie",
                &["minecraft:wheat", "minecraft:cocoa_beans", "minecraft:wheat"],
                false,
            )
            .recipe("minecraft:cooked_beef", "minecraft:cooked_beef", &["minecraft:beef"], true)
            .recipe("minecraft:cooked_cod", "minecraft:cooked_cod", &["minecraft:cod"], true)
            .table();
        let cases = [
            ("minecraft:apple", [8, 0, 0, 8, 0], Source::Heuristic),
            ("minecraft:beef", [0, 6, 6, 0, 0], Source::Heuristic),
            ("minecraft:cooked_beef", [0, 32, 32, 0, 0], Source::Recipe),
            ("minecraft:bread", [28, 0, 0, 0, 0], Source::Recipe),
            ("minecraft:cookie", [8, 0, 2, 0, 0], Source::Recipe),
            ("minecraft:cooked_cod", [0, 18, 0, 0, 18], Source::Recipe),
            ("minecraft:mushroom_stew", [11, 0, 0, 11, 11], Source::Heuristic),
        ];
        for (id, values, source) in cases {
            let worth = worth(&mut table, id);
            assert_eq!((worth.values, worth.source), (values, source), "{id}");
        }
    }

    #[test]
    fn values_from_a_file_win_and_are_capped() {
        let mut table = World::new().food("a:beef", (4, 2.0), &["c:foods/raw_meat"]).table();
        table.set_explicit("a:beef", [40, 0, 0, 3, 0]);
        table.set_explicit("a:gone", [1; COUNT]);
        assert_eq!(table.explicit_len(), 1);
        let worth = worth(&mut table, "a:beef");
        assert_eq!((worth.values, worth.source), ([32, 0, 0, 3, 0], Source::Explicit));
        assert_eq!(worth.set, 1);
    }

    #[test]
    fn a_nutrient_tag_wins_over_the_recipe() {
        let mut table = World::new()
            .thing("minecraft:wheat", &["c:crops/wheat"])
            .food("a:bar", (4, 0.0), &["dynamicnutrition:nutrient/protein"])
            .recipe("a:bar", "a:bar", &["minecraft:wheat"], false)
            .table();
        let worth = worth(&mut table, "a:bar");
        assert_eq!((worth.values, worth.source), ([0, 10, 0, 0, 0], Source::Tag));
    }

    #[test]
    fn recipes_that_go_in_circles_end() {
        let mut table = World::new()
            .food("a:block", (4, 0.0), &[])
            .food("a:slab", (4, 0.0), &[])
            .recipe("a:1", "a:block", &["a:slab"], false)
            .recipe("a:2", "a:slab", &["a:block"], false)
            .table();
        assert_eq!(worth(&mut table, "a:block").source, Source::None);
        assert_eq!(worth(&mut table, "a:slab").values, NOTHING);
        assert!(table.resolving.is_empty());
    }

    #[test]
    fn the_mods_own_recipe_speaks_first_and_tools_never() {
        let mut table = World::new()
            .thing("minecraft:wheat", &["c:crops/wheat"])
            .thing("minecraft:bowl", &["c:foods/fruit"])
            .food("minecraft:beef", (3, 1.8), &["c:foods/raw_meat"])
            .food("a:dish", (4, 0.0), &[])
            .recipe("b:dish", "a:dish", &["minecraft:beef"], false)
            .recipe("a:dish", "a:dish", &["minecraft:wheat", "minecraft:bowl"], false)
            .table();
        let dish = worth(&mut table, "a:dish");
        assert_eq!((dish.values, dish.from.len()), ([10, 0, 0, 0, 0], 1));
    }

    #[test]
    fn a_slice_is_worth_its_pie_and_a_knife_nothing() {
        let mut world = World::new()
            .food("minecraft:apple", (4, 2.4), &["c:foods/fruit"])
            .thing("a:apple_pie", &[])
            .thing("a:carrot_knife", &["c:foods/fruit"])
            .food("a:pie_slice", (3, 1.8), &["c:foods/pie"])
            .recipe("a:pie", "a:apple_pie", &["minecraft:apple"], false)
            .recipe("a:cut", "a:pie_slice", &["a:apple_pie", "a:carrot_knife"], false);
        world.items[1].single = true;
        (world.items[2].single, world.items[2].damageable) = (true, true);
        let mut table = world.table();
        let slice = worth(&mut table, "a:pie_slice");
        assert_eq!((slice.values, slice.source), ([6, 0, 0, 6, 0], Source::Recipe));
        assert_eq!(slice.from, [1]);
    }

    #[test]
    fn a_cup_of_a_food_is_that_food_in_its_own_size() {
        let mut table = World::new()
            .food("a:pea_soup", (8, 8.0), &["c:foods/soup"])
            .food("a:pea_soup_cup", (4, 4.0), &[])
            .food("a:odd_thing", (4, 4.0), &[])
            .food("a:odd_berry", (4, 4.0), &[])
            .table();
        table.set_explicit("a:pea_soup", [20, 10, 4, 8, 6]);
        let cup = worth(&mut table, "a:pea_soup_cup");
        assert_eq!((cup.values, cup.source), ([10, 5, 2, 4, 3], Source::Name));
        assert_eq!(worth(&mut table, "a:odd_thing").source, Source::None);
        assert_eq!(worth(&mut table, "a:odd_berry").source, Source::Words);
    }

    #[test]
    fn the_games_own_item_stands_for_an_ingredient_and_seeds_do_not() {
        let table = World::new()
            .thing("b:grain", &[])
            .thing("minecraft:wheat_seeds", &[])
            .food("b:rice", (2, 1.0), &[])
            .food("a:rice", (2, 1.0), &[])
            .thing("minecraft:wheat", &[])
            .table();
        let pick = |fits: &[usize]| table.pick(fits, "a").map(|i| table.item(i).id.as_str());
        assert_eq!(pick(&[0, 1, 2, 3, 4]), Some("minecraft:wheat"));
        assert_eq!(pick(&[0, 1, 2, 3]), Some("a:rice"));
        assert_eq!(pick(&[0, 1, 2]), Some("b:rice"));
        assert_eq!(pick(&[0, 1]), Some("b:grain"));
        assert_eq!(pick(&[]), None);
    }
}
