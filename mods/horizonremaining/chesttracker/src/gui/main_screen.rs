//! `ChestTrackerScreen` with its `ItemListWidget`.
use super::edit::EditBox;
use super::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use super::panel::{Ev, Kind, Panel, Widget};
use super::{A, Go, MARGIN, SLOT, SMALL_MARGIN};
use crate::config::{self, ct};
use crate::filter;
use crate::memory::Memory;
use crate::storage;
use crate::util::{lit, tr, tr_with};
use crate::wii::criteria::{Context, SearchRequest, from_stack};
use mod_api::*;
use searchables::{AutoComplete, Completion, Highlighter};
use std::cell::{Cell, RefCell};

const BUTTON: i32 = 14;

macro_rules! choices {
    ($name:ident, $dir:literal, $lang:literal: $($variant:ident $sprite:literal $key:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum $name { $($variant,)* }
        impl $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)*];
            fn next(self) -> Self {
                Self::ALL[(self as usize + 1) % Self::ALL.len()]
            }
            fn sprite(self) -> String {
                format!("{}/{}", $dir, match self { $(Self::$variant => $sprite,)* })
            }
            fn tooltip(self) -> Text {
                let key = match self { $(Self::$variant => $key,)* };
                tr_with($lang, [tr(&format!("{}.{key}", $lang))])
            }
        }
    };
}
choices! { ContainerFilter, "container_filter", "chesttracker.gui.containerFilter":
    All "all" "all",
    Chests "chests" "chests",
    Barrels "barrels" "barrels",
    ShulkerBoxes "shulker_boxes" "shulkerBoxes",
    Hoppers "hoppers" "hoppers",
    Furnaces "furnaces" "furnaces",
}
choices! { ItemSort, "item_sort", "chesttracker.gui.itemSort":
    CountDescending "count_descending" "countDescending",
    CountAscending "count_ascending" "countAscending",
    AlphabeticalDescending "alphabetical_descending" "alphabeticalDescending",
    AlphabeticalAscending "alphabetical_ascending" "alphabeticalAscending",
}

impl ContainerFilter {
    fn test(self, memory: &Memory) -> bool {
        let id = memory.container.as_deref().unwrap_or("");
        let path = id.split_once(':').map_or(id, |p| p.1);
        match self {
            Self::All => true,
            Self::Chests => path == "chest" || path.ends_with("_chest"),
            Self::Barrels => id == "minecraft:barrel",
            Self::ShulkerBoxes => path == "shulker_box" || path.ends_with("_shulker_box"),
            Self::Hoppers => id == "minecraft:hopper",
            Self::Furnaces => ["furnace", "blast_furnace", "smoker"].contains(&path),
        }
    }
}
impl ItemSort {
    fn sort(self, cx: &Cx, items: &mut Vec<ItemStack>) {
        let name = |s: &ItemStack| -> Vec<u16> {
            format!("[{}]", crate::item::hover_name(cx.host, s)).to_lowercase().encode_utf16().collect()
        };
        match self {
            Self::CountDescending => items.sort_by_key(|s| std::cmp::Reverse(s.count())),
            Self::CountAscending => items.sort_by_key(|s| s.count()),
            Self::AlphabeticalDescending => items.sort_by_cached_key(name),
            Self::AlphabeticalAscending => items.sort_by_cached_key(|s| std::cmp::Reverse(name(s))),
        }
    }
}

