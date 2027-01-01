//! BuildRust's own hopper (`TileHopper`, Direwolf20 only): it empties downwards only.

use rekkit_core::inventory::ItemStack;

/// Four slots (`TileHopper._inventory = new SimpleInventory(4, "Hopper", 64)`).
pub const SLOTS: usize = 4;

/// Stack size of each slot (`SimpleInventory(4, "Hopper", 64)`).
pub const STACK_SIZE: u32 = 64;

/// It acts when the world time is a multiple of this (`TileHopper.g`: `getWorldTime() % 5 == 0`).
pub const PERIOD: u64 = 5;

/// The slot to move one item out of this tick, or None. The caller skips the render world, as
/// `TileHopper.g` does. `accepts` says whether the block below takes the one item it is given
/// (`Transactor.getTransactorFor(tile).add(one, UP, true)`; false when there is no block or no
/// transactor). The first slot in order that the block takes wins, as in the Java loop.
pub fn pick(
    slots: &[Option<ItemStack>],
    time: u64,
    accepts: impl Fn(&ItemStack) -> bool,
) -> Option<usize> {
    if !time.is_multiple_of(PERIOD) {
        return None;
    }
    slots.iter().enumerate().find_map(|(slot, stack)| {
        let stack = stack.as_ref()?;
        // The Java clones the stack down to one item before offering it (`stackInSlot.l().a(1)`).
        accepts(&ItemStack {
            count: 1,
            ..stack.clone()
        })
        .then_some(slot)
    })
}
