//! `betterdungeons` — YUNG's Better Dungeons for Horizon: the small dungeon, the
//! small nether dungeon and the skeleton/zombie dungeons, each assembled by this
//! port's own structure type, and the spider dungeon, whose tunnels, nest and egg
//! rooms are generated procedurally.
//!
//! | Moment | What the port does |
//! |---|---|
//! | [`Mod::register`] | registers the structure types `betterdungeons:small_dungeon_type`, `betterdungeons:small_nether_dungeon`, `betterdungeons:spider_dungeon`, `betterdungeons:skeleton_dungeon` and `betterdungeons:zombie_dungeon`, and requests the blocks its templates and pieces name |
//! | [`Mod::register_configs`] / `config_loading` / `config_reloading` / `config_unloading` | registers `betterdungeons-server.toml` (`ConfigKind::Server`) and keeps [`support`]'s settings slot parsed from it |
//! | [`Mod::register_commands`] | declares `/betterdungeons status` |
//! | [`Mod::run_mod_command`] | answers it from [`runtime`] |
//!
//! The structure's own code lives on the registered type: [`support::SmallDungeonType`]
//! assembles the jar's carried jigsaw templates through [`runtime::assemble`], and
//! [`support::SmallDungeonPiece`] places one piece into the chunk the engine asks
//! about. Every number is in [`runtime`], which has no `mod_api` type and is
//! proved by `cargo test`; [`support`] is the thin glue.
//!
//! The carried tables ([`pools`], [`templates`]) are generated from the jar by
//! `tools/gen_tables.py`.
pub mod pools;
pub mod runtime;
pub mod spider;
pub mod support;
pub mod templates;

use mod_api::{
    self, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent, ConfigUnloadingEvent, Flow, Hooks,
    HostSide, RegisterCommandsEvent, RegisterConfigsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost,
};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Once, at startup: the structure type and the blocks it places.
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        support::register(r, cx);
    }

    /// Register `betterdungeons-server.toml` as this mod's **Server** config
    /// (upstream's one NeoForge COMMON spec, split per world here): the pin
    /// reads it before a world opens — before any generation in it — from
    /// the world's `serverconfig/` copy when there is one, else `config/`,
    /// writing the default text there when missing. The toggles gate
    /// processor decisions and the nether type's `enabled`; a placed dungeon
    /// keeps what it was generated with, as upstream's `worldRestart` keys do.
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

    /// The game read a config: ours it is `betterdungeons`, parse its toggles.
    /// Every mod hears every config, so id and kind are checked.
    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == support::MOD_ID && event.config.kind == ConfigKind::Server {
            support::load_config(&event.config.text);
        }
    }

    /// Our config file changed on disk (the game polls it once a second):
    /// re-parse it, so an edited toggle takes effect for the next generation.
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

    /// Declare `/betterdungeons …` in the server's command tree.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        support::declare_commands(event.commands);
    }

    /// Answer `/betterdungeons …` and take the command.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        support::run_command(host, event)
    }
}
