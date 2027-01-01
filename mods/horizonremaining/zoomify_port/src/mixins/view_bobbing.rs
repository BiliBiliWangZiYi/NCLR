fn view_bobbing(value: f32) -> f32 {
    // CameraMixin.modifyBobbingIntensity
    mod_zoomify_port::hooks::bob(value)
}
