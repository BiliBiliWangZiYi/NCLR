// `Entity.doWaterSplashEffect` of an item: the particle it is about to add is a splash's.
fn item_splash(game: &mut Game<'_>, splash: &horizon_client::entities::ItemSplash) {
    if matches!(splash, horizon_client::entities::ItemSplash::Particle { .. }) && game.options.execution_role.is_client() {
        mod_eg_particle_interactions::bridge::expect_splashes(1);
    }
}
