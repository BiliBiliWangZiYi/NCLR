//! The entries with rows of their own or none to edit: `SubCategoryListEntry`, `TextListEntry` and
//! `StringListListEntry` (with `BaseListEntry` and its text field cells).

use mod_api::{ClientHost, Text};

use crate::entries::{
    Base, ConfigEntry, ENTRY_HEIGHT, ErrorSupplier, Screen, builder_methods, render_entry,
};
use crate::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, cloth_texture};
use crate::widgets::{Button, EditBox};

const WHITE: u32 = 0xFFFF_FFFF;
const HOVERED_NAME: u32 = 0xFFE6_FE16;

/// A 9x9 piece of `cloth_config.png`.
fn icon(g: &mut Gfx, x: i32, y: i32, u: i32, v: i32) {
    g.region(&cloth_texture("gui/cloth_config"), Dim::new(x, y, 9, 9), [u, v], [256, 256]);
}

// ------------------------------------------------------------------------------------ sub-category

/// `startSubCategory`: entries under a header that folds them away.
pub struct SubCategory {
    base: Base,
    entries: Vec<Box<dyn ConfigEntry>>,
    expanded: bool,
    /// `filteredEntries()`, as of the last tick.
    shown: Vec<usize>,
    label: Dim,
    focused: Option<usize>,
}

impl SubCategory {
    builder_methods!(Self);

    pub fn new(name: Text) -> Self {
        SubCategory {
            base: Base::new(name),
            entries: Vec::new(),
            expanded: false,
            shown: Vec::new(),
            label: Dim::new(0, 0, 0, 0),
            focused: None,
        }
    }
    pub fn add_entry(&mut self, entry: impl ConfigEntry + 'static) {
        self.entries.push(Box::new(entry));
    }
    pub fn with(mut self, entry: impl ConfigEntry + 'static) -> Self {
        self.add_entry(entry);
        self
    }
    pub fn with_boxed(mut self, entries: Vec<Box<dyn ConfigEntry>>) -> Self {
        self.entries.extend(entries);
        self
    }
    /// `setExpanded` of the builder.
    pub fn set_expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }
    fn is_expanded(&self) -> bool {
        self.expanded && self.base.is_enabled()
    }
    fn focus(&mut self, cx: &Cx, keep: Option<usize>) {
        for (i, e) in self.entries.iter_mut().enumerate() {
            if Some(i) != keep {
                e.unfocus(cx);
            }
        }
        self.focused = keep;
    }
    fn captured(&mut self) -> Option<&mut Box<dyn ConfigEntry>> {
        self.entries.iter_mut().find(|e| e.capturing())
    }
}

