// SPDX-License-Identifier: GPL-3.0-only
fn text_wheel_post(game: &Game<'_>, post: &ScreenMousePost) {
    if let ScreenMousePost::Scroll(scroll) = post {
        crate::game::smooth_edit_box::post_scroll(game, *scroll);
        crate::game::chat::smooth_text::horizontal_wheel(game, *scroll);
    }
}
