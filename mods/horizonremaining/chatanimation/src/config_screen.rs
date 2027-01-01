//! EmLib 1.0.5 `config.ConfigScreen` (with `ConfigSliderWidget`, `util.widget.IconButtonWidget`,
//! `util.SmoothFloat`/`SmoothColor`) for ChatAnimation's `ModConfig`, which has only booleans, int
//! sliders and `@Comment` headers. Vanilla's `ContainerObjectSelectionList` is the list.
use std::cell::{Cell, RefCell};

use cloth::gfx::{colored, Cx, Dim, Gfx, KeyEvent};
use cloth::widgets::Button;
use mod_api::{ClientHost, CursorShape, DrawContext, Identifier, Text};

use crate::chat_animation::MOD_ID;
use crate::config::mod_config::{self, ModConfig, MAX, MIN};

const ROW_WIDTH: i32 = 380;
const BUTTON_WIDTH: i32 = 120;
const ITEM: i32 = 26;
const LIST_TOP: i32 = 24;
const SCROLL_RATE: f64 = 13.0;
const WHITE: u32 = 0xFFFF_FFFF;

/// The `ModConfig` fields, in declared order (`EmConfig.entries`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Messages,
    EnableMessageAnimation,
    FadeTimeMessage,
    EnableOpacity,
    RemoveMessageIndicator,
    Input,
    EnableTextFieldAnimation,
    FadeTimeTextField,
}

const FIELDS: [Field; 8] = [
    Field::Messages,
    Field::EnableMessageAnimation,
    Field::FadeTimeMessage,
    Field::EnableOpacity,
    Field::RemoveMessageIndicator,
    Field::Input,
    Field::EnableTextFieldAnimation,
    Field::FadeTimeTextField,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Bool(bool),
    Int(i32),
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Messages => "_messages",
            Field::EnableMessageAnimation => "enableMessageAnimation",
            Field::FadeTimeMessage => "fadeTimeMessage",
            Field::EnableOpacity => "enableOpacity",
            Field::RemoveMessageIndicator => "removeMessageIndicator",
            Field::Input => "_input",
            Field::EnableTextFieldAnimation => "enableTextFieldAnimation",
            Field::FadeTimeTextField => "fadeTimeTextField",
        }
    }

    fn comment(self) -> bool {
        matches!(self, Field::Messages | Field::Input)
    }

    /// `updateLocked`: an entry whose `@Requires` isn't met is left out.
    fn locked(self, c: &ModConfig) -> bool {
        match self {
            Field::FadeTimeMessage | Field::EnableOpacity => !c.enable_message_animation,
            Field::FadeTimeTextField => !c.enable_text_field_animation,
            _ => false,
        }
    }

    fn get(self, c: &ModConfig) -> Option<Value> {
        Some(match self {
            Field::Messages | Field::Input => return None,
            Field::EnableMessageAnimation => Value::Bool(c.enable_message_animation),
            Field::FadeTimeMessage => Value::Int(c.fade_time_message),
            Field::EnableOpacity => Value::Bool(c.enable_opacity),
            Field::RemoveMessageIndicator => Value::Bool(c.remove_message_indicator),
            Field::EnableTextFieldAnimation => Value::Bool(c.enable_text_field_animation),
            Field::FadeTimeTextField => Value::Int(c.fade_time_text_field),
        })
    }

    fn set(self, value: Value) {
        ModConfig::update(|c| match (self, value) {
            (Field::EnableMessageAnimation, Value::Bool(v)) => c.enable_message_animation = v,
            (Field::FadeTimeMessage, Value::Int(v)) => c.fade_time_message = v,
            (Field::EnableOpacity, Value::Bool(v)) => c.enable_opacity = v,
            (Field::RemoveMessageIndicator, Value::Bool(v)) => c.remove_message_indicator = v,
            (Field::EnableTextFieldAnimation, Value::Bool(v)) => c.enable_text_field_animation = v,
            (Field::FadeTimeTextField, Value::Int(v)) => c.fade_time_text_field = v,
            _ => {}
        });
    }

    fn default_value(self) -> Option<Value> {
        self.get(&mod_config::DEFAULT)
    }

    fn title(self) -> Text {
        Text::translate(&format!("{MOD_ID}.config.{}", self.name()), vec![])
    }

    /// `EntryInfo.getTooltip`: only the key the lang file has.
    fn tooltip(self) -> Option<Text> {
        (self == Field::RemoveMessageIndicator)
            .then(|| Text::translate(&format!("{MOD_ID}.config.{}.tooltip", self.name()), vec![]))
    }
}

