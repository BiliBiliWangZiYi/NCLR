//! Each computer's desktop as its Lua last described it, and what each player looking at it hasn't seen.
//! Lua (`lua/mainframe/desktop.lua`) owns the windows; this only passes them on. Nothing here needs the game.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{PayloadCodec, VarInt};
use crate::computers::addon::Value;

const MAX_WINDOWS: usize = 32;
pub const MAX_COLUMNS: i32 = 200;
pub const MAX_ROWS: i32 = 100;
const MAX_TEXT: usize = 200;
const MAX_PLATES: usize = 192;
/// Things on a map, and as many pieces of land; what is attached to them is as many again.
const MAX_MARKS: usize = 128;
/// Dots on a side of a picture.
pub const MAX_PICTURE: usize = 512;
/// Copied text longer than this stays in the computer.
const MAX_COPY: usize = 256 * 1024;
/// Chosen text longer than this isn't sent before it's copied.
const MAX_CHOSEN: usize = 32 * 1024;
/// Pasted text comes in parts of this many characters, so many at most.
pub const PASTE: usize = 8000;
pub const MAX_PARTS: usize = 64;

/// What changed on a desktop, for one player.
#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Update {
    pub computer: VarInt,
    /// 1: there's no desktop any more; the plain terminal shows.
    pub gone: VarInt,
    pub layout: Option<Layout>,
    pub contents: Vec<Content>,
    /// Text a program copied, for the clipboard of a player who asked for it.
    pub copied: Option<String>,
    /// What `Net::gate` tells: over 0 the player sees nothing but the lock.
    pub locked: VarInt,
    /// 1: close the screen of a player who just did something there, as a turtle's Play does.
    pub leave: VarInt,
    /// Where it's for: `SCREEN` and `WALL` in src/wall.rs.
    pub to: VarInt,
}

#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Layout {
    /// The window that has the keyboard, or 0.
    pub focus: VarInt,
    /// The computer's name.
    pub name: String,
    /// From the bottom one to the top one.
    pub windows: Vec<WindowInfo>,
    pub apps: Vec<App>,
    /// What it is to GPS: `Net::station`.
    pub gps: VarInt,
    /// On a turtle, the window that is its whole screen, with no desktop around it; or 0.
    pub panel: VarInt,
    /// Whether the network reaches a turtle: `Net::turtles`.
    pub turtles: VarInt,
    /// 0: no monitor touches it; 1: one does; 2: and shows this desktop.
    pub wall: VarInt,
}

#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct WindowInfo {
    pub id: VarInt,
    pub title: String,
    pub icon: String,
    /// The frame's top left, in GUI pixels.
    pub x: VarInt,
    pub y: VarInt,
    /// The inside, in cells.
    pub width: VarInt,
    pub height: VarInt,
    pub hidden: VarInt,
    pub full: VarInt,
}

#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
    /// Its place on the desktop's grid where a player put it, from 1, down each column; or 0.
    pub cell: VarInt,
}

/// A window's inside: the rows that changed, and the cursor.
#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Content {
    pub window: VarInt,
    pub width: VarInt,
    pub height: VarInt,
    pub rows: Vec<Row>,
    /// The cell, from 1.
    pub cursor_x: VarInt,
    pub cursor_y: VarInt,
    pub blink: VarInt,
    /// A blit colour, 0 to 15.
    pub cursor_colour: VarInt,
    /// The 16 colours, 0xRRGGBB, when they changed.
    pub palette: Vec<VarInt>,
    pub plates: Option<Plates>,
    /// Where the picture is, when that changed.
    pub place: Option<Place>,
    /// The picture, when it changed.
    pub picture: Option<Picture>,
    /// The map, when it changed.
    pub map: Option<MapView>,
    /// The text chosen in it, when it changed: what Ctrl+C there copies at once.
    pub chosen: Option<String>,
}

