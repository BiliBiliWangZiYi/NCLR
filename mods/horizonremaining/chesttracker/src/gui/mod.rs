//! The mod's own screens: one stack, whose last one shows. What a Java screen calls its parent is
//! the one below it, and below the first is the game or the container it was opened over.
pub mod bank;
pub mod button;
pub mod edit;
pub mod gfx;
pub mod main_screen;
pub mod panel;
pub mod position;
pub mod rename;
pub mod sprite;

use bank::{Create, Edit, Keys, Manager, Selector};
use gfx::{Cx, Gfx, KeyEvent, MouseEvent};
use main_screen::Main;
use mod_api::*;
use panel::{Ev, Panel};
use rename::Rename;
use std::cell::{Cell, RefCell};

pub const MOD: &str = "chesttracker";

/// `GuiConstants`.
pub const MARGIN: i32 = 8;
pub const SMALL_MARGIN: i32 = 5;
pub const SLOT: i32 = 18;
pub const UTIL: [i32; 2] = [320, 240];

// ---- TextColours, read by ImagePixelReader ----------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub label: u32,
    pub text: u32,
    pub hint: u32,
    pub key: u32,
    pub term: u32,
    pub error: u32,
}
const DEFAULT: Colours =
    Colours { label: 0x404040, text: 0xFFFFFF, hint: 0x808080, key: 0x669BBC, term: 0xEECC77, error: 0xFF0000 };
thread_local!(static COLOURS: Cell<Option<Colours>> = const { Cell::new(None) });

fn read_colours(h: &dyn ClientHost) -> Option<Colours> {
    let path = if gfx::high_contrast(h) { "textures/gui/high_contrast/text_colours.png" } else { "textures/gui/text_colours.png" };
    let Some(bytes) = h.resource(PackType::ClientResources, &gfx::identifier(MOD, path)) else {
        log::warn!("Texture {MOD}:{path} not found");
        return None;
    };
    let read = || -> Result<Colours, png::DecodingError> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info()?;
        let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
        let info = reader.next_frame(&mut pixels)?;
        let (w, h, n) = (info.width as usize, info.height as usize, info.color_type.samples());
        let at = |y: usize, default: u32| {
            if w <= 2 || h <= y {
                return default;
            }
            let p = &pixels[y * info.line_size + 2 * n..];
            let [r, g, b] = if n >= 3 { [p[0], p[1], p[2]] } else { [p[0]; 3] };
            u32::from_be_bytes([0, r, g, b])
        };
        Ok(Colours {
            label: at(5, DEFAULT.label),
            text: at(14, DEFAULT.text),
            hint: at(23, DEFAULT.hint),
            key: at(31, DEFAULT.key),
            term: at(41, DEFAULT.term),
            error: at(49, DEFAULT.error),
        })
    };
    read().map_err(|e| log::warn!("Error loading {MOD}:{path}: {e}")).ok()
}
pub fn colours() -> Colours {
    COLOURS.get().unwrap_or_else(|| {
        let Some(c) = crate::cx::host(|h| read_colours(h).unwrap_or(DEFAULT)) else { return DEFAULT };
        COLOURS.set(Some(c));
        c
    })
}
/// A resource reload.
pub fn reloaded() {
    COLOURS.set(None);
    sprite::forget();
    position::reloaded();
}

// ---- the stack ---------------------------------------------------------------

/// The widgets of all screens.
#[derive(Clone, Debug, PartialEq)]
pub enum A {
    None,
    Close,
    // The main screen.
    Settings,
    Banks,
    BankSettings,
    Filter,
    Sort,
    Resize,
    Scroll,
    List,
    Search,
    Suggestions,
    Key(String),
    // The bank screens.
    New,
    Banklist,
    Id,
    Name,
    FillDefault,
    Load,
    Delete,
    Keys,
    Save,
    MarkDefault,
    GlobalDefaults,
    Tabs,
    Set(bank::Set),
    Drag(usize),
    Icon(String),
    KeyName(String),
    DeleteKey(String),
    DefaultOrder,
    Option(usize),
    // Renaming.
    Done,
    Remove,
}

pub enum Screen {
    Main(Box<Main>),
    Manager(Manager),
    Create(Create),
    Edit(Edit),
    Keys(Keys),
    Selector(Selector),
    Rename(Rename),
}

/// What a screen asks of the stack.
pub enum Go {
    /// `onClose`.
    Close,
    Open(Screen),
    /// `afterBankLoaded`.
    Loaded,
    /// `ChestTrackerConfigScreenBuilder.build(this)`.
    Config,
    /// `rebuildWidgets`.
    Rebuild,
    /// An icon was chosen; the selector closes.
    Icon(String, Option<ItemStack>),
}