/// `ConfigSliderWidget` (`AbstractSliderButton`).
struct Slider {
    dim: Dim,
    value: f64,
    focused: bool,
    can_change: bool,
    dragging: bool,
}

enum Widget {
    Toggle(Button),
    Slider(Slider),
}

struct Row {
    field: Field,
    widget: Option<(Widget, Button)>,
    y: i32,
    /// `SmoothFloat offsetX`, `bgAlpha`; `SmoothColor textColor`.
    offset_x: Option<f32>,
    bg_alpha: Option<f32>,
    color: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Done,
    Widget(usize),
    Reset(usize),
}

pub struct ConfigScreen {
    width: i32,
    height: i32,
    scroll: f64,
    rows: Vec<Row>,
    done: Button,
    focus: Option<Focus>,
    scrolling_bar: bool,
    drag_y: f64,
    needs_update: bool,
    closed: bool,
}

fn lerp_speed(ticks: f32) -> f32 {
    1.0 - (1.0f32 - 0.65).powf(ticks)
}

fn smooth(value: &mut Option<f32>, target: f32, ticks: f32) -> f32 {
    let from = value.unwrap_or(target);
    let v = from + lerp_speed(ticks) * (target - from);
    *value = Some(v);
    v
}

/// `ColorUtil.lerp`.
fn lerp_color(t: f32, from: u32, to: u32) -> u32 {
    let channel = |shift: u32| {
        let (a, b) = (((from >> shift) & 0xFF) as f32, ((to >> shift) & 0xFF) as f32);
        ((a + t * (b - a)) as u32) << shift
    };
    channel(24) | channel(16) | channel(8) | channel(0)
}

impl ConfigScreen {
    pub fn new() -> Self {
        let mut screen = ConfigScreen {
            width: 0,
            height: 0,
            scroll: 0.0,
            rows: Vec::new(),
            done: Button::new(200),
            focus: None,
            scrolling_bar: false,
            drag_y: 0.0,
            needs_update: false,
            closed: false,
        };
        screen.update_list();
        screen
    }

    /// `updateList`: new entries for the unlocked fields.
    fn update_list(&mut self) {
        let c = ModConfig::get();
        self.focus = None;
        self.rows = FIELDS
            .into_iter()
            .filter(|f| !f.locked(&c))
            .map(|field| {
                let widget = field.get(&c).map(|value| {
                    let widget = match value {
                        Value::Bool(_) => Widget::Toggle(Button::new(BUTTON_WIDTH)),
                        Value::Int(v) => Widget::Slider(Slider {
                            dim: Dim::new(0, 0, BUTTON_WIDTH, 20),
                            value: (f64::from(v - MIN) / f64::from(MAX - MIN)).clamp(0.0, 1.0),
                            focused: false,
                            can_change: false,
                            dragging: false,
                        }),
                    };
                    (widget, Button::new(20))
                });
                Row { field, widget, y: 0, offset_x: None, bg_alpha: None, color: None }
            })
            .collect();
    }

