//! Reads the game's items, recipes and nutrition files into a table.
use std::collections::HashMap;

use mod_api::serde_json::Value;
use mod_api::{Host, Identifier, PackType, Tag};

use crate::ID;
use crate::nutrient::{NOTHING, by_name};
use crate::table::{ItemFacts, RecipeFacts, Table};

const COOKING: [&str; 3] = ["minecraft:smelting", "minecraft:smoking", "minecraft:campfire_cooking"];

pub fn build(host: &dyn Host) -> Table {
    let tags = host.tags();
    let mut names = HashMap::new();
    let mut items = Vec::new();
    for key in host.item_keys() {
        let own = tags.item_tags(key).unwrap_or_default();
        let named = own.into_iter().filter_map(|tag| {
            let name = names.entry(tag).or_insert_with(|| tags.name(tag).map(|name| name.to_string()));
            name.clone()
        });
        items.push(ItemFacts {
            id: key.id(host),
            food: host.item_default_component(key, "minecraft:food").map(|food| food_of(&food)),
            consumable: host.item_default_component(key, "minecraft:consumable").is_some(),
            damageable: host.max_damage(key).is_some_and(|most| most > 0),
            single: host.max_stack_size(key) == Some(1),
            leaves_remainder: leaves_remainder(host, key),
            tags: named.collect(),
        });
    }
    let index: HashMap<String, usize> =
        items.iter().enumerate().map(|(index, item)| (item.id.clone(), index)).collect();
    let recipes = recipes(host, &index);
    let mut table = Table::new(items, recipes);
    values(host, &mut table);
    table
}

fn number(tag: Option<&Tag>) -> f32 {
    match tag {
        Some(Tag::Int(value)) => *value as f32,
        Some(Tag::Long(value)) => *value as f32,
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        _ => 0.0,
    }
}

fn food_of(food: &Tag) -> (i32, f32) {
    (number(food.get("nutrition")) as i32, number(food.get("saturation")))
}

/// Such as a bucket of milk, which is an ingredient and not a tool.
fn leaves_remainder(host: &dyn Host, key: mod_api::ItemKey) -> bool {
    ["minecraft:use_remainder", "minecraft:crafting_remainder"]
        .iter()
        .any(|component| host.item_default_component(key, component).is_some())
        || matches!(key.id(host).as_str(), "minecraft:milk_bucket" | "minecraft:water_bucket" | "minecraft:lava_bucket")
}

fn recipes(host: &dyn Host, index: &HashMap<String, usize>) -> Vec<(usize, RecipeFacts)> {
    let mut found = Vec::new();
    for kind in host.recipe_types().iter() {
        for recipe in host.recipes_of_type(kind).iter() {
            let mut ingredients: Vec<_> = recipe.ingredients.clone();
            let mut makes: Vec<String> =
                recipe.results.iter().map(|stack| stack.item().id(host)).collect();
            if ingredients.is_empty() && makes.is_empty() {
                (ingredients, makes) = from_file(host, &recipe.json);
            }
            let fits = |one: &mod_api::Ingredient| {
                one.order.iter().filter_map(|id| index.get(id).copied()).collect()
            };
            let ingredients: Vec<Vec<usize>> = ingredients.iter().map(fits).collect();
            if ingredients.is_empty() {
                continue;
            }
            let cooks = COOKING.contains(&kind.as_str());
            for made in makes.iter().filter_map(|id| index.get(id)) {
                let ingredients = ingredients.clone();
                found.push((*made, RecipeFacts { id: recipe.id.clone(), cooks, ingredients }));
            }
        }
    }
    found
}

/// Another mod's kind of recipe, if its file names what goes in and what comes out in a usual way.
fn from_file(host: &dyn Host, json: &Value) -> (Vec<mod_api::Ingredient>, Vec<String>) {
    let list = |keys: &[&str]| -> Vec<Value> {
        let named = keys.iter().find_map(|key| json.get(*key));
        match named {
            Some(Value::Array(all)) => all.clone(),
            Some(one) => vec![one.clone()],
            None => Vec::new(),
        }
    };
    let ingredients = list(&["ingredients", "ingredient", "input"])
        .iter()
        .filter_map(|one| host.recipe_ingredient(&one.to_string()).ok()?)
        .collect();
    let makes = list(&["result", "results", "output"])
        .iter()
        .filter_map(|one| match one {
            Value::String(id) => Some(id.clone()),
            one => {
                // Farmer's Delight wraps the stack of a cutting result.
                let one = one.get("item").filter(|item| item.is_object()).unwrap_or(one);
                let id = one.get("id").or_else(|| one.get("item"))?;
                id.as_str().map(str::to_owned)
            }
        })
        .map(|id| if id.contains(':') { id } else { format!("minecraft:{id}") })
        .collect();
    (ingredients, makes)
}

/// Every pack's `nutrition/*.json`. Ours go in first, so anybody else's file wins over them.
fn values(host: &dyn Host, table: &mut Table) {
    let mut files = host.list_resources(PackType::ServerData, "nutrition", ".json");
    files.sort_by_key(|file| (file.namespace() != ID, file.to_string()));
    for file in files {
        if let Err(why) = read_values(host, &file, table) {
            eprintln!("{ID}: {file}: {why}");
        }
    }
}

fn read_values(host: &dyn Host, file: &Identifier, table: &mut Table) -> Result<(), String> {
    let bytes = host.resource(PackType::ServerData, file).ok_or("could not be read")?;
    let json = std::str::from_utf8(&bytes).map_err(|why| why.to_string())?;
    let json: Value = json.parse().map_err(|why| format!("{why}"))?;
    let foods = json.as_object().ok_or("is not a list of foods")?;
    for (id, amounts) in foods {
        let id = if id.contains(':') { id.clone() } else { format!("minecraft:{id}") };
        let mut values = NOTHING;
        for (name, amount) in amounts.as_object().ok_or_else(|| format!("{id} has no amounts"))? {
            match (by_name(name), amount.as_i64()) {
                (Some(n), Some(amount)) => values[n] = amount.clamp(0, i64::from(i32::MAX)) as i32,
                (None, _) => eprintln!("{ID}: {file}: {id} names the unknown nutrient '{name}'"),
                (_, None) => eprintln!("{ID}: {file}: {id}: '{name}' is not a whole number"),
            }
        }
        table.set_explicit(&id, values);
    }
    Ok(())
}
