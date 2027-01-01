//! `gui/AbstractConfigScreen`, `gui/ClothConfigScreen` (with its `ListWidget`),
//! `gui/widget/DynamicSmoothScrollingEntryListWidget`, `gui/widget/SearchFieldEntry` and the
//! vanilla `ConfirmScreen` it quits through.
//!
//! The screen's inputs come from hooks that may only read the game, so Save only marks the screen;
//! [`ClothScreen::apply`], called from a hook that may write, runs the save consumers and the
//! saving runnable and closes it.

use std::cell::Cell;

use mod_api::{ClientHost, CursorShape, DrawContext, Text};

use crate::builder::{ConfigCategory, SavingRunnable};
use crate::entries::{ConfigEntry, ENTRY_HEIGHT, Screen as EntryScreen, render_entry};
use crate::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent, cloth_texture, colored};
use crate::widgets::{Button, EditBox};

/// The empty rows above and below the search field (`EmptyEntry(5)`).
const GAP: i32 = 5;
const SCROLL_DURATION: f64 = 600.0;
pub(crate) const SCROLL_STEP: f64 = 16.0;

/// `ValueAnimator.ofDouble`, the list's and the tabs' scroll.
#[derive(Default)]
pub(crate) struct Scroll {
    pub(crate) amount: f64,
    target: f64,
    start: u64,
    running: bool,
}

impl Scroll {
    pub(crate) fn scroll_to(&mut self, value: f64, now: u64) {
        if self.target != value {
            (self.target, self.start, self.running) = (value, now, true);
        }
    }
    pub(crate) fn offset(&mut self, by: f64, now: u64) {
        self.scroll_to(self.target + by, now);
    }
    pub(crate) fn set(&mut self, value: f64) {
        (self.amount, self.target, self.running) = (value, value, false);
    }
    /// The bounce back (a clamp, as the multiplier is negative) and a step of the animation.
    pub(crate) fn update(&mut self, max: f64, ticks: f64, now: u64) {
        self.target = self.target.clamp(0.0, max);
        if !self.running {
            self.amount = self.target;
            return;
        }
        let p = (now.saturating_sub(self.start) as f64 / SCROLL_DURATION * ticks * 3.0).min(1.0);
        let next = self.amount + 2.0 * (self.target - self.amount) * p;
        self.amount = if self.amount < self.target { next.min(self.target) } else { next.max(self.target) };
        self.running = self.amount != self.target;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    None,
    Search,
    Entry(usize),
}

pub struct ClothScreen {
    title: Text,
    categories: Vec<ConfigCategory>,
    saving: Option<SavingRunnable>,
    transparent: bool,
    confirm_save: bool,
    editable: bool,
    always_show_tabs: bool,

