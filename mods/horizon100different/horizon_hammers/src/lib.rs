mod config;
mod items;
mod logic;
mod mining;
mod repair;
mod preview;

use std::sync::Arc;

use mod_api::{self, ClientHost, SubmitCustomGeometryEvent, BreakBlockEvent, Flow, Hooks, LeftClickBlockEvent, PlayerDestroyedBlockEvent,
    Registrar, RegistrationContext, ServerHost, ServerStartedEvent, ServerStoppedEvent, ServerTickEvent};

#[derive(Default)]
struct Hammers {
    mining: mining::Mining,
    config: Arc<config::Config>,
}

#[mod_api::horizon_mod]
impl Hooks for Hammers {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        items::register(registrar, &self.config);
        repair::register(registrar);
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        self.mining.left_click_block(host, event)
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        self.mining.break_block(host, event, self.config.allow_breaking())
    }

    fn player_destroyed_block(&self, host: &mut dyn ServerHost, event: &mut PlayerDestroyedBlockEvent) {
        self.mining.player_destroyed_block(host, event);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        self.mining.server_tick(host, event, self.config.allow_breaking());
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        preview::draw(host, event);
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        self.config.load(&host.instance_dir());
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        self.mining.clear();
    }
}
