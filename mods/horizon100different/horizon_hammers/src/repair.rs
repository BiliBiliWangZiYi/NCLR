use std::collections::HashMap;

use mod_api::{CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind, ItemKey, ItemStack, Registrar};

use crate::items::TIERS;

const MATERIALS: [(&str, &[&str], [u32; 5]); 5] = [
    ("stone", &["cobblestone", "blackstone", "cobbled_deepslate"], [527, 3485, 4812, 6539, 8666]),
    ("iron", &["iron_ingot"], [825, 4081, 5706, 7731, 10156]),
    ("gold", &["gold_ingot"], [280, 2991, 4071, 5551, 7431]),
    ("diamond", &["diamond"], [4102, 10635, 15537, 20839, 26541]),
    ("netherite", &["netherite_ingot"], [5277, 12985, 19062, 25539, 32416]),
];

struct Material {
    ingredients: Vec<ItemKey>,
    amount: u32,
    full_repair: bool,
}

struct HammerRepair(HashMap<ItemKey, Material>);

impl HammerRepair {
    fn repair<'a>(&self, grid: &'a CraftingGrid) -> Option<(&'a ItemStack, u32)> {
        let mut occupied = grid.cells.iter().enumerate()
            .filter_map(|(slot, stack)| stack.as_ref().map(|stack| (slot, stack)));
        let first = occupied.next()?;
        let second = occupied.next()?;
        if occupied.next().is_some() {
            return None;
        }
        let (hammer, (_, ingredient), material) =
            if let Some(material) = self.0.get(&first.1.item()) {
                (first.1, second, material)
            } else {
                (second.1, first, self.0.get(&second.1.item())?)
            };
        if !hammer.is_damaged() || !material.ingredients.contains(&ingredient.item()) {
            return None;
        }
        let maximum = hammer.components().and_then(|patch| {
            match patch.as_nbt().get(&"minecraft:max_damage".into()) {
                Some(mod_api::Tag::Int(maximum)) => u32::try_from(*maximum).ok(),
                _ => None,
            }
        });
        let amount = maximum.map_or(material.amount, |maximum| {
            if material.full_repair { maximum } else { maximum.div_ceil(3) }
        }).max(1);
        Some((hammer, amount))
    }
}

impl CraftingRecipeKind for HammerRepair {
    type Value = ();

    fn codec(&self) -> Option<CraftingRecipeCodec<()>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn write(&self, _: &()) -> Result<String, String> {
        Ok("{}".into())
    }

    fn matches(&self, _: &(), grid: CraftingGrid) -> bool {
        self.repair(&grid).is_some()
    }

    fn assemble(&self, _: &(), grid: CraftingGrid) -> Option<ItemStack> {
        let (original, amount) = self.repair(&grid)?;
        let mut hammer = original.clone();
        hammer.set_damage(hammer.damage().saturating_sub(amount));
        Some(hammer)
    }
}

pub(crate) fn register(registrar: &mut dyn Registrar) {
    let mut hammers = HashMap::new();
    for (material, ingredients, durability) in MATERIALS {
        let ingredients: Vec<_> = ingredients.iter()
            .map(|name| registrar.item_key(&format!("minecraft:{name}"))).collect();
        for ((tier, _, _), maximum) in TIERS.into_iter().zip(durability) {
            let item = registrar.item_key(&format!("horizon_hammers:{material}_{tier}"));
            let amount = if material == "netherite" { maximum } else { maximum.div_ceil(3) };
            hammers.insert(item, Material { ingredients: ingredients.clone(), amount, full_repair: material == "netherite" });
        }
    }
    registrar.register_crafting_recipe_serializer("horizon_hammers:hammer_repair", HammerRepair(hammers));
}
