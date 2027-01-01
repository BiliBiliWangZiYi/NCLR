mod plate;
mod shroud;

use mod_api::*;
use rekkit_hooks::logging;

#[derive(Default)]
pub struct OxidizedPressurePlates;

#[mod_api::horizon_mod]
impl mod_api::Hooks for OxidizedPressurePlates {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        logging::register();
        plate::register(r);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            plate::tick(host);
        }
        logging::write_down(host);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        logging::write_down(host);
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        plate::stopped();
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        plate::edit_creative_mode_tab_contents(host, event);
    }

    fn register_sprite_sources(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterSpriteSourcesEvent<'_>,
    ) {
        event.sources.push(shroud::SOURCE.into());
    }

    fn sprite_source_read(&self, _: &RegistrationContext, event: &mut SpriteSourceReadEvent<'_>) {
        event
            .output
            .extend(shroud::sprite(event.source, event.config, event.resources));
    }
}
