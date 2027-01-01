// `MixinCreditsAndAttributionScreen`: its button goes on that page only.
fn credits_page(game: &Game<'_>) {
    mod_bactromod::set_credits_page(
        game.screen == Screen::Options && game.ui.options.page() == horizon_client::options_ui::Page::Credits,
    );
}