thread_local! {
    static FILTER: Cell<ContainerFilter> = const { Cell::new(ContainerFilter::All) };
    static SORT: Cell<ItemSort> = const { Cell::new(ItemSort::CountDescending) };
    /// The stack whose tooltip the game draws over the screen (`mixin/item_tooltip.rs`).
    static TOOLTIP: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// `ItemListWidget.pendingTooltip`.
pub struct Pending {
    pub stack: ItemStack,
    pub at: [f32; 2],
    /// The green line under a count above 999.
    pub count: Option<Text>,
}
pub fn take_tooltip() -> Option<Pending> {
    TOOLTIP.take()
}

pub struct Main {
    pub panel: Panel<A>,
    corner: [i32; 2],
    menu: [i32; 2],
    /// Columns and rows shown.
    grid: [i32; 2],
    key: String,
    items: Vec<ItemStack>,
    shown: Vec<ItemStack>,
    offset: i32,
    complete: Option<AutoComplete>,
    completion: Completion,
    search: String,
    opened: bool,
}

impl Main {
    pub fn new(h: &dyn ClientHost) -> Self {
        Self {
            panel: Panel::default(),
            corner: [0; 2],
            menu: [0; 2],
            grid: [9, 6],
            key: crate::providers::current_key(h).unwrap_or_else(|| "chesttracker:unknown".into()),
            items: Vec::new(),
            shown: Vec::new(),
            offset: 0,
            complete: None,
            completion: Completion::default(),
            search: String::new(),
            opened: false,
        }
    }
    pub fn close(&self) -> Go {
        Go::Close
    }

    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        if storage::loaded_id().is_none() {
            return Some(Go::Close);
        }
        let config = ct();
        let gui = &config.gui;
        let fit = |mut n: i32, base: i32, from: i32, room: i32| loop {
            let size = base + (n - from) * SLOT;
            if size <= room || n <= from {
                return (n, size);
            }
            n -= 1;
        };
        let (columns, width) = fit(gui.grid_width, 192, config::MIN_GRID_COLUMNS, cx.width);
        let (rows, height) = fit(gui.grid_height, 156, config::MIN_GRID_ROWS, cx.height);
        (self.grid, self.menu) = ([columns, rows], [width, height]);
        let [left, top] = [(cx.width - width) / 2, (cx.height - height) / 2];
        self.corner = [left, top];
        let mut p = Panel::default();
        let scroll = Kind::Scroll { progress: 0.0, scrolling: false, disabled: false };
        p.add(A::Scroll, [left + width - 19, top + 41, 12, rows * SLOT], scroll);
        p.add(A::List, [left + 7, top + 41, columns * SLOT, rows * SLOT], Kind::Own);
        self.offset = 0;

        let dim = Dim::new(left + MARGIN, top + 27, width - 16, 12);
        let mut search = EditBox::custom(&self.search, dim);
        search.text_color = super::colours().text;
        search.hint = tr("gui.recipebook.search_hint");
        self.complete = None;
        if gui.show_autocomplete {
            search.custom = false;
            // `SearchablesConstants.COMPONENT_SEARCH`.
            search.hint = tr("options.search");
            search.max = i32::MAX as usize;
            search.colouring = Some(Highlighter::default());
            self.complete = Some(AutoComplete::new(dim.x, dim.y_limit(), dim.width, 11));
        }
        let at = [dim.x, dim.y, dim.width, dim.height];
        p.add(A::Search, at, Kind::Edit(Box::new(search)));
        p.first = Some(A::Search);
        if self.complete.is_some() {
            p.add(A::Suggestions, [dim.x, dim.y_limit(), dim.width, 0], Kind::Own);
        }

        let row = |n: i32| [left + width - n * (3 + BUTTON), top + SMALL_MARGIN, BUTTON, BUTTON];
        p.close(A::Close, row(1)[0], row(1)[1]);
        let image = |s: &str| Kind::Image(s.to_owned());
        p.tip(A::Settings, row(2), image("mod_settings/button"), tr("chesttracker.gui.modSettings"));
        p.tip(A::Banks, row(3), image("change_memory_bank/button"), tr("chesttracker.gui.openMemoryManager"));
        p.tip(A::BankSettings, row(4), image("memory_bank_settings/button"), tr("chesttracker.gui.memoryBankSettings"));
        p.tip(A::Filter, row(5), Kind::Image(FILTER.get().sprite()), FILTER.get().tooltip());
        p.tip(A::Sort, row(6), Kind::Image(SORT.get().sprite()), SORT.get().tooltip());
        if gui.show_resize_widget {
            let now = [gui.grid_width, gui.grid_height];
            let kind = Kind::Resize {
                corner: [left, top],
                step: SLOT,
                now,
                min: [config::MIN_GRID_COLUMNS, config::MIN_GRID_ROWS],
                max: [config::MAX_GRID_WIDTH, config::MAX_GRID_HEIGHT],
                target: None,
                moved: [0.0; 2],
            };
            p.tip(A::Resize, [left + width - 10, top + height - 10, 10, 10], kind, tr("chesttracker.gui.resize"));
        }
        for (i, (key, icon)) in self.icons(cx).into_iter().enumerate() {
            let highlighted = key == self.key;
            let at = [left - 24, top + i as i32 * 24, 20, 20];
            let kind = Kind::Item { stack: icon, background: true, highlighted };
            p.tip(A::Key(key.clone()), at, kind, lit(key));
        }
        self.panel = p;
        if !std::mem::replace(&mut self.opened, true) && gui.autofocus_search_bar {
            let search = self.panel.index(&A::Search);
            self.panel.set_focus(cx, search);
        }
        self.update_items(cx);
        None
    }

    /// The bank's keys in the order of its icons, which are made where missing.
    fn icons(&self, cx: &Cx) -> Vec<(String, ItemStack)> {
        storage::with_bank(|b| {
            let mut keys: Vec<String> = b.keys.keys().cloned().collect();
            for k in &keys {
                b.metadata.visual.get_or_create_icon(cx.host, k);
            }
            let order = b.metadata.visual.key_order();
            keys.sort_by_key(|k| order.iter().position(|o| o == k).unwrap_or(usize::MAX));
            let icon = |k: String| Some((b.metadata.visual.get_or_create_icon(cx.host, &k)?, k));
            keys.into_iter().filter_map(icon).map(|(icon, k)| (k, icon)).collect()
        })
        .unwrap_or_default()
    }

    pub fn update_items(&mut self, cx: &Cx) {
        let h = cx.host;
        let here = crate::providers::current_key(h).as_deref() == Some(self.key.as_str());
        let eyes = h.local_player().filter(|_| here).and_then(|p| p.entity().eye_position(h));
        let found = storage::with_bank(|b| {
            let search = b.metadata.search.clone();
            let range = f64::from(search.item_list_range.0);
            let filter = FILTER.get();
            let near = |pos: crate::util::Pos| {
                eyes.is_none_or(|e| (0..3).map(|i| (f64::from(pos[i]) + 0.5 - e[i]).powi(2)).sum::<f64>() < range * range)
            };
            let test = |pos, memory: &Memory| filter.test(memory) && near(pos);
            b.counts(h, &self.key, &test, search.stack_merge_mode, search.unpack_nested)
        });
        let Some(mut found) = found else { return };
        SORT.get().sort(cx, &mut found);
        self.items = found;
        self.filter(cx);
    }

    /// The responder of the search box.
    fn filter(&mut self, _cx: &Cx) {
        let ty = filter::item_stack();
        let search = self.search.to_lowercase();
        self.shown = self.items.iter().filter(|s| ty.matches(s, &search)).cloned().collect();
        self.offset = self.offset.clamp(0, ((self.rows() - self.grid[1]) * self.grid[0]).max(0));
        let gui = &ct().gui;
        let few = self.shown.len() as i32 <= gui.grid_width * gui.grid_height;
        if let Some(Widget { kind: Kind::Scroll { scrolling, disabled, .. }, .. }) = self.panel.get(&A::Scroll) {
            if *disabled != few {
                (*disabled, *scrolling) = (few, false);
            }
        }
        let (value, items) = (&self.search, &self.items);
        let Some(b) = self.panel.edit(&A::Search) else { return };
        if let (Some(c), Some(h)) = (&mut self.complete, &mut b.colouring) {
            h.accept(&ty, value);
            self.completion.accept(value);
            c.accept(&ty, &self.completion, items, value, b.cursor());
        }
    }
    fn searched(&mut self, cx: &Cx) {
        if let Some(b) = self.panel.edit(&A::Search) {
            self.search = b.value();
        }
        self.filter(cx);
    }
    fn insert_suggestion(&mut self, cx: &Cx, suggestion: searchables::CompletionSuggestion) {
        // `deleteChars(range)`: `setValue`, then the cursor to the range's start.
        let range = suggestion.replacement.clone();
        if !self.search.is_empty() && !range.is_empty() {
            if let Some(b) = self.panel.edit(&A::Search) {
                b.set_value(&range.delete(&self.search));
            }
            self.searched(cx);
            if let Some(b) = self.panel.edit(&A::Search) {
                b.move_cursor(cx, range.start);
            }
        }
        if let Some(b) = self.panel.edit(&A::Search) {
            b.insert_text(cx, &suggestion.to_insert());
        }
        self.searched(cx);
    }

    fn rows(&self) -> i32 {
        (self.shown.len() as i32 + self.grid[0] - 1).div_euclid(self.grid[0])
    }
    fn page(&self) -> &[ItemStack] {
        let n = self.shown.len();
        let from = (self.offset.max(0) as usize).min(n.saturating_sub(1));
        let to = ((self.offset + self.grid[0] * self.grid[1]).max(0) as usize).min(n);
        self.shown.get(from..to).unwrap_or(&[])
    }

    fn search_focused(&mut self) -> bool {
        self.panel.edit(&A::Search).is_some_and(|b| b.is_focused())
    }
    /// The open key, unless the search box takes it.
    pub fn closes(&mut self, e: &KeyEvent, open: Option<(String, u32)>) -> bool {
        !self.search_focused() && open.is_some_and(|(key, _)| key == e.key)
    }

    pub fn event(&mut self, cx: &Cx, id: A, ev: Ev) -> Option<Go> {
        match (id, ev) {
            (A::Close, _) => return Some(Go::Close),
            (A::Settings, _) => return Some(Go::Config),
            (A::Banks, _) => return Some(Go::Open(super::Screen::Manager(Default::default()))),
            (A::BankSettings, _) => {
                let id = storage::loaded_id()?;
                return Some(Go::Open(super::Screen::Edit(super::Edit::new(cx.host, &id))));
            }
            (A::Filter, _) => {
                FILTER.set(FILTER.get().next());
                self.change(A::Filter, FILTER.get().sprite(), FILTER.get().tooltip());
                self.update_items(cx);
            }
            (A::Sort, _) => {
                SORT.set(SORT.get().next());
                self.change(A::Sort, SORT.get().sprite(), SORT.get().tooltip());
                self.update_items(cx);
            }
            (A::Resize, Ev::Resized([w, h])) => {
                config::edit_ct(|c| (c.gui.grid_width, c.gui.grid_height) = (w, h));
                config::save_ct();
                return Some(Go::Rebuild);
            }
            (A::Scroll, Ev::Scrolled(progress)) => {
                let over = self.rows() - self.grid[1];
                if over > 0 {
                    self.offset = (progress * (over as f32 + 0.5)) as i32 * self.grid[0];
                }
            }
            (A::Search, Ev::Text(_)) => self.searched(cx),
            (A::Key(key), _) => {
                for w in &mut self.panel.widgets {
                    if let (A::Key(k), Kind::Item { highlighted, .. }) = (&w.id, &mut w.kind) {
                        *highlighted = *k == key;
                    }
                }
                self.key = key;
                self.update_items(cx);
            }
            (A::List, Ev::Click([x, y])) => {
                let [left, top] = [self.corner[0] + 7, self.corner[1] + 41];
                let column = ((x - f64::from(left)) / f64::from(SLOT)) as i32;
                let row = ((y - f64::from(top)) / f64::from(SLOT)) as i32;
                let stack = self.page().get((row * self.grid[0] + column).max(0) as usize)?.clone();
                let context = if cx.has_shift_down() { Context::Favourite } else { Context::InventoryPrecise };
                let mut request = SearchRequest::default();
                request.accept(cx.host, from_stack(cx.host, &stack, context));
                crate::wii::client::do_search(cx.host, request);
            }
            _ => {}
        }
        None
    }
    fn change(&mut self, id: A, to: String, tooltip: Text) {
        if let Some(w) = self.panel.get(&id) {
            (w.kind, w.tooltip) = (Kind::Image(to), Some(tooltip));
        }
    }

    pub fn clicked(&mut self, cx: &Cx, e: &MouseEvent) -> Vec<(A, Ev)> {
        if let Some(r) = self.panel.get(&A::Resize) {
            if r.dim.contains(e.x, e.y) && e.button == 0 {
                r.clicked(cx, e);
                return Vec::new();
            }
        }
        if self.search_focused() && e.button == 0 {
            if let Some(chosen) = self.complete.as_mut().and_then(|c| c.mouse_clicked(e.x, e.y)) {
                if let Some(suggestion) = chosen {
                    self.insert_suggestion(cx, suggestion);
                }
                return Vec::new();
            }
        }
        self.panel.clicked(cx, e).1
    }
    /// The resize handle, where there is one, takes every release and drag the scroll bar leaves.
    pub fn released(&mut self, cx: &Cx, at: [f64; 2]) -> Option<(A, Ev)> {
        if let Some(w) = self.panel.get(&A::Scroll) {
            // Over the bar the button is the bar's, whatever was held before.
            let over = w.dim.contains(at[0], at[1]);
            if let Kind::Scroll { scrolling, .. } = &mut w.kind {
                if std::mem::take(scrolling) || over {
                    return None;
                }
            }
        }
        match self.panel.get(&A::Resize) {
            Some(r) => r.released(cx).map(|ev| (A::Resize, ev)),
            None => self.panel.released(cx),
        }
    }
    pub fn dragged(&mut self, cx: &Cx, e: &MouseEvent, by: [f64; 2]) -> Option<(A, Ev)> {
        if let Some(w) = self.panel.get(&A::Scroll) {
            if matches!(w.kind, Kind::Scroll { scrolling: true, disabled: false, .. }) {
                return w.dragged(cx, e, by).map(|ev| (A::Scroll, ev));
            }
        }
        match self.panel.get(&A::Resize) {
            Some(r) => r.dragged(cx, e, by).map(|ev| (A::Resize, ev)),
            None => self.panel.dragged(cx, e, by),
        }
    }
    pub fn scrolled(&mut self, x: f64, y: f64, by: f64) -> Option<(A, Ev)> {
        if self.search_focused() {
            let over = self.panel.get(&A::Search).is_some_and(|w| w.dim.contains(x, y));
            if self.complete.as_mut().is_some_and(|c| c.mouse_scrolled(x, y, by, over)) {
                return None;
            }
        }
        let rows = (self.rows() - ct().gui.grid_height).max(1);
        let mut over = |id: A| self.panel.get(&id).is_some_and(|w| w.dim.contains(x, y));
        if over(A::List) || over(A::Scroll) {
            return self.panel.get(&A::Scroll)?.scrolled(by / f64::from(rows)).map(|ev| (A::Scroll, ev));
        }
        self.panel.scrolled(x, y, by)
    }
    pub fn key(&mut self, cx: &Cx, e: &KeyEvent) -> Vec<(A, Ev)> {
        if self.search_focused() {
            if let Some(c) = &mut self.complete {
                match e.name() {
                    "up" => c.scroll(-1),
                    "down" => c.scroll(1),
                    "page.down" => c.page(true),
                    "page.up" => c.page(false),
                    "enter" | "keypad.enter" => {
                        if let Some(suggestion) = c.chosen() {
                            self.insert_suggestion(cx, suggestion);
                        }
                    }
                    _ => return self.panel.key(cx, e).1,
                }
                return Vec::new();
            }
        }
        self.panel.key(cx, e).1
    }

    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        let ([left, top], [width, height]) = (self.corner, self.menu);
        g.blit_sprite("chesttracker:nine_patch/background", left, top, width, height);
        let focused = self.search_focused();
        if self.complete.is_some() {
            if let Some(d) = self.panel.get(&A::Search).map(|w| w.dim) {
                g.blit_sprite("chesttracker:nine_patch/search_bar", d.x - 2, d.y - 2, d.width + 4, d.height);
            }
        }
        let mouse = [f64::from(g.mouse_x), f64::from(g.mouse_y)];
        let covered = focused && self.complete.as_ref().is_some_and(|c| c.is_mouse_over(mouse[0], mouse[1]));
        TOOLTIP.set(None);
        let mut panel = std::mem::take(&mut self.panel);
        let events = panel.render_with(g, &mut |g, id, dim| match id {
            A::List => self.list(g, dim, covered),
            A::Suggestions if focused => {
                let (x, y) = (g.mouse_x, g.mouse_y);
                for row in self.complete.iter_mut().flat_map(|c| c.rows(x, y)) {
                    g.fill(row.x, row.y, row.x + row.width, row.y + row.height, row.fill);
                    g.text(&lit(row.text), row.x + 2, row.y + 1, row.color);
                }
            }
            _ => {}
        });
        self.panel = panel;
        g.text_shadow(&tr("chesttracker.title"), left + 8, top + 8, super::colours().label | 0xFF00_0000, false);
        events
    }

    /// `ItemListWidget.extractWidgetRenderState`.
    fn list(&self, g: &mut Gfx, d: Dim, covered: bool) {
        g.blit_sprite("chesttracker:widgets/slot_background", d.x, d.y, d.width, d.height);
        let columns = self.grid[0];
        let items = self.page();
        let slot = |i: usize| (d.x + SLOT * (i as i32 % columns), d.y + SLOT * (i as i32 / columns));
        for (i, stack) in items.iter().enumerate() {
            let (x, y) = slot(i);
            g.item(stack, x + 1, y + 1, 16);
        }
        let scale = g.cx.host.gui_scale().unwrap_or(1).max(1) as i32;
        let factor = (scale + ct().gui.item_list_text_scale).max(1) as f32 / scale as f32;
        for (i, stack) in items.iter().enumerate() {
            let (x, y) = slot(i);
            g.item_decorations(stack, x + 1, y + 1);
            let count = lit(crate::util::magnitude(stack.count() as u64, 0, ""));
            let w = g.cx.width(&count);
            // `itemDecorations(x, y, text)` ends its text at x + 17 and starts it at y + 9.
            g.posed((x + SLOT - 1) as f32, (y + SLOT - 1) as f32, factor, |g| g.text(&count, 1 - w, -7, 0xFFFF_FFFF));
        }
        if !g.mouse_over(d) {
            return;
        }
        let (column, row) = ((g.mouse_x - d.x) / SLOT, (g.mouse_y - d.y) / SLOT);
        let Some(stack) = items.get((row * columns + column) as usize) else { return };
        let (x, y) = (d.x + column * SLOT, d.y + row * SLOT);
        g.fill(x + 1, y + 1, x + SLOT - 1, y + SLOT - 1, 0x80FF_FFFF);
        if !covered {
            let count = (stack.count() > 999).then(|| super::gfx::colored(lit(commas(stack.count() as u64)), "green"));
            let at = [g.mouse_x as f32, (g.mouse_y + 12) as f32];
            TOOLTIP.set(Some(Pending { stack: stack.clone(), at, count }));
        }
    }
}

/// `Strings.commaSeparated`.
fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn commas() {
        assert_eq!(super::commas(999), "999");
        assert_eq!(super::commas(1000), "1,000");
        assert_eq!(super::commas(1_234_567), "1,234,567");
    }
}
