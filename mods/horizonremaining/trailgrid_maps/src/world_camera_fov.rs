// SPDX-License-Identifier: GPL-3.0-only
fn map_view(game: &crate::game::Game<'_>) -> core::ops::ControlFlow<f32> {
    use core::ops::ControlFlow::{Break, Continue};
    if let Some(camera) = crate::game::reworked_maps::map_orbit_camera(game) {
        Break(camera.fov)
    } else {
        Continue(())
    }
}
