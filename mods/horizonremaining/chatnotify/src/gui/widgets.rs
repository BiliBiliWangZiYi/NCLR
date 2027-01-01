//! The widgets of `gui/widget/**` on vanilla's (from the vendored Cloth widgets).

use std::rc::Rc;

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, colored};
use cloth::widgets::{Button, EditBox, Slider};
use mod_api::Text;

use super::Ui;
use super::area::Area;

/// What a press does.
pub type Act = Rc<dyn Fn(&mut Ui, &Cx)>;

pub fn act(f: impl Fn(&mut Ui, &Cx) + 'static) -> Act {
    Rc::new(f)
}

pub const TEXT_DEFAULT: u32 = 0xFFE0_E0E0;
pub const TEXT_ERROR: u32 = 0xFFFF_5555;
pub const TEXT_PREVIEW: u32 = 0xFFAA_AAAA;

/// The message of what is wrong, or none.
pub type Validator = Rc<dyn Fn(&str) -> Option<Text>>;

/// `gui/widget/field/TextField.java` (and `FakeTextField` when it has `click`).
pub struct Field {
    pub edit: EditBox,
    pub hint: Text,
    responder: Rc<dyn Fn(&str)>,
    validators: Vec<Validator>,
    lenient: bool,
    pub error: Option<Text>,
    /// The colour it draws with while there is no error.
    color: Rc<dyn Fn(&str) -> u32>,
    history: Vec<String>,
    at: usize,
    pub click: Option<Act>,
    /// Set for a `MultiLineTextField`; `edit` then only holds its bounds and colour.
    pub area: Option<Box<Area>>,
    /// A field that keeps its focus and text over a rebuild (its number; 0 for none).
    pub keep: u8,
}

impl Field {
    pub fn new(value: &str, width: i32, height: i32, responder: impl Fn(&str) + 'static) -> Self {
        let mut edit = EditBox::new(value, width, height);
        edit.move_to_start();
        edit.set_value(value);
        Field {
            edit,
            hint: Text::literal(""),
            responder: Rc::new(responder),
            validators: Vec::new(),
            lenient: true,
            error: None,
            color: Rc::new(|_| TEXT_DEFAULT),
            history: vec![value.to_owned()],
            at: 0,
            click: None,
            area: None,
            keep: 0,
        }
    }

    pub fn keep(mut self, id: u8) -> Self {
        self.keep = id;
        self
    }

    pub fn max(mut self, length: usize) -> Self {
        let value = self.edit.value();
        self.edit.max_length = length;
        self.edit.set_value(&value);
        self
    }

    /// Makes it a multi-line box of this height.
    pub fn lines(mut self, height: i32, limit: usize) -> Self {
        self.area = Some(Box::new(Area::new(&self.edit.value(), limit)));
        self.edit.dim.height = height;
        self
    }

    pub fn value(&self) -> String {
        self.area.as_ref().map_or_else(|| self.edit.value(), |a| a.text())
    }

    pub fn hint(mut self, hint: Text) -> Self {
        self.hint = colored(hint, "#555555");
        self
    }

    pub fn check(mut self, validator: Validator) -> Self {
        self.validators.push(validator);
        self.validate();
        self
    }

    pub fn strict(mut self) -> Self {
        self.lenient = false;
        self
    }

    pub fn color(mut self, color: impl Fn(&str) -> u32 + 'static) -> Self {
        self.color = Rc::new(color);
        self
    }

    pub fn read_only(mut self) -> Self {
        self.edit.editable = false;
        self
    }

    fn validate(&mut self) -> bool {
        let value = self.value();
        self.error = self.validators.iter().find_map(|v| v(&value));
        self.error.is_none()
    }

    /// The typed text changed: history, validators, responder.
    pub fn changed(&mut self) {
        let value = self.value();
        if self.history.get(self.at) != Some(&value) {
            self.history.truncate(self.at + 1);
            self.history.push(value.clone());
            self.at = self.history.len() - 1;
        }
        if self.validate() || self.lenient {
            (self.responder)(&value);
        }
    }

    pub fn set(&mut self, value: &str) {
        if let Some(area) = &mut self.area {
            area.set(value);
        }
        self.edit.set_value(value);
        self.changed();
    }

    fn key(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        let before = self.value();
        let taken = match &mut self.area {
            Some(area) => area.key(cx, e, self.edit.dim),
            None => self.edit.key_pressed(cx, e),
        };
        if taken {
            if self.value() != before {
                self.changed();
            }
            return true;
        }
        if e.has_control_down() && !e.has_shift_down() {
            let step = match e.name() {
                "z" if self.at > 0 => self.at - 1,
                "y" if self.at + 1 < self.history.len() => self.at + 1,
                _ => return false,
            };
            self.at = step;
            let value = self.history[step].clone();
            self.set(&value);
            return true;
        }
        false
    }
}

