//! `gui/entries`: one row of the list. `TooltipListEntry`, `BooleanListEntry`,
//! `SelectionListEntry`, `TextFieldListEntry` with its number, string and colour kinds,
//! `IntegerSliderEntry` and `KeyCodeEntry`.

use std::cell::RefCell;
use std::rc::Rc;

use mod_api::{ClientHost, Text};

use crate::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, colored, italic};
use crate::number;
use crate::requirement::{Requirement, Watch};
use crate::widgets::{Button, EditBox, Slider};

pub const ENTRY_HEIGHT: i32 = 24;
const WHITE: u32 = 0xFFFF_FFFF;
const ERROR: u32 = 0xFFFF_5555;

/// `setErrorSupplier`: the entry's own message for a value, over the built-in one.
pub type ErrorSupplier<T> = Box<dyn Fn(&T) -> Option<Text>>;

/// What every entry has: its name, tooltip and flags.
pub struct Base {
    pub name: Text,
    pub tooltip: Vec<Text>,
    pub editable: bool,
    pub requires_restart: bool,
    /// `setRequirement`: the entry is disabled while this is false.
    pub enable_requirement: Option<Requirement>,
    /// `setDisplayRequirement`: the entry is hidden while this is false.
    pub display_requirement: Option<Requirement>,
    screen_editable: bool,
    enabled: bool,
    displayed: bool,
}

impl Base {
    /// For a mod's own entry (Java extends `AbstractConfigListEntry`).
    pub fn new(name: Text) -> Self {
        Base {
            name,
            tooltip: Vec::new(),
            editable: true,
            requires_restart: false,
            enable_requirement: None,
            display_requirement: None,
            screen_editable: true,
            enabled: true,
            displayed: true,
        }
    }

    /// `Entry.tick`: checks the requirements.
    pub fn tick(&mut self, screen_editable: bool) {
        self.screen_editable = screen_editable;
        self.enabled = self.enable_requirement.as_ref().is_none_or(|r| r());
        self.displayed = self.display_requirement.as_ref().is_none_or(|r| r());
    }
    pub fn is_displayed(&self) -> bool {
        self.displayed
    }
    /// `isEnabled`
    pub fn is_enabled(&self) -> bool {
        self.displayed && self.enabled
    }
    /// `isEditable`
    pub fn is_editable(&self) -> bool {
        self.screen_editable && self.editable && self.is_enabled()
    }

    /// `getDisplayedFieldName`: red with an error, italic when edited, else grey.
    pub fn displayed_name(&self, edited: bool, error: bool) -> Text {
        let mut name = self.name.clone();
        if error {
            name = colored(name, "red");
        }
        if edited {
            name = italic(name);
        }
        if !error && !edited {
            name = colored(name, "gray");
        }
        if !self.is_enabled() {
            name = colored(name, "dark_gray");
        }
        name
    }

    pub(crate) fn label(&self, g: &mut Gfx, row: Dim, edited: bool, error: bool) {
        let color = if error { ERROR } else { WHITE };
        g.text(&self.displayed_name(edited, error), row.x, row.y + 6, color);
    }
}

pub trait ConfigEntry {
    fn base(&self) -> &Base;
    fn base_mut(&mut self) -> &mut Base;
    /// False for `TextListEntry`, which `AutoConfig`'s annotations leave alone.
    fn takes_annotation_tooltips(&self) -> bool {
        true
    }
    fn item_height(&self) -> i32 {
        ENTRY_HEIGHT
    }
    fn is_edited(&self) -> bool;
    /// `AbstractConfigListEntry.tick`, every frame: requirements, and what others depend on.
    fn tick(&mut self, _cx: &Cx, screen: &Screen) {
        self.base_mut().tick(screen.editable);
    }
    /// The height of the part that shows the tooltip and the hover highlight (`getEntryArea`).
    fn area_height(&self) -> i32 {
        self.item_height() - 4
    }
    /// `getTooltip(mouseX, mouseY)`.
    fn tooltip_at(&self, _mouse_x: i32, _mouse_y: i32) -> Vec<Text> {
        self.tooltip()
    }
    fn error(&self) -> Option<Text> {
        None
    }
    /// `getMorePossibleHeight`: what an open popup adds under the row, or -1.
    fn more_height(&self) -> i32 {
        -1
    }
    /// `lateRender`: popups, over the whole list.
    fn late_render(&mut self, _g: &mut Gfx) {}
    /// True when the entry takes the wheel from the list.
    fn mouse_scrolled(&mut self, _cx: &Cx, _x: f64, _y: f64, _dy: f64) -> bool {
        false
    }
    /// `getTooltip`, with `disabled_tooltip` when it can't be edited.
    fn tooltip(&self) -> Vec<Text> {
        let base = self.base();
        let mut lines = base.tooltip.clone();
        if !base.is_enabled() {
            lines.push(Text::translate("text.cloth-config.disabled_tooltip", vec![]));
        }
        lines
    }
    /// `getSearchTags`: the words of the name.
    fn search_tags(&self, cx: &Cx) -> Vec<String> {
        cx.string(&self.base().name).split(' ').map(str::to_owned).collect()
    }
    /// `row` is the list's x and entry width, the row's y and 20.
    fn render(&mut self, g: &mut Gfx, row: Dim);
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool;
    fn mouse_dragged(&mut self, _cx: &Cx, _e: &MouseEvent) -> bool {
        false
    }
    fn mouse_released(&mut self, _cx: &Cx, _e: &MouseEvent) {}
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool;
    fn key_released(&mut self, _cx: &Cx, _key: &str) {}
    fn char_typed(&mut self, _cx: &Cx, _c: char) -> bool {
        false
    }
    /// Another widget took the focus.
    fn unfocus(&mut self, cx: &Cx);
    /// `focusedBinding`: the entry takes every key and click.
    fn capturing(&self) -> bool {
        false
    }
    /// The entry's save consumer.
    fn save(&mut self, host: &mut dyn ClientHost);
}

