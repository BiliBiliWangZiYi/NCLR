// signEditingRequireHotkey and disableSignGuiOnPlacement: the sign is given back as it is, with no
// editor. Otherwise its text is remembered (`ClientSignTextRollbacker`).
fn tm_sign_open(game: &mut Game<'_>, pos: (i32, i32, i32), front: bool) -> ::core::ops::ControlFlow<()> {
    use mod_tweakermore::flags::{PLACED_SIGNS, REJECTED_SIGNS, on};
    if game.lan_acting.is_some() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(BlockEntity::Sign(sign)) = game.world.block_entities.get(&pos) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let at = [pos.0, pos.1, pos.2];
    let lines = if front { sign.front.lines.clone() } else { sign.back.lines.clone() };
    mod_tweakermore::stash::put("sign_before", (sign.front.clone(), sign.back.clone(), lines.clone()));
    let clicked = mod_tweakermore::stash::take::<[i32; 3]>("sign_clicked") == Some(at);
    let placed = if game.remote.is_some() { PLACED_SIGNS.consume(at, true) } else { !clicked };
    let rejected = REJECTED_SIGNS.consume(at, front) && on("signEditingRequireHotkey");
    if !rejected && !(front && placed && on("disableSignGuiOnPlacement")) {
        return ::core::ops::ControlFlow::Continue(());
    }
    if game.remote.is_some() {
        game.send(S::SignUpdate(play::SignUpdate { pos: at, lines, front }));
    } else {
        game.mark_block_entity_updated(pos);
    }
    game.world.block_entities.set_sign_editor(pos, None);
    ::core::ops::ControlFlow::Break(())
}
