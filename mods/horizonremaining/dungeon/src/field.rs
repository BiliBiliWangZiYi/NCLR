//! A line of text the player types.

use crate::pen::{Pen, Rect, WHITE, accent};

#[derive(Clone, Debug, Default)]
pub struct Field {
    pub text: String,
    /// Where typing goes, in characters.
    pub caret: usize,
    /// Whether a key pressed now replaces it all.
    pub whole: bool,
}
impl Field {
    pub fn new(text: String) -> Self {
        Self { caret: text.chars().count(), text, whole: false }
    }
    pub fn insert(&mut self, text: &str, most: usize, takes: impl Fn(char) -> bool) {
        if std::mem::take(&mut self.whole) {
            (self.text, self.caret) = (String::new(), 0);
        }
        let mut chars: Vec<char> = self.text.chars().collect();
        let room = most.saturating_sub(chars.len());
        let new: Vec<char> = text.chars().filter(|c| !c.is_control() && *c != '§' && takes(*c)).take(room).collect();
        chars.splice(self.caret..self.caret, new.iter().copied());
        self.text = chars.into_iter().collect();
        self.caret += new.len();
    }
    fn cut(&mut self, from: usize, to: usize) {
        self.text = self.text.chars().enumerate().filter(|(n, _)| *n < from || *n >= to).map(|c| c.1).collect();
        self.caret = from;
    }
    /// A key pressed in it, by its short name: "backspace".
    pub fn edit(&mut self, key: &str, control: bool, paste: impl FnOnce() -> Option<String>, most: usize, takes: impl Fn(char) -> bool) {
        let end = self.text.chars().count();
        if std::mem::take(&mut self.whole) && matches!(key, "backspace" | "delete") {
            return self.cut(0, end);
        }
        match key {
            "a" if control => self.whole = end > 0,
            "v" if control => self.insert(&paste().unwrap_or_default(), most, takes),
            "backspace" if control => self.cut(0, self.caret),
            "backspace" if self.caret > 0 => self.cut(self.caret - 1, self.caret),
            "delete" if self.caret < end => self.cut(self.caret, self.caret + 1),
            "left" => self.caret = self.caret.saturating_sub(1),
            "right" => self.caret = (self.caret + 1).min(end),
            "home" => self.caret = 0,
            "end" => self.caret = end,
            _ => {}
        }
    }
    /// The part around the caret that fits in the box, and the caret when it is written in.
    pub fn draw(&self, pen: &mut Pen, [x, y, w, h]: Rect, focused: bool) {
        let chars: Vec<char> = self.text.chars().collect();
        let part = |range: std::ops::Range<usize>| chars[range].iter().collect::<String>();
        let (mut from, mut to) = (self.caret, self.caret);
        while from > 0 && pen.width(&part(from - 1..to)) <= w - 8.0 {
            from -= 1;
        }
        while to < chars.len() && pen.width(&part(from..to + 1)) <= w - 8.0 {
            to += 1;
        }
        let line = y + ((h - 8.0) / 2.0).floor();
        if self.whole && focused {
            let wide = pen.width(&part(from..to));
            pen.rect([x + 3.0, line - 1.0, wide + 2.0, 10.0], accent() & 0xFF_FFFF | 0x7800_0000);
        }
        pen.text(&part(from..to), [x + 4.0, line], WHITE);
        if focused && pen.now / 500 % 2 == 0 {
            let at = x + 4.0 + pen.width(&part(from..self.caret));
            pen.rect([at, line - 1.0, 1.0, 10.0], WHITE);
        }
    }
}