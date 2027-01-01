//! The desktop on the player's screen: drawing it, and turning the mouse and keys into what they do to it.
//! Moving and sizing a window happens here at once; the computer hears of it when the button is released.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mod_api::{Camera, ClientHost, CursorShape, DrawContext, Identifier, ItemStack, MenuSlotBacking, VarInt};
use crate::computers::addon::{Key, Mouse};

use crate::ground::Tiles;
use crate::map::{Lands, Map, beat};
use crate::desk::{Act, Content, KINDS, Layout, MAX_ACTS, MAX_COLUMNS, MAX_PARTS, MAX_ROWS, PASTE, Picture, Place, Plate, Row, Update, WindowInfo};

mod theme;
mod layout;
mod input;
mod receive;
mod draw;
mod view;
mod plates;

pub use theme::*;
use view::*;
use plates::*;
/// The desktop's grid has this many places in a column, each at least this high.
const ROWS: usize = 7;
/// How long what a program copied waits for a key.
const LATE: Duration = Duration::from_secs(10);
/// How long after a key or a click its program may fill the clipboard.
const COPY_TIME: Duration = Duration::from_secs(2);
const MIN_COLUMNS: i32 = 16;
const MIN_ROWS: i32 = 4;

/// What the held button is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    /// Moving a window, held this far from its corner.
    Move { id: i32, hold: [f32; 2] },
    /// Sizing it, held this far from its bottom right corner.
    Size { id: i32, hold: [f32; 2], cells: [i32; 2] },
    /// Pressed inside it: its program gets the drag.
    Cells { id: i32, last: [i32; 2] },
    /// Pressed on an item, to drag it: its shape's place and turtle, what it is, and where that was.
    Item { id: i32, place: i32, of: i32, button: i32, cell: [i32; 2], start: [f32; 2] },
    /// Pressed on the desktop's icon `n`, this far from its corner: a click, unless it moves.
    Icon { n: usize, start: [f32; 2], hold: [f32; 2], moving: bool },
    /// Pressed on a button, which acts if released on it.
    Press(Hit),
}

/// What is under a point.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Desk,
    App(usize),
    Frame(i32),
    Title(i32),
    Hide(i32),
    Full(i32),
    Close(i32),
    Corner(i32),
    Cell(i32, [i32; 2]),
    Dock,
    /// What it is to GPS, by its name.
    Gps,
    Menu,
    Task(i32),
    MenuRow(usize),
    /// A row of an icon's menu.
    PopRow(usize),
}

#[derive(Default)]
pub struct Ui {
    computer: Option<u32>,
    layout: Option<Layout>,
    views: HashMap<i32, View>,
    lands: Lands,
    size: [f32; 2],
    mouse: [f32; 2],
    grab: Option<Grab>,
    /// The item a click picked up, which goes with the pointer until the next one: its window, its shape's place and its turtle. It is
    /// still in its place: only the server moves it.
    carried: Option<(i32, i32, i32)>,
    /// The player's inventory, 0 to 35, while a program shows it.
    bag: Vec<Option<ItemStack>>,
    menu: bool,
    /// Where each app's icon is on the grid, by its ID, from 0 down each column.
    cells: HashMap<String, usize>,
    /// The icon whose menu is open, by its app's ID, and where; no ID is the desktop itself.
    pop: Option<(String, [f32; 2])>,
    acts: Vec<Act>,
    /// The lock, as `Update::locked` has it, and the password typed there.
    locked: i32,
    typed: String,
    /// Client ticks this computer has shown without a desktop.
    waiting: u32,
    /// When the player last did what may copy text.
    asked: Option<Instant>,
    /// Text for their clipboard.
    copied: Option<String>,
    /// When they asked for that.
    copied_at: Option<Instant>,
    /// What Ctrl+C put there by itself.
    put: Option<String>,
    /// Whether Ctrl is held: an event's own modifiers don't always say.
    ctrl: bool,
    /// The screen is to close.
    leave: bool,
    /// The size last asked for a turtle's panel.
    fitted: [i32; 2],
    /// It's on a monitor, not on the player's screen.
    wall: bool,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);

