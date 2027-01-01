// `DebugScreenEntryListMixin`, for the F3 options: the default becomes a choice the player can change.
fn fpv_debug_options(game: &mut Game<'_>) {
    crate::game::perspective::fpvfreecam_flight::keep_debug_status(game);
}