    selected: usize,
    width: i32,
    height: i32,
    search: EditBox,
    focus: Focus,
    scroll: Scroll,
    tab_scroll: Scroll,
    scrolling_bar: bool,
    drag_from: f64,
    cancel: Button,
    save: Button,
    confirming: bool,
    yes: Button,
    no: Button,
    hover: Option<[f64; 2]>,
    hover_from: [f64; 2],
    hover_start: u64,
    last_touch: u64,
    pending_save: bool,
    closed: bool,
}

/// What this frame's widgets have to show on top of everything.
type Tooltip = Option<Vec<Text>>;

impl ClothScreen {
    pub(crate) fn new(
        title: Text,
        categories: Vec<ConfigCategory>,
        saving: Option<SavingRunnable>,
        transparent: bool,
        confirm_save: bool,
        editable: bool,
        always_show_tabs: bool,
    ) -> Self {
        ClothScreen {
            title,
            categories,
            saving,
            transparent,
            confirm_save,
            editable,
            always_show_tabs,
            selected: 0,
            width: 0,
            height: 0,
            search: EditBox::new("", 100, 18),
            focus: Focus::None,
            scroll: Scroll::default(),
            tab_scroll: Scroll::default(),
            scrolling_bar: false,
            drag_from: 0.0,
            cancel: Button::new(100),
            save: Button::new(100),
            confirming: false,
            yes: Button::new(150),
            no: Button::new(150),
            hover: None,
            hover_from: [0.0, 0.0],
            hover_start: 0,
            last_touch: 0,
            pending_save: false,
            closed: false,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    // ------------------------------------------------------------------------------------ state

    fn shows_tabs(&self) -> bool {
        self.categories.len() > 1 || self.always_show_tabs
    }
    fn list_top(&self) -> i32 {
        if self.shows_tabs() { 70 } else { 30 }
    }
    fn list_bottom(&self) -> i32 {
        self.height - 32
    }
    fn item_width(&self) -> i32 {
        self.width - 80
    }
    fn row_left(&self) -> i32 {
        self.width / 2 - self.item_width() / 2 + 2
    }
    fn scrollbar_x(&self) -> i32 {
        self.width - 36
    }

    fn all_entries(&self) -> impl Iterator<Item = &dyn ConfigEntry> {
        self.categories.iter().flat_map(|c| c.entries.iter().map(Box::as_ref))
    }
    pub fn is_edited(&self) -> bool {
        self.all_entries().any(|e| e.is_edited())
    }
    fn errors(&self) -> Vec<Text> {
        self.all_entries().filter_map(|e| e.error()).collect()
    }

    fn entries(&self) -> &[Box<dyn ConfigEntry>] {
        self.categories.get(self.selected).map_or(&[], |c| &c.entries)
    }

    /// The shown entries: displayed, and matching the search.
    fn visible(&self, cx: &Cx) -> Vec<usize> {
        let words = self.words();
        let screen = EntryScreen { editable: self.editable, words: &words };
        let entries = self.entries();
        (0..entries.len()).filter(|&i| screen.shows(cx, entries[i].as_ref())).collect()
    }

    /// The content's height: the search rows and the shown entries.
    fn content_height(&self, visible: &[usize]) -> i32 {
        let mut height = 2 * GAP + ENTRY_HEIGHT;
        let mut most = 0;
        for &i in visible {
            height += self.entries()[i].item_height();
            if self.entries()[i].more_height() >= 0 {
                most = most.max(height + self.entries()[i].more_height());
            }
        }
        most.max(height)
    }
    fn max_scroll(&self, content: i32) -> f64 {
        f64::from((content - (self.list_bottom() - self.list_top() - 4)).max(0))
    }

    /// `selectedCategoryIndex = index; init()`: a new list, so scroll, search and focus start over.
    fn rebuild(&mut self, cx: &Cx) {
        self.unfocus_all(cx);
        self.search.set_value("");
        self.scroll.set(0.0);
        self.scrolling_bar = false;
        self.hover = None;
    }

    fn unfocus_all(&mut self, cx: &Cx) {
        self.focus = Focus::None;
        self.search.set_focused(cx, false);
        for c in &mut self.categories {
            for e in &mut c.entries {
                e.unfocus(cx);
            }
        }
    }

    fn set_focus(&mut self, cx: &Cx, focus: Focus) {
        if focus != Focus::Search {
            self.search.set_focused(cx, false);
        }
        let keep = match focus {
            Focus::Entry(i) => Some(i),
            _ => None,
        };
        let selected = self.selected;
        if let Some(c) = self.categories.get_mut(selected) {
            for (i, e) in c.entries.iter_mut().enumerate() {
                if Some(i) != keep {
                    e.unfocus(cx);
                }
            }
        }
        self.focus = focus;
    }

    fn capturing(&self) -> Option<usize> {
        self.entries().iter().position(|e| e.capturing())
    }

    fn entry_mut(&mut self, i: usize) -> Option<&mut Box<dyn ConfigEntry>> {
        self.categories.get_mut(self.selected)?.entries.get_mut(i)
    }

    fn words(&self) -> Vec<String> {
        self.search.value().to_lowercase().split(' ').filter(|w| !w.is_empty()).map(str::to_owned).collect()
    }

    /// Every entry of every category: requirements, values others depend on, shown children.
    fn tick(&mut self, cx: &Cx) {
        let words = self.words();
        let screen = EntryScreen { editable: self.editable, words: &words };
        for c in &mut self.categories {
            for e in &mut c.entries {
                e.tick(cx, &screen);
            }
        }
    }

    /// `quit()`
    fn quit(&mut self) {
        if self.confirm_save && self.is_edited() {
            self.confirming = true;
        } else {
            self.closed = true;
        }
    }

    /// `saveAll(true)`, `save()` and the close that follows it.
    pub fn apply(&mut self, host: &mut dyn ClientHost) {
        if !std::mem::take(&mut self.pending_save) {
            return;
        }
        self.save_entries(host);
        if let Some(f) = &mut self.saving {
            f(host);
        }
        self.closed = true;
    }

    /// Runs every entry's save consumer, not the saving runnable: how an entry's button reads the
    /// other entries' current values (Java calls their `getValue`).
    pub fn save_entries(&mut self, host: &mut dyn ClientHost) {
        for c in &mut self.categories {
            for e in &mut c.entries {
                e.save(host);
            }
        }
    }

    // ----------------------------------------------------------------------------------- layout

    /// The tab buttons at the current scroll.
    fn tabs(&self, cx: &Cx) -> Vec<Dim> {
        let mut x = 24 - self.tab_scroll.amount as i32;
        self.categories
            .iter()
            .map(|c| {
                let w = cx.width(&c.name) + 8;
                let dim = Dim::new(x, 43, w, 20);
                x += w + 2;
                dim
            })
            .collect()
    }
    fn tabs_max_scroll(&self, cx: &Cx) -> f64 {
        let content: i32 = self.categories.iter().map(|c| cx.width(&c.name) + 10).sum::<i32>() + 6;
        f64::from((content - (self.width - 40)).max(0))
    }
    fn arrows(&self) -> (Dim, Dim) {
        (Dim::new(4, 44, 12, 18), Dim::new(self.width - 16, 44, 12, 18))
    }

    fn place_buttons(&mut self) {
        let bw = ((self.width - 50 - 12) / 3).min(200);
        self.cancel.dim = Dim::new(self.width / 2 - bw - 3, self.height - 26, bw, 20);
        self.save.dim = Dim::new(self.width / 2 + 3, self.height - 26, bw, 20);
    }

    // --------------------------------------------------------------------------------- drawing

    pub fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        ticks: f32,
        in_world: bool,
    ) {
        let [w, h] = draw.size();
        let (width, height) = (w as i32, h as i32);
        let cx = Cx { host, width, height };
        if self.width != width || self.height != height {
            (self.width, self.height) = (width, height);
            self.rebuild(&cx);
        }
        self.tick(&cx);
        let unused = Cell::new(None);
        let (hover, lines) = (Cell::new(None), Cell::new(None));
        let list = (self.list_top(), self.list_bottom());
        let tooltip = {
            let mut g = Gfx {
                cx: &cx,
                draw,
                mouse_x: mouse[0] as i32,
                mouse_y: mouse[1] as i32,
                a: ticks,
                tooltip: &unused,
                hover: &hover,
                lines: &lines,
                list,
            };
            if self.confirming {
                self.render_confirm(&mut g, in_world);
                None
            } else {
                self.render_main(&mut g, in_world)
            }
        };
        if let Some(lines) = tooltip {
            // `wrapLinesToScreen`
            let wrapped: Vec<Text> = lines
                .iter()
                .flat_map(|l| host.text_split(l, (width - 12).max(32)).unwrap_or_else(|_| vec![l.clone()]))
                .collect();
            if !wrapped.is_empty() {
                let _ = draw.gui_tooltip(&wrapped, mouse);
            }
        }
    }

    fn render_background(&self, g: &mut Gfx, in_world: bool) {
        let whole = [0.0, 0.0, self.width as f32, self.height as f32];
        if self.transparent {
            g.draw.blur_behind();
        }
        g.draw.draw_menu_background(whole, in_world);
    }

    fn render_main(&mut self, g: &mut Gfx, in_world: bool) -> Tooltip {
        let cx = g.cx;
        let now = cx.host.millis();
        let mut tooltip = None;
        self.render_background(g, in_world);
        self.place_buttons();
        self.render_list(g, now, &mut tooltip);

        let title = self.title.clone();
        if self.shows_tabs() {
            g.centered_text(&title, self.width / 2, 18, 0xFFFF_FFFF);
            self.render_tabs(g, now, &mut tooltip);
        } else {
            g.centered_text(&title, self.width / 2, 12, 0xFFFF_FFFF);
        }
        self.render_errors(g, &mut tooltip);

        let edited = self.is_edited();
        let has_errors = !self.errors().is_empty();
        let tr = |key: &str| Text::translate(key, vec![]);
        let cancel = tr(if edited { "text.cloth-config.cancel_discard" } else { "gui.cancel" });
        self.cancel.render(g, &cancel);
        self.save.active = edited && !has_errors;
        let save = tr(if has_errors {
            "text.cloth-config.error_cannot_save"
        } else {
            "text.cloth-config.save_and_done"
        });
        self.save.render(g, &save);
        tooltip
    }

    fn render_list(&mut self, g: &mut Gfx, now: u64, tooltip: &mut Tooltip) {
        let cx = g.cx;
        let (top, bottom, width) = (self.list_top(), self.list_bottom(), self.width);
        let height = bottom - top;
        let visible = self.visible(cx);
        let content = self.content_height(&visible);
        let max = self.max_scroll(content);
        self.scroll.update(max, f64::from(g.a), now);
        let scroll = self.scroll.amount;

        g.blit("gui/menu_background", 0, top, [0.0, 0.0], width, height, [32, 32], 0xFF20_2020);
        if g.enable_scissor(0, top, width, bottom) {
            // The hover highlight, under the rows.
            if let Some(target) = self.hover {
                let past = now.saturating_sub(self.last_touch);
                let alpha = if past <= 200 {
                    255.0
                } else {
                    (255.0 - (past - 200).min(500) as f64 / 500.0 * 255.0).ceil()
                };
                let alpha = (alpha as u32 * 36 / 255) << 24;
                let p = (now.saturating_sub(self.hover_start) as f64 / 100.0).min(1.0);
                let y = self.hover_from[0] + (target[0] - self.hover_from[0]) * p - scroll;
                let h = self.hover_from[1] + (target[1] - self.hover_from[1]) * p;
                g.fill(0, y as i32, width, (y + h) as i32, 0x00FF_FFFF | alpha);
            }
            let (x, w) = (self.row_left(), self.item_width());
            let mut y = top + 4 - scroll as i32 + GAP;
            let search_row = Dim::new(x, y, w, ENTRY_HEIGHT - 4);
            let box_width = (w - 10).clamp(0, 500);
            self.search.dim = Dim::new(x + w / 2 - box_width / 2, y + search_row.height / 2 - 9, box_width, 18);
            let suggestion = Text::translate("text.cloth-config.search", vec![]);
            let empty = self.search.value().is_empty();
            self.search.render(g, empty.then_some(&suggestion));
            y += ENTRY_HEIGHT + GAP;

            let selected = self.selected;
            for i in visible {
                let Some(entry) = self.categories.get_mut(selected).and_then(|c| c.entries.get_mut(i)) else {
                    continue;
                };
                let row = Dim::new(x, y, w, entry.item_height() - 4);
                render_entry(entry.as_mut(), g, row);
                y += entry.item_height();
            }
            g.disable_scissor();
            let hovered = g.hover.get().map(|(y, h)| [f64::from(y) + scroll, f64::from(h)]);
            if let Some(lines) = g.lines.take() {
                *tooltip = Some(lines);
            }
            if let Some(target) = hovered {
                self.last_touch = now;
                if self.hover != Some(target) {
                    self.hover_from = self.hover.unwrap_or(target);
                    self.hover = Some(target);
                    self.hover_start = now;
                }
            }
        }
        g.blit("gui/header_separator", 0, top - 2, [0.0, 0.0], width, 2, [32, 2], 0xFFFF_FFFF);
        g.blit("gui/footer_separator", 0, bottom, [0.0, 0.0], width, 2, [32, 2], 0xFFFF_FFFF);
        if g.enable_scissor(0, top, width, bottom) {
            let shown = self.visible(cx);
            let selected = self.selected;
            if let Some(c) = self.categories.get_mut(selected) {
                for i in shown {
                    c.entries[i].late_render(g);
                }
            }
            g.disable_scissor();
        }
        if max > 0.0 {
            let thumb = (height * height / content.max(1)).clamp(32, (height - 8).max(32));
            let y = (scroll as i32 * (height - thumb) / max as i32).max(0) + top;
            let x = self.scrollbar_x();
            g.blit_sprite("widget/scroller_background", x, top, 6, height);
            g.blit_sprite("widget/scroller", x, y, 6, thumb);
            if g.mouse_over(Dim::new(x, top, 6, height)) {
                g.request_cursor(CursorShape::PointingHand);
            }
        }
    }

    fn render_tabs(&mut self, g: &mut Gfx, now: u64, tooltip: &mut Tooltip) {
        let cx = g.cx;
        let max = self.tabs_max_scroll(cx);
        self.tab_scroll.update(max, f64::from(g.a) * 3.0, now);
        let width = self.width;
        if g.enable_scissor(20, 41, width - 20, 65) {
            if self.transparent {
                g.fill(20, 41, width - 20, 65, 0x6800_0000);
            } else {
                g.blit("gui/menu_list_background", 20, 41, [0.0, 0.0], width - 40, 24, [32, 32], 0xFF20_2020);
            }
            let inner = g.mouse_x >= 20 && g.mouse_x < width - 20;
            for (i, dim) in self.tabs(cx).into_iter().enumerate() {
                let mut button = Button::new(dim.width);
                button.dim = dim;
                button.active = i != self.selected;
                button.render(g, &self.categories[i].name);
                if inner && g.mouse_over(dim) && !self.categories[i].description.is_empty() {
                    *tooltip = Some(self.categories[i].description.clone());
                }
            }
            g.disable_scissor();
        }
        let (left, right) = self.arrows();
        let amount = self.tab_scroll.amount;
        for (dim, u, active) in [(left, 12, amount > 0.0), (right, 0, amount < max)] {
            let state = if !active {
                0
            } else if g.mouse_over(dim) {
                2
            } else {
                1
            };
            g.region(&cloth_texture("gui/cloth_config"), dim, [u, 18 * state], [256, 256]);
            if g.mouse_over(dim) {
                g.control_cursor(active, CursorShape::PointingHand);
            }
        }
    }

    fn render_errors(&self, g: &mut Gfx, tooltip: &mut Tooltip) {
        let cx = g.cx;
        let errors = self.errors();
        let text = if !self.editable {
            cx.string(&Text::translate("text.cloth-config.not_editable", vec![]))
        } else if errors.len() == 1 {
            cx.string(&errors[0])
        } else if errors.len() > 1 {
            cx.string(&Text::translate("text.cloth-config.multi_error", vec![]))
        } else {
            return;
        };
        let text = colored(Text::literal(text), "red");
        let w = cx.width(&text);
        if self.transparent {
            g.fill(8, 9, 20 + w, 14 + LINE_HEIGHT, 0x6800_0000);
        }
        g.region(&cloth_texture("gui/cloth_config"), Dim::new(10, 10, 3, 11), [0, 54], [256, 256]);
        g.text(&text, 18, 12, 0xFFFF_FFFF);
        let (mx, my) = (g.mouse_x, g.mouse_y);
        if self.editable && errors.len() > 1 && mx >= 10 && my >= 10 && mx <= 18 + w && my <= 14 + LINE_HEIGHT {
            *tooltip = Some(errors);
        }
    }

    /// The vanilla `ConfirmScreen`: title, message and two buttons stacked in the middle.
    fn render_confirm(&mut self, g: &mut Gfx, in_world: bool) {
        let cx = g.cx;
        g.draw.blur_behind();
        g.draw.draw_menu_background([0.0, 0.0, self.width as f32, self.height as f32], in_world);
        let tr = |key: &str| Text::translate(key, vec![]);
        let title = tr("text.cloth-config.quit_config");
        let message = cx.split(&tr("text.cloth-config.quit_config_sure"), self.width - 50);
        let lines = message.len().min(15) as i32;
        let total = LINE_HEIGHT + 8 + lines * LINE_HEIGHT + 8 + 16 + 20;
        let mut y = (self.height - total) / 2;
        g.centered_text(&title, self.width / 2, y, 0xFFFF_FFFF);
        y += LINE_HEIGHT + 8;
        for line in message.iter().take(15) {
            g.centered_text(line, self.width / 2, y, 0xFFFF_FFFF);
            y += LINE_HEIGHT;
        }
        y += 8 + 16;
        self.yes.dim = Dim::new(self.width / 2 - 152, y, 150, 20);
        self.no.dim = Dim::new(self.width / 2 + 2, y, 150, 20);
        self.yes.render(g, &tr("text.cloth-config.quit_discard"));
        self.no.render(g, &tr("gui.cancel"));
    }

    // ----------------------------------------------------------------------------------- input

    fn cx<'a>(&self, host: &'a dyn ClientHost) -> Cx<'a> {
        Cx { host, width: self.width, height: self.height }
    }
    fn ready(&self) -> bool {
        self.width > 0 && !self.closed && !self.pending_save
    }