/// A map of the land, in place of a picture: src/map.rs draws it. Positions are blocks unless they say otherwise.
#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct MapView {
    /// Empty: there's no map.
    pub dimension: String,
    /// What is in the middle, in sixteenths of a block.
    pub x: VarInt,
    pub z: VarInt,
    /// Half pixels for each block.
    pub scale: VarInt,
    /// 1: the middle goes smoothly to a new place.
    pub glide: VarInt,
    /// Where it is, in pixels from the corner of the window's inside.
    pub left: VarInt,
    pub top: VarInt,
    pub width: VarInt,
    pub height: VarInt,
    /// What is within reach: x, z, blocks.
    pub reach: Vec<Spot>,
    pub marks: Vec<Mark>,
    /// GPS bases: the land that hears four of them is lit, in place of what is within reach.
    pub bases: Vec<Base>,
    /// 1: they are only a plan.
    pub planned: VarInt,
    /// The computer to show in the world how to build a station around: x, y, z, and which way it looks, along x and z.
    pub ghosts: Vec<VarInt>,
}

#[derive(PayloadCodec, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Base {
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
}

#[derive(PayloadCodec, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub x: VarInt,
    pub z: VarInt,
    pub reach: VarInt,
}

/// Something on the map.
#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub id: VarInt,
    /// "computer", "turtle", "monitor", "drive" or "modem".
    pub kind: String,
    pub x: VarInt,
    pub z: VarInt,
    /// 0 none, then north, east, south, west.
    pub facing: VarInt,
    /// `ME`, `CHOSEN` and the rest, in src/map.rs.
    pub flags: VarInt,
    pub label: String,
    /// The ID of the one its signal comes through, or -1.
    pub via: VarInt,
}

#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Its corner, in pixels from the corner of the window's inside.
    pub x: VarInt,
    pub y: VarInt,
    /// How wide a dot is, in pixels; half as much again is its height. 0: there's no picture.
    pub zoom: VarInt,
}

/// A picture under a window's shapes and text: a blit colour character for each dot, a space for a clear one.
#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub rows: Vec<String>,
}

/// The shapes under a window's text, when they changed: all of them.
#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct Plates {
    pub all: Vec<Plate>,
}

#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct Plate {
    /// `PLATES` in src/client.rs.
    pub kind: VarInt,
    /// In pixels from the corner of the window's inside.
    pub x: VarInt,
    pub y: VarInt,
    pub width: VarInt,
    pub height: VarInt,
    /// What some kinds show: a level, a count, a part that's held down.
    pub value: VarInt,
    /// An item, or a picture's name.
    pub name: String,
    /// What can be dragged from it and to it: `place` in src/lib.rs, or 0 for nothing.
    pub place: VarInt,
    /// The turtle that place is of.
    pub of: VarInt,
}

#[derive(PayloadCodec, Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// From 0.
    pub y: VarInt,
    pub text: String,
    /// A blit colour character for each cell.
    pub fg: String,
    pub bg: String,
}

/// What a player did, for the desktop to act on.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Acts {
    pub computer: VarInt,
    pub acts: Vec<Act>,
}

#[derive(PayloadCodec, Clone, Debug, PartialEq, Eq)]
pub struct Act {
    pub kind: VarInt,
    pub window: VarInt,
    pub a: VarInt,
    pub b: VarInt,
    pub c: VarInt,
    pub text: String,
}

/// `Act::kind`, by its place in this list: the name Lua gets. "sync", "item" and "unlock" stay on the server.
pub const KINDS: [&str; 22] = [
    "sync", "open", "focus", "move", "size", "full", "hide", "close", "key", "key_up", "char", "paste", "mouse_click",
    "mouse_up", "mouse_drag", "mouse_scroll", "power", "item", "unlock", "eject",
    "icons", "wall",
];
/// `KINDS`' "item", which the server does itself: moves an item of the turtle `window` from place `a` to place `b`, only
/// one if `c` is 1.
pub const ITEM: i32 = 17;
/// "unlock", the server's too: the password typed at a lock.
pub const UNLOCK: i32 = 18;
/// The most acts taken from one payload.
pub const MAX_ACTS: usize = 128;

struct Window {
    size: [i32; 2],
    rows: Vec<(Row, u64)>,
    cursor: [i32; 4],
    palette: Vec<VarInt>,
    palette_at: u64,
    plates: Plates,
    plates_at: u64,
    place: Place,
    place_at: u64,
    picture: Picture,
    picture_at: u64,
    map: MapView,
    map_at: u64,
    chosen: String,
    chosen_at: u64,
    changed: u64,
}

struct Desk {
    layout: Layout,
    layout_at: u64,
    /// A monitor touches it, and is to show it.
    wall: [bool; 2],
    windows: HashMap<i32, Window>,
}

impl Desk {
    fn walls(&self) -> VarInt {
        VarInt(if self.wall[0] { 1 + i32::from(self.wall[1]) } else { 0 })
    }
}

