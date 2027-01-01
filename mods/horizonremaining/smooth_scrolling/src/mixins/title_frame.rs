// SPDX-License-Identifier: GPL-3.0-only
fn title_frame(game: &mut Game<'_>, size: [u32; 2]) {
    crate::game::options::smooth_settings::ensure_loaded();
    crate::game::smooth_edit_box::end_screen_frame(game);
    if game.code_of_conduct.is_some() {
        crate::game::code_of_conduct::smooth_coc::frame(game);
    }
    if game.screen == Screen::Playing {
        crate::game::smooth_universal::title_wheel_end(game);
    }
    if game.screen == Screen::Playing && let Some(title) = &mut game.title {
        let batch = HudBatch::new(size, game.settings.gui_scale_inputs());
        use crate::game::options::smooth_lists;
        smooth_lists::end_title_wheel(title);
        smooth_lists::frame_title(title, (batch.width, batch.height));
        crate::game::smooth_universal::title_frame(title);
    }
}
