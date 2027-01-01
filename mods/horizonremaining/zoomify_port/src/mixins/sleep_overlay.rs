fn sleep_overlay(value: Vec<horizon_client::hud_layout::GuiDraw>) -> Vec<horizon_client::hud_layout::GuiDraw> {
    // secondary/HudMixin.preventHudRender
    if mod_zoomify_port::hooks::hud_hidden() { Vec::new() } else { value }
}
