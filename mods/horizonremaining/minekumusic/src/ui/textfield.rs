//! Editable single-line text field state matching upstream `keyTyped` behaviour
//! (Backspace, Ctrl+V sanitized paste, Ctrl+A clear, Enter submit, Esc blur, max chars).

use crate::keys;

#[derive(Debug, Clone)]
pub struct TextField {
    pub text: String,
    pub cursor: usize, // char index
    pub select_all: bool,
    pub max_chars: usize,
    pub focused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOutcome {
    None,
    Changed,
    Submit,
    Blur,
}

impl TextField {
    pub fn new(max_chars: usize) -> Self {
        Self { text: String::new(), cursor: 0, select_all: false, max_chars, focused: false }
    }

    pub fn set_text(&mut self, s: &str) {
        let t: String = s.chars().filter(|c| keys::is_allowed_char(*c)).take(self.max_chars).collect();
        self.cursor = t.chars().count();
        self.text = t;
    }

    pub fn focus(&mut self) {
        self.focused = true;
        self.select_all = false;
        self.cursor = self.text.chars().count();
    }

    pub fn blur(&mut self) {
        self.focused = false;
        self.select_all = false;
    }

    pub fn insert_char(&mut self, c: char) {
        if !keys::is_allowed_char(c) {
            return;
        }
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
        }
        if self.text.chars().count() >= self.max_chars {
            return;
        }
        let idx = byte_index(&self.text, self.cursor);
        let mut s = String::with_capacity(self.text.len() + 4);
        s.push_str(&self.text[..idx]);
        s.push(c);
        s.push_str(&self.text[idx..]);
        self.text = s;
        self.cursor += 1;
    }

    pub fn paste(&mut self, raw: &str) {
        let clean: String = raw.chars().filter(|c| *c != '\r' && *c != '\n' && keys::is_allowed_char(*c)).collect();
        for ch in clean.chars() {
            self.insert_char(ch);
        }
    }

    pub fn key_typed(&mut self, key_code: i32, ctrl: bool, clipboard: Option<&str>) -> FieldOutcome {
        if !self.focused {
            return FieldOutcome::None;
        }
        if key_code == keys::ESCAPE {
            self.blur();
            return FieldOutcome::Blur;
        }
        if key_code == keys::RETURN || key_code == keys::NUMPADENTER {
            self.blur();
            return FieldOutcome::Submit;
        }
        if key_code == keys::BACK {
            self.delete_before();
            return FieldOutcome::Changed;
        }
        if ctrl && key_code == keys::V {
            if let Some(c) = clipboard {
                self.paste(c);
                return FieldOutcome::Changed;
            }
            return FieldOutcome::None;
        }
        if ctrl && key_code == keys::A {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return FieldOutcome::Changed;
        }
        if key_code == keys::DELETE {
            if self.select_all {
                self.text.clear();
                self.cursor = 0;
                self.select_all = false;
                return FieldOutcome::Changed;
            }
            let chars: Vec<char> = self.text.chars().collect();
            if self.cursor < chars.len() {
                let next: String = chars[..self.cursor].iter().chain(chars[self.cursor + 1..].iter()).collect();
                self.text = next;
                return FieldOutcome::Changed;
            }
            return FieldOutcome::None;
        }
        if key_code == keys::LEFT {
            self.select_all = false;
            self.cursor = self.cursor.saturating_sub(1);
            return FieldOutcome::Changed;
        }
        if key_code == keys::RIGHT {
            self.select_all = false;
            self.cursor = (self.cursor + 1).min(self.text.chars().count());
            return FieldOutcome::Changed;
        }
        if key_code == keys::HOME {
            self.cursor = 0;
            self.select_all = false;
            return FieldOutcome::Changed;
        }
        if key_code == keys::END {
            self.cursor = self.text.chars().count();
            self.select_all = false;
            return FieldOutcome::Changed;
        }
        FieldOutcome::None
    }

    fn delete_before(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let chars: Vec<char> = self.text.chars().collect();
        let next: String = chars[..self.cursor - 1].iter().chain(chars[self.cursor..].iter()).collect();
        self.text = next;
        self.cursor -= 1;
    }
}

fn byte_index(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(i, _)| i).unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_cursor_and_backspace() {
        let mut f = TextField::new(20);
        f.focus();
        for c in "你好a".chars() {
            f.insert_char(c);
        }
        assert_eq!(f.text, "你好a");
        assert_eq!(f.key_typed(keys::LEFT, false, None), FieldOutcome::Changed);
        assert_eq!(f.cursor, 2);
        f.key_typed(keys::BACK, false, None);
        assert_eq!(f.text, "你a");
        assert_eq!(f.cursor, 1);
        f.key_typed(keys::BACK, false, None);
        assert_eq!(f.text, "a");
        assert_eq!(f.cursor, 0);
    }

    #[test]
    fn paste_strips_newlines_and_submit_blurs() {
        let mut f = TextField::new(30);
        f.focus();
        f.paste("abc\r\ndef\n");
        assert_eq!(f.text, "abcdef");
        assert_eq!(f.key_typed(keys::RETURN, false, None), FieldOutcome::Submit);
        assert!(!f.focused);
    }

    #[test]
    fn ctrl_a_clears_field() {
        let mut f = TextField::new(30);
        f.focus();
        f.set_text("hello");
        f.key_typed(keys::A, true, None);
        assert!(f.text.is_empty());
    }
}
