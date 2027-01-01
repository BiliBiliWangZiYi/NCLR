//! `OptionsList` with its entries and option values, `SecondaryPopup` and `OptionsNav`.
use super::edit::EditBox;
use super::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent, colored};
use super::scroll::Scroll;
use crate::config::Id;
use crate::render::rounded;
use crate::state::cfg;
use crate::text::{has, i18n, join, lit, strip_codes, tr};
use mod_api::{CursorShape, ItemStack, Text};

const CARD_GAP: i32 = 8;
const CARD_HEIGHT: i32 = 42;
const CARD_HEIGHT_TALL: i32 = 46;
const CARD_BLEED: i32 = 3;
const CARD_SHADOW: i32 = 4;
const CARD_ICON_SIZE: i32 = 16;
const CARD_ARROW: i32 = 15;
const CARD_WIDGET_WIDTH: i32 = 29;
const MIN_CARD_WIDTH: i32 = 168;
const WHITE: u32 = 0xFFFF_FFFF;
const INACTIVE: u32 = 0xFFA0_A0A0;

pub fn on() -> Text {
    crate::text::colored(tr("options.on", []), 0xB9F6CA)
}
pub fn off() -> Text {
    crate::text::colored(tr("options.off", []), 0xFF8A80)
}

/// `Entry.makeKey`.
pub fn key(name: &str) -> String {
    format!("config.jade.{}", name.replace('/', "."))
}

/// The value of an option.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    B(bool),
    /// An enum value by its place.
    N(usize),
    F(f32),
    S(String),
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Adjust,
    IgnoreList(&'static str),
    /// A key by its place in `KEYS`.
    Key(usize),
    ReloadPlugins,
    Reset,
    UseProfile(usize),
    SaveProfile(usize),
}

/// One choice of a cycle button: its value, label and tooltip.
pub type Choice = (V, Text, Option<Text>);

pub enum Input {
    Cycle(Box<dyn Fn() -> Vec<Choice>>),
    Slider { min: f32, max: f32, align: fn(f32) -> f32 },
    /// The validator.
    Text(Box<dyn Fn(&str) -> bool>),
}

pub struct Bind {
    pub get: Box<dyn Fn() -> V>,
    pub set: Box<dyn Fn(&V)>,
    pub value: V,
    pub input: Input,
}

pub enum Kind {
    Button { label: Text, act: Act, tip: Option<Text> },
    /// `CycleButton.displayOnlyValue`.
    Cycle,
    /// `ToggleButton`.
    Toggle { pressed: bool },
    Slider { value: f64, dragging: bool, can_change: bool },
    Edit(EditBox),
}

/// `EntryWidget` with the `AbstractWidget` in it.
pub struct Widget {
    pub kind: Kind,
    pub dim: Dim,
    offset: [i32; 2],
    right: bool,
    pub visible: bool,
    pub active: bool,
}

impl Widget {
    /// `addWidget(widget, offsetX)`.
    pub fn new(kind: Kind, width: i32, height: i32, x: i32) -> Self {
        let dim = Dim::new(0, 0, width, height);
        Widget { kind, dim, offset: [x, -height / 2], right: true, visible: true, active: true }
    }
    pub fn left(mut self) -> Self {
        self.right = false;
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Title,
    Option,
    Profile(usize),
}

/// How a title wider than its place is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Overflow {
    None,
    Scrolling,
    Clamped,
}

pub struct Entry {
    pub row: Row,
    pub title: Text,
    raw_title: Text,
    max_width: i32,
    overflow: Overflow,
    rows: usize,
    messages: Vec<String>,
    pub description: Vec<Text>,
    pub id: Option<Id>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub secondary: bool,
    pub icon: Option<ItemStack>,
    card: bool,
    popup: bool,
    sized: bool,
    indent: i32,
    inline: bool,
    server_feature: bool,
    pub widgets: Vec<Widget>,
    pub bind: Option<Bind>,
    alpha: f32,
    pub dim: Dim,
}