/// What the screen tells every entry on a tick.
pub struct Screen<'a> {
    pub editable: bool,
    /// The search box's words.
    pub words: &'a [String],
}

impl Screen<'_> {
    /// `isDisplayed() && matchesSearch(getSearchTags())`
    pub fn shows(&self, cx: &Cx, entry: &dyn ConfigEntry) -> bool {
        entry.base().is_displayed() && matches_search(self.words, &entry.search_tags(cx))
    }
}

/// `SearchFieldEntry.matchesSearch`: every word in a tag, the words sharing one pass over the
/// tags, as Java's single iterator does.
pub fn matches_search(words: &[String], tags: &[String]) -> bool {
    if words.is_empty() || tags.is_empty() {
        return true;
    }
    let mut tags = tags.iter();
    words.iter().all(|word| tags.any(|t| t.to_lowercase().contains(word.as_str())))
}

/// Draws a row and, under the mouse, takes the hover highlight and the tooltip.
pub fn render_entry(entry: &mut dyn ConfigEntry, g: &mut Gfx, row: Dim) {
    let height = entry.area_height();
    if g.in_list() && g.mouse_y >= row.y && g.mouse_y < row.y + height {
        g.hover.set(Some((row.y, height)));
        let lines = entry.tooltip_at(g.mouse_x, g.mouse_y);
        if !lines.is_empty() {
            g.lines.set(Some(lines));
        }
    }
    entry.render(g, row);
}

/// The reset button's place: right of the row, as wide as its label and 6.
fn place_reset(cx: &Cx, reset: &mut Button, row: Dim) -> Text {
    let label = Text::translate("text.cloth-config.reset_value", vec![]);
    let width = cx.width(&label) + 6;
    reset.dim = Dim::new(row.x_limit() - width, row.y, width, 20);
    label
}

macro_rules! builder_methods {
    ($t:ty) => {
        /// `setTooltip(Component...)`.
        pub fn set_tooltip(mut self, lines: impl IntoIterator<Item = Text>) -> Self {
            self.base.tooltip = lines.into_iter().collect();
            self
        }
        /// `requireRestart()`.
        pub fn require_restart(mut self) -> Self {
            self.base.requires_restart = true;
            self
        }
        /// `setRequirement`.
        pub fn set_requirement(mut self, r: $crate::requirement::Requirement) -> Self {
            self.base.enable_requirement = Some(r);
            self
        }
        /// `setDisplayRequirement`.
        pub fn set_display_requirement(mut self, r: $crate::requirement::Requirement) -> Self {
            self.base.display_requirement = Some(r);
            self
        }
    };
}
pub(crate) use builder_methods;

// ------------------------------------------------------------------------------------------ toggle

/// `startBooleanToggle`.
pub struct BooleanToggle {
    base: Base,
    value: bool,
    original: bool,
    default: Option<bool>,
    yes_no: Option<Box<dyn Fn(bool) -> Text>>,
    error: Option<ErrorSupplier<bool>>,
    watch: Watch<bool>,
    save: Option<Box<dyn FnMut(bool)>>,
    button: Button,
    reset: Button,
}

impl BooleanToggle {
    builder_methods!(Self);

