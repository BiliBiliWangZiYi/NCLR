//! Unified key codes (`platform/Keys.kt` + `modern/KeyMap.kt`): config stores LWJGL 2 codes
//! so hotkey settings match upstream across versions. Horizon passes Minecraft key names
//! (`key.keyboard.m`) plus GLFW `raw_code`, which we convert to LWJGL 2 codes.

use std::collections::HashMap;
use std::sync::OnceLock;

pub const NONE: i32 = 0;
pub const ESCAPE: i32 = 1;
pub const BACK: i32 = 14;
pub const TAB: i32 = 15;
pub const RETURN: i32 = 28;
pub const LCONTROL: i32 = 29;
pub const A: i32 = 30;
pub const C: i32 = 46;
pub const F: i32 = 33;
pub const L: i32 = 38;
pub const V: i32 = 47;
pub const X: i32 = 45;
pub const Z: i32 = 52;
pub const M: i32 = 50;
pub const SPACE: i32 = 57;
pub const UP: i32 = 200;
pub const DOWN: i32 = 208;
pub const HOME: i32 = 199;
pub const PRIOR: i32 = 201;
pub const LEFT: i32 = 203;
pub const RIGHT: i32 = 205;
pub const END: i32 = 207;
pub const NEXT: i32 = 209;
pub const INSERT: i32 = 210;
pub const DELETE: i32 = 211;
pub const NUMPADENTER: i32 = 156;

pub const MOUSE_LEFT: i32 = -100;

pub fn mouse(button: i32) -> i32 { button - 100 }

pub fn is_allowed_char(c: char) -> bool { c != '§' && c >= ' ' && c != '\u{007f}' }

fn names() -> &'static HashMap<i32, String> {
    static MAP: OnceLock<HashMap<i32, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert(1, "ESCAPE".to_owned());
        for (i, c) in "1234567890".chars().enumerate() {
            m.insert((2 + i) as i32, c.to_string());
        }
        let fixed = [
            (12, "MINUS"), (13, "EQUALS"), (14, "BACK"), (15, "TAB"),
            (26, "LBRACKET"), (27, "RBRACKET"), (28, "RETURN"), (29, "LCONTROL"),
            (39, "SEMICOLON"), (40, "APOSTROPHE"), (41, "GRAVE"), (42, "LSHIFT"), (43, "BACKSLASH"),
            (51, "COMMA"), (52, "PERIOD"), (53, "SLASH"), (54, "RSHIFT"), (55, "MULTIPLY"),
            (56, "LMENU"), (57, "SPACE"), (58, "CAPITAL"), (69, "NUMLOCK"), (70, "SCROLL"),
            (74, "SUBTRACT"), (78, "ADD"), (83, "DECIMAL"), (87, "F11"), (88, "F12"),
            (156, "NUMPADENTER"), (157, "RCONTROL"), (181, "DIVIDE"), (183, "SYSRQ"), (184, "RMENU"),
            (197, "PAUSE"), (199, "HOME"), (200, "UP"), (201, "PRIOR"), (203, "LEFT"), (205, "RIGHT"),
            (207, "END"), (208, "DOWN"), (209, "NEXT"), (210, "INSERT"), (211, "DELETE"),
            (219, "LMETA"), (220, "RMETA"), (221, "APPS"),
        ];
        for (k, v) in fixed {
            m.insert(k, v.to_owned());
        }
        for (i, c) in "QWERTYUIOP".chars().enumerate() { m.insert((16 + i) as i32, c.to_string()); }
        for (i, c) in "ASDFGHJKL".chars().enumerate() { m.insert((30 + i) as i32, c.to_string()); }
        for (i, c) in "ZXCVBNM".chars().enumerate() { m.insert((44 + i) as i32, c.to_string()); }
        for i in 1..=10 { m.insert(58 + i, format!("F{i}")); }
        let numpad = [(71, 7), (72, 8), (73, 9), (75, 4), (76, 5), (77, 6), (79, 1), (80, 2), (81, 3), (82, 0)];
        for (k, d) in numpad { m.insert(k, format!("NUMPAD{d}")); }
        for i in 13..=18 { m.insert(100 + (i - 13), format!("F{i}")); }
        m
    })
}

