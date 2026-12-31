//! Custom Horizon recipe serializers and runtime recipe cache.
//!
//! Registers:
//! - `refurbished_furniture:crafting_special_door_mat_copy` (`CraftingRecipeKind`)
//! - 8 machine recipe types via `register_recipe_type` + `register_raw_recipe_serializer`:
//!   workbench_constructing, cutting_board_slicing, cutting_board_combining,
//!   oven_baking, freezer_solidifying, frying_pan_cooking, toaster_heating, microwave_heating.

use crate::rules::{self, CombiningRecipe, SimpleRecipe, WorkbenchRecipe};
use mod_api::*;

/// Minimal wire payload for `crafting_special_door_mat_copy`.
#[derive(Clone, Debug, PartialEq, mod_api::Wire)]
pub struct DoorMatCopyRecipe {
    pub marker: u8,
}

/// Matches a crafting grid containing exactly two `refurbished_furniture:door_mat` items.
pub struct DoorMatCopyKind {
    door_mat: ItemKey,
}

impl DoorMatCopyKind {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self { door_mat: r.item_key("refurbished_furniture:door_mat") }
    }
}

impl CraftingRecipeKind for DoorMatCopyKind {
    type Value = DoorMatCopyRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<DoorMatCopyRecipe>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _json: &str) -> Result<DoorMatCopyRecipe, String> {
        Ok(DoorMatCopyRecipe { marker: 1 })
    }

    fn write(&self, _value: &DoorMatCopyRecipe) -> Result<String, String> {
        Ok("{\"category\":\"misc\"}".to_string())
    }

    fn matches(&self, _value: &DoorMatCopyRecipe, grid: CraftingGrid) -> bool {
        let filled: Vec<&ItemStack> = grid.cells.iter().flatten().collect();
        filled.len() == 2 && filled.iter().all(|s| s.item() == self.door_mat)
    }

    fn assemble(&self, _value: &DoorMatCopyRecipe, grid: CraftingGrid) -> Option<ItemStack> {
        let filled: Vec<&ItemStack> = grid.cells.iter().flatten().collect();
        if filled.len() == 2 && filled.iter().all(|s| s.item() == self.door_mat) {
            ItemStack::new(self.door_mat, 1)
        } else {
            None
        }
    }

    fn remaining_items(&self, _value: &DoorMatCopyRecipe, grid: CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        let mut kept_one = false;
        Some(
            grid.cells
                .into_iter()
                .map(|cell| {
                    let s = cell?;
                    if !kept_one && s.item() == self.door_mat {
                        kept_one = true;
                        ItemStack::new(self.door_mat, 1)
                    } else {
                        None
                    }
                })
                .collect(),
        )
    }
}

/// Parsed runtime cache of all 8 custom machine recipe tables loaded from Horizon's recipe manager.
#[derive(Default)]
pub struct RecipeCache {
    loaded: bool,
    pub workbench: Vec<WorkbenchRecipe>,
    pub cutting_slice: Vec<SimpleRecipe>,
    pub cutting_combine: Vec<CombiningRecipe>,
    pub oven: Vec<SimpleRecipe>,
    pub freezer: Vec<SimpleRecipe>,
    pub frying_pan: Vec<SimpleRecipe>,
    pub toaster: Vec<SimpleRecipe>,
    pub microwave: Vec<SimpleRecipe>,
}

impl RecipeCache {
    pub fn ensure_loaded(&mut self, host: &dyn ServerHost) {
        if self.loaded {
            return;
        }
        self.reload(host);
    }

    #[cfg(test)]
    pub fn mark_loaded_for_test(&mut self) {
        self.loaded = true;
    }

    pub fn reload(&mut self, host: &dyn ServerHost) {
        self.workbench = host
            .recipes_of_type(rules::RECIPE_WORKBENCH)
            .iter()
            .filter_map(|r| rules::parse_workbench_recipe(r.id.as_str(), &r.json.to_string()))
            .collect();
        self.cutting_slice = load_simple(host, rules::RECIPE_CUTTING_SLICE, 1);
        self.cutting_combine = host
            .recipes_of_type(rules::RECIPE_CUTTING_COMBINE)
            .iter()
            .filter_map(|r| rules::parse_combining_recipe(r.id.as_str(), &r.json.to_string()))
            .collect();
        self.oven = load_simple(host, rules::RECIPE_OVEN, 200);
        self.freezer = load_simple(host, rules::RECIPE_FREEZER, 2400);
        self.frying_pan = load_simple(host, rules::RECIPE_FRYING_PAN, 400);
        self.toaster = load_simple(host, rules::RECIPE_TOASTER, 400);
        self.microwave = load_simple(host, rules::RECIPE_MICROWAVE, 200);
        self.loaded = true;
    }

    pub fn count_of(&self, kind: &str) -> usize {
        match kind {
            rules::RECIPE_WORKBENCH => self.workbench.len(),
            rules::RECIPE_CUTTING_SLICE => self.cutting_slice.len(),
            rules::RECIPE_CUTTING_COMBINE => self.cutting_combine.len(),
            rules::RECIPE_OVEN => self.oven.len(),
            rules::RECIPE_FREEZER => self.freezer.len(),
            rules::RECIPE_FRYING_PAN => self.frying_pan.len(),
            rules::RECIPE_TOASTER => self.toaster.len(),
            rules::RECIPE_MICROWAVE => self.microwave.len(),
            _ => 0,
        }
    }

    pub fn total(&self) -> usize {
        self.workbench.len()
            + self.cutting_slice.len()
            + self.cutting_combine.len()
            + self.oven.len()
            + self.freezer.len()
            + self.frying_pan.len()
            + self.toaster.len()
            + self.microwave.len()
    }
}

fn load_simple(host: &dyn ServerHost, kind: &str, default_time: u32) -> Vec<SimpleRecipe> {
    host.recipes_of_type(kind)
        .iter()
        .filter_map(|r| rules::parse_simple_recipe(r.id.as_str(), &r.json.to_string(), default_time))
        .collect()
}