impl ConfigEntry for SubCategory {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn item_height(&self) -> i32 {
        if !self.is_expanded() {
            return ENTRY_HEIGHT;
        }
        ENTRY_HEIGHT + self.shown.iter().map(|&i| self.entries[i].item_height()).sum::<i32>()
    }
    fn area_height(&self) -> i32 {
        20
    }
    fn more_height(&self) -> i32 {
        if !self.is_expanded() {
            return -1;
        }
        let mut height = ENTRY_HEIGHT;
        let mut most = 0;
        for &i in &self.shown {
            height += self.entries[i].item_height();
            if self.entries[i].more_height() >= 0 {
                most = most.max(height + self.entries[i].more_height());
            }
        }
        most.max(height) - self.item_height()
    }
    fn late_render(&mut self, g: &mut Gfx) {
        if self.is_expanded() {
            for i in self.shown.clone() {
                self.entries[i].late_render(g);
            }
        }
    }
    fn mouse_scrolled(&mut self, cx: &Cx, x: f64, y: f64, dy: f64) -> bool {
        self.is_expanded() && self.entries.iter_mut().any(|e| e.mouse_scrolled(cx, x, y, dy))
    }
    fn tick(&mut self, cx: &Cx, screen: &Screen) {
        self.base.tick(screen.editable);
        for e in &mut self.entries {
            e.tick(cx, screen);
        }
        self.shown = (0..self.entries.len()).filter(|&i| screen.shows(cx, self.entries[i].as_ref())).collect();
    }
    fn is_edited(&self) -> bool {
        self.entries.iter().any(|e| e.is_edited())
    }
    fn error(&self) -> Option<Text> {
        let mut errors = self.entries.iter().filter_map(|e| e.error());
        let first = errors.next()?;
        Some(if errors.next().is_some() { Text::translate("text.cloth-config.multi_error", vec![]) } else { first })
    }
    fn search_tags(&self, cx: &Cx) -> Vec<String> {
        let mut tags: Vec<String> = cx.string(&self.base.name).split(' ').map(str::to_owned).collect();
        tags.extend(self.entries.iter().flat_map(|e| e.search_tags(cx)));
        tags
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        self.label = Dim::new(row.x - 15, row.y, row.width + 15, ENTRY_HEIGHT);
        let inside = self.label.contains(f64::from(g.mouse_x), f64::from(g.mouse_y));
        let state = if !self.base.is_enabled() {
            36
        } else if inside {
            18
        } else {
            0
        };
        icon(g, row.x - 15, row.y + 5, 24, state + if self.is_expanded() { 9 } else { 0 });
        let name = self.base.displayed_name(self.is_edited(), self.error().is_some());
        g.text(&name, row.x, row.y + 6, if inside { HOVERED_NAME } else { WHITE });
        if !self.is_expanded() {
            return;
        }
        let mut y = row.y + ENTRY_HEIGHT;
        for i in self.shown.clone() {
            let height = self.entries[i].item_height();
            render_entry(self.entries[i].as_mut(), g, Dim::new(row.x + 14, y, row.width - 14, height - 4));
            y += height;
        }
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if let Some(entry) = self.captured() {
            return entry.mouse_clicked(cx, e);
        }
        if self.base.is_enabled() && self.label.contains(e.x, e.y) {
            self.expanded = !self.expanded;
            cx.play_down_sound();
            self.focus(cx, None);
            return true;
        }
        if !self.is_expanded() {
            return false;
        }
        for i in self.shown.clone() {
            let entry = &mut self.entries[i];
            if entry.base().is_enabled() && entry.mouse_clicked(cx, e) {
                self.focus(cx, Some(i));
                return true;
            }
        }
        false
    }
    fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        self.focused.is_some_and(|i| self.entries[i].mouse_dragged(cx, e))
    }
    fn mouse_released(&mut self, cx: &Cx, e: &MouseEvent) {
        for entry in self.entries.iter_mut().filter(|e| e.base().is_enabled()) {
            entry.mouse_released(cx, e);
        }
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if let Some(entry) = self.captured() {
            return entry.key_pressed(cx, e);
        }
        self.focused.is_some_and(|i| self.entries[i].key_pressed(cx, e))
    }
    fn key_released(&mut self, cx: &Cx, key: &str) {
        if let Some(entry) = self.captured() {
            entry.key_released(cx, key);
        }
    }
    fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        self.focused.is_some_and(|i| self.entries[i].char_typed(cx, c))
    }
    fn unfocus(&mut self, cx: &Cx) {
        self.focus(cx, None);
    }
    fn capturing(&self) -> bool {
        self.entries.iter().any(|e| e.capturing())
    }
    fn save(&mut self, host: &mut dyn ClientHost) {
        for e in &mut self.entries {
            e.save(host);
        }
    }
}

// -------------------------------------------------------------------------------- text description

/// `startTextDescription`: wrapped text between the rows.
pub struct TextDescription {
    base: Base,
    /// `appendSearchTags`.
    tags: Vec<String>,
    text: Text,
    color: u32,
    /// The wrapped lines, once drawn.
    lines: Option<Vec<Text>>,
}

impl TextDescription {
    builder_methods!(Self);