    pub fn new(name: Text, value: bool) -> Self {
        BooleanToggle {
            base: Base::new(name),
            value,
            original: value,
            default: None,
            yes_no: None,
            error: None,
            watch: Watch::default(),
            save: None,
            button: Button::new(150),
            reset: Button::new(0),
        }
    }
    pub fn set_default_value(mut self, v: bool) -> Self {
        self.default = Some(v);
        self
    }
    /// `setErrorSupplier`.
    pub fn set_error_supplier(mut self, f: impl Fn(&bool) -> Option<Text> + 'static) -> Self {
        self.error = Some(Box::new(f));
        self
    }
    /// The live value, for requirements (`ValueHolder`).
    pub fn value_ref(&mut self) -> Rc<RefCell<bool>> {
        self.watch.share(self.value)
    }
    pub fn set_yes_no_text_supplier(mut self, f: impl Fn(bool) -> Text + 'static) -> Self {
        self.yes_no = Some(Box::new(f));
        self
    }
    pub fn set_save_consumer(mut self, f: impl FnMut(bool) + 'static) -> Self {
        self.save = Some(Box::new(f));
        self
    }
    fn message(&self) -> Text {
        match &self.yes_no {
            Some(f) => f(self.value),
            None => Text::translate(format!("text.cloth-config.boolean.value.{}", self.value), vec![]),
        }
    }
}

impl ConfigEntry for BooleanToggle {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn is_edited(&self) -> bool {
        self.error().is_some() || self.value != self.original
    }
    fn error(&self) -> Option<Text> {
        self.error.as_ref().and_then(|f| f(&self.value))
    }
    fn tick(&mut self, _cx: &Cx, screen: &Screen) {
        self.base.tick(screen.editable);
        self.watch.set(&self.value);
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let reset = place_reset(g.cx, &mut self.reset, row);
        self.reset.active = self.base.is_editable() && self.default.is_some_and(|d| d != self.value);
        self.button.active = self.base.is_editable();
        self.button.dim = Dim::new(row.x_limit() - 150, row.y, 150 - self.reset.dim.width - 2, 20);
        self.base.label(g, row, self.is_edited(), self.error().is_some());
        self.reset.render(g, &reset);
        self.button.render(g, &self.message());
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if self.button.clicked(cx, e) {
            self.value = !self.value;
            (self.button.focused, self.reset.focused) = (true, false);
        } else if self.reset.clicked(cx, e) {
            self.value = self.default.unwrap_or(self.value);
            (self.button.focused, self.reset.focused) = (false, true);
        } else {
            return false;
        }
        true
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if self.button.key_pressed(cx, e) {
            self.value = !self.value;
        } else if self.reset.key_pressed(cx, e) {
            self.value = self.default.unwrap_or(self.value);
        } else {
            return false;
        }
        true
    }
    fn unfocus(&mut self, _cx: &Cx) {
        (self.button.focused, self.reset.focused) = (false, false);
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {
        if let Some(f) = &mut self.save {
            f(self.value);
        }
    }
}

// ---------------------------------------------------------------------------------------- selector

/// `startSelector`: a button that goes through the values.
pub struct Selector<T: Clone + PartialEq> {
    base: Base,
    values: Vec<T>,
    index: usize,
    original: usize,
    default: Option<T>,
    name: Box<dyn Fn(&T) -> Text>,
    error: Option<ErrorSupplier<T>>,
    watch: Watch<T>,
    save: Option<Box<dyn FnMut(T)>>,
    button: Button,
    reset: Button,
}

impl<T: Clone + PartialEq> Selector<T> {
    builder_methods!(Self);

