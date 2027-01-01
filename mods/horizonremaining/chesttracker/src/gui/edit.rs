//! `EditBox` and `CustomEditBox`.
use super::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent};
use crate::util::lit;
use mod_api::{CursorShape, Text};
use searchables::{Highlighter, Style};

const WHITE: u32 = 0xFFFF_FFFF;

/// `EditBox`, bordered. `value` is what `getValue` gives.
pub struct EditBox {
    pub dim: Dim,
    value: Vec<char>,
    cursor: usize,
    highlight: usize,
    display: usize,
    focused: bool,
    focused_time: u64,
    pub editable: bool,
    pub text_color: u32,
    /// `setBordered`: a borderless box draws its text at its corner.
    pub bordered: bool,
    pub max: usize,
    /// `CustomEditBox`: the mod's own box around it; a right click empties it.
    pub custom: bool,
    pub can_lose_focus: bool,
    pub hint: Text,
    /// Gray text behind the cursor.
    pub suggestion: String,
    /// The colours of a search.
    pub colouring: Option<Highlighter>,
}

impl EditBox {
    pub fn new(value: &str, width: i32, height: i32) -> Self {
        let mut b = EditBox {
            dim: Dim::new(0, 0, width, height),
            value: Vec::new(),
            cursor: 0,
            highlight: 0,
            display: 0,
            focused: false,
            focused_time: 0,
            editable: true,
            text_color: 0xFFE0_E0E0,
            bordered: true,
            max: 32,
            custom: false,
            can_lose_focus: true,
            hint: lit(""),
            suggestion: String::new(),
            colouring: None,
        };
        b.set_value(value);
        b
    }

    /// `getCursorPosition`
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// `insertText`
    pub fn insert_text(&mut self, cx: &Cx, text: &str) {
        self.insert(cx, text);
    }

    /// `moveCursorTo(position, false)`
    pub fn move_cursor(&mut self, cx: &Cx, position: usize) {
        self.move_to(cx, position, false);
    }

    pub fn value(&self) -> String {
        self.value.iter().collect()
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// `setValue`: the cursor goes to the end.
    pub fn set_value(&mut self, value: &str) {
        self.value = value.chars().take(self.max).collect();
        self.cursor = self.value.len();
        self.highlight = self.cursor;
        self.display = 0;
    }

    pub fn set_focused(&mut self, cx: &Cx, focused: bool) {
        if focused && !self.focused {
            self.focused_time = cx.host.millis();
        }
        self.focused = focused || !self.can_lose_focus;
    }

    /// `CustomEditBox`.
    pub fn custom(value: &str, dim: Dim) -> Self {
        let mut b = Self::new(value, dim.width, dim.height);
        (b.dim, b.bordered, b.custom) = (dim, false, true);
        b
    }

    fn padding(&self) -> i32 {
        if self.bordered { 4 } else { 0 }
    }

    fn inner_width(&self) -> i32 {
        self.dim.width - 2 * self.padding()
    }

    /// `moveCursorToStart(false)`.
    pub fn move_to_start(&mut self) {
        (self.cursor, self.highlight, self.display) = (0, 0, 0);
    }

    fn part(&self, from: usize, to: usize) -> String {
        self.value[from..to.max(from)].iter().collect()
    }

    /// `font.plainSubstrByWidth(value.substring(display), inner)`, as a count.
    fn visible_from(&self, cx: &Cx, from: usize) -> usize {
        let mut end = from;
        while end < self.value.len() && cx.str_width(&self.part(from, end + 1)) <= self.inner_width() {
            end += 1;
        }
        end - from
    }

    fn scroll_to(&mut self, cx: &Cx, position: usize) {
        self.display = self.display.min(self.value.len());
        let last = self.display + self.visible_from(cx, self.display);
        if position == self.display {
            let mut back = position;
            while back > 0 && cx.str_width(&self.part(back - 1, position)) <= self.inner_width() {
                back -= 1;
            }
            self.display = back;
        } else if position > last {
            self.display += position - last;
        } else if position <= self.display {
            self.display = position;
        }
    }

    fn move_to(&mut self, cx: &Cx, position: usize, select: bool) {
        self.cursor = position.min(self.value.len());
        if !select {
            self.highlight = self.cursor;
        }
        self.scroll_to(cx, self.cursor);
    }

    fn selection(&self) -> (usize, usize) {
        (self.cursor.min(self.highlight), self.cursor.max(self.highlight))
    }

    /// `insertText`: over the selection.
    fn insert(&mut self, cx: &Cx, text: &str) {
        if !self.editable {
            return;
        }
        let text: Vec<char> =
            text.chars().filter(|c| *c != '§' && *c >= ' ' && *c != '\u{7f}').collect();
        let (start, end) = self.selection();
        let room = self.max - (self.value.len() - (end - start));
        let n = text.len().min(room);
        self.value.splice(start..end, text.into_iter().take(n));
        self.cursor = start + n;
        self.highlight = self.cursor;
        self.scroll_to(cx, self.cursor);
    }

    fn word_position(&self, direction: i32) -> usize {
        let mut i = self.cursor;
        if direction < 0 {
            while i > 0 && self.value[i - 1] == ' ' {
                i -= 1;
            }
            while i > 0 && self.value[i - 1] != ' ' {
                i -= 1;
            }
        } else {
            while i < self.value.len() && self.value[i] != ' ' {
                i += 1;
            }
            while i < self.value.len() && self.value[i] == ' ' {
                i += 1;
            }
        }
        i
    }

    fn delete(&mut self, cx: &Cx, direction: i32, word: bool) {
        if !self.editable {
            return;
        }
        if self.cursor == self.highlight {
            let other = if word {
                self.word_position(direction)
            } else if direction < 0 {
                self.cursor.saturating_sub(1)
            } else {
                (self.cursor + 1).min(self.value.len())
            };
            self.highlight = other;
        }
        let (start, end) = self.selection();
        self.value.drain(start..end);
        self.cursor = start;
        self.highlight = start;
        self.scroll_to(cx, start);
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if !self.focused {
            return false;
        }
        let (shift, control) = (e.has_shift_down(), e.has_control_down());
        match e.name() {
            "left" => {
                let to = if control { self.word_position(-1) } else { self.cursor.saturating_sub(1) };
                self.move_to(cx, to, shift);
            }
            "right" => {
                let to = if control { self.word_position(1) } else { self.cursor + 1 };
                self.move_to(cx, to, shift);
            }
            "backspace" => self.delete(cx, -1, control),
            "delete" => self.delete(cx, 1, control),
            "home" => self.move_to(cx, 0, shift),
            "end" => self.move_to(cx, self.value.len(), shift),
            _ if e.is_select_all() => {
                self.move_to(cx, self.value.len(), false);
                self.highlight = 0;
            }
            _ if e.is_copy() || e.is_cut() => {
                let (start, end) = self.selection();
                let _ = self.part(start, end);
                if e.is_cut() {
                    self.insert(cx, "");
                }
            }
            _ if e.is_paste() => {
                let text = String::new();
                self.insert(cx, &text);
            }
            _ => return false,
        }
        true
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        if !self.focused || !self.editable {
            return false;
        }
        self.insert(cx, &c.to_string());
        true
    }

    /// A click puts the cursor before the character under it.
    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if !(e.button == 0 && self.dim.contains(e.x, e.y)) {
            return false;
        }
        self.set_focused(cx, true);
        let room = (e.x as i32 - self.dim.x - self.padding()).max(0);
        let mut i = self.display;
        while i < self.value.len() && cx.str_width(&self.part(self.display, i + 1)) <= room {
            i += 1;
        }
        self.move_to(cx, i, e.has_shift_down());
        true
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) {
        if !self.focused {
            return;
        }
        let room = (e.x as i32 - self.dim.x - self.padding()).max(0);
        let mut i = self.display;
        while i < self.value.len() && cx.str_width(&self.part(self.display, i + 1)) <= room {
            i += 1;
        }
        self.move_to(cx, i, true);
    }

