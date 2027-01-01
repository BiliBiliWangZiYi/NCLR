// Chest Tracker for Horizon: `ScoreboardUtils` reads the sidebar as it is drawn.
fn chesttracker_sidebar(game: &Game<'_>) {
    crate::game::scoreboard::chesttracker_sidebar_rows::read(game);
}