    /// `name_provider` is `setNameProvider`, which every user of the selector sets here.
    pub fn new(name: Text, values: impl Into<Vec<T>>, value: T, name_provider: impl Fn(&T) -> Text + 'static) -> Self {
        let values = values.into();
        let index = values.iter().position(|v| *v == value).unwrap_or(0);
        Selector {
            base: Base::new(name),
            values,
            index,
            original: index,
            default: None,
            name: Box::new(name_provider),
            error: None,
            watch: Watch::default(),
            save: None,
            button: Button::new(150),
            reset: Button::new(0),
        }
    }
    pub fn set_default_value(mut self, v: T) -> Self {
        self.default = Some(v);
        self
    }
    pub fn set_save_consumer(mut self, f: impl FnMut(T) + 'static) -> Self {
        self.save = Some(Box::new(f));
        self
    }
    /// `setErrorSupplier`.
    pub fn set_error_supplier(mut self, f: impl Fn(&T) -> Option<Text> + 'static) -> Self {
        self.error = Some(Box::new(f));
        self
    }
    /// The live value, for requirements. The values must not be empty.
    pub fn value_ref(&mut self) -> Rc<RefCell<T>> {
        let value = self.values[self.index].clone();
        self.watch.share(value)
    }
    fn default_index(&self) -> Option<usize> {
        self.default.as_ref().map(|d| self.values.iter().position(|v| v == d).unwrap_or(0))
    }
    fn next(&mut self) {
        if !self.values.is_empty() {
            self.index = (self.index + 1) % self.values.len();
        }
    }
}

impl<T: Clone + PartialEq> ConfigEntry for Selector<T> {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn is_edited(&self) -> bool {
        self.error().is_some() || self.index != self.original
    }
    fn error(&self) -> Option<Text> {
        self.error.as_ref().zip(self.values.get(self.index)).and_then(|(f, v)| f(v))
    }
    fn tick(&mut self, _cx: &Cx, screen: &Screen) {
        self.base.tick(screen.editable);
        if let Some(v) = self.values.get(self.index) {
            self.watch.set(v);
        }
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let reset = place_reset(g.cx, &mut self.reset, row);
        self.reset.active = self.base.is_editable() && self.default_index().is_some_and(|d| d != self.index);
        self.button.active = self.base.is_editable();
        self.button.dim = Dim::new(row.x_limit() - 150, row.y, 150 - self.reset.dim.width - 2, 20);
        self.base.label(g, row, self.is_edited(), self.error().is_some());
        let message = self.values.get(self.index).map_or_else(Text::default, |v| (self.name)(v));
        self.button.render(g, &message);
        self.reset.render(g, &reset);
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if self.button.clicked(cx, e) {
            self.next();
            (self.button.focused, self.reset.focused) = (true, false);
        } else if self.reset.clicked(cx, e) {
            self.index = self.default_index().unwrap_or(self.index);
            (self.button.focused, self.reset.focused) = (false, true);
        } else {
            return false;
        }
        true
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if self.button.key_pressed(cx, e) {
            self.next();
        } else if self.reset.key_pressed(cx, e) {
            self.index = self.default_index().unwrap_or(self.index);
        } else {
            return false;
        }
        true
    }
    fn unfocus(&mut self, _cx: &Cx) {
        (self.button.focused, self.reset.focused) = (false, false);
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {
        if let (Some(f), Some(v)) = (&mut self.save, self.values.get(self.index)) {
            f(v.clone());
        }
    }
}

// ------------------------------------------------------------------------------------- text fields

enum Kind {
    Int { original: i32, default: Option<i32>, min: i32, max: i32, save: Option<Box<dyn FnMut(i32)>> },
    Float { original: f32, default: Option<f32>, min: f32, max: f32, save: Option<Box<dyn FnMut(f32)>> },
    Double { original: f64, default: Option<f64>, min: f64, max: f64, save: Option<Box<dyn FnMut(f64)>> },
    Str { original: String, default: Option<String>, save: Option<Box<dyn FnMut(String)>> },
    Color { original: i32, default: Option<i32>, alpha: bool, shown: i32, save: Option<Box<dyn FnMut(i32)>> },
}

/// `TextFieldListEntry`: `startIntField`, `startFloatField`, `startDoubleField`, `startStrField`, `startColorField`
/// and `startAlphaColorField`.
pub struct TextField {
    base: Base,
    kind: Kind,
    error: Option<ErrorSupplier<str>>,
    watch: Watch<String>,
    field: EditBox,
    reset: Button,
}

impl TextField {
    builder_methods!(Self);

    fn make(name: Text, kind: Kind, value: String) -> Self {
        let mut field = EditBox::new(&value, 148, 18);
        if matches!(kind, Kind::Int { .. } | Kind::Float { .. } | Kind::Double { .. }) {
            field.filter = number::strip_number_characters;
        }
        TextField { base: Base::new(name), kind, error: None, watch: Watch::default(), field, reset: Button::new(0) }
    }
    pub fn int(name: Text, value: i32) -> Self {
        let kind = Kind::Int { original: value, default: None, min: -i32::MAX, max: i32::MAX, save: None };
        Self::make(name, kind, value.to_string())
    }
    pub fn float(name: Text, value: f32) -> Self {
        let kind = Kind::Float { original: value, default: None, min: -f32::MAX, max: f32::MAX, save: None };
        Self::make(name, kind, number::float_to_string(value))
    }
    pub fn double(name: Text, value: f64) -> Self {
        let kind = Kind::Double { original: value, default: None, min: -f64::MAX, max: f64::MAX, save: None };
        Self::make(name, kind, number::double_to_string(value))
    }
    pub fn set_default_double(mut self, v: f64) -> Self {
        if let Kind::Double { default, .. } = &mut self.kind {
            *default = Some(v);
        }
        self
    }
    /// `setMin` / `setMax` of the double field.
    pub fn set_double_range(mut self, lo: f64, hi: f64) -> Self {
        if let Kind::Double { min, max, .. } = &mut self.kind {
            (*min, *max) = (lo, hi);
        }
        self
    }
    pub fn save_double(mut self, f: impl FnMut(f64) + 'static) -> Self {
        if let Kind::Double { save, .. } = &mut self.kind {
            *save = Some(Box::new(f));
        }
        self
    }
    pub fn string(name: Text, value: &str) -> Self {
        let kind = Kind::Str { original: value.to_owned(), default: None, save: None };
        Self::make(name, kind, value.to_owned())
    }
    pub fn color(name: Text, value: i32) -> Self {
        Self::color_of(name, value, false)
    }
    pub fn alpha_color(name: Text, value: i32) -> Self {
        Self::color_of(name, value, true)
    }
    fn color_of(name: Text, value: i32, alpha: bool) -> Self {
        let kind = Kind::Color { original: value, default: None, alpha, shown: value, save: None };
        Self::make(name, kind, number::color_to_string(value, alpha))
    }

