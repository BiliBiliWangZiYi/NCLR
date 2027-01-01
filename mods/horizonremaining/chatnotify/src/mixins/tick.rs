// `ChatNotify.afterClientTick`, the display name, and what the chat queued.
fn tick(game: &mut Game<'_>) {
    crate::game::chat::chatnotify_game::tick(game);
}
