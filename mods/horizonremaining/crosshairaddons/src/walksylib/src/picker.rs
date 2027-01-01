//! `StringListOptionWidget` for a selection list: a "+" that opens the picker, and a chip with a
//! "-" for each chosen value.

use mod_api::ClientHost;

use crate::font_table as ft;
use crate::gfx::{self, Face, Ui, alpha, text_width};
use crate::option::{Entry, Kind};
use crate::popover::{PopoverOutcome, centred, surface};
use crate::screen::{Rect, Screen, approach, capsule};
use crate::theme as th;

fn entry_height(s: f32) -> f32 {
    22.0 * 0.72 * s
}

/// The row's height for `count` chosen values.
pub fn row_height(count: usize, s: f32) -> f32 {
    let bands = count.max(1) as f32;
    (22.0 * s + bands * entry_height(s) + (bands - 1.0) * 4.0 * s + 4.0 * s).round()
}

fn add_button(r: Rect, s: f32) -> Rect {
    let size = entry_height(s);
    Rect::new(r.right() - 8.0 * s - size, r.y + (22.0 * s - size) / 2.0, size, size)
}

fn entry_rect(r: Rect, index: usize, s: f32) -> Rect {
    let y = r.y + 22.0 * s + index as f32 * (entry_height(s) + 4.0 * s);
    Rect::new(r.x + 8.0 * s, y, r.w - 16.0 * s, entry_height(s))
}

fn remove_button(r: Rect, index: usize, s: f32) -> Rect {
    let e = entry_rect(r, index, s);
    Rect::new(e.right() - e.h, e.y, e.h, e.h)
}

fn chip(r: Rect, index: usize, s: f32) -> Rect {
    let e = entry_rect(r, index, s);
    Rect::new(e.x, e.y, (e.w - e.h - 6.0 * s).max(1.0), e.h)
}

fn icon_button(ui: &mut Ui, r: Rect, icon: i32, mouse: [f32; 2], s: f32) {
    capsule(ui, r, r.h / 2.0, if r.contains(mouse) { 1.0 } else { 0.0 }, s);
    let size = r.h * 0.42;
    ui.icon(icon, r.cx() - size / 2.0, r.cy() - size / 2.0, size, th::LABEL);
}

pub fn draw_row(ui: &mut Ui, r: Rect, _label_h: f32, s: f32, list: &[String], entries: &[Entry], mouse: [f32; 2]) {
    icon_button(ui, add_button(r, s), ft::ICON_PLUS, mouse, s);
    if list.is_empty() {
        let size = 10.0 * s;
        let e = entry_rect(r, 0, s);
        ui.text(Face::Regular, "No entries", e.x, e.cy() + size * 0.59043 / 2.0, size, th::TERTIARY_LABEL);
        return;
    }
    for (i, value) in list.iter().enumerate() {
        let c = chip(r, i, s);
        ui.round(c.x, c.y, c.w, c.h, c.h * 0.3, alpha(th::FIELD_TINT, th::FIELD_TINT_ALPHA * 0.65));
        if c.contains(mouse) {
            ui.round(c.x, c.y, c.w, c.h, c.h * 0.3, alpha(0, 0.04));
        }
        ui.outline(c.x, c.y, c.w, c.h, c.h * 0.3, 1.0 / ui.g, alpha(0xFFFFFF, 0.8));
        let size = (11.0 * s).min(c.h * 0.55);
        let name = entries.iter().find(|e| &e.id == value).map_or(value.as_str(), |e| e.name.as_str());
        let label = gfx::truncate(Face::Regular, name, size, (c.w - 10.0 * s).max(4.0));
        ui.text(Face::Regular, &label, c.x + 5.0 * s, c.cy() + size * 0.7 / 2.0, size, th::LABEL);
        icon_button(ui, remove_button(r, i, s), ft::ICON_MINUS, mouse, s);
    }
}

/// The "+" and each "-", in that order.
pub fn row_controls(r: Rect, _label_h: f32, s: f32) -> Vec<Rect> {
    let mut out = vec![add_button(r, s)];
    let count = ((r.h - 22.0 * s - 4.0 * s + 4.0 * s) / (entry_height(s) + 4.0 * s)).round().max(0.0) as usize;
    out.extend((0..count).map(|i| remove_button(r, i, s)));
    out
}

pub struct Picker {
    option: usize,
    anchor: Rect,
    /// A "-" was clicked: the value at this row goes, and no panel opens.
    remove: Option<usize>,
    panel: Rect,
    search: String,
    scroll: f32,
    scroll_target: f32,
    entries: Vec<Entry>,
    hover: f32,
    pressed: Option<usize>,
    thumb_drag: Option<f32>,
    caret: f32,
    scale: f32,
}

