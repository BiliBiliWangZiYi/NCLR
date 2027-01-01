fn overlay_scope(value: bool) -> bool {
    // HudMixin.shouldRenderSpyglassOverlay
    mod_zoomify_port::hooks::spyglass_overlay(value)
}
