//! Particle Interactions' `BlockLocationController`, its element and `FixedDropdownWidget`: a
//! block id or `#tag`, picked from a list with item icons. Built on this library's dropdown.

use std::collections::HashMap;
use std::rc::Rc;

use mod_api::{ItemKey, Text};

use super::{
    Base, ControllerWidget, StringControllerElement, StringElement, StringSource, WHITE, Widget, X_PADDING, base_widget,
    string_controls,
};
use crate::api::{Controller, Opt};
use crate::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent, colored};

/// What the game holds: the blocks that are not air, the block tags, and each block's name and item.
#[derive(Default)]
pub struct BlockList {
    pub ids: Vec<String>,
    pub tags: Vec<String>,
    pub names: HashMap<String, String>,
    pub items: HashMap<String, ItemKey>,
}

const TAG_ICON: &str = "eg_particle_interactions:block_tag_icon";
const MISSING_ICON: &str = "eg_particle_interactions:missing_item_icon";
const NOT_BOUND_ICON: &str = "eg_particle_interactions:components_not_bound";
/// `getDecorationPadding`
const DECORATION: i32 = 16;
const MAX_SHOWN: usize = 7;
const DROPDOWN_PADDING: i32 = 2;

/// `Identifier.parse(value.toLowerCase())`
fn parse(value: &str) -> Option<String> {
    let value = value.to_lowercase();
    let (namespace, path) = match value.split_once(':') {
        Some(("", path)) => ("minecraft", path),
        Some((namespace, path)) => (namespace, path),
        None => ("minecraft", value.as_str()),
    };
    let common = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.-".contains(c);
    (namespace.chars().all(common) && path.chars().all(|c| common(c) || c == '/')).then(|| format!("{namespace}:{path}"))
}

impl BlockList {
    /// `validateBlockOrTagLocationWithFallback`
    fn validate(&self, value: &str) -> Option<String> {
        if value.starts_with('#') {
            return parse(&value.replace('#', "")).map(|id| format!("#{id}"));
        }
        parse(value).filter(|id| self.ids.iter().any(|b| b == id))
    }

    /// `getMatchingLocations` / `getMatchingTagLocations`
    fn search(&self, from: &[String], search: &str) -> Vec<String> {
        let unspaced = search.replace(' ', "_");
        let separator = unspaced.find(':');
        let mut out: Vec<String> = from
            .iter()
            .filter(|id| {
                let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
                match separator {
                    Some(at) => namespace == &unspaced[..at] && path.starts_with(&unspaced[at + 1..]),
                    None => {
                        // The registry entry's `toString`, which the mod also searches.
                        let entry = if self.ids.iter().any(|b| b == *id) {
                            format!("optional[reference{{resourcekey[minecraft:block / {id}]=block{{{id}}}}}]")
                        } else {
                            "optional.empty".to_owned()
                        };
                        path.contains(&unspaced) || entry.contains(&unspaced.to_lowercase())
                    }
                }
            })
            .cloned()
            .collect();
        let start = separator.map_or(unspaced.as_str(), |at| &unspaced[at + 1..]).to_lowercase();
        // `Identifier.compareTo`: the path, then the namespace.
        let key = |id: &str| {
            let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
            (!path.starts_with(&start), path.to_owned(), namespace.to_owned())
        };
        out.sort_by_cached_key(|id| key(id));
        out
    }

    /// `computeMatchingValues`
    fn matching(&self, input: &str) -> Vec<String> {
        if let Some(rest) = input.strip_prefix('#') {
            let mut out = Vec::new();
            if let Some(typed) = self.validate(input).filter(|id| !id.ends_with(':')) {
                out.push(typed);
            }
            out.extend(self.search(&self.tags, &rest.replace('#', "")).into_iter().map(|t| format!("#{t}")));
            return out;
        }
        self.search(&self.ids, input)
    }

