// What the engine's vanilla particles of the blocks' `animateTick` are for.
fn animate_mode(
    tables: &horizon_client::animate_tick::AnimateTables,
    engine: &mut horizon_client::particles::ParticleEngine,
    ctx: &horizon_client::animate_tick::AnimateContext<'_>,
    player: [i32; 3],
    picked: Option<&mut Vec<horizon_client::animate_tick::AnimatePick>>,
    operation: impl FnOnce(&horizon_client::animate_tick::AnimateTables, &mut horizon_client::particles::ParticleEngine, &horizon_client::animate_tick::AnimateContext<'_>, [i32; 3], Option<&mut Vec<horizon_client::animate_tick::AnimatePick>>) -> (),
) {
    use mod_eg_particle_interactions::bridge::{self, Mode};
    bridge::set_mode(Mode::BlockTick);
    operation(tables, engine, ctx, player, picked);
    bridge::set_mode(Mode::None);
}
