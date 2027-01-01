// signEditScreenEscDiscard.
fn tm_sign_escape(game: &mut Game<'_>, key: Option<KeyCode>) {
    if key == Some(KeyCode::Escape) && game.sign_edit.is_some() && mod_tweakermore::flags::on("signEditScreenEscDiscard") {
        mod_tweakermore::stash::put("sign_rollback", true);
    }
}
