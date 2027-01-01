//! Vanilla's `MultiLineEditBox` with its `MultilineTextField`, which `MultiLineTextField.java`
//! extends: wrapped text, a cursor and selection across lines, scrolling to the cursor.

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use mod_api::Text;

const LINE: i32 = 9;
const PADDING: i32 = 4;

pub struct Area {
    pub value: Vec<char>,
    cursor: usize,
    anchor: usize,
    scroll: i32,
    limit: usize,
    focused_at: u64,
    /// The wrapped lines as char ranges, from the last render.
    lines: Vec<(usize, usize)>,
}

fn width(cx: &Cx, chars: &[char]) -> i32 {
    cx.str_width(&chars.iter().collect::<String>())
}

/// Breaks at newlines, then after the last space that fits, else inside the word.
fn wrap(cx: &Cx, value: &[char], room: i32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let (mut start, mut space) = (0, None);
    let mut i = 0;
    while i < value.len() {
        if value[i] == '\n' {
            lines.push((start, i));
            start = i + 1;
            space = None;
        } else {
            if width(cx, &value[start..=i]) > room && i > start {
                let end = match space {
                    Some(s) if s >= start => s + 1,
                    _ => i,
                };
                lines.push((start, end));
                start = end;
                space = None;
            }
            if value[i] == ' ' {
                space = Some(i);
            }
        }
        i += 1;
    }
    lines.push((start, value.len()));
    lines
}

impl Area {
    pub fn new(value: &str, limit: usize) -> Self {
        let value: Vec<char> = value.chars().take(limit).collect();
        let len = value.len();
        Area { value, cursor: len, anchor: len, scroll: 0, limit, focused_at: 0, lines: vec![(0, len)] }
    }

    pub fn text(&self) -> String {
        self.value.iter().collect()
    }

    pub fn set(&mut self, text: &str) {
        self.value = text.chars().take(self.limit).collect();
        self.cursor = self.value.len();
        self.anchor = self.cursor;
    }

    pub fn focus(&mut self, cx: &Cx, on: bool) {
        if on {
            self.focused_at = cx.host.millis();
        } else {
            self.anchor = self.cursor;
        }
    }

    fn line_of(&self, at: usize) -> usize {
        self.lines.iter().rposition(|(start, _)| *start <= at).unwrap_or(0)
    }

    fn selection(&self) -> (usize, usize) {
        (self.cursor.min(self.anchor), self.cursor.max(self.anchor))
    }

    fn insert(&mut self, text: &str) {
        let (from, to) = self.selection();
        let room = self.limit.saturating_sub(self.value.len() - (to - from));
        let added: Vec<char> = text.chars().filter(|c| *c == '\n' || (!c.is_control() && *c != '\u{a7}')).take(room).collect();
        let len = added.len();
        self.value.splice(from..to, added);
        self.cursor = from + len;
        self.anchor = self.cursor;
    }

    fn move_to(&mut self, at: usize, select: bool) {
        self.cursor = at.min(self.value.len());
        if !select {
            self.anchor = self.cursor;
        }
    }

    /// Up or down a line, keeping the column.
    fn move_line(&mut self, by: i32, select: bool) {
        let line = self.line_of(self.cursor) as i32 + by;
        if line < 0 || line >= self.lines.len() as i32 {
            return;
        }
        let column = self.cursor - self.lines[self.line_of(self.cursor)].0;
        let (start, end) = self.lines[line as usize];
        self.move_to((start + column).min(end), select);
    }

    fn follow(&mut self, height: i32) {
        let top = self.line_of(self.cursor) as i32 * LINE;
        let room = height - PADDING * 2;
        if top < self.scroll {
            self.scroll = top;
        } else if top + LINE > self.scroll + room {
            self.scroll = top + LINE - room;
        }
        let max = (self.lines.len() as i32 * LINE - room).max(0);
        self.scroll = self.scroll.clamp(0, max);
    }

