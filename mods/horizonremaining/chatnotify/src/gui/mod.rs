//! `gui/screen/OptionScreen.java` and `gui/widget/list/OptionList.java`, `DragReorderList.java`:
//! the screens, their scrolling list, the tabs, the footer and the widget over them.

pub mod area;
pub mod overlay;
pub mod pages;
pub mod widgets;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use mod_api::{ClientHost, DrawContext, Text};

use overlay::Overlay;
use widgets::{Act, Kind, Widget};

pub const HEADER: i32 = 32;
pub const FOOTER: i32 = 32;
pub const ROW: i32 = 25;
pub const ENTRY_WIDTH: i32 = 232;
pub const HANGING: i32 = 24;
pub const SPACE: i32 = 4;

/// A dragged row: which list it belongs to and its place in it.
#[derive(Clone, Copy, PartialEq)]
pub struct Item {
    pub list: u8,
    pub index: usize,
}

/// A list entry: 25 pixels, its widgets from 2 pixels below the top.
#[derive(Default)]
pub struct Row {
    pub widgets: Vec<Widget>,
    /// The list element it belongs to, its trailers included.
    pub item: Option<Item>,
    /// A trailer is drawn with its element while dragged.
    pub trailer: bool,
}

impl Row {
    pub fn new(widgets: Vec<Widget>) -> Self {
        Row { widgets, item: None, trailer: false }
    }
    pub fn space() -> Self {
        Row::default()
    }
}

/// What the list's rows are laid out against (`OptionList.updateElementBounds`).
#[derive(Clone, Copy)]
pub struct Bounds {
    pub width: i32,
    pub height: i32,
    pub entry_x: i32,
    pub entry_width: i32,
    pub dyn_x: i32,
    pub dyn_width: i32,
    pub wide_x: i32,
    pub wide_width: i32,
}

impl Bounds {
    pub fn new(width: i32, height: i32) -> Self {
        let grow = (width - 600).max(0) as f32 * 0.05;
        let wide = ENTRY_WIDTH.max((width as f32 / 100.0 * 50f32.max(70.0 - grow)) as i32);
        let medium = ENTRY_WIDTH.max((width as f32 / 100.0 * 30f32.max(50.0 - grow)) as i32);
        Bounds {
            width,
            height,
            entry_x: width / 2 - ENTRY_WIDTH / 2,
            entry_width: ENTRY_WIDTH,
            dyn_x: width / 2 - medium / 2,
            dyn_width: medium,
            wide_x: width / 2 - wide / 2,
            wide_width: wide,
        }
    }
    pub fn row_width(&self) -> i32 {
        ENTRY_WIDTH.max(self.wide_width) + 40 + HANGING * 2
    }
}

/// One screen of the stack.
pub struct Screen {
    pub page: pages::Page,
    pub scroll: f64,
    pub search: Rc<RefCell<String>>,
}

impl Screen {
    pub fn new(page: pages::Page) -> Self {
        Screen { page, scroll: 0.0, search: Rc::default() }
    }
}

#[derive(Default)]
struct Built {
    tabs: Vec<Widget>,
    rows: Vec<Row>,
    footer: Vec<Widget>,
    title: Option<Text>,
}

/// Where the focus is: tabs, a row's widget or the footer.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Tab(usize),
    Row(usize, usize),
    Footer(usize),
}

pub struct Ui {
    pub stack: Vec<Screen>,
    built: Built,
    pub dirty: bool,
    pub closed: bool,
    pub overlay: Option<Overlay>,
    size: [i32; 2],
    focus: Option<At>,
    pressed: Option<At>,
    /// The dragged element of a reorderable list.
    pub drag: Option<Item>,
    drag_wanted: Option<Item>,
    scrolling_bar: bool,
    tab_scroll: f64,
    mouse: [f64; 2],
    /// Moves the dragged element of list `.0` from `.1` to `.2`.
    pub mover: Option<Rc<dyn Fn(u8, usize, usize)>>,
    hover: Option<(At, u64)>,
    /// Shift was held for the last click (cycle buttons go back).
    pub shift: bool,
}

impl Ui {
    pub fn new() -> Self {
        Ui {
            stack: vec![Screen::new(pages::Page::Root { tab: 0 })],
            built: Built::default(),
            dirty: true,
            closed: false,
            overlay: None,
            size: [0, 0],
            focus: None,
            pressed: None,
            drag: None,
            drag_wanted: None,
            scrolling_bar: false,
            tab_scroll: 0.0,
            mouse: [0.0, 0.0],
            mover: None,
            hover: None,
            shift: false,
        }
    }

