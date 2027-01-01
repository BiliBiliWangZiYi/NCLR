//! What the wooden and emerald pipes pull out of an inventory (`PipeItemsWood.checkExtractGeneric`,
//! `PipeItemsEmerald.checkExtractGeneric`): 1 MJ an item, from the first slot that has one.

use super::mj::Power;
use crate::inventory::ItemStack;

/// The emerald pipe's filter slots.
pub const FILTERS: usize = 9;

/// How many items to take out of which slot. `slots` are the ones the side in front of the pipe gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Take {
    pub slot: usize,
    pub count: u32,
}

/// One pull of a wooden pipe.
pub fn wood<'a>(
    slots: impl IntoIterator<Item = (usize, &'a ItemStack)>,
    power: &mut Power,
) -> Option<Take> {
    let (slot, stack) = slots.into_iter().find(|(_, stack)| stack.count > 0)?;
    pay(slot, stack, power)
}

/// One pull of an emerald pipe: only the item of the filter whose turn it is; then it is the next one's.
pub fn emerald<'a>(
    slots: impl IntoIterator<Item = (usize, &'a ItemStack)>,
    filters: &[Option<ItemStack>],
    turn: &mut usize,
    power: &mut Power,
) -> Option<Take> {
    if at(filters, *turn).is_none() {
        pass(filters, turn);
    }
    let wanted = &at(filters, *turn)?.item_id;
    let (slot, stack) = slots
        .into_iter()
        .find(|(_, stack)| stack.count > 0 && stack.item_id == *wanted)?;
    pass(filters, turn);
    pay(slot, stack, power)
}

fn pay(slot: usize, stack: &ItemStack, power: &mut Power) -> Option<Take> {
    let count = power.spend(1.0, stack.count as f32) as u32;
    (count > 0).then_some(Take { slot, count })
}

fn at(filters: &[Option<ItemStack>], turn: usize) -> Option<&ItemStack> {
    filters.get(turn % filters.len().max(1))?.as_ref()
}

/// `incrementFilter`: on to the next filter that is set.
fn pass(filters: &[Option<ItemStack>], turn: &mut usize) {
    let len = filters.len().max(1);
    let next = (1..=len).find(|step| at(filters, *turn + step).is_some());
    *turn = (*turn + next.unwrap_or(1)) % len;
}
