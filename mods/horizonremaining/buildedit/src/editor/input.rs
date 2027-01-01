//! The game's screen events as egui's.
use egui::{Event, Key, Modifiers, PointerButton, pos2};
use std::time::{Duration, Instant};

/// The bits of the game's `modifiers`. Ctrl and Cmd both count as egui's "command".
pub fn modifiers(bits: i64) -> Modifiers {
    let (shift, ctrl, alt, logo) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
    Modifiers { alt, ctrl, shift, mac_cmd: cfg!(target_os = "macos") && logo, command: ctrl || logo }
}
pub fn button(n: i64) -> Option<PointerButton> {
    Some(match n {
        0 => PointerButton::Primary,
        1 => PointerButton::Secondary,
        2 => PointerButton::Middle,
        3 => PointerButton::Extra1,
        4 => PointerButton::Extra2,
        _ => return None,
    })
}
pub fn button_name(b: PointerButton) -> &'static str {
    match b {
        PointerButton::Primary => "mouse.left",
        PointerButton::Secondary => "mouse.right",
        PointerButton::Middle => "mouse.middle",
        PointerButton::Extra1 => "mouse.4",
        PointerButton::Extra2 => "mouse.5",
    }
}
/// `a` (the game's `key.keyboard.a`) as egui's key.
pub fn key(name: &str) -> Option<Key> {
    Some(match name {
        "enter" | "keypad.enter" => Key::Enter,
        "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "insert" => Key::Insert,
        "space" => Key::Space,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "home" => Key::Home,
        "end" => Key::End,
        "page.up" => Key::PageUp,
        "page.down" => Key::PageDown,
        "minus" => Key::Minus,
        "equal" => Key::Equals,
        "comma" => Key::Comma,
        "period" => Key::Period,
        "slash" => Key::Slash,
        "left.bracket" => Key::OpenBracket,
        "right.bracket" => Key::CloseBracket,
        "backslash" => Key::Backslash,
        "semicolon" => Key::Semicolon,
        "apostrophe" => Key::Quote,
        "grave.accent" => Key::Backtick,
        _ => return Key::from_name(&name.to_uppercase()),
    })
}

/// These move and resize things: held down, they go on.
const STEPS: [&str; 6] = ["up", "down", "left", "right", "page.up", "page.down"];
const FIRST: Duration = Duration::from_millis(320);
const NEXT: Duration = Duration::from_millis(45);