    /// `setErrorSupplier`, given the box's text.
    pub fn set_error_supplier(mut self, f: impl Fn(&str) -> Option<Text> + 'static) -> Self {
        self.error = Some(Box::new(f));
        self
    }
    /// The box's live text, for requirements.
    pub fn value_ref(&mut self) -> Rc<RefCell<String>> {
        let value = self.field.value();
        self.watch.share(value)
    }

    pub fn set_default_int(mut self, v: i32) -> Self {
        if let Kind::Int { default, .. } = &mut self.kind {
            *default = Some(v);
        }
        self
    }
    pub fn set_default_float(mut self, v: f32) -> Self {
        if let Kind::Float { default, .. } = &mut self.kind {
            *default = Some(v);
        }
        self
    }
    pub fn set_default_str(mut self, v: &str) -> Self {
        if let Kind::Str { default, .. } = &mut self.kind {
            *default = Some(v.to_owned());
        }
        self
    }
    pub fn set_default_color(mut self, v: i32) -> Self {
        if let Kind::Color { default, .. } = &mut self.kind {
            *default = Some(v);
        }
        self
    }
    /// `setMin` / `setMax` of the int field.
    pub fn set_int_range(mut self, lo: i32, hi: i32) -> Self {
        if let Kind::Int { min, max, .. } = &mut self.kind {
            (*min, *max) = (lo, hi);
        }
        self
    }
    /// `setMin` / `setMax` of the float field.
    pub fn set_float_range(mut self, lo: f32, hi: f32) -> Self {
        if let Kind::Float { min, max, .. } = &mut self.kind {
            (*min, *max) = (lo, hi);
        }
        self
    }
    pub fn save_int(mut self, f: impl FnMut(i32) + 'static) -> Self {
        if let Kind::Int { save, .. } = &mut self.kind {
            *save = Some(Box::new(f));
        }
        self
    }
    pub fn save_float(mut self, f: impl FnMut(f32) + 'static) -> Self {
        if let Kind::Float { save, .. } = &mut self.kind {
            *save = Some(Box::new(f));
        }
        self
    }
    pub fn save_str(mut self, f: impl FnMut(String) + 'static) -> Self {
        if let Kind::Str { save, .. } = &mut self.kind {
            *save = Some(Box::new(f));
        }
        self
    }
    pub fn save_color(mut self, f: impl FnMut(i32) + 'static) -> Self {
        if let Kind::Color { save, .. } = &mut self.kind {
            *save = Some(Box::new(f));
        }
        self
    }

