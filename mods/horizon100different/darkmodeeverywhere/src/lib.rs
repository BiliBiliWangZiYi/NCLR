//! Dark Mode Everywhere — darken GUI panels on the client.
//!
//! The pure divisor-to-alpha and config/command rules live in [`runtime`], with
//! no `mod_api` types. This file registers the jar's two client settings (the
//! `enabled` toggle and the five-mode selector), declares the
//! `/darkmodeeverywhere` client command that reads and changes them, and shades
//! the open screen's container panel through `screen_render_post`.

mod runtime;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use mod_api::{
    self, ClientHost, Command, CommandEvent, Flow, Hooks, HostSide, LevelTickPostEvent,
    RegisterClientCommandsEvent, Registrar, RegistrationContext, ScreenRenderPostEvent,
    SettingChangedEvent, SettingSpec, Text,
};
use runtime::{DARK_KEY, DarkMode, ENABLED_KEY, Settings, handle_command, panel_rect};

const MOD_ID: &str = "darkmodeeverywhere";
const SETTING_ENABLED: &str = "enabled";
const SETTING_MODE: &str = "mode";

static ENABLED: AtomicBool = AtomicBool::new(true);
static MODE_INDEX: AtomicU8 = AtomicU8::new(0);

#[derive(Default)]
struct Mod;

impl Mod {
    fn settings() -> Settings {
        Settings {
            enabled: ENABLED.load(Ordering::Relaxed),
            mode: DarkMode::from_index(MODE_INDEX.load(Ordering::Relaxed)),
        }
    }

    fn store(host: &dyn ClientHost, settings: Settings) {
        ENABLED.store(settings.enabled, Ordering::Relaxed);
        MODE_INDEX.store(settings.mode.index(), Ordering::Relaxed);
        let enabled = if settings.enabled { "true" } else { "false" };
        host.set_setting(MOD_ID, SETTING_ENABLED, enabled);
        let mode = settings.mode.index().to_string();
        host.set_setting(MOD_ID, SETTING_MODE, &mode);
    }

    fn sync(host: &dyn ClientHost) {
        if let Some(enabled) = host.setting_bool(SETTING_ENABLED) {
            ENABLED.store(enabled, Ordering::Relaxed);
        }
        if let Some(index) = host.setting_choice(SETTING_MODE) {
            MODE_INDEX.store(index.min(4) as u8, Ordering::Relaxed);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Register the jar's client config: the `enabled` toggle
    /// (`config.darkmodeeverywhere.enabled`) and the mode selector over the
    /// five `gui.darkmodeeverywhere.*` mode keys, shown on Options > Mods.
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        let specs = [
            SettingSpec::toggle(SETTING_ENABLED, ENABLED_KEY, true),
            SettingSpec::choice(
                SETTING_MODE,
                DARK_KEY,
                DarkMode::ALL.map(DarkMode::lang_key),
                0,
            ),
        ];
        for spec in specs {
            if let Err(error) = r.register_setting(spec) {
                cx.refuse(&error.to_string());
            }
        }
    }

    /// Declare the mod's client command usages so the chat box colours,
    /// completes and lists them like the game's own.
    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        for usage in [
            "darkmodeeverywhere status",
            "darkmodeeverywhere mode <mode:word>",
            "darkmodeeverywhere enabled <enabled:boolean>",
            "darkmodeeverywhere on",
            "darkmodeeverywhere off",
        ] {
            event.commands.push(Command::new(usage));
        }
    }

    /// `/darkmodeeverywhere ...` runs on the client: apply the settings, keep
    /// them on disk through the registered settings, and reply in chat.
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let Some(outcome) = handle_command(event.command, Mod::settings()) else {
            return Flow::Continue;
        };
        Mod::store(host, outcome.settings);
        let _ = host.chat_line(Text::literal(outcome.reply));
        Flow::Cancel
    }

    /// The Options > Mods page edits a setting: read the kept value back into
    /// the live shading state.
    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        if event.mod_id == MOD_ID {
            Mod::sync(host);
        }
    }

    /// Once per client level tick, pick up a setting edited in Options > Mods
    /// (a world is loaded, so the typed setting reads are available).
    fn level_tick_post(&self, host: HostSide<'_>, _event: &mut LevelTickPostEvent) {
        if let HostSide::Client(client) = host {
            Mod::sync(client);
        }
    }

    /// Once a frame after the open screen draws itself, shade its container panel.
    fn screen_render_post(&self, _host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let Some(rect) = panel_rect(event.screen.rect) else {
            return;
        };
        let argb = Mod::settings().overlay_argb();
        if argb != 0 {
            event.draw.fill(rect, argb);
        }
    }
}
