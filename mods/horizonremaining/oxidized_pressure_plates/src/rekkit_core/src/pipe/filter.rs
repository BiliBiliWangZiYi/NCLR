use crate::inventory::ItemStack;
use crate::side::Direction;

pub const SLOTS_A_SIDE: usize = 9;
pub const SLOTS: usize = 54;

pub fn route(
    filters: &[Option<ItemStack>],
    stack: &ItemStack,
    sides: Vec<Direction>,
) -> Vec<Direction> {
    let slots = |side: Direction| {
        let set = filters.iter().skip(side as usize * SLOTS_A_SIDE);
        set.take(SLOTS_A_SIDE).flatten()
    };
    let named: Vec<Direction> = sides
        .iter()
        .flat_map(|&side| {
            slots(side)
                .filter(|filter| filter.item_id == stack.item_id)
                .map(move |_| side)
        })
        .collect();
    if named.is_empty() {
        sides
            .into_iter()
            .filter(|&side| slots(side).next().is_none())
            .collect()
    } else {
        named
    }
}
