//! The recipes family: the load-time ingredient hooks, the recipe
//! sources answer, and the cooking lookup the pure surface reads the
//! game's recipe book through.
//!
//! Ported from the production crate's `hooks.rs` bodies
//! (`ingredient`, `ingredient_test`, `menu_links`) and its
//! `create()`-time cooking-lookup install. Two recorded differences
//! of shape, neither of computation:
//! - The old ingredient hooks took the ingredient data as JSON; the
//!   new events carry the loader's NBT compound, so the bridge
//!   converts it back with [`super::convert::compound_to_json`] —
//!   the exact inverse of the loader's documented JSON→NBT rules.
//! - The old cooking lookup read a client entry point
//!   (`pluto_cooking_recipes::cook`); the new one reads the host's
//!   recipe table (`RecipesHost::recipes_of_type`) through the
//!   current-host scope, installed once from `on_load`.

use horizon_core::nbt::Compound;

use crate::pure::recipe_api_v1::{self, CookingRecipe};

use super::convert;
use super::scope;

/// `ingredient`: the items a mod ingredient kind names, appended to
/// the loader's list.
pub fn ingredient(kind: &str, data: &Compound, items: &mut Vec<String>) {
    let data = convert::compound_to_json(data);
    if let Some(named) = recipe_api_v1::ingredient_items(kind, &data) {
        items.extend(named);
    }
}

/// `ingredient_test`: whether the stack fits the mod ingredient
/// kind. The pure registry's `None` (no kind registered, or the kind
/// has no test) keeps the incoming vanilla answer, as the production
/// hook's early return did.
pub fn ingredient_test(kind: &str, data: &Compound, stack: &mod_api::ItemStack, accept: bool) -> bool {
    // The loop context carries no host, so the stack's item id comes
    // from the primed key cache; an unprimed key keeps the vanilla
    // answer rather than guessing.
    let Some(parts) = convert::StackViewParts::of_cached(stack) else {
        return accept;
    };
    let data = convert::compound_to_json(data);
    let view = parts.view(stack);
    recipe_api_v1::ingredient_test(kind, &data, &view).unwrap_or(accept)
}

/// The cooking lookup the pure surface consults: the first recipe of
/// `kind` in the host's book whose ingredient names `item`. The old
/// host entry answered from the same book (`RecipeManager`), with a
/// stack-sensitive ingredient test the pure doc already excludes
/// ("a stack-sensitive ingredient test is the engine's and is not
/// replayed"), so membership in the ingredient's item set is the
/// whole test here too.
fn cooking_lookup(kind: &str, item: &str) -> Option<CookingRecipe> {
    let find = |host: &dyn mod_api::Host| -> Option<CookingRecipe> {
        for recipe in host.recipes_of_type(kind).iter() {
            if !recipe.ingredients.iter().any(|ingredient| ingredient.items.contains(item)) {
                continue;
            }
            let result = recipe.results.first()?;
            let result_id = super::keys::item_id(host, result.item());
            return Some(CookingRecipe {
                result: result_id,
                result_count: result.count(),
                experience: recipe.experience.unwrap_or(0.0),
                time: recipe.cooking_time.unwrap_or(0),
            });
        }
        None
    };
    if let Some(host) = scope::server_host() {
        return find(host);
    }
    if let Some(host) = scope::client_host() {
        return find(host);
    }
    None
}

/// Installs the host-backed lookups the pure surface reads through.
/// Called from `on_load`; the lookups themselves resolve the host
/// per call through the scope, so a reload's new book is what later
/// calls see.
pub fn install_lookups() {
    recipe_api_v1::set_cooking_lookup(cooking_lookup);
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_core::nbt::{JavaString, Tag};

    fn compound(entries: Vec<(&str, Tag)>) -> Compound {
        entries.into_iter().map(|(k, v)| (JavaString::from(k), v)).collect()
    }

    #[test]
    fn ingredient_appends_the_registered_kinds_items() {
        // No kind is registered in this test process: the hook must
        // append nothing and leave the loader's list untouched.
        let mut items = vec!["minecraft:stone".to_string()];
        ingredient("test:unregistered", &compound(vec![("item", Tag::String(JavaString::from("minecraft:iron_ingot")))]), &mut items);
        assert_eq!(items, vec!["minecraft:stone".to_string()]);
    }

    #[test]
    fn ingredient_routes_the_loaders_compound_to_the_kind_as_json() {
        // A registered kind reads its data as JSON; the bridge's
        // compound→JSON conversion must hand it the loader's values
        // (here the "item" string) in that form.
        recipe_api_v1::register_ingredient_kind(recipe_api_v1::IngredientKind {
            kind: "test:bridge_kind",
            items: |data| {
                data.get("item")
                    .and_then(|item| item.as_str())
                    .map(|item| vec![item.to_string()])
                    .unwrap_or_default()
            },
            test: |_, _| true,
        })
        .expect("kind registration");
        let mut items = Vec::new();
        ingredient(
            "test:bridge_kind",
            &compound(vec![("item", Tag::String(JavaString::from("minecraft:iron_ingot")))]),
            &mut items,
        );
        assert_eq!(items, vec!["minecraft:iron_ingot".to_string()]);
    }
}
