// `MixinLivingEntity.tickEffects`: none of your own effect particles in first person.
fn tw_own_swirls(game: &mut Game<'_>) {
    if mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::FIRST_PERSON_EFFECT_PARTICLES)
        && game.camera_type.is_first_person()
    {
        mod_tweakeroo_port::stash::put("effects", std::mem::take(&mut game.potions.effects.list));
    }
}