pub fn name(key: i32) -> String {
    if key == 0 {
        return "None".to_owned();
    }
    if (-100..-1).contains(&key) {
        return format!("Mouse {}", key + 101);
    }
    if key == -1 {
        return "Mouse 100".to_owned();
    }
    names().get(&key).cloned().unwrap_or_else(|| format!("Key {key}"))
}

pub fn to_glfw(lwjgl2: i32) -> Option<i32> {
    // GLFW constants
    const ESC: i32 = 256;
    let mut map: Vec<(i32, i32)> = vec![
        (1, ESC), (11, 48), (12, 45), (13, 61), (14, 259), (15, 258),
        (26, 91), (27, 93), (28, 257), (29, 341),
        (39, 59), (40, 39), (41, 96), (42, 340), (43, 92),
        (51, 44), (52, 46), (53, 47), (54, 344), (55, 332), (56, 342), (57, 32), (58, 280),
        (69, 282), (70, 281), (74, 333), (78, 334), (83, 330), (87, 300), (88, 301),
        (141, 336), (156, 335), (157, 345), (181, 331), (183, 283), (184, 346), (197, 284),
        (199, 268), (200, 265), (201, 266), (203, 263), (205, 262), (207, 269), (208, 264), (209, 267),
        (210, 260), (211, 261), (219, 343), (220, 347), (221, 348),
    ];
    for i in 0..9 { map.push((2 + i, 49 + i)); }
    for (i, ch) in b"QWERTYUIOP".iter().enumerate() { map.push((16 + i as i32, (ch - b'A') as i32 + 65)); }
    for (i, ch) in b"ASDFGHJKL".iter().enumerate() { map.push((30 + i as i32, (ch - b'A') as i32 + 65)); }
    for (i, ch) in b"ZXCVBNM".iter().enumerate() { map.push((44 + i as i32, (ch - b'A') as i32 + 65)); }
    for i in 0..10 { map.push((59 + i, 290 + i)); }
    for (l, g) in [(71, 327), (72, 328), (73, 329), (74, 333), (75, 324), (76, 325), (77, 326), (78, 334), (79, 321), (80, 322), (81, 323), (82, 320), (83, 330)] { map.push((l, g)); }
    for i in 0..6 { map.push((100 + i, 302 + i)); }
    map.push((113, 308));
    map.into_iter().find(|(l, _)| *l == lwjgl2).map(|(_, g)| g)
}

pub fn from_glfw(glfw: i32) -> i32 {
    if (49..=57).contains(&glfw) {
        // GLFW 1..9 -> 49..57 -> lwjgl2 2..10
        return glfw - 49 + 2;
    }
    for code in 1..=230 {
        if to_glfw(code) == Some(glfw) {
            return code;
        }
    }
    0
}

/// Converts a Minecraft `InputConstants` key identifier (`key.keyboard.*` or `key.mouse.*`)
/// into the unified LWJGL 2 code, falling back to `raw_code` (GLFW keycode) if needed.
pub fn from_minecraft_key(key: &str, raw_code: u32) -> i32 {
    if let Some(rest) = key.strip_prefix("key.mouse.") {
        if let Some(n) = rest.strip_prefix("button.").and_then(|s| s.parse::<i32>().ok()) {
            // Minecraft mouse button number (0-based or 1-based depending on version)
            let btn = if n <= 4 { n } else { n - 1 };
            return mouse(btn);
        }
        let b = match rest {
            "left" => 0,
            "right" => 1,
            "middle" => 2,
            _ => {
                let tail: i32 = rest.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(1);
                if tail <= 3 { tail - 1 } else { tail }
            }
        };
        return mouse(b);
    }
    if let Some(g) = mc_suffix_to_glfw(key.strip_prefix("key.keyboard.").unwrap_or(key)) {
        return from_glfw(g);
    }
    if raw_code >= 32 && raw_code <= 348 {
        return from_glfw(raw_code as i32);
    }
    0
}

