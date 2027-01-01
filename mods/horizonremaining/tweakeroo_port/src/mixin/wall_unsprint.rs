// disableWallUnsprint: the wall met last tick counts as a light graze, so sprinting goes on.
fn tw_wall_unsprint(game: &mut Game<'_>) {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    if disabled(dis::WALL_UNSPRINT) {
        if let Some(player) = game.player.as_mut() {
            if player.collision.horizontal {
                player.collision.minor = true;
            }
        }
    }
}
