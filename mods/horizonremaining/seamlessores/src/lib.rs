//! Seamless Ores for Horizon: ores that match the stone they form in. The blocks are data; this code
//! gives the ores of a new chunk the look of their stone.
mod pairs;
mod redstone;
mod restyle;
mod settings;
mod share;

use mod_api::{
    BlockAnimateTickEvent, BlockStepOnEvent, ClientHost, Hooks, Registrar, RegistrationContext, ServerAboutToStartEvent,
    ServerHost, ServerTickEvent, SettingChangedEvent,
};

#[derive(Default)]
struct SeamlessOres;

#[mod_api::horizon_mod]
impl Hooks for SeamlessOres {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register(registrar);
        redstone::register(registrar);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let restyle = restyle::Restyle::new(registrar);
            registrar.register_feature_type("restyle", Vec::new(), restyle);
            registrar.register_feature_type("share", share::Share::config(), share::Share);
        }
    }

    fn server_about_to_start(&self, host: &mut dyn ServerHost, _: &mut ServerAboutToStartEvent) {
        settings::read(&*host);
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        settings::read(&*host);
    }

    fn block_step_on(&self, event: &mut BlockStepOnEvent<'_>) {
        redstone::stepped_on(event);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {
        redstone::tick(host);
    }

    fn block_animate_tick(&self, host: &mut dyn ClientHost, event: &mut BlockAnimateTickEvent<'_>) {
        redstone::sparkle(host, event);
    }
}
