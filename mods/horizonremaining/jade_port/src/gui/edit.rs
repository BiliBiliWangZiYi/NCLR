//! `EditBox` and `NotUglyEditBox`.
use super::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent, colored};
use crate::text::lit;
use mod_api::{CursorShape, Text};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Background {
    /// `EditBox.SPRITES`, only while focused or hovered.
    Hovering,
    /// `EditBox.SPRITES`.
    Vanilla,
    /// `search_box_background`.
    Search,
}

/// `NotUglyEditBox`; its text starts at `text_at` and is cut at `inner`.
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
    pub text_at: [i32; 2],
    pub inner: i32,
    pub background: Background,
    pub max: usize,
    over_cross: bool,
    /// When it was last clicked, for a double click.
    clicked: Option<u64>,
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
            text_at: [0, 0],
            inner: width,
            background: Background::Vanilla,
            max: 32,
            over_cross: false,
            clicked: None,
        };
        b.set_value(value);
        b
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
        self.focused = focused;
    }

    fn inner_width(&self) -> i32 {
        self.inner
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

    fn word_position(&self, direction: i32, from: usize) -> usize {
        let mut i = from;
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
                self.word_position(direction, self.cursor)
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
                let to = if control { self.word_position(-1, self.cursor) } else { self.cursor.saturating_sub(1) };
                self.move_to(cx, to, shift);
            }
            "right" => {
                let to = if control { self.word_position(1, self.cursor) } else { self.cursor + 1 };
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
                let _ = &self.part(start, end);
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
        if self.over_cross {
            self.set_value("");
            return true;
        }
        let room = (e.x as i32 - self.dim.x - self.text_at[0]).max(0);
        let mut i = self.display;
        while i < self.value.len() && cx.str_width(&self.part(self.display, i + 1)) <= room {
            i += 1;
        }
        // `MouseHandler`: a second click within 250 ms, which selects the word.
        let now = cx.host.millis();
        if self.clicked.replace(now).is_some_and(|at| now.saturating_sub(at) < 250) {
            self.clicked = None;
            let (start, end) = (self.word_position(-1, i), self.word_position(1, i));
            self.move_to(cx, start, false);
            self.move_to(cx, end, true);
            return true;
        }
        self.move_to(cx, i, e.has_shift_down());
        true
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) {
        if !self.focused {
            return;
        }
        let room = (e.x as i32 - self.dim.x - self.text_at[0]).max(0);
        let mut i = self.display;
        while i < self.value.len() && cx.str_width(&self.part(self.display, i + 1)) <= room {
            i += 1;
        }
        self.move_to(cx, i, true);
    }

    pub fn render(&mut self, g: &mut Gfx, active: bool, hint: &Text) {
        let d = self.dim;
        let hovered = g.mouse_over(d);
        let old = g.alpha;
        let strength = match self.background {
            Background::Hovering if self.focused => 1.0,
            Background::Hovering if active && hovered => 0.25,
            Background::Hovering => 0.0,
            _ => 1.0,
        };
        self.over_cross = false;
        let y = d.y + self.text_at[1];
        if strength > 0.0 {
            g.alpha = old * strength;
            let sprite = match (self.background, active, self.focused) {
                (Background::Search, ..) => "jade:search_box_background",
                (_, true, true) => "widget/text_field_highlighted",
                _ => "widget/text_field",
            };
            g.blit_sprite(sprite, d.x, d.y, d.width, d.height);
            g.alpha = old;
            if self.editable && !self.value.is_empty() && (self.background == Background::Search || hovered) {
                self.over_cross = hovered && g.mouse_x > d.x_limit() - 12;
                let color = if self.over_cross { self.text_color } else { UNEDITABLE };
                g.text(&lit("×"), d.x + d.width - 10, y + 1, color);
            }
        }
        if hovered {
            let shape = if self.over_cross { CursorShape::PointingHand } else { CursorShape::Ibeam };
            g.control_cursor(self.editable, shape);
        }
        let color = if self.editable { self.text_color } else { UNEDITABLE };
        self.display = self.display.min(self.value.len());
        let x = d.x + self.text_at[0];
        let end = self.display + self.visible_from(g.cx, self.display);
        let visible = self.part(self.display, end);
        let width_to = |g: &Gfx, i: usize| g.cx.str_width(&self.part(self.display, i.clamp(self.display, end)));
        let cursor_x = x + width_to(g, self.cursor);
        let (start, stop) = self.selection();
        if start != stop && self.focused {
            let (a, b) = (x + width_to(g, start), x + width_to(g, stop));
            g.fill(a, y - 1, b.min(d.x_limit()), y + LINE_HEIGHT, 0xFF00_00FF);
        }
        if self.value.is_empty() && !self.focused {
            g.text(&colored(hint.clone(), "dark_gray"), x, y, color);
        }
        g.text(&lit(visible), x, y, color);
        let blink = (g.cx.host.millis().saturating_sub(self.focused_time) / 300) % 2 == 0;
        if self.focused && blink && (self.display..=end).contains(&self.cursor) {
            if self.cursor < self.value.len() {
                g.fill(cursor_x, y - 1, cursor_x + 1, y + LINE_HEIGHT + 1, 0xFFD0_D0D0);
            } else {
                g.text(&lit("_"), cursor_x, y, color);
            }
        }
    }
}

/// `textColorUneditable`.
const UNEDITABLE: u32 = 0xFF70_7070;
