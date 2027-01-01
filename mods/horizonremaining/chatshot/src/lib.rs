//! ChatShot 1.0.11 by DeDiamondPro, ported to Horizon from its Java source
//! (https://github.com/DeDiamondPro/ChatShot).

pub mod config;
pub mod copy;
pub mod gui;
pub mod raster;

use std::sync::Mutex;
use std::time::Instant;

use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Registrar, RegistrationContext, RenderFramePostEvent, ScreenRenderPostEvent,
};

pub use config::Config;

pub const MOD_ID: &str = "chatshot";

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
/// `ChatScreenMixin.mouseClicked`: the left button went down since the chat was last drawn.
static CLICKED: Mutex<Option<(Instant, Click)>> = Mutex::new(None);
/// The message whose copy button was under the mouse when the chat was last drawn.
static HOVERED: Mutex<Option<(Instant, String)>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
pub struct Click {
    pub shift: bool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn config() -> Config {
    lock(&CONFIG).get_or_insert_with(config::load).clone()
}

pub fn set_config(new: Config) {
    config::save(&new);
    *lock(&CONFIG) = Some(new);
}

/// The click, if one is waiting; each draw of the chat forgets it.
pub fn take_click() -> Option<Click> {
    lock(&CLICKED).take().filter(|(at, _)| at.elapsed().as_millis() < 500).map(|(_, click)| click)
}

pub fn set_hovered(message: Option<String>) {
    *lock(&HOVERED) = message.map(|m| (Instant::now(), m));
}

/// `ChatCopyUtil.copy`'s choice between the two actions.
pub fn action(config: &Config, shift: bool) -> &'static str {
    if shift { config.shift_click_action } else { config.click_action }
}

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> yacl::gfx::MouseEvent {
    yacl::gfx::MouseEvent { x: at[0] as f64, y: at[1] as f64, button: button.max(0) as u32, modifiers }
}

#[derive(Default)]
struct ChatShot;

#[mod_api::horizon_mod]
impl mod_api::Hooks for ChatShot {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        config();
        gui::register(r);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        gui::tick(host);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        gui::frame(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        gui::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if e.button == 0 && host.mod_screen().is_none() {
            let shift = e.modifiers & 1 != 0;
            // `copyString` runs here: the game lets a mod write the clipboard only while it
            // handles the player's own input, not while it draws.
            // Only one seen by a draw just now: the chat may have closed since.
            let hovered = lock(&HOVERED).clone().filter(|(at, _)| at.elapsed().as_millis() < 250);
            if let Some((_, message)) = hovered
                && action(&config(), shift) == config::TEXT
            {
                let _ = copy::without_formatting(&message);
            }
            *lock(&CLICKED) = Some((Instant::now(), Click { shift }));
        }
        gui::input(host, |s| {
            s.mouse_clicked(host, &mouse(e.screen.mouse, e.button, e.modifiers));
        })
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.mouse_released(host, &mouse(e.screen.mouse, e.button, e.modifiers));
        })
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers));
        })
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [horizontal, vertical]) = (e.screen.mouse, e.scroll);
        gui::input(host, |s| {
            s.mouse_scrolled(host, x as f64, y as f64, horizontal as f64, vertical as f64);
        })
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.key_pressed(host, e.key, e.modifiers);
        })
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.char_typed(host, e.c);
        })
    }
}
