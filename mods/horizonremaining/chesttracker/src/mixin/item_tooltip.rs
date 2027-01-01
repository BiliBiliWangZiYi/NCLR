// Chest Tracker for Horizon: `ItemListWidget`'s tooltip, over everything the screen drew.
fn chesttracker_item_tooltip(value: (), game: &mut Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    crate::game::stations::chesttracker_tooltip_door::draw(game, batch);
    value
}
