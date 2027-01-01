// Chest Tracker for Horizon: `ScreenMixin` for the screens of chests, barrels and ender chests.
fn chesttracker_chest_title(value: Text) -> Text {
    mod_chesttracker::title_override().map_or(value, Text::literal)
}
