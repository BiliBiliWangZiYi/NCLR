//! ukulib 2.2.1's `AbstractConfigScreen` (with `BaseConfigScreen`, `WidgetCreatorList`, `CyclingOption`
//! and `TextInputWidget`), drawn with vanilla's widget sprites. MPL-2.0, translated from uku3lig/ukulib.

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use cloth::widgets::{Button, EditBox};
use mod_api::{ClientHost, DrawContext, Text};
use std::cell::Cell;

const HEADER: i32 = 33;
const FOOTER: i32 = 33;

type CycleSetter = fn(&dyn ClientHost, usize);

pub enum Widget {
    Cycle { key: &'static str, values: Vec<Text>, index: usize, button: Button, setter: CycleSetter },
    Input { key: &'static str, edit: EditBox, convert: fn(&str) -> Option<f64>, setter: fn(&dyn ClientHost, f64), last: String },
}

impl Widget {
    pub fn cycle(key: &'static str, values: Vec<Text>, index: usize, setter: CycleSetter) -> Self {
        Widget::Cycle { key, values, index, button: Button::new(150), setter }
    }

    pub fn input(key: &'static str, value: &str, convert: fn(&str) -> Option<f64>, setter: fn(&dyn ClientHost, f64)) -> Self {
        let edit = EditBox::new(value, 150, 20);
        Widget::Input { key, edit, convert, setter, last: value.to_owned() }
    }

    fn valid(&self) -> bool {
        match self {
            Widget::Cycle { .. } => true,
            Widget::Input { edit, convert, .. } => convert(&edit.value()).is_some(),
        }
    }

    fn set_focused(&mut self, cx: &Cx, focused: bool) {
        match self {
            Widget::Cycle { button, .. } => button.focused = focused,
            Widget::Input { edit, .. } => edit.set_focused(cx, focused),
        }
    }

    /// `setResponder`: every change of a valid value reaches the setter.
    fn respond(&mut self, host: &dyn ClientHost) {
        if let Widget::Input { edit, convert, setter, last, .. } = self {
            let now = edit.value();
            if now != *last {
                if let Some(v) = convert(&now) {
                    setter(host, v);
                }
                *last = now;
            }
        }
    }

    fn cycle_by(&mut self, host: &dyn ClientHost, step: isize) {
        if let Widget::Cycle { values, index, setter, .. } = self {
            *index = (*index as isize + step).rem_euclid(values.len() as isize) as usize;
            setter(host, *index);
        }
    }
}

/// What a press asked the screen to do.
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Done,
    Reset,
}

pub struct ConfigScreen {
    title: &'static str,
    widgets: Vec<Widget>,
    reset: Button,
    done: Button,
    /// Index into `widgets`, then Reset, then Done.
    focused: Option<usize>,
    width: i32,
    height: i32,
    dragging: bool,
}

impl ConfigScreen {
    pub fn new(title: &'static str, widgets: Vec<Widget>) -> Self {
        let (reset, done) = (Button::new(150), Button::new(150));
        ConfigScreen { title, widgets, reset, done, focused: None, width: 0, height: 0, dragging: false }
    }

    /// `getInvalidOptions().isEmpty()`: whether `removed()` saves.
    pub fn valid(&self) -> bool {
        self.widgets.iter().all(Widget::valid)
    }

    fn arrange(&mut self, width: i32, height: i32) {
        (self.width, self.height) = (width, height);
        for (i, w) in self.widgets.iter_mut().enumerate() {
            let (x, y) = (width / 2 - 155 + 160 * (i as i32 % 2), HEADER + 4 + 25 * (i as i32 / 2));
            match w {
                Widget::Cycle { button, .. } => button.dim = Dim::new(x, y, 150, 20),
                Widget::Input { edit, .. } => edit.dim = Dim::new(x, y, 150, 20),
            }
        }
        let y = height - FOOTER + (FOOTER - 20) / 2;
        self.reset.dim = Dim::new(width / 2 - 154, y, 150, 20);
        self.done.dim = Dim::new(width / 2 + 4, y, 150, 20);
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], ticks: f32, in_world: bool) {
        let [w, h] = draw.size();
        let (width, height) = (w as i32, h as i32);
        self.arrange(width, height);
        self.done.active = self.valid();
        let cx = Cx { host, width, height };
        let (tooltip, hover, lines) = (Cell::new(None), Cell::new(None), Cell::new(None));
        let mut tip: Option<Vec<Text>> = None;
        {
            let mut g = Gfx {
                cx: &cx,
                draw,
                mouse_x: mouse[0] as i32,
                mouse_y: mouse[1] as i32,
                a: ticks,
                tooltip: &tooltip,
                hover: &hover,
                lines: &lines,
                list: (HEADER, height - FOOTER),
            };
            g.draw.blur_behind();
            g.draw.draw_menu_background([0.0, 0.0, width as f32, height as f32], in_world);
            let prefix = if in_world { "gui/inworld_" } else { "gui/" };
            let (top, bottom) = (HEADER, height - FOOTER);
            g.blit(&format!("{prefix}menu_list_background"), 0, top, [width as f32, bottom as f32], width, bottom - top, [32, 32], 0xFFFF_FFFF);
            g.blit(&format!("{prefix}header_separator"), 0, top - 2, [0.0, 0.0], width, 2, [32, 2], 0xFFFF_FFFF);
            g.blit(&format!("{prefix}footer_separator"), 0, bottom, [0.0, 0.0], width, 2, [32, 2], 0xFFFF_FFFF);
            g.centered_text(&Text::translate(self.title, vec![]), width / 2, (HEADER - 9) / 2, 0xFFFF_FFFF);
            for widget in &mut self.widgets {
                let valid = widget.valid();
                match widget {
                    Widget::Cycle { key, values, index, button, .. } => {
                        let message = Text::translate(
                            "options.generic_value",
                            vec![Text::translate(*key, vec![]), values[*index].clone()],
                        );
                        button.render(&mut g, &message);
                    }
                    Widget::Input { key, edit, .. } => {
                        edit.text_color = if valid { 0xFFE0_E0E0 } else { 0xFFDF_5050 };
                        edit.render(&mut g, None);
                        let suggestion = Text::translate(*key, vec![]);
                        let text = cx.string(&suggestion);
                        let d = edit.dim;
                        if !text.trim().is_empty() && cx.str_width(&format!("{}{text}", edit.value())) < d.width - 8 {
                            g.text(&suggestion, d.x + d.width - 4 - cx.str_width(&text), d.y + (d.height - 8) / 2, 0xFF80_8080);
                        }
                        if g.mouse_over(d) {
                            tip = Some(vec![suggestion]);
                        }
                    }
                }
            }
            self.reset.render(&mut g, &Text::translate("ukulib.option.reset", vec![]));
            self.done.render(&mut g, &Text::translate("gui.done", vec![]));
            if !self.done.active && g.mouse_over(self.done.dim) {
                let names: Vec<String> = self
                    .widgets
                    .iter()
                    .filter(|w| !w.valid())
                    .filter_map(|w| match w {
                        Widget::Input { key, .. } => Some(cx.string(&Text::translate(*key, vec![]))),
                        Widget::Cycle { .. } => None,
                    })
                    .collect();
                tip = Some(vec![Text::translate("ukulib.option.invalid", vec![Text::literal(names.join(", "))])]);
            }
        }
        if let Some(tip) = tip {
            let wrapped: Vec<Text> =
                tip.iter().flat_map(|l| host.text_split(l, 170).unwrap_or_else(|_| vec![l.clone()])).collect();
            let _ = draw.gui_tooltip(&wrapped, mouse);
        }
    }

