// The build's `swap_chest_armor` clicks container slot 501, which its menus do not have (the chest
// is 561), so it never swaps. The same three clicks on the right slot.
fn tw_chest_swap(game: &mut Game<'_>, slot: u8) -> ::core::ops::ControlFlow<bool> {
    const CHEST: usize = 561;
    let s = usize::from(slot);
    let menu = game.remote_menu().1;
    if game.native_session().is_none()
        || s >= game.inventory.len()
        || game.carried.is_some()
        || game.spectator()
        || matches!(game.screen, Screen::Creative)
        || Game::menu_slot_index(&menu, s).is_none()
        || Game::menu_slot_index(&menu, CHEST).is_none()
    {
        return ::core::ops::ControlFlow::Break(false);
    }
    let before = game.armor[1].clone();
    let pickup = horizon_client::menu::Input::Pickup;
    let swapped = game.click_inventory_slot(s, 0, pickup)
        && game.click_inventory_slot(CHEST, 0, pickup)
        && (game.carried.is_none() || game.click_inventory_slot(s, 0, pickup));
    ::core::ops::ControlFlow::Break(swapped && game.armor[1] != before)
}
