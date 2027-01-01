//! Mob Numerical Indicator for Horizon: 2.2.0 (CC0-1.0) by Armaninyow, translated.
//!
//! | Java | Rust |
//! | --- | --- |
//! | `config/ModConfig` | `src/config.rs` |
//! | `config/ModConfigScreen`, `ModMenuIntegration` | `src/gui.rs` (YACL, `src/yacl`) |
//! | `renderer/*`, the four mixins | `src/mixin/game.rs` |

pub mod config;
pub mod gui;

use mod_api::{self, ClientHost, ClientTickPostEvent, Flow, Hooks};

pub use gui::{opened_from_mods_page, take_opened_from_mods_page};

pub const MODID: &str = "mobnumericalindicator";

#[derive(Default)]
struct MobNumericalIndicator;

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> yacl::gfx::MouseEvent {
    yacl::gfx::MouseEvent { x: at[0] as f64, y: at[1] as f64, button: button.max(0) as u32, modifiers }
}

#[mod_api::horizon_mod]
impl Hooks for MobNumericalIndicator {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        gui::register(r);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        config::load(host);
        gui::tick(&*host);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        gui::close_if_done(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        gui::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.mouse_clicked(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.mouse_released(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [horizontal, vertical]) = (e.screen.mouse, e.scroll);
        gui::input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, horizontal as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        gui::closed();
    }
}