struct Guard(MutexGuard<'static, Option<Ui>>);
impl std::ops::Deref for Guard {
    type Target = Ui;
    fn deref(&self) -> &Ui {
        self.0.as_ref().unwrap()
    }
}
impl std::ops::DerefMut for Guard {
    fn deref_mut(&mut self) -> &mut Ui {
        self.0.as_mut().unwrap()
    }
}
fn ui() -> Guard {
    let mut guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_default();
    Guard(guard)
}

pub fn inside([x, y]: [f32; 2], r: [f32; 4]) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

impl Ui {
    fn act(&mut self, kind: &str, window: i32, [a, b, c]: [i32; 3], text: &str) {
        let kind = KINDS.iter().position(|k| *k == kind).expect("a kind in KINDS");
        self.acts.push(Act { kind: VarInt(kind as i32), window: VarInt(window), a: VarInt(a), b: VarInt(b), c: VarInt(c), text: text.to_string() });
    }

    /// Pasted text, in the characters a computer has and in parts that fit a payload.
    fn paste(&mut self, window: i32, text: &str) {
        let mut plain = String::new();
        for c in text.replace("\r\n", "\n").chars() {
            match c {
                '\r' => plain.push('\n'),
                '\u{2018}' | '\u{2019}' => plain.push('\''),
                '\u{201c}' | '\u{201d}' => plain.push('"'),
                '\u{2013}' | '\u{2014}' => plain.push('-'),
                '\u{2026}' => plain.push_str("..."),
                '\n' | '\t' | ' '..='~' | '\u{a0}'..='\u{ff}' => plain.push(c),
                _ => plain.push('?'),
            }
        }
        let all: Vec<char> = plain.chars().collect();
        for (i, part) in all.chunks(PASTE).take(MAX_PARTS).enumerate() {
            self.act("paste", window, [i as i32, 0, 0], &part.iter().collect::<String>());
        }
    }

    /// Bring a window to the front and give it the keyboard, here and on the computer.
    fn focus(&mut self, id: i32) {
        let Some(layout) = &mut self.layout else { return };
        let Some(i) = layout.windows.iter().position(|w| w.id.0 == id) else { return };
        let on_top = i == layout.windows.len() - 1 || layout.panel.0 == id;
        if layout.focus.0 == id && on_top && layout.windows[i].hidden.0 == 0 {
            return;
        }
        let mut w = layout.windows.remove(i);
        w.hidden = VarInt(0);
        // A turtle's panel stays under the others.
        let at = if layout.panel.0 == id { 0 } else { layout.windows.len() };
        layout.windows.insert(at, w);
        layout.focus = VarInt(id);
        self.act("focus", id, [0; 3], "");
    }

    /// One for a monitor, whose map has a picture of its own.
    pub fn on_wall(computer: u32, texture: String) -> Self {
        Ui { computer: Some(computer), wall: true, lands: Lands::named(texture), ..Ui::default() }
    }

    /// Draw it on a monitor of this size, with the player pointing at `mouse`. False when there's nothing to show.
    pub fn paint(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, size: [f32; 2], mouse: Option<[f32; 2]>) -> bool {
        if self.size != size {
            self.size = size;
            self.settle();
        }
        self.mouse = mouse.unwrap_or([-1000.0; 2]);
        if self.layout.is_none() {
            return false;
        }
        self.draw(host, draw);
        true
    }

    /// A monitor was touched there: a click.
    pub fn touch(&mut self, at: [f32; 2]) {
        self.mouse = at;
        self.asked = Some(Instant::now());
        self.down(at, 0);
        self.up(at, 0);
        self.grab = None;
    }

    pub fn take_wall_acts(&mut self) -> Option<Vec<Act>> {
        let n = self.acts.len().min(MAX_ACTS);
        (n > 0).then(|| self.acts.drain(..n).collect())
    }

    pub fn receive_tiles(&mut self, tiles: Tiles) {
        self.lands.receive(tiles);
    }
}

/// A place of the player's own inventory: the program only says which one, and never knows what's in it.
const BAG: i32 = 22;

const STATION: i32 = 23;

const FACE: i32 = 24;

const BALLOON: i32 = 26;
const PAPER: u32 = 0xFFF4_E9DC;
const PAPER_DARK: u32 = 0xFFD8_C8B4;

/// The place of a turtle's processor.
const CHIP: i32 = 27;
/// And of its chunk anchor.
const ANCHOR: i32 = 28;
/// What a turtle's slot is for, over it: `name`, and in `value` 1 for fuel or 2 for something it keeps, 10 more when the slot is empty
/// and 20 when something else is in it.
const MARK: i32 = 29;

const CREAM_FAINT: u32 = 0x90F4_E9DC;

// What the game calls ----------------------------------------------------------------------------------

pub fn receive(update: Update) {
    if update.to.0 & crate::wall::WALL != 0 {
        crate::wall::receive(&update);
    }
    if update.to.0 & crate::wall::SCREEN != 0 {
        ui().receive(update);
    }
}

pub fn receive_tiles(tiles: Tiles) {
    crate::wall::receive_tiles(&tiles);
    let mut ui = ui();
    if ui.computer == Some(tiles.computer.0 as u32) {
        ui.lands.receive(tiles);
    }
}

/// Once a client tick: the picture of the land for the map that's open, the top one if there are more.
pub fn prepare(host: &mut dyn ClientHost) {
    let mut ui = ui();
    ui.fit_panel();
    ui.prepare(host);
}

impl Ui {
    pub fn prepare(&mut self, host: &mut dyn ClientHost) {
        let Some(layout) = &self.layout else { return };
        // The player's own things aren't for a monitor.
        let shown = !self.wall && self.views.values().any(|v| v.plates.iter().any(|p| p.kind.0 == BAG));
        self.bag = if shown { bag(host).unwrap_or_default() } else { Vec::new() };
        let top = layout.windows.iter().rev().filter(|w| w.hidden.0 == 0).filter_map(|w| self.views.get(&w.id.0));
        if let Some(view) = top.map(|v| &v.map.view).find(|v| !v.dimension.is_empty()) {
            self.lands.prepare(host, view);
        }
    }
}

/// Draw `computer`'s desktop, if it has one.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, computer: u32) -> bool {
    let mut ui = ui();
    if ui.computer != Some(computer) {
        *ui = Ui { computer: Some(computer), ..Ui::default() };
    }
    if ui.size != draw.size() {
        ui.size = draw.size();
        ui.settle();
    }
    if ui.locked > 0 {
        ui.draw_lock(draw);
        return true;
    }
    if ui.layout.is_none() {
        return false;
    }
    ui.draw(host, draw);
    true
}

