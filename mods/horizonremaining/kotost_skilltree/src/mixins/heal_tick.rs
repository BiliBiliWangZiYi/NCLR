fn skill_heal_tick(game: &crate::game::Game<'_>, call: &mod_api::__private::ApplyEffectTickCall<'_>) {
    crate::game::kotost_skilltree::effect_tick(&game.effect_key_id(call.effect),call.entity);
}
