//! Utility Vest for Horizon (SDK mod API 0.2).
//!
//! The pure rules live in [`runtime`] and are unit-tested without the game; [`support`] is the
//! only module that reads and writes the game's state. The one `impl Hooks` is below.
use std::sync::{Arc, Mutex};

use mod_api::{
    ClientHost, Flow, Hooks, HostSide, InputKeyEvent, ItemCraftedEvent, MenuClickedEvent,
    MenuClosedEvent, PlayerTickPostEvent, RegisterCommandsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost,
};

pub mod runtime;
pub mod support;

/// The mod's only state: upgrade carries in flight between a craft take and
/// the taken vest reaching its owner's inventory (see `support`).
#[derive(Default)]
struct Mod {
    pending: Mutex<support::PendingUpgrades>,
    /// Open vest menus by (player, window), edited through `menu_clicked`;
    /// shared with the vest items' use part, which opens them.
    menus: Arc<Mutex<support::OpenMenus>>,
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the five vest items' storage containers (templates live in custom data).
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        support::declare(r, &self.menus);
    }

    /// Register the `/utilityvest` server actions (upstream's keybinds are client-only here).
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::register_commands(event);
    }

    /// Dispatch a parsed `/utilityvest` line.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run(host, event, &self.pending, &self.menus)
    }

    /// A crafting take: when it upgrades a loaded vest, carry its contents
    /// onto the upgraded stack (see `support::on_item_crafted`).
    fn item_crafted(&self, host: &mut dyn ServerHost, event: &mut ItemCraftedEvent<'_>) {
        support::on_item_crafted(
            host,
            event.player,
            event.recipe,
            event.stack,
            event.inputs,
            &self.pending,
        );
    }

    /// A press of the swap keybind's bound key; the send runs the server swap
    /// as the acting player (see `support::on_input_key` for why this route).
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        support::on_input_key(host, event);
    }

    /// A click in a vest menu this mod opened: execute the pure click plan
    /// (template writes and cursor moves, all checked — see `support`).
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        support::on_menu_clicked(host, event, &self.menus);
    }

    /// A vest menu closed: forget it and restore a worn vest to body slot 41.
    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        support::on_menu_closed(host, event, &self.menus);
    }

    /// End of a player's server tick: land any upgrade carry whose taken
    /// stack has reached this player's inventory. Client ticks do nothing.
    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        support::apply_pending_upgrades(host, event.player, &self.pending, true);
    }
}

#[cfg(test)]
mod tests {
    use crate::Mod;

    /// The engine refuses a package whose Parts it cannot attach, so run this package's own
    /// `register` through the SDK's registration path and assert the engine's own verdict.
    #[test]
    fn the_engine_accepts_every_declaration_of_this_package() {
        let category = |_: &str| false;
        let position = |_: &str| None;
        let schema = mod_api::__private::RuleSchema {
            category: &category,
            position: &position,
            rule_count: 0,
        };
        let mods = vec![mod_api::ModEntry::new(
            "utilityvest",
            Box::new(Mod::default()),
        )];
        let refused =
            mod_api::__private::install_parts(&mods, &schema, |_: &mod_api::DimensionSettings| {
                false
            });
        assert!(
            refused.is_ok(),
            "the engine refuses this package: {refused:?}"
        );
    }
}
