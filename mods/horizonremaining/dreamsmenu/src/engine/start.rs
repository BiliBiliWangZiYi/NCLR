// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Before the game exists Horizon shows its plain title, which no mod can draw a scene behind.
//! The loading screen stays over it until the scene can be there.
use super::Loading;
use crate::game::native_hooks::render_frame_pre::fnr_dreams_monitor as monitor;
use horizon_client::title::Mode;
use winit::{event::WindowEvent, keyboard::{KeyCode, PhysicalKey}};

/// Whether the plain title itself would be seen.
pub fn hides(loading: &Loading) -> bool {
    let menu = &loading.menu;
    let main = menu.title.as_ref().is_some_and(|t| matches!(t.mode, Mode::Main));
    loading.gui.is_some() && main && menu.pending.is_none() && menu.win.is_none() && !menu.options_open
}

/// Before the menu hears of an event. True if it must not: nothing under the loading screen can be pressed.
pub fn event(loading: &Loading, event: &WindowEvent) -> bool {
    if let WindowEvent::CursorMoved { position, .. } = event {
        monitor::set_pointer(*position);
    }
    hides(loading)
        && match event {
            WindowEvent::KeyboardInput { event, .. } => event.physical_key != PhysicalKey::Code(KeyCode::F11),
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::Touch(_) => true,
            _ => false,
        }
}