    fn cx<'a>(&self, host: &'a dyn ClientHost) -> Cx<'a> {
        Cx { host, width: self.width, height: self.height }
    }

    fn focus(&mut self, cx: &Cx, to: Option<usize>) {
        for (i, w) in self.widgets.iter_mut().enumerate() {
            w.set_focused(cx, to == Some(i));
        }
        let n = self.widgets.len();
        self.reset.focused = to == Some(n);
        self.done.focused = to == Some(n + 1);
        self.focused = to;
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, e: &MouseEvent) -> Option<Action> {
        let cx = self.cx(host);
        if self.reset.clicked(&cx, e) {
            return Some(Action::Reset);
        }
        if self.done.clicked(&cx, e) {
            return Some(Action::Done);
        }
        let mut hit = None;
        for (i, w) in self.widgets.iter_mut().enumerate() {
            match w {
                Widget::Cycle { button, .. } => {
                    if button.clicked(&cx, e) {
                        let step = if cx.has_shift_down() { -1 } else { 1 };
                        w.cycle_by(host, step);
                        hit = Some(i);
                    }
                }
                Widget::Input { edit, .. } => {
                    if edit.mouse_clicked(&cx, e) {
                        self.dragging = true;
                        hit = Some(i);
                    }
                }
            }
        }
        self.focus(&cx, hit);
        None
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        let cx = self.cx(host);
        if self.dragging {
            for w in &mut self.widgets {
                if let Widget::Input { edit, .. } = w {
                    edit.mouse_dragged(&cx, e);
                }
            }
        }
    }

    pub fn mouse_released(&mut self) {
        self.dragging = false;
    }

    /// `CycleButton.mouseScrolled`.
    pub fn mouse_scrolled(&mut self, host: &dyn ClientHost, x: f64, y: f64, dy: f64) {
        for w in &mut self.widgets {
            if matches!(w, Widget::Cycle { button, .. } if button.dim.contains(x, y)) && dy != 0.0 {
                w.cycle_by(host, if dy > 0.0 { -1 } else { 1 });
            }
        }
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) -> Option<Action> {
        let cx = self.cx(host);
        let e = KeyEvent { key, modifiers };
        let n = self.widgets.len();
        match e.name() {
            "escape" => return Some(Action::Done),
            "tab" => {
                let count = n + 2;
                let step = if e.has_shift_down() { count - 1 } else { 1 };
                let mut to = self.focused.map_or(if step == 1 { 0 } else { count - 1 }, |f| (f + step) % count);
                if to == n + 1 && !self.done.active {
                    to = (to + step) % count;
                }
                self.focus(&cx, Some(to));
                return None;
            }
            _ => {}
        }
        if self.reset.key_pressed(&cx, &e) {
            return Some(Action::Reset);
        }
        if self.done.key_pressed(&cx, &e) {
            return Some(Action::Done);
        }
        let Some(w) = self.focused.and_then(|i| self.widgets.get_mut(i)) else { return None };
        match w {
            Widget::Cycle { button, .. } => {
                if button.key_pressed(&cx, &e) {
                    let step = if e.has_shift_down() { -1 } else { 1 };
                    w.cycle_by(host, step);
                }
            }
            Widget::Input { edit, .. } => {
                edit.key_pressed(&cx, &e);
                w.respond(host);
            }
        }
        None
    }

    pub fn char_typed(&mut self, host: &dyn ClientHost, c: char) {
        let cx = self.cx(host);
        for w in &mut self.widgets {
            if let Widget::Input { edit, .. } = w {
                edit.char_typed(&cx, c);
                w.respond(host);
            }
        }
    }
}