    fn default_text(&self) -> Option<String> {
        match &self.kind {
            Kind::Int { default, .. } => default.map(|d| d.to_string()),
            Kind::Float { default, .. } => default.map(number::float_to_string),
            Kind::Double { default, .. } => default.map(number::double_to_string),
            Kind::Str { default, .. } => default.clone(),
            Kind::Color { default, alpha, .. } => default.map(|d| number::color_to_string(d, *alpha)),
        }
    }
    fn is_match_default(&self) -> bool {
        let text = self.field.value();
        match &self.kind {
            Kind::Color { default, alpha, .. } => {
                default.is_some_and(|d| number::parse_color(&text, *alpha) == Ok(d))
            }
            _ => self.default_text().is_some_and(|d| d == text),
        }
    }
    fn reset_to_default(&mut self) {
        if let Some(text) = self.default_text() {
            self.field.set_value(&text);
        }
    }
}

impl ConfigEntry for TextField {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn is_edited(&self) -> bool {
        let text = self.field.value();
        match &self.kind {
            Kind::Int { original, .. } => original.to_string() != text,
            Kind::Float { original, .. } => number::float_to_string(*original) != text,
            Kind::Double { original, .. } => number::double_to_string(*original) != text,
            Kind::Str { original, .. } => *original != text,
            Kind::Color { original, alpha, .. } => number::parse_color(&text, *alpha) != Ok(*original),
        }
    }
    fn tick(&mut self, _cx: &Cx, screen: &Screen) {
        self.base.tick(screen.editable);
        self.watch.set(&self.field.value());
    }
    fn error(&self) -> Option<Text> {
        let text = self.field.value();
        if let Some(error) = self.error.as_ref().and_then(|f| f(&text)) {
            return Some(error);
        }
        let tr = |key: &str| Text::translate(key, vec![]);
        let limit = |key: &str, v: String| Text::translate(key, vec![Text::literal(v)]);
        match &self.kind {
            Kind::Int { min, max, .. } => match number::parse_int(&text) {
                Some(i) if i > *max => Some(limit("text.cloth-config.error.too_large", max.to_string())),
                Some(i) if i < *min => Some(limit("text.cloth-config.error.too_small", min.to_string())),
                Some(_) => None,
                None => Some(tr("text.cloth-config.error.not_valid_number_int")),
            },
            Kind::Float { min, max, .. } => match number::parse_float(&text) {
                Some(f) if f > *max => {
                    Some(limit("text.cloth-config.error.too_large", number::float_to_string(*max)))
                }
                Some(f) if f < *min => {
                    Some(limit("text.cloth-config.error.too_small", number::float_to_string(*min)))
                }
                Some(_) => None,
                None => Some(tr("text.cloth-config.error.not_valid_number_float")),
            },
            Kind::Double { min, max, .. } => match number::parse_double(&text) {
                Some(d) if d > *max => {
                    Some(limit("text.cloth-config.error.too_large", number::double_to_string(*max)))
                }
                Some(d) if d < *min => {
                    Some(limit("text.cloth-config.error.too_small", number::double_to_string(*min)))
                }
                Some(_) => None,
                None => Some(tr("text.cloth-config.error.not_valid_number_double")),
            },
            Kind::Str { .. } => None,
            Kind::Color { alpha, .. } => number::parse_color(&text, *alpha).err().map(|e| tr(e.key())),
        }
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let reset = place_reset(g.cx, &mut self.reset, row);
        self.reset.active = self.base.is_editable() && self.default_text().is_some() && !self.is_match_default();
        self.field.editable = self.base.is_editable();
        self.field.dim = Dim::new(row.x_limit() - 148, row.y + 1, 148 - self.reset.dim.width - 4, 18);
        let error = self.error().is_some();
        self.field.text_color = if error { ERROR } else { 0xFFE0_E0E0 };
        self.base.label(g, row, self.is_edited(), error);
        self.reset.render(g, &reset);
        self.field.render(g, None);
        // `ColorDisplayWidget`
        if let Kind::Color { alpha, shown, .. } = &mut self.kind {
            if let Ok(color) = number::parse_color(&self.field.value(), *alpha) {
                *shown = if *alpha { color } else { 0xFF00_0000_u32 as i32 | color };
            }
            let (x, y, size) = (self.field.dim.x - 23, row.y, 20);
            let border = if self.field.is_focused() { WHITE } else { 0xFFA0_A0A0 };
            g.fill(x, y, x + size, y + size, border);
            g.fill(x + 1, y + 1, x + size - 1, y + size - 1, WHITE);
            g.fill(x + 1, y + 1, x + size - 1, y + size - 1, *shown as u32);
        }
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if self.field.mouse_clicked(cx, e) {
            self.reset.focused = false;
        } else if self.reset.clicked(cx, e) {
            self.reset_to_default();
            self.field.set_focused(cx, false);
            self.reset.focused = true;
        } else {
            return false;
        }
        true
    }
    fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        self.field.mouse_dragged(cx, e);
        self.field.is_focused()
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if self.reset.key_pressed(cx, e) {
            self.reset_to_default();
            return true;
        }
        self.field.key_pressed(cx, e)
    }
    fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        self.field.char_typed(cx, c)
    }
    fn unfocus(&mut self, cx: &Cx) {
        self.field.set_focused(cx, false);
        self.reset.focused = false;
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {
        let text = self.field.value();
        match &mut self.kind {
            // `getValue`: 0 for text that isn't a number (Save is greyed out then).
            Kind::Int { save: Some(f), .. } => f(number::parse_int(&text).unwrap_or(0)),
            Kind::Float { save: Some(f), .. } => f(number::parse_float(&text).unwrap_or(0.0)),
            Kind::Double { save: Some(f), .. } => f(number::parse_double(&text).unwrap_or(0.0)),
            Kind::Str { save: Some(f), .. } => f(text),
            Kind::Color { save: Some(f), alpha, .. } => f(number::parse_color(&text, *alpha).unwrap_or(-1)),
            _ => {}
        }
    }
}

// ------------------------------------------------------------------------------------------ slider

/// What a slider slides over.
pub trait SliderValue: Copy + PartialEq + PartialOrd + std::fmt::Display + Default + 'static {
    fn to_f64(self) -> f64;
    /// Java's cast: towards zero.
    fn from_f64(v: f64) -> Self;
}
impl SliderValue for i32 {
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
    fn from_f64(v: f64) -> Self {
        v as i32
    }
}
impl SliderValue for i64 {
    fn to_f64(self) -> f64 {
        self as f64
    }
    fn from_f64(v: f64) -> Self {
        v as i64
    }
}