    /// True when the key was used.
    pub fn key(&mut self, cx: &Cx, e: &KeyEvent, d: Dim) -> bool {
        self.lines = wrap(cx, &self.value, d.width - PADDING * 2);
        let select = e.has_shift_down();
        let (from, to) = self.selection();
        let selected: String = self.value[from..to].iter().collect();
        if e.is_select_all() {
            self.anchor = 0;
            self.cursor = self.value.len();
        } else if e.is_copy() {
            let _ = selected;
        } else if e.is_cut() {
            let _ = selected;
        } else if e.is_paste() {
            let pasted = String::new();
            self.insert(&pasted.replace("\r\n", "\n"));
        } else {
            match e.name() {
                "enter" | "keypad.enter" => self.insert("\n"),
                "backspace" | "delete" => {
                    if from == to {
                        let back = e.name() == "backspace";
                        if back && from > 0 {
                            self.anchor = from - 1;
                        } else if !back && from < self.value.len() {
                            self.anchor = from + 1;
                        }
                    }
                    self.insert("");
                }
                "left" => self.move_to(self.cursor.saturating_sub(1), select),
                "right" => self.move_to(self.cursor + 1, select),
                "up" => self.move_line(-1, select),
                "down" => self.move_line(1, select),
                "home" => self.move_to(self.lines[self.line_of(self.cursor)].0, select),
                "end" => self.move_to(self.lines[self.line_of(self.cursor)].1, select),
                _ => return false,
            }
        }
        self.lines = wrap(cx, &self.value, d.width - PADDING * 2);
        self.follow(d.height);
        true
    }

    pub fn typed(&mut self, cx: &Cx, c: char, d: Dim) -> bool {
        if c.is_control() || c == '\u{a7}' {
            return false;
        }
        self.insert(c.encode_utf8(&mut [0; 4]));
        self.lines = wrap(cx, &self.value, d.width - PADDING * 2);
        self.follow(d.height);
        true
    }

    pub fn point(&mut self, cx: &Cx, e: &MouseEvent, d: Dim, select: bool) {
        self.lines = wrap(cx, &self.value, d.width - PADDING * 2);
        let row = ((e.y as i32 - d.y - PADDING + self.scroll).max(0) / LINE) as usize;
        let (start, end) = self.lines[row.min(self.lines.len() - 1)];
        let x = e.x as i32 - d.x - PADDING;
        let mut at = start;
        while at < end {
            let through = width(cx, &self.value[start..=at]);
            let before = width(cx, &self.value[start..at]);
            if x < before + (through - before) / 2 {
                break;
            }
            at += 1;
        }
        self.move_to(at, select);
    }

    pub fn render(&mut self, g: &mut Gfx, d: Dim, focused: bool, color: u32, hint: &Text) {
        self.lines = wrap(g.cx, &self.value, d.width - PADDING * 2);
        let sprite = if focused { "widget/text_field_highlighted" } else { "widget/text_field" };
        g.blit_sprite(sprite, d.x, d.y, d.width, d.height);
        if !g.enable_scissor(d.x + 1, d.y + 1, d.x_limit() - 1, d.y_limit() - 1) {
            return;
        }
        let (x, top) = (d.x + PADDING, d.y + PADDING - self.scroll);
        if self.value.is_empty() && !focused {
            for (i, line) in g.cx.split(hint, d.width - PADDING * 2).iter().enumerate() {
                g.text(line, x, top + LINE * i as i32, 0xFFFF_FFFF);
            }
        }
        let (from, to) = self.selection();
        for (i, &(start, end)) in self.lines.clone().iter().enumerate() {
            let y = top + LINE * i as i32;
            if y + LINE < d.y || y > d.y_limit() {
                continue;
            }
            let shown: String = self.value[start..end].iter().collect();
            g.text(&Text::literal(shown), x, y, color);
            let (a, b) = (from.clamp(start, end), to.clamp(start, end));
            if focused && a < b {
                let left = x + width(g.cx, &self.value[start..a]);
                let right = x + width(g.cx, &self.value[start..b]);
                g.fill(left, y - 1, right, y + LINE, 0x8000_00FF);
            }
        }
        let blink = (g.cx.host.millis().saturating_sub(self.focused_at) / 300) % 2 == 0;
        if focused && blink {
            let line = self.line_of(self.cursor);
            let (start, _) = self.lines[line];
            let at = x + width(g.cx, &self.value[start..self.cursor.max(start)]);
            let y = top + LINE * line as i32;
            g.fill(at, y - 1, at + 1, y + LINE, 0xFFD0_D0D0);
        }
        g.disable_scissor();
        let content = self.lines.len() as i32 * LINE + PADDING * 2;
        if content > d.height {
            let thumb = (d.height * d.height / content).clamp(8, d.height);
            let y = d.y + self.scroll * (d.height - thumb) / (content - d.height);
            g.blit_sprite("widget/scroller_background", d.x_limit(), d.y, 6, d.height);
            g.blit_sprite("widget/scroller", d.x_limit(), y, 6, thumb);
        }
    }
}