#[derive(Default)]
pub struct Desks {
    desks: HashMap<u32, Desk>,
    copied: HashMap<u32, String>,
    /// Computers whose program asked its player's screen to close.
    leave: HashSet<u32>,
    /// Turtles that show the computers' own screen, by their settings.
    plain: HashSet<u32>,
    /// Goes up with every change; each part keeps the number it last changed at.
    now: u64,
    /// The last change each (player, computer) got.
    seen: HashMap<(u128, u32), u64>,
    /// Viewers of a computer without a desktop, whose Lua was already asked for it.
    asked: HashSet<(u128, u32)>,
}

pub static DESKS: Mutex<Option<Desks>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut Desks) -> R) -> R {
    f(DESKS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

fn latin(bytes: &[u8]) -> String {
    bytes.iter().take(MAX_TEXT).map(|&b| b as char).collect()
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => latin(s),
        _ => String::new(),
    }
}

fn int(v: Option<&Value>) -> i32 {
    match v {
        Some(Value::Number(n)) => *n as i32,
        Some(Value::Bool(b)) => i32::from(*b),
        _ => 0,
    }
}

fn field<'a>(table: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Table(pairs) = table else { return None };
    pairs.iter().find(|(k, _)| matches!(k, Value::String(s) if s == key.as_bytes())).map(|(_, v)| v)
}

/// A Lua list's items, in order.
fn list(v: Option<&Value>) -> Vec<&Value> {
    let Some(Value::Table(pairs)) = v else { return Vec::new() };
    let mut items: Vec<(i64, &Value)> =
        pairs.iter().filter_map(|(k, v)| if let Value::Number(n) = k { Some((*n as i64, v)) } else { None }).collect();
    items.sort_by_key(|(i, _)| *i);
    items.into_iter().map(|(_, v)| v).collect()
}

/// `s` as exactly `width` cells.
fn fit(s: String, width: usize, with: char) -> String {
    let n = s.chars().count();
    if n >= width { s.chars().take(width).collect() } else { s + &with.to_string().repeat(width - n) }
}

/// { dimension, x, z, scale, glide, left, top, width, height, reach = { { x, z, blocks } }, marks = { { id, kind, x, z,
/// facing, flags, label, via } }, bases = { { x, y, z } }, planned, ghosts = { x, y, z, dx, dz } }, or an empty table for none.
fn map_view(map: &Value) -> MapView {
    const FAR: i32 = 480_000_000; // sixteenths of the farthest block
    let v = list(Some(map));
    let at = |v: &[&Value], n: usize, most: i32| VarInt(int(v.get(n).copied()).clamp(-most, most));
    let spot = |s: &Value| {
        let v = list(Some(s));
        Spot { x: at(&v, 0, FAR), z: at(&v, 1, FAR), reach: at(&v, 2, 512) }
    };
    let base = |b: &Value| {
        let v = list(Some(b));
        Base { x: at(&v, 0, FAR), y: at(&v, 1, FAR), z: at(&v, 2, FAR) }
    };
    let mark = |m: &Value| {
        let v = list(Some(m));
        Mark {
            id: at(&v, 0, i32::MAX),
            kind: text(v.get(1).copied()),
            x: at(&v, 2, FAR),
            z: at(&v, 3, FAR),
            facing: at(&v, 4, 4),
            flags: at(&v, 5, 255),
            label: text(v.get(6).copied()),
            via: at(&v, 7, i32::MAX),
        }
    };
    MapView {
        dimension: text(v.first().copied()),
        x: at(&v, 1, FAR),
        z: at(&v, 2, FAR),
        scale: VarInt(int(v.get(3).copied()).clamp(1, 64)),
        glide: at(&v, 4, 1),
        left: at(&v, 5, 2000),
        top: at(&v, 6, 2000),
        width: VarInt(int(v.get(7).copied()).clamp(0, 2000)),
        height: VarInt(int(v.get(8).copied()).clamp(0, 2000)),
        reach: list(field(map, "reach")).into_iter().take(MAX_MARKS).map(spot).collect(),
        marks: list(field(map, "marks")).into_iter().take(2 * MAX_MARKS).map(mark).collect(),
        bases: list(field(map, "bases")).into_iter().take(MAX_MARKS).map(base).collect(),
        planned: VarInt(int(field(map, "planned")).clamp(0, 1)),
        ghosts: list(field(map, "ghosts")).into_iter().take(5).map(|v| VarInt(int(Some(v)).clamp(-FAR, FAR))).collect(),
    }
}

