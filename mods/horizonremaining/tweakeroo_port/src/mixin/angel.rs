// `InputHandler`: in creative, a use on nothing with a block in hand places it in the air.
fn tw_angel(world: &mut RemoteInputWorld<'_, '_>, held: bool) -> ::core::ops::ControlFlow<()> {
    let game = &mut *world.0;
    let far = mod_tweakeroo_port::placement::angel().filter(|_| {
        !held
            && game.instabuild()
            && game.forced_hit.is_none()
            && game.pick().is_none()
            && game.pick_entity_hit().is_none()
    });
    let Some((far, (origin, look))) = far.and_then(|far| game.aim().map(|aim| (far, aim))) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    // `level.clip` with outlines and source fluids; a miss takes the block at the ray's end.
    let hit = game.clip_ray_fluids(origin, look, far, true).unwrap_or_else(|| {
        let point = [0, 1, 2].map(|k| origin[k] + look[k] * far);
        let axis = (0..3).max_by(|a, b| look[*a].abs().total_cmp(&look[*b].abs())).unwrap_or(1);
        let mut face = [0; 3];
        face[axis] = if look[axis] > 0.0 { -1 } else { 1 };
        crate::game::Hit { pos: point.map(|v| v.floor() as i32), face, point, inside: false }
    });
    game.forced_hit = Some(hit);
    game.remote_use(mod_api::InteractionAttempt::Press);
    game.forced_hit = None;
    ::core::ops::ControlFlow::Break(())
}
