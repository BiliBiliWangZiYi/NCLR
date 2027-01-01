fn skill_server_tick(game: &mut crate::game::Game<'_>, phase: crate::game::kst_types::ServerTickPhase) {
    crate::game::kotost_skilltree::server_tick_hook(game, phase);
}