    /// `TextUtil.formatIdentifierToChatComponent`
    fn formatted(value: &str) -> Text {
        match value.split_once(':') {
            Some((namespace, path)) => {
                let mut text = Text::literal("");
                text.children.push(colored(Text::literal(format!("{namespace}:")), "#bababa"));
                text.children.push(Text::literal(path));
                text
            }
            None => Text::literal(value),
        }
    }

    /// The item of a value at `x`, `y`, or the icon standing for it.
    fn icon(&self, g: &mut Gfx, value: &str, x: i32, y: i32) {
        if value.starts_with('#') {
            g.blit_sprite(TAG_ICON, x, y, 16, 16);
        } else if !g.cx.in_world {
            g.blit_sprite(NOT_BOUND_ICON, x, y, 16, 16);
        } else if !self.items.get(value).is_some_and(|&item| g.draw.item(item, [x as f32, y as f32], 16.0)) {
            g.blit_sprite(MISSING_ICON, x, y, 16, 16);
        }
    }
}

#[derive(Clone)]
pub struct BlockLocationController {
    pub list: Rc<BlockList>,
}

impl Controller<String> for BlockLocationController {
    fn format(&self, option: &dyn Opt<String>) -> Text {
        let value = option.pending_value();
        if value.starts_with('#') {
            return BlockList::formatted(&value);
        }
        match self.list.names.get(&value) {
            Some(name) => Text::literal(name.clone()),
            None => Text::literal(value),
        }
    }
    fn provide_widget(self: Rc<Self>, option: Rc<dyn Opt<String>>, cx: &Cx, dim: Dim) -> Box<dyn Widget> {
        let source = Source { option: option.clone(), control: self.clone() };
        Box::new(Element {
            field: StringControllerElement::new(cx, option.clone(), Box::new(source), dim, false),
            option,
            list: self.list.clone(),
            matching: Vec::new(),
            popup: None,
        })
    }
}

struct Source {
    option: Rc<dyn Opt<String>>,
    control: Rc<BlockLocationController>,
}

impl StringSource for Source {
    fn get_string(&self) -> String {
        self.option.pending_value()
    }
    fn set_from_string(&self, value: &str) {
        if let Some(v) = self.control.list.validate(value) {
            self.option.request_set(v);
        }
    }
    fn format_value(&self) -> Text {
        self.control.format(&*self.option)
    }
}

struct Popup {
    dim: Dim,
    first_visible: usize,
    selected: usize,
}

struct Element {
    field: StringControllerElement,
    option: Rc<dyn Opt<String>>,
    list: Rc<BlockList>,
    matching: Vec<String>,
    popup: Option<Popup>,
}

impl Element {
    fn compute_matching(&mut self) {
        self.matching = self.list.matching(&self.field.text());
    }
    fn create_dropdown(&mut self, cx: &Cx) {
        self.compute_matching();
        self.popup = Some(Popup { dim: Dim::default(), first_visible: 0, selected: 0 });
        self.place_dropdown(cx);
    }
    /// The fixed dropdown's rule: the chosen match is what is kept, whatever was typed.
    fn remove_dropdown(&mut self) {
        let selected = self.popup.take().map_or(0, |p| p.selected);
        if let Some(chosen) = self.matching.get(selected) {
            self.field.input = chosen.chars().collect();
        } else if self.list.validate(&self.field.text()).is_none() {
            self.field.input = self.option.pending_value().chars().collect();
        }
        self.field.caret = self.field.input.len();
        self.field.selection = 0;
    }
    fn place_dropdown(&mut self, cx: &Cx) {
        let d = self.field.base.dim;
        let height = d.height * self.matching.len().min(MAX_SHOWN) as i32;
        let mut y = d.y - height - DROPDOWN_PADDING;
        if y < cx.screen.tab_area.y {
            y = d.y_limit() + DROPDOWN_PADDING;
        }
        if let Some(p) = &mut self.popup {
            p.dim = Dim::new(d.x, y, d.width, height);
        }
    }
    /// What was typed changed: the list starts from its top.
    fn retype(&mut self, cx: &Cx) {
        self.compute_matching();
        if let Some(p) = &mut self.popup {
            p.first_visible = 0;
            p.selected = 0;
        }
        self.place_dropdown(cx);
    }
    fn select_entry(&mut self, next: bool) {
        let len = self.matching.len();
        let Some(p) = &mut self.popup else { return };
        if len == 0 {
            return;
        }
        p.selected = if next { (p.selected + 1) % len } else { (p.selected.min(len - 1) + len - 1) % len };
        let shown = p.selected as i32 - p.first_visible as i32;
        let half = (MAX_SHOWN / 2) as i32;
        if if next { shown >= half } else { shown <= half } {
            let begin = p.selected.saturating_sub(MAX_SHOWN / 2);
            p.first_visible = begin.min(len.saturating_sub(MAX_SHOWN));
        }
    }
}

