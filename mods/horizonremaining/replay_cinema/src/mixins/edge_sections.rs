fn edge_sections(loading: bool, game: &Game<'_>) -> bool {
    // When the recorded player crosses into another chunk, the sections at the edge of the view
    // wait for neighbours the recording brings a tick later. An export holds the recording's
    // clock until nothing waits, so it would wait for them forever. Once nothing but those is
    // left, and stays so with no work under way, the frame is as whole as it can be.
    static WAITED: ::std::sync::atomic::AtomicU32 = ::std::sync::atomic::AtomicU32::new(0);
    static LEFT: ::std::sync::atomic::AtomicUsize = ::std::sync::atomic::AtomicUsize::new(0);
    use ::std::sync::atomic::Ordering::Relaxed;
    if game.export.is_none() || !game.replay.playing() {
        return loading;
    }
    let left = game.world.dirty_sections.len();
    let only_edges = loading
        && left != 0
        && game.title.is_none()
        && game.player.is_some()
        && !game.world.chunks.is_empty()
        && game.pack_reload.is_none()
        && !game
            .remote
            .as_ref()
            .is_some_and(|r| r.level_load.is_active())
        && !game.streaming.busy()
        && game.pending_uploads.is_empty()
        && game.world.dirty_light.is_empty()
        && !game.remote_backlog_delays_frame()
        && game
            .renderer
            .as_ref()
            .is_some_and(|r| !r.native_pack_loading() && r.deferred_sections_settled());
    if !only_edges || LEFT.swap(left, Relaxed) != left {
        WAITED.store(0, Relaxed);
        return loading;
    }
    WAITED.fetch_add(1, Relaxed) < 20
}
