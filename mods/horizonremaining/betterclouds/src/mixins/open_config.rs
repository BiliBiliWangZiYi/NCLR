fn open_config(game: &mut Game<'_>, index: usize) {
    let is_betterclouds = game
        .settings
        .mods
        .installed
        .get(index)
        .is_some_and(|m| m.id == "betterclouds");
    if !is_betterclouds {
        return;
    }
    ::mod_betterclouds::bridge::sync_cloud_range_from_game(game.settings.cloud_range);
    if game.title.is_none() {
        if game.renderer.is_some() && !game.mod_screen_blocked() {
            game.dragging = false;
            game.native_input.mappings.release_all();
            game.native_mod_screen = Some(::std::string::String::from("betterclouds"));
            game.set_screen(Screen::Mod);
            if game.screen != Screen::Mod {
                game.native_mod_screen = None;
            }
        }
    } else if game.screen == Screen::Options {
        game.dragging = false;
        game.ui.options.release();
        ::mod_betterclouds::bridge::open_title_overlay();
    }
}
