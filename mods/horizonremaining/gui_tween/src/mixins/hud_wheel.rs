// SPDX-License-Identifier: MIT
fn hud_wheel(game: &Game<'_>, wheel: i32) {
    crate::game::options::gui_tween_hud::wheel(game, wheel);
}
