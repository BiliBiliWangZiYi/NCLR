// SPDX-License-Identifier: MIT
fn hud_end(original: (), game: &Game<'_>, layer: &str, draw: &mut HudBatch) {
    let () = original;
    crate::game::options::gui_tween_hud::end(game, layer, draw);
}
