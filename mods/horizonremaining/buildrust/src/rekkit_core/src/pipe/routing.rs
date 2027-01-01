//! Where an item may leave a pipe (`PipeTransportItems#getPossibleMovements`, `PipeItemsDiamond#filterPossibleMovements`).

use super::connect::{Material, Pipe};
use super::filter::route;
use super::items::Travelling;
use crate::inventory::ItemStack;
use crate::side::Direction;

/// The sides an item that enters a pipe may leave by, in `Direction::ALL` order. It never goes out
/// a side on its blacklist. `joined` is the sides the pipe joins with its output open and `accepts` is
/// `canReceivePipeObjects`. At a dead end an iron pipe sends the item back
/// through its entry face (`allowBouncing`); any other pipe drops it.
pub fn choices(
    pipe: Pipe,
    item: &Travelling,
    joined: u8,
    accepts: impl Fn(Direction) -> bool,
    filters: &[Option<ItemStack>],
) -> Vec<Direction> {
    let mut out: Vec<Direction> = Direction::ALL
        .into_iter()
        .filter(|side| {
            !item.blacklist.contains(side) && (joined & side.bit()) != 0 && accepts(*side)
        })
        .collect();
    if out.is_empty() && pipe.material == Material::Iron && accepts(item.from) {
        out.push(item.from);
    }
    if pipe.material == Material::Diamond {
        out = route(filters, &item.stack, out);
    }
    out
}
