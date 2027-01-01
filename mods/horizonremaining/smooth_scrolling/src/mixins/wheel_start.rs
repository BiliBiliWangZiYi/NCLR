// SPDX-License-Identifier: GPL-3.0-only
fn wheel_start(game: &Game<'_>) {
    smooth_scrolling_core::horizon_hotbar::wheel_start(game.selected);
}
