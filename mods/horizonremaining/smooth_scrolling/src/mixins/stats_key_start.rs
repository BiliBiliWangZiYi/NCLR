// SPDX-License-Identifier: GPL-3.0-only
fn stats_key_start(game: &Game<'_>) {
    if !game.stats_ui.scroll.held() {
        let owner = std::ptr::from_ref(&game.stats_ui).addr();
        crate::game::smooth_universal::stats_key_start(owner, f64::from(game.stats_ui.scroll.amount));
    }
}
