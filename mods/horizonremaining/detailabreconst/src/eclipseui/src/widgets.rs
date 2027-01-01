//! `OptionWidget` and the four widgets the screen uses: `ToggleWidget`, `DropdownWidget`,
//! `SliderWidget` and `ColorPickerWidget`.

use std::rc::Rc;

use mod_api::Text;

use crate::gfx::{Dim, Gfx, LINE_HEIGHT, tr};
use crate::theme;

/// Java's `button == InputConstants.MOUSE_BUTTON_LEFT`, as Horizon's hooks number buttons.
pub const LEFT: i32 = 0;

type Get<T> = Rc<dyn Fn() -> T>;
type Set<T> = Rc<dyn Fn(T)>;

pub(crate) enum Control {
    Toggle { get: Get<bool>, set: Set<bool>, default: bool, progress: f32 },
    Dropdown { get: Get<usize>, set: Set<usize>, default: usize, labels: Vec<Text>, expanded: bool, hovered: Option<usize> },
    Slider { get: Get<f64>, set: Set<f64>, default: f64, min: f64, max: f64, step: f64, suffix: String, dragging: bool },
    Color { get: Get<i32>, set: Set<i32>, default: i32, presets: Vec<i32> },
}

pub struct OptionRow {
    pub(crate) name: Text,
    pub(crate) description: Option<Text>,
    pub(crate) dim: Dim,
    pub(crate) modified: bool,
    pub(crate) focused: bool,
    pub(crate) hovered: bool,
    pub(crate) control: Control,
}

fn row(name: Text, description: Text, control: Control) -> OptionRow {
    OptionRow { name, description: Some(description), dim: Dim::default(), modified: false, focused: false, hovered: false, control }
}

pub struct Toggle;
impl Toggle {
    pub fn new(name: Text, description: Text, get: impl Fn() -> bool + 'static, set: impl Fn(bool) + 'static, default: bool) -> OptionRow {
        let progress = if get() { 1.0 } else { 0.0 };
        row(name, description, Control::Toggle { get: Rc::new(get), set: Rc::new(set), default, progress })
    }
}

/// An enum's values as their formatter names them; `get`, `set` and `default` are ordinals.
pub struct Dropdown;
impl Dropdown {
    pub fn new(
        name: Text,
        description: Text,
        labels: Vec<Text>,
        get: impl Fn() -> usize + 'static,
        set: impl Fn(usize) + 'static,
        default: usize,
    ) -> OptionRow {
        row(name, description, Control::Dropdown { get: Rc::new(get), set: Rc::new(set), default, labels, expanded: false, hovered: None })
    }
}

pub struct Slider;
impl Slider {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: Text,
        description: Text,
        range: [f64; 3],
        get: impl Fn() -> f64 + 'static,
        set: impl Fn(f64) + 'static,
        default: f64,
        suffix: &str,
    ) -> OptionRow {
        let [min, max, step] = range;
        let control =
            Control::Slider { get: Rc::new(get), set: Rc::new(set), default, min, max, step, suffix: suffix.to_owned(), dragging: false };
        row(name, description, control)
    }
}

/// `allowAlpha` and `showHexInput` keep the builder's defaults (false, true).
pub struct ColorPicker;
impl ColorPicker {
    pub fn new(
        name: Text,
        description: Text,
        get: impl Fn() -> i32 + 'static,
        set: impl Fn(i32) + 'static,
        default: i32,
        presets: &[u32],
    ) -> OptionRow {
        let presets = presets.iter().map(|&c| c as i32).collect();
        row(name, description, Control::Color { get: Rc::new(get), set: Rc::new(set), default, presets })
    }
}

/// What the colour picker screen is opened with.
pub(crate) struct PickerRequest {
    pub name: Text,
    pub default: i32,
    pub presets: Vec<i32>,
    pub get: Get<i32>,
    pub set: Set<i32>,
}

