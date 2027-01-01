// SPDX-License-Identifier: GPL-3.0-only
fn pack_frame(game: &mut Game<'_>) {
    if let horizon_client::options_ui::Page::NativeMod(i) = game.ui.options.page()
        && game
            .settings
            .mods
            .installed
            .get(i)
            .is_some_and(|row| matches!(row.id.as_str(), "gui_tween" | "smooth_scrolling" | "betterclouds"))
    {
        return;
    }
    let size = game.gui_size();
    crate::game::options::smooth_lists::classic_frame(&mut game.ui.options, size);
    crate::game::options::smooth_lists::frame_options(&mut game.ui.options);
    crate::game::smooth_universal::options_frame(game);
}