pub enum Kind {
    /// A button; with `right` a `RightClickableButton`, with `confirm` a `ConfirmButton`.
    Button { label: Text, live: Option<Rc<dyn Fn() -> Text>>, press: Act, right: Option<Act>, confirm: Option<Text>, armed: bool, silent: bool },
    /// Left aligned wrapped lines that can be clicked (`MessageEntry`).
    Message { text: Text, press: Act },
    /// The options button: its three sprites.
    Image { press: Act },
    Field(Field),
    Slider { slider: Slider, label: Rc<dyn Fn() -> Text>, set: Rc<dyn Fn(f64)> },
    /// Centred, wrapped to the widget's width.
    Label { text: Text },
    /// `HsvColorPicker`-style swatch.
    Fill { color: u32 },
}

pub struct Widget {
    /// `y` is from the top of the row's content.
    pub dim: Dim,
    pub kind: Kind,
    pub tooltip: Option<Text>,
    pub active: bool,
}

impl Widget {
    fn of(x: i32, width: i32, height: i32, kind: Kind) -> Self {
        Widget { dim: Dim::new(x, 0, width, height), kind, tooltip: None, active: true }
    }
    pub fn button(x: i32, width: i32, label: Text, press: Act) -> Self {
        Self::of(x, width, 20, Kind::Button { label, live: None, press, right: None, confirm: None, armed: false, silent: false })
    }
    pub fn image(x: i32, width: i32, press: Act) -> Self {
        Self::of(x, width, 20, Kind::Image { press })
    }
    pub fn field(x: i32, width: i32, field: Field) -> Self {
        let height = field.edit.dim.height.max(20);
        Self::of(x, width, height, Kind::Field(field))
    }
    pub fn label(x: i32, width: i32, text: Text) -> Self {
        Self::of(x, width, 20, Kind::Label { text })
    }
    pub fn fill(x: i32, y: i32, width: i32, height: i32, color: u32) -> Self {
        let mut w = Self::of(x, width, height, Kind::Fill { color });
        w.dim.y = y;
        w
    }
    pub fn slider(x: i32, width: i32, value: f64, label: Rc<dyn Fn() -> Text>, set: Rc<dyn Fn(f64)>) -> Self {
        let mut slider = Slider::new(value.clamp(0.0, 1.0));
        slider.dim = Dim::new(x, 0, width, 20);
        Self::of(x, width, 20, Kind::Slider { slider, label, set })
    }
    pub fn live(mut self, f: impl Fn() -> Text + 'static) -> Self {
        if let Kind::Button { live, .. } = &mut self.kind {
            *live = Some(Rc::new(f));
        }
        self
    }
    pub fn message(x: i32, width: i32, height: i32, text: Text, press: Act) -> Self {
        Self::of(x, width, height, Kind::Message { text, press })
    }
    pub fn tip(mut self, tooltip: Text) -> Self {
        self.tooltip = Some(tooltip);
        self
    }
    pub fn off(mut self) -> Self {
        self.active = false;
        self
    }
    pub fn right(mut self, act: Act) -> Self {
        if let Kind::Button { right, .. } = &mut self.kind {
            *right = Some(act);
        }
        self
    }
    pub fn confirm(mut self, armed_label: Text) -> Self {
        if let Kind::Button { confirm, .. } = &mut self.kind {
            *confirm = Some(armed_label);
        }
        self
    }
    pub fn silent(mut self) -> Self {
        if let Kind::Button { silent, .. } = &mut self.kind {
            *silent = true;
        }
        self
    }

    pub fn render(&mut self, g: &mut Gfx, top: i32, focused: bool) {
        let mut d = self.dim;
        d.y += top;
        match &mut self.kind {
            Kind::Button { label, live, confirm, armed, .. } => {
                let mut b = Button::new(d.width);
                b.dim = d;
                b.active = self.active;
                b.focused = focused;
                let shown = match confirm {
                    Some(c) if *armed => c.clone(),
                    _ => live.as_ref().map_or_else(|| label.clone(), |f| f()),
                };
                b.render(g, &shown);
            }
            Kind::Image { .. } => {
                let sprite = match (self.active, g.mouse_over(d) || focused) {
                    (false, _) => "options_button_disabled",
                    (true, true) => "options_button_highlighted",
                    (true, false) => "options_button",
                };
                let id = cloth::gfx::identifier("chatnotify", &format!("textures/gui/sprites/widget/{sprite}.png"));
                g.image(&id, d.x, d.y, d.width, d.height);
            }
            Kind::Field(field) => {
                field.edit.dim = d;
                field.edit.text_color = if field.error.is_some() {
                    TEXT_ERROR
                } else if field.click.is_some() {
                    TEXT_PREVIEW
                } else {
                    (field.color)(&field.edit.value())
                };
                if let Some(area) = &mut field.area {
                    area.render(g, d, focused, field.edit.text_color, &field.hint);
                } else {
                    let hint = field.edit.value().is_empty().then(|| field.hint.clone()).filter(|_| !focused);
                    field.edit.render(g, None);
                    if let Some(hint) = hint {
                        g.text(&hint, d.x + 4, d.y + (d.height.min(20) - 8) / 2, 0xFFFF_FFFF);
                    }
                }
            }
            Kind::Slider { slider, label, .. } => {
                slider.dim = d;
                slider.render(g, &label());
            }
            Kind::Label { text } => {
                let lines = g.cx.split(text, d.width);
                let mut y = d.y + (d.height - 9 * lines.len().max(1) as i32) / 2;
                for line in &lines {
                    g.centered_text(line, d.x + d.width / 2, y, 0xFFFF_FFFF);
                    y += 9;
                }
            }
            Kind::Message { text, .. } => {
                for (i, line) in g.cx.split(text, d.width).iter().enumerate() {
                    g.text(line, d.x, d.y + 9 * i as i32, 0xFFFF_FFFF);
                }
            }
            Kind::Fill { color } => g.fill(d.x, d.y, d.x_limit(), d.y_limit(), *color),
        }
        let over = g.mouse_over(d);
        if over {
            if let Kind::Field(Field { error: Some(error), .. }) = &self.kind {
                g.tooltip.set(Some(error.clone()));
            } else if let Some(tip) = &self.tooltip {
                g.tooltip.set(Some(tip.clone()));
            }
        }
    }

