// SPDX-License-Identifier: GPL-3.0-only
fn map_view(game: &crate::game::Game<'_>) -> core::ops::ControlFlow<Vec<ScreenQuad>> {
    use core::ops::ControlFlow::{Break, Continue};
    if let Some(_) = crate::game::reworked_maps::map_orbit_camera(game) {
        Break(Vec::new())
    } else {
        Continue(())
    }
}