impl Entry {
    pub fn new(cx: &Cx, row: Row, title: Text) -> Self {
        let overflow = match row {
            Row::Title => Overflow::None,
            Row::Option => Overflow::Scrolling,
            Row::Profile(_) => Overflow::Clamped,
        };
        let mut e = Entry {
            row,
            raw_title: title.clone(),
            title,
            max_width: 0,
            overflow,
            rows: 1,
            messages: Vec::new(),
            description: Vec::new(),
            id: None,
            parent: None,
            children: Vec::new(),
            secondary: false,
            icon: None,
            card: false,
            popup: false,
            sized: false,
            indent: 0,
            inline: false,
            server_feature: false,
            widgets: Vec::new(),
            bind: None,
            alpha: 1.0,
            dim: Dim::new(0, 0, 0, 0),
        };
        e.add_message(&cx.string(&e.title));
        e
    }
    pub fn add_message(&mut self, s: &str) {
        self.messages.push(strip_codes(s).to_lowercase());
    }
    fn add_message_key(&mut self, name: &str) {
        let k = key(&format!("{name}_extra_msg"));
        if has(&k) {
            self.add_message(&i18n(&k));
        }
    }
    pub fn describe(&mut self, cx: &Cx, t: Text) {
        self.add_message(&cx.string(&t));
        self.description.push(t);
    }
    fn is_title(&self) -> bool {
        self.row == Row::Title
    }
    /// `getContentX` and its like: the row less its padding of 2.
    fn content(&self) -> Dim {
        Dim::new(self.dim.x + 2, self.dim.y + 2, self.dim.width - 4, self.dim.height - 4)
    }
    pub fn text_width(&self, cx: &Cx) -> i32 {
        let w = cx.width(&self.title);
        if self.max_width > 0 && self.overflow != Overflow::None { w.min(self.max_width) } else { w }
    }
    fn text_x(&self, cx: &Cx) -> i32 {
        if self.is_title() {
            return (self.content().width - self.text_width(cx)) / 2 - 10;
        }
        if self.card {
            return if self.icon.is_none() { 6 } else { CARD_ICON_SIZE + 10 };
        }
        self.indent + 10
    }
    /// The title's place on screen, for the description.
    pub fn title_span(&self, cx: &Cx) -> [i32; 2] {
        let x = self.content().x + self.text_x(cx);
        [x, x + self.text_width(cx)]
    }
    fn widget_zone(&self) -> i32 {
        if !self.card {
            return match self.widgets.first() {
                Some(w) if self.popup => w.dim.width + 10,
                _ => 110,
            };
        }
        if self.inline { CARD_WIDGET_WIDTH + 8 } else { 8 }
    }
    /// `notifyResizeListeners`.
    fn resized(&mut self, cx: &Cx) {
        if self.overflow == Overflow::Scrolling {
            self.max_width = self.content().width - self.text_x(cx) - self.widget_zone();
        }
    }
    pub fn is_expandable(&self) -> bool {
        !self.secondary && !self.is_title() && !self.children.is_empty()
    }
    fn is_mouse_over(&self, x: f64, y: f64) -> bool {
        if self.card { self.dim.expanded(CARD_BLEED, CARD_BLEED).contains(x, y) } else { self.dim.contains(x, y) }
    }
    fn set_card(&mut self, card: bool) {
        self.card = card;
        let toggles = self.widgets.iter().any(|w| matches!(w.kind, Kind::Toggle { .. }));
        for w in self.widgets.iter_mut().filter(|_| toggles) {
            w.visible = matches!(w.kind, Kind::Toggle { .. }) == card;
        }
    }
    /// `applyPopupWidgets`.
    fn narrow_widgets(&mut self) {
        if !std::mem::replace(&mut self.sized, true) {
            for w in &mut self.widgets {
                w.dim.width = (w.dim.width - 10).max(20);
            }
        }
    }
    pub fn set_disabled(&mut self, disabled: bool) {
        for w in &mut self.widgets {
            w.active = !disabled;
            if let Kind::Edit(e) = &mut w.kind {
                e.editable = !disabled;
            }
        }
        if self.bind.is_some() {
            let raw = self.raw_title.clone();
            self.title = if disabled { colored(raw, "gray") } else { raw };
        }
    }
    pub fn set_server_feature(&mut self) {
        self.title = join([self.title.clone(), colored(lit("* "), "gray")]);
        self.server_feature = true;
    }
    fn choices(&self) -> Vec<Choice> {
        match self.bind.as_ref().map(|b| &b.input) {
            Some(Input::Cycle(f)) => f(),
            _ => Vec::new(),
        }
    }
    /// `SliderOptionValue.Slider.toScaled`.
    fn scaled(&self, value: f64) -> f32 {
        let Some(Bind { input: Input::Slider { min, max, align }, .. }) = &self.bind else { return 0.0 };
        let f = align(min + (max - min) * value as f32);
        rounded(f64::from(f), 2).parse().unwrap_or(f)
    }
    /// `Slider.setValue(float, false)`.
    fn move_slider(&mut self, to: f32) {
        let Some(Bind { input: Input::Slider { min, max, .. }, .. }) = &self.bind else { return };
        let place = f64::from(((to - min) / (max - min)).clamp(0.0, 1.0));
        for i in 0..self.widgets.len() {
            if let Kind::Slider { value, .. } = self.widgets[i].kind {
                if to != self.scaled(value) {
                    if let Kind::Slider { value, .. } = &mut self.widgets[i].kind {
                        *value = place;
                    }
                }
            }
        }
    }
    /// `updateValue`.
    pub fn update_value(&mut self) {
        let Some(b) = &mut self.bind else { return };
        let new = (b.get)();
        let changed = new != b.value;
        b.value = new.clone();
        match new {
            V::F(f) => self.move_slider(f),
            V::S(s) if changed => {
                for w in &mut self.widgets {
                    if let Kind::Edit(e) = &mut w.kind {
                        e.set_value(&s);
                    }
                }
            }
            _ => {}
        }
    }
    pub fn is_valid(&self) -> bool {
        let Some(Bind { input: Input::Text(ok), .. }) = &self.bind else { return true };
        self.widgets.iter().all(|w| !matches!(&w.kind, Kind::Edit(e) if !ok(&e.value())))
    }
    fn save(&mut self) {
        if let Some(b) = &self.bind {
            (b.set)(&b.value);
        }
    }
    fn draw_title(&self, g: &mut Gfx, x: i32, y: i32) {
        let w = self.text_width(g.cx);
        let full = g.cx.width(&self.title);
        if self.rows > 1 && full > self.max_width && self.max_width > 0 {
            // `MultiLineLabel.create(font, maxWidth, maxRows, message)`.
            let mut lines = g.cx.split(&self.title, self.max_width);
            if lines.len() > self.rows {
                lines.truncate(self.rows);
                if let Some(last) = lines.last_mut() {
                    *last = clip(g.cx, last, self.max_width);
                }
            }
            let top = y + (LINE_HEIGHT - lines.len() as i32 * LINE_HEIGHT) / 2;
            for (i, line) in lines.iter().enumerate() {
                g.text(line, x, top + i as i32 * LINE_HEIGHT, WHITE);
            }
        } else if full <= w {
            g.text(&self.title, x, y, WHITE);
        } else if self.overflow == Overflow::Clamped {
            let t = clip(g.cx, &self.title, w);
            g.text(&t, x, y, WHITE);
        } else {
            g.scrolling_text(&self.title, x, x + w, y, y + LINE_HEIGHT, WHITE);
        }
        // The hover text of `SERVER_FEATURE`.
        let star = g.cx.str_width("* ");
        if self.server_feature && self.rows == 1 && g.mouse_over(Dim::new(x + w - star, y, star, LINE_HEIGHT)) {
            g.tooltip = Some(tr("gui.jade.server_feature", []));
        }
    }
    fn draw_widget(&mut self, g: &mut Gfx, i: usize, focused: bool, keys: Option<usize>) {
        let choices = self.choices();
        let value = self.bind.as_ref().map(|b| b.value.clone());
        let hint = colored(self.raw_title.clone(), "dark_gray");
        let scaled = match self.widgets[i].kind {
            Kind::Slider { value, .. } => self.scaled(value),
            _ => 0.0,
        };
        let w = &mut self.widgets[i];
        if !w.visible {
            return;
        }
        let (d, active) = (w.dim, w.active);
        let hovered = g.mouse_over(d);
        match &mut w.kind {
            Kind::Button { label, act, tip } => {
                let label = match act {
                    Act::Key(k) => key_label(g.cx, *k, keys == Some(*k)),
                    _ => label.clone(),
                };
                button(g, d, &label, active, focused);
                if hovered && tip.is_some() {
                    g.tooltip = tip.clone();
                }
            }
            Kind::Cycle => {
                let at = choices.iter().position(|c| Some(&c.0) == value.as_ref()).unwrap_or(0);
                let single = self.id.is_none() && choices.len() < 2;
                let label = match choices.get(at) {
                    Some(c) if !single => c.1.clone(),
                    _ => tr("jade.unavailable", []),
                };
                button(g, d, &label, active && !single, focused);
                if hovered {
                    g.tooltip = choices.get(at).and_then(|c| c.2.clone()).or(g.tooltip.take());
                }
            }
            Kind::Toggle { pressed } => {
                let state = match (active, *pressed) {
                    (false, _) => "disabled",
                    (_, true) => "pressed",
                    _ if hovered => "hovered",
                    _ if focused => "focused",
                    _ => "normal",
                };
                let on = if value == Some(V::B(true)) { "on" } else { "off" };
                g.blit_sprite(&format!("jade:toggle/{on}_{state}"), d.x, d.y, d.width, d.height);
                if hovered {
                    g.control_cursor(active, CursorShape::PointingHand);
                }
            }
            Kind::Slider { value, dragging, can_change } => {
                let bar = if active && focused && !*can_change { "widget/slider_highlighted" } else { "widget/slider" };
                g.blit_sprite(bar, d.x, d.y, d.width, d.height);
                let on = active && (hovered || *can_change);
                let handle = if on { "widget/slider_handle_highlighted" } else { "widget/slider_handle" };
                g.blit_sprite(handle, d.x + (*value * f64::from(d.width - 8)) as i32, d.y, 8, d.height);
                let label = lit(rounded(f64::from(scaled), 2));
                let color = if active { WHITE } else { INACTIVE };
                g.scrolling_text(&label, d.x + 2, d.x_limit() - 2, d.y, d.y_limit(), color);
                if hovered {
                    let shape = if *dragging { CursorShape::ResizeEw } else { CursorShape::PointingHand };
                    g.control_cursor(active, shape);
                }
            }
            Kind::Edit(e) => {
                e.dim = d;
                e.render(g, active, &hint);
            }
        }
    }
    fn draw(&mut self, g: &mut Gfx, hovered: bool, focus: Option<usize>, keys: Option<usize>) {
        let old = g.alpha;
        g.alpha = old * self.alpha;
        let c = self.content();
        let tx = c.x + self.text_x(g.cx);
        if !self.card {
            let middle = c.y + c.height / 2;
            let ty = if self.is_title() { 0 } else { -3 };
            self.draw_title(g, tx, middle + ty);
            let zone = self.widget_zone();
            for i in 0..self.widgets.len() {
                let w = &mut self.widgets[i];
                w.dim.x = c.x + w.offset[0] + if w.right { c.width - zone } else { 0 };
                w.dim.y = middle + w.offset[1];
                self.draw_widget(g, i, focus == Some(i), keys);
            }
            g.alpha = old;
            return;
        }
        let expandable = self.is_expandable();
        let sprite = match (expandable, hovered) {
            (true, true) => "jade:card_background_expandable_hover",
            (true, false) => "jade:card_background_expandable",
            (false, true) => "jade:card_background_hover",
            (false, false) => "jade:card_background",
        };
        let d = self.dim;
        let edge = CARD_BLEED + CARD_SHADOW;
        g.blit_sprite(sprite, d.x - edge, d.y - edge, d.width + edge * 2, d.height + edge * 2);
        let icon_y;
        if self.inline {
            let middle = c.y + c.height / 2;
            icon_y = middle - CARD_ICON_SIZE / 2;
            self.draw_title(g, tx, middle - LINE_HEIGHT / 2);
            for i in 0..self.widgets.len() {
                let w = &mut self.widgets[i];
                w.dim.x = if w.right { c.x_limit() - w.dim.width - 4 } else { c.x + w.offset[0] };
                w.dim.y = middle - w.dim.height / 2;
                self.draw_widget(g, i, focus == Some(i), keys);
            }
        } else {
            icon_y = c.y + 1;
            self.draw_title(g, tx, c.y + 4);
            for i in 0..self.widgets.len() {
                let w = &mut self.widgets[i];
                w.dim = Dim::new(c.x + 4, c.y_limit() - 2 - w.dim.height, c.width - 8, w.dim.height);
                self.draw_widget(g, i, focus == Some(i), keys);
            }
        }
        if let Some(icon) = &self.icon {
            g.item(icon, c.x + 4, icon_y, CARD_ICON_SIZE);
        }
        if expandable {
            let x = d.x + (d.width - CARD_ARROW) / 2;
            g.blit_sprite("jade:card_arrow", x, d.y_limit() + CARD_BLEED - CARD_ARROW - 2, CARD_ARROW, CARD_ARROW);
        }
        g.alpha = old;
    }
}

