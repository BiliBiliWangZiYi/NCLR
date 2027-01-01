//! YUNG's Better Mineshafts for Horizon — the one `impl Hooks` at the crate root.
//!
//! | Moment | What the port does |
//! |---|---|
//! | [`Mod::register`] | `register_structure_type("mineshaft", …)`: the type the jar's thirteen data-pack structures name (`"type": "bettermineshafts:mineshaft"`) now has a generator, so they stop being `Unsupported` |
//! | [`Mod::register_configs`] / `config_loading` / `config_reloading` / `config_unloading` | registers `bettermineshafts-server.toml` (`ConfigKind::Server`) and keeps [`support`]'s settings slot parsed from it |
//! | [`Mod::register_commands`] | declares `/bettermineshafts status` and `/bettermineshafts last` |
//! | [`Mod::run_mod_command`] | answers them from [`runtime::status_lines`] and the last start's record |
//!
//! The mod's own geometry is [`pieces`] (the five piece kinds, saved and loaded like any structure
//! piece) over [`runtime`] (the pure layout: chain rules, boxes, clamps, the budget, the palette,
//! the readout), with [`support`] as the thin glue between them and the SDK.
//!
//! LOCAL-ONLY until publication is approved (ARCHITECTURE.md §8): LGPL-3.0-only, rank 1,
//! publishable under the same licence with this complete source.

pub mod pieces;
pub mod runtime;
pub mod support;

use mod_api::{
    self, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent, ConfigUnloadingEvent, Flow, Hooks,
    HostSide, RegisterCommandsEvent, RegisterConfigsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost,
};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Once, at startup: the structure type the carried data-pack definitions name.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        support::register(r);
    }

    /// Register `bettermineshafts-server.toml` as this mod's **Server**
    /// config (upstream's one NeoForge COMMON spec, split per world here):
    /// the pin reads it before a world opens — before any generation in
    /// it — from the world's `serverconfig/` copy when there is one, else
    /// `config/`, writing the default text there when missing. A generated
    /// start keeps the settings snapshotted in its readout.
    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(
            mod_api::Config::new(
                support::MOD_ID,
                ConfigKind::Server,
                &support::config_default_text(),
            )
            .file(support::CONFIG_FILE),
        );
    }

    /// The game read a config: ours it is `bettermineshafts`, parse its rates.
    /// Every mod hears every config, so id and kind are checked.
    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == support::MOD_ID && event.config.kind == ConfigKind::Server {
            support::load_config(&event.config.text);
        }
    }

    /// Our config file changed on disk (the game polls it once a second):
    /// re-parse it, so an edited rate takes effect for the next generation.
    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == support::MOD_ID && event.config.kind == ConfigKind::Server {
            support::load_config(&event.config.text);
        }
    }

    /// Our server config unloaded with its world: back to the jar defaults
    /// until the next world's config loads.
    fn config_unloading(&self, _host: &mut dyn ServerHost, event: &mut ConfigUnloadingEvent<'_>) {
        if event.config.mod_id == support::MOD_ID && event.config.kind == ConfigKind::Server {
            support::unload_config();
        }
    }

    /// Declare `/bettermineshafts status` in the server's command tree.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::declare_commands(event.commands);
    }

    /// Answer `/bettermineshafts status` and take the command.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run_command(host, event)
    }
}