    pub fn new(text: Text) -> Self {
        TextDescription { base: Base::new(Text::default()), tags: Vec::new(), text, color: WHITE, lines: None }
    }
    pub fn append_search_tags(mut self, tags: impl IntoIterator<Item = String>) -> Self {
        self.tags.extend(tags);
        self
    }
    /// `setColor` of the builder, with alpha.
    pub fn set_color(mut self, color: u32) -> Self {
        self.color = color;
        self
    }
}

impl ConfigEntry for TextDescription {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn item_height(&self) -> i32 {
        match self.lines.as_ref().map(Vec::len) {
            None => 12,
            Some(0) => 0,
            Some(n) => 14 + n as i32 * 12,
        }
    }
    fn is_edited(&self) -> bool {
        false
    }
    /// Java names it with a random id, which no search word finds.
    fn search_tags(&self, _cx: &Cx) -> Vec<String> {
        let mut tags = vec![String::new()];
        tags.extend(self.tags.iter().cloned());
        tags
    }
    fn takes_annotation_tooltips(&self) -> bool {
        false
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let lines = self.lines.insert(g.cx.split(&self.text, row.width));
        let color = if self.base.is_enabled() { self.color } else { 0xFF55_5555 };
        let mut y = row.y + 7;
        for line in lines.iter() {
            g.text(line, row.x, y, color);
            y += 12;
        }
    }
    fn mouse_clicked(&mut self, _cx: &Cx, _e: &MouseEvent) -> bool {
        false
    }
    fn key_pressed(&mut self, _cx: &Cx, _e: &KeyEvent) -> bool {
        false
    }
    fn unfocus(&mut self, _cx: &Cx) {}
    fn save(&mut self, _host: &mut dyn ClientHost) {}
}

// ------------------------------------------------------------------------------------- string list

/// `startStrList`: a list of text fields with add and remove buttons.
pub struct StringList {
    base: Base,
    cells: Vec<EditBox>,
    original: Vec<String>,
    default: Option<Vec<String>>,
    expanded: bool,
    insert_button: bool,
    delete_button: bool,
    insert_in_front: bool,
    /// `setCreateNewInstance`: the text a new cell starts with.
    new_cell: String,
    error: Option<ErrorSupplier<[String]>>,
    cell_error: Option<ErrorSupplier<str>>,
    save: Option<Box<dyn FnMut(Vec<String>)>>,
    reset: Button,
    label: Dim,
    focused: Option<usize>,
}

fn cell(value: &str) -> EditBox {
    let mut field = EditBox::new(value, 100, 18);
    field.bordered = false;
    field.move_to_start();
    field
}

impl StringList {
    builder_methods!(Self);