impl Desks {
    /// Whether a computer shows a map in a window that can be seen.
    pub fn has_map(&self, computer: u32) -> bool {
        self.desks.get(&computer).is_some_and(|d| {
            let shown = |id: &i32| d.layout.windows.iter().any(|w| w.id.0 == *id && w.hidden.0 == 0);
            d.windows.iter().any(|(id, w)| !w.map.dimension.is_empty() && shown(id))
        })
    }

    /// Lua called the device.
    pub fn call(&mut self, computer: u32, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        match method {
            "layout" => self.layout(computer, args),
            "draw" => return Ok(vec![Value::Bool(self.draw(computer, args))]),
            "leave" => self.remove(computer),
            "leave_screen" => drop(self.leave.insert(computer)),
            "plain" => drop(self.plain.insert(computer)),
            "copy" => {
                if let Some(Value::String(s)) = args.first().filter(|_| self.desks.contains_key(&computer))
                    && s.len() <= MAX_COPY
                {
                    self.copied.insert(computer, s.iter().map(|&b| b as char).collect());
                }
            }
            _ => return Err(format!("No such method {method}")),
        }
        Ok(Vec::new())
    }

    /// layout(focus, computer's name, windows, apps, a turtle's panel, whether it's to show on a monitor)
    fn layout(&mut self, computer: u32, args: &[Value]) {
        let windows: Vec<WindowInfo> = list(args.get(2))
            .into_iter()
            .take(MAX_WINDOWS)
            .map(|w| WindowInfo {
                id: VarInt(int(field(w, "id"))),
                title: text(field(w, "title")),
                icon: text(field(w, "icon")),
                x: VarInt(int(field(w, "x"))),
                y: VarInt(int(field(w, "y"))),
                width: VarInt(int(field(w, "width")).clamp(1, MAX_COLUMNS)),
                height: VarInt(int(field(w, "height")).clamp(1, MAX_ROWS)),
                hidden: VarInt(int(field(w, "hidden"))),
                full: VarInt(int(field(w, "full"))),
            })
            .collect();
        let apps = list(args.get(3))
            .into_iter()
            .take(MAX_WINDOWS)
            .map(|a| App { id: text(field(a, "id")), name: text(field(a, "name")), icon: text(field(a, "icon")), cell: VarInt(int(field(a, "cell")).clamp(0, 999)) })
            .collect();
        self.now += 1;
        let desk = self.desks.entry(computer).or_insert_with(|| Desk { layout: Layout::default(), layout_at: 0, wall: [false; 2], windows: HashMap::new() });
        desk.windows.retain(|id, _| windows.iter().any(|w| w.id.0 == *id));
        desk.layout = Layout { focus: VarInt(int(args.first())), name: text(args.get(1)), windows, apps, gps: desk.layout.gps, panel: VarInt(int(args.get(4))), turtles: desk.layout.turtles, wall: VarInt(0) };
        desk.wall[1] = int(args.get(5)) != 0;
        desk.layout.wall = desk.walls();
        desk.layout_at = self.now;
    }

