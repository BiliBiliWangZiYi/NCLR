//! Apothic Enchanting for Horizon — the enchanting table, one flat SDK package.
//!
//! Migrated 2026-12-16 from the retired `.hnmod` + `mixins/` + plan/injection
//! format (Horizon's mod-API merge). The carried table content (block, menu,
//! models, textures, lang, recipe, loot table, tags) is `assets/` and `data/`
//! here, and the behaviour is the one `impl Hooks` below. The rules themselves
//! live in [`runtime`] (the shelf stats and their step-ladder, the offers,
//! Quanta, Arcana, the experience model), carried unchanged from slice 1;
//! [`table`] is the glue.
//!
//! What the retired bundle expressed as fourteen injected helpers is here:
//! the table's block entity, container, menu, screen and offer press are
//! **Parts** (`table::TableEntity`, `table::TableMenu`), the click route is a
//! `BlockPart` (`table::TableClick`), and the command and experience charge
//! are the typed `register_commands`/`run_mod_command` and `server_tick`
//! Hooks. Its embedded-content helper has no successor: one `.hmod` carries
//! the content and the code.
use mod_api::{
    self, Command, Flow, Hooks, MenuClickedEvent, MenuClosedEvent, RegisterCommandsEvent,
    Registrar, RegistrationContext, RunModCommandEvent, ServerHost, ServerTickEvent,
};

mod table;

pub mod runtime;

mod shelf;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the table: its block's container (the item slot and the lapis
    /// slot), its click Part, its block entity type with the entity Part (the
    /// menu, the screen and the offer press), and the menu's slot rules.
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        table::declare(registrar, context);
    }

    /// A click in the table's menu can change the item or the lapis, so the
    /// offers are recomputed from the shelves around it.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        table::menu_clicked(host, event);
    }

    /// The table's menu is gone.
    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        table::menu_closed(event);
    }

    /// `/apothic_enchanting stats <x> <y> <z>`: the readout the harness and
    /// players use.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::new("apothic_enchanting stats <pos:block_pos>"));
    }

    /// The command body: the position is parsed by the dispatcher, so this only
    /// reads the table and answers.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        table::run_command(host, event)
    }

    /// The experience a press queued is charged here, through the command
    /// service: the console route is the one that takes points.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        table::server_tick(host, event);
    }
}
