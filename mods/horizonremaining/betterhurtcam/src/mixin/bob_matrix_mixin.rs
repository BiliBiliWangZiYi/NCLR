// MixinGameRenderer's `@ModifyArg` on the death twist (`rotateDegrees(ZP, 40 - 8000 / (duration + 200))`),
// the first of bobHurt's four rotations: the pose is that twist times the rest, so the missing
// `(multiplier - 1) * twist` goes in front. A rewrite of the return is refused for this function, so
// the head runs it once more (the second entry passes through) and returns the scaled pose.
fn bhc_bob_matrix(game: &Game<'_>, partial: f32) -> ::core::ops::ControlFlow<glam::Mat4> {
    if mod_betterhurtcam::inside_bob_matrix() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(t) = game.death_time() else { return ::core::ops::ControlFlow::Continue(()) };
    let Some(multiplier) = mod_betterhurtcam::death_multiplier() else { return ::core::ops::ControlFlow::Continue(()) };
    mod_betterhurtcam::set_inside_bob_matrix(true);
    let value = game.bob_matrix(partial);
    mod_betterhurtcam::set_inside_bob_matrix(false);
    let duration = (t as f32 + partial).min(20.0);
    let twist = 40.0 - 8000.0 / (duration + 200.0);
    let scaled = (multiplier * f64::from(twist)) as f32;
    ::core::ops::ControlFlow::Break(::glam::Mat4::from_rotation_z((scaled - twist).to_radians()) * value)
}
