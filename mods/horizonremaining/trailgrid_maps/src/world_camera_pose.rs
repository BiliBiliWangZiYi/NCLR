// SPDX-License-Identifier: GPL-3.0-only
fn map_view(game: &crate::game::Game<'_>) -> core::ops::ControlFlow<(glam::DVec3, f32, f32)> {
    use core::ops::ControlFlow::{Break, Continue};
    if let Some(camera) = crate::game::reworked_maps::map_orbit_camera(game) {
        Break((glam::DVec3::from_array(camera.position), camera.yaw, camera.pitch))
    } else {
        Continue(())
    }
}
