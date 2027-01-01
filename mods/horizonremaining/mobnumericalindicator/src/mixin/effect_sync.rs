// `LivingEntityEffectSyncMixin`
fn effect_sync(game: &mut Game<'_>) {
    crate::game::client_ambient::mob_numerical_indicator_game::sync_effects(game);
}
