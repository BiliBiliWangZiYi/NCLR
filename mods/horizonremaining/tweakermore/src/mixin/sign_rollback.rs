// `ClientSignTextRollbacker.rollback`, where the screen is removed.
fn tm_sign_rollback(game: &mut Game<'_>) {
    if mod_tweakermore::stash::take::<bool>("sign_rollback").is_none() {
        return;
    }
    let Some(edit) = game.sign_edit.as_mut() else { return };
    let Some(BlockEntity::Sign(sign)) = game.world.block_entities.get_mut(&edit.pos) else { return };
    if let Some((front, back, lines)) = mod_tweakermore::stash::take("sign_before") {
        sign.front = front;
        sign.back = back;
        edit.lines = lines;
    }
}