    /// `CustomSearchablesFormatter.apply`, else the text in the box's colour.
    fn format(&self, shown: &str) -> Vec<(Text, Option<u32>)> {
        let Some(h) = &self.colouring else { return vec![(lit(shown), None)] };
        let colours = super::colours();
        let part = |(text, style): (String, Style)| {
            let mut text = lit(text);
            let colour = match style {
                Style::Plain => None,
                Style::Key => Some(colours.key),
                Style::Term => Some(colours.term),
                Style::Invalid => {
                    text.style.underlined = Some(true);
                    Some(colours.error)
                }
            };
            (text, colour)
        };
        h.format(shown, self.display).into_iter().map(part).collect()
    }

    pub fn render(&mut self, g: &mut Gfx) {
        let d = self.dim;
        if self.bordered {
            let sprite = if self.focused { "widget/text_field_highlighted" } else { "widget/text_field" };
            g.blit_sprite(sprite, d.x, d.y, d.width, d.height);
        } else if self.custom {
            g.blit_sprite("chesttracker:nine_patch/search_bar", d.x, d.y, d.width, d.height);
        }
        if g.mouse_over(d) {
            g.control_cursor(self.editable, CursorShape::Ibeam);
        }
        let color = if self.editable { 0xFF00_0000 | self.text_color } else { 0xFF70_7070 };
        self.display = self.display.min(self.value.len());
        let shown = self.visible_from(g.cx, self.display);
        let inset = if self.custom { 2 } else { 0 };
        let (x, y) = if self.bordered { (d.x + 4, d.y + (d.height - 8) / 2) } else { (d.x + inset, d.y + inset) };
        let end = self.display + shown;
        let visible = self.part(self.display, end);
        let cursor_on_screen = self.cursor >= self.display && self.cursor <= end;
        let cursor_x = x + g.cx.str_width(&self.part(self.display, self.cursor.clamp(self.display, end)));
        let (start, stop) = self.selection();
        if visible.is_empty() && !self.focused {
            g.text(&self.hint, x, y, color);
        }
        let mut at = x;
        for (part, own) in self.format(&visible) {
            g.text(&part, at, y, own.map_or(color, |c| 0xFF00_0000 | c));
            at += g.cx.width(&part);
        }
        let inside = self.cursor < self.value.len() || self.value.len() >= self.max;
        if !inside && !self.suggestion.is_empty() {
            g.text(&lit(self.suggestion.as_str()), cursor_x - 1, y, 0xFF80_8080);
        }
        if start != stop {
            let a = x + g.cx.str_width(&self.part(self.display, start.clamp(self.display, end)));
            let b = x + g.cx.str_width(&self.part(self.display, stop.clamp(self.display, end)));
            g.fill(a, y - 1, b.min(d.x_limit()), y + LINE_HEIGHT, 0x800000FF);
        }
        let blink = (g.cx.host.millis().saturating_sub(self.focused_time) / 300) % 2 == 0;
        if self.focused && blink && cursor_on_screen {
            if inside {
                g.fill(cursor_x, y - 1, cursor_x + 1, y + LINE_HEIGHT + 1, WHITE);
            } else {
                g.text(&lit("_"), cursor_x, y, color);
            }
        }
    }
}
