// `AttackBlockCallback` (MultiPlayerGameMode.startDestroyBlock): a held attack on a block that is
// not being dug starts it again every tick.
fn bedrock_miner_start_break(game: &mut Game<'_>, start: bool) -> ::core::ops::ControlFlow<bool> {
    if !mod_bedrock_miner::flow::enabled() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(hit) = game.pick() else { return ::core::ops::ControlFlow::Continue(()) };
    if !start && game.remote.as_ref().is_some_and(|r| r.destroy_delay > 0) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let digging = game.remote.as_ref().and_then(|r| r.destroying).map(|d| d.0);
    if !(start || (!game.creative && digging != Some(hit.pos))) {
        return ::core::ops::ControlFlow::Continue(());
    }
    if game.res.facts().is_air(game.world.block(hit.pos[0], hit.pos[1], hit.pos[2])) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let pos = hit.pos;
    if crate::game::remote::bedrock_miner_native::during(game, || mod_bedrock_miner::flow::try_enqueue(pos)) {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