    /// Scrolls so the scrollbar's thumb follows a drag of `dy` pixels.
    fn drag_bar(&mut self, cx: &Cx, y: f64) {
        let visible = self.visible(cx);
        let content = self.content_height(&visible);
        let max = self.max_scroll(content);
        let (top, bottom) = (f64::from(self.list_top()), f64::from(self.list_bottom()));
        let height = bottom - top;
        let value = if y < top {
            0.0
        } else if y > bottom {
            max
        } else {
            let thumb = (height * height / f64::from(content.max(1))).floor().clamp(32.0, (height - 8.0).max(32.0));
            let ratio = (max / (height - thumb).max(1.0)).max(1.0);
            (self.scroll.amount + (y - self.drag_from) * ratio).clamp(0.0, max)
        };
        self.drag_from = y;
        self.scroll.set(value);
    }

    pub fn mouse_clicked(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        if !self.ready() {
            return;
        }
        let cx = self.cx(host);
        if self.confirming {
            if self.yes.clicked(&cx, e) {
                (self.confirming, self.closed) = (false, true);
            } else if self.no.clicked(&cx, e) {
                self.confirming = false;
                self.rebuild(&cx);
            }
            return;
        }
        if let Some(i) = self.capturing() {
            if let Some(entry) = self.entry_mut(i) {
                entry.mouse_clicked(&cx, e);
            }
            return;
        }
        if self.cancel.clicked(&cx, e) {
            self.quit();
            return;
        }
        if self.save.clicked(&cx, e) {
            self.pending_save = true;
            return;
        }
        if self.shows_tabs() {
            let (left, right) = self.arrows();
            let max = self.tabs_max_scroll(&cx);
            if e.button == 0 && left.contains(e.x, e.y) && self.tab_scroll.amount > 0.0 {
                cx.play_down_sound();
                self.tab_scroll.scroll_to(0.0, host.millis());
                return;
            }
            if e.button == 0 && right.contains(e.x, e.y) && self.tab_scroll.amount < max {
                cx.play_down_sound();
                self.tab_scroll.scroll_to(max, host.millis());
                return;
            }
            if e.button == 0 && e.x >= 20.0 && e.x < f64::from(self.width - 20) {
                let hit = self.tabs(&cx).iter().position(|d| d.contains(e.x, e.y));
                if let Some(i) = hit {
                    if i != self.selected {
                        cx.play_down_sound();
                        self.unfocus_all(&cx);
                        self.selected = i;
                        self.rebuild(&cx);
                    }
                    return;
                }
            }
        }
        let (top, bottom) = (f64::from(self.list_top()), f64::from(self.list_bottom()));
        if e.y < top || e.y >= bottom {
            return;
        }
        let visible = self.visible(&cx);
        let bar = f64::from(self.scrollbar_x());
        if e.button == 0 && e.x >= bar && e.x < bar + 6.0 && self.max_scroll(self.content_height(&visible)) > 0.0 {
            (self.scrolling_bar, self.drag_from) = (true, e.y);
            return;
        }
        if self.search.mouse_clicked(&cx, e) {
            self.set_focus(&cx, Focus::Search);
            return;
        }
        for i in visible {
            if self.entry_mut(i).is_some_and(|entry| entry.base().is_enabled() && entry.mouse_clicked(&cx, e)) {
                self.set_focus(&cx, Focus::Entry(i));
                return;
            }
        }
    }

