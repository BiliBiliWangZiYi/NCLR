// `MouseMixin.maintainMouseMomentum`: every frame, the roll's modifiers run with no movement.
fn barrel_roll_maintain(game: &mut Game<'_>) {
    let mut state = mod_do_a_barrel_roll::state();
    state.new_frame();
    state.mouse_turn = false;
    let held = |key| game.is_down(mod_do_a_barrel_roll::MOD_ID, key);
    state.keys = mod_do_a_barrel_roll::flight::Keys {
        pitch_up: held("pitch_up"),
        pitch_down: held("pitch_down"),
        yaw_left: held("yaw_left"),
        yaw_right: held("yaw_right"),
        roll_left: held("roll_left"),
        roll_right: held("roll_right"),
    };
    state.thrust = if held("thrust_forward") {
        1.0
    } else if held("thrust_backward") {
        -1.0
    } else {
        0.0
    };
    let Some(p) = game.player.as_ref() else { return };
    if game.pauses_game() {
        return;
    }
    let look = horizon_world::view_direction::view_vector(game.pitch, game.yaw);
    let velocity = [p.velocity.x, p.velocity.y, p.velocity.z];
    let turn = state.update_mouse([0.0; 2], game.pitch, game.yaw, velocity, [look.x, look.y, look.z]);
    drop(state);
    if let Some((x, y)) = turn {
        game.turn_player(x, y);
        mod_do_a_barrel_roll::hand_wrap(game.yaw, &mut game.sway.y_bob, &mut game.sway.y_bob_o);
    }
}
