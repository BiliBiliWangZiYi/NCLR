//! `gui/widget/HsvColorPicker.java`, `gui/widget/field/DropdownTextField.java` and its
//! `ExpandingList`: the widget laid over a screen.

use std::rc::Rc;

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, colored};
use cloth::widgets::Button;
use mod_api::{SoundRef, Text};

use super::pages::parse_color;
use super::widgets::{Field, TEXT_ERROR};

const LIGHT: u32 = 0xFFA0_A0A0;
const DARK: u32 = 0xFF2C_2C2C;

pub enum Overlay {
    Color(Box<Picker>),
    Dropdown(Box<Dropdown>),
}

pub struct Picker {
    dim: Dim,
    hsv: [f32; 3],
    old: i32,
    set: Rc<dyn Fn(i32)>,
    hex: Field,
    focused: bool,
    held: Option<bool>,
    cursor_sv: [i32; 2],
    cursor_h: i32,
}

// The picker's fixed layout (BORDER 2, OUTLINE 1) at its minimum 200 by 80.
const HUE: Dim = Dim::new(85, 4, 12, 72);
const SV: Dim = Dim::new(3, 4, 78, 72);
const BOX: i32 = 98;

/// `Color.RGBtoHSB`.
fn to_hsb(color: i32) -> [f32; 3] {
    let [r, g, b] = [(color >> 16) & 0xFF, (color >> 8) & 0xFF, color & 0xFF];
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let bright = max as f32 / 255.0;
    let sat = if max != 0 { (max - min) as f32 / max as f32 } else { 0.0 };
    let mut hue = 0.0;
    if sat != 0.0 {
        let span = (max - min) as f32;
        let [rc, gc, bc] = [(max - r) as f32 / span, (max - g) as f32 / span, (max - b) as f32 / span];
        hue = if r == max { bc - gc } else if g == max { 2.0 + rc - bc } else { 4.0 + gc - rc } / 6.0;
        if hue < 0.0 {
            hue += 1.0;
        }
    }
    [hue, sat, bright]
}

/// `Color.HSBtoRGB`, without the alpha.
fn to_rgb([h, s, v]: [f32; 3]) -> i32 {
    let byte = |f: f32| (f * 255.0 + 0.5) as i32;
    let [r, g, b] = if s == 0.0 {
        [byte(v); 3]
    } else {
        let h = (h - h.floor()) * 6.0;
        let f = h - h.floor();
        let [p, q, t] = [v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f))];
        match h as i32 {
            0 => [byte(v), byte(t), byte(p)],
            1 => [byte(q), byte(v), byte(p)],
            2 => [byte(p), byte(v), byte(t)],
            3 => [byte(p), byte(q), byte(v)],
            4 => [byte(t), byte(p), byte(v)],
            _ => [byte(v), byte(p), byte(q)],
        }
    };
    (r << 16) | (g << 8) | b
}

