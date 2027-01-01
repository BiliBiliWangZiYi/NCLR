//! Workstation Showcase: the merged "items stay on the workstation" mod for
//! Horizon 26.3. Items put into a vanilla crafting table, anvil or enchanting
//! table stay in the block when the screen closes, come back when it is opened
//! again, are rendered on top of the block for everyone, drop when the block is
//! broken, and survive a save/reload.
//!
//! All logic lives in `src/server.rs`, injected as
//! `crate::game::lan_stations::workshow`, driven by the `[[native.mixin]]` and
//! `[[native.module]]` rows in `horizon-mod.toml`.
mod anvil_rules;
pub use anvil_rules::parse_wear_settings;
pub use anvil_rules::preserve_section_names;
pub use anvil_rules::refresh_server_enchantments;
pub use anvil_rules::server_snapshot_stale;
pub use anvil_rules::{ChiseledPower, EasyMagic, easy_magic};

use mod_api::{self, Hooks};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register_configs(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::RegisterConfigsEvent<'_>,
    ) {
        anvil_rules::register_configs(host, event)
    }

    fn config_loading(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::ConfigLoadingEvent<'_>,
    ) {
        anvil_rules::config_loading(host, event)
    }

    fn config_reloading(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::ConfigReloadingEvent<'_>,
    ) {
        anvil_rules::config_reloading(host, event)
    }

    fn config_unloading(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::ConfigUnloadingEvent<'_>,
    ) {
        anvil_rules::config_unloading(host, event)
    }

    fn client_setup(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::ClientSetupEvent,
    ) {
        anvil_rules::client_setup(host, event)
    }

    fn client_tick_pre(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::ClientTickPreEvent,
    ) {
        anvil_rules::client_tick_pre(host, event)
    }

    fn client_player_logging_out(
        &self,
        _host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientPlayerLoggingOutEvent,
    ) {
        anvil_rules::client_logged_out()
    }

    fn tags_updated(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::TagsUpdatedEvent) {
        anvil_rules::tags_updated(host, event)
    }

    fn anvil_update(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::AnvilUpdateEvent<'_>,
    ) -> mod_api::Flow {
        anvil_rules::anvil_update(host, event)
    }

    fn anvil_craft_post(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::AnvilCraftPostEvent<'_>,
    ) {
        anvil_rules::anvil_craft_post(host, event)
    }

    fn use_item_on_block(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseItemOnBlockEvent<'_>,
    ) -> mod_api::Flow {
        anvil_rules::use_item_on_block(host, event)
    }
}