fn mc_suffix_to_glfw(suffix: &str) -> Option<i32> {
    let clean: String = suffix.chars().filter(|c| *c != '.' && *c != '_').collect::<String>().to_ascii_lowercase();
    if clean.len() == 1 {
        let b = clean.as_bytes()[0];
        if b.is_ascii_alphabetic() {
            return Some((b.to_ascii_uppercase() - b'A') as i32 + 65);
        }
        if b.is_ascii_digit() {
            return Some(if b == b'0' { 48 } else { 48 + (b - b'0') } as i32);
        }
    }
    let gl = match clean.as_str() {
        "escape" => 256, "enter" | "return" => 257, "tab" => 258, "backspace" | "back" => 259,
        "insert" => 260, "delete" => 261, "right" => 262, "left" => 263, "down" => 264, "up" => 265,
        "pageup" | "prior" => 266, "pagedown" | "next" => 267, "home" => 268, "end" => 269,
        "capslock" | "capital" => 280, "scrolllock" | "scroll" => 281, "numlock" => 282,
        "printscreen" | "sysrq" => 283, "pause" => 284,
        "space" => 32, "minus" => 45, "equals" | "equal" => 61, "leftbracket" | "lbracket" => 91,
        "rightbracket" | "rbracket" => 93, "backslash" => 92, "semicolon" => 59, "apostrophe" | "quote" => 39,
        "grave" | "graveaccent" | "backquote" => 96, "comma" => 44, "period" => 46, "slash" => 47,
        "leftshift" | "lshift" => 340, "rightshift" | "rshift" => 344,
        "leftcontrol" | "lcontrol" | "leftctrl" => 341, "rightcontrol" | "rcontrol" | "rightctrl" => 345,
        "leftalt" | "lmenu" | "leftmenu" => 342, "rightalt" | "rmenu" | "rightmenu" => 346,
        "leftsuper" | "lmeta" | "leftmeta" | "leftwin" => 343, "rightsuper" | "rmeta" | "rightmeta" | "rightwin" => 347,
        "kp0" | "keypad0" | "numpad0" => 320, "kp1" | "keypad1" | "numpad1" => 321, "kp2" | "keypad2" | "numpad2" => 322,
        "kp3" | "keypad3" | "numpad3" => 323, "kp4" | "keypad4" | "numpad4" => 324, "kp5" | "keypad5" | "numpad5" => 325,
        "kp6" | "keypad6" | "numpad6" => 326, "kp7" | "keypad7" | "numpad7" => 327, "kp8" | "keypad8" | "numpad8" => 328,
        "kp9" | "keypad9" | "numpad9" => 329, "kpdecimal" | "keypaddecimal" | "numpaddecimal" => 330,
        "kpdivide" | "keypaddivide" => 331, "kpmultiply" | "keypadmultiply" => 332,
        "kpsubtract" | "keypadsubtract" => 333, "kpadd" | "keypadadd" => 334,
        "kpenter" | "keypadenter" | "keypadreturn" => 335, "kpequal" | "keypadequals" => 336,
        _ if clean.starts_with('f') && clean[1..].chars().all(|c| c.is_ascii_digit()) => {
            let n: i32 = clean[1..].parse().ok()?;
            if (1..=25).contains(&n) { 290 + (n - 1) } else { return None; }
        }
        _ => return None,
    };
    Some(gl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keymap_roundtrips_m_letter() {
        // Keys.M = 50 -> GLFW_KEY_M = 77 -> back to 50
        assert_eq!(to_glfw(50), Some(77));
        assert_eq!(from_glfw(77), 50);
        assert_eq!(from_minecraft_key("key.keyboard.m", 77), 50);
    }

    #[test]
    fn special_keys_map_to_lwjgl2() {
        assert_eq!(from_minecraft_key("key.keyboard.escape", 256), ESCAPE);
        assert_eq!(from_minecraft_key("key.keyboard.backspace", 259), BACK);
        assert_eq!(from_minecraft_key("key.keyboard.keypad.enter", 335), NUMPADENTER);
        assert_eq!(from_minecraft_key("key.keyboard.page.up", 266), PRIOR);
        assert_eq!(from_minecraft_key("key.keyboard.space", 32), SPACE);
    }

    #[test]
    fn mouse_buttons_use_negative_codes() {
        assert_eq!(from_minecraft_key("key.mouse.left", 0), -100);
        assert_eq!(from_minecraft_key("key.mouse.right", 1), -99);
        assert_eq!(from_minecraft_key("key.mouse.middle", 2), -98);
        assert_eq!(name(-100), "Mouse 1");
    }

    #[test]
    fn names_match_upstream_lwjgl2() {
        assert_eq!(name(M), "M");
        assert_eq!(name(NONE), "None");
        assert!(is_allowed_char('你'));
        assert!(!is_allowed_char('§'));
        assert!(!is_allowed_char('\n'));
    }
}
