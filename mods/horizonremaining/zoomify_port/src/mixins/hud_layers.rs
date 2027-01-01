fn hud_layers(value: bool) -> bool {
    // secondary/HudMixin.preventHudRender
    value && !mod_zoomify_port::hooks::hud_hidden()
}
