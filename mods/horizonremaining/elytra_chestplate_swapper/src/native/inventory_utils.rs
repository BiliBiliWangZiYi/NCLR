// InventoryUtils.sendSwapPackets and SwapKeyBinding.onPressBypass's screen test: a support module compiled
// inside the game's native client session module (horizon-mod.toml, [[native.module]] "inventory_utils"),
// where the game's own counterpart of `client.gameMode.handleContainerInput` (Game::click_inventory_slot)
// lives. The decision (SwapPlanner, ItemClassifier) is made in mod_elytra_chestplate_swapper.
use super::*;

/// The KeyboardMixin's key event is over: what it decided is done here.
pub fn key_handled(game: &mut Game<'_>) {
    // SwapKeyBinding.onPressBypass
    if let Some(slot) = mod_elytra_chestplate_swapper::take_bypass_swap() {
        // If the the inventory screen, trigger swap
        let inventory_screen =
            matches!(game.screen, Screen::Inventory) && game.remote_menu().1 == "inventory";
        // If in the creative screen, only trigger when in the inventory tab
        let creative_inventory =
            matches!(game.screen, Screen::Creative) && game.creative_screen.tab().inventory;
        if inventory_screen || creative_inventory {
            send_swap_packets(game, slot);
        }
    }
    // SwapKeyBinding.setDown(true).onPressed
    if let Some(slot) = mod_elytra_chestplate_swapper::take_swap() {
        send_swap_packets(game, slot);
    }
}

/// InventoryUtils.getArmorMenuSlot(EquipmentSlot.CHEST): InventoryMenu slot 6, which is the chest armor
/// slot (560 + 1) in Horizon's inventory screen slot ids.
const CHEST_MENU_SLOT: usize = 561;

/// InventoryUtils.getMenuSlot: the off hand (Inventory.SLOT_OFFHAND, 40) is InventoryMenu.SHIELD_SLOT
/// (Horizon's 564); the hotbar and the main inventory keep their indices in Horizon's slot ids.
fn get_menu_slot(slot: i32) -> usize {
    if slot == 40 {
        return 564;
    }
    slot as usize
}

fn send_swap_packets(game: &mut Game<'_>, slot: i32) {
    if game.native_session().is_none() {
        return;
    }
    let sent_slot = get_menu_slot(slot);
    let pickup = horizon_client::menu::Input::Pickup;

    // Take the item to swap to
    game.click_inventory_slot(sent_slot, 0, pickup);
    if game.carried.is_none() {
        return;
    }

    // Put it in the armor slot
    game.click_inventory_slot(CHEST_MENU_SLOT, 0, pickup);

    // Put back what was in the armor slot (can be air)
    game.click_inventory_slot(sent_slot, 0, pickup);
}