struct Gui {
    stack: Vec<Screen>,
    size: [i32; 2],
    mouse: [f64; 2],
}
thread_local! {
    static GUI: RefCell<Option<Gui>> = const { RefCell::new(None) };
    static SIZE: Cell<[i32; 2]> = const { Cell::new([0, 0]) };
    /// The game screen is to close.
    static CLOSE: Cell<bool> = const { Cell::new(false) };
    static CONFIG: Cell<bool> = const { Cell::new(false) };
}

macro_rules! each {
    ($s:expr, $x:ident => $e:expr) => {
        match $s {
            Screen::Main($x) => $e,
            Screen::Manager($x) => $e,
            Screen::Create($x) => $e,
            Screen::Edit($x) => $e,
            Screen::Keys($x) => $e,
            Screen::Selector($x) => $e,
            Screen::Rename($x) => $e,
        }
    };
}

impl Screen {
    fn init(&mut self, cx: &Cx) -> Option<Go> {
        each!(self, s => s.init(cx))
    }
    fn panel(&mut self) -> &mut Panel<A> {
        each!(self, s => &mut s.panel)
    }
    fn event(&mut self, cx: &Cx, id: A, ev: Ev) -> Option<Go> {
        each!(self, s => s.event(cx, id, ev))
    }
}

/// The top left of a `BaseUtilScreen`.
pub fn util_corner(cx: &Cx) -> [i32; 2] {
    [(cx.width - UTIL[0]) / 2, (cx.height - UTIL[1]) / 2]
}

/// `new ChestTrackerScreen(parent)`, shown: without a loaded bank it makes way for the manager.
pub fn open_main(h: &dyn ClientHost) {
    let first = if crate::storage::loaded_id().is_some() {
        Screen::Main(Box::new(Main::new(h)))
    } else {
        Screen::Manager(Manager::default())
    };
    show(first);
}
pub fn show(screen: Screen) {
    CLOSE.set(false);
    GUI.set(Some(Gui { stack: vec![screen], size: [0, 0], mouse: [0.0; 2] }));
}
pub fn is_open() -> bool {
    GUI.with_borrow(Option::is_some)
}
/// `isPauseScreen`.
pub fn pauses() -> bool {
    GUI.with_borrow(|g| g.as_ref().and_then(|g| g.stack.last()).is_some_and(|s| !matches!(s, Screen::Main(_))))
}
/// `getFocused() instanceof EditBox`.
pub fn typing() -> bool {
    GUI.with_borrow_mut(|g| g.as_mut().and_then(|g| g.stack.last_mut()).is_some_and(|s| s.panel().typing()))
}
/// The game took the screen away.
pub fn removed() {
    GUI.set(None);
}
pub fn take_close() -> bool {
    CLOSE.take()
}
pub fn take_config() -> bool {
    CONFIG.take()
}
/// `setScreen(this)` after the config screen.
pub fn returned(h: &dyn ClientHost) {
    with(h, |g, cx| g.init(cx));
}

impl Gui {
    fn init(&mut self, cx: &Cx) {
        self.size = [cx.width, cx.height];
        let go = self.stack.last_mut().and_then(|s| s.init(cx));
        self.go(cx, go);
    }
    fn go(&mut self, cx: &Cx, go: Option<Go>) {
        match go {
            None => {}
            Some(Go::Close) => {
                let manager = matches!(self.stack.last(), Some(Screen::Manager(_)));
                self.stack.pop();
                // The manager over the main screen goes to that one's parent without a bank.
                if manager && crate::storage::loaded_id().is_none() {
                    self.stack.clear();
                }
                self.shown(cx);
            }
            Some(Go::Open(s)) => {
                self.stack.push(s);
                self.init(cx);
            }
            Some(Go::Rebuild) => self.init(cx),
            Some(Go::Config) => CONFIG.set(true),
            Some(Go::Loaded) => {
                let from_manager = matches!(self.stack.get(1), Some(Screen::Manager(_)));
                match self.stack.first_mut() {
                    Some(Screen::Main(_)) if from_manager => {
                        self.stack.truncate(1);
                        self.init(cx);
                    }
                    Some(Screen::Main(m)) => m.update_items(cx),
                    // `() -> new ChestTrackerScreen(this)` makes a screen and shows none.
                    _ => {}
                }
            }
            Some(Go::Icon(key, icon)) => {
                self.stack.pop();
                if let (Some(Screen::Keys(k)), Some(icon)) = (self.stack.last_mut(), icon) {
                    k.set_icon(&key, icon);
                }
                self.shown(cx);
            }
        }
    }
    fn shown(&mut self, cx: &Cx) {
        if self.stack.is_empty() {
            CLOSE.set(true);
        } else {
            self.init(cx);
        }
    }
    fn events(&mut self, cx: &Cx, events: impl IntoIterator<Item = (A, Ev)>) {
        for (id, ev) in events {
            let Some(top) = self.stack.last_mut() else { return };
            let go = top.event(cx, id, ev);
            self.go(cx, go);
        }
    }
}