    /// draw(window, width, height, rows, cursor x, cursor y, blink, cursor colour, palette or nil, plates or nil,
    /// {x, y, zoom} of its picture or nil, the picture's rows or nil, its map or nil): what is nil hasn't changed;
    /// each row is {y from 1, text, text colours, background colours}. False when there's no such window here:
    /// this desktop was lost (its computer carried on from a save), and Lua must describe it all again.
    fn draw(&mut self, computer: u32, args: &[Value]) -> bool {
        let id = int(args.first());
        let size = [int(args.get(1)).clamp(1, MAX_COLUMNS), int(args.get(2)).clamp(1, MAX_ROWS)];
        self.now += 1;
        let now = self.now;
        let Some(desk) = self.desks.get_mut(&computer) else { return false };
        if !desk.layout.windows.iter().any(|w| w.id.0 == id) {
            return false;
        }
        // The first time a window comes whole, with its palette. Only what changed in one that isn't here: it was lost, though a new
        // layout came since.
        if !desk.windows.contains_key(&id) && list(args.get(8)).len() != 16 {
            return false;
        }
        let window = desk.windows.entry(id).or_insert_with(|| Window {
            size: [0, 0],
            rows: Vec::new(),
            cursor: [1, 1, 0, 0],
            palette: Vec::new(),
            palette_at: 0,
            plates: Plates::default(),
            plates_at: 0,
            place: Place::default(),
            place_at: 0,
            picture: Picture::default(),
            picture_at: 0,
            map: MapView::default(),
            map_at: 0,
            chosen: String::new(),
            chosen_at: 0,
            changed: 0,
        });
        let width = size[0] as usize;
        let row = |y: i32, t: String, f: String, b: String| Row { y: VarInt(y), text: fit(t, width, ' '), fg: fit(f, width, '0'), bg: fit(b, width, 'f') };
        if window.size != size {
            window.size = size;
            window.rows = (0..size[1]).map(|y| (row(y, String::new(), String::new(), String::new()), now)).collect();
        }
        for r in list(args.get(3)) {
            let parts = list(Some(r));
            let y = int(parts.first().copied()) - 1;
            if let Some(slot) = usize::try_from(y).ok().and_then(|y| window.rows.get_mut(y)) {
                let new = row(y, text(parts.get(1).copied()), text(parts.get(2).copied()), text(parts.get(3).copied()));
                if slot.0 != new {
                    *slot = (new, now);
                }
            }
        }
        window.cursor = [int(args.get(4)), int(args.get(5)), int(args.get(6)), int(args.get(7)) & 15];
        let palette = list(args.get(8));
        if palette.len() == 16 {
            window.palette = palette.into_iter().map(|c| VarInt(int(Some(c)) & 0x00FF_FFFF)).collect();
            window.palette_at = now;
        }
        if let Some(plates @ Value::Table(_)) = args.get(9) {
            let side = |v: Option<&&Value>| VarInt(int(v.copied()).clamp(-2000, 2000));
            let plate = |p: &Value| {
                let v = list(Some(p));
                Plate { kind: side(v.first()), x: side(v.get(1)), y: side(v.get(2)), width: side(v.get(3)), height: side(v.get(4)), value: side(v.get(5)), name: text(v.get(6).copied()), place: side(v.get(7)), of: VarInt(int(v.get(8).copied())) }
            };
            window.plates = Plates { all: list(Some(plates)).into_iter().take(MAX_PLATES).map(plate).collect() };
            window.plates_at = now;
        }
        if let Some(place @ Value::Table(_)) = args.get(10) {
            let v = list(Some(place));
            let at = |n: usize| VarInt(int(v.get(n).copied()).clamp(-40_000, 40_000));
            window.place = Place { x: at(0), y: at(1), zoom: VarInt(int(v.get(2).copied()).clamp(0, 64)) };
            window.place_at = now;
        }
        if let Some(rows @ Value::Table(_)) = args.get(11) {
            let row = |v: &Value| match v {
                Value::String(s) => s.iter().take(MAX_PICTURE).map(|&b| if b.is_ascii_hexdigit() { b as char } else { ' ' }).collect(),
                _ => String::new(),
            };
            window.picture = Picture { rows: list(Some(rows)).into_iter().take(MAX_PICTURE).map(row).collect() };
            window.picture_at = now;
        }
        if let Some(map @ Value::Table(_)) = args.get(12) {
            let map = map_view(map);
            if window.map != map {
                (window.map, window.map_at) = (map, now);
            }
        }
        if let Some(Value::String(s)) = args.get(13).filter(|v| matches!(v, Value::String(s) if s.len() <= MAX_CHOSEN)) {
            (window.chosen, window.chosen_at) = (s.iter().map(|&b| b as char).collect(), now);
        }
        window.changed = now;
        true
    }

    /// The desktop is gone: the computer stopped, or its Lua left it.
    /// Whether a turtle shows the computers' own screen.
    pub fn is_plain(&self, computer: u32) -> bool {
        self.plain.contains(&computer)
    }

    pub fn remove(&mut self, computer: u32) {
        self.desks.remove(&computer);
        self.plain.remove(&computer);
        self.asked.retain(|(_, c)| *c != computer);
    }

    /// Send a player everything again.
    pub fn forget(&mut self, player: u128, computer: u32) {
        self.seen.remove(&(player, computer));
        self.asked.remove(&(player, computer));
    }

