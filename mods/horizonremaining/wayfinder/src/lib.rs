//! Wayfinder: a self-writing minimap and full-screen world map with waypoints.

#![deny(unsafe_code)]

mod compat;
mod capture;
mod embedded_sheets;
mod i18n;
mod identity;
mod keys;
mod model;
mod render;
mod settings;
mod state;
mod store;
mod ui;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{
    ClientBlockChangedEvent, ClientChatReceivedEvent, ClientChunkLoadEvent, ClientChunkUnloadEvent,
    ClientHost, ClientLevelLoadEvent, ClientLevelUnloadEvent, ClientResourcesReloadedEvent,
    ClientStoppingEvent, ClientTickPreEvent, Flow, Hooks, Registrar, RegistrationContext,
    RenderFrameEvent, RenderFramePreEvent, RenderGuiPostEvent, ScreenCharTypedPreEvent,
    ScreenClosingEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, SettingChangedEvent,
};

use crate::state::AtlasState;
use crate::ui::MOD_SCREEN_ID;

pub(crate) const MOD_ID: &str = "wayfinder";

/// Embedded manifest (for tooling).
pub const MANIFEST_TOML: &str = include_str!("../horizon-mod.toml");

pub struct Atlas {
    state: Mutex<AtlasState>,
    /// Set by `screen_closing` without taking the state lock, so closing our own screen from
    /// inside a locked tick cannot re-enter the mutex.
    closed: AtomicBool,
}

impl Default for Atlas {
    fn default() -> Self {
        Self {
            state: Mutex::new(AtlasState::new()),
            closed: AtomicBool::new(false),
        }
    }
}

impl Atlas {
    fn with_state<T>(&self, f: impl FnOnce(&mut AtlasState) -> T) -> T {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                eprintln!("wayfinder: state lock was poisoned after a panic; recovering");
                poisoned.into_inner()
            }
        };
        f(&mut guard)
    }

    fn poll_closed(&self) {
        if self.closed.swap(false, Ordering::AcqRel) {
            self.with_state(ui::on_closing);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Atlas {
    fn register(&self, reg: &mut dyn Registrar, _cx: &RegistrationContext) {
        settings::register(reg);
        keys::register(reg);
    }

    fn client_level_load(&self, host: &mut dyn ClientHost, event: &mut ClientLevelLoadEvent<'_>) {
        self.with_state(|state| state.start_level(host, event.dimension));
    }

    fn client_level_unload(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientLevelUnloadEvent<'_>,
    ) {
        self.with_state(|state| state.on_level_unload(host, event.dimension));
    }

    fn client_chunk_load(&self, _host: &mut dyn ClientHost, event: &mut ClientChunkLoadEvent<'_>) {
        self.with_state(|state| state.capture.on_chunk_load(event.dimension, event.chunk));
    }

    fn client_chunk_unload(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut ClientChunkUnloadEvent<'_>,
    ) {
        self.with_state(|state| state.capture.on_chunk_unload(event.dimension, event.chunk));
    }

    fn client_block_changed(
        &self,
        _host: &dyn ClientHost,
        event: &mut ClientBlockChangedEvent<'_>,
    ) {
        self.with_state(|state| {
            state
                .capture
                .on_block_changed(event.dimension, [event.pos.x, event.pos.y, event.pos.z])
        });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        self.poll_closed();
        self.with_state(|state| state.tick(host));
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        if event.overlay {
            return Flow::Continue;
        }
        let text = i18n::text_all_plain(event.message);
        if text.contains(model::waypoint::SHARE_PREFIX) {
            self.with_state(|state| state.on_chat_received(host, &text));
        }
        Flow::Continue
    }

    fn client_resources_reloaded(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientResourcesReloadedEvent,
    ) {
        self.with_state(|state| {
            state.palette.clear();
            state.map_bake.clear();
            state.minimap_bake.clear();
            state.viewed_bake.clear();
            state.far_terrain.clear();
            state.far_map_ready = false;
            state.far_minimap_ready = false;
            state.far_map_key = None;
            state.far_minimap_key = None;
            state.region_gpu.invalidate();
            state.minimap_region_gpu.invalidate();
            state.viewed_region_gpu.invalidate();
        });
    }

    fn client_stopping(&self, host: &mut dyn ClientHost, _event: &mut ClientStoppingEvent) {
        self.with_state(|state| state.stopping(host));
    }

    fn render_frame(&self, host: &dyn ClientHost, event: &mut RenderFrameEvent) -> Flow {
        if host.mod_screen() == Some(MOD_SCREEN_ID) {
            let skip = self.with_state(|state| {
                state.settings.skip_world_render && state.screen_mode == ui::ScreenMode::Map
            });
            if skip {
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePreEvent) {
        self.with_state(|state| state.frame_pre(host));
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        self.with_state(|state| {
            render::minimap::draw_minimap(host, event.draw, state);
            render::world_markers::draw_world_waypoints(host, event.draw, state);
        });
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, _event: &mut SettingChangedEvent<'_>) {
        self.with_state(|state| state.refresh_settings(host));
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return;
        }
        self.with_state(|state| {
            ui::draw_screen(host, event.draw, state, event.screen.mouse);
        });
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return Flow::Continue;
        }
        let (mouse, button, modifiers) = (event.screen.mouse, event.button, event.modifiers);
        let flow =
            self.with_state(|state| ui::mouse_pressed(host, state, mouse, button, modifiers));
        if flow == Flow::Cancel {
            event.cancelled = true;
        }
        flow
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return Flow::Continue;
        }
        let (mouse, button, modifiers) = (event.screen.mouse, event.button, event.modifiers);
        let flow =
            self.with_state(|state| ui::mouse_released(host, state, mouse, button, modifiers));
        if flow == Flow::Cancel {
            event.cancelled = true;
        }
        flow
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return Flow::Continue;
        }
        let (delta, button, modifiers) = (event.delta, event.button, event.modifiers);
        let flow =
            self.with_state(|state| ui::mouse_dragged(host, state, delta, button, modifiers));
        if flow == Flow::Cancel {
            event.cancelled = true;
        }
        flow
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return Flow::Continue;
        }
        let (mouse, scroll, modifiers) = (event.screen.mouse, event.scroll, event.modifiers);
        let flow =
            self.with_state(|state| ui::mouse_scrolled(host, state, scroll, mouse, modifiers));
        if flow == Flow::Cancel {
            event.cancelled = true;
        }
        flow
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return Flow::Continue;
        }
        let (key, repeat, modifiers) = (event.key, event.repeat, event.modifiers);
        let flow = self.with_state(|state| ui::key_pressed(host, state, key, repeat, modifiers));
        if flow == Flow::Cancel {
            event.cancelled = true;
        }
        flow
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_SCREEN_ID) {
            return Flow::Continue;
        }
        let (c, modifiers) = (event.c, event.modifiers);
        let flow = self.with_state(|state| ui::char_typed(host, state, c, modifiers));
        if flow == Flow::Cancel {
            event.cancelled = true;
        }
        flow
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.id == MOD_SCREEN_ID {
            self.closed.store(true, Ordering::Release);
        }
    }
}