/// Whether the screen is to close now.
pub fn leaves() -> bool {
    std::mem::take(&mut ui().leave)
}

pub fn moved(at: [f32; 2]) {
    ui().mouse = at;
}

pub fn mouse(computer: u32, mouse: Mouse) -> bool {
    let mut ui = ui();
    if ui.computer == Some(computer) && ui.locked > 0 {
        return true;
    }
    if ui.computer != Some(computer) || ui.layout.is_none() {
        return false;
    }
    match mouse {
        Mouse::Down { at, button } => {
            ui.mouse = at;
            ui.asked = Some(Instant::now());
            ui.down(at, button);
        }
        Mouse::Up { at, button } => ui.up(at, button),
        Mouse::Drag { at, button } => {
            ui.mouse = at;
            ui.drag(at, button);
        }
        Mouse::Scroll { at, by } => {
            if by != 0.0
                && let Hit::Cell(id, cell) = ui.hit(at)
            {
                ui.act("mouse_scroll", id, [if by > 0.0 { -1 } else { 1 }, cell[0], cell[1]], "");
            }
        }
    }
    true
}

pub fn key(computer: u32, key: Key<'_>) -> bool {
    let mut ui = ui();
    if ui.computer == Some(computer) && ui.locked > 0 {
        ui.lock_key(key);
        return true;
    }
    let Some(focus) = ui.layout.as_ref().filter(|_| ui.computer == Some(computer)).map(|l| l.focus.0) else { return false };
    if focus != 0 {
        match key {
            Key::Down { code, repeat, modifiers } => {
                // Ctrl+C, Ctrl+X, or Enter on a menu: it may copy.
                ui.ctrl |= matches!(code, 341 | 345);
                if (ui.ctrl || modifiers & 2 != 0) && matches!(code, 67 | 88) || code == 257 {
                    ui.asked = Some(Instant::now());
                    ui.put = None;
                    if code != 257
                        && let Some(text) = ui.views.get(&focus).map(|v| v.chosen.clone()).filter(|t| !t.is_empty())
                    {
                        ui.copied = Some(text);
                        ui.copied_at = ui.asked;
                    }
                }
                ui.act("key", focus, [code, i32::from(repeat), 0], "");
            }
            Key::Up { code } => {
                ui.ctrl &= !matches!(code, 341 | 345);
                ui.act("key_up", focus, [code, 0, 0], "");
            }
            Key::Char(c) => ui.act("char", focus, [0; 3], c.encode_utf8(&mut [0; 4])),
            Key::Paste(text) => ui.paste(focus, text),
        }
    }
    true
}

pub fn closed() {
    *ui() = Ui::default();
}

/// Once a client tick: what to send, with its computer.
pub fn take_acts(host: &dyn ClientHost) -> Option<(u32, Vec<Act>)> {
    host.mod_screen()?;
    ui().take_acts()
}

/// Give the clipboard what a program copied. The game allows it only while it handles a key pressed or the mouse. Ctrl+C has the
/// chosen text already; what comes from the server later, as from a menu, goes with the next key, if that isn't too late.
/// Answers the text, when it went.
pub fn copy(host: &dyn ClientHost) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = host;
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    let mut ui = ui();
    if ui.copied_at.is_none_or(|at| at.elapsed() > LATE) {
        ui.copied = None; // the player may have copied something else since
    }
    if ui.copied.as_ref().is_some_and(|text| host.set_clipboard_text(text)) {
        ui.put = ui.copied.take();
        return ui.put.clone();
    }
    None
    }
}

impl Ui {
    fn take_acts(&mut self) -> Option<(u32, Vec<Act>)> {
        let computer = self.computer?;
        if self.layout.is_some() || self.locked > 0 {
            self.waiting = 0;
        } else {
            // Ask a few times, in case what the server sent came before this screen was open.
            self.waiting += 1;
            if matches!(self.waiting, 10 | 30 | 60) {
                self.act("sync", 0, [0; 3], "");
            }
        }
        // Pasted text is long: a payload takes one part of it, and the next tick the next one.
        let mut size = 0;
        let fits = |act: &&Act| {
            size += act.text.len();
            size <= 2 * PASTE
        };
        let n = self.acts.iter().take(MAX_ACTS).take_while(fits).count();
        let acts: Vec<Act> = self.acts.drain(..n).collect();
        (!acts.is_empty()).then_some((computer, acts))
    }
}

#[cfg(test)]
mod tests;
