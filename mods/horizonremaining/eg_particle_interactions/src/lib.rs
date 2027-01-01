//! Particle Interactions (`ParticleInteractionsMod`) on Horizon. The mod crate holds the data, the
//! configuration and what the mixins below the game crate hand up; `game/` runs inside the game.

pub mod bridge;
pub mod config;
pub mod data;
mod gui;
/// The parsers' `serde_json`: the game crate has another copy of the library.
pub use serde_json;
pub use gui::{opened_from_mods_page, take_opened_from_mods_page};

use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{BlockAnimateTickEvent, ClientHost, ClientTickPostEvent, Flow, Hooks};

pub const MODID: &str = "eg_particle_interactions";

static LOADED: AtomicBool = AtomicBool::new(false);

fn init(host: &mut dyn ClientHost) {
    if !LOADED.swap(true, Ordering::Relaxed) {
        config::load(host);
    }
}

/// Java's `String.formatted` with the one argument repeated: `%s`, `%1$s` and `%%`.
fn java_format_strings(format: &str, value: &str) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('s') {
            out.push_str(value);
            rest = after;
        } else if digits > 0 && rest[digits..].starts_with("$s") {
            out.push_str(value);
            rest = &rest[digits + 2..];
        } else {
            out.push('%');
        }
    }
    out.push_str(rest);
    out
}

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> yacl::gfx::MouseEvent {
    yacl::gfx::MouseEvent { x: at[0] as f64, y: at[1] as f64, button: button.max(0) as u32, modifiers }
}

#[derive(Default)]
struct ParticleInteractions;

#[mod_api::horizon_mod]
impl Hooks for ParticleInteractions {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        gui::register(r);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        init(host);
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

    // Only makes Horizon collect the animate picks `src/mixin/animate.rs` hooks.
    fn block_animate_tick(&self, _host: &mut dyn ClientHost, _event: &mut BlockAnimateTickEvent<'_>) {}
}
