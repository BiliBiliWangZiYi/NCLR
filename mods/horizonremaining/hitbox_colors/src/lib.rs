//! Hitbox Colors: the entity hitboxes F3+B shows, in colours of your choice, and in another colour
//! while the entity is within your attack reach. It only changes how the boxes are drawn: the
//! game's reach, its targeting and what it sends to a server are never touched.
//!
//! - `config`: the settings, their file and their rows on the settings page, as plain values.
//! - `look`: each box's colours and lines, as plain values.
//! - `draw`: reads the view's entities and draws them.
//! - `settings`: declares the settings page and the key.
mod clock;
mod config;
mod look;
mod settings;

use config::{CONFIG_FILE, Config};
use mod_api::{
    ClientHost, ClientTickPreEvent, ConfigFileError, ConfigKind, ConfigLoadingEvent, ConfigPath, ConfigReloadingEvent,
    Hooks, HostSide, RegisterConfigsEvent, Registrar,
    RegistrationContext, SettingChangedEvent, Text,
};
use std::sync::{Mutex, MutexGuard, PoisonError};
use clock::Instant;

const MOD_ID: &str = "hitbox_colors";
const NAME: &str = "Hitbox Colors";

/// The config file is the settings' home; the settings page shows a copy, brought up to date by the
/// next client tick (`page_stale`).
struct State {
    config: Config,
    loaded: bool,
    page_stale: bool,
    /// Lines for chat, held until the player is in a world.
    notes: Vec<String>,
    key_held: bool,
    start: Instant,
}

impl State {
    fn read(&mut self, text: &str) {
        let (config, notes) = Config::parse(text);
        self.config = config;
        self.loaded = true;
        self.page_stale = true;
        self.notes.extend(notes.into_iter().map(|n| format!("{NAME} config, {n}")));
    }

    /// Reads the file itself when `config_loading` never came: the mod was off as the game started
    /// and has been turned on since.
    fn ensure_loaded(&mut self, host: &dyn ClientHost) {
        if self.loaded {
            return;
        }
        match ConfigPath::new(CONFIG_FILE).and_then(|path| host.config_files().read(&path)) {
            Ok(bytes) => self.read(&String::from_utf8_lossy(&bytes)),
            Err(e) => {
                self.read("");
                if e == ConfigFileError::NotFound {
                    self.save(host);
                } else {
                    self.notes.push(format!("{NAME}: can't read config/{CONFIG_FILE}: {e}"));
                }
            }
        }
    }

    fn save(&mut self, host: &dyn ClientHost) {
        let saved = ConfigPath::new(CONFIG_FILE)
            .and_then(|path| host.config_files().write(&path, self.config.to_text().as_bytes()));
        if let Err(e) = saved {
            self.notes.push(format!("{NAME}: can't save config/{CONFIG_FILE}: {e}"));
        }
    }
}

struct Mod(Mutex<State>);

impl Default for Mod {
    fn default() -> Self {
        Self(Mutex::new(State {
            config: Config::default(),
            loaded: false,
            page_stale: false,
            notes: Vec::new(),
            key_held: false,
            start: Instant::now(),
        }))
    }
}

impl Mod {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register(r);
    }

    fn register_configs(&self, _: HostSide<'_>, event: &mut RegisterConfigsEvent<'_>) {
        let defaults = Config::default().to_text();
        event.configs.push(mod_api::Config::new(MOD_ID, ConfigKind::Client, &defaults).file(CONFIG_FILE));
    }

    fn config_loading(&self, _: HostSide<'_>, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            self.state().read(&event.config.text);
        }
    }

    /// The file changed on disk: by the player, or by this mod, which has nothing to learn from it.
    fn config_reloading(&self, _: HostSide<'_>, event: &mut ConfigReloadingEvent<'_>) {
        let mut state = self.state();
        if event.config.mod_id == MOD_ID && event.config.text != state.config.to_text() {
            state.read(&event.config.text);
            state.notes.push(format!("{NAME}: config reloaded"));
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        let mut state = self.state();
        state.ensure_loaded(host);
        state.config.set_row(event.key, |key| host.setting(MOD_ID, key));
        state.page_stale |= event.key == config::key::RESET;
        state.save(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        clock::sync(host);
        let mut state = self.state();
        state.ensure_loaded(host);
        // A held key repeats its clicks: only the press counts.
        let mut clicked = false;
        while host.consume_click(MOD_ID, settings::TOGGLE_KEY) {
            clicked = true;
        }
        if clicked && !state.key_held {
            state.config.enabled = !state.config.enabled;
            state.page_stale = true;
            state.save(host);
        }
        state.key_held = host.is_down(MOD_ID, settings::TOGGLE_KEY);
        if std::mem::take(&mut state.page_stale) {
            for (key, value) in state.config.rows() {
                if host.setting(MOD_ID, key).as_deref() != Some(&value) {
                    host.set_setting(MOD_ID, key, &value);
                }
            }
        }
        if !state.notes.is_empty() && host.local_player().is_some() {
            for note in state.notes.drain(..) {
                let _ = host.chat_line(Text::literal(note));
            }
        }
    }


}