impl ControllerWidget for Element {
    string_controls!(field);
    fn value_text(&self, _cx: &Cx) -> Text {
        self.field.field_value_text()
    }
    fn control_width(&self, cx: &Cx) -> i32 {
        let width = if self.is_hovered() { self.hovered_control_width(cx) } else { self.unhovered_control_width(cx) };
        width + DECORATION
    }
    fn value_color(&self) -> u32 {
        if self.field.input_focused && self.list.validate(&self.field.text()).is_none() {
            return 0xFFF0_6080;
        }
        if self.is_available() { WHITE } else { super::INACTIVE_COLOR }
    }
    fn render_value_text(&mut self, g: &mut Gfx) {
        let (dim, bounds) = (self.field.base.dim, self.field.bounds);
        self.field.base.dim = dim.with_width(dim.width - DECORATION);
        self.field.bounds = bounds.with_x(bounds.x - DECORATION);
        self.render_field_value(g);
        (self.field.base.dim, self.field.bounds) = (dim, bounds);
        let value = self.option.pending_value();
        self.list.icon(g, &value, dim.x_limit() - X_PADDING - DECORATION + 2, dim.y + 2);
        if self.popup.is_none() && g.mouse_over(dim) {
            g.tooltip.set(Some(BlockList::formatted(&value)));
        }
    }
}

impl StringElement for Element {
    fn field(&self) -> &StringControllerElement {
        &self.field
    }
    fn field_mut(&mut self) -> &mut StringControllerElement {
        &mut self.field
    }
    fn unfocus_element(&mut self, _cx: &Cx) {
        if self.popup.is_some() {
            self.remove_dropdown();
        }
        self.field.unfocus_field();
    }
}