impl Picker {
    fn cursors_from_hsv(&mut self) {
        self.cursor_h = HUE.y + (self.hsv[0] * HUE.height as f32) as i32;
        self.cursor_sv = [SV.x + (self.hsv[1] * SV.width as f32) as i32, SV.y + ((1.0 - self.hsv[2]) * SV.height as f32) as i32];
    }
    fn write_hex(&mut self) {
        let text = format!("#{:06X}", to_rgb(self.hsv));
        self.hex.edit.set_value(&text);
    }
    /// The typed colour moves the cursors.
    fn read_hex(&mut self) {
        if let Some(c) = parse_color(&self.hex.edit.value()) {
            self.hsv = to_hsb(c);
            self.cursors_from_hsv();
        }
    }
    fn follow(&mut self, x: f64, y: f64) {
        let (x, y) = ((x - f64::from(self.dim.x)) as i32, (y - f64::from(self.dim.y)) as i32);
        match self.held {
            Some(true) => {
                let y = y.clamp(HUE.y, HUE.y + HUE.height);
                self.hsv[0] = (y - HUE.y) as f32 / HUE.height as f32;
                self.cursor_h = y;
                self.write_hex();
            }
            Some(false) => {
                let (x, y) = (x.clamp(SV.x, SV.x + SV.width), y.clamp(SV.y, SV.y + SV.height));
                self.hsv[1] = (x - SV.x) as f32 / SV.width as f32;
                self.hsv[2] = 1.0 - (y - SV.y) as f32 / SV.height as f32;
                self.cursor_sv = [x, y];
                self.write_hex();
            }
            None => {}
        }
    }
    fn buttons(&self) -> [Dim; 2] {
        let interior = self.dim.width - 4;
        let cancel = interior - BOX - BOX / 2;
        let y = self.dim.y + 2 + self.dim.height - 4 - 20;
        let x = self.dim.x + 2 + BOX;
        [Dim::new(x, y, cancel, 20), Dim::new(x + cancel, y, interior - BOX - cancel, 20)]
    }
    fn hex_dim(&self) -> Dim {
        Dim::new(self.dim.x + 2 + BOX, self.dim.y + 2, self.dim.width - 4 - BOX, 20)
    }

    fn render(&mut self, g: &mut Gfx) {
        let d = self.dim;
        g.fill(0, 0, g.cx.width, g.cx.height, 0xA000_0000);
        g.fill(d.x, d.y, d.x_limit(), d.y_limit(), LIGHT);
        g.fill(d.x + 2, d.y + 2, d.x_limit() - 2, d.y_limit() - 2, DARK);
        g.fill(d.x + 2, d.y + 2, d.x + 2 + BOX, d.y_limit() - 2, LIGHT);
        let sv = SV.moved(d.x, d.y);
        g.fill(sv.x - 1, sv.y - 1, sv.x_limit() + 1, sv.y_limit() + 1, DARK);
        g.fill(sv.x, sv.y, sv.x_limit(), sv.y_limit(), 0xFFFF_FFFF);
        let hue = to_rgb([(self.cursor_h - HUE.y) as f32 / HUE.height as f32, 1.0, 1.0]) as u32;
        g.gradient_horizontal(sv.x, sv.y, sv.x_limit(), sv.y_limit(), hue, 0xFF00_0000 | hue);
        g.fill_gradient(sv.x, sv.y, sv.x_limit(), sv.y_limit(), 0, 0xFF00_0000);
        let y = d.y + self.cursor_sv[1].min(SV.y + SV.height - 1);
        g.fill(sv.x, y, sv.x_limit(), y + 1, LIGHT);
        let x = d.x + self.cursor_sv[0].min(SV.x + SV.width - 1);
        g.fill(x, sv.y, x + 1, sv.y_limit(), LIGHT);
        let h = HUE.moved(d.x, d.y);
        g.fill(h.x - 1, h.y - 1, h.x_limit() + 1, h.y_limit() + 1, DARK);
        const BANDS: [u32; 7] = [0xFFFF_0000, 0xFFFF_FF00, 0xFF00_FF00, 0xFF00_FFFF, 0xFF00_00FF, 0xFFFF_00FF, 0xFFFF_0000];
        for (i, pair) in BANDS.windows(2).enumerate() {
            let top = h.y + 12 * i as i32;
            g.fill_gradient(h.x, top, h.x_limit(), top + 12, pair[0], pair[1]);
        }
        let y = d.y + self.cursor_h.min(HUE.y + HUE.height - 1);
        g.fill(h.x, y, h.x_limit(), y + 1, LIGHT);

        let label = |key: &str| Text::literal(" ").append(Text::translate(format!("common.chatnotify.{key}"), vec![])).append(Text::literal(" "));
        let (new, old) = (label("new"), label("old"));
        let text_width = g.cx.width(&new).max(g.cx.width(&old)).min(d.width - 4 - BOX - 12);
        let width = d.width - 4 - BOX - text_width - 2;
        let height = d.height - 4 - 20 - 20 - 4;
        let x = d.x + 2 + BOX + text_width + 1;
        let top = d.y + 2 + 20 + 1;
        let first = height / 2;
        for (label, y, h, color) in [(new, top, first, to_rgb(self.hsv)), (old, top + first + 2, height - first, self.old)] {
            g.fill(x - 1, y - 1, x + width + 1, y + h + 1, LIGHT);
            g.fill(x, y, x + width, y + h, 0xFF00_0000 | color as u32);
            g.text(&label, x - text_width - 1, y + (h - 9) / 2, 0xFFFF_FFFF);
        }
        self.hex.edit.dim = self.hex_dim();
        self.hex.edit.text_color = match parse_color(&self.hex.edit.value()) {
            None => TEXT_ERROR,
            Some(_) if self.hsv[2] < 0.1 => 0xFFFF_FFFF,
            Some(c) => 0xFF00_0000 | c as u32,
        };
        self.hex.edit.render(g, None);
        for (dim, key) in self.buttons().into_iter().zip(["gui.cancel", "gui.done"]) {
            let mut button = Button::new(dim.width);
            button.dim = dim;
            button.render(g, &Text::translate(key, vec![]));
        }
    }

