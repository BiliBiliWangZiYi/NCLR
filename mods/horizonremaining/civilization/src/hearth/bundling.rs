//! Pack in the inventory grid and unpack in either crafting grid.
use super::{BUNDLE, WOOD};
use mod_api::*;
use std::{collections::BTreeMap, sync::Mutex};

#[derive(Clone, Copy)]
struct Recipe {
    wood: ItemKey,
    cord: ItemKey,
    bundle: ItemKey,
}

pub fn register(r: &mut dyn Registrar) {
    let recipe = Recipe {
        wood: r.item_key(WOOD),
        cord: r.item_key(crate::tools::FIBER_CORD_ID),
        bundle: r.item_key(BUNDLE),
    };
    r.item_part(recipe.bundle, Unpack(recipe.cord));
    r.register_crafting_recipe_serializer(BUNDLE, recipe);
}

pub(crate) const STACK: u32 = 8;
pub(crate) const MAX: u8 = super::PILES.len() as u8;
pub(crate) const GROUPS: &str = "civilization:firewood_groups";
const DATA: &str = "minecraft:custom_data";

fn read_groups(data: Option<&Compound>) -> u8 {
    match data.and_then(|d| d.get(&GROUPS.into())) {
        Some(Tag::Int(n)) if (1..=i32::from(MAX)).contains(n) => *n as u8,
        _ => 1,
    }
}

fn custom_data(s: &ItemStack) -> Option<&Compound> {
    match s.components()?.as_nbt().get(&DATA.into())? {
        Tag::Compound(data) => Some(data),
        _ => None,
    }
}

pub(crate) fn groups(s: &ItemStack) -> u8 {
    read_groups(custom_data(s))
}

fn resize(mut next: ItemStack, n: u8) -> Option<ItemStack> {
    if !(1..=MAX).contains(&n) {
        return None;
    }
    let mut data = custom_data(&next).cloned().unwrap_or_default();
    data.insert(GROUPS.into(), Tag::Int(n.into()));
    let Tag::Compound(patch) = Tag::compound([(DATA, Tag::Compound(data))]) else {
        unreachable!()
    };
    next.apply_components(&patch).ok()?;
    Some(next)
}

pub(crate) fn bundle(key: ItemKey, n: u8) -> Option<ItemStack> {
    resize(ItemStack::of(key), n)
}

pub(crate) fn tooltip(e: &mut ItemTooltipEvent) {
    if super::KEYS
        .get()
        .is_some_and(|k| e.stack.item() == k.bundle)
    {
        let n = groups(e.stack);
        let args = vec![
            Text::literal(n.to_string()),
            Text::literal((u32::from(n) * STACK).to_string()),
        ];
        e.lines.push((
            Text::translate("tooltip.civilization.firewood_groups", args),
            u32::MAX,
        ));
    }
}

// One cord or existing bundle, plus one to three whole stacks in the 2x2 grid.
fn packed_size(base: u8, added: u8) -> Option<u8> {
    let total = base.checked_add(added)?;
    (added > 0 && total <= MAX).then_some(total)
}

fn pack<'a>(
    cells: impl Iterator<Item = &'a ItemStack>,
    wood: ItemKey,
    cord: ItemKey,
    bundle: ItemKey,
) -> Option<ItemStack> {
    let mut base = None;
    let mut added = 0;
    for s in cells {
        if s.item() == wood && s.count() == STACK {
            added += 1;
        } else if base.is_none() && s.item() == cord {
            base = Some((ItemStack::of(bundle), 0));
        } else if base.is_none() && s.item() == bundle && s.count() == 1 {
            base = Some((s.clone(), groups(s)));
        } else {
            return None;
        }
    }
    let (stack, n) = base?;
    resize(stack, packed_size(n, added)?)
}

#[derive(Clone, Copy)]
// The ordinary shapeless recipe yields one stack. Leave the smaller bundle
// (or its cord) in the grid, including when the player shift-clicks.
struct Unpack(ItemKey);

#[mod_api::horizon_part]
impl ItemPart for Unpack {
    fn crafting_remainder(&self, _: &dyn Host, e: &mut CraftingRemainderEvent) {
        *e.remainder = match groups(e.stack) {
            1 => Some(ItemStack::of(self.0)),
            n => resize(e.stack.clone(), n - 1),
        };
    }
}

impl CraftingRecipeKind for Recipe {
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
        if grid.width != 2 || grid.height != 2 {
            return None;
        }
        pack(
            grid.cells.iter().flatten(),
            self.wood,
            self.cord,
            self.bundle,
        )
    }
    fn remaining_items(&self, _: &u8, grid: CraftingGrid) -> Option<Vec<Option<ItemStack>>> {
        // Packing consumes the previous bundle, never unpack it as a side effect.
        Some(vec![None; grid.cells.len()])
    }
}

