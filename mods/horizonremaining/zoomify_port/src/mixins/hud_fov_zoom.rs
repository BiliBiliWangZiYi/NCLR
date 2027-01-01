fn hud_fov_zoom(partial: f32, result: f32) -> f32 {
    // CameraMixin.modifyHudFovWithZoom
    mod_zoomify_port::hooks::hud_fov(result, partial)
}
