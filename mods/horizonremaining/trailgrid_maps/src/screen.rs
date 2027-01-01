// SPDX-License-Identifier: GPL-3.0-only
fn draw_worldmap(game: &crate::game::Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    if crate::game::reworked_maps::map_orbit_camera(game).is_some() {
        // The map owns this view. Keep atlas uploads and replace the gameplay HUD.
        batch.vertices.clear();
        batch.blends.clear();
        batch.pictures.clear();
        batch.inline_profiles.clear();
        batch.blur_at = 0;
    }
    crate::game::reworked_maps::screen(game, batch);
}
