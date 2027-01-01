fn restore_clouds(result: Result<bool>, game: &mut Game<'_>) -> Result<bool> {
    if let Some(original) = ::mod_betterclouds::bridge::take_saved_clouds() {
        game.settings.clouds = original;
    }
    let (pending_range, save_options) = ::mod_betterclouds::bridge::take_pending_cloud_range();
    if let Some(range) = pending_range {
        game.settings.cloud_range = range;
    }
    if save_options {
        game.settings.save(&Game::options_path());
    }
    if ::mod_betterclouds::bridge::take_close_screen_request() {
        game.close_mod_screen();
    }
    if ::mod_betterclouds::bridge::take_close_title_overlay_request() {
        if game.title.is_some() && game.screen == Screen::Options {
            game.open_options_at(true, horizon_client::options_ui::Page::Mods);
        }
    }
    ::mod_betterclouds::bridge::mark_inactive();
    result
}