    pub fn new(name: Text, value: &[String]) -> Self {
        StringList {
            base: Base::new(name),
            cells: value.iter().map(|v| cell(v)).collect(),
            original: value.to_vec(),
            default: None,
            expanded: false,
            insert_button: true,
            delete_button: true,
            insert_in_front: false,
            new_cell: String::new(),
            error: None,
            cell_error: None,
            save: None,
            reset: Button::new(0),
            label: Dim::new(0, 0, 0, 0),
            focused: None,
        }
    }
    pub fn set_default_value(mut self, v: Vec<String>) -> Self {
        self.default = Some(v);
        self
    }
    pub fn set_save_consumer(mut self, f: impl FnMut(Vec<String>) + 'static) -> Self {
        self.save = Some(Box::new(f));
        self
    }
    pub fn set_expanded(mut self, v: bool) -> Self {
        self.expanded = v;
        self
    }
    pub fn set_insert_button_enabled(mut self, v: bool) -> Self {
        self.insert_button = v;
        self
    }
    pub fn set_delete_button_enabled(mut self, v: bool) -> Self {
        self.delete_button = v;
        self
    }
    pub fn set_new_cell_value(mut self, v: &str) -> Self {
        self.new_cell = v.to_owned();
        self
    }
    pub fn set_insert_in_front(mut self, v: bool) -> Self {
        self.insert_in_front = v;
        self
    }
    pub fn set_error_supplier(mut self, f: impl Fn(&[String]) -> Option<Text> + 'static) -> Self {
        self.error = Some(Box::new(f));
        self
    }
    pub fn set_cell_error_supplier(mut self, f: impl Fn(&str) -> Option<Text> + 'static) -> Self {
        self.cell_error = Some(Box::new(f));
        self
    }
    fn value(&self) -> Vec<String> {
        self.cells.iter().map(EditBox::value).collect()
    }
    fn is_expanded(&self) -> bool {
        self.expanded && self.base.is_enabled()
    }
    fn is_match_default(&self) -> bool {
        self.default.as_ref().is_some_and(|d| *d == self.value())
    }
    fn cell_error_of(&self, value: &str) -> Option<Text> {
        self.cell_error.as_ref().and_then(|f| f(value))
    }
    fn create_button(&self) -> bool {
        self.insert_button && self.base.is_enabled()
    }
    fn remove_button(&self) -> bool {
        self.delete_button && self.base.is_enabled()
    }
    fn inside_create(&self, x: f64, y: f64) -> bool {
        let (lx, ly) = (f64::from(self.label.x + 12), f64::from(self.label.y + 3));
        self.create_button() && x >= lx && y >= ly && x <= lx + 11.0 && y <= ly + 11.0
    }
    fn inside_delete(&self, x: f64, y: f64) -> bool {
        let lx = f64::from(self.label.x + if self.create_button() { 25 } else { 12 });
        let ly = f64::from(self.label.y + 3);
        self.remove_button() && x >= lx && y >= ly && x <= lx + 11.0 && y <= ly + 11.0
    }
}

