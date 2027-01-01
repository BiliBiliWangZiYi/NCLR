// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Horizon's key names (`key.keyboard.enter`) to the GLFW key codes CC programs use.

pub fn code(name: &str) -> Option<i32> {
    let key = name.strip_prefix("key.keyboard.")?;
    if key.len() == 1 {
        let c = key.as_bytes()[0];
        return match c {
            b'a'..=b'z' => Some(i32::from(c - b'a') + 65),
            b'0'..=b'9' => Some(i32::from(c - b'0') + 48),
            _ => None,
        };
    }
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<i32>().ok()) {
        return (1..=25).contains(&n).then_some(289 + n);
    }
    if let Some(n) = key.strip_prefix("keypad.").and_then(|n| n.parse::<i32>().ok()) {
        return (0..=9).contains(&n).then_some(320 + n);
    }
    Some(match key {
        "space" => 32,
        "apostrophe" => 39,
        "comma" => 44,
        "minus" => 45,
        "period" => 46,
        "slash" => 47,
        "semicolon" => 59,
        "equal" => 61,
        "left.bracket" => 91,
        "backslash" => 92,
        "right.bracket" => 93,
        "grave.accent" => 96,
        "escape" => 256,
        "enter" => 257,
        "tab" => 258,
        "backspace" => 259,
        "insert" => 260,
        "delete" => 261,
        "right" => 262,
        "left" => 263,
        "down" => 264,
        "up" => 265,
        "page.up" => 266,
        "page.down" => 267,
        "home" => 268,
        "end" => 269,
        "caps.lock" => 280,
        "scroll.lock" => 281,
        "num.lock" => 282,
        "print.screen" => 283,
        "pause" => 284,
        "keypad.enter" => 335,
        "left.shift" => 340,
        "left.control" => 341,
        "left.alt" => 342,
        "left.win" => 343,
        "right.shift" => 344,
        "right.control" => 345,
        "right.alt" => 346,
        "right.win" => 347,
        "menu" => 348,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn maps_names_to_glfw_codes() {
        assert_eq!(super::code("key.keyboard.a"), Some(65));
        assert_eq!(super::code("key.keyboard.9"), Some(57));
        assert_eq!(super::code("key.keyboard.enter"), Some(257));
        assert_eq!(super::code("key.keyboard.left.control"), Some(341));
        assert_eq!(super::code("key.keyboard.f12"), Some(301));
        assert_eq!(super::code("key.mouse.left"), None);
    }
}
