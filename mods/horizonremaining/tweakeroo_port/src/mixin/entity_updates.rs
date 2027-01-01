// disableClientEntityUpdates: only players tick on the client, as in a frozen level.
fn tw_entity_updates(game: &mut Game<'_>, running: bool, operation: impl FnOnce(&mut Game<'_>, bool) -> ()) {
    use mod_tweakeroo_port::flags::disabled;
    use mod_tweakeroo_port::options::dis;
    operation(game, running && !disabled(dis::CLIENT_ENTITY_UPDATES))
}