    pub fn screen(&mut self) -> &mut Screen {
        self.stack.last_mut().expect("a screen")
    }

    pub fn open(&mut self, page: pages::Page) {
        self.stack.push(Screen::new(page));
        self.enter();
    }

    /// `Screen.onClose`: back to the last screen.
    pub fn close(&mut self, cx: &Cx) {
        let Some(screen) = self.stack.last() else { return };
        pages::on_close(&screen.page);
        self.stack.pop();
        let _ = cx;
        if self.stack.is_empty() {
            self.closed = true;
        }
        self.enter();
    }

    fn enter(&mut self) {
        self.overlay = None;
        self.focus = None;
        self.pressed = None;
        self.drag = None;
        self.tab_scroll = 0.0;
        self.built = Built::default();
        self.dirty = true;
    }

    /// The element held by its handle starts to move with the mouse.
    pub fn start_drag(&mut self, item: Item) {
        self.drag_wanted = Some(item);
    }

    /// Scrolls so the last row is in view.
    pub fn scroll_to_end(&mut self) {
        self.screen().scroll = f64::MAX;
    }

    fn list_height(&self) -> i32 {
        self.size[1] - HEADER - FOOTER
    }

    fn max_scroll(&self) -> f64 {
        (self.built.rows.len() as i32 * ROW + 4 - self.list_height()).max(0) as f64
    }

    fn row_top(&self, row: usize) -> i32 {
        let scroll = self.stack.last().map_or(0.0, |s| s.scroll);
        HEADER + 2 + row as i32 * ROW - scroll as i32 + 2
    }

