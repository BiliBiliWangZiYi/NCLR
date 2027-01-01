//! Better Clouds for Horizon: a port of Better Clouds (https://modrinth.com/mod/better-clouds, MPL-2.0).
//!
//! The clouds are drawn by mixin helpers (see `horizon-mod.toml` and `src/mixins/`), which
//! run inside copies of game functions and talk to each other through [`bridge`].

pub mod bridge;
pub mod config_io;
pub mod core;
pub mod render;
pub mod settings_ui;
pub mod ui;

use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{
    self, ClientHost, ClientResourcesReloadedEvent, ClientTickPreEvent, Flow, Hooks, Registrar,
    RegistrationContext, RenderGuiPreEvent, ScreenCharTypedPreEvent, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenKeyReleasedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, ScreenRenderPreEvent,
};

pub const ID: &str = "betterclouds";
/// Packaged PNG mod icon, attached to Horizon's Mods screen entry (`list_native_mods`).
pub const ICON_PNG: &[u8] = include_bytes!("../icon.png");

#[derive(Default)]
struct Betterclouds {
    config_loaded: AtomicBool,
}

impl Betterclouds {
    fn ensure_config_loaded(&self, host: &dyn ClientHost) {
        if !self.config_loaded.swap(true, Ordering::Relaxed) {
            let cfg = config_io::load_from_host(host);
            bridge::set_config(cfg);
        }
    }

    fn is_our_screen(host: &dyn ClientHost, screen_id: &str) -> bool {
        host.mod_screen() == Some(ID)
            || (bridge::is_title_overlay_open() && screen_id == "options")
    }
}

#[mod_api::horizon_mod]
impl Hooks for Betterclouds {
    fn register(&self, registrar: &mut dyn Registrar, _ctx: &RegistrationContext) {
        settings_ui::register_settings(registrar);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        self.ensure_config_loaded(host);
        bridge::tick_client();
        if bridge::take_close_screen_request() {
            host.mod_screen_close(ID);
        }
    }

    fn client_resources_reloaded(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientResourcesReloadedEvent,
    ) {
        // Pipelines and textures are rebuilt from resources on the next frame.
        bridge::on_resources_reloaded();
    }

    fn render_gui_pre(&self, host: &dyn ClientHost, _event: &mut RenderGuiPreEvent) -> Flow {
        // Hide vanilla HUD (hotbar, crosshair, chat, bars) while Better Clouds' settings screen is open.
        if host.mod_screen() == Some(ID) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_render_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenRenderPreEvent<'_>,
    ) -> Flow {
        // On the Title Screen, suppress vanilla Screen::Options drawing while our overlay is active.
        if bridge::is_title_overlay_open() && event.screen.id == "options" {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !Self::is_our_screen(host, event.screen.id) {
            return;
        }
        self.ensure_config_loaded(host);
        let in_title = bridge::is_title_overlay_open() && host.mod_screen() != Some(ID);
        ui::render(host, event, in_title);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        ui::mouse_pressed(host, event)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        ui::mouse_released(host, event)
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        ui::mouse_dragged(host, event)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        ui::mouse_scrolled(host, event)
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        ui::key_pressed(host, event)
    }

    fn screen_key_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyReleasedPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        // Prevent key releases from reaching the hidden vanilla Options screen on the Title Screen.
        Flow::Cancel
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if !Self::is_our_screen(host, event.screen.id) {
            return Flow::Continue;
        }
        ui::char_typed(host, event)
    }

    fn screen_closing(&self, host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.id == "mod"
            || (event.screen.id == "options" && bridge::is_title_overlay_open())
        {
            ui::on_screen_closing(host);
            bridge::clear_title_overlay();
        }
    }
}
