// SPDX-License-Identifier: GPL-3.0-only
fn options_draw_end(original: (), game: &mut Game<'_>) {
    if let horizon_client::options_ui::Page::NativeMod(i) = game.ui.options.page()
        && game
            .settings
            .mods
            .installed
            .get(i)
            .is_some_and(|row| matches!(row.id.as_str(), "gui_tween" | "smooth_scrolling" | "betterclouds"))
    {
        return original;
    }
    crate::game::smooth_edit_box::end_options_frame(game);
    original
}