    /// `ConfigScreen.tick`.
    pub fn tick(&mut self) {
        if std::mem::take(&mut self.needs_update) {
            self.update_list();
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn bottom(&self) -> i32 {
        LIST_TOP + (self.height - 57)
    }

    fn content_height(&self) -> i32 {
        self.rows.len() as i32 * ITEM + 4
    }

    fn max_scroll(&self) -> f64 {
        f64::from((self.content_height() - (self.height - 57)).max(0))
    }

    fn scroller_height(&self) -> i32 {
        let h = self.height - 57;
        (h * h / self.content_height()).clamp(32, (h - 8).max(32))
    }

    fn scrollbar_x(&self) -> i32 {
        self.width - 6 - 4
    }

    fn row_left(&self) -> i32 {
        self.width / 2 - ROW_WIDTH / 2
    }

    fn layout(&mut self) {
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
        let right_x = self.width / 2 + ROW_WIDTH / 2;
        let button_left = right_x - BUTTON_WIDTH - 25;
        let top = LIST_TOP + 2 - self.scroll as i32;
        let c = ModConfig::get();
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.y = top + i as i32 * ITEM;
            if let Some((widget, reset)) = &mut row.widget {
                let dim = match widget {
                    Widget::Toggle(b) => &mut b.dim,
                    Widget::Slider(s) => &mut s.dim,
                };
                (dim.x, dim.y) = (button_left, row.y + 3);
                (reset.dim.x, reset.dim.y) = (right_x - 20, row.y + 3);
                // `updateButtons`: reset is active while the value isn't the default.
                reset.active = row.field.get(&c) != row.field.default_value();
                reset.focused = self.focus == Some(Focus::Reset(i));
                let focused = self.focus == Some(Focus::Widget(i));
                match widget {
                    Widget::Toggle(b) => b.focused = focused,
                    Widget::Slider(s) => {
                        s.focused = focused;
                        s.can_change &= focused;
                    }
                }
            }
        }
        self.done.dim = Dim::new(self.width / 2 - 100, self.height - 26, 200, 20);
        self.done.focused = self.focus == Some(Focus::Done);
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], ticks: f32, in_world: bool) {
        let [w, h] = draw.size();
        (self.width, self.height) = (w as i32, h as i32);
        self.layout();
        let (width, height, bottom) = (self.width, self.height, self.bottom());
        let (row_left, bar_x, max) = (self.row_left(), self.scrollbar_x(), self.max_scroll());
        let (thumb, content) = (self.scroller_height(), self.content_height());
        let cx = Cx { host, width, height };
        let (unused, hover, lines) = (Cell::new(None), Cell::new(None), Cell::new(None));
        let mut g = Gfx {
            cx: &cx,
            draw,
            mouse_x: mouse[0] as i32,
            mouse_y: mouse[1] as i32,
            a: ticks,
            tooltip: &unused,
            hover: &hover,
            lines: &lines,
            list: (LIST_TOP, bottom),
        };
        g.draw.blur_behind();
        g.draw.draw_menu_background([0.0, 0.0, width as f32, height as f32], in_world);
        // `super.extractRenderState`: the Done button.
        self.done.render(&mut g, &Text::translate("gui.done", vec![]));

        let in_list = g.mouse_x >= 0 && g.mouse_x < width && g.mouse_y >= LIST_TOP && g.mouse_y < bottom;
        let over_row = |y: i32, mx: i32, my: i32| mx >= row_left && mx < row_left + ROW_WIDTH && my >= y && my < y + ITEM;
        let hovered = if in_list {
            self.rows.iter().position(|r| !r.field.comment() && over_row(r.y, g.mouse_x, g.mouse_y))
        } else {
            None
        };

        let prefix = if in_world { "gui/inworld_" } else { "gui/" };
        let scrolled = self.scroll as i32;
        g.blit(&format!("{prefix}menu_list_background"), 0, LIST_TOP, [width as f32, (bottom + scrolled) as f32], width, bottom - LIST_TOP, [32, 32], WHITE);
        let c = ModConfig::get();
        let reset_icon = Identifier::from_parts("emlib", "textures/gui/sprites/reset.png").expect("a valid texture path");
        let mut tip: Option<Text> = None;
        if g.enable_scissor(0, LIST_TOP, width, bottom) {
            for (i, row) in self.rows.iter_mut().enumerate() {
                let y = row.y;
                if y + ITEM < LIST_TOP || y > bottom {
                    continue;
                }
                let over = hovered == Some(i);
                let offset_x = smooth(&mut row.offset_x, if over { 4.0 } else { 0.0 }, ticks);
                let bg_alpha = smooth(&mut row.bg_alpha, if over { 0.04 } else { 0.0 }, ticks);
                let target = if over || row.field.comment() { WHITE } else { 0xFFA6_A6A6 };
                let color = lerp_color(lerp_speed(ticks), row.color.unwrap_or(target), target);
                row.color = Some(color);

                let alpha = (bg_alpha * 255.0) as i32;
                if alpha > 0 {
                    g.fill(0, y, row_left + width, y + ITEM, ((alpha as u32) << 24) | 0x00FF_FFFF);
                }
                if let Some((widget, reset)) = &mut row.widget {
                    let value = row.field.get(&c);
                    let dim = match widget {
                        Widget::Toggle(b) => {
                            let on = value == Some(Value::Bool(true));
                            let (key, color) = if on { ("gui.yes", "green") } else { ("gui.no", "red") };
                            b.render(&mut g, &colored(Text::translate(key, vec![]), color));
                            b.dim
                        }
                        Widget::Slider(s) => {
                            let v = match value {
                                Some(Value::Int(v)) => v,
                                _ => 0,
                            };
                            let d = s.dim;
                            let over = g.mouse_over(d);
                            let background = if s.focused && !s.can_change { "widget/slider_highlighted" } else { "widget/slider" };
                            g.blit_sprite(background, d.x, d.y, d.width, d.height);
                            let handle = if over || s.can_change { "widget/slider_handle_highlighted" } else { "widget/slider_handle" };
                            g.blit_sprite(handle, d.x + (s.value * f64::from(d.width - 8)) as i32, d.y, 8, d.height);
                            g.scrolling_text(&Text::literal(format!("{v}ms")), d.x + 2, d.x_limit() - 2, d.y, d.y_limit(), WHITE);
                            if over {
                                g.request_cursor(if s.dragging { CursorShape::ResizeEw } else { CursorShape::PointingHand });
                            }
                            d
                        }
                    };
                    if let Some(t) = row.field.tooltip() {
                        if in_list && g.mouse_over(dim) {
                            tip = Some(t);
                        }
                    }
                    reset.render(&mut g, &Text::literal(""));
                    // A 12px icon centred in the 20px button.
                    g.image(&reset_icon, reset.dim.x + 4, reset.dim.y + 4, 12, 12);
                }
                if row.field.comment() {
                    g.centered_text(&row.field.title(), width / 2, y + 8, color);
                } else {
                    g.text(&row.field.title(), row_left + offset_x as i32, y + 8, color);
                }
            }
            g.disable_scissor();
        }
        g.blit(&format!("{prefix}header_separator"), 0, LIST_TOP - 2, [0.0, 0.0], width, 2, [32, 2], WHITE);
        g.blit(&format!("{prefix}footer_separator"), 0, bottom, [0.0, 0.0], width, 2, [32, 2], WHITE);
        if max > 0.0 {
            let view = bottom - LIST_TOP;
            let y = (self.scroll as i32 * (view - thumb) / (content - view)).max(0) + LIST_TOP;
            g.blit_sprite("widget/scroller_background", bar_x, LIST_TOP, 6, view);
            g.blit_sprite("widget/scroller", bar_x, y, 6, thumb);
            if g.mouse_x >= bar_x && g.mouse_x < bar_x + 6 && in_list {
                g.request_cursor(CursorShape::PointingHand);
            }
        }
        g.centered_text(&Text::literal("ChatAnimation"), width / 2, 8, WHITE);
        if let Some(tip) = tip {
            // `Tooltip.create`: wrapped at 170.
            let wrapped = match host.text_split(&tip, 170) {
                Ok(v) if !v.is_empty() => v,
                _ => vec![tip],
            };
            let _ = g.draw.gui_tooltip(&wrapped, mouse);
        }
    }