impl ConfigEntry for StringList {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn item_height(&self) -> i32 {
        ENTRY_HEIGHT + if self.is_expanded() { 20 * self.cells.len() as i32 } else { 0 }
    }
    fn area_height(&self) -> i32 {
        20
    }
    fn is_edited(&self) -> bool {
        self.error().is_some() || self.value() != self.original
    }
    fn error(&self) -> Option<Text> {
        let value = self.value();
        if let Some(error) = self.error.as_ref().and_then(|f| f(&value)) {
            return Some(error);
        }
        let mut errors = value.iter().filter_map(|v| self.cell_error_of(v));
        let first = errors.next()?;
        Some(if errors.next().is_some() { Text::translate("text.cloth-config.multi_error", vec![]) } else { first })
    }
    fn tooltip_at(&self, mouse_x: i32, mouse_y: i32) -> Vec<Text> {
        let (x, y) = (f64::from(mouse_x), f64::from(mouse_y));
        if self.inside_create(x, y) {
            vec![Text::translate("text.cloth-config.list.add", vec![])]
        } else if self.inside_delete(x, y) {
            vec![Text::translate("text.cloth-config.list.remove", vec![])]
        } else {
            self.tooltip()
        }
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        self.label = Dim::new(row.x - 15, row.y, row.width + 15, ENTRY_HEIGHT);
        let (mx, my) = (f64::from(g.mouse_x), f64::from(g.mouse_y));
        let inside_label = self.label.contains(mx, my);
        let (inside_create, inside_delete) = (self.inside_create(mx, my), self.inside_delete(mx, my));
        let expanded = self.is_expanded();
        let state = if !self.base.is_enabled() {
            36
        } else if inside_label && !inside_create && !inside_delete {
            18
        } else {
            0
        };
        icon(g, row.x - 15, row.y + 5, 33, state + if expanded { 9 } else { 0 });
        if self.create_button() {
            icon(g, row.x - 2, row.y + 5, 42, if inside_create { 9 } else { 0 });
        }
        if self.remove_button() {
            let x = row.x - 15 + if self.create_button() { 26 } else { 13 };
            let v = if !expanded || self.focused.is_none() {
                0
            } else if inside_delete {
                18
            } else {
                9
            };
            icon(g, x, row.y + 5, 51, v);
        }
        let label = Text::translate("text.cloth-config.reset_value", vec![]);
        let width = g.cx.width(&label) + 6;
        self.reset.dim = Dim::new(row.x_limit() - width, row.y, width, 20);
        self.reset.active = self.base.is_editable() && self.default.is_some() && !self.is_match_default();
        self.reset.render(g, &label);
        let (create, remove) = (self.create_button(), self.remove_button());
        let offset = if create || remove { 6 } else { 0 } + if create { 9 } else { 0 } + if remove { 9 } else { 0 };
        let error = self.error().is_some();
        let name = self.base.displayed_name(self.is_edited(), error);
        let hovered = inside_label && !self.reset.dim.contains(mx, my) && !inside_delete && !inside_create;
        let color = if hovered {
            HOVERED_NAME
        } else if error {
            0xFFFF_5555
        } else {
            WHITE
        };
        g.text(&name, row.x + offset, row.y + 6, color);
        if !expanded {
            return;
        }
        let editable = self.base.is_editable();
        let mut y = row.y + ENTRY_HEIGHT;
        let width = row.width - 14;
        for i in 0..self.cells.len() {
            let failed = self.cell_error_of(&self.cells[i].value()).is_some();
            let selected = self.focused == Some(i);
            let field = &mut self.cells[i];
            field.dim = Dim::new(row.x + 14, y + 1, width - 12, 18);
            field.editable = editable;
            field.text_color = if failed { 0xFFFF_5555 } else { 0xFFE0_E0E0 };
            field.render(g, None);
            if selected && editable {
                let color = if failed { 0xFFFF_5555 } else { 0xFFE0_E0E0 };
                g.fill(row.x + 14, y + 12, row.x + 14 + width - 12, y + 13, color);
            }
            y += 20;
        }
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        // `ListLabelWidget`, which lets the reset button have its clicks.
        if self.base.is_enabled() && !self.reset.dim.contains(e.x, e.y) {
            if self.inside_create(e.x, e.y) {
                self.expanded = true;
                self.unfocus(cx);
                if self.insert_in_front {
                    self.cells.insert(0, cell(&self.new_cell));
                } else {
                    self.cells.push(cell(&self.new_cell));
                }
                cx.play_down_sound();
                return true;
            }
            if self.inside_delete(e.x, e.y) {
                if self.is_expanded()
                    && let Some(i) = self.focused.take()
                    && i < self.cells.len()
                {
                    self.cells.remove(i);
                    cx.play_down_sound();
                }
                return true;
            }
            if self.label.contains(e.x, e.y) {
                self.expanded = !self.expanded;
                self.unfocus(cx);
                cx.play_down_sound();
                return true;
            }
        }
        if self.is_expanded() {
            for i in 0..self.cells.len() {
                if self.cells[i].mouse_clicked(cx, e) {
                    self.unfocus(cx);
                    self.cells[i].set_focused(cx, true);
                    self.focused = Some(i);
                    return true;
                }
            }
        }
        if self.reset.clicked(cx, e) {
            self.unfocus(cx);
            if let Some(d) = &self.default {
                self.cells = d.iter().map(|v| cell(v)).collect();
            }
            return true;
        }
        false
    }
    fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        let Some(field) = self.focused.and_then(|i| self.cells.get_mut(i)) else {
            return false;
        };
        field.mouse_dragged(cx, e);
        true
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        let expanded = self.is_expanded();
        self.focused.filter(|_| expanded).and_then(|i| self.cells.get_mut(i)).is_some_and(|f| f.key_pressed(cx, e))
    }
    fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        let expanded = self.is_expanded();
        self.focused.filter(|_| expanded).and_then(|i| self.cells.get_mut(i)).is_some_and(|f| f.char_typed(cx, c))
    }
    fn unfocus(&mut self, cx: &Cx) {
        for field in &mut self.cells {
            field.set_focused(cx, false);
        }
        self.focused = None;
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {
        let value = self.value();
        if let Some(f) = &mut self.save {
            f(value);
        }
    }
}
