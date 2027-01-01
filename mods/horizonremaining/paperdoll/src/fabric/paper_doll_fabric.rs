// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of
// the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// PaperDollFabric.java and PaperDollFabricClient.java: the loader entry points
// (`ModConstructor.construct(PaperDoll.MOD_ID, PaperDoll::new)` and
// `ClientModConstructor.construct(PaperDoll.MOD_ID, PaperDollClient::new)`). Horizon's entry point is the
// mod's `Hooks` impl; each Puzzles Lib registration becomes the hook it maps to.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use std::cell::RefCell;

use configscreen::{ConfigScreen, ModScreen, Server};
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, GuiLayerDrawEvent, Hooks, RegisterGuiLayersEvent, Registrar,
    RegistrationContext, RenderFramePreEvent, SettingSpec,
};

use crate::client::handler::paper_doll_handler;
use crate::client::paper_doll_client;
use crate::paper_doll::{self, CONFIG, MOD_ID};

thread_local! {
    static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(MOD_ID)) };
}

pub fn opened_from_mods_page() {
    configscreen::opened_from_mods_page(&SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    configscreen::take_opened_from_mods_page(&SCREEN)
}

/// Mod Menu's config screen factory: `new FabricConfigurationScreen(MOD_ID, parent)`. The mod has a client
/// config only, so the server state is never asked for.
fn create_screen(_host: &dyn ClientHost) -> ConfigScreen {
    ConfigScreen::new(&CONFIG, "Paper Doll", Server::NotLoaded)
}

fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen)) -> Flow {
    configscreen::input(&SCREEN, host, create_screen, f)
}

#[derive(Default)]
struct PaperDollFabric;

static TRANSLATIONS_SET: AtomicBool = AtomicBool::new(false);

/// This frame's `DeltaTracker.getGameTimeDeltaPartialTick(false)`, as `RenderFrameEvent.Pre` gives it.
static GAME_TIME_DELTA_PARTIAL_TICK: Mutex<f32> = Mutex::new(1.0);

#[mod_api::horizon_mod]
impl Hooks for PaperDollFabric {
    /// `ConfigHolder.builder(MOD_ID).client(ClientConfig.class)`.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        CONFIG.register(r);
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = SettingSpec::toggle("config_screen", "paperdoll.config.config_screen", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[{MOD_ID}] config button refused: {e}");
        }
    }

    /// `PaperDollClient.onRegisterGuiLayers`.
    fn register_gui_layers(&self, _context: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        paper_doll_client::on_register_gui_layers(event.layers);
    }

    /// `ClientTickEvents.END` (`PaperDollClient.registerEventHandlers`).
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if !TRANSLATIONS_SET.swap(true, Ordering::Relaxed) {
            let _ = host.set_translations("en_us", &CONFIG.translations());
        }
        CONFIG.sync(&*host);
        paper_doll_handler::on_end_client_tick(host);
    }

    /// The frame's `DeltaTracker`.
    fn render_frame_pre(&self, _host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        *GAME_TIME_DELTA_PARTIAL_TICK.lock().unwrap() = event.world_partial_tick;
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        // A changed config whose screen closed: `ModConfigSpec.save()`, then the screen goes.
        configscreen::apply(&SCREEN, host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        configscreen::render(&SCREEN, host, event, create_screen);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_released())
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        input(host, |s| s.mouse_scrolled(x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        configscreen::closed(&SCREEN);
    }

    /// The `paper_doll` layer: `PaperDollHandler::extractPaperDoll`.
    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer == paper_doll::id("paper_doll") {
            let partial_tick = *GAME_TIME_DELTA_PARTIAL_TICK.lock().unwrap();
            paper_doll_handler::extract_paper_doll(event.draw, host, partial_tick);
        }
    }
}
