fn modmenu_drop(game: &mut Game<'_>, path: &::std::path::Path) {
    if game.screen == crate::game::Screen::Options
        && game.ui.options.page() == horizon_client::options_ui::Page::Mods
    {
        ::modmenu::dropped(path);
    }
}