// SPDX-License-Identifier: GPL-3.0-only
fn hotbar_layer_start(original: (), game: &Game<'_>, layer: &str, draw: &HudBatch, canceled: &bool) {
    let () = original;
    if layer == "minecraft:hotbar" {
        smooth_scrolling_core::horizon_hotbar::layer_start(
            (!*canceled && !game.spectator()).then_some(draw.vertices.len()), game.selected,
        );
    }
}