    pub fn mouse_released(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        if !self.ready() {
            return;
        }
        self.scrolling_bar = false;
        let cx = self.cx(host);
        let selected = self.selected;
        if let Some(c) = self.categories.get_mut(selected) {
            for entry in c.entries.iter_mut().filter(|e| e.base().is_enabled()) {
                entry.mouse_released(&cx, e);
            }
        }
    }

    pub fn mouse_dragged(&mut self, host: &dyn ClientHost, e: &MouseEvent) {
        if !self.ready() || self.confirming || e.button != 0 {
            return;
        }
        let cx = self.cx(host);
        if self.scrolling_bar {
            self.drag_bar(&cx, e.y);
            return;
        }
        match self.focus {
            Focus::Search => self.search.mouse_dragged(&cx, e),
            Focus::Entry(i) => {
                if let Some(entry) = self.entry_mut(i) {
                    entry.mouse_dragged(&cx, e);
                }
            }
            Focus::None => {}
        }
    }

    pub fn mouse_scrolled(&mut self, host: &dyn ClientHost, x: f64, y: f64, dy: f64) {
        if !self.ready() || self.confirming || dy == 0.0 {
            return;
        }
        let now = host.millis();
        if self.shows_tabs() && (41.0..65.0).contains(&y) && x >= 18.0 && x < f64::from(self.width - 18) {
            self.tab_scroll.offset(-dy * SCROLL_STEP, now);
        } else if y >= f64::from(self.list_top()) && y < f64::from(self.list_bottom()) {
            let cx = self.cx(host);
            let shown = self.visible(&cx);
            if shown.into_iter().any(|i| self.entry_mut(i).is_some_and(|e| e.mouse_scrolled(&cx, x, y, dy))) {
                return;
            }
            self.scroll.offset(-dy * SCROLL_STEP, now);
        }
    }

