// `ParticleEngineMixin`, `EntityMixin`, `FluidBubbles_EntityMixin`, `ParticleLeavesBlockMixin`,
// `FurnaceBlock`, `FallingBlockMixin` and `BeehiveBlockMixin`: the engine is below the game crate, so
// what needs the game is held back for the next tick.
fn add_particle(
    engine: &mut ParticleEngine,
    options: &ParticleOptions,
    position: [f64; 3],
    velocity: [f64; 3],
) -> ::core::ops::ControlFlow<()> {
    // The integrated server's engine draws nothing.
    if std::thread::current().name() == Some("Server thread") {
        return ControlFlow::Continue(());
    }
    use ::core::ops::ControlFlow;
    use mod_eg_particle_interactions::bridge::{self, Mode, Origin};
    if engine.requested.is_some() || bridge::bypassed() {
        return ControlFlow::Continue(());
    }
    let crumb = options.ty == ParticleType::Block || options.ty == ParticleType::BlockCrumble;
    let state = bridge::crumb_state();
    let leaf = [
        ParticleType::TintedLeaves,
        ParticleType::CherryLeaves,
        ParticleType::PaleOakLeaves,
        ParticleType::RedPoplarLeaves,
        ParticleType::OrangePoplarLeaves,
        ParticleType::YellowPoplarLeaves,
    ];
    let origin = match bridge::mode() {
        // `Entity.spawnSprintParticle`: the one block crumb thrown up at 1.5.
        _ if options.ty == ParticleType::Block && velocity[1] == 1.5 => state.map(|state| Origin::Sprint { state }),
        _ if (options.ty == ParticleType::Bubble || options.ty == ParticleType::Splash) && bridge::take_splash() => {
            Some(Origin::Splash)
        }
        Mode::BlockTick => {
            // `ParticleUtils.spawnParticleBelow`: 0.05 below the block.
            let above = || [position[0], position[1] + 0.1, position[2]].map(|c| c.floor() as i32);
            if options.ty == ParticleType::Smoke || options.ty == ParticleType::Flame {
                // Which block it is of is looked up on the game side.
                (!mod_eg_particle_interactions::config::with(|c| c.blocks.vanilla_furnace_particles_enabled)).then_some(Origin::Furnace)
            } else if leaf.contains(&options.ty) {
                match mod_eg_particle_interactions::config::with(|c| c.blocks.leaves) {
                    "none" => return ControlFlow::Break(()),
                    "vanilla_only" => None,
                    _ => Some(Origin::Leaves { pos: above() }),
                }
            } else if options.ty == ParticleType::FallingDust {
                Some(Origin::FallingDust { pos: above() })
            } else if options.ty == ParticleType::DrippingHoney
                && mod_eg_particle_interactions::config::with(|c| c.items.honey_replace_vanilla)
            {
                // Only beehives and bee nests drip honey.
                Some(Origin::Honey)
            } else {
                None
            }
        }
        _ => None,
    };
    let origin = origin.or_else(|| state.filter(|_| crumb).map(|state| Origin::Generic { state }));
    // Item crumbs and dust pillars are made on the game side too, where their texture can be aligned.
    let origin = origin.or_else(|| {
        let crumb = options.ty == ParticleType::Item || options.ty == ParticleType::DustPillar;
        (crumb && mod_eg_particle_interactions::config::with(|c| c.general.pixel_consistent_terrain_particles))
            .then_some(Origin::Crumb)
    });
    let Some(origin) = origin else { return ControlFlow::Continue(()) };
    bridge::push(bridge::Queued { origin, options: Box::new(options.clone()), position, velocity });
    ControlFlow::Break(())
}
