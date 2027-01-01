// SPDX-License-Identifier: MIT
fn hud_begin(original: (), game: &Game<'_>, layer: &str, draw: &HudBatch, canceled: &bool) {
    let () = original;
    crate::game::options::gui_tween_hud::begin(game, layer, draw, *canceled);
}