    /// False closes the picker.
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        self.held = None;
        if !self.dim.contains(e.x, e.y) {
            return false;
        }
        if self.hex_dim().contains(e.x, e.y) {
            if self.focused {
                self.hex.edit.mouse_clicked(cx, e);
            } else {
                self.focused = true;
                self.hex.edit.set_focused(cx, true);
            }
            return true;
        }
        self.focused = false;
        self.hex.edit.set_focused(cx, false);
        if e.button != 0 {
            return true;
        }
        if HUE.moved(self.dim.x, self.dim.y).contains(e.x, e.y) {
            self.held = Some(true);
            self.follow(e.x, e.y);
        } else if SV.moved(self.dim.x, self.dim.y).contains(e.x, e.y) {
            self.held = Some(false);
            self.follow(e.x, e.y);
        } else {
            let [cancel, done] = self.buttons();
            if cancel.contains(e.x, e.y) {
                cx.play_down_sound();
                return false;
            }
            if done.contains(e.x, e.y) {
                cx.play_down_sound();
                (self.set)(to_rgb(self.hsv));
                return false;
            }
        }
        true
    }
}

pub struct Dropdown {
    dim: Dim,
    set: Rc<dyn Fn(&str)>,
    options: Vec<String>,
    shown: Vec<usize>,
    field: Field,
    focused: bool,
    highlight: Option<usize>,
    scroll: f64,
    sound: bool,
    playing: Option<SoundRef>,
}

/// Rows of the list: one line of text each.
const LINE: i32 = 9;

impl Dropdown {
    fn filter(&mut self) {
        let value = self.field.edit.value();
        self.highlight = None;
        self.scroll = 0.0;
        self.shown = (0..self.options.len()).filter(|i| self.options[*i].contains(&value) && self.options[*i] != value).collect();
    }
    fn field_dim(&self) -> Dim {
        Dim::new(self.dim.x, self.dim.y, self.dim.width - 40, 20)
    }
    fn buttons(&self) -> [Dim; 2] {
        let x = self.dim.x + self.dim.width;
        [Dim::new(x - 40, self.dim.y, 20, 20), Dim::new(x - 20, self.dim.y, 20, 20)]
    }
    fn list_dim(&self) -> Dim {
        let max = self.dim.height - 21;
        Dim::new(self.dim.x, self.dim.y + 21, self.dim.width, (LINE * self.shown.len() as i32 + 6).min(max))
    }
    fn max_scroll(&self) -> f64 {
        (LINE * self.shown.len() as i32 + 4 - self.list_dim().height).max(0) as f64
    }
    fn open_list(&self) -> bool {
        self.focused && !self.shown.is_empty()
    }
    fn step(&mut self, by: i32) {
        let len = self.shown.len() as i32;
        let next = match self.highlight {
            None if by < 0 => len - 1,
            None => 0,
            Some(i) => (i as i32 + by).rem_euclid(len),
        };
        self.highlight = Some(next as usize);
        let top = f64::from(next * LINE);
        let room = f64::from(self.list_dim().height - LINE - 4);
        self.scroll = self.scroll.clamp(top - room, top).clamp(0.0, self.max_scroll());
        let value = self.options[self.shown[next as usize]].clone();
        self.field.edit.set_value(&value);
    }
    fn stop(&mut self, cx: &Cx) {
        if let Some(sound) = self.playing.take() {
            sound.stop(cx.host);
        }
    }

