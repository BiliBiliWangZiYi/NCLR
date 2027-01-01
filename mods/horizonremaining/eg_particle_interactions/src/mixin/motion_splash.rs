// The player's own splash: how many of the next bubbles and splashes are its.
fn motion_splash(events: &[horizon_client::motion::MotionEvent]) {
    let particles = events
        .iter()
        .filter(|event| matches!(event, horizon_client::motion::MotionEvent::SplashParticle { .. }))
        .count();
    mod_eg_particle_interactions::bridge::expect_splashes(particles);
}
