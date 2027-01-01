// For Horizon: see the manifest.
fn buildedit_ingame_use(game: &mut Game<'_>, attempt: mod_api::InteractionAttempt) -> ::core::ops::ControlFlow<()> {
    crate::game::remote::buildedit_ingame::start_use(game, attempt)
}
