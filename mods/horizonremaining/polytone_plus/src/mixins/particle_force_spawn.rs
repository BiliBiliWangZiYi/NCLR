fn particle_force_spawn(
    engine: &mut ParticleEngine,
    options: &ParticleOptions,
    p: [f64; 3],
    v: [f64; 3],
    override_limiter: bool,
) -> ::core::ops::ControlFlow<()> {
    if !override_limiter
        && let ::core::option::Option::Some(name) = options.mod_particle.as_deref()
    {
        let c = engine.camera;
        let dx = p[0] - c[0];
        let dy = p[1] - c[1];
        let dz = p[2] - c[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        if polytone_plus::should_bypass_particle_limiter(name, d2) {
            engine.add_with(options, p, v, true, true);
            return ::core::ops::ControlFlow::Break(());
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
