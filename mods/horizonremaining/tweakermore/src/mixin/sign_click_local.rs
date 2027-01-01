// `SignBlockMixin.signEditingRequireHotkey_recordClick`, for the window's own world.
fn tm_sign_click_local(game: &mut Game<'_>, pos: [i32; 3]) {
    if game.lan_acting.is_some() {
        return;
    }
    mod_tweakermore::stash::put("sign_clicked", pos);
    let front = game.facing_sign_front((pos[0], pos[1], pos[2]));
    if mod_tweakermore::flags::on("signEditingRequireHotkey") && !mod_tweakermore::flags::held("signEditingRequireHotkey") && game.may_build() {
        mod_tweakermore::flags::REJECTED_SIGNS.record(pos, front);
    }
}