/// `startIntSlider`.
pub type IntSlider = SliderEntry<i32>;
/// `startLongSlider`.
pub type LongSlider = SliderEntry<i64>;

/// `IntegerSliderEntry` and `LongSliderEntry`.
pub struct SliderEntry<T: SliderValue> {
    base: Base,
    min: T,
    max: T,
    value: T,
    original: T,
    default: Option<T>,
    text: Option<Box<dyn Fn(T) -> Text>>,
    error: Option<ErrorSupplier<T>>,
    watch: Watch<T>,
    save: Option<Box<dyn FnMut(T)>>,
    slider: Slider,
    reset: Button,
}

impl<T: SliderValue> SliderEntry<T> {
    builder_methods!(Self);

    pub fn new(name: Text, value: T, min: T, max: T) -> Self {
        let mut s = SliderEntry {
            base: Base::new(name),
            min,
            max,
            value,
            original: value,
            default: None,
            text: None,
            error: None,
            watch: Watch::default(),
            save: None,
            slider: Slider::new(0.0),
            reset: Button::new(0),
        };
        s.slider.value = s.position(value);
        s
    }
    /// `setErrorSupplier`.
    pub fn set_error_supplier(mut self, f: impl Fn(&T) -> Option<Text> + 'static) -> Self {
        self.error = Some(Box::new(f));
        self
    }
    /// The live value, for requirements.
    pub fn value_ref(&mut self) -> Rc<RefCell<T>> {
        let value = self.value;
        self.watch.share(value)
    }
    pub fn set_default_value(mut self, v: T) -> Self {
        self.default = Some(v);
        self
    }
    pub fn set_text_getter(mut self, f: impl Fn(T) -> Text + 'static) -> Self {
        self.text = Some(Box::new(f));
        self
    }
    pub fn set_save_consumer(mut self, f: impl FnMut(T) + 'static) -> Self {
        self.save = Some(Box::new(f));
        self
    }
    fn span(&self) -> f64 {
        (self.max.to_f64() - self.min.to_f64()).abs()
    }
    fn position(&self, value: T) -> f64 {
        ((value.to_f64() - self.min.to_f64()) / self.span().max(1.0)).clamp(0.0, 1.0)
    }
    fn apply(&mut self) {
        self.value = T::from_f64(self.min.to_f64() + self.span() * self.slider.value);
    }
    fn reset_to_default(&mut self) {
        if let Some(d) = self.default {
            self.slider.value = self.position(d);
            self.value = if d < self.min {
                self.min
            } else if d > self.max {
                self.max
            } else {
                d
            };
        }
    }
}

impl<T: SliderValue> ConfigEntry for SliderEntry<T> {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn is_edited(&self) -> bool {
        self.error().is_some() || self.value != self.original
    }
    fn error(&self) -> Option<Text> {
        self.error.as_ref().and_then(|f| f(&self.value))
    }
    fn tick(&mut self, _cx: &Cx, screen: &Screen) {
        self.base.tick(screen.editable);
        self.watch.set(&self.value);
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let reset = place_reset(g.cx, &mut self.reset, row);
        self.reset.active = self.base.is_editable() && self.default.is_some_and(|d| d != self.value);
        self.slider.active = self.base.is_editable();
        self.slider.dim = Dim::new(row.x_limit() - 150, row.y, 150 - self.reset.dim.width - 2, 20);
        self.base.label(g, row, self.is_edited(), self.error().is_some());
        let message = match &self.text {
            Some(f) => f(self.value),
            None => Text::translate("text.cloth-config.value", vec![Text::literal(self.value.to_string())]),
        };
        self.reset.render(g, &reset);
        self.slider.render(g, &message);
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if self.slider.mouse_clicked(cx, e) {
            self.apply();
            (self.slider.focused, self.reset.focused) = (true, false);
        } else if self.reset.clicked(cx, e) {
            self.reset_to_default();
            (self.slider.focused, self.reset.focused) = (false, true);
        } else {
            return false;
        }
        true
    }
    fn mouse_dragged(&mut self, _cx: &Cx, e: &MouseEvent) -> bool {
        let dragging = self.slider.mouse_dragged(e);
        if dragging {
            self.apply();
        }
        dragging
    }
    fn mouse_released(&mut self, _cx: &Cx, _e: &MouseEvent) {
        self.slider.mouse_released();
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if self.slider.key_pressed(e) {
            self.apply();
        } else if self.reset.key_pressed(cx, e) {
            self.reset_to_default();
        } else {
            return false;
        }
        true
    }
    fn unfocus(&mut self, _cx: &Cx) {
        (self.slider.focused, self.reset.focused) = (false, false);
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {
        if let Some(f) = &mut self.save {
            f(self.value);
        }
    }
}

// ----------------------------------------------------------------------------------------- keybind

const UNKNOWN_KEY: &str = "key.keyboard.unknown";

/// `fillKeybindingField` of one of the mod's own key mappings (no modifiers: `setAllowModifiers(false)`).
pub struct KeyCode {
    base: Base,
    owner: String,
    id: String,
    value: String,
    original: String,
    default: String,
    capturing: bool,
    pressed: Option<String>,
    button: Button,
    reset: Button,
}

impl KeyCode {
    builder_methods!(Self);

