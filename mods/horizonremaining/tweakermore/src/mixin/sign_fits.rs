// disableSignTextLengthLimit: any line fits.
fn tm_sign_fits(game: &Game<'_>) -> ::core::ops::ControlFlow<bool> {
    if game.sign_edit.is_some() && mod_tweakermore::flags::on("disableSignTextLengthLimit") {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
