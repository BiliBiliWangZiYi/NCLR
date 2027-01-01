// `HudMixin` and `StarFoxUtil.renderPeppy`: the horizon line, the momentum widget and Peppy.
fn barrel_roll_hud(game: &Game<'_>, batch: &mut HudBatch) {
    use horizon_client::hud_layout::{Blend, GuiDraw};
    if game.ui.hide_gui {
        return;
    }
    let state = mod_do_a_barrel_roll::state();
    let (width, height) = (batch.width as i32, batch.height as i32);
    let mut draws = Vec::new();
    let sprite = |name: &'static str, x, y, w, h, blend| GuiDraw::Sprite {
        sprite: ::std::borrow::Cow::Borrowed(name),
        x,
        y,
        w,
        h,
        region: None,
        color: 0xFFFF_FFFF,
        blend,
    };
    if state.player.rolling {
        let mut pixels = Vec::new();
        if state.config.show_horizon {
            // Upstream passes the frame's length, in ticks, as the partial tick.
            let ticks = (state.frame * 20.0) as f32;
            let roll = state.player.at(ticks);
            mod_do_a_barrel_roll::flight::horizon_line(width, height, roll.into(), game.pitch.into(), &mut pixels);
        }
        if state.config.momentum_based_mouse && state.config.show_momentum_widget {
            mod_do_a_barrel_roll::flight::momentum_widget(width, height, state.stick, &mut pixels);
        }
        draws.extend(
            pixels.iter().map(|p| sprite("do_a_barrel_roll:pixel", p[0], p[1], 1, 1, Blend::Crosshair)),
        );
    }
    if state.barrel_timer > 0 {
        let texture = if state.barrel_timer % 2 == 0 {
            "do_a_barrel_roll:barrel_roll_1"
        } else {
            "do_a_barrel_roll:barrel_roll_2"
        };
        draws.push(sprite(texture, width / 2 - 75, height - 90, 160, 160, Blend::Textured));
    }
    drop(state);
    if !draws.is_empty() {
        horizon_client::hud_layout::paint(batch, &game.gui.atlas, &draws);
    }
}
