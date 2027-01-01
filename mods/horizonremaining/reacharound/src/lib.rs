//! Reacharound for Horizon: spAnser's Reacharound 1.4.2 for Fabric 26.3, translated file by file.
//! This file is `Reacharound.java`, the client entrypoint, with the Horizon hooks that stand where
//! its Fabric registrations are.
//!
//! | Java                                         | Rust                                   | Horizon                                  |
//! |----------------------------------------------|----------------------------------------|------------------------------------------|
//! | `Reacharound.java`                           | `lib.rs`                               | `register`, hooks below                  |
//! | `config/ReacharoundConfig.java` (+ GSON)     | `config/reacharound_config.rs`         | `config_files` (`config/reacharound.json`) |
//! | `client/feature/PlacementFeature.java`       | `client/feature/placement_feature.rs`  | `client_tick_post`, use-item mixin       |
//! | `client/handler/RayTraceHandler.java`        | `client/handler/ray_trace_handler.rs`  | `level_clip`                             |
//! | `client/gui/Hud.java`                        | `client/gui/hud.rs`                    | HUD layer above `minecraft:crosshair`    |
//! | `client/gui/Overlay.java`                    | `client/gui/overlay.rs`                | `submit_custom_geometry`                 |
//! | `client/gui/ConfigGui.java`, ModMenu entry   | `client/gui/config_gui.rs`             | Cloth Config (`src/cloth`), screen hooks |
//! | `UseItemCallback` (Fabric, `useItem`)        | `mixin/use_item_callback.rs`, `mixin/game_client.rs` | `[[native.mixin]]` + module |
//! | client `Level.isUnobstructed`                | `mixin/client_level_is_unobstructed.rs` | `[[native.mixin]]`                      |
//!
//! Mixin helpers and the support module are compiled inside the game, not as modules of this crate.

pub mod client;
pub mod config;
pub mod mc;

use config::reacharound_config::ReacharoundConfig;
use mod_api::{
    ClientHost, ClientTickPostEvent, ConfigPath, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement, Hooks,
    KeyRegistration, RegisterGuiLayersEvent, RegistrationContext, Registrar, SettingSpec,
    SubmitCustomGeometryEvent,
};
use std::sync::Mutex;

pub const ID: &str = "reacharound";
pub const MODID: &str = ID;
/// `keyBindingToggle`'s id among this mod's keys.
pub const KEY_BINDING_TOGGLE: &str = "toggle";
const CONFIG_FILE: &str = "reacharound.json";

/// `Reacharound.getInstance().config`, read from the file the first time a hook can reach it
/// (Horizon opens a mod's config folder to its world hooks, not to `register`).
static CONFIG: Mutex<Option<ReacharoundConfig>> = Mutex::new(None);

/// A copy of the config as it is now; Java's defaults before the file is read.
pub fn config() -> ReacharoundConfig {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// Changes the config in place.
pub fn config_mut<T>(f: impl FnOnce(&mut ReacharoundConfig) -> T) -> T {
    let mut guard = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(ReacharoundConfig::default))
}

fn config_path() -> ConfigPath {
    ConfigPath::new(CONFIG_FILE).expect("reacharound.json is a valid config path")
}

/// `loadConfig()`.
pub fn load_config(host: &dyn ClientHost) {
    let files = host.config_files();
    let path = config_path();
    let exists = match files.stat(&path) {
        Ok(found) => found.is_some(),
        // The folder can't be read here: try again later rather than write defaults over the file.
        Err(e) => {
            eprintln!("[reacharound] Could not read reacharound config: {e:?}");
            return;
        }
    };
    if exists {
        match files.read(&path) {
            Ok(bytes) => match ReacharoundConfig::from_json(&String::from_utf8_lossy(&bytes)) {
                Ok(config) => *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(config),
                Err(e) => {
                    eprintln!("[reacharound] Could not load reacharound config: {e}");
                    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(ReacharoundConfig::default());
                }
            },
            Err(e) => {
                eprintln!("[reacharound] Could not load reacharound config: {e:?}");
                *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(ReacharoundConfig::default());
            }
        }
    } else {
        *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(ReacharoundConfig::default());
        save_config(host);
    }
}

/// `saveConfig()`. Horizon keeps the `config/` folder itself.
pub fn save_config(host: &dyn ClientHost) {
    let json = config().to_json();
    if let Err(e) = host.config_files().write(&config_path(), json.as_bytes()) {
        eprintln!("[reacharound] Could not save reacharound config: {e:?}");
    }
}

fn config_loaded() -> bool {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Reads the file if no hook has yet.
pub fn ensure_config(host: &dyn ClientHost) {
    if !config_loaded() {
        load_config(host);
    }
}

pub fn opened_from_mods_page() {
    cloth::host::opened_from_mods_page(&client::gui::config_gui::SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    cloth::host::take_opened_from_mods_page(&client::gui::config_gui::SCREEN)
}

#[derive(Default)]
struct Reacharound;

#[mod_api::horizon_mod]
impl Hooks for Reacharound {
    /// `onInitializeClient()`: the key mapping and the ModMenu config screen's entries. The
    /// tick, use-item, HUD and level-render registrations are the hooks below.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        eprintln!("[reacharound] Reacharound Initializing.");
        r.register_key_mapping(
            KeyRegistration::new(KEY_BINDING_TOGGLE, "key.keyboard.unknown")
                .label("reacharound.keybinding.toggle")
                .category("reacharound.keybinding.category"),
        );
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "reacharound.config", true)) {
            eprintln!("[reacharound] config button refused: {e}");
        }
        eprintln!("[reacharound] Reacharound Initialized.");
    }

    /// `HudElementRegistry.attachElementAfter(VanillaHudElements.CROSSHAIR, reacharound:placement_indicator, …)`.
    fn register_gui_layers(&self, _context: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer {
            id: client::gui::hud::LAYER.to_owned(),
            placement: GuiLayerPlacement::Above("minecraft:crosshair".to_owned()),
        });
    }

    /// `ClientTickEvents.END_CLIENT_TICK`: `PlacementFeature::tick`, then `PlacementFeature::keybindToggle`.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if !host.on(ID) || host.local_player().is_none() {
            return;
        }
        ensure_config(&*host);
        client::feature::placement_feature::tick(&*host);
        client::feature::placement_feature::keybind_toggle(host);
    }

    /// The placement indicator layer: `hud::extractRenderState`.
    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != client::gui::hud::LAYER || !host.on(ID) {
            return;
        }
        client::gui::hud::Hud::extract_render_state(host, event.draw);
    }

    /// `LevelRenderEvents.COLLECT_SUBMITS.register(overlay::render)`.
    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        if !host.on(ID) {
            return;
        }
        client::gui::overlay::Overlay::render(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        client::gui::config_gui::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
        client::gui::config_gui::input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> mod_api::Flow {
        client::gui::config_gui::input(host, |s| s.mouse_released(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> mod_api::Flow {
        client::gui::config_gui::input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        client::gui::config_gui::input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
        client::gui::config_gui::input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> mod_api::Flow {
        client::gui::config_gui::input(host, |s| s.key_released(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
        client::gui::config_gui::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        cloth::host::closed(&client::gui::config_gui::SCREEN);
    }

    /// A Save pressed on the config screen: the save consumers, the saving runnable, the close.
    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        cloth::host::apply(&client::gui::config_gui::SCREEN, host);
    }
}