    pub fn key_pressed(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) {
        if !self.ready() {
            return;
        }
        let cx = self.cx(host);
        let e = KeyEvent { key, modifiers };
        if self.confirming {
            // `ConfirmScreen`: Escape answers no.
            if e.name() == "escape" {
                self.confirming = false;
                self.rebuild(&cx);
            }
            return;
        }
        if let Some(i) = self.capturing() {
            if let Some(entry) = self.entry_mut(i) {
                entry.key_pressed(&cx, &e);
            }
            return;
        }
        if e.name() == "escape" {
            self.quit();
            return;
        }
        match self.focus {
            Focus::Search => {
                if self.search.key_pressed(&cx, &e) {
                    self.scroll.set(0.0);
                }
            }
            Focus::Entry(i) => {
                if let Some(entry) = self.entry_mut(i) {
                    entry.key_pressed(&cx, &e);
                }
            }
            Focus::None => {}
        }
    }

    pub fn key_released(&mut self, host: &dyn ClientHost, key: &str) {
        if !self.ready() {
            return;
        }
        let cx = self.cx(host);
        if let Some(i) = self.capturing()
            && let Some(entry) = self.entry_mut(i)
        {
            entry.key_released(&cx, key);
        }
    }

    pub fn char_typed(&mut self, host: &dyn ClientHost, c: char) {
        if !self.ready() || self.confirming || self.capturing().is_some() {
            return;
        }
        let cx = self.cx(host);
        match self.focus {
            Focus::Search => {
                if self.search.char_typed(&cx, c) {
                    self.scroll.set(0.0);
                }
            }
            Focus::Entry(i) => {
                if let Some(entry) = self.entry_mut(i) {
                    entry.char_typed(&cx, c);
                }
            }
            Focus::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::entries::matches_search;

    #[test]
    fn search_words_share_one_pass_over_the_tags() {
        let tags: Vec<String> = ["Indicator", "Color", "(Obstructed)"].map(String::from).into();
        let w = |words: &[&str]| words.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(matches_search(&w(&[]), &tags));
        assert!(matches_search(&w(&["indic", "obstr"]), &tags));
        assert!(!matches_search(&w(&["color", "indicator"]), &tags));
        assert!(!matches_search(&w(&["offset"]), &tags));
    }
}
