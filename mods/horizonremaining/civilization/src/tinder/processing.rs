//! Cutting uses standard recipes so both the recipe book and viewers see the inputs.
use super::*;
use crate::rubble::HAMMERSTONES;

struct Cutter(u32);

#[mod_api::horizon_part]
impl ItemPart for Cutter {
    fn crafting_remainder(&self, _: &dyn Host, e: &mut CraftingRemainderEvent) {
        let damage = e.stack.damage().saturating_add(1);
        // Knapped flakes carry a quality-dependent max_damage override.
        let limit = match e
            .stack
            .components()
            .and_then(|c| c.as_nbt().get(&"minecraft:max_damage".into()))
        {
            Some(Tag::Int(n)) if *n > 0 => *n as u32,
            _ => self.0,
        };
        *e.remainder = (damage < limit).then(|| {
            let mut tool = e.stack.clone();
            tool.set_damage(damage);
            tool
        });
    }
}

// Keep wear recipe-specific so griddles still consume their basalt.
struct Crush {
    input: ItemKey,
    output: ItemKey,
    stones: [ItemKey; HAMMERSTONES.len()],
}

pub(crate) const CRUSHING: [(&str, &str); 2] = [
    ("civilization:hazelnut", "civilization:hazelnut_kernel"),
    (FLESH, AMADOU),
];

pub(super) fn register(r: &mut dyn Registrar) {
    for id in crate::tools::FLAKE_IDS
        .iter()
        .chain(crate::tools::KNIFE_IDS)
    {
        let key = r.item_key(id);
        r.item_part(key, Cutter(crate::tools::tool_durability(id)));
    }
    let stones = HAMMERSTONES.map(|id| r.item_key(id));
    for (input, output) in CRUSHING {
        let recipe = Crush {
            input: r.item_key(input),
            output: r.item_key(output),
            stones,
        };
        r.register_crafting_recipe_serializer(output, recipe);
    }
}

impl Crush {
    fn hammer(&self, grid: &CraftingGrid) -> Option<usize> {
        let mut cells = grid
            .cells
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.as_ref()?.item())));
        let (i, a) = cells.next()?;
        let (j, b) = cells.next()?;
        if cells.next().is_some() {
            None
        } else if a == self.input && self.stones.contains(&b) {
            Some(j)
        } else if b == self.input && self.stones.contains(&a) {
            Some(i)
        } else {
            None
        }
    }
}

impl CraftingRecipeKind for Crush {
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
        self.hammer(&grid).is_some()
    }
    fn assemble(&self, _: &u8, grid: CraftingGrid) -> Option<ItemStack> {
        self.hammer(&grid)?;
        Some(ItemStack::of(self.output))
    }
    fn remaining_items(&self, _: &u8, grid: CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        let i = self.hammer(&grid)?;
        let mut rem = vec![None; grid.cells.len()];
        let mut tool = grid.cells[i].clone()?;
        let damage = tool.damage().saturating_add(1);
        if damage < 16 {
            tool.set_count(1).ok()?;
            let Tag::Compound(patch) = Tag::compound([
                ("minecraft:max_stack_size", Tag::Int(1)),
                ("minecraft:max_damage", Tag::Int(16)),
            ]) else {
                unreachable!()
            };
            tool.apply_components(&patch).ok()?;
            tool.set_damage(damage);
            rem[i] = Some(tool);
        }
        Some(rem)
    }
}