    /// Lays the screen out again when the size or what it shows changed.
    fn layout(&mut self, cx: &Cx) {
        if !DIRTY.replace(false) && !self.dirty && self.size == [cx.width, cx.height] {
            return;
        }
        self.dirty = false;
        self.size = [cx.width, cx.height];
        // The search box keeps its focus and cursor over a rebuild.
        let kept = match self.focus {
            Some(At::Row(r, w)) => {
                let row = self.built.rows.get_mut(r).filter(|row| {
                    matches!(row.widgets.get(w).map(|w| &w.kind), Some(Kind::Field(f)) if f.keep > 0)
                });
                row.map(|row| row.widgets.remove(w))
            }
            _ => None,
        };
        self.focus = None;
        self.pressed = None;
        let bounds = Bounds::new(cx.width, cx.height);
        let Some(screen) = self.stack.last() else { return };
        let page = pages::build(cx, screen, bounds);
        self.mover = page.mover;
        self.built = Built { tabs: page.tabs, rows: page.rows, footer: page.footer, title: page.title };
        if let Some(mut kept) = kept {
            let id = match &kept.kind {
                Kind::Field(f) => f.keep,
                _ => 0,
            };
            'found: for (r, row) in self.built.rows.iter_mut().enumerate() {
                for (w, widget) in row.widgets.iter_mut().enumerate() {
                    if matches!(&widget.kind, Kind::Field(f) if f.keep == id) {
                        kept.dim = widget.dim;
                        *widget = kept;
                        self.focus = Some(At::Row(r, w));
                        break 'found;
                    }
                }
            }
        }
        let max = self.max_scroll();
        let screen = self.screen();
        screen.scroll = screen.scroll.clamp(0.0, max);
    }

    fn widget(&mut self, at: At) -> Option<(&mut Widget, i32)> {
        match at {
            At::Tab(i) => self.built.tabs.get_mut(i).map(|w| (w, 0)),
            At::Footer(i) => self.built.footer.get_mut(i).map(|w| (w, 0)),
            At::Row(r, w) => {
                let top = self.row_top(r);
                self.built.rows.get_mut(r).and_then(|row| row.widgets.get_mut(w)).map(|w| (w, top))
            }
        }
    }

    fn at(&self, x: f64, y: f64) -> Option<At> {
        if let Some(i) = self.built.footer.iter().position(|w| w.contains(0, x, y)) {
            return Some(At::Footer(i));
        }
        if let Some(i) = self.built.tabs.iter().position(|w| w.contains(0, x, y)) {
            return Some(At::Tab(i));
        }
        if y < f64::from(HEADER) || y >= f64::from(self.size[1] - FOOTER) {
            return None;
        }
        // Tall widgets reach into the space row below them.
        for (r, row) in self.built.rows.iter().enumerate() {
            let top = self.row_top(r);
            if let Some(w) = row.widgets.iter().position(|w| w.contains(top, x, y)) {
                return Some(At::Row(r, w));
            }
        }
        None
    }

    fn set_focus(&mut self, cx: &Cx, at: Option<At>) {
        if self.focus == at {
            return;
        }
        if let Some(old) = self.focus
            && let Some((widget, _)) = self.widget(old)
        {
            widget.focus(cx, false);
        }
        self.focus = at;
        if let Some(new) = at
            && let Some((widget, _)) = self.widget(new)
        {
            widget.focus(cx, true);
        }
    }

    fn run(&mut self, cx: &Cx, act: Option<Act>) {
        if let Some(act) = act {
            act(self, cx);
            self.dirty = true;
        }
        if let Some(item) = self.drag_wanted.take() {
            self.drag = Some(item);
        }
    }

    pub fn render(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let [width, height] = draw.size().map(|v| v as i32);
        let cx = Cx { host, width, height };
        self.layout(&cx);
        let tooltip = Cell::new(None);
        let hover = Cell::new(None);
        let lines = Cell::new(None);
        let covered = self.overlay.is_some();
        let in_world = host.local_player().is_some();
        draw.blur_behind();
        draw.draw_menu_background([0.0, 0.0, width as f32, height as f32], in_world);
        let mut g = Gfx {
            cx: &cx,
            draw,
            mouse_x: if covered { -1 } else { mouse[0] as i32 },
            mouse_y: if covered { -1 } else { mouse[1] as i32 },
            a: 0.0,
            tooltip: &tooltip,
            hover: &hover,
            lines: &lines,
            list: (HEADER, height - FOOTER),
        };
        let scroll = self.stack.last().map_or(0.0, |s| s.scroll) as i32;
        let bottom = height - FOOTER;
        let prefix = if in_world { "inworld_" } else { "" };
        g.blit(&format!("gui/{prefix}menu_list_background"), 0, HEADER, [width as f32, (bottom + scroll) as f32], width, bottom - HEADER, [32, 32], 0xFFFF_FFFF);
        g.blit(&format!("gui/{prefix}header_separator"), 0, HEADER - 2, [0.0, 0.0], width, 2, [32, 2], 0xFFFF_FFFF);
        g.blit(&format!("gui/{prefix}footer_separator"), 0, bottom, [0.0, 0.0], width, 2, [32, 2], 0xFFFF_FFFF);
        if let Some(title) = self.built.title.clone() {
            g.centered_text(&title, width / 2, 12, 0xFFFF_FFFF);
        }
        // Widgets an open overlay covers are not shown (`setChildrenVisible`).
        if !covered {
            if g.enable_scissor(0, HEADER, width, bottom) {
                let dragged = self.drag;
                for r in 0..self.built.rows.len() {
                    let top = self.row_top(r);
                    if top + ROW * 2 < HEADER || top > bottom {
                        continue;
                    }
                    for (w, widget) in self.built.rows[r].widgets.iter_mut().enumerate() {
                        widget.render(&mut g, top, self.focus == Some(At::Row(r, w)));
                    }
                }
                // The dragged element follows the mouse, over the others.
                if let Some(item) = dragged {
                    let mut y = self.mouse[1] as i32;
                    for row in &mut self.built.rows {
                        if row.item == Some(item) {
                            for widget in &mut row.widgets {
                                widget.render(&mut g, y, false);
                            }
                            y += ROW - 5;
                        }
                    }
                }
                g.disable_scissor();
            }
            for (i, widget) in self.built.tabs.iter_mut().enumerate() {
                widget.render(&mut g, 0, self.focus == Some(At::Tab(i)));
            }
            for (i, widget) in self.built.footer.iter_mut().enumerate() {
                widget.render(&mut g, 0, self.focus == Some(At::Footer(i)));
            }
            let max = self.max_scroll();
            if max > 0.0 {
                let room = bottom - HEADER;
                let content = self.built.rows.len() as i32 * ROW + 4;
                let thumb = (room * room / content).clamp(32, room - 8);
                let y = HEADER + (scroll * (room - thumb)) / max as i32;
                let x = width / 2 + Bounds::new(width, height).row_width() / 2;
                g.blit_sprite("widget/scroller_background", x, HEADER, 6, room);
                g.blit_sprite("widget/scroller", x, y.max(HEADER), 6, thumb);
            }
        }
        if let Some(over) = &mut self.overlay {
            g.mouse_x = mouse[0] as i32;
            g.mouse_y = mouse[1] as i32;
            over.render(&mut g);
        }
        // Tooltips come after the pointer has rested, as widgets with a delay do.
        let pointed = self.at(f64::from(mouse[0]), f64::from(mouse[1]));
        let now = host.millis();
        self.hover = match (pointed, self.hover) {
            (Some(at), Some((old, since))) if at == old => Some((at, since)),
            (Some(at), _) => Some((at, now)),
            (None, _) => None,
        };
        if let Some(text) = tooltip.take()
            && !covered
            && self.hover.is_some_and(|(_, since)| now.saturating_sub(since) >= 200)
        {
            let wrapped: Vec<Text> = cx.split(&text, 170);
            let _ = draw.gui_tooltip(&wrapped, mouse);
        }
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) {
        self.mouse = [e.x, e.y];
        self.shift = e.modifiers & 1 != 0;
        if let Some(over) = &mut self.overlay {
            if !over.mouse_clicked(cx, e) {
                self.overlay = None;
            }
            self.dirty = true;
            return;
        }
        let max = self.max_scroll();
        let bar = self.size[0] / 2 + Bounds::new(self.size[0], self.size[1]).row_width() / 2;
        if max > 0.0 && e.button == 0 && e.x >= f64::from(bar) && e.x < f64::from(bar + 6) && e.y >= f64::from(HEADER) && e.y < f64::from(self.size[1] - FOOTER) {
            self.scrolling_bar = true;
            return;
        }
        let at = self.at(e.x, e.y);
        let mut act = None;
        let mut focus = None;
        if let Some(at) = at
            && let Some((widget, _)) = self.widget(at)
        {
            let (a, takes) = widget.click(cx, e);
            act = a;
            focus = takes.then_some(at);
        }
        self.set_focus(cx, focus);
        self.pressed = focus;
        self.run(cx, act);
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent, dy: f64) {
        self.mouse = [e.x, e.y];
        if let Some(over) = &mut self.overlay {
            over.mouse_dragged(cx, e);
            return;
        }
        if self.scrolling_bar {
            let room = f64::from(self.list_height());
            let content = f64::from(self.built.rows.len() as i32 * ROW + 4);
            let thumb = (room * room / content).clamp(32.0, room - 8.0);
            let max = self.max_scroll();
            let scale = (max / (room - thumb)).max(1.0);
            let screen = self.screen();
            screen.scroll = (screen.scroll + dy * scale).clamp(0.0, max);
            return;
        }
        if let Some(at) = self.pressed
            && let Some((widget, _)) = self.widget(at)
        {
            widget.drag(cx, e);
        }
    }

    pub fn mouse_released(&mut self, e: &MouseEvent) {
        self.scrolling_bar = false;
        if let Some(over) = &mut self.overlay {
            over.mouse_released();
            return;
        }
        if let Some(item) = self.drag.take()
            && e.button == 0
        {
            self.drop_dragged(item, e.y);
        }
        if let Some(at) = self.pressed.take()
            && let Some((widget, _)) = self.widget(at)
        {
            widget.release();
        }
    }

    /// `DragReorderList.dropDragged`: after the element under the mouse.
    fn drop_dragged(&mut self, item: Item, y: f64) {
        let rows: Vec<(i32, usize)> = (0..self.built.rows.len())
            .filter_map(|r| {
                let held = self.built.rows[r].item?;
                (held.list == item.list).then(|| (self.row_top(r) - 2, held.index))
            })
            .collect();
        let Some(&(first, _)) = rows.first() else { return };
        let below = |top: i32| y >= f64::from(top);
        // The slot the element lands after: none when above the first.
        let after = if y < f64::from(first) { None } else { rows.iter().rev().find(|(top, _)| below(*top)).map(|r| r.1) };
        let source = item.index;
        let target = match after {
            None => Some(rows[0].1),
            Some(a) if a > source => Some(a),
            Some(a) if a + 1 < source => Some(a + 1),
            _ => None,
        };
        if let (Some(to), Some(mover)) = (target, self.mover.clone())
            && to != source
        {
            mover(item.list, source, to);
            self.dirty = true;
        }
    }

    pub fn mouse_scrolled(&mut self, x: f64, y: f64, amount: f64) {
        if let Some(over) = &mut self.overlay {
            over.mouse_scrolled(x, y, amount);
            return;
        }
        if y < f64::from(HEADER) {
            let total: i32 = self.built.tabs.iter().map(|t| t.dim.width + SPACE).sum::<i32>() - SPACE;
            let room = self.size[0] - 48;
            let max = (total - room).max(0) as f64;
            let next = (self.tab_scroll - amount * 20.0).clamp(0.0, max);
            let shift = (self.tab_scroll - next) as i32;
            self.tab_scroll = next;
            for tab in &mut self.built.tabs {
                tab.dim.x += shift;
            }
            return;
        }
        let max = self.max_scroll();
        let screen = self.screen();
        screen.scroll = (screen.scroll - amount * f64::from(ROW) / 2.0).clamp(0.0, max);
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) {
        if let Some(over) = &mut self.overlay {
            if e.key == "key.keyboard.escape" || !over.key_pressed(cx, e) {
                self.overlay = None;
            }
            self.dirty = true;
            return;
        }
        if e.key == "key.keyboard.escape" {
            self.close(cx);
            return;
        }
        if let Some(at) = self.focus
            && let Some((widget, _)) = self.widget(at)
        {
            let (_, act) = widget.key(cx, e);
            self.run(cx, act);
        }
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        if let Some(over) = &mut self.overlay {
            over.char_typed(cx, c);
            return;
        }
        if let Some(at) = self.focus
            && let Some((widget, _)) = self.widget(at)
        {
            widget.typed(cx, c);
        }
    }
}