    /// `onClose` / the Done button: the caller saves and closes the screen.
    fn close(&mut self) {
        mod_config::save();
        self.closed = true;
    }

    fn set_value(&mut self, field: Field, value: Value) {
        let before = ModConfig::get();
        if field.get(&before) == Some(value) {
            return;
        }
        field.set(value);
        let after = ModConfig::get();
        if FIELDS.iter().any(|f| f.locked(&before) != f.locked(&after)) {
            self.needs_update = true;
        }
    }

    fn toggle(&mut self, i: usize) {
        let field = self.rows[i].field;
        if let Some(Value::Bool(v)) = field.get(&ModConfig::get()) {
            self.set_value(field, Value::Bool(!v));
        }
    }

    /// `ConfigSliderWidget.applyValue` after the knob moved to `position`.
    fn slide(&mut self, i: usize, position: f64) {
        let field = self.rows[i].field;
        let Some((Widget::Slider(s), _)) = &mut self.rows[i].widget else { return };
        let position = position.clamp(0.0, 1.0);
        if position != s.value {
            s.value = position;
            let v = (f64::from(MIN) + position * f64::from(MAX - MIN)) as i32;
            self.set_value(field, Value::Int(v));
        }
    }

    fn reset(&mut self, i: usize) {
        let field = self.rows[i].field;
        if let Some(value) = field.default_value() {
            self.set_value(field, value);
            self.needs_update = false;
            self.update_list();
        }
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, x: f64, y: f64, button: i32) {
        if self.closed || button != 0 {
            return;
        }
        self.layout();
        let cx = Cx { host, width: self.width, height: self.height };
        if self.done.dim.contains(x, y) {
            cx.play_down_sound();
            return self.close();
        }
        let bottom = self.bottom();
        if y < f64::from(LIST_TOP) || y >= f64::from(bottom) {
            return;
        }
        let bar = f64::from(self.scrollbar_x());
        if self.max_scroll() > 0.0 && x >= bar && x < bar + 6.0 {
            self.scrolling_bar = true;
            self.drag_y = y;
            return;
        }
        for i in 0..self.rows.len() {
            let Some((widget, reset)) = &mut self.rows[i].widget else { continue };
            if reset.active && reset.dim.contains(x, y) {
                cx.play_down_sound();
                return self.reset(i);
            }
            match widget {
                Widget::Toggle(b) if b.dim.contains(x, y) => {
                    cx.play_down_sound();
                    self.focus = Some(Focus::Widget(i));
                    return self.toggle(i);
                }
                Widget::Slider(s) if s.dim.contains(x, y) => {
                    s.dragging = true;
                    s.can_change = true;
                    let position = (x - f64::from(s.dim.x + 4)) / f64::from(s.dim.width - 8);
                    self.focus = Some(Focus::Widget(i));
                    return self.slide(i, position);
                }
                _ => {}
            }
        }
        self.focus = None;
    }

