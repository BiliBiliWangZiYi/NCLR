// `LivingEntityMixin.handleFallFlyingCollisions`: the server's kinetic damage setting.
fn barrel_roll_kinetic(hurting: &Hurting<'_>, container: &mut DamageContainer) -> ::core::ops::ControlFlow<bool> {
    let Hurting::Player(_, source) = hurting else { return ::core::ops::ControlFlow::Continue(()) };
    if source.damage_type != "minecraft:fly_into_wall" {
        return ::core::ops::ControlFlow::Continue(());
    }
    let damage = mod_do_a_barrel_roll::state().kinetic_damage(container.new_damage());
    if damage <= 0.0 {
        return ::core::ops::ControlFlow::Break(true);
    }
    container.set_new_damage(damage);
    ::core::ops::ControlFlow::Continue(())
}