/// A responder changed what the screen shows.
pub fn rebuild() {
    DIRTY.set(true);
}

thread_local! {
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    pub static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// What a page lays out.
pub struct Page {
    pub tabs: Vec<Widget>,
    pub rows: Vec<Row>,
    pub footer: Vec<Widget>,
    pub title: Option<Text>,
    pub mover: Option<Rc<dyn Fn(u8, usize, usize)>>,
}

/// The tab row: centred while it fits, else from the left margin.
pub fn tab_row(cx: &Cx, titles: Vec<(Text, Act)>, chosen: usize) -> Vec<Widget> {
    let widths: Vec<i32> = titles.iter().map(|(t, _)| (cx.width(t) + 8).clamp(40, 120)).collect();
    let total: i32 = widths.iter().sum::<i32>() + SPACE * (widths.len() as i32 - 1).max(0);
    let mut x = if total < cx.width - 48 { cx.width / 2 - total / 2 } else { 24 };
    titles
        .into_iter()
        .zip(widths)
        .enumerate()
        .map(|(i, ((title, press), width))| {
            let mut w = Widget::button(x, width, title, press);
            w.dim = Dim::new(x, 6, width, 20);
            x += width + SPACE;
            if i == chosen { w.off() } else { w }
        })
        .collect()
}

/// A footer button, centred in the bottom margin.
pub fn footer_button(cx: &Cx, x: i32, width: i32, label: Text, press: Act) -> Widget {
    let mut w = Widget::button(x, width, label, press);
    w.dim.y = (cx.height - 20).min(cx.height - FOOTER / 2 - 10);
    w
}

// --- The mod screen -------------------------------------------------------------------------------

pub const ID: &str = "chatnotify";

thread_local! {
    static FROM_MODS: Cell<bool> = const { Cell::new(false) };
    /// `/chatnotify` asked for the screen.
    static WANTED: Cell<bool> = const { Cell::new(false) };
    /// Another screen is over this one for now.
    static KEEP: Cell<bool> = const { Cell::new(false) };
}

pub fn keep() {
    KEEP.set(true);
}

pub fn open_wanted() {
    WANTED.set(true);
}

/// The Config button on the Mods page opened the screen: closing it goes back there.
pub fn opened_from_mods_page() {
    FROM_MODS.set(true);
}

pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS.replace(false)
}