    pub fn mouse_dragged(&mut self, x: f64, y: f64, button: i32) {
        if self.closed || button != 0 {
            return;
        }
        self.layout();
        if self.scrolling_bar {
            let (max, bottom) = (self.max_scroll(), self.bottom());
            if y < f64::from(LIST_TOP) {
                self.scroll = 0.0;
            } else if y > f64::from(bottom) {
                self.scroll = max;
            } else {
                let view = f64::from(bottom - LIST_TOP);
                let ratio = (max.max(1.0) / (view - f64::from(self.scroller_height())).max(1.0)).max(1.0);
                self.scroll = (self.scroll + (y - self.drag_y) * ratio).clamp(0.0, max);
            }
            self.drag_y = y;
            return;
        }
        for i in 0..self.rows.len() {
            if let Some((Widget::Slider(s), _)) = &self.rows[i].widget {
                if s.dragging {
                    let position = (x - f64::from(s.dim.x + 4)) / f64::from(s.dim.width - 8);
                    return self.slide(i, position);
                }
            }
        }
    }

    pub fn mouse_released(&mut self, host: &dyn ClientHost) {
        self.scrolling_bar = false;
        for row in &mut self.rows {
            if let Some((Widget::Slider(s), _)) = &mut row.widget {
                // `AbstractSliderButton.onRelease` plays the click.
                if std::mem::take(&mut s.dragging) {
                    Cx { host, width: self.width, height: self.height }.play_down_sound();
                }
            }
        }
    }

    pub fn mouse_scrolled(&mut self, y: f64, dy: f64) {
        if self.closed || dy == 0.0 || y < f64::from(LIST_TOP) || y >= f64::from(self.bottom()) {
            return;
        }
        self.scroll = (self.scroll - dy * SCROLL_RATE).clamp(0.0, self.max_scroll());
    }

    /// Tab order: the Done button, then each entry's widgets (inactive ones skipped).
    fn move_focus(&mut self, backwards: bool) {
        self.layout();
        let mut order = vec![Focus::Done];
        for (i, row) in self.rows.iter().enumerate() {
            if let Some((_, reset)) = &row.widget {
                order.push(Focus::Widget(i));
                if reset.active {
                    order.push(Focus::Reset(i));
                }
            }
        }
        let n = order.len();
        let next = match self.focus.and_then(|f| order.iter().position(|o| *o == f)) {
            Some(at) if backwards => (at + n - 1) % n,
            Some(at) => (at + 1) % n,
            None if backwards => n - 1,
            None => 0,
        };
        self.focus_on(order[next]);
    }

