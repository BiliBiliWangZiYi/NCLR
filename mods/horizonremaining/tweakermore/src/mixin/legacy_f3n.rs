// legacyF3NLogic: F3+N goes between creative and spectator with the command, whatever the mode
// before; the command decides on the permission.
fn tm_legacy_f3n(game: &mut Game<'_>, action: DebugAction) -> ::core::ops::ControlFlow<bool> {
    if action != DebugAction::Spectate || game.player.is_none() || !mod_tweakermore::flags::on("legacyF3NLogic") {
        return ::core::ops::ControlFlow::Continue(());
    }
    if game.remote.is_some() {
        game.send_command(if game.creative { "gamemode spectator" } else { "gamemode creative" });
    } else {
        game.change_game_mode(if game.creative { GameMode::Spectator } else { GameMode::Creative });
    }
    ::core::ops::ControlFlow::Break(true)
}