    /// What to send each viewer now, and the computers whose Lua must describe its desktop again: someone
    /// looks at them and there's none here (it was carried over from a save, or it never had one).
    /// What a computer is to GPS now.
    pub fn around(&mut self, computer: u32, gps: i32, turtles: bool, monitor: bool) {
        self.now += 1;
        let now = (VarInt(gps), VarInt(i32::from(turtles)));
        if let Some(desk) = self.desks.get_mut(&computer).filter(|d| (d.layout.gps, d.layout.turtles) != now || d.wall[0] != monitor) {
            ((desk.layout.gps, desk.layout.turtles), desk.wall[0], desk.layout_at) = (now, monitor, self.now);
            desk.layout.wall = desk.walls();
        }
    }

    /// Whether a computer is to show its desktop on a monitor.
    pub fn on_wall(&self, computer: u32) -> bool {
        self.desks.get(&computer).is_some_and(|d| d.wall[1] && d.layout.panel.0 == 0)
    }

    pub fn updates(&mut self, viewers: &[(u128, u32)]) -> (Vec<(u128, Update)>, Vec<u32>) {
        self.seen.retain(|key, _| viewers.contains(key));
        self.asked.retain(|key| viewers.contains(key));
        let (mut out, mut ask) = (Vec::new(), Vec::new());
        let copied = std::mem::take(&mut self.copied);
        let leave = std::mem::take(&mut self.leave);
        for &(player, computer) in viewers {
            let Some(desk) = self.desks.get(&computer) else {
                if self.seen.remove(&(player, computer)).is_some() {
                    out.push((player, Update { computer: VarInt(computer as i32), gone: VarInt(1), ..Update::default() }));
                }
                if self.asked.insert((player, computer)) && !ask.contains(&computer) {
                    ask.push(computer);
                }
                continue;
            };
            let seen = self.seen.insert((player, computer), self.now).unwrap_or(0);
            let layout = (desk.layout_at > seen).then(|| desk.layout.clone());
            let mut contents: Vec<Content> = desk
                .windows
                .iter()
                .filter(|(_, w)| w.changed > seen)
                .map(|(id, w)| Content {
                    window: VarInt(*id),
                    width: VarInt(w.size[0]),
                    height: VarInt(w.size[1]),
                    rows: w.rows.iter().filter(|(_, at)| *at > seen).map(|(row, _)| row.clone()).collect(),
                    cursor_x: VarInt(w.cursor[0]),
                    cursor_y: VarInt(w.cursor[1]),
                    blink: VarInt(w.cursor[2]),
                    cursor_colour: VarInt(w.cursor[3]),
                    palette: if w.palette_at > seen { w.palette.clone() } else { Vec::new() },
                    plates: (w.plates_at > seen).then(|| w.plates.clone()),
                    place: (w.place_at > seen).then(|| w.place.clone()),
                    picture: (w.picture_at > seen).then(|| w.picture.clone()),
                    map: (w.map_at > seen).then(|| w.map.clone()),
                    chosen: (w.chosen_at > seen).then(|| w.chosen.clone()),
                })
                .collect();
            contents.sort_by_key(|c| c.window.0);
            let copied = copied.get(&computer).cloned();
            let leaves = leave.contains(&computer);
            if layout.is_some() || !contents.is_empty() || copied.is_some() || leaves {
                out.push((player, Update { computer: VarInt(computer as i32), gone: VarInt(0), layout, contents, copied, locked: VarInt(0), leave: VarInt(i32::from(leaves)), to: VarInt(crate::wall::SCREEN) }));
            }
        }
        (out, ask)
    }
}

/// What a player did, as the arguments of the computer's `mainframe` event. None for an unknown kind.
pub fn event(act: &Act) -> Option<Vec<Value>> {
    let kind = KINDS.get(usize::try_from(act.kind.0).ok()?)?;
    let (most, more): (usize, &[char]) = if *kind == "paste" { (PASTE, &['\n', '\t']) } else { (512, &[]) };
    let known = |c: &char| (' '..='\u{ff}').contains(c) && *c != '\u{7f}' || more.contains(c);
    let text: Vec<u8> = act.text.chars().filter(known).take(most).map(|c| c as u32 as u8).collect();
    Some(vec![
        Value::str(kind),
        Value::from(act.window.0),
        Value::from(act.a.0),
        Value::from(act.b.0),
        Value::from(act.c.0),
        Value::String(text),
    ])
}