    /// Arrow keys: up and down go to the same column of the next entry that has one (Done below the
    /// list), left and right between an entry's button and its reset button.
    fn arrow_focus(&mut self, key: &str) {
        self.layout();
        let widgets: Vec<usize> = (0..self.rows.len()).filter(|&i| self.rows[i].widget.is_some()).collect();
        let active = |i: usize| self.rows[i].widget.as_ref().is_some_and(|(_, r)| r.active);
        let next = match (self.focus, key) {
            (None, "down") => widgets.first().map(|&i| Focus::Widget(i)),
            (None, "up") => Some(Focus::Done),
            (Some(Focus::Done), "up") => widgets.last().map(|&i| Focus::Widget(i)),
            (Some(Focus::Widget(at)), "down") => Some(widgets.iter().find(|&&i| i > at).map_or(Focus::Done, |&i| Focus::Widget(i))),
            (Some(Focus::Widget(at)), "up") => widgets.iter().rev().find(|&&i| i < at).map(|&i| Focus::Widget(i)),
            (Some(Focus::Reset(at)), "down") => Some(widgets.iter().find(|&&i| i > at && active(i)).map_or(Focus::Done, |&i| Focus::Reset(i))),
            (Some(Focus::Reset(at)), "up") => widgets.iter().rev().find(|&&i| i < at && active(i)).map(|&i| Focus::Reset(i)),
            (Some(Focus::Widget(at)), "right") if active(at) => Some(Focus::Reset(at)),
            (Some(Focus::Reset(at)), "left") => Some(Focus::Widget(at)),
            _ => None,
        };
        if let Some(next) = next {
            self.focus_on(next);
        }
    }

    /// Focuses by keyboard, scrolling the entry into view.
    fn focus_on(&mut self, focus: Focus) {
        self.focus = Some(focus);
        if let Focus::Widget(i) | Focus::Reset(i) = focus {
            let top = self.rows[i].y - LIST_TOP - 2;
            let below = self.bottom() - self.rows[i].y - ITEM - 2;
            if top < 0 {
                self.scroll += f64::from(top);
            } else if below < 0 {
                self.scroll -= f64::from(below);
            }
            if let Some((Widget::Slider(s), _)) = &mut self.rows[i].widget {
                s.can_change = focus == Focus::Widget(i);
            }
        }
    }

    fn slider_takes_arrows(&self) -> bool {
        let Some(Focus::Widget(i)) = self.focus else { return false };
        matches!(&self.rows[i].widget, Some((Widget::Slider(s), _)) if s.can_change)
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) {
        if self.closed {
            return;
        }
        let e = KeyEvent { key, modifiers };
        let name = e.name().to_owned();
        match name.as_str() {
            "escape" => return self.close(),
            "tab" => return self.move_focus(modifiers & 1 != 0),
            "up" | "down" => return self.arrow_focus(&name),
            // A slider that takes the arrows keeps left and right.
            "left" | "right" if !self.slider_takes_arrows() => return self.arrow_focus(&name),
            _ => {}
        }
        let cx = Cx { host, width: self.width, height: self.height };
        match self.focus {
            Some(Focus::Done) if e.is_selection() => {
                cx.play_down_sound();
                self.close();
            }
            Some(Focus::Reset(i)) if e.is_selection() => {
                cx.play_down_sound();
                self.reset(i);
            }
            Some(Focus::Widget(i)) => match &mut self.rows[i].widget {
                Some((Widget::Toggle(_), _)) if e.is_selection() => {
                    cx.play_down_sound();
                    self.toggle(i);
                }
                Some((Widget::Slider(s), _)) if e.is_selection() => s.can_change = !s.can_change,
                Some((Widget::Slider(s), _)) if s.can_change && (name == "left" || name == "right") => {
                    let step = if name == "left" { -1.0 } else { 1.0 };
                    let position = s.value + step / f64::from(s.dim.width - 8);
                    self.slide(i, position);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

/// The open screen, and whether the Mods page's Config button opened it.
#[derive(Default)]
pub struct State {
    pub screen: Option<ConfigScreen>,
    pub from_mods_page: bool,
}

thread_local! {
    pub static SCREEN: RefCell<State> = RefCell::default();
}

/// Runs `f` on the screen while the mod's screen is the one open. `false` when it isn't.
pub fn with_screen(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen)) -> bool {
    if host.mod_screen() != Some(MOD_ID) {
        return false;
    }
    SCREEN.with_borrow_mut(|s| f(s.screen.get_or_insert_with(ConfigScreen::new)));
    true
}