fn ours(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(ID)
}

/// `render_frame_post`: opens what was asked for and closes a finished screen.
pub fn frame(host: &mut dyn ClientHost) {
    if WANTED.replace(false) {
        UI.set(None);
        host.mod_screen_open(ID);
    }
    if UI.with_borrow(|ui| ui.as_ref().is_some_and(|ui| ui.closed)) && ours(host) {
        host.mod_screen_close(ID);
        UI.set(None);
    }
}

/// `screen_closing`: the game took the screen away, so nothing is saved.
pub fn closing(host: &dyn ClientHost) {
    if ours(host) && !KEEP.get() {
        UI.set(None);
    }
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    if !ours(host) {
        return;
    }
    KEEP.set(false);
    UI.with_borrow_mut(|ui| ui.get_or_insert_with(Ui::new).render(host, draw, mouse));
}

/// An input hook: the game never acts on the input while the screen is open.
pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut Ui, &Cx)) -> mod_api::Flow {
    if !ours(host) {
        return mod_api::Flow::Continue;
    }
    UI.with_borrow_mut(|ui| {
        if let Some(ui) = ui.as_mut().filter(|ui| !ui.closed) {
            let [width, height] = ui.size;
            let cx = Cx { host, width, height };
            f(ui, &cx);
        }
    });
    mod_api::Flow::Cancel
}
