//! `DropdownBoxEntry` as `startDropdownMenu` builds it: the text box top element and the default
//! cells (132 wide, 14 high, 7 shown).

use mod_api::{ClientHost, Text};

use crate::entries::{Base, ConfigEntry, ErrorSupplier, Screen, builder_methods};
use crate::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use crate::screen::{SCROLL_STEP, Scroll};
use crate::widgets::{Button, EditBox};

const CELL_WIDTH: i32 = 132;
const CELL_HEIGHT: i32 = 14;
const MAX_HEIGHT: i32 = CELL_HEIGHT * 7;

pub struct Dropdown<T: Clone + PartialEq> {
    base: Base,
    original: T,
    default: Option<T>,
    to_object: Box<dyn Fn(&str) -> Option<T>>,
    to_text: Box<dyn Fn(&T) -> Text>,
    selections: Vec<T>,
    suggestion_mode: bool,
    field: EditBox,
    /// The field has its first text.
    named: bool,
    /// The menu is open: the entry and its box have the focus.
    open: bool,
    /// The cells to show, as indices into `selections`.
    current: Vec<usize>,
    /// The text `current` was searched with.
    keyword: Option<String>,
    scroll: Scroll,
    /// The scrollbar is dragged, from this height.
    dragging_bar: Option<f64>,
    bounds: Dim,
    error: Option<ErrorSupplier<str>>,
    save: Option<Box<dyn FnMut(T)>>,
    reset: Button,
}

impl<T: Clone + PartialEq> Dropdown<T> {
    builder_methods!(Self);

    /// `TopCellElementBuilder.of(value, toObject, toText)` and `setSelections`.
    pub fn new(
        name: Text,
        value: T,
        to_object: impl Fn(&str) -> Option<T> + 'static,
        to_text: impl Fn(&T) -> Text + 'static,
        selections: Vec<T>,
    ) -> Self {
        let mut field = EditBox::new("", 148, 18);
        field.bordered = false;
        Dropdown {
            base: Base::new(name),
            original: value,
            default: None,
            to_object: Box::new(to_object),
            to_text: Box::new(to_text),
            selections,
            suggestion_mode: true,
            field,
            named: false,
            open: false,
            current: Vec::new(),
            keyword: None,
            scroll: Scroll::default(),
            dragging_bar: None,
            bounds: Dim::new(0, 0, 150, 20),
            error: None,
            save: None,
            reset: Button::new(0),
        }
    }
    pub fn set_default_value(mut self, v: T) -> Self {
        self.default = Some(v);
        self
    }
    pub fn set_suggestion_mode(mut self, v: bool) -> Self {
        self.suggestion_mode = v;
        self
    }
    pub fn set_save_consumer(mut self, f: impl FnMut(T) + 'static) -> Self {
        self.save = Some(Box::new(f));
        self
    }
    pub fn set_error_supplier(mut self, f: impl Fn(&str) -> Option<Text> + 'static) -> Self {
        self.error = Some(Box::new(f));
        self
    }

    fn text_of(&self, cx: &Cx, v: &T) -> String {
        cx.string(&(self.to_text)(v))
    }
    fn set_value(&mut self, cx: &Cx, v: &T) {
        let text = self.text_of(cx, v);
        self.field.set_value(&text);
        self.field.move_to_start();
    }
    /// The box's object, or the first one while the text names none.
    fn value(&self) -> T {
        (self.to_object)(&self.field.value()).unwrap_or_else(|| self.original.clone())
    }
    fn menu_height(&self) -> i32 {
        (CELL_HEIGHT * self.current.len() as i32).min(MAX_HEIGHT).max(CELL_HEIGHT)
    }
    fn max_scroll(&self) -> f64 {
        f64::from((CELL_HEIGHT * self.current.len() as i32 - self.menu_height()).max(0))
    }
    /// The menu's top edge: `lastRectangle`'s bottom.
    fn menu_top(&self) -> i32 {
        self.bounds.y + 19
    }
    fn over_menu(&self, x: f64, y: f64) -> bool {
        let top = f64::from(self.menu_top());
        self.open
            && x >= f64::from(self.bounds.x)
            && x <= f64::from(self.bounds.x + CELL_WIDTH)
            && y >= top
            && y <= top + f64::from(self.menu_height() + 1)
    }
    fn cell_width(&self) -> i32 {
        if self.max_scroll() > 6.0 { CELL_WIDTH - 6 } else { CELL_WIDTH }
    }
    /// The shown cell under the point.
    fn cell_at(&self, x: f64, y: f64) -> Option<usize> {
        let top = self.menu_top();
        let mut cy = f64::from(top) - self.scroll.amount;
        for &i in &self.current {
            let shown = cy + f64::from(CELL_HEIGHT) >= f64::from(top) && cy <= f64::from(top + self.menu_height() + 1);
            let (l, t) = (f64::from(self.bounds.x), cy.trunc());
            if shown && x >= l && x <= l + f64::from(self.cell_width()) && y >= t && y <= t + f64::from(CELL_HEIGHT) {
                return Some(i);
            }
            cy += f64::from(CELL_HEIGHT);
        }
        None
    }
    fn search(&mut self, cx: &Cx) {
        let keyword = self.field.value();
        if self.keyword.as_deref() == Some(keyword.as_str()) {
            return;
        }
        self.keyword = Some(keyword.clone());
        let lower = keyword.to_lowercase();
        self.current = (0..self.selections.len()).collect();
        if !self.suggestion_mode {
            return;
        }
        let names: Vec<String> = self.selections.iter().map(|v| self.text_of(cx, v)).collect();
        self.current.retain(|&i| names[i].to_lowercase().contains(&lower));
        if !lower.is_empty() {
            self.current.sort_by(|&a, &b| similarity(&names[b], &lower).total_cmp(&similarity(&names[a], &lower)));
        }
        self.scroll.set(0.0);
    }
    fn close(&mut self, cx: &Cx) {
        self.open = false;
        self.dragging_bar = None;
        self.field.set_focused(cx, false);
    }
}