/// `StringWidget.clipText`: cut with an ellipsis.
fn clip(cx: &Cx, t: &Text, width: i32) -> Text {
    let room = (width - cx.str_width("...")).max(0);
    let first = cx.split(t, room.max(1)).into_iter().next();
    join([first.unwrap_or_else(|| lit("")), lit("...")])
}

/// `Button.extractWidgetRenderState`.
pub fn button(g: &mut Gfx, d: Dim, label: &Text, active: bool, focused: bool) {
    let hovered = g.mouse_over(d);
    let sprite = match (active, hovered || focused) {
        (false, _) => "widget/button_disabled",
        (true, true) => "widget/button_highlighted",
        (true, false) => "widget/button",
    };
    g.blit_sprite(sprite, d.x, d.y, d.width, d.height);
    g.scrolling_text(label, d.x + 2, d.x_limit() - 2, d.y, d.y_limit(), if active { WHITE } else { INACTIVE });
    if hovered {
        g.control_cursor(active, CursorShape::PointingHand);
    }
}

/// `KeybindOptionButton.refresh`.
fn key_label(cx: &Cx, k: usize, selected: bool) -> Text {
    let name = crate::key_name(cx.host, crate::KEYS[k].0);
    if !selected {
        return name;
    }
    let mut inner = colored(name, "white");
    inner.style.underlined = Some(true);
    colored(join([lit("> "), inner, lit(" <")]), "yellow")
}

/// `SecondaryPopup`.
#[derive(Default)]
struct Popup {
    expanded: Option<usize>,
    fading: Option<usize>,
    sticky: bool,
    pending: Option<(usize, f64, f64, i64)>,
    dim: Dim,
    alpha: f32,
    slide: f32,
    fade_time: i64,
}

impl Popup {
    fn slide_offset(&self) -> i32 {
        ((self.slide - 1.0) * 8.0 + 0.5).floor() as i32
    }
    fn expand(&mut self, i: usize, sticky: bool) {
        (self.expanded, self.fading, self.sticky) = (Some(i), None, sticky);
        (self.alpha, self.slide) = (0.0, 0.0);
    }
    fn collapse(&mut self) {
        if let Some(i) = self.expanded.take() {
            (self.fading, self.sticky, self.slide) = (Some(i), false, 1.0);
        }
    }
    fn tick(&mut self) {
        let now = crate::now_ms();
        let step = (now - self.fade_time) as f32 / if cfg().general.debug { 500.0 } else { 100.0 };
        self.fade_time = now;
        if self.expanded.is_some() {
            self.alpha = (self.alpha + step).clamp(0.0, 1.0);
            self.slide = (self.slide + step).clamp(0.0, 1.0);
            self.fading = None;
        } else if self.fading.is_some() {
            self.alpha = (self.alpha - step).clamp(0.0, 1.0);
            if self.alpha <= 0.0 {
                self.fading = None;
            }
        }
    }
}

pub struct List {
    pub entries: Vec<Entry>,
    /// `children()`.
    pub shown: Vec<usize>,
    pub scroll: Scroll,
    cards: bool,
    popup: Popup,
    default_parent: Option<usize>,
    no_results: usize,
    pub current_title: Option<usize>,
    hovered: Option<usize>,
    pub selected: Option<usize>,
    /// The focused entry and its widget.
    pub focus: Option<(usize, usize)>,
    pub selected_key: Option<usize>,
    pub force_preview: Vec<usize>,
    /// The options set since the screen last looked.
    pub changed: Vec<usize>,
    /// `getLastInputType().isKeyboard()`.
    pub keyboard: bool,
}

impl List {
    pub fn new(cx: &Cx) -> Self {
        let mut scroll = Scroll::new(26);
        scroll.dim = Dim::new(120, 0, cx.width - 120, cx.height - 32);
        scroll.bar_x = cx.width - 6;
        List {
            entries: Vec::new(),
            shown: Vec::new(),
            scroll,
            cards: false,
            popup: Popup::default(),
            default_parent: None,
            no_results: usize::MAX,
            current_title: None,
            hovered: None,
            selected: None,
            focus: None,
            selected_key: None,
            force_preview: Vec::new(),
            changed: Vec::new(),
            keyboard: false,
        }
    }
    fn dim(&self) -> Dim {
        self.scroll.dim
    }
    fn card_row_width(&self) -> i32 {
        (self.dim().width - 16).min(900)
    }
    fn cards_per_row(&self) -> i32 {
        (self.card_row_width() / MIN_CARD_WIDTH).clamp(1, 3)
    }
    /// `setDisplayMode(CARD)`: only with room for two cards.
    pub fn use_cards(&mut self) {
        self.cards = self.cards_per_row() > 1;
    }
    fn row_width(&self) -> i32 {
        if self.cards { self.card_row_width() } else { self.dim().width.min(300) }
    }
    pub fn row_right(&self) -> i32 {
        self.row_left() + self.row_width()
    }
    /// The first widget after a title.
    pub fn first_after(&self, title: usize) -> Option<(usize, usize)> {
        let at = self.shown.iter().position(|i| *i == title)?;
        self.shown[at + 1..].iter().find_map(|i| self.focusable(*i).next())
    }
    fn row_left(&self) -> i32 {
        let d = self.dim();
        d.x + d.width / 2 - self.row_width() / 2
    }

