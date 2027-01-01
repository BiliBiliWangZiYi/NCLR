// `MixinPlayer_reachOverride`.
fn tw_entity_reach(value: f64, game: &Game<'_>) -> f64 {
    mod_tweakeroo_port::flags::reach(true, value, game.has_singleplayer_server())
}
