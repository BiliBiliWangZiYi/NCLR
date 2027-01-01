//! Performance Boost: switches the game's costly settings to fast values, puts the player's back
//! when it is off, and lowers the world's resolution only while the GPU is what holds the frame
//! rate under the target.
//!
//! The settings page and `/boost` are here, on the mod API. The one mixin (`mixins/frame.rs`)
//! moves plain values between the game and this crate once a frame.
use mod_api::{
    self, ClientHost, Command, CommandEvent, Flow, Hooks, RegisterClientCommandsEvent, Registrar,
    RegistrationContext, SettingChangedEvent, Text,
};

pub mod config;
pub mod dynres;
pub mod state;
pub mod store;
pub mod values;

use config::Ran;

pub const ID: &str = "perf_boost";
pub const NAME: &str = "Performance Boost";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for setting in config::settings() {
            // Only a malformed spec is refused, and the tests check every spec.
            let _ = r.register_setting(setting);
        }
    }

    /// The player changed something on the mod's page: the next frame reads it.
    fn setting_changed(&self, _: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        state::with(|s| s.forget_config());
    }

    fn register_client_commands(
        &self,
        _: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        event
            .commands
            .extend(config::USAGES.into_iter().map(Command::new));
    }

    /// `/boost`; a new level applies on the next frame.
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let cfg = state::with(|s| s.config(|key| host.setting(ID, key)));
        let Some(ran) = config::run(cfg, event.command) else {
            return Flow::Continue;
        };
        let line = match ran {
            Ran::Set(cfg, line) => {
                for (key, value) in cfg.stored() {
                    host.set_setting(ID, key, &value);
                }
                state::with(|s| s.set_config(cfg));
                line
            }
            // The frame has the numbers: it answers.
            Ran::Status => {
                state::with(|s| s.ask_status());
                return Flow::Cancel;
            }
            Ran::Usage => config::USAGE.to_owned(),
        };
        let _ = host.chat_line(Text::literal(line));
        Flow::Cancel
    }
}
