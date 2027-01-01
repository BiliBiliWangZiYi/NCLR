// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen
// (https://github.com/A5b84/dark-loading-screen, v1.6.20), LGPL-3.0-or-later; see COPYING and
// COPYING.LESSER. Translated from `io/github/a5b84/darkloadingscreen/DarkLoadingScreen.java`,
// with the Fabric entry points (`fabric.mod.json`, the mixin config and Mod Menu) mapped to
// Horizon hooks below.
//
// Native mod: `loading_overlay_style`, Horizon's counterpart of the `LoadingOverlay` mixins, is
// native-only (not available to WebAssembly mods).

mod config;
pub mod fade;
mod mixin;
mod util;

use std::sync::RwLock;

use mod_api::{
    ClientHost, Flow, Hooks, LoadingOverlayPhase, LoadingOverlayStyleEvent, RegistrationContext,
    Registrar, SettingSpec,
};

use config::{config_screen_factory_impl, config_serialization, Config};
use config_screen_factory_impl::SCREEN;
use mixin::loading_overlay_mixin;

/// `DarkLoadingScreen.MOD_ID`. Horizon ids are `[a-z0-9_]`: the Java id is
/// `dark-loading-screen`.
pub const MOD_ID: &str = "dark_loading_screen";

/// `LOGGER`'s messages carry this prefix, as the Java mod's do.
pub const LOGGER_PREFIX: &str = "[Dark Loading Screen]";

// `MOJANG_LOGO_SHADOWS`, the reverse-subtract logo pipeline, is Horizon's own: the
// `ChannelDeltas` logo draws its `darken` pass with it (see `mixin::loading_overlay_mixin`).

/// `public static Config config = ConfigSerialization.read();`
static CONFIG: RwLock<Option<Config>> = RwLock::new(None);

/// The config of a running Preview, used by the preview's overlay only.
static PREVIEW_CONFIG: RwLock<Option<Config>> = RwLock::new(None);

/// For the two mixins of the Config button.
pub const MODID: &str = MOD_ID;

pub fn opened_from_mods_page() {
    cloth::host::opened_from_mods_page(&SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    cloth::host::take_opened_from_mods_page(&SCREEN)
}

pub struct DarkLoadingScreen;

impl DarkLoadingScreen {
    pub fn config() -> Config {
        CONFIG
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .unwrap_or_else(Config::default_config)
    }

    pub fn set_config(config: Config) {
        *CONFIG.write().unwrap_or_else(|e| e.into_inner()) = Some(config);
    }

    pub(crate) fn preview_config() -> Option<Config> {
        *PREVIEW_CONFIG.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_preview_config(config: Option<Config>) {
        *PREVIEW_CONFIG.write().unwrap_or_else(|e| e.into_inner()) = config;
    }
}

fn input(host: &dyn ClientHost, f: impl FnOnce(&mut cloth::ClothScreen)) -> Flow {
    // The game gives a screen no input while an overlay is up.
    if fade::preview_shown() {
        return Flow::Cancel;
    }
    cloth::host::input(&SCREEN, host, config_screen_factory_impl::create, f)
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // `public static Config config = ConfigSerialization.read();`
        DarkLoadingScreen::set_config(config_serialization::read_file());
        // Gives the mod's page in Options > Mods its Config button (ModMenu).
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "darkLoadingScreen.config.title", true)) {
            eprintln!("{LOGGER_PREFIX} setting refused: {e:?}");
        }
    }

    fn loading_overlay_style(&self, event: &mut LoadingOverlayStyleEvent<'_>) {
        let preview = matches!(event.phase, LoadingOverlayPhase::Preview).then(DarkLoadingScreen::preview_config);
        let config = preview.flatten().unwrap_or_else(DarkLoadingScreen::config);
        loading_overlay_mixin::modify_background_color(event.style, &config);
        loading_overlay_mixin::modify_bar_color_and_fill_background(event.style, &config);
        loading_overlay_mixin::modify_bar_border_color(event.style, &config);
        loading_overlay_mixin::on_blit_logo(event.style, &config);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        cloth::host::render(&SCREEN, host, event, config_screen_factory_impl::create);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_released(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
        input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> mod_api::Flow {
        input(host, |s| s.key_released(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
        input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        cloth::host::closed(&SCREEN);
        DarkLoadingScreen::set_preview_config(None);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        // `PreviewSplashOverlay.onRemoved`
        if !fade::preview_shown() && DarkLoadingScreen::preview_config().is_some() {
            DarkLoadingScreen::set_preview_config(None);
        }
        config_screen_factory_impl::run_preview(host);
        cloth::host::apply(&SCREEN, host);
    }
}
