// `projectileBreakingParticleVelocityFix`: thrown eggs and snowballs break like items.
fn burst(game: &mut Game<'_>, at: [f64; 3], p: &Projectile) -> ::core::ops::ControlFlow<()> {
    if !mod_eg_particle_interactions::config::with(|c| c.general.projectile_velocity_fix) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(stack) = p.thrown_stack() else { return ::core::ops::ControlFlow::Break(()) };
    crate::game::client_ambient::pi_events_eg_particle_interactions::burst(game, at, stack, p.kind == ProjectileKind::Egg);
    ::core::ops::ControlFlow::Break(())
}
