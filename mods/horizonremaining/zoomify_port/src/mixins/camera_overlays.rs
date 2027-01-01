fn camera_overlays() -> std::ops::ControlFlow<Option<f32>> {
    // secondary/HudMixin.preventHudRender: the camera overlays are part of the HUD.
    if mod_zoomify_port::hooks::hud_hidden() { std::ops::ControlFlow::Break(None) } else { std::ops::ControlFlow::Continue(()) }
}
