//! Unofficial Horizon port of Controlling 26.3.4 (MIT, Jaredlll08), with Searchables 1.0.3.

use std::cell::RefCell;

use mod_api::{ClientHost, Flow, Hooks};

mod gfx;
mod screen;
mod widgets;

use gfx::MouseEvent;
pub use screen::KEYS;
use screen::{Names, Screen};

pub const MODID: &str = "controlling";

#[derive(Default)]
struct State {
    names: Names,
    screen: Option<Screen>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

/// The key binds screen is opening.
pub fn opened(names: Names) {
    STATE.with_borrow_mut(|s| *s = State { names, screen: None });
}

pub fn closed() {
    let _ = STATE.try_with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            s.screen = None;
        }
    });
}

/// Runs `f` on the screen while it is the one open.
fn with_screen(host: &dyn ClientHost, f: impl FnOnce(&mut Screen)) -> Flow {
    if host.mod_screen() != Some(MODID) {
        return Flow::Continue;
    }
    STATE.with_borrow_mut(|s| {
        let names = &s.names;
        f(s.screen.get_or_insert_with(|| Screen::new(host, names.clone())));
    });
    Flow::Cancel
}

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

#[derive(Default)]
struct Controlling;

#[mod_api::horizon_mod]
impl Hooks for Controlling {
    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        let (changes, done) = STATE.with_borrow_mut(|s| {
            s.screen.as_mut().map_or((Vec::new(), false), |screen| (std::mem::take(&mut screen.changes), screen.done))
        });
        for change in changes {
            // `Options.setKey`; the game saves and applies it.
            host.set_keybind(&change.owner, &change.id, &change.key, change.modifiers);
        }
        if done {
            host.mod_screen_close(MODID);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        let at = event.screen.mouse;
        with_screen(host, |s| s.render(host, event.draw, at));
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        with_screen(host, |s| s.mouse_clicked(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        with_screen(host, Screen::mouse_released)
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        with_screen(host, |s| s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        with_screen(host, |s| s.mouse_scrolled(f64::from(x), f64::from(y), f64::from(vertical)))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        with_screen(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        with_screen(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        closed();
    }
}