fn interpolate(a: u32, b: u32, f: f32) -> u32 {
    if f <= 0.0 {
        return a;
    }
    if f >= 1.0 {
        return b;
    }
    let inverse = 1.0 - f;
    let channel = |shift: u32| (((a >> shift) & 0xFF) as f32 * inverse + ((b >> shift) & 0xFF) as f32 * f) as u32;
    (channel(24) << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Java's `Math.round(double)`.
fn java_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn slider_text(value: f64, step: f64, suffix: &str) -> String {
    let number = if step >= 1.0 {
        (value as i64).to_string()
    } else if step >= 0.1 {
        format!("{:.1}", (value.abs() * 10.0).round().copysign(value) / 10.0)
    } else {
        format!("{:.2}", (value.abs() * 100.0).round().copysign(value) / 100.0)
    };
    number + suffix
}

impl OptionRow {
    fn control_dim(&self) -> Dim {
        let label = self.dim.width * 50 / 100;
        Dim::new(self.dim.x + label + 4, self.dim.y, self.dim.width - label - 4, self.dim.height)
    }

    pub(crate) fn expanded(&self) -> bool {
        matches!(self.control, Control::Dropdown { expanded: true, .. })
    }

    pub(crate) fn close_expanded(&mut self) {
        if let Control::Dropdown { expanded, .. } = &mut self.control {
            *expanded = false;
        }
    }

    pub(crate) fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.close_expanded();
        }
    }

    /// `setValue` of the four widgets: an option counts as modified once a value changes it.
    fn set_toggle(&mut self, value: bool) {
        if let Control::Toggle { get, set, .. } = &self.control {
            let old = get();
            set(value);
            self.modified |= old != value;
        }
    }

    fn set_choice(&mut self, value: usize) {
        if let Control::Dropdown { get, set, labels, .. } = &self.control {
            if value < labels.len() {
                let old = get();
                set(value);
                self.modified |= old != value;
            }
        }
    }

    fn set_number(&mut self, value: f64) {
        if let Control::Slider { get, set, min, max, step, .. } = &self.control {
            let old = get();
            let value = value.clamp(*min, *max);
            let new = if *step <= 0.0 { value } else { java_round(value / step) * step };
            set(new);
            self.modified |= old != new;
        }
    }

    pub(crate) fn reset_to_default(&mut self) {
        match &self.control {
            Control::Toggle { default, .. } => self.set_toggle(*default),
            Control::Dropdown { default, .. } => self.set_choice(*default),
            Control::Slider { default, .. } => self.set_number(*default),
            Control::Color { set, default, .. } => set((*default & 0x00FF_FFFF) | 0xFF00_0000u32 as i32),
        }
        self.modified = false;
    }

    /// `AbstractWidget.extractRenderState` with `OptionWidget.renderWidget`.
    pub(crate) fn render(&mut self, g: &mut Gfx, mouse: [f64; 2]) {
        let dim = self.dim;
        self.hovered = dim.contains(mouse[0], mouse[1]);
        if self.hovered {
            g.rect(dim.x, dim.y, dim.width, dim.height, theme::CATEGORY_HOVER);
        }
        let x = dim.x + if self.modified { 12 } else { 4 };
        g.text(&self.name, x, dim.center_y() - LINE_HEIGHT / 2, theme::TEXT_PRIMARY, false);
        self.render_control(g);
        if self.modified {
            g.str("*", dim.x + 2, dim.center_y() - 4, theme::ACCENT_PRIMARY);
        }
    }

    fn render_control(&mut self, g: &mut Gfx) {
        let c = self.control_dim();
        let (focused, hovered_row) = (self.focused, self.hovered);
        let border = if focused { theme::ACCENT_PRIMARY } else { theme::BUTTON_BORDER };
        match &mut self.control {
            Control::Toggle { get, progress, .. } => {
                let value = get();
                let target = if value { 1.0 } else { 0.0 };
                *progress = if *progress < target { (*progress + 0.2).min(target) } else { (*progress - 0.2).max(target) };
                let (w, h) = (36, 16);
                let (x, y) = (c.x, c.center_y() - h / 2);
                g.rect(x, y, w, h, interpolate(theme::TOGGLE_OFF, theme::TOGGLE_ON, *progress));
                g.frame(x, y, w, h, border);
                let handle_x = x + 2 + ((w - 14 - 4) as f32 * *progress) as i32;
                g.rect(handle_x, y + 2, 14, 12, theme::TOGGLE_HANDLE);
                let text = tr(if value { "eclipseui.toggle.on" } else { "eclipseui.toggle.off" });
                g.text(&text, x + w + 6, c.center_y() - LINE_HEIGHT / 2, theme::TEXT_SECONDARY, false);
            }
            Control::Dropdown { get, labels, expanded, .. } => {
                let (x, y, w, h) = (c.x, c.center_y() - 8, c.width - 4, 16);
                let bg = if hovered_row { theme::BUTTON_BACKGROUND_HOVER } else { theme::BUTTON_BACKGROUND };
                g.rect(x, y, w, h, bg);
                g.frame(x, y, w, h, border);
                let text_y = y + (h - LINE_HEIGHT) / 2;
                if let Some(label) = labels.get(get()) {
                    g.text(label, x + 6, text_y, theme::TEXT_PRIMARY, false);
                }
                let arrow = if *expanded { "▲" } else { "▼" };
                let arrow_x = x + w - g.str_width(arrow) - 6;
                g.str(arrow, arrow_x, text_y, theme::TEXT_SECONDARY);
            }
            Control::Slider { get, min, max, step, suffix, .. } => {
                let value = get();
                let text = slider_text(value, *step, suffix);
                let slider_w = c.width - (g.str_width(&text) + 8) - 4;
                let (x, y) = (c.x, c.center_y() - 4);
                g.rect(x, y, slider_w, 8, theme::SLIDER_TRACK);
                let progress = if *max <= *min { 0.0 } else { (value - *min) / (*max - *min) };
                let filled = (slider_w as f64 * progress) as i32;
                if filled > 0 {
                    g.rect(x, y, filled, 8, theme::SLIDER_FILLED);
                }
                g.frame(x, y, slider_w, 8, border);
                let handle_x = x.max((x + filled - 3).min(x + slider_w - 6));
                let handle_y = c.center_y() - 7;
                g.rect(handle_x, handle_y, 6, 14, theme::SLIDER_HANDLE);
                g.frame(handle_x, handle_y, 6, 14, theme::BUTTON_BORDER);
                g.str(&text, x + slider_w + 8, c.center_y() - LINE_HEIGHT / 2, theme::TEXT_SECONDARY);
            }
            Control::Color { get, .. } => {
                let (size, color) = (16, get());
                let (x, y) = (c.x, c.center_y() - size / 2);
                g.rect(x, y, size, size, color as u32);
                g.frame(x, y, size, size, theme::BUTTON_BORDER);
                let hex = format!("#{:06X}", color as u32 & 0x00FF_FFFF);
                g.str(&hex, x + size + 6, c.center_y() - LINE_HEIGHT / 2, theme::TEXT_SECONDARY);
            }
        }
    }

    /// The dropdown's button, its list, and whether the list opens upwards.
    fn list_geometry(&self, screen_height: i32) -> Option<(Dim, i32, bool)> {
        let Control::Dropdown { labels, .. } = &self.control else { return None };
        let c = self.control_dim();
        let button = Dim::new(c.x, c.center_y() - 8, c.width - 4, 16);
        let height = labels.len() as i32 * 14;
        Some((button, height, button.limit_y() + height > screen_height - 10))
    }

    pub(crate) fn render_overlay(&mut self, g: &mut Gfx, mouse: [f64; 2], screen_height: i32) {
        if !self.expanded() {
            return;
        }
        let Some((button, height, up)) = self.list_geometry(screen_height) else { return };
        let Control::Dropdown { get, labels, hovered, .. } = &mut self.control else { return };
        let top = if up { button.y - height } else { button.limit_y() };
        g.rect(button.x, top, button.width, height, theme::BACKGROUND);
        g.frame(button.x, top, button.width, height, theme::BUTTON_BORDER);
        let current = get();
        for (i, label) in labels.iter().enumerate() {
            let y = top + i as i32 * 14;
            let over = crate::gfx::inside(mouse[0], mouse[1], button.x, y, button.width, 14);
            if over {
                *hovered = Some(i);
                g.rect(button.x + 1, y, button.width - 2, 14, theme::CATEGORY_HOVER);
            } else if i == current {
                g.rect(button.x + 1, y, button.width - 2, 14, theme::CATEGORY_SELECTED);
            }
            let color = if i == current { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY };
            g.text(label, button.x + 6, y + (14 - LINE_HEIGHT) / 2, color, false);
        }
    }

    /// `handleExpandedClick`, which looks for the list below the button even when it opened upwards.
    pub(crate) fn expanded_click(&mut self, mouse: [f64; 2], button: i32) -> bool {
        if !self.expanded() || button != LEFT {
            return false;
        }
        let c = self.control_dim();
        let (x, y, w) = (c.x, c.center_y() - 8 + 16, c.width - 4);
        let Control::Dropdown { labels, .. } = &self.control else { return false };
        for i in 0..labels.len() {
            if crate::gfx::inside(mouse[0], mouse[1], x, y + i as i32 * 14, w, 14) {
                self.set_choice(i);
                self.close_expanded();
                return true;
            }
        }
        false
    }

    fn value_from_mouse(&mut self, g_width: impl Fn(&str) -> i32, mouse_x: f64) {
        let c = self.control_dim();
        let Control::Slider { get, min, max, step, suffix, .. } = &self.control else { return };
        let track = c.width - (g_width(&slider_text(get(), *step, suffix)) + 8) - 4;
        let progress = ((mouse_x - c.x as f64) / track as f64).clamp(0.0, 1.0);
        let value = min + (max - min) * progress;
        self.set_number(value);
    }

    /// `handleMouseClicked`; a colour picker asks for its screen through `picker`.
    pub(crate) fn clicked(
        &mut self,
        g_width: impl Fn(&str) -> i32,
        mouse: [f64; 2],
        button: i32,
        screen_height: i32,
        picker: &mut Option<PickerRequest>,
    ) -> bool {
        if !self.dim.contains(mouse[0], mouse[1]) || button != LEFT {
            return false;
        }
        let c = self.control_dim();
        match &mut self.control {
            Control::Toggle { get, .. } => {
                let value = !get();
                self.set_toggle(value);
                true
            }
            Control::Dropdown { .. } => {
                let Some((b, height, up)) = self.list_geometry(screen_height) else { return false };
                if self.expanded() {
                    let top = if up { b.y - height } else { b.limit_y() };
                    for i in 0..height / 14 {
                        if crate::gfx::inside(mouse[0], mouse[1], b.x, top + i * 14, b.width, 14) {
                            self.set_choice(i as usize);
                            self.close_expanded();
                            return true;
                        }
                    }
                }
                let Control::Dropdown { expanded, .. } = &mut self.control else { return false };
                if b.contains(mouse[0], mouse[1]) {
                    *expanded = !*expanded;
                    self.focused = true;
                    return true;
                }
                std::mem::replace(expanded, false)
            }
            Control::Slider { dragging, .. } => {
                *dragging = true;
                self.focused = true;
                self.value_from_mouse(g_width, mouse[0]);
                true
            }
            Control::Color { get, set, default, presets } => {
                if !crate::gfx::inside(mouse[0], mouse[1], c.x, c.center_y() - 8, 16, 16) {
                    return false;
                }
                *picker = Some(PickerRequest {
                    name: self.name.clone(),
                    default: *default,
                    presets: presets.clone(),
                    get: get.clone(),
                    set: set.clone(),
                });
                self.focused = true;
                true
            }
        }
    }

    pub(crate) fn released(&mut self, button: i32) {
        if let Control::Slider { dragging, .. } = &mut self.control {
            if button == LEFT {
                *dragging = false;
            }
        }
    }

    pub(crate) fn dragged(&mut self, g_width: impl Fn(&str) -> i32, mouse_x: f64) -> bool {
        if matches!(self.control, Control::Slider { dragging: true, .. }) {
            self.value_from_mouse(g_width, mouse_x);
            return true;
        }
        false
    }

    /// `handleKeyPressed` of the focused widget; `key` is vanilla's name without `key.keyboard.`.
    pub(crate) fn key_pressed(&mut self, key: &str, picker: &mut Option<PickerRequest>) -> bool {
        if !self.focused {
            return false;
        }
        let select = key == "space" || key == "enter";
        match &mut self.control {
            Control::Toggle { get, .. } if select => {
                let value = !get();
                self.set_toggle(value);
                true
            }
            Control::Dropdown { get, labels, expanded, hovered, .. } => {
                let (count, current) = (labels.len(), get());
                if select {
                    if *expanded {
                        *expanded = false;
                        if let Some(i) = *hovered {
                            self.set_choice(i);
                        }
                    } else {
                        *expanded = true;
                    }
                    true
                } else if key == "left" {
                    self.set_choice((current + count - 1) % count);
                    true
                } else if key == "right" {
                    self.set_choice((current + 1) % count);
                    true
                } else if key == "escape" && *expanded {
                    *expanded = false;
                    true
                } else {
                    false
                }
            }
            Control::Slider { get, step, .. } if key == "left" || key == "right" => {
                let value = get() + if key == "left" { -*step } else { *step };
                self.set_number(value);
                true
            }
            Control::Color { get, set, default, presets } if select => {
                *picker = Some(PickerRequest {
                    name: self.name.clone(),
                    default: *default,
                    presets: presets.clone(),
                    get: get.clone(),
                    set: set.clone(),
                });
                true
            }
            _ => false,
        }
    }
}
