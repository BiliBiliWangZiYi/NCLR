//! Holds a mod's Cloth screen while its Horizon mod screen is open, and hands it the screen hooks.
//! Stands where `Minecraft.setScreen(builder.build())` does in Java.
//!
//! The mod keeps one [`ModScreen`] in a `thread_local!` `RefCell`, forwards the hooks to it, and
//! takes two mixins for the Config button on the Mods page.

use std::cell::RefCell;
use std::thread::LocalKey;

use mod_api::{ClientHost, Flow, ScreenRenderPostEvent};

use crate::gfx::MouseEvent;
use crate::screen::ClothScreen;

pub struct ModScreen {
    id: &'static str,
    screen: Option<ClothScreen>,
    from_mods_page: bool,
}

pub type Slot = LocalKey<RefCell<ModScreen>>;

impl ModScreen {
    pub const fn new(id: &'static str) -> Self {
        ModScreen { id, screen: None, from_mods_page: false }
    }
}

/// The Config button on the Mods page opened the screen: closing it goes back there.
pub fn opened_from_mods_page(slot: &'static Slot) {
    slot.with_borrow_mut(|m| m.from_mods_page = true);
}

pub fn take_opened_from_mods_page(slot: &'static Slot) -> bool {
    slot.with_borrow_mut(|m| std::mem::take(&mut m.from_mods_page))
}

/// Runs `f` on the open screen, built by `make` when first asked for. `None` when the mod's screen
/// is not the one open.
fn with_screen<R>(
    slot: &'static Slot,
    host: &dyn ClientHost,
    make: fn(&dyn ClientHost) -> ClothScreen,
    f: impl FnOnce(&mut ClothScreen) -> R,
) -> Option<R> {
    let id = slot.with_borrow(|m| m.id);
    if host.mod_screen() != Some(id) {
        return None;
    }
    slot.with_borrow_mut(|m| Some(f(m.screen.get_or_insert_with(|| make(host)))))
}

/// `screen_render_post`.
pub fn render(
    slot: &'static Slot,
    host: &dyn ClientHost,
    event: &mut ScreenRenderPostEvent<'_>,
    make: fn(&dyn ClientHost) -> ClothScreen,
) {
    let mouse = event.screen.mouse;
    let in_world = host.local_player().is_some();
    with_screen(slot, host, make, |s| {
        let ticks = event.draw.game_time_delta_ticks();
        s.render(host, event.draw, mouse, ticks, in_world);
    });
}

/// An input hook: the game never acts on the input while the screen is open.
pub fn input(
    slot: &'static Slot,
    host: &dyn ClientHost,
    make: fn(&dyn ClientHost) -> ClothScreen,
    f: impl FnOnce(&mut ClothScreen),
) -> Flow {
    match with_screen(slot, host, make, f) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

pub fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

/// A hook that may write (`render_frame_post`): does a pending Save and closes a finished screen.
pub fn apply(slot: &'static Slot, host: &mut dyn ClientHost) {
    let (id, closed) = slot.with_borrow_mut(|m| {
        let closed = m.screen.as_mut().is_some_and(|s| {
            s.apply(&mut *host);
            s.is_closed()
        });
        if closed {
            m.screen = None;
        }
        (m.id, closed)
    });
    if closed {
        host.mod_screen_close(id);
    }
}

/// `screen_closing`: the game closed the mod's screen, so the next one starts anew.
pub fn closed(slot: &'static Slot) {
    let _ = slot.try_with(|s| {
        if let Ok(mut m) = s.try_borrow_mut() {
            m.screen = None;
            m.from_mods_page = false;
        }
    });
}

/// Runs `f` on the open screen, if there is one.
pub fn with_open(slot: &'static Slot, f: impl FnOnce(&mut ClothScreen)) {
    slot.with_borrow_mut(|m| {
        if let Some(s) = &mut m.screen {
            f(s);
        }
    });
}