    /// `value` is the key bound now (`host.mod_key(owner, id)`), `default` the registration's.
    pub fn new(name: Text, owner: &str, id: &str, value: &str, default: &str) -> Self {
        KeyCode {
            base: Base::new(name),
            owner: owner.to_owned(),
            id: id.to_owned(),
            value: value.to_owned(),
            original: value.to_owned(),
            default: default.to_owned(),
            capturing: false,
            pressed: None,
            button: Button::new(150),
            reset: Button::new(0),
        }
    }
    fn commit(&mut self) {
        if let Some(key) = self.pressed.take() {
            self.value = key;
            self.capturing = false;
        }
    }
    /// `InputConstants.Key.getDisplayName`: a key without a name of its own (a letter or digit,
    /// which Java asks GLFW for) shows its character.
    fn message(&self, cx: &Cx) -> Text {
        let name = match self.value.strip_prefix("key.keyboard.") {
            Some(key) if cx.host.translate(&self.value).is_none() => Text::literal(key.to_uppercase()),
            _ => Text::translate(self.value.as_str(), vec![]),
        };
        if !self.capturing {
            return name;
        }
        colored(Text::literal("> "), "white")
            .append(colored(name, "yellow"))
            .append(colored(Text::literal(" <"), "white"))
    }
    fn start(&mut self) {
        self.capturing = true;
        self.pressed = None;
        self.value = UNKNOWN_KEY.to_owned();
    }
}

fn mouse_key(button: u32) -> String {
    match button {
        0 => "key.mouse.left".into(),
        1 => "key.mouse.right".into(),
        2 => "key.mouse.middle".into(),
        n => format!("key.mouse.{}", n + 1),
    }
}

impl ConfigEntry for KeyCode {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn is_edited(&self) -> bool {
        self.value != self.original
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let reset = place_reset(g.cx, &mut self.reset, row);
        self.reset.active = self.base.is_editable() && self.value != self.default;
        self.button.active = self.base.is_editable();
        self.button.dim = Dim::new(row.x_limit() - 150, row.y, 150 - self.reset.dim.width - 2, 20);
        self.base.label(g, row, self.is_edited(), false);
        let message = self.message(g.cx);
        self.button.render(g, &message);
        self.reset.render(g, &reset);
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if self.capturing {
            self.pressed.get_or_insert_with(|| mouse_key(e.button));
            return true;
        }
        if self.button.clicked(cx, e) {
            self.start();
            (self.button.focused, self.reset.focused) = (true, false);
        } else if self.reset.clicked(cx, e) {
            self.value = self.default.clone();
            (self.button.focused, self.reset.focused) = (false, true);
        } else {
            return false;
        }
        true
    }
    fn mouse_released(&mut self, _cx: &Cx, _e: &MouseEvent) {
        if self.capturing {
            self.commit();
        }
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if self.capturing {
            if e.name() == "escape" {
                self.value = UNKNOWN_KEY.to_owned();
                self.capturing = false;
                self.pressed = None;
            } else {
                self.pressed.get_or_insert_with(|| e.key.to_owned());
            }
            return true;
        }
        if self.button.key_pressed(cx, e) {
            self.start();
        } else if self.reset.key_pressed(cx, e) {
            self.value = self.default.clone();
        } else {
            return false;
        }
        true
    }
    fn key_released(&mut self, _cx: &Cx, _key: &str) {
        if self.capturing {
            self.commit();
        }
    }
    fn unfocus(&mut self, _cx: &Cx) {
        (self.button.focused, self.reset.focused) = (false, false);
    }
    fn capturing(&self) -> bool {
        self.capturing
    }
    fn save(&mut self, host: &mut dyn ClientHost) {
        // `value.setKey(code)`, `KeyMapping.resetMapping()`, `options.save()`
        if self.value != self.original && !host.set_keybind(&self.owner, &self.id, &self.value, 0) {
            eprintln!("[cloth-config] key binding {}:{} to {} refused", self.owner, self.id, self.value);
        }
    }
}
