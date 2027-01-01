// Anvil wear with the Easy Anvils settings: a configurable break chance
// (0.05 by default, not vanilla's 0.12) and risk-free rename-only takes.
// HEAD cancels the game's own `anvil_used`; the same block transitions, break
// path, sounds and return value are done here, with only the roll and the
// rename check changed.
fn anvil_used_head(
    game: &mut Game<'_>,
    pos: [i32; 3],
    creative: bool,
) -> ::core::ops::ControlFlow<bool> {
    let (chance, risk_free) = crate::game::native_configs::ws_config::wear_settings(&*game);
    let rename_only = crate::game::native_configs::ws_config::take_rename_only();
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let name = game.res.facts().get(state).name.clone();
    let anvil = &*name == "minecraft:anvil"
        || &*name == "minecraft:chipped_anvil"
        || &*name == "minecraft:damaged_anvil";
    let skip = chance <= 0.0 || (risk_free && rename_only);
    if !creative && anvil && !skip && random_source::entity().next_float() < chance {
        if &*name == "minecraft:anvil" || &*name == "minecraft:chipped_anvil" {
            let next = if &*name == "minecraft:anvil" {
                "minecraft:chipped_anvil"
            } else {
                "minecraft:damaged_anvil"
            };
            let _ = game.set_state_named_with_flags(
                pos,
                next,
                &["facing"],
                horizon_world::level::flags::UPDATE_CLIENTS,
            );
            game.native_anvil_damaged(game.dim.id(), pos, &name, next);
        } else {
            let at = horizon_core::position::BlockPos::new(pos[0], pos[1], pos[2]);
            game.with_level(|b, level, ticks| b.remove_block(level, ticks, at, false));
            let _ = game.process_level_events();
            game.native_anvil_damaged(game.dim.id(), pos, &name, "minecraft:air");
            game.level_event_at(1029, pos, 0);
            return ::core::ops::ControlFlow::Break(true);
        }
    }
    game.level_event_at(1030, pos, 0);
    ::core::ops::ControlFlow::Break(false)
}
