// `MixinKeyboardHandler`: every permission check of the debug keys passes. Without permission,
// the three actions that have one are done here as their branch does with it.
fn gamemode_keys(game: &mut Game<'_>, action: DebugAction, shift: bool) -> ::core::ops::ControlFlow<bool> {
    if game.gamemaster() || !mod_bactromod::gamemode_switcher_allowed() || game.player.is_none() {
        return ::core::ops::ControlFlow::Continue(());
    }
    match action {
        DebugAction::CopyRecreateCommand => {
            if !game.reduced_debug_info() {
                game.copy_recreate_command(true, !shift);
            }
        }
        DebugAction::Spectate => {
            if game.mode != GameMode::Spectator {
                game.change_game_mode(GameMode::Spectator);
            } else {
                let back = game.previous_mode.unwrap_or(GameMode::Creative);
                game.change_game_mode(back);
            }
        }
        DebugAction::SwitchGameMode if game.open_screen() == OpenScreen::None => game.open_gamemode_switcher(),
        _ => return ::core::ops::ControlFlow::Continue(()),
    }
    ::core::ops::ControlFlow::Break(true)
}
