use super::*;
pub const WOOD: [&str; 2] = ["civilization:firewood", "minecraft:stick"];
pub const COATINGS: [&str; 3] = [FAT, "civilization:resin", "civilization:birch_bark"];
pub const STONES: [&str; 2] = [
    "civilization:sandstone_chunk",
    "civilization:limestone_chunk",
];

pub(super) fn register(r: &mut dyn Registrar) {
    let torch = Torch {
        key: r.item_key(TORCH),
        wood: WOOD.map(|s| r.item_key(s)),
        cord: r.item_key(crate::tools::FIBER_CORD_ID),
        coatings: COATINGS.map(|s| r.item_key(s)),
    };
    let lamp = Lamp {
        key: r.item_key(LAMP),
        stone: STONES.map(|s| r.item_key(s)),
        hammer: crate::rubble::HAMMERSTONES.map(|s| r.item_key(s)),
        fat: r.item_key(FAT),
        wick: r.item_key("civilization:plant_fiber"),
    };
    r.register_crafting_recipe_serializer(TORCH, torch);
    r.register_crafting_recipe_serializer(LAMP, lamp);
}
struct Torch {
    key: ItemKey,
    wood: [ItemKey; 2],
    cord: ItemKey,
    coatings: [ItemKey; 3],
}
impl CraftingRecipeKind for Torch {
    type Value = u8;
    fn codec(&self) -> Option<CraftingRecipeCodec<u8>> {
        Some(CraftingRecipeCodec::wire())
    }
    fn decode(&self, _: &str) -> Result<u8, String> {
        Ok(1)
    }
    fn write(&self, _: &u8) -> Result<String, String> {
        Ok("{}".into())
    }
    fn matches(&self, value: &u8, grid: CraftingGrid) -> bool {
        self.assemble(value, grid).is_some()
    }
    fn assemble(&self, _: &u8, grid: CraftingGrid) -> Option<ItemStack> {
        let cells = grid.cells.iter().flatten();
        if cells.clone().count() == 2 {
            let mut torch = cells.clone().find(|s| s.item() == self.key)?.clone();
            cells.clone().find(|s| self.coatings.contains(&s.item()))?;
            let mut fuel = Fuel::read(TORCH, data(&torch));
            if !fuel.coat() {
                return None;
            }
            fuel.write(&mut torch)?;
            return Some(torch);
        }
        let mut wood = 0;
        let mut cord = 0;
        let mut full = 0;
        for s in cells {
            if s.item() == self.cord {
                cord += 1;
            } else if self.wood.contains(&s.item()) {
                wood += 1;
                if s.item() == self.wood[0] && s.count() == crate::hearth::bundling::STACK {
                    full += 1;
                }
            } else {
                return None;
            }
        }
        // Three intact stacks and a cord already pack a firewood bundle.
        (wood == 3 && cord == 1 && full != 3).then(|| ItemStack::of(self.key))
    }
}
struct Lamp {
    key: ItemKey,
    stone: [ItemKey; 2],
    hammer: [ItemKey; 2],
    fat: ItemKey,
    wick: ItemKey,
}
impl CraftingRecipeKind for Lamp {
    type Value = u8;
    fn codec(&self) -> Option<CraftingRecipeCodec<u8>> {
        Some(CraftingRecipeCodec::wire())
    }
    fn decode(&self, _: &str) -> Result<u8, String> {
        Ok(1)
    }
    fn write(&self, _: &u8) -> Result<String, String> {
        Ok("{}".into())
    }
    fn matches(&self, _: &u8, grid: CraftingGrid) -> bool {
        let keys = grid.cells.iter().flatten().map(ItemStack::item);
        keys.clone().count() == 4
            && keys.clone().any(|k| self.hammer.contains(&k))
            && keys.clone().any(|k| self.stone.contains(&k))
            && keys.clone().any(|k| k == self.fat)
            && keys.clone().any(|k| k == self.wick)
    }
    fn assemble(&self, value: &u8, grid: CraftingGrid) -> Option<ItemStack> {
        self.matches(value, grid).then(|| ItemStack::of(self.key))
    }
    fn remaining_items(&self, _: &u8, grid: CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        Some(
            grid.cells
                .iter()
                .map(|cell| {
                    let s = cell.as_ref()?;
                    if self.hammer.contains(&s.item()) {
                        s.clone().split(1).taken
                    } else {
                        None
                    }
                })
                .collect(),
        )
    }
}
