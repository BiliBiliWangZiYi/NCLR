//! A line of text the player types.

use crate::paint::{self, Painter};

#[derive(Clone, Debug, Default)]
pub struct Field {
    pub text: String,
    /// Where typing goes, in characters.
    pub caret: usize,
}

impl Field {
    pub fn set(&mut self, text: String) {
        self.text = text;
        self.to_end();
    }
    pub fn to_end(&mut self) {
        self.caret = self.text.chars().count();
    }
    /// Adds `text` at the caret, up to `most` characters in all.
    pub fn insert(&mut self, text: &str, most: usize) {
        let mut chars: Vec<char> = self.text.chars().collect();
        let new: Vec<char> = text.chars().filter(|c| !c.is_control() && *c != '§').collect();
        let new = &new[..new.len().min(most.saturating_sub(chars.len()))];
        chars.splice(self.caret..self.caret, new.iter().copied());
        self.text = chars.into_iter().collect();
        self.caret += new.len();
    }
    /// Takes characters `from..to` away.
    fn cut(&mut self, from: usize, to: usize) {
        let mut chars: Vec<char> = self.text.chars().collect();
        chars.drain(from..to.min(chars.len()));
        self.text = chars.into_iter().collect();
        self.caret = from;
    }
    /// A key pressed in it (`backspace`): true when the text changed.
    pub fn edit(&mut self, key: &str, control: bool, paste: impl FnOnce() -> Option<String>, most: usize) -> bool {
        let end = self.text.chars().count();
        let word = || {
            let chars: Vec<char> = self.text.chars().take(self.caret).collect();
            let kept = chars.iter().rposition(|c| *c != ' ').map_or(0, |i| i + 1);
            chars[..kept].iter().rposition(|c| *c == ' ').map_or(0, |i| i + 1)
        };
        match key {
            "backspace" if self.caret > 0 => {
                let from = if control { word() } else { self.caret - 1 };
                self.cut(from, self.caret);
            }
            "delete" if self.caret < end => self.cut(self.caret, self.caret + 1),
            "v" if control => self.insert(&paste().unwrap_or_default(), most),
            _ => {
                match key {
                    "left" => self.caret = self.caret.saturating_sub(1),
                    "right" => self.caret = (self.caret + 1).min(end),
                    "home" => self.caret = 0,
                    "end" => self.caret = end,
                    _ => {}
                }
                return false;
            }
        }
        true
    }
    /// The part of the text around the caret that fits in `room`.
    pub fn draw<A>(&self, p: &mut Painter<'_, A>, [left, line]: [f32; 2], room: f32, colour: u32, focused: bool, now: u64) {
        let chars: Vec<char> = self.text.chars().collect();
        let text = |range: std::ops::Range<usize>| chars[range].iter().collect::<String>();
        let (mut from, mut to) = (self.caret, self.caret);
        while from > 0 && p.width(&text(from - 1..to)) <= room - 2.0 {
            from -= 1;
        }
        while to < chars.len() && p.width(&text(from..to + 1)) <= room - 2.0 {
            to += 1;
        }
        p.text(&text(from..to), left, line, colour);
        if focused && now / 400 % 2 == 0 {
            let at = left + p.width(&text(from..self.caret));
            p.fill([at, line - 1.0, 1.0, 10.0], paint::PEACH);
        }
    }
}
