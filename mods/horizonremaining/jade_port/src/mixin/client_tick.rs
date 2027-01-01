// `JadeClient`'s end of client tick: `WailaTickHandler.tickClient`.
fn client_tick(game: &mut Game<'_>) {
    client_tick_post::jade_tick::tick(game);
}