fn with(h: &dyn ClientHost, f: impl FnOnce(&mut Gui, &Cx)) {
    let [width, height] = SIZE.get();
    let cx = Cx { host: h, width, height };
    crate::cx::scope(h, || {
        // Taken out: a search from the list may ask whether a screen is open.
        let Some(mut gui) = GUI.take() else { return };
        f(&mut gui, &cx);
        if !gui.stack.is_empty() {
            GUI.set(Some(gui));
        }
    });
}

pub fn render(h: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], delta: f32) {
    let size = draw.size().map(|v| v as i32);
    SIZE.set(size);
    with(h, |gui, cx| {
        if gui.size != size {
            gui.init(cx);
        }
        let Some(top) = gui.stack.last_mut() else { return };
        let (x, y) = (f64::from(mouse[0]), f64::from(mouse[1]));
        if [x, y] != gui.mouse {
            top.panel().moved(x, y);
        }
        draw.blur_behind();
        draw.draw_menu_background([0.0, 0.0, size[0] as f32, size[1] as f32], h.local_player().is_some());
        let (mouse_x, mouse_y) = (mouse[0] as i32, mouse[1] as i32);
        let mut g = Gfx { cx, draw: &mut *draw, mouse_x, mouse_y, delta, tooltip: None, posed: None };
        let events = each!(top, s => s.render(&mut g));
        let tooltip = g.tooltip.take();
        if let Some(t) = tooltip {
            panel::tooltip(cx, draw, &t, mouse);
        }
        gui.events(cx, events);
    });
}

fn event(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}
pub fn mouse_clicked(h: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) {
    with(h, |g, cx| {
        let e = event(at, button, modifiers);
        g.mouse = [e.x, e.y];
        let Some(top) = g.stack.last_mut() else { return };
        let events = match top {
            Screen::Main(m) => m.clicked(cx, &e),
            _ => top.panel().clicked(cx, &e).1,
        };
        g.events(cx, events);
    });
}
pub fn mouse_released(h: &dyn ClientHost, button: i32) {
    with(h, |g, cx| {
        let at = g.mouse;
        let Some(top) = g.stack.last_mut().filter(|_| button == 0) else { return };
        let events = match top {
            Screen::Main(m) => m.released(cx, at),
            _ => top.panel().released(cx),
        };
        g.events(cx, events);
    });
}
pub fn mouse_dragged(h: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) {
    with(h, |g, cx| {
        let e = event(at, button, modifiers);
        let by = [e.x - g.mouse[0], e.y - g.mouse[1]];
        g.mouse = [e.x, e.y];
        let Some(top) = g.stack.last_mut().filter(|_| button == 0) else { return };
        let events = match top {
            Screen::Main(m) => m.dragged(cx, &e, by),
            _ => top.panel().dragged(cx, &e, by),
        };
        g.events(cx, events);
    });
}
pub fn mouse_scrolled(h: &dyn ClientHost, at: [f32; 2], by: f32) {
    with(h, |g, cx| {
        let (x, y, by) = (f64::from(at[0]), f64::from(at[1]), f64::from(by));
        let Some(top) = g.stack.last_mut() else { return };
        let events = match top {
            Screen::Main(m) => m.scrolled(x, y, by),
            _ => top.panel().scrolled(x, y, by),
        };
        g.events(cx, events);
    });
}
pub fn key_pressed(h: &dyn ClientHost, key: &str, modifiers: u32) {
    with(h, |g, cx| {
        let e = KeyEvent { key, modifiers };
        let Some(top) = g.stack.last_mut() else { return };
        if let Screen::Main(m) = top {
            if m.closes(&e, crate::open_key(h)) {
                return g.go(cx, Some(Go::Close));
            }
        }
        if e.name() == "escape" {
            let go = each!(top, s => s.close());
            return g.go(cx, Some(go));
        }
        let events = match top {
            Screen::Main(m) => m.key(cx, &e),
            _ => top.panel().key(cx, &e).1,
        };
        g.events(cx, events);
    });
}
pub fn key_released(h: &dyn ClientHost, key: &str, modifiers: u32) {
    with(h, |g, _| {
        if let Some(top) = g.stack.last_mut() {
            top.panel().key_released(&KeyEvent { key, modifiers });
        }
    });
}
pub fn char_typed(h: &dyn ClientHost, c: char) {
    with(h, |g, cx| {
        let events = g.stack.last_mut().and_then(|s| s.panel().typed(cx, c));
        g.events(cx, events);
    });
}
