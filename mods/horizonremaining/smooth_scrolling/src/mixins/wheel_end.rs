// SPDX-License-Identifier: GPL-3.0-only
fn wheel_end(original: (), game: &Game<'_>, wheel: i32) {
    let () = original;
    smooth_scrolling_core::horizon_hotbar::wheel_end(game.selected, wheel);
}