/// `editDistance`, without case.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut costs: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut last = i;
        for j in 1..=b.len() {
            let mut value = costs[j - 1];
            if a[i - 1] != b[j - 1] {
                value = value.min(last).min(costs[j]) + 1;
            }
            costs[j - 1] = last;
            last = value;
        }
        costs[b.len()] = last;
    }
    costs[b.len()]
}

fn similarity(a: &str, b: &str) -> f64 {
    let longer = a.chars().count().max(b.chars().count());
    if longer == 0 {
        return 1.0;
    }
    (longer as f64 - edit_distance(a, b) as f64) / longer as f64
}

impl<T: Clone + PartialEq> ConfigEntry for Dropdown<T> {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn area_height(&self) -> i32 {
        20
    }
    fn more_height(&self) -> i32 {
        if self.open { self.menu_height() } else { -1 }
    }
    fn tick(&mut self, cx: &Cx, screen: &Screen) {
        self.base.tick(screen.editable);
        if !self.named {
            self.named = true;
            let text = self.text_of(cx, &self.original);
            self.field.set_value(&text);
        }
        self.search(cx);
    }
    fn is_edited(&self) -> bool {
        self.error().is_some() || self.value() != self.original
    }
    fn error(&self) -> Option<Text> {
        if !self.named {
            return None;
        }
        let text = self.field.value();
        if let Some(error) = self.error.as_ref().and_then(|f| f(&text)) {
            return Some(error);
        }
        (self.to_object)(&text).is_none().then(|| Text::literal("Invalid Value!"))
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let label = Text::translate("text.cloth-config.reset_value", vec![]);
        let reset_width = g.cx.width(&label) + 6;
        self.reset.dim = Dim::new(row.x_limit() - reset_width, row.y, reset_width, 20);
        let error = self.error().is_some();
        self.reset.active = self.base.is_editable() && self.default.as_ref().is_some_and(|d| *d != self.value() || error);
        self.bounds = Dim::new(row.x_limit() - 149, row.y, 150 - reset_width - 4, 20);
        let name = self.base.displayed_name(self.is_edited(), error);
        g.text(&name, row.x, row.y + 6, if error { 0xFFFF_5555 } else { 0xFFFF_FFFF });
        self.reset.render(g, &label);
        let b = self.bounds;
        g.fill(b.x, b.y, b.x_limit(), b.y_limit(), if self.open { 0xFFFF_FFFF } else { 0xFFA0_A0A0 });
        g.fill(b.x + 1, b.y + 1, b.x_limit() - 1, b.y_limit() - 1, 0xFF00_0000);
        self.field.dim = Dim::new(b.x + 4, b.y + 6, b.width - 8, 18);
        self.field.editable = self.base.is_editable();
        self.field.text_color = if error { 0xFFFF_5555 } else { 0xFFFF_FFFF };
        self.field.render(g, None);
    }
    fn late_render(&mut self, g: &mut Gfx) {
        if !self.open {
            return;
        }
        let now = g.cx.host.millis();
        let max = self.max_scroll();
        self.scroll.update(max, f64::from(g.a), now);
        let scroll = self.scroll.amount;
        let (x, top, height) = (self.bounds.x, self.menu_top(), self.menu_height());
        g.fill(x, top, x + CELL_WIDTH, top + height + 1, 0xFFFF_FFFF);
        g.fill(x + 1, top + 1, x + CELL_WIDTH - 1, top + height, 0xFF00_0000);
        let width = self.cell_width();
        if g.enable_scissor(x, top + 1, x + CELL_WIDTH - 6, top + height) {
            let mut y = f64::from(top) - scroll;
            for &i in &self.current {
                if y + f64::from(CELL_HEIGHT) >= f64::from(top) && y <= f64::from(top + height + 1) {
                    let cy = y as i32;
                    g.fill(x + 1, cy, x + CELL_WIDTH, cy + CELL_HEIGHT, 0xFF00_0000);
                    let (mx, my) = (g.mouse_x, g.mouse_y);
                    let hovered = mx >= x && mx <= x + width && my >= cy && my <= cy + CELL_HEIGHT;
                    if hovered {
                        g.fill(x + 1, cy + 1, x + width - 1, cy + CELL_HEIGHT - 1, 0xFF19_1919);
                    }
                    let color = if hovered { 0xFFFF_FFFF } else { 0xFF88_8888 };
                    g.text(&(self.to_text)(&self.selections[i]), x + 6, cy + 3, color);
                }
                y += f64::from(CELL_HEIGHT);
            }
            g.disable_scissor();
        }
        if self.current.is_empty() {
            let text = Text::translate("text.cloth-config.dropdown.value.unknown", vec![]);
            g.centered_text(&text, x + CELL_WIDTH / 2, top + 3, 0xFFFF_FFFF);
        }
        if max > 6.0 {
            let max = max as i32;
            let bar = (height * height / max).clamp(32, (height - 8).max(32)).max(10);
            let y = (scroll as i32 * (height - bar) / max + top + 1).max(top + 1).min(top + 1 + height - bar);
            g.blit_sprite("widget/scroller", x + CELL_WIDTH - 6, y, 6, bar);
        }
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        let (in_box, in_menu) = (self.bounds.contains(e.x, e.y), self.over_menu(e.x, e.y));
        let cell = if self.open { self.cell_at(e.x, e.y).filter(|_| in_menu) } else { None };
        let was_open = self.open;
        if was_open && !in_box && !in_menu {
            self.close(cx);
        }
        if let Some(i) = cell {
            let value = self.selections[i].clone();
            self.set_value(cx, &value);
            self.close(cx);
            return true;
        }
        if in_menu && !in_box {
            let bar = f64::from(self.bounds.x + CELL_WIDTH - 6);
            if e.button == 0 && e.x >= bar && e.x < bar + 6.0 {
                self.dragging_bar = Some(e.y);
            }
            return true;
        }
        if in_box {
            // A click in the box while the menu is open closes it.
            if was_open {
                self.close(cx);
            } else {
                self.open = true;
                if self.suggestion_mode {
                    self.field.mouse_clicked(cx, e);
                }
            }
            return true;
        }
        if self.reset.clicked(cx, e) {
            if let Some(d) = self.default.clone() {
                self.set_value(cx, &d);
            }
            return true;
        }
        false
    }
    fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        if let Some(from) = self.dragging_bar {
            let (top, height, max) = (f64::from(self.menu_top()), f64::from(self.menu_height()), self.max_scroll());
            let value = if e.y < top {
                0.0
            } else if e.y > top + height {
                max
            } else {
                let bar = (height * height / max.max(1.0)).trunc().clamp(32.0, (height - 8.0).max(32.0));
                (self.scroll.amount + (e.y - from) * (max / (height - bar).max(1.0)).max(1.0)).clamp(0.0, max)
            };
            self.scroll.set(value);
            self.dragging_bar = Some(e.y);
            return true;
        }
        self.field.mouse_dragged(cx, e);
        self.field.is_focused()
    }
    fn mouse_released(&mut self, _cx: &Cx, _e: &MouseEvent) {
        self.dragging_bar = None;
    }
    fn mouse_scrolled(&mut self, cx: &Cx, x: f64, y: f64, dy: f64) -> bool {
        if !self.over_menu(x, y) {
            return false;
        }
        self.scroll.offset(-dy * SCROLL_STEP, cx.host.millis());
        true
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        if !self.field.is_focused() {
            return false;
        }
        if e.name() == "enter" {
            // `selectFirstRecommendation`
            if let Some(&i) = self.current.first() {
                let value = self.selections[i].clone();
                self.set_value(cx, &value);
                self.field.set_focused(cx, false);
            }
            return true;
        }
        self.suggestion_mode && self.field.key_pressed(cx, e)
    }
    fn char_typed(&mut self, cx: &Cx, c: char) -> bool {
        self.suggestion_mode && self.field.is_focused() && self.field.char_typed(cx, c)
    }
    fn unfocus(&mut self, cx: &Cx) {
        self.close(cx);
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {
        let value = self.value();
        if let Some(f) = &mut self.save {
            f(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{edit_distance, similarity};

    #[test]
    fn distance_ignores_case() {
        assert_eq!(edit_distance("Kitten", "sitting"), 3);
        assert_eq!(edit_distance("abc", "ABC"), 0);
        assert_eq!(similarity("", ""), 1.0);
        assert_eq!(similarity("fps", "fp"), 2.0 / 3.0);
    }
}