// A cancelled container click resends the pre-click menu. Run the actual
// transfer outside that player turn, when crafting_changed is available.

#[derive(Clone, Copy)]
enum Target {
    Cursor,
    Inventory,
}

static PENDING: Mutex<BTreeMap<u128, Target>> = Mutex::new(BTreeMap::new());

pub fn reset() {
    PENDING.lock().unwrap().clear();
}

pub fn take(h: &mut dyn ServerHost, e: &ContainerClickEvent) -> Flow {
    if e.window != 0 || e.slot != 0 || e.cancelled {
        return Flow::Continue;
    }
    let Some(keys) = super::KEYS.get() else {
        return Flow::Continue;
    };
    let live = h
        .player(e.player)
        .and_then(|p| p.container_menu(h))
        .and_then(|m| m.slot(h, 0))
        .flatten();
    let Some(result) = live.as_ref().or(e.clicked) else {
        return Flow::Continue;
    };
    if result.item() != keys.bundle {
        return Flow::Continue;
    }
    let target = match e.mode {
        0 if e.carried.is_none() => Target::Cursor,
        1 => Target::Inventory,
        _ => return Flow::Cancel,
    };
    PENDING.lock().unwrap().entry(e.player).or_insert(target);
    Flow::Cancel
}

pub fn flush(h: &mut dyn ServerHost) {
    let requests = std::mem::take(&mut *PENDING.lock().unwrap());
    for (uuid, target) in requests {
        let Some(p) = h.player(uuid) else { continue };
        if p.is_spectator(h) != Some(false) {
            continue;
        }
        let Some(menu) = p.container_menu(h) else {
            continue;
        };
        if menu.container_id(h) != Some(0) {
            continue;
        }
        let result = transfer(h, menu, target);
        p.crafting_changed(h);
        if let Err(message) = result {
            let _ = p.action_bar(h, crate::lang::tr(message));
        } else {
            crate::journal::master(h, p, BUNDLE);
        }
    }
}

fn transfer(h: &mut dyn ServerHost, menu: MenuRef, target: Target) -> Result<(), &'static str> {
    let keys = super::KEYS
        .get()
        .ok_or("action.civilization.bundle.unregistered")?;
    let mut inputs = Vec::new();
    for slot in 1..=4 {
        if let Some(s) = menu
            .slot(h, slot)
            .ok_or("action.civilization.bundle.grid")?
        {
            inputs.push((slot, s));
        }
    }
    let packed = pack(
        inputs.iter().map(|(_, s)| s),
        keys.wood,
        keys.cord,
        keys.bundle,
    )
    .ok_or("action.civilization.bundle.full_stacks")?;
    let dest = match target {
        Target::Cursor if menu.carried(h) == Some(None) => ItemPlace::PlayerCursor { menu },
        Target::Cursor => return Err("action.civilization.bundle.cursor"),
        Target::Inventory => ItemPlace::MenuSlot {
            menu,
            slot: (9..45)
                .rev()
                .find(|&slot| menu.slot(h, slot) == Some(None))
                .ok_or("action.civilization.bundle.inventory")?,
        },
    };
    h.transaction(|h, tx| {
        for (slot, s) in inputs {
            let amount = if s.item() == keys.wood { s.count() } else { 1 };
            let source = ItemPlace::MenuSlot { menu, slot };
            if source.extract(h, tx, &ItemResource::of(&s), amount) != amount {
                return Err("action.civilization.bundle.extract");
            }
        }
        let resource = ItemResource::of(&packed);
        if dest.insert(h, tx, &resource, 1) != 1 {
            return Err("action.civilization.bundle.insert");
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incremental_packing() {
        for n in 0..MAX {
            assert_eq!(packed_size(n, 1), Some(n + 1));
        }
        assert_eq!(packed_size(1, 3), Some(4));
        assert_eq!(packed_size(2, 3), None);
        assert_eq!(packed_size(4, 1), None);
        assert_eq!(packed_size(2, 0), None);
    }
    #[test]
    fn four_sizes() {
        assert_eq!(u32::from(MAX) * STACK, 32);
        assert_eq!(read_groups(None), 1);
        for n in 1..=MAX {
            let Tag::Compound(data) = Tag::compound([(GROUPS, Tag::Int(n.into()))]) else {
                unreachable!()
            };
            assert_eq!(read_groups(Some(&data)), n);
        }
    }
}
