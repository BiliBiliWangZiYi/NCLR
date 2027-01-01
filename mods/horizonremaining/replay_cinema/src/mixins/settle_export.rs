fn settle_export(game: &mut Game<'_>) {
    // A recording started in the middle of a session has no LEVEL_CHUNKS_LOAD_START in its
    // opening snapshot, so an export that restarts it waits for one to the end of the replay.
    // The chunk under the player says the same: the level is here.
    let Some(at) = game.player.as_ref().map(|player| player.position) else {
        return;
    };
    let column = ((at.x.floor() as i32) >> 4, (at.z.floor() as i32) >> 4);
    if game.world.chunks.contains_key(&column)
        && let Some(remote) = game.remote.as_mut()
    {
        remote.level_load.loading_packets_received();
    }
}