impl Picker {
    /// `anchor` is the control that was clicked: the "+" opens the list, a "-" removes its value.
    pub fn new(option: usize, anchor: Rect) -> Picker {
        Picker {
            option,
            anchor,
            remove: None,
            panel: Rect::default(),
            search: String::new(),
            scroll: 0.0,
            scroll_target: 0.0,
            entries: Vec::new(),
            hover: 0.0,
            pressed: None,
            thumb_drag: None,
            caret: 0.0,
            scale: 1.0,
        }
    }

    fn values(&self, screen: &Screen) -> Vec<String> {
        match screen.option(self.option).map(|o| &o.kind) {
            Some(Kind::List { get, .. }) => get(),
            _ => Vec::new(),
        }
    }

    fn set(&self, screen: &Screen, values: Vec<String>) {
        if let Some(Kind::List { set, .. }) = screen.option(self.option).map(|o| &o.kind) {
            set(values);
        }
    }

    fn filtered(&self) -> Vec<&Entry> {
        let q = self.search.trim().to_lowercase();
        self.entries.iter().filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q) || e.id.to_lowercase().contains(&q)).collect()
    }

    fn list_rect(&self) -> Rect {
        let s = self.scale;
        let top = self.panel.y + 14.0 * s + 11.0 * s + 8.0 * s + 18.0 * s + 8.0 * s;
        Rect::new(self.panel.x + 14.0 * s, top, self.panel.w - 28.0 * s, self.panel.bottom() - 14.0 * s - top)
    }

    fn max_scroll(&self) -> f32 {
        (self.filtered().len() as f32 * 20.0 * self.scale - self.list_rect().h).max(0.0)
    }

    pub fn draw(&mut self, host: &dyn ClientHost, ui: &mut Ui, screen: &mut Screen, panel: Rect, s: f32, mouse: [f32; 2], dt: f32) {
        self.scale = s;
        self.caret += dt;
        if let Some(Kind::List { entries, .. }) = screen.option(self.option).map(|o| &o.kind)
            && self.entries.is_empty()
        {
            self.entries = entries(host);
        }
        let name = screen.option(self.option).map_or("", |o| o.name);
        let size = ui.size();
        self.panel = centred(panel, (220.0 * s).round(), (260.0 * s).round(), size);
        surface(ui, self.panel, s);
        let x = self.panel.x + 14.0 * s;
        let title = 11.0 * s;
        ui.text(Face::Regular, name, x, self.panel.y + 14.0 * s + title * 0.59043, title, th::LABEL);
        let search = Rect::new(x, self.panel.y + 14.0 * s + title + 8.0 * s, self.panel.w - 28.0 * s, 18.0 * s);
        ui.round(search.x, search.y, search.w, search.h, search.h / 2.0, alpha(th::FIELD_TINT, th::FIELD_TINT_ALPHA * 0.65));
        let ts = (search.h * 0.5).clamp(10.0 * s, 15.0 * s);
        let icon = search.h * 0.55;
        ui.icon(ft::ICON_SEARCH, search.x + search.h * 0.5 - icon / 2.0, search.cy() - icon / 2.0, icon, th::LABEL);
        let tx = search.x + search.h;
        let base = search.cy() + ts * 0.35;
        ui.text(Face::Regular, &self.search, tx, base, ts, th::LABEL);
        if self.caret.rem_euclid(1.0) < 0.5 {
            let cx = tx + text_width(Face::Regular, &self.search, ts);
            ui.rect(cx, search.cy() - ts * 0.35 - 1.5 * s, (1.0 * s).max(1.0 / ui.g), ts * 0.7 + 3.0 * s, th::LABEL);
        }
        let list = self.list_rect();
        let max = self.max_scroll();
        self.scroll_target = self.scroll_target.clamp(0.0, max);
        self.scroll = if self.thumb_drag.is_some() { self.scroll_target } else { approach(self.scroll, self.scroll_target, 18.0, dt).clamp(0.0, max) };
        let chosen = self.values(screen);
        let row = 20.0 * s;
        let filtered: Vec<Entry> = self.filtered().into_iter().cloned().collect();
        let text = 11.0 * s;
        if filtered.is_empty() {
            let message = "No matches";
            let w = text_width(Face::Regular, message, 10.0 * s);
            ui.text(Face::Regular, message, self.panel.cx() - w / 2.0, list.cy(), 10.0 * s, th::SECONDARY_LABEL);
            return;
        }
        let hovered = list.contains(mouse).then(|| ((mouse[1] - list.y + self.scroll) / row) as usize).filter(|&i| i < filtered.len());
        self.hover = approach(self.hover, if hovered.is_some() { 1.0 } else { 0.0 }, 18.0, dt);
        ui.push_clip(list.x, list.y, list.w, list.h);
        let first = (self.scroll / row) as usize;
        for (i, entry) in filtered.iter().enumerate().skip(first) {
            let y = list.y + i as f32 * row - self.scroll;
            if y > list.bottom() {
                break;
            }
            if hovered == Some(i) {
                ui.round(list.x, y, list.w, row, 5.0 * s, th::selected_row(self.hover));
            }
            let label = gfx::truncate(Face::Regular, &entry.name, text, list.w - 24.0 * s);
            ui.text(Face::Regular, &label, list.x + 6.0 * s, y + row / 2.0 + text * 0.59043 / 2.0, text, th::LABEL);
            if chosen.contains(&entry.id) {
                let c = 10.0 * s;
                ui.icon(ft::ICON_CHECK, list.right() - c - 6.0 * s, y + (row - c) / 2.0, c, th::ACCENT);
            }
        }
        ui.pop_clip();
        if max > 0.0 {
            let total = filtered.len() as f32 * row;
            let thumb = (list.h * list.h / total).max(16.0 * s);
            let y = list.y + (list.h - thumb) * self.scroll / max;
            ui.round(list.right() + 5.0 * s, y, 4.0 * s, thumb, 2.0 * s, alpha(0, 0.18));
        }
    }

    pub fn mouse_pressed(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2]) -> PopoverOutcome {
        if !self.panel.contains(mouse) {
            return PopoverOutcome::Close;
        }
        let s = self.scale;
        let list = self.list_rect();
        if mouse[0] >= list.right() && mouse[1] >= list.y && self.max_scroll() > 0.0 {
            self.thumb_drag = Some(mouse[1]);
            return PopoverOutcome::Keep;
        }
        if list.contains(mouse) {
            let i = ((mouse[1] - list.y + self.scroll) / (20.0 * s)) as usize;
            if i < self.filtered().len() {
                self.pressed = Some(i);
            }
        }
        let _ = screen;
        PopoverOutcome::Keep
    }

    pub fn mouse_released(&mut self, _host: &dyn ClientHost, screen: &mut Screen, mouse: [f32; 2]) {
        self.thumb_drag = None;
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        let list = self.list_rect();
        let i = ((mouse[1] - list.y + self.scroll) / (20.0 * self.scale)) as usize;
        if i != pressed || !list.contains(mouse) {
            return;
        }
        let Some(id) = self.filtered().get(i).map(|e| e.id.clone()) else {
            return;
        };
        // `toggleValue`
        let mut values = self.values(screen);
        match values.iter().position(|v| *v == id) {
            Some(at) => {
                values.remove(at);
            }
            None => values.push(id),
        }
        self.set(screen, values);
    }

    pub fn mouse_dragged(&mut self, mouse: [f32; 2]) {
        if let Some(from) = self.thumb_drag {
            let list = self.list_rect();
            let max = self.max_scroll();
            let total = self.filtered().len() as f32 * 20.0 * self.scale;
            let thumb = (list.h * list.h / total.max(1.0)).max(16.0 * self.scale);
            if list.h > thumb {
                self.scroll_target = (self.scroll_target + (mouse[1] - from) * max / (list.h - thumb)).clamp(0.0, max);
            }
            self.thumb_drag = Some(mouse[1]);
        }
    }

    pub fn mouse_scrolled(&mut self, _screen: &mut Screen, vertical: f64) {
        self.scroll_target = (self.scroll_target - vertical as f32 * 34.0 * self.scale).clamp(0.0, self.max_scroll());
    }

    pub fn key_pressed(&mut self, key: &str) -> PopoverOutcome {
        match key {
            "key.keyboard.escape" => return PopoverOutcome::Close,
            "key.keyboard.backspace" => {
                self.search.pop();
                self.scroll = 0.0;
                self.scroll_target = 0.0;
            }
            _ => {}
        }
        PopoverOutcome::Keep
    }

    pub fn char_typed(&mut self, c: char) {
        if !c.is_control() && self.search.chars().count() < 32 {
            self.search.push(c);
            self.scroll = 0.0;
            self.scroll_target = 0.0;
        }
    }
}