    // ---- building -----------------------------------------------------------

    pub fn set_parent(&mut self, i: usize, parent: usize) {
        self.entries[i].parent = Some(parent);
        self.entries[parent].children.push(i);
        if self.entries[i].bind.is_some() && self.entries[parent].bind.is_some() {
            self.entries[i].indent = self.entries[parent].indent + 12;
        }
    }
    pub fn add(&mut self, e: Entry) -> usize {
        let i = self.entries.len();
        let title = e.is_title();
        self.entries.push(e);
        if title {
            self.default_parent = Some(i);
        } else if let Some(p) = self.default_parent {
            self.set_parent(i, p);
        }
        i
    }
    pub fn title(&mut self, cx: &Cx, name: &str) -> usize {
        let mut e = Entry::new(cx, Row::Title, tr(&key(name), []));
        e.add_message_key(name);
        let desc = key(&format!("{name}_desc"));
        if has(&desc) {
            e.describe(cx, tr(&desc, []));
        }
        self.add(e)
    }
    fn option(&mut self, cx: &Cx, name: &str, bind: Bind, inline: bool) -> usize {
        let mut e = Entry::new(cx, Row::Option, tr(&key(name), []));
        e.add_message_key(name);
        let desc = key(&format!("{name}_desc"));
        if has(&desc) {
            e.describe(cx, tr(&desc, []));
        }
        let (kind, h, w) = match &bind.input {
            Input::Cycle(_) => (Kind::Cycle, 20, 100),
            Input::Slider { .. } => (Kind::Slider { value: 0.0, dragging: false, can_change: false }, 20, 100),
            Input::Text(_) => {
                let V::S(s) = &bind.value else { unreachable!("a text option holds a string") };
                let mut b = EditBox::new(s, 98, 18);
                (b.text_at, b.inner) = ([4, 5], 90);
                (Kind::Edit(b), 18, 98)
            }
        };
        e.widgets.push(Widget::new(kind, w, h, 0));
        if inline {
            (e.inline, e.rows) = (true, 2);
            let mut t = Widget::new(Kind::Toggle { pressed: false }, CARD_WIDGET_WIDTH, 17, 0);
            t.visible = false;
            e.widgets.push(t);
        }
        e.bind = Some(bind);
        if let Some(V::F(v)) = e.bind.as_ref().map(|b| b.value.clone()) {
            // `fromScaled` in the constructor.
            e.move_slider(v);
        }
        self.add(e)
    }
    fn bind(get: impl Fn() -> V + 'static, set: impl Fn(&V) + 'static, input: Input) -> Bind {
        Bind { value: get(), get: Box::new(get), set: Box::new(set), input }
    }
    pub fn toggle(&mut self, cx: &Cx, name: &str, get: impl Fn() -> bool + 'static, set: impl Fn(bool) + 'static) -> usize {
        let choices = Input::Cycle(Box::new(|| vec![(V::B(true), on(), None), (V::B(false), off(), None)]));
        let bind = Self::bind(move || V::B(get()), move |v| set(*v == V::B(true)), choices);
        self.option(cx, name, bind, true)
    }
    /// `choices` of an enum given by its names.
    pub fn choices(
        &mut self,
        cx: &Cx,
        name: &str,
        names: &'static [&'static str],
        get: impl Fn() -> usize + 'static,
        set: impl Fn(usize) + 'static,
    ) -> usize {
        let option = name.to_owned();
        let make = move || {
            let one = |(i, n): (usize, &&str)| {
                let n = n.to_lowercase();
                let label = match n.as_str() {
                    "on" => on(),
                    "off" => off(),
                    _ => tr(&key(&format!("{option}_{n}")), []),
                };
                let desc = key(&format!("{option}_{n}_desc"));
                (V::N(i), label, has(&desc).then(|| process(tr(&desc, []))))
            };
            names.iter().enumerate().map(one).collect()
        };
        let set = move |v: &V| {
            if let V::N(i) = v {
                set(*i);
            }
        };
        self.option(cx, name, Self::bind(move || V::N(get()), set, Input::Cycle(Box::new(make))), false)
    }
    /// A `CycleOptionValue` over identifiers.
    pub fn ids(
        &mut self,
        cx: &Cx,
        name: &str,
        choices: impl Fn() -> Vec<Choice> + 'static,
        get: impl Fn() -> String + 'static,
        set: impl Fn(&str) + 'static,
    ) -> usize {
        let set = move |v: &V| {
            if let V::S(s) = v {
                set(s);
            }
        };
        self.option(cx, name, Self::bind(move || V::S(get()), set, Input::Cycle(Box::new(choices))), false)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn slider(
        &mut self,
        cx: &Cx,
        name: &str,
        get: impl Fn() -> f32 + 'static,
        set: impl Fn(f32) + 'static,
        [min, max]: [f32; 2],
        align: fn(f32) -> f32,
    ) -> usize {
        let set = move |v: &V| {
            if let V::F(f) = v {
                set(*f);
            }
        };
        self.option(cx, name, Self::bind(move || V::F(get()), set, Input::Slider { min, max, align }), false)
    }
    pub fn input(
        &mut self,
        cx: &Cx,
        name: &str,
        get: impl Fn() -> String + 'static,
        set: impl Fn(&str) + 'static,
        valid: impl Fn(&str) -> bool + 'static,
    ) -> usize {
        let set = move |v: &V| {
            if let V::S(s) = v {
                set(s);
            }
        };
        self.option(cx, name, Self::bind(move || V::S(get()), set, Input::Text(Box::new(valid))), false)
    }
    /// `OptionButton`.
    pub fn button(&mut self, cx: &Cx, title: Text, label: Text, act: Act) -> usize {
        let mut e = Entry::new(cx, Row::Option, title);
        if !matches!(act, Act::Key(_)) {
            e.add_message(&cx.string(&label));
        }
        e.widgets.push(Widget::new(Kind::Button { label, act, tip: None }, 100, 20, 0));
        self.add(e)
    }

    // ---- layout -------------------------------------------------------------

    fn layout(&mut self, cx: &Cx) {
        let (left, width, top) = (self.row_left(), self.row_width(), self.dim().y);
        let scroll = self.scroll.amount as i32;
        if !self.cards {
            for (n, i) in self.shown.iter().enumerate() {
                let e = &mut self.entries[*i];
                e.dim = Dim::new(left, top + 2 - scroll + n as i32 * 26, width, 26);
                e.resized(cx);
            }
            self.scroll.content = self.shown.len() as i32 * 26 + 4;
            return;
        }
        let per_row = self.cards_per_row();
        let card = (width - CARD_GAP * (per_row - 1)) / per_row;
        let start = top + 2 + CARD_BLEED - scroll;
        let mut y = start;
        let mut row: Vec<usize> = Vec::new();
        for i in self.shown.clone() {
            if self.entries[i].secondary {
                continue;
            }
            if self.entries[i].is_title() {
                y = self.place_row(cx, &mut row, left, card, y);
                let e = &mut self.entries[i];
                e.set_card(false);
                e.dim = Dim::new(left, y, width, 26);
                y += 26 + CARD_GAP;
                continue;
            }
            self.entries[i].set_card(true);
            row.push(i);
            if row.len() as i32 >= per_row {
                y = self.place_row(cx, &mut row, left, card, y);
            }
        }
        y = self.place_row(cx, &mut row, left, card, y);
        self.layout_popup(cx, left, width);
        self.scroll.content = y - start + 4;
    }
    fn place_row(&mut self, cx: &Cx, row: &mut Vec<usize>, left: i32, width: i32, y: i32) -> i32 {
        let tall = |e: &Entry| if e.inline { CARD_HEIGHT } else { CARD_HEIGHT_TALL };
        let Some(h) = row.iter().map(|i| tall(&self.entries[*i])).max() else { return y };
        for (n, i) in row.drain(..).enumerate() {
            let e = &mut self.entries[i];
            e.dim = Dim::new(left + n as i32 * (width + CARD_GAP), y, width, h);
            e.resized(cx);
        }
        y + h + CARD_GAP
    }
    /// `SecondaryPopup.effectiveEntry`.
    fn popup_entry(&mut self) -> Option<usize> {
        let p = &self.popup;
        let found = [p.expanded, p.fading].into_iter().flatten().find(|i| self.shown.contains(i));
        if found.is_none() {
            (self.popup.expanded, self.popup.fading) = (None, None);
        }
        found
    }
    fn popup_options(&mut self) -> Vec<usize> {
        self.popup_entry().map_or_else(Vec::new, |i| self.entries[i].children.clone())
    }
    fn layout_popup(&mut self, cx: &Cx, left: i32, width: i32) {
        let options = self.popup_options();
        for i in &self.shown {
            let e = &mut self.entries[*i];
            if e.secondary && !options.contains(i) {
                (e.dim.y, e.dim.height) = (-100_000, 0);
            }
        }
        self.popup.dim = Dim::new(0, 0, 0, 0);
        let Some(of) = self.popup_entry().filter(|_| !options.is_empty()) else { return };
        let of = self.entries[of].dim;
        let w = width.min(of.width.max(220));
        let x = of.x.min(left + width - w).max(left);
        let mut y = of.y_limit() + CARD_BLEED * 2;
        let h = 6 + options.len() as i32 * 26;
        let d = self.dim();
        if y + h > d.y_limit() {
            y = d.y.max(d.y_limit() - h);
        }
        self.popup.dim = Dim::new(x, y, w, h);
        let mut at = y + 3 + self.popup.slide_offset();
        for i in options {
            let e = &mut self.entries[i];
            e.set_card(false);
            e.popup = true;
            e.narrow_widgets();
            if e.bind.is_some() {
                e.indent = 0;
            }
            e.dim = Dim::new(x, at, w, 26);
            e.resized(cx);
            at += 26;
        }
    }

    // ---- search -------------------------------------------------------------

    /// `updateSearch`; true when the shown rows changed.
    pub fn update_search(&mut self, cx: &Cx, search: &str) -> bool {
        if self.no_results == usize::MAX {
            let mut e = Entry::new(cx, Row::Title, colored(tr("gui.jade.no_results", []), "gray"));
            e.messages.clear();
            self.no_results = self.entries.len();
            self.entries.push(e);
        }
        let (result, expand) = self.collect_search(search);
        if result == self.shown {
            return false;
        }
        self.shown = result;
        self.focus = None;
        self.popup = Popup { fade_time: self.popup.fade_time, ..Popup::default() };
        if let Some(i) = expand {
            self.popup.expand(i, true);
        }
        self.layout(cx);
        self.scroll.force(0.0);
        self.layout(cx);
        true
    }
    fn collect_search(&self, search: &str) -> (Vec<usize>, Option<usize>) {
        let all = || (0..self.entries.len()).filter(|i| *i != self.no_results);
        let e = |i: usize| &self.entries[i];
        let mut out = Vec::new();
        if search.trim().is_empty() {
            for i in all() {
                if self.cards && e(i).secondary {
                    continue;
                }
                out.push(i);
                if self.cards && !e(i).is_title() {
                    out.extend(&e(i).children);
                }
            }
            return (out, None);
        }
        let search = search.to_lowercase();
        let words: Vec<&str> = search.split_whitespace().collect();
        let matches = |i: usize| words.iter().all(|w| e(i).messages.iter().any(|m| m.contains(w)));
        if self.cards {
            let found: Vec<usize> = all()
                .filter(|i| !e(*i).secondary && !e(*i).is_title())
                .filter(|i| matches(*i) || e(*i).children.iter().any(|c| matches(*c)))
                .collect();
            let mut last = None;
            for i in &found {
                let title = e(*i).parent.filter(|p| e(*p).is_title());
                if title.is_some() && title != last {
                    out.extend(title);
                    last = title;
                }
                out.push(*i);
                out.extend(&e(*i).children);
            }
            if found.is_empty() {
                out.push(self.no_results);
            }
            let expand = (found.len() == 1 && !e(found[0]).children.is_empty()).then(|| found[0]);
            return (out, expand);
        }
        let mut matched = vec![false; self.entries.len()];
        for i in all().filter(|i| matches(*i)) {
            let mut down = vec![i];
            while let Some(i) = down.pop() {
                matched[i] = true;
                down.extend(&e(i).children);
            }
            let mut up = e(i).parent;
            while let Some(i) = up {
                matched[i] = true;
                up = e(i).parent;
            }
        }
        out.extend(all().filter(|i| matched[*i]));
        if out.is_empty() {
            out.push(self.no_results);
        }
        (out, None)
    }

    // ---- state --------------------------------------------------------------

    pub fn invalid(&self) -> Option<usize> {
        self.entries.iter().position(|e| !e.is_valid())
    }
    /// `save`: every option value is set again.
    pub fn save(&mut self) {
        self.entries.iter_mut().for_each(Entry::save);
    }
    pub fn update_option(&mut self, id: &Id) {
        for e in self.entries.iter_mut().filter(|e| e.id.as_ref() == Some(id)) {
            e.update_value();
        }
    }
    /// `setValue` from the screen.
    pub fn set_value(&mut self, i: usize, v: f32) {
        let e = &mut self.entries[i];
        e.move_slider(v);
        self.apply_slider(i);
    }
    /// `showOnTop`.
    pub fn show_on_top(&mut self, i: usize) {
        if self.cards {
            self.scroll.set(self.scroll.amount + f64::from(self.entries[i].dim.y - (self.dim().y + 2)));
        } else if let Some(n) = self.shown.iter().position(|s| *s == i) {
            self.scroll.set(26.0 * n as f64 + 1.0);
        }
        if self.entries[i].is_title() {
            self.current_title = Some(i);
        }
    }
    /// `scrollToEntry`.
    pub fn scroll_to(&mut self, i: usize) {
        let (e, d) = (self.entries[i].dim, self.dim());
        let above = e.y - d.y - 2;
        if above < 0 {
            self.scroll.set(self.scroll.amount + f64::from(above));
        }
        let below = d.y_limit() - e.y - e.height - 2;
        if below < 0 {
            self.scroll.set(self.scroll.amount - f64::from(below));
        }
    }
    fn set_selected(&mut self, i: Option<usize>) {
        if self.selected == i {
            return;
        }
        self.selected = i;
        let Some(i) = i.filter(|_| self.keyboard) else { return };
        let e = &self.entries[i];
        let target = if e.secondary { e.parent } else { e.is_expandable().then_some(i) };
        match target {
            Some(t) if self.popup.expanded != Some(t) => self.popup.expand(t, false),
            None => self.popup.collapse(),
            _ => {}
        }
        self.scroll_to(i);
    }
    fn root(&self, mut i: usize) -> usize {
        while let Some(p) = self.entries[i].parent {
            i = p;
        }
        i
    }
    /// `getEntryAtPosition`.
    pub fn entry_at(&self, x: f64, y: f64) -> Option<usize> {
        self.shown.iter().copied().find(|i| self.entries[*i].is_mouse_over(x, y))
    }
    pub fn is_mouse_over(&self, x: f64, y: f64) -> bool {
        self.dim().contains(x, y)
    }
    fn in_popup(&self, x: f64, y: f64) -> bool {
        self.popup.expanded.is_some() && self.popup.dim.width > 0 && self.popup.dim.contains(x, y)
    }
    /// `SecondaryPopup.isMouseOver`.
    fn popup_mouse_over(&self, i: usize, x: f64, y: f64) -> bool {
        let p = self.popup.dim;
        if self.entries[i].is_mouse_over(x, y) {
            return true;
        }
        if p.width <= 0 {
            return false;
        }
        if p.contains(x, y) {
            return true;
        }
        let c = self.entries[i].dim.expanded(CARD_BLEED, CARD_BLEED);
        if x < f64::from(c.x.min(p.x)) || x >= f64::from(c.x_limit().max(p.x_limit())) {
            return false;
        }
        let between = |a: i32, b: i32| y >= f64::from(a) && y < f64::from(b);
        between(c.y_limit(), p.y) || between(p.y_limit(), c.y)
    }

    // ---- drawing ------------------------------------------------------------

    pub fn render(&mut self, g: &mut Gfx, adjusting: bool, in_world: bool) {
        self.scroll.tick(g.delta);
        self.layout(g.cx);
        if let Some((i, _, _, at)) = self.popup.pending {
            if crate::now_ms() - at >= 120 {
                self.popup.pending = None;
                g.cx.play_down_sound();
                if self.popup.expanded == Some(i) {
                    self.popup.collapse();
                } else {
                    self.popup.expand(i, false);
                }
                self.layout(g.cx);
            }
        }
        self.popup.tick();
        for i in self.popup_options() {
            self.entries[i].alpha = self.popup.alpha;
        }
        let (mx, my) = (f64::from(g.mouse_x), f64::from(g.mouse_y));
        if let Some(i) = self.popup.expanded.filter(|_| !self.popup.sticky) {
            let focused = self.focus.map(|f| f.0);
            let inside = self.keyboard && focused.is_some_and(|f| f == i || self.entries[f].parent == Some(i));
            if !inside && !self.popup_mouse_over(i, mx, my) {
                self.popup.collapse();
            }
        }
        self.hovered = None;
        if !adjusting {
            // Java compares the height with the rows' right edge.
            let my = my.min(f64::from(self.row_left() + self.row_width()));
            if !self.keyboard && self.is_mouse_over(mx, my) {
                self.hovered = if self.in_popup(mx, my) {
                    self.popup_options().into_iter().find(|i| self.entries[*i].is_mouse_over(mx, my))
                } else {
                    self.entry_at(mx, my)
                };
            } else if self.keyboard {
                self.hovered = self.focus.map(|f| f.0);
            }
            match self.hovered {
                Some(i) if self.entries[i].is_title() => {
                    self.set_selected(None);
                    self.current_title = Some(i);
                }
                h => {
                    self.set_selected(h);
                    let root = h.map(|i| self.root(i)).filter(|r| self.entries[*r].is_title());
                    self.current_title = root.or(self.current_title);
                }
            }
        }
        let d = self.dim();
        if g.enable_scissor(d.x, d.y, d.x_limit(), d.y_limit()) {
            self.draw_items(g, adjusting);
            g.disable_scissor();
        }
        let line = if in_world { "gui/inworld_footer_separator" } else { "gui/footer_separator" };
        g.blit(line, 0, d.y_limit(), [0.0, 0.0], g.cx.width, 2, [32, 2], WHITE);
        self.scroll.render(g);
    }
    fn draw_items(&mut self, g: &mut Gfx, adjusting: bool) {
        let d = self.dim();
        let options = if self.cards { self.popup_options() } else { Vec::new() };
        let rest: Vec<usize> = self.shown.iter().copied().filter(|i| !options.contains(i)).collect();
        for i in rest {
            self.draw_item(g, i, d, adjusting);
        }
        let p = self.popup.dim;
        if options.is_empty() || p.width <= 0 {
            return;
        }
        let old = g.alpha;
        g.alpha = old * self.popup.alpha;
        let y = p.y - CARD_BLEED + self.popup.slide_offset();
        let (w, h) = (p.width + CARD_BLEED * 2, p.height + CARD_BLEED * 2);
        g.blit_sprite("jade:popup_background", p.x - CARD_BLEED, y, w, h);
        g.alpha = old;
        for i in options {
            self.draw_item(g, i, d, adjusting);
        }
    }
    fn draw_item(&mut self, g: &mut Gfx, i: usize, d: Dim, adjusting: bool) {
        let e = self.entries[i].dim;
        if e.y_limit() < d.y || e.y > d.y_limit() {
            return;
        }
        if !self.cards && !adjusting && self.selected == Some(i) {
            g.fill(d.x, e.y, d.x_limit(), e.y_limit(), 0x33FF_FFFF);
        }
        let focus = self.focus.filter(|f| f.0 == i).map(|f| f.1);
        let keys = self.selected_key;
        self.entries[i].draw(g, self.hovered == Some(i), focus, keys);
    }

    // ---- input --------------------------------------------------------------

    pub fn set_focus(&mut self, cx: &Cx, to: Option<(usize, usize)>) {
        if self.focus == to {
            return;
        }
        for (f, on) in [(self.focus, false), (to, true)] {
            let Some((i, w)) = f else { continue };
            let Some(w) = self.entries[i].widgets.get_mut(w) else { continue };
            match &mut w.kind {
                Kind::Edit(e) => e.set_focused(cx, on),
                Kind::Slider { can_change, .. } => *can_change = on,
                _ => {}
            }
        }
        self.focus = to;
    }
    /// `CycleButton.cycleValue`.
    fn cycle(&mut self, i: usize, by: i32) {
        let e = &mut self.entries[i];
        let choices = e.choices();
        let Some(b) = e.bind.as_mut().filter(|_| !choices.is_empty()) else { return };
        let at = choices.iter().position(|c| c.0 == b.value).unwrap_or(0) as i32;
        b.value = choices[(at + by).rem_euclid(choices.len() as i32) as usize].0.clone();
        e.save();
        self.changed.push(i);
    }
    /// `applyValue`.
    fn apply_slider(&mut self, i: usize) {
        let e = &mut self.entries[i];
        let Some(Kind::Slider { value, .. }) = e.widgets.first().map(|w| &w.kind) else { return };
        let v = V::F(e.scaled(*value));
        let Some(b) = e.bind.as_mut().filter(|b| b.value != v) else { return };
        b.value = v;
        e.save();
        self.changed.push(i);
    }
    /// `setValueFromMouse` or a key: moves the slider's handle.
    fn slide(&mut self, i: usize, to: f64) {
        let Some(Kind::Slider { value, .. }) = self.entries[i].widgets.first_mut().map(|w| &mut w.kind) else { return };
        let to = to.clamp(0.0, 1.0);
        if std::mem::replace(value, to) != to {
            self.apply_slider(i);
        }
    }
    /// The responder of `InputOptionValue`.
    fn edited(&mut self, i: usize) {
        let e = &mut self.entries[i];
        let ok = e.is_valid();
        let Some(Kind::Edit(b)) = e.widgets.first_mut().map(|w| &mut w.kind) else { return };
        let text = b.value();
        if let (Some(bind), true) = (e.bind.as_mut(), ok) {
            b.text_color = 0xFFFF_FFFF;
            bind.value = V::S(text);
            e.save();
        } else if e.bind.is_some() {
            b.text_color = 0xFFFF_5555;
        }
        self.changed.push(i);
    }
    /// A press on a widget by mouse or key; the action of a button.
    fn press(&mut self, cx: &Cx, i: usize, w: usize, shift: bool) -> Option<Act> {
        let widget = &mut self.entries[i].widgets[w];
        match &mut widget.kind {
            Kind::Button { act, .. } => {
                let act = *act;
                cx.play_down_sound();
                return Some(act);
            }
            Kind::Cycle | Kind::Toggle { .. } => {
                if let Kind::Toggle { pressed } = &mut widget.kind {
                    *pressed = true;
                }
                if matches!(widget.kind, Kind::Cycle) && self.entries[i].id.is_none() && self.entries[i].choices().len() < 2 {
                    return None;
                }
                cx.play_down_sound();
                self.cycle(i, if shift { -1 } else { 1 });
            }
            _ => {}
        }
        None
    }
    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> Option<Act> {
        self.keyboard = false;
        if self.scroll.clicked(e) {
            return None;
        }
        let target = if self.in_popup(e.x, e.y) {
            self.popup_options().into_iter().find(|i| self.entries[*i].is_mouse_over(e.x, e.y))?
        } else {
            self.entry_at(e.x, e.y)?
        };
        let hit = self.entries[target].widgets.iter().position(|w| w.visible && w.dim.contains(e.x, e.y));
        let Some(w) = hit else {
            if self.entries[target].card && self.entries[target].is_expandable() {
                self.popup.pending = Some((target, e.x, e.y, crate::now_ms()));
            }
            self.set_focus(cx, None);
            return None;
        };
        if e.button != 0 || !self.entries[target].widgets[w].active {
            return None;
        }
        self.set_focus(cx, Some((target, w)));
        let d = self.entries[target].widgets[w].dim;
        match &mut self.entries[target].widgets[w].kind {
            Kind::Slider { dragging, .. } => {
                *dragging = true;
                self.slide(target, (e.x - f64::from(d.x + 4)) / f64::from(d.width - 8));
                None
            }
            Kind::Edit(b) => {
                let old = b.value();
                b.mouse_clicked(cx, e);
                if b.value() != old {
                    self.edited(target);
                }
                None
            }
            _ => self.press(cx, target, w, e.has_shift_down()),
        }
    }
    /// Whether a widget of the list holds the mouse button.
    pub fn is_dragging(&self) -> bool {
        self.dragged_widget().is_some()
    }
    fn dragged_widget(&self) -> Option<(usize, usize)> {
        self.focus.filter(|(i, w)| match self.entries[*i].widgets.get(*w).map(|w| &w.kind) {
            Some(Kind::Slider { dragging, .. }) => *dragging,
            Some(Kind::Toggle { pressed }) => *pressed,
            _ => false,
        })
    }
    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent, dy: f64) {
        if let Some((_, x, y, _)) = self.popup.pending {
            if (e.x - x).abs() > 2.0 || (e.y - y).abs() > 2.0 {
                self.popup.pending = None;
            }
        }
        let held = self.dragged_widget();
        let edit = self.focus.filter(|(i, w)| {
            let w = self.entries[*i].widgets.get(*w);
            w.is_some_and(|w| matches!(w.kind, Kind::Edit(_)) && w.dim.contains(e.x, e.y))
        });
        self.scroll.dragged(e, dy, held.is_none() && edit.is_none());
        if let Some((i, w)) = held {
            let d = self.entries[i].widgets[w].dim;
            match &mut self.entries[i].widgets[w].kind {
                Kind::Slider { .. } => self.slide(i, (e.x - f64::from(d.x + 4)) / f64::from(d.width - 8)),
                Kind::Toggle { pressed } if !d.contains(e.x, e.y) => *pressed = false,
                _ => {}
            }
        } else if let Some((i, w)) = edit {
            if let Kind::Edit(b) = &mut self.entries[i].widgets[w].kind {
                b.mouse_dragged(cx, e);
            }
        }
    }
    pub fn mouse_released(&mut self, cx: &Cx) {
        self.scroll.scrolling = false;
        for w in self.entries.iter_mut().flat_map(|e| &mut e.widgets) {
            match &mut w.kind {
                Kind::Slider { dragging, .. } => {
                    if std::mem::take(dragging) {
                        cx.play_down_sound();
                    }
                }
                Kind::Toggle { pressed } => *pressed = false,
                _ => {}
            }
        }
    }
    /// A key for the focused widget: whether it was used, and a button's action.
    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> (bool, Option<Act>) {
        let Some((i, w)) = self.focus else { return (false, None) };
        let Some(widget) = self.entries[i].widgets.get_mut(w).filter(|w| w.active) else { return (false, None) };
        let width = widget.dim.width;
        match &mut widget.kind {
            Kind::Edit(b) => {
                let old = b.value();
                let used = b.key_pressed(cx, e);
                if b.value() != old {
                    self.edited(i);
                }
                (used, None)
            }
            Kind::Slider { value, can_change, .. } => {
                if e.is_selection() {
                    *can_change = !*can_change;
                    return (true, None);
                }
                let by = match e.name() {
                    "left" => -1.0,
                    "right" => 1.0,
                    _ => return (false, None),
                };
                if !*can_change {
                    return (false, None);
                }
                let to = *value + by / f64::from(width - 8);
                self.slide(i, to);
                (true, None)
            }
            _ if e.is_selection() => {
                let act = self.press(cx, i, w, e.has_shift_down());
                if let Kind::Toggle { pressed } = &mut self.entries[i].widgets[w].kind {
                    *pressed = false;
                }
                (true, act)
            }
            _ => (false, None),
        }
    }
    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        let Some((i, w)) = self.focus else { return };
        if let Some(Kind::Edit(b)) = self.entries[i].widgets.get_mut(w).map(|w| &mut w.kind) {
            if b.char_typed(cx, c) {
                self.edited(i);
            }
        }
    }
    pub fn edit_focused(&self) -> bool {
        let w = self.focus.and_then(|(i, w)| self.entries[i].widgets.get(w));
        w.is_some_and(|w| matches!(w.kind, Kind::Edit(_)))
    }

    // ---- focus by keys ------------------------------------------------------

    fn focusable(&self, i: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let ws = self.entries[i].widgets.iter().enumerate();
        ws.filter(|(_, w)| w.visible && w.active).map(move |(w, _)| (i, w))
    }
    /// `nextTabFocusPath`.
    pub fn next_tab(&self, forward: bool) -> Option<(usize, usize)> {
        let order: Vec<_> = self.shown.iter().flat_map(|i| self.focusable(*i)).collect();
        let step = if forward { 1 } else { -1 };
        let at = match self.focus.and_then(|f| order.iter().position(|o| *o == f)) {
            Some(i) => i as i32 + step,
            None if forward => 0,
            None => order.len() as i32 - 1,
        };
        usize::try_from(at).ok().and_then(|i| order.get(i)).copied()
    }
    /// `nextFocusPath` of an arrow key; `None` leaves the list.
    pub fn next_arrow(&self, dir: &str) -> Option<(usize, usize)> {
        let first = |i: usize| self.focusable(i).next();
        let Some((at, w)) = self.focus else { return self.shown.iter().find_map(|i| first(*i)) };
        if self.cards {
            let anchor = if self.entries[at].secondary { self.entries[at].parent? } else { at };
            let cards: Vec<usize> = self.shown.iter().copied().filter(|i| self.entries[*i].card).collect();
            let index = cards.iter().position(|i| *i == anchor)?;
            if matches!(dir, "left" | "right") {
                let to = if dir == "right" { index + 1 } else { index.checked_sub(1)? };
                return first(*cards.get(to)?);
            }
            let mut rows: Vec<Vec<usize>> = Vec::new();
            for i in cards {
                match rows.last_mut() {
                    Some(r) if self.entries[r[0]].dim.y == self.entries[i].dim.y => r.push(i),
                    _ => rows.push(vec![i]),
                }
            }
            let (row, column) =
                rows.iter().enumerate().find_map(|(r, l)| Some((r, l.iter().position(|i| *i == anchor)?)))?;
            let mut r = row as i32;
            loop {
                r += if dir == "down" { 1 } else { -1 };
                let row = usize::try_from(r).ok().and_then(|r| rows.get(r))?;
                if let Some(i) = row.get(column) {
                    return first(*i);
                }
            }
        }
        if matches!(dir, "left" | "right") {
            let all: Vec<_> = self.focusable(at).collect();
            let i = all.iter().position(|f| f.1 == w)?;
            return if dir == "right" { all.get(i + 1).copied() } else { all.get(i.checked_sub(1)?).copied() };
        }
        let n = self.shown.iter().position(|i| *i == at)?;
        let near = |i: &usize| {
            let same = self.focusable(*i).find(|f| f.1 == w);
            same.or_else(|| first(*i))
        };
        if dir == "down" { self.shown[n + 1..].iter().find_map(near) } else { self.shown[..n].iter().rev().find_map(near) }
    }
}

