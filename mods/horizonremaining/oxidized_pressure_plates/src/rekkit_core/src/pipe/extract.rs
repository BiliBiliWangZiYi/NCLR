use super::mj::Power;
use crate::inventory::ItemStack;

pub const FILTERS: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Take {
    pub slot: usize,
    pub count: u32,
}

pub fn wood<'a>(
    slots: impl IntoIterator<Item = (usize, &'a ItemStack)>,
    power: &mut Power,
) -> Option<Take> {
    let (slot, stack) = slots.into_iter().find(|(_, stack)| stack.count > 0)?;
    pay(slot, stack, power)
}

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

fn pass(filters: &[Option<ItemStack>], turn: &mut usize) {
    let len = filters.len().max(1);
    let next = (1..=len).find(|step| at(filters, *turn + step).is_some());
    *turn = (*turn + next.unwrap_or(1)) % len;
}
