//! The vanilla widgets the Java screens build (`Button`, `ToggleButton`, `CustomSpriteButton`,
//! `LockIconButton`, `NumberFieldBox`, `SizeField`), over the library's `Button` and `EditBox`.

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use cloth::widgets::{Button, EditBox};
use mod_api::{CursorShape, GuiDraw, Identifier, Text};

/// The text field colour vanilla screens ask for (`ARGB.opaque(16777215)`).
pub const WHITE: u32 = 0xFFFF_FFFF;

/// `AbstractWidget`'s tooltip width.
const TOOLTIP_WIDTH: i32 = 170;

pub fn tr(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

pub fn red(text: Text) -> Text {
    cloth::gfx::colored(text, "red")
}

/// The tooltip of the widget under the mouse, drawn last.
pub fn tooltip(g: &mut Gfx, text: &Text) {
    let lines = g.cx.split(text, TOOLTIP_WIDTH);
    if !lines.is_empty() {
        let at = [g.mouse_x as f32, g.mouse_y as f32];
        let _ = g.draw.gui_tooltip(&lines, at);
    }
}

pub struct Btn {
    pub button: Button,
    pub label: Text,
    pub tooltip: Option<Text>,
    pub visible: bool,
}

impl Btn {
    pub fn new(x: i32, y: i32, width: i32, height: i32, label: Text) -> Self {
        let mut button = Button::new(width);
        button.dim = Dim::new(x, y, width, height);
        Btn { button, label, tooltip: None, visible: true }
    }

    pub fn tip(mut self, text: Text) -> Self {
        self.tooltip = Some(text);
        self
    }

    pub fn render(&self, g: &mut Gfx, hovered: &mut Option<Text>) {
        if !self.visible {
            return;
        }
        self.button.render(g, &self.label);
        if g.mouse_over(self.button.dim) {
            *hovered = self.tooltip.clone().or(hovered.take());
        }
    }

    /// A left click that presses it.
    pub fn clicked(&self, cx: &Cx, e: &MouseEvent) -> bool {
        self.visible && self.button.clicked(cx, e)
    }
}

pub fn yes_no(value: bool) -> Text {
    tr(if value { "gui.yes" } else { "gui.no" })
}

pub struct Toggle {
    pub btn: Btn,
    pub value: bool,
}

impl Toggle {
    pub fn new(x: i32, y: i32, value: bool) -> Self {
        Toggle { btn: Btn::new(x, y, 40, 20, yes_no(value)), value }
    }

    pub fn set(&mut self, value: bool) {
        self.value = value;
        self.btn.label = yes_no(value);
    }
}

fn sprite(g: &mut Gfx, name: &str, x: i32, y: i32, w: i32, h: i32, color: u32) {
    let Ok(id) = Identifier::parse(&format!("armorposer:textures/gui/sprites/widget/{name}.png")) else {
        return;
    };
    let _ = g.draw.gui_paint(&[GuiDraw::Texture {
        id,
        x,
        y,
        w,
        h,
        uv: [0.0, 0.0],
        src: [w, h],
        tex: [w, h],
        color,
    }]);
}

/// `CustomSpriteButton`: a 20 x 20 button with a centred icon.
pub struct SpriteBtn {
    pub btn: Btn,
    name: &'static str,
    size: (i32, i32),
    /// `WidgetSprites` with a disabled sprite of its own.
    has_disabled: bool,
    pub alpha: f32,
}

impl SpriteBtn {
    pub fn new(x: i32, y: i32, name: &'static str, size: (i32, i32), has_disabled: bool, tooltip: Text) -> Self {
        SpriteBtn { btn: Btn::new(x, y, 20, 20, Text::literal("")).tip(tooltip), name, size, has_disabled, alpha: 1.0 }
    }

    pub fn render(&self, g: &mut Gfx, hovered: &mut Option<Text>) {
        let d = self.btn.button.dim;
        let over = g.mouse_over(d);
        let lit = over || self.btn.button.focused;
        let active = self.btn.button.active;
        let background = match (active, lit) {
            (false, _) => "gui/sprites/widget/button_disabled",
            (true, true) => "gui/sprites/widget/button_highlighted",
            (true, false) => "gui/sprites/widget/button",
        };
        let color = ((self.alpha * 255.0) as u32) << 24 | 0x00FF_FFFF;
        g.draw.gui_nine_slice(background, d.rect(), color);
        let name = match (active, lit) {
            (false, _) if self.has_disabled => format!("{}_disabled", self.name),
            (_, true) => format!("{}_highlighted", self.name),
            _ => self.name.to_owned(),
        };
        let (w, h) = self.size;
        sprite(g, &name, d.x + d.width / 2 - w / 2, d.y + d.height / 2 - h / 2, w, h, color);
        if over {
            g.control_cursor(active, CursorShape::PointingHand);
            *hovered = self.btn.tooltip.clone();
        }
    }
}

/// `LockIconButton`: the padlock sprite is the whole button.
pub struct LockBtn {
    pub btn: Btn,
    pub locked: bool,
}

impl LockBtn {
    pub fn render(&self, g: &mut Gfx, hovered: &mut Option<Text>) {
        let d = self.btn.button.dim;
        let over = g.mouse_over(d);
        let state = if self.locked { "locked_button" } else { "unlocked_button" };
        let suffix = if !self.btn.button.active {
            "_disabled"
        } else if over || self.btn.button.focused {
            "_highlighted"
        } else {
            ""
        };
        g.blit_sprite(&format!("widget/{state}{suffix}"), d.x, d.y, d.width, d.height);
        if over {
            g.control_cursor(self.btn.button.active, CursorShape::PointingHand);
            *hovered = self.btn.tooltip.clone();
        }
    }
}

/// `NumberUtils.isParsable`.
pub fn is_parsable(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && !digits.ends_with('.')
        && digits.chars().filter(|c| *c == '.').count() <= 1
        && digits.chars().all(|c| c == '.' || c.is_numeric())
}

fn int_insert(text: &str) -> bool {
    text == "-" || is_parsable(text)
}

fn decimal_insert(text: &str) -> bool {
    text == "." || int_insert(text)
}

fn size_insert(text: &str) -> bool {
    text == "." || is_parsable(text)
}

/// `String.format("%.{decimals}f", value)`: halves round up, away from zero.
pub fn format_half_up(value: f32, decimals: usize) -> String {
    let value = f64::from(value);
    if !value.is_finite() {
        return value.to_string().replace("inf", "Infinity");
    }
    let text = format!("{}", value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(fraction.bytes().chain(std::iter::repeat(b'0')).take(decimals)).collect();
    if fraction.as_bytes().get(decimals).is_some_and(|d| *d >= b'5') {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let point = digits.len() - decimals;
    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');
    }
    out.extend(digits[..point].iter().map(|d| *d as char));
    if decimals > 0 {
        out.push('.');
        out.extend(digits[point..].iter().map(|d| *d as char));
    }
    out
}

pub enum Kind {
    /// `NumberFieldBox`.
    Number { scroll: f32, modulo: f32, decimals: usize, allow_decimal: bool },
    /// `SizeField`.
    Size { min: f64, max: f64 },
}

/// `NumberFieldBox` or `SizeField`.
pub struct NumField {
    pub edit: EditBox,
    pub kind: Kind,
    /// `AbstractWidget.active`: a click does nothing on an inactive field.
    pub active: bool,
    pub tooltip: Option<Text>,
}

impl NumField {
    fn new(x: i32, y: i32, width: i32, height: i32, kind: Kind) -> Self {
        let mut edit = EditBox::new("", width, height);
        edit.dim = Dim::new(x, y, width, height);
        edit.accepts = match kind {
            Kind::Number { allow_decimal: true, .. } => decimal_insert,
            Kind::Number { .. } => int_insert,
            Kind::Size { .. } => size_insert,
        };
        NumField { edit, kind, active: true, tooltip: None }
    }

    pub fn number(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self::new(x, y, width, height, Kind::Number { scroll: 1.0, modulo: 360.0, decimals: 0, allow_decimal: false })
    }

    pub fn size(x: i32, y: i32, width: i32, height: i32, min: f64, max: f64) -> Self {
        Self::new(x, y, width, height, Kind::Size { min, max })
    }

    /// The position fields: hundredths of a block.
    pub fn make_position(&mut self) {
        self.kind = Kind::Number { scroll: 0.01, modulo: i32::MAX as f32, decimals: 2, allow_decimal: true };
        self.edit.accepts = decimal_insert;
        self.set_max_length(6);
    }

    pub fn set_max_length(&mut self, max: usize) {
        self.edit.max_length = max;
        let value = self.edit.value();
        if value.chars().count() > max {
            self.edit.set_value(&value);
        }
    }

    /// `setValue`: the number as the field writes it.
    pub fn set_value(&mut self, value: f32) {
        let text = match self.kind {
            Kind::Number { decimals, .. } => format_half_up(value, decimals),
            Kind::Size { .. } => format_half_up(value, 2),
        };
        self.edit.set_value(&text);
    }

    /// `setValue(String.valueOf(double))`, which `Float.parseFloat` reads back.
    pub fn set_double(&mut self, value: f64) {
        self.set_value(value as f32);
    }

    pub fn float(&self) -> f32 {
        let fallback = if matches!(self.kind, Kind::Size { .. }) { 1.0 } else { 0.0 };
        self.edit.value().parse().unwrap_or(fallback)
    }

    /// What `insertText` does after inserting.
    fn after_insert(&mut self) {
        match self.kind {
            Kind::Number { .. } => {
                let value = self.float();
                if !(-360.0..=360.0).contains(&value) {
                    self.set_value(0.0);
                }
            }
            Kind::Size { .. } => self.clamp(),
        }
    }

    /// `SizeField.correctValue`.
    fn clamp(&mut self) {
        let Kind::Size { min, max } = self.kind else { return };
        let value = f64::from(self.float());
        if value > max {
            self.set_value(max as f32);
        } else if value < min {
            self.set_value(min as f32);
        }
    }

    pub fn can_consume_input(&self) -> bool {
        self.edit.is_focused() && self.edit.editable
    }

    /// `setFocused(false)` leaves the cursor at the end.
    pub fn set_focused(&mut self, cx: &Cx, focused: bool) {
        self.edit.set_focused(cx, focused);
        if !focused {
            self.edit.move_to_end();
        }
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        let inserts = e.is_paste() || e.is_cut();
        if !self.edit.key_pressed(cx, e) {
            return false;
        }
        if inserts {
            self.after_insert();
        }
        self.clamp();
        true
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        if !self.edit.char_typed(cx, c) {
            return false;
        }
        self.after_insert();
        true
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        self.active && self.edit.mouse_clicked(cx, e)
    }

    pub fn render(&mut self, g: &mut Gfx, hovered: &mut Option<Text>) {
        self.edit.render(g, None);
        if g.mouse_over(self.edit.dim) {
            *hovered = self.tooltip.clone();
        }
    }
}
