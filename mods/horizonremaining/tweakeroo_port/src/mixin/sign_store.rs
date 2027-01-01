// `tweakSignCopy`: the text of the editor being closed is kept.
fn tw_sign_store(game: &Game<'_>) {
    if let Some(edit) = game.sign_edit.as_ref() {
        mod_tweakeroo_port::flags::copy_sign(&edit.lines);
    }
}
