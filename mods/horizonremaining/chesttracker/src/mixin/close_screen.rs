// Chest Tracker for Horizon: `onClose` sets the parent screen again: the page in Options > Mods, or
// the player's own inventory. Horizon closes a mod's screen to the game, the title or a server's
// container.
fn chesttracker_close_screen(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let ours = game.screen == Screen::Mod && game.native_mod_screen.as_deref() == Some(mod_chesttracker::MOD);
    if !ours {
        return ::core::ops::ControlFlow::Continue(());
    }
    let to = match mod_chesttracker::parent() {
        mod_chesttracker::Over::Game => return ::core::ops::ControlFlow::Continue(()),
        mod_chesttracker::Over::Mods => Screen::Options,
        mod_chesttracker::Over::Inventory => Screen::Inventory,
        mod_chesttracker::Over::Creative => Screen::Creative,
    };
    game.set_screen(to);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
        if to == Screen::Options {
            // the page of settings rows under the screen
            let _ = game.ui.options.back(&mut game.settings);
        }
    }
    ::core::ops::ControlFlow::Break(())
}