    fn render(&mut self, g: &mut Gfx) {
        self.field.edit.dim = self.field_dim();
        self.field.edit.text_color = super::widgets::TEXT_DEFAULT;
        self.field.edit.render(g, None);
        let labels = [colored(Text::literal("\u{274C}"), "red"), colored(Text::literal("\u{2714}"), "green")];
        for (dim, label) in self.buttons().into_iter().zip(labels) {
            let mut button = Button::new(dim.width);
            button.dim = dim;
            button.render(g, &label);
        }
        if !self.open_list() {
            return;
        }
        let list = self.list_dim();
        g.fill(list.x, list.y, list.x_limit(), list.y_limit(), 0xE000_0000);
        if g.enable_scissor(list.x, list.y, list.x_limit(), list.y_limit()) {
            for (row, &i) in self.shown.iter().enumerate() {
                let y = list.y + 2 + LINE * row as i32 - self.scroll as i32;
                if y + LINE < list.y || y > list.y_limit() {
                    continue;
                }
                if self.highlight == Some(row) {
                    g.fill(list.x + 2, y, list.x_limit() - 8, y + LINE, 0x9678_7878);
                }
                g.text(&Text::literal(self.options[i].clone()), list.x + 2, y, 0xFFFF_FFFF);
            }
            g.disable_scissor();
        }
        let max = self.max_scroll();
        if max > 0.0 {
            let content = LINE * self.shown.len() as i32 + 4;
            let thumb = (list.height * list.height / content).clamp(16.min(list.height), list.height);
            let y = list.y + (self.scroll as i32 * (list.height - thumb)) / max as i32;
            g.blit_sprite("widget/scroller_background", list.x_limit() - 6, list.y, 6, list.height);
            g.blit_sprite("widget/scroller", list.x_limit() - 6, y, 6, thumb);
        }
    }

    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        let list = self.list_dim();
        if self.field_dim().contains(e.x, e.y) {
            if self.focused {
                self.field.edit.mouse_clicked(cx, e);
            } else {
                self.focused = true;
                self.field.edit.set_focused(cx, true);
            }
        } else if self.open_list() && list.contains(e.x, e.y) {
            let row = ((e.y - f64::from(list.y + 2) + self.scroll) / f64::from(LINE)) as usize;
            if let Some(&i) = self.shown.get(row) {
                let value = self.options[i].clone();
                self.field.edit.set_value(&value);
                if self.sound {
                    self.stop(cx);
                    self.playing = cx.host.play_local_sound(&crate::effects::preview_sound(&value, None, 1.0, 1.0), 0);
                }
            }
        } else if self.dim.contains(e.x, e.y) {
            self.focused = false;
            self.field.edit.set_focused(cx, false);
            let [cancel, done] = self.buttons();
            if e.button == 0 && (cancel.contains(e.x, e.y) || done.contains(e.x, e.y)) {
                cx.play_down_sound();
                if done.contains(e.x, e.y) {
                    (self.set)(&self.field.edit.value());
                }
                self.stop(cx);
                return false;
            }
        } else {
            self.stop(cx);
            return false;
        }
        true
    }
}

