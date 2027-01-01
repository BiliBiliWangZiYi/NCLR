// `FabricConfigAccessHook`: the Config button of the mod's entry in Options > Mods opens its settings.
fn open_config_screen(game: &mut Game<'_>, i: usize) -> ::core::ops::ControlFlow<()> {
    if game.settings.mods.installed.get(i).is_none_or(|m| m.id != mod_simpleblood::ID) {
        return ::core::ops::ControlFlow::Continue(());
    }
    crate::game::client_ambient::simpleblood_blood::open_config(game);
    ::core::ops::ControlFlow::Break(())
}