/// `BuiltInVariables.process` with `SHOW_DETAILS` and `SHOW_OVERLAY`.
pub fn process(t: Text) -> Text {
    let s = crate::cx::string(&t);
    let vars = [("${SHOW_DETAILS}", crate::KEY_DETAILS), ("${SHOW_OVERLAY}", crate::KEY_OVERLAY)];
    if !vars.iter().any(|v| s.contains(v.0)) {
        return t;
    }
    let value = |name: &str| {
        crate::cx::host(|h| {
            let title = tr(&format!("key.jade.{name}"), []);
            match h.mod_key(crate::MOD, name) {
                Some((k, _)) if k != "key.keyboard.unknown" => {
                    let bound = colored(crate::key_name(h, name), "aqua");
                    tr("config.jade.key_name_n_bind_1", [title, bound])
                }
                _ => tr("config.jade.key_name_n_bind_0", [title]),
            }
        })
        .unwrap_or_else(|| lit(""))
    };
    let mut parts = vec![lit(s)];
    for (var, name) in vars {
        let split = |p: Text| {
            let s = p.plain();
            if !s.contains(var) || !p.children.is_empty() {
                return vec![p];
            }
            let mut out = Vec::new();
            for (i, part) in s.split(var).enumerate() {
                if i > 0 {
                    out.push(value(name));
                }
                if !part.is_empty() {
                    out.push(lit(part));
                }
            }
            out
        };
        parts = parts.into_iter().flat_map(split).collect();
    }
    let mut out = join(parts);
    out.style = t.style;
    out
}

