// Before the player's movement: `PlayerEntityMixin.interceptFallFlyingStart` (a refused start
// wears no glider this tick) and `LivingEntityMixin.travelFallFlying`'s thrust.
fn barrel_roll_flight_input(game: &mut Game<'_>, keys: horizon_client::sprint::Keys) {
    let (jump, yaw, pitch) = (keys.jump, game.yaw, game.pitch);
    let Some(p) = game.player.as_mut() else { return };
    let mut state = mod_do_a_barrel_roll::state();
    state.input_jump = jump;
    if jump && !state.was_jumping {
        let held = p.ground.on_ground || p.fluids.was_touching_water || p.status.levitation.is_some();
        if state.jump_pressed(held) && !p.fall_flying && p.glider {
            p.glider = false;
            state.glider_off = true;
        }
    }
    if p.fall_flying {
        let look = horizon_world::view_direction::view_vector(pitch, yaw);
        let look = [look.x, look.y, look.z];
        let v = [p.velocity.x, p.velocity.y, p.velocity.z];
        let at = [p.position.x, p.position.y, p.position.z];
        if let Some(push) = state.thrust_push(v, look, at) {
            // Horizon's own glide step runs after this, so it is handed the velocity that
            // comes out of it `push` faster.
            let gravity = if p.status.slow_falling && v[1] <= 0.0 { 0.01 } else { 0.08 };
            let u = mod_do_a_barrel_roll::flight::before_glide(v, push, look, pitch, gravity);
            p.velocity = horizon_core::geometry::Vec3::new(u[0], u[1], u[2]);
        }
    }
}
