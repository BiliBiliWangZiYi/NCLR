fn fov_zoom(value: f32, partial: f32) -> f32 {
    // CameraMixin.modifyFovWithZoom
    mod_zoomify_port::hooks::fov(value, partial)
}
