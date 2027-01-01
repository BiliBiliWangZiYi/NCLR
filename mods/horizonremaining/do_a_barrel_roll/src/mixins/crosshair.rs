// `HudMixin.moveCrosshair`: the momentum widget carries the crosshair with its stick.
fn barrel_roll_crosshair(batch: &HudBatch, draws: &mut Vec<horizon_client::hud_layout::GuiDraw>) {
    let (width, height) = (batch.width as i32, batch.height as i32);
    let state = mod_do_a_barrel_roll::state();
    if !state.player.rolling || !state.config.momentum_based_mouse || !state.config.show_momentum_widget {
        return;
    }
    let offset = mod_do_a_barrel_roll::flight::momentum_widget(width, height, state.stick, &mut Vec::new());
    for (i, draw) in draws.iter_mut().enumerate() {
        if let horizon_client::hud_layout::GuiDraw::Sprite { sprite, region: None, x, y, .. } = draw {
            // Upstream moves the full attack indicator twice and the background once.
            let times = if i == 0 || !sprite.ends_with("_full") { 1 } else { 2 };
            *x += offset[0] * times;
            *y += offset[1] * times;
        }
    }
}
