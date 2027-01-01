// Chest Tracker for Horizon: `ScreenMixin`, the name given to a container as its screen's title.
fn chesttracker_menu_title(value: Option<horizon_client::text::Text>) -> Option<horizon_client::text::Text> {
    match mod_chesttracker::title_override() {
        // A single player container draws its block's name and has no title here.
        Some(name) => Some(horizon_client::text::Text::literal(name)),
        _ => value,
    }
}
