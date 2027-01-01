//! `core/gui/modal/PopoverHost.java` and `ConfirmPopover.java`: a floating panel over the screen,
//! which takes all input while it is open.

use mod_api::ClientHost;

use crate::editor::Editor;
use crate::gfx::{self, Face, Ui, alpha, text_width};
use crate::picker::Picker;
use crate::screen::{Rect, Screen, label_in};
use crate::theme as th;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PopoverOutcome {
    Keep,
    Close,
    /// The reset confirmation's "Reset".
    Confirmed,
}

/// A popover's surface: the menu glass, near solid because Horizon cannot blur the panel under it.
pub fn surface(ui: &mut Ui, r: Rect, s: f32) {
    let radius = 14.0 * s;
    ui.shadow(r.x, r.y, r.w, r.h, radius, 10.0 * s, 1.4 * s, alpha(0, 0.20));
    ui.round(r.x, r.y, r.w, r.h, radius, alpha(th::MENU_TINT, 0.97));
    ui.outline(r.x, r.y, r.w, r.h, radius, 1.0 / ui.g, alpha(0, 0.14));
}

/// A panel of the given size in the middle of `panel`, kept on the screen.
pub fn centred(panel: Rect, w: f32, h: f32, screen: [f32; 2]) -> Rect {
    let x = (panel.cx() - w / 2.0).clamp(0.0, (screen[0] - w).max(0.0));
    let y = (panel.cy() - h / 2.0).clamp(0.0, (screen[1] - h).max(0.0));
    Rect::new(x.round(), y.round(), w.round(), h.round())
}

pub struct Confirm {
    message: String,
    label: &'static str,
    cancel: Rect,
    confirm: Rect,
    pressed: Option<bool>,
}

impl Confirm {
    pub fn new(message: String, label: &'static str) -> Confirm {
        Confirm { message, label, cancel: Rect::default(), confirm: Rect::default(), pressed: None }
    }

    fn draw(&mut self, ui: &mut Ui, panel: Rect, s: f32, mouse: [f32; 2]) {
        let size = 11.0 * s;
        let pad = 12.0 * s;
        let width = (190.0 * s).round();
        let lines = gfx::wrap(Face::Regular, &self.message, size, width - pad * 2.0);
        let line = 14.0 * s;
        let height = (pad * 2.0 + lines.len() as f32 * line + 8.0 * s + 20.0 * s).round();
        let screen = ui.size();
        let r = centred(panel, width, height, screen);
        ui.round(panel.x, panel.y, panel.w, panel.h, 18.0 * s, alpha(0, th::SCRIM_ALPHA));
        surface(ui, r, s);
        let mut y = r.y + pad;
        for text in &lines {
            ui.text(Face::Regular, text, r.x + pad, y + size, size, th::LABEL);
            y += line;
        }
        let gap = 8.0 * s;
        let w = (r.w - pad * 2.0 - gap) / 2.0;
        self.cancel = Rect::new(r.x + pad, r.bottom() - pad - 20.0 * s, w, 20.0 * s);
        self.confirm = Rect::new(self.cancel.right() + gap, self.cancel.y, w, 20.0 * s);
        for (rect, text, primary) in [(self.cancel, "Cancel", false), (self.confirm, self.label, true)] {
            let hover = rect.contains(mouse);
            let fill = if primary { gfx::mix(th::ACCENT, 0xFF00_0000, if hover { 0.12 } else { 0.0 }) } else { alpha(0, if hover { 0.14 } else { 0.08 }) };
            ui.round(rect.x, rect.y, rect.w, rect.h, rect.h / 2.0, fill);
            let color = if primary { 0xFFFF_FFFF } else { th::LABEL };
            let ts = (rect.h * 0.5).clamp(10.0 * s, 17.0 * s);
            label_in(ui, Face::Regular, text, rect, ts, color);
        }
        let _ = text_width;
    }
}

pub enum Popover {
    Confirm(Confirm),
    Picker(Box<Picker>),
    Editor(Box<Editor>),
}

impl Popover {
    /// Draws the popover; `false` once it has closed by itself.
    pub fn draw(&mut self, host: &dyn ClientHost, ui: &mut Ui, screen: &mut Screen, panel: Rect, s: f32, mouse: [f32; 2], dt: f32) -> bool {
        match self {
            Popover::Confirm(c) => c.draw(ui, panel, s, mouse),
            Popover::Picker(p) => p.draw(host, ui, screen, panel, s, mouse, dt),
            Popover::Editor(e) => e.draw(host, ui, screen, panel, s, mouse, dt),
        }
        true
    }

    pub fn mouse_pressed(&mut self, host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], button: i32) -> PopoverOutcome {
        if button != 0 && !matches!(self, Popover::Editor(_)) {
            return PopoverOutcome::Keep;
        }
        match self {
            Popover::Confirm(c) => {
                c.pressed = if c.cancel.contains(mouse) {
                    Some(false)
                } else if c.confirm.contains(mouse) {
                    Some(true)
                } else {
                    None
                };
                PopoverOutcome::Keep
            }
            Popover::Picker(p) => p.mouse_pressed(host, screen, mouse),
            Popover::Editor(e) => e.mouse_pressed(host, screen, mouse, button),
        }
    }

    pub fn mouse_released(&mut self, host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], button: i32) -> PopoverOutcome {
        match self {
            Popover::Confirm(c) => match c.pressed.take() {
                Some(false) if button == 0 && c.cancel.contains(mouse) => PopoverOutcome::Close,
                Some(true) if button == 0 && c.confirm.contains(mouse) => PopoverOutcome::Confirmed,
                _ => PopoverOutcome::Keep,
            },
            Popover::Picker(p) => {
                p.mouse_released(host, screen, mouse);
                PopoverOutcome::Keep
            }
            Popover::Editor(e) => {
                e.mouse_released(host, screen, mouse, button);
                PopoverOutcome::Keep
            }
        }
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2]) {
        match self {
            Popover::Confirm(_) => {}
            Popover::Picker(p) => p.mouse_dragged(mouse),
            Popover::Editor(e) => e.mouse_dragged(host, screen, mouse),
        }
    }

    pub fn mouse_scrolled(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2], vertical: f64) {
        match self {
            Popover::Confirm(_) => {}
            Popover::Picker(p) => p.mouse_scrolled(screen, vertical),
            Popover::Editor(e) => e.mouse_scrolled(screen, mouse, vertical),
        }
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, screen: &mut Screen, key: &str) -> PopoverOutcome {
        match self {
            Popover::Confirm(_) => {
                if key == "key.keyboard.escape" { PopoverOutcome::Close } else { PopoverOutcome::Keep }
            }
            Popover::Picker(p) => p.key_pressed(key),
            Popover::Editor(e) => e.key_pressed(host, screen, key),
        }
    }

    pub fn char_typed(&mut self, _host: &dyn ClientHost, screen: &mut Screen, c: char) {
        match self {
            Popover::Confirm(_) => {}
            Popover::Picker(p) => p.char_typed(c),
            Popover::Editor(e) => e.char_typed(screen, c),
        }
    }
}
