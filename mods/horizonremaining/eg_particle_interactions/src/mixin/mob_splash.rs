// `FluidBubbles_EntityMixin` for mobs: their splash particles wait for the game side. A splash's
// particles are the ones at a whole height (`floor(y) + 1`); a shaking wolf's are not.
fn mob_splash(game: &Game<'_>, events: &mut Vec<MobEvent>) {
    use mod_eg_particle_interactions::bridge::{self, Origin, Queued};
    if !game.options.execution_role.is_client() {
        return;
    }
    events.retain(|event| match event {
        MobEvent::ParticleAt { kind, at, velocity }
            if (*kind == "bubble" || *kind == "splash") && at[1] == at[1].floor() =>
        {
            let kind: &'static str = if *kind == "bubble" { "bubble" } else { "splash" };
            bridge::push(Queued { origin: Origin::Splash, options: Box::new(kind), position: *at, velocity: *velocity });
            false
        }
        _ => true,
    });
}
