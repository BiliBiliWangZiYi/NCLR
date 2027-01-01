//! Advanced Peripherals (IntelligenceModding, Apache-2.0) for Mainframe's computers and turtles.
//!
//! One folder per peripheral: `mod.rs` is what the game and the programs call, `rules.rs` what doesn't need the game. `shared` is what
//! several of them use. This file only passes the game's hooks on.

mod automata;
mod block_reader;
mod chat_box;
mod chunk_controller;
mod energy_detector;
mod environment_detector;
mod geo_scanner;
mod inventory_manager;
mod nbt_storage;
mod player_detector;
mod shared;

use mod_api::{
    BlocksEvent, Flow, Hooks, ItemsEvent, PlayerChangedDimensionEvent, PlayerLeavingEvent, PlayerLoggedInEvent, Registrar, RegistrationContext, ServerChatEvent,
    ServerHost,
};

#[derive(Default)]
struct AdvancedPeripherals;

#[mod_api::horizon_mod]
impl Hooks for AdvancedPeripherals {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        shared::block::register(r);
        automata::register();
        block_reader::register();
        chat_box::register(r);
        chunk_controller::register();
        energy_detector::register(r);
        environment_detector::register();
        geo_scanner::register();
        inventory_manager::register(r);
        nbt_storage::register(r);
        player_detector::register(r);
    }

    fn blocks(&self, _: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        event.blocks.extend(shared::block::all());
    }

    fn items(&self, _: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        event.items.extend(shared::item::all());
    }

    fn server_chat(&self, host: &mut dyn ServerHost, event: &mut ServerChatEvent<'_>) -> Flow {
        chat_box::heard(host, event)
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        player_detector::joined(host, event.player, event.name);
    }

    fn player_leaving(&self, host: &mut dyn ServerHost, event: &mut PlayerLeavingEvent<'_>) {
        player_detector::left(host, event.player, event.name);
    }

    fn player_changed_dimension(&self, host: &mut dyn ServerHost, event: &mut PlayerChangedDimensionEvent<'_>) {
        player_detector::moved(host, event.name, event.from, event.to);
    }
}