/// `OptionsNav`.
pub struct Nav {
    /// Titles of the shown rows, by entry.
    pub items: Vec<usize>,
    pub scroll: Scroll,
    current: usize,
    pub focus: Option<usize>,
}

impl Nav {
    pub fn new(cx: &Cx) -> Self {
        let mut scroll = Scroll::new(18);
        scroll.dim = Dim::new(0, 18, 120, cx.height - 32 - 18);
        scroll.bar_x = 112;
        Nav { items: Vec::new(), scroll, current: 0, focus: None }
    }
    pub fn refresh(&mut self, list: &List) {
        self.focus = None;
        self.items.clear();
        if list.shown.len() > 1 {
            self.items.extend(list.shown.iter().filter(|i| list.entries[**i].is_title()));
        }
        self.scroll.content = self.items.len() as i32 * 18 + 4;
    }
    fn row(&self, n: usize) -> Dim {
        let d = self.scroll.dim;
        Dim::new(0, d.y + 2 - self.scroll.amount as i32 + n as i32 * 18, 120, 18)
    }
    pub fn is_mouse_over(&self, x: f64, y: f64) -> bool {
        self.scroll.dim.contains(x, y)
    }
    pub fn current(&self) -> Option<usize> {
        (self.current < self.items.len()).then_some(self.current)
    }
    pub fn render(&mut self, g: &mut Gfx, list: &List, in_world: bool) {
        self.scroll.tick(g.delta);
        let d = self.scroll.dim;
        let sprite = if in_world { "jade:inworld_navbar_background" } else { "jade:navbar_background" };
        g.blit_sprite(sprite, d.x, d.y, d.width, d.height);
        if g.enable_scissor(d.x, d.y, d.x_limit(), d.y_limit()) {
            for (n, i) in self.items.clone().into_iter().enumerate() {
                let (r, title) = (self.row(n), &list.entries[i].title);
                if r.y_limit() < d.y || r.y > d.y_limit() {
                    if list.current_title == Some(i) {
                        self.follow(g, n);
                    }
                    continue;
                }
                let label = lit(g.cx.string(title));
                g.text(&label, r.x + 12, r.y + 2 + 7 - LINE_HEIGHT / 2, WHITE);
                if self.focus == Some(n) && list.keyboard {
                    let (x0, x1, y0, y1) = (r.x + 4, r.x_limit() - 4, r.y + 2, r.y_limit() - 2);
                    g.fill(x0, y0, x1, y0 + 1, 0xFFAA_AAAA);
                    g.fill(x0, y1 - 1, x1, y1, 0xFFAA_AAAA);
                    g.fill(x0, y0, x0 + 1, y1, 0xFFAA_AAAA);
                    g.fill(x1 - 1, y0, x1, y1, 0xFFAA_AAAA);
                } else if list.current_title == Some(i) {
                    self.follow(g, n);
                }
                if 10 + g.cx.width(title) > 120 && g.mouse_over(r) && g.mouse_over(d) {
                    g.tooltip = Some(title.clone());
                }
            }
            if !self.items.is_empty() {
                if let Some(f) = self.focus.filter(|_| list.keyboard) {
                    self.current = f;
                }
                let y = d.y + 4 - self.scroll.amount as i32 + self.current as i32 * 18;
                g.fill(2, y, 4, y + 14, WHITE);
            }
            g.disable_scissor();
        }
        self.scroll.render(g);
    }
    fn follow(&mut self, g: &Gfx, n: usize) {
        if !g.mouse_over(self.scroll.dim) {
            // `centerScrollOn`.
            self.scroll.set(f64::from(n as i32 * 18 + 9 - self.scroll.dim.height / 2));
        }
        self.current = n;
    }
    /// The entry of the title clicked.
    pub fn mouse_clicked(&mut self, e: &MouseEvent) -> Option<usize> {
        if self.scroll.clicked(e) || e.button != 0 {
            return None;
        }
        let n = (0..self.items.len()).find(|n| self.row(*n).contains(e.x, e.y))?;
        self.focus = Some(n);
        Some(self.items[n])
    }
}