    pub fn contains(&self, top: i32, x: f64, y: f64) -> bool {
        let mut d = self.dim;
        d.y += top;
        d.contains(x, y)
    }

    /// A click inside; the act to run, if any. True second when the widget takes the focus.
    pub fn click(&mut self, cx: &Cx, e: &MouseEvent) -> (Option<Act>, bool) {
        match &mut self.kind {
            Kind::Button { press, right, confirm, armed, silent, .. } => {
                let chosen = match e.button {
                    0 => Some(press.clone()),
                    1 => right.clone(),
                    _ => None,
                };
                let Some(chosen) = chosen.filter(|_| self.active) else { return (None, false) };
                if !*silent {
                    cx.play_down_sound();
                }
                if confirm.is_some() && !*armed && e.button == 0 {
                    *armed = true;
                    return (None, true);
                }
                (Some(chosen), true)
            }
            Kind::Message { press, .. } => (Some(press.clone()), false),
            Kind::Image { press } => {
                if e.button != 0 || !self.active {
                    return (None, false);
                }
                cx.play_down_sound();
                (Some(press.clone()), true)
            }
            Kind::Field(field) => {
                if let Some(click) = &field.click {
                    return (Some(click.clone()), false);
                }
                if !self.active || !field.edit.editable {
                    return (None, false);
                }
                match &mut field.area {
                    Some(area) => area.point(cx, e, field.edit.dim, false),
                    None => {
                        field.edit.mouse_clicked(cx, e);
                    }
                }
                (None, true)
            }
            Kind::Slider { slider, set, .. } => {
                if e.button == 0 && self.active && slider.mouse_clicked(cx, e) {
                    set(slider_value(slider));
                    return (None, true);
                }
                (None, false)
            }
            _ => (None, false),
        }
    }

    pub fn drag(&mut self, cx: &Cx, e: &MouseEvent) {
        match &mut self.kind {
            Kind::Field(field) => match &mut field.area {
                Some(area) => area.point(cx, e, field.edit.dim, true),
                None => {
                    field.edit.mouse_dragged(cx, e);
                }
            },
            Kind::Slider { slider, set, .. } => {
                if slider.mouse_dragged(e) {
                    set(slider_value(slider));
                }
            }
            _ => {}
        }
    }

    pub fn release(&mut self) {
        if let Kind::Slider { slider, .. } = &mut self.kind {
            slider.mouse_released();
        }
    }

    pub fn key(&mut self, cx: &Cx, e: &KeyEvent) -> (bool, Option<Act>) {
        match &mut self.kind {
            Kind::Field(field) => (field.key(cx, e), None),
            Kind::Slider { slider, set, .. } => {
                let taken = slider.key_pressed(e);
                if taken {
                    set(slider_value(slider));
                }
                (taken, None)
            }
            Kind::Button { press, .. } if e.is_selection() => {
                cx.play_down_sound();
                (true, Some(press.clone()))
            }
            _ => (false, None),
        }
    }

    pub fn typed(&mut self, cx: &Cx, c: char) -> bool {
        match &mut self.kind {
            Kind::Field(field) => {
                let before = field.value();
                let taken = match &mut field.area {
                    Some(area) => area.typed(cx, c, field.edit.dim),
                    None => field.edit.char_typed(cx, c),
                };
                if field.value() != before {
                    field.changed();
                }
                taken
            }
            _ => false,
        }
    }

    pub fn focus(&mut self, cx: &Cx, focused: bool) {
        match &mut self.kind {
            Kind::Field(field) => {
                if let Some(area) = &mut field.area {
                    area.focus(cx, focused);
                }
                field.edit.set_focused(cx, focused);
            }
            Kind::Button { armed, .. } if !focused => *armed = false,
            _ => {}
        }
    }
}

fn slider_value(slider: &Slider) -> f64 {
    slider.value
}
