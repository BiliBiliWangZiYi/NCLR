// `MouseMixin.changeLookDirection`: a rolling player's mouse turns the roll's way.
fn barrel_roll_look(game: &mut Game<'_>, x: f64, y: f64) -> ::core::ops::ControlFlow<()> {
    let mut state = mod_do_a_barrel_roll::state();
    if !std::mem::take(&mut state.mouse_turn) || !state.player.rolling {
        state.stick = [0.0; 2];
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(p) = game.player.as_ref() else { return ::core::ops::ControlFlow::Continue(()) };
    let velocity = [p.velocity.x, p.velocity.y, p.velocity.z];
    let look = horizon_world::view_direction::view_vector(game.pitch, game.yaw);
    game.tutorial.mouse(x, y);
    let zoom = game.zoom_turn_scale();
    let turn = state.update_mouse([x * zoom, y * zoom], game.pitch, game.yaw, velocity, [look.x, look.y, look.z]);
    drop(state);
    if let Some((x, y)) = turn {
        game.turn_player(x, y);
        mod_do_a_barrel_roll::hand_wrap(game.yaw, &mut game.sway.y_bob, &mut game.sway.y_bob_o);
    }
    ::core::ops::ControlFlow::Break(())
}