impl Widget for Element {
    base_widget!();
    fn set_dimension(&mut self, cx: &Cx, dim: Dim) {
        self.field.sync();
        self.field.set_bounds(cx, dim);
        if self.popup.is_some() {
            self.place_dropdown(cx);
            if dim.y < cx.screen.tab_area.y || dim.y_limit() > cx.screen.tab_area.y_limit() {
                self.remove_dropdown();
            }
        }
    }
    fn render(&mut self, g: &mut Gfx) {
        self.field.sync();
        self.render_control(g);
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        let mut shifted = *e;
        shifted.x += f64::from(DECORATION);
        if !self.field_mouse_clicked(cx, &shifted) {
            return false;
        }
        if self.popup.is_none() {
            self.create_dropdown(cx);
            self.do_select_all(cx);
        }
        true
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if !self.field.input_focused {
            return false;
        }
        if self.popup.is_some() {
            match e.name() {
                "down" => self.select_entry(true),
                "up" => self.select_entry(false),
                "tab" => self.select_entry(!e.has_shift_down()),
                _ => {
                    let before = self.field.text();
                    let handled = self.field_key_pressed(cx, e);
                    if self.popup.is_some() && self.field.text() != before {
                        self.retype(cx);
                    }
                    return handled;
                }
            }
            return true;
        }
        if matches!(e.name(), "enter" | "keypad.enter") {
            self.create_dropdown(cx);
            return true;
        }
        self.field_key_pressed(cx, e)
    }
    fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        if !self.field.input_focused {
            return false;
        }
        if self.popup.is_none() {
            self.create_dropdown(cx);
        }
        let typed = self.field_char_typed(cx, c);
        self.retype(cx);
        typed
    }
    fn set_focused(&mut self, cx: &Cx, focused: bool) {
        if focused {
            self.do_select_all(cx);
            self.field.base.focused = true;
            self.field.input_focused = true;
        } else {
            self.unfocus_element(cx);
        }
    }
    fn unfocus(&mut self, cx: &Cx) {
        self.unfocus_element(cx);
    }

    fn popup_visible(&self) -> bool {
        self.popup.is_some()
    }
    fn popup_render(&mut self, g: &mut Gfx) {
        let Some(p) = &self.popup else { return };
        if self.matching.is_empty() {
            return;
        }
        let (d, entry) = (p.dim, self.field.base.dim.height);
        g.blit("gui/menu_background", d.x, d.y, [0.0, 0.0], d.width, d.height, [32, 32], 0xFF3F_3F3F);
        g.outline(d.x, d.y, d.width, d.height, WHITE);
        let y = d.y + 2 + entry * (p.selected as i32 - p.first_visible as i32);
        g.fill(d.x, y, d.x_limit(), y + entry, 0x7F00_0000);
        g.outline(d.x, y, d.width, entry, WHITE);
        let first = p.first_visible.min(self.matching.len());
        let last = (first + MAX_SHOWN).min(self.matching.len());
        for (row, value) in self.matching[first..last].iter().enumerate() {
            let text = Text::literal(g.cx.shorten(value, self.field.base.dim.width - 20 - DECORATION, "..."));
            let row_y = d.y + 2 + entry * row as i32;
            let text_y = (row_y as f32 + entry as f32 / 2.0 - LINE_HEIGHT as f32 / 2.0) as i32;
            g.text(&text, d.x_limit() - X_PADDING - DECORATION - g.cx.width(&text), text_y, WHITE);
            self.list.icon(g, value, d.x_limit() - 2 - DECORATION, row_y + 1);
        }
    }
    fn popup_is_mouse_over(&self, x: f64, y: f64) -> bool {
        self.popup.as_ref().is_some_and(|p| p.dim.is_point_inside(x as i32, y as i32))
    }
    fn popup_mouse_clicked(&mut self, cx: &Cx, _e: &MouseEvent) -> bool {
        self.unfocus_element(cx);
        true
    }
    fn popup_mouse_scrolled(&mut self, _cx: &Cx, x: f64, y: f64, vertical: f64) -> bool {
        if !self.popup_is_mouse_over(x, y) {
            return false;
        }
        let len = self.matching.len();
        if let Some(p) = &mut self.popup {
            if vertical < 0.0 {
                if p.first_visible + 1 + MAX_SHOWN <= len {
                    p.first_visible += 1;
                }
                p.selected = p.selected.max(p.first_visible);
            } else {
                p.first_visible = p.first_visible.saturating_sub(1);
                p.selected = p.selected.min(p.first_visible + MAX_SHOWN - 1);
            }
        }
        true
    }
    fn popup_mouse_moved(&mut self, _cx: &Cx, x: f64, y: f64) {
        if !self.popup_is_mouse_over(x, y) {
            return;
        }
        let (entry, len) = (self.field.base.dim.height, self.matching.len());
        if let Some(p) = &mut self.popup {
            let index = ((y - p.dim.y as f64) / entry as f64) as usize;
            p.selected = (p.first_visible + index).min(len.saturating_sub(1));
        }
    }
    fn popup_close(&mut self, _cx: &Cx) {
        self.remove_dropdown();
    }
}