impl Overlay {
    pub const COLOR_WIDTH: i32 = 200;
    pub const COLOR_HEIGHT: i32 = 80;
    pub const MIN_DROPDOWN_WIDTH: i32 = 80;
    pub const MIN_DROPDOWN_HEIGHT: i32 = 40;

    pub fn color(_cx: &Cx, x: i32, y: i32, value: i32, set: Rc<dyn Fn(i32)>) -> Overlay {
        let value = value & 0xFF_FFFF;
        let dim = Dim::new(x, y, Self::COLOR_WIDTH, Self::COLOR_HEIGHT);
        let hex = Field::new(&format!("#{value:06X}"), dim.width - 4 - BOX, 20, |_| {}).max(7);
        let mut picker = Picker { dim, hsv: to_hsb(value), old: value, set, hex, focused: false, held: None, cursor_sv: [0, 0], cursor_h: 0 };
        picker.cursors_from_hsv();
        Overlay::Color(Box::new(picker))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dropdown(cx: &Cx, x: i32, y: i32, w: i32, h: i32, get: Rc<dyn Fn() -> String>, set: Rc<dyn Fn(&str)>, options: Vec<String>, sound: bool) -> Overlay {
        let mut field = Field::new(&get(), w - 40, 20, |_| {}).max(240);
        field.edit.set_focused(cx, true);
        let dim = Dim::new(x, y, w, h);
        let mut dropdown = Dropdown { dim, set, options, shown: Vec::new(), field, focused: true, highlight: None, scroll: 0.0, sound, playing: None };
        dropdown.filter();
        Overlay::Dropdown(Box::new(dropdown))
    }

    pub fn render(&mut self, g: &mut Gfx) {
        match self {
            Overlay::Color(p) => p.render(g),
            Overlay::Dropdown(d) => d.render(g),
        }
    }
    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        match self {
            Overlay::Color(p) => p.mouse_clicked(cx, e),
            Overlay::Dropdown(d) => d.mouse_clicked(cx, e),
        }
    }
    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) {
        match self {
            Overlay::Color(p) => p.follow(e.x, e.y),
            Overlay::Dropdown(d) => {
                if d.focused {
                    d.field.edit.mouse_dragged(cx, e);
                }
            }
        }
    }
    pub fn mouse_released(&mut self) {
        if let Overlay::Color(p) = self {
            p.held = None;
        }
    }
    pub fn mouse_scrolled(&mut self, x: f64, y: f64, amount: f64) {
        if let Overlay::Dropdown(d) = self
            && d.open_list()
            && d.list_dim().contains(x, y)
        {
            d.scroll = (d.scroll - amount * f64::from(LINE) / 2.0).clamp(0.0, d.max_scroll());
        }
    }
    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        match self {
            Overlay::Color(p) => {
                if p.focused && p.hex.edit.key_pressed(cx, e) {
                    p.read_hex();
                }
            }
            Overlay::Dropdown(d) => {
                if d.focused {
                    match e.name() {
                        "tab" if !d.shown.is_empty() => d.step(if e.has_shift_down() { -1 } else { 1 }),
                        "up" if !d.shown.is_empty() => d.step(-1),
                        "down" if !d.shown.is_empty() => d.step(1),
                        _ => {
                            let before = d.field.edit.value();
                            d.field.edit.key_pressed(cx, e);
                            if d.field.edit.value() != before {
                                d.filter();
                            }
                        }
                    }
                }
            }
        }
        true
    }
    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        match self {
            Overlay::Color(p) => {
                if p.focused {
                    p.hex.edit.char_typed(cx, c);
                    p.read_hex();
                }
            }
            Overlay::Dropdown(d) => {
                if d.focused {
                    d.field.edit.char_typed(cx, c);
                    d.filter();
                }
            }
        }
    }
}
