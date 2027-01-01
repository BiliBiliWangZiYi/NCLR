//! The auto workbench (`TileAutoWorkbench`): a 3x3 recipe grid that keeps no materials. Its
//! grid's items are the template; the ingredients come from the neighbouring inventories.

use rekkit_core::inventory::ItemStack;

/// Nine grid slots (`TileAutoWorkbench.stackList = new ItemStack[9]`), laid out 3 wide.
pub const GRID: usize = 9;
pub const WIDTH: usize = 3;

/// Where the item for one grid slot comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// One item split off the grid's own slot (`extractItem`: `this.a(i, 1)`).
    Grid,
    /// A slot of a neighbouring inventory. `inventory` indexes the neighbours given to `plan`,
    /// which the glue lists in the Java's probe order: WEST, EAST, DOWN, UP, NORTH, SOUTH
    /// (`getNearbyItem`).
    Neighbour { inventory: usize, slot: usize },
}

/// One item for one grid slot. Every take moves exactly one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Take {
    pub grid_slot: usize,
    pub from: From,
}

/// Which item each filled grid slot takes, or None when a neighbour lacks one (then nothing
/// moves). `leave_one` is `!removeRecipe` (`itemsToLeave`): a grid slot holding more than that
/// gives one of its own; otherwise it is a template and takes its item from a neighbour.
/// `damageable` says whether a neighbour's item has durability (`ItemStack.isItemStackDamageable`).
/// Matching is by item id, plus damage for items without durability; ore dictionary is not used.
pub fn plan<D: Fn(&ItemStack) -> bool>(
    grid: &[Option<ItemStack>],
    neighbours: &[&[Option<ItemStack>]],
    leave_one: bool,
    damageable: D,
) -> Option<Vec<Take>> {
    // Counts left in each neighbour slot, taken down as the Java does while it plans.
    let mut left: Vec<Vec<u32>> = neighbours
        .iter()
        .map(|inventory| {
            inventory
                .iter()
                .map(|stack| stack.as_ref().map_or(0, |s| s.count))
                .collect()
        })
        .collect();
    let keep = u32::from(leave_one);
    let mut takes = Vec::new();
    for (grid_slot, stack) in grid.iter().enumerate() {
        let wanted = match stack {
            Some(wanted) => wanted,
            None => continue,
        };
        if wanted.count > keep {
            takes.push(Take {
                grid_slot,
                from: From::Grid,
            });
            continue;
        }
        let (inventory, slot) = find(wanted, neighbours, &left, &damageable)?;
        left[inventory][slot] -= 1;
        takes.push(Take {
            grid_slot,
            from: From::Neighbour { inventory, slot },
        });
    }
    Some(takes)
}

/// `getNearbyItemFromOrientation`: the first slot, in probe order, that has the item left.
fn find<D: Fn(&ItemStack) -> bool>(
    wanted: &ItemStack,
    neighbours: &[&[Option<ItemStack>]],
    left: &[Vec<u32>],
    damageable: &D,
) -> Option<(usize, usize)> {
    neighbours
        .iter()
        .enumerate()
        .find_map(|(inventory, slots)| {
            slots.iter().enumerate().find_map(|(slot, stack)| {
                let have = stack.as_ref()?;
                let same = have.item_id == wanted.item_id
                    && (damageable(have) || have.damage == wanted.damage);
                (same && left[inventory][slot] > 0).then_some((inventory, slot))
            })
        })
}

/// What a consumed item leaves behind (`getContainerItemStack`, e.g. a bucket). The glue puts it
/// back into the slot the item came from, replacing what is there. It is gone when the source is
/// damageable (`max_damage` is Some) and the container is at or past that max damage.
pub fn leftover(container: Option<ItemStack>, max_damage: Option<u32>) -> Option<ItemStack> {
    let container = container?;
    match max_damage {
        Some(max) if u32::from(container.damage) >= max => None,
        _ => Some(container),
    }
}

/// Whether a pull crafts, consuming the takes: only a real pull (`doRemove`) with a result. A
/// simulated pull only reports the result. The result may be pulled from any side.
pub fn crafts(do_remove: bool, result: Option<&ItemStack>) -> bool {
    do_remove && result.is_some()
}