/// Events since the last frame, positions in egui points.
#[derive(Default)]
pub struct Input {
    pub events: Vec<Event>,
    /// Keys and buttons held, by the names of `keys.rs`.
    pub held: std::collections::HashSet<String>,
    /// Pressed since the last frame.
    pub pressed: Vec<(String, Modifiers)>,
    /// Pressed before the frame that is drawn now, for the keybind window.
    pub now: Vec<(String, Modifiers)>,
    /// The arrow or page key held down and when it steps again.
    again: Option<(String, Instant)>,
    /// Scrolled since the last frame, lines up.
    pub scrolled: f32,
    pub modifiers: Modifiers,
}
impl Input {
    pub fn mouse(&mut self, at: [f32; 2], n: i64, pressed: bool, bits: i64) {
        self.modifiers = modifiers(bits);
        let Some(button) = button(n) else { return };
        self.press(button_name(button), pressed);
        self.events.push(Event::PointerMoved(pos2(at[0], at[1])));
        self.events.push(Event::PointerButton { pos: pos2(at[0], at[1]), button, pressed, modifiers: self.modifiers });
    }
    /// Presses a held arrow or page key again, at the same pace on every system.
    pub fn step(&mut self, now: Instant) {
        let Some((key, at)) = &mut self.again else { return };
        if !self.held.contains(key) {
            self.again = None;
        } else if now >= *at {
            *at = now + NEXT;
            self.pressed.push((key.clone(), self.modifiers));
        }
    }
    /// Ends the repeats of a held key.
    pub fn rest(&mut self) {
        self.again = None;
    }
    /// Whether it was down already.
    fn press(&mut self, name: &str, pressed: bool) -> bool {
        if !pressed {
            self.held.remove(name);
            return false;
        }
        let repeat = !self.held.insert(name.to_owned());
        if !repeat {
            self.pressed.push((name.to_owned(), self.modifiers));
            self.again = STEPS.contains(&name).then(|| (name.to_owned(), Instant::now() + FIRST));
        }
        repeat
    }
    pub fn scroll(&mut self, by: [f32; 2]) {
        self.scrolled += by[1];
        self.events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(by[0], by[1]),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: self.modifiers,
        });
    }
    pub fn key(&mut self, name: &str, pressed: bool, bits: i64, paste: impl FnOnce() -> Option<String>) {
        self.modifiers = modifiers(bits);
        let name = name.strip_prefix("key.keyboard.").unwrap_or(name);
        let repeat = self.press(name, pressed);
        // Whether the bits of a modifier's own press and release count it already is up to the system.
        let down = |a: &str, b: &str| self.held.contains(a) || self.held.contains(b);
        match name {
            "left.shift" | "right.shift" => self.modifiers.shift = down("left.shift", "right.shift"),
            "left.alt" | "right.alt" => self.modifiers.alt = down("left.alt", "right.alt"),
            _ => {}
        }
        let Some(key) = key(name) else { return };
        if pressed && self.modifiers.command {
            match key {
                Key::C => self.events.push(Event::Copy),
                Key::X => self.events.push(Event::Cut),
                Key::V => self.events.extend(paste().map(Event::Paste)),
                _ => {}
            }
        }
        self.events.push(Event::Key { key, physical_key: None, pressed, repeat, modifiers: self.modifiers });
    }
    pub fn text(&mut self, c: char) {
        if !c.is_control() && !self.modifiers.command {
            self.events.push(Event::Text(c.to_string()));
        }
    }
    pub fn down(&self, key: &str) -> bool {
        self.held.contains(key.strip_prefix("key.keyboard.").unwrap_or(key))
    }
}
impl Input {
    pub fn moved(&mut self, at: [f32; 2]) {
        self.events.push(Event::PointerMoved(pos2(at[0], at[1])));
    }
    /// The events of the next frame: at most one press or release each, so that a click whose
    /// both halves came between two frames is still seen as two.
    pub fn take(&mut self) -> Vec<Event> {
        let mut n = self.events.iter().position(|e| matches!(e, Event::PointerButton { .. })).map_or(self.events.len(), |n| n + 1);
        // Moves before a release (beside the one that belongs to it) are a drag: seen first.
        if matches!(self.events.get(n.wrapping_sub(1)), Some(Event::PointerButton { pressed: false, .. })) && n > 2 && self.events[..n - 2].iter().any(|e| matches!(e, Event::PointerMoved(_))) {
            n -= 2;
        }
        self.events.drain(..n).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_arrows_go_on_and_other_keys_do_not() {
        let mut i = Input::default();
        i.key("key.keyboard.up", true, 0, || None);
        i.key("key.keyboard.g", true, 0, || None);
        assert_eq!(std::mem::take(&mut i.pressed).len(), 2);
        i.key("key.keyboard.up", true, 0, || None);
        i.step(Instant::now());
        assert!(i.pressed.is_empty(), "the system's own repeats do not count");
        i.key("key.keyboard.up", false, 0, || None);
        i.key("key.keyboard.up", true, 0, || None);
        i.pressed.clear();
        let later = Instant::now() + FIRST + NEXT;
        (0..10).for_each(|n| i.step(later + NEXT * n));
        assert_eq!(i.pressed.iter().filter(|p| p.0 == "up").count(), 10);
        i.key("key.keyboard.up", false, 0, || None);
        i.pressed.clear();
        i.step(later + FIRST * 9);
        assert!(i.pressed.is_empty());
    }
}
