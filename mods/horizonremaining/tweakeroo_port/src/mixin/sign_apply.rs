// `tweakSignCopy` (`applyPreviousTextToSign`): a new editor, and its sign, start with the kept text.
fn tw_sign_apply(value: (), game: &mut Game<'_>) {
    if let Some(lines) = mod_tweakeroo_port::flags::copied_sign()
        && let Some(edit) = game.sign_edit.as_mut()
    {
        edit.lines = lines.clone();
        let (pos, front) = (edit.pos, edit.front);
        if let Some(BlockEntity::Sign(sign)) = game.world.block_entities.get_mut(&pos) {
            let side = if front { &mut sign.front } else { &mut sign.back };
            side.lines = lines;
            side.filtered = Default::default();
        }
        game.sign_load();
    }
    value
}
