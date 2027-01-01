// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The client half: the terminal screen. It draws the last frame the server sent and sends the
//! player's keys back.

use std::sync::Mutex;
use std::time::Instant;

use mod_api::{ClientHost, DrawContext, VarInt};

use crate::computers::addon::{self, Key, Mouse};
use crate::computers::protocol::{kind, Frame, Input};

/// The mod screen's id.
pub const SCREEN: &str = "mainframe";

/// A terminal cell, in GUI pixels.
const CELL_W: f32 = 6.0;
const CELL_H: f32 = 9.0;
const BORDER: f32 = 4.0;
/// GLFW's Control modifier bit.
const MOD_CONTROL: u32 = 0x2;

#[derive(Default)]
pub struct Terminal {
    pub computer: Option<u32>,
    pub title: String,
    pub frame: Option<Frame>,
    pub uploaded: Option<crate::computers::protocol::Graphics>,
    /// Waiting for the screen to open (the payload handler can't open it itself).
    pub pending_open: bool,
    /// The terminal is inside a container menu (a turtle's), drawn by `screen_draw`.
    pub in_menu: bool,
}

pub static TERMINAL: Mutex<Terminal> = Mutex::new(Terminal {
    computer: None,
    title: String::new(),
    frame: None,
    uploaded: None,
    pending_open: false,
    in_menu: false,
});

/// When a turtle's menu last drew its terminal: keys go to it while it's on screen.
static MENU_DRAWN: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether keys should go to a terminal now: its own screen, or a turtle menu drawing one.
pub fn active(host: &dyn ClientHost) -> bool {
    if host.mod_screen() == Some(SCREEN) {
        return true;
    }
    TERMINAL.lock().unwrap().in_menu
        && MENU_DRAWN.lock().unwrap().is_some_and(|t| t.elapsed().as_millis() < 250)
}

/// A turtle's menu: the terminal on the left, its 16 slots in a 4x4 grid on the right, the player's
/// inventory below.
pub const MENU_TERM: [f32; 2] = [8.0, 18.0];
pub fn turtle_screen() -> mod_api::Screen {
    let (cols, rows) = (39.0, 13.0);
    let term_w = cols * CELL_W;
    let term_h = rows * CELL_H;
    let grid_x = MENU_TERM[0] + term_w + 10.0;
    let width = grid_x + 4.0 * 18.0 + 8.0;
    let inventory_y = MENU_TERM[1] + term_h + 18.0;
    mod_api::Screen {
        width,
        height: inventory_y + 58.0 + 18.0 + 8.0,
        slots: (0..16)
            .map(|i| Some(mod_api::ScreenSlot {
                position: [grid_x + (i % 4) as f32 * 18.0, MENU_TERM[1] + 1.0 + (i / 4) as f32 * 18.0],
                no_item_icon: None,
            }))
            .collect(),
        inventory_y,
        inventory_x: 8.0,
        ..Default::default()
    }
}

/// Draw the terminal inside a turtle's menu, whose top left is `origin`.
pub fn draw_in_menu(draw: &mut dyn DrawContext, origin: [f32; 2]) {
    *MENU_DRAWN.lock().unwrap() = Some(Instant::now());
    let term = TERMINAL.lock().unwrap();
    let (x0, y0) = (origin[0] + MENU_TERM[0], origin[1] + MENU_TERM[1]);
    match term.frame.as_ref() {
        Some(frame) => {
            if let Some([width, height]) = term.uploaded.as_ref().and_then(shown_size) {
                let (available_w, available_h) = (39.0 * CELL_W, 13.0 * CELL_H);
                let scale = display_scale(width, height, [available_w, available_h]);
                let (w, h) = (width * scale, height * scale);
                draw.fill([x0, y0, available_w, available_h], 0xFF11_1111);
                if draw_graphics(draw, &term, [x0 + (available_w - w) / 2.0, y0 + (available_h - h) / 2.0, w, h]) {
                    return;
                }
            }
            draw_terminal(draw, frame, x0, y0);
        },
        None => draw.fill([x0, y0, 39.0 * CELL_W, 13.0 * CELL_H], 0xFF11_1111),
    }
}

static START: Mutex<Option<Instant>> = Mutex::new(None);

fn blink_on() -> bool {
    let mut start = START.lock().unwrap();
    let t = start.get_or_insert_with(Instant::now).elapsed().as_millis();
    (t / 400) % 2 == 0
}

fn argb(rgb: i32) -> u32 {
    0xFF00_0000 | (rgb as u32 & 0x00FF_FFFF)
}

fn colour(frame: &Frame, hex: u8) -> u32 {
    let i = match hex {
        b'0'..=b'9' => hex - b'0',
        b'a'..=b'f' => hex - b'a' + 10,
        _ => 0,
    } as usize;
    frame.palette.get(i).map_or(0xFFFF_FFFF, |c| argb(c.0))
}

const GRAPHICS_SPRITE: &str = "horizon/modimage";

pub fn upload_graphics(host: &mut dyn ClientHost) {
    let mut terminal = TERMINAL.lock().unwrap();
    let Some(graphics) = terminal.frame.as_ref().and_then(|frame| frame.graphics.clone()) else {
        terminal.uploaded = None;
        return;
    };
    let Some([width, height]) = graphics.size() else { return };
    if terminal.uploaded.as_ref().is_some_and(|last| std::sync::Arc::ptr_eq(&last.pixels.0, &graphics.pixels.0)) {
        return;
    }
    let Some(rgba) = graphics.rgba() else { return };
    if host.mod_image(width, height, &rgba) {
        drop(rgba);
        terminal.uploaded = Some(graphics);
    }
}

/// The size an image shows at before scaling: its own width, and the height its aspect gives.
fn shown_size(image: &crate::computers::protocol::Graphics) -> Option<[f32; 2]> {
    let [width, _] = image.size()?;
    let width = width as f32;
    Some([width, width / image.display_ratio()])
}

fn draw_graphics(draw: &mut dyn DrawContext, terminal: &Terminal, destination: [f32; 4]) -> bool {
    let Some(graphics) = terminal.uploaded.as_ref() else { return false };
    let Some([width, height]) = graphics.size() else { return false };
    draw.sprite(GRAPHICS_SPRITE, [0.0, 0.0, width as f32, height as f32], destination, None)
}

fn display_scale(width: f32, height: f32, available: [f32; 2]) -> f32 {
    let scale = (available[0] / width).min(available[1] / height).max(0.01);
    if scale >= 1.0 { scale.floor() } else { scale }
}

/// Where the terminal's text is on the screen (its top left, in GUI pixels) and its size in cells, while
/// it shows: what a click on it hits.
static CELLS: Mutex<Option<([f32; 2], [i32; 2])>> = Mutex::new(None);

/// The computer whose own screen (not a turtle's menu) is open.
fn open_computer(host: &dyn ClientHost) -> Option<u32> {
    (host.mod_screen() == Some(SCREEN)).then(|| TERMINAL.lock().unwrap().computer).flatten()
}

/// The mouse over a computer's screen: to the add-on drawing it, or to the terminal as CC's events.
pub fn mouse(host: &dyn ClientHost, mouse: Mouse) -> mod_api::Flow {
    let Some(computer) = open_computer(host) else { return mod_api::Flow::Continue };
    if addon::all().iter().any(|a| a.mouse(host, computer, mouse)) {
        return mod_api::Flow::Cancel;
    }
    if let Some((origin, size)) = *CELLS.lock().unwrap()
        && let Some((kind, code, x, y)) = mouse_input(mouse, origin, size)
    {
        // A drag is one event for each cell it reaches.
        static LAST: Mutex<Option<(i32, i32, i32)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap();
        if kind == kind::MOUSE_DRAG && *last == Some((code, x, y)) {
            return mod_api::Flow::Cancel;
        }
        *last = (kind == kind::MOUSE_CLICK || kind == kind::MOUSE_DRAG).then_some((code, x, y));
        push(Input { computer: VarInt(computer as i32), kind: VarInt(kind), code: VarInt(code), text: String::new(), x: VarInt(x), y: VarInt(y) });
    }
    mod_api::Flow::Cancel
}

/// A mouse action as the terminal's input: its kind, the button (or the wheel's way) and the cell, from
/// 1. None off the terminal, except that a drag or a release there counts at its edge.
fn mouse_input(mouse: Mouse, origin: [f32; 2], size: [i32; 2]) -> Option<(i32, i32, i32, i32)> {
    let cell = |at: [f32; 2]| [((at[0] - origin[0]) / CELL_W).floor() as i32 + 1, ((at[1] - origin[1]) / CELL_H).floor() as i32 + 1];
    let inside = |[x, y]: [i32; 2]| (1..=size[0]).contains(&x) && (1..=size[1]).contains(&y);
    let (kind, code, at) = match mouse {
        Mouse::Down { at, button } => (kind::MOUSE_CLICK, button + 1, at),
        Mouse::Up { at, button } => (kind::MOUSE_UP, button + 1, at),
        Mouse::Drag { at, button } => (kind::MOUSE_DRAG, button + 1, at),
        Mouse::Scroll { by: 0.0, .. } => return None,
        Mouse::Scroll { at, by } => (kind::MOUSE_SCROLL, if by > 0.0 { -1 } else { 1 }, at),
    };
    let [x, y] = cell(at);
    if !matches!(mouse, Mouse::Up { .. } | Mouse::Drag { .. }) && !inside([x, y]) {
        return None;
    }
    Some((kind, code, x.clamp(1, size[0].max(1)), y.clamp(1, size[1].max(1))))
}

/// Offer a key to the add-ons. Whether one took it.
fn addon_key(host: &dyn ClientHost, key: Key<'_>) -> bool {
    open_computer(host).is_some_and(|computer| addon::all().iter().any(|a| a.key(host, computer, key)))
}

/// Draw the open computer's screen: an add-on's, or the terminal centred.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    *CELLS.lock().unwrap() = None;
    if let Some(computer) = open_computer(host)
        && addon::all().iter().any(|a| a.draw(host, draw, computer))
    {
        return;
    }
    draw_own_screen(draw);
}

fn draw_own_screen(draw: &mut dyn DrawContext) {
    let term = TERMINAL.lock().unwrap();
    let [sw, sh] = draw.size();
    let Some(frame) = term.frame.as_ref() else {
        let msg = "Connecting...";
        let w = draw.text_width(msg);
        draw.text(msg, [(sw - w) / 2.0, sh / 2.0], 0xFFFF_FFFF, true);
        return;
    };
    let cols = frame.width.0.max(1) as f32;
    let rows = frame.height.0.max(1) as f32;
    let pixels = term.uploaded.as_ref().and_then(shown_size);
    let (w, h) = if let Some([width, height]) = pixels {
        let scale = display_scale(width, height, [sw - 24.0, sh - 40.0]);
        (width * scale, height * scale)
    } else {
        (cols * CELL_W, rows * CELL_H)
    };
    let x0 = ((sw - w) / 2.0).floor();
    let y0 = ((sh - h) / 2.0).floor();

    // The case: a grey border, and the title above it.
    draw.fill([x0 - BORDER - 1.0, y0 - BORDER - 1.0, w + 2.0 * BORDER + 2.0, h + 2.0 * BORDER + 2.0], 0xFF20_2020);
    draw.fill([x0 - BORDER, y0 - BORDER, w + 2.0 * BORDER, h + 2.0 * BORDER], 0xFFC6_C6C6);
    let title = &term.title;
    draw.text(title, [x0 - BORDER, y0 - BORDER - 11.0], 0xFFFF_FFFF, true);
    if !draw_graphics(draw, &term, [x0, y0, w, h]) {
        draw_terminal(draw, frame, x0, y0);
        *CELLS.lock().unwrap() = Some(([x0, y0], [frame.width.0, frame.height.0]));
    }

    if frame.on.0 == 0 {
        let msg = "Computer is off. Close and right-click to turn it on.";
        let w = draw.text_width(msg);
        draw.text(msg, [(sw - w) / 2.0, y0 + h + BORDER + 4.0], 0xFFFF_FF55, true);
    }
}

/// A frame's cells and cursor, with its top left at (x0, y0).
fn draw_terminal(draw: &mut dyn DrawContext, frame: &Frame, x0: f32, y0: f32) {
    for (y, ((text, fg), bg)) in frame.text.iter().zip(&frame.fg).zip(&frame.bg).enumerate() {
        let py = y0 + y as f32 * CELL_H;
        // Backgrounds, a run of one colour at a time.
        let bgb = bg.as_bytes();
        let mut x = 0;
        while x < bgb.len() {
            let c = bgb[x];
            let start = x;
            while x < bgb.len() && bgb[x] == c {
                x += 1;
            }
            draw.fill(
                [x0 + start as f32 * CELL_W, py, (x - start) as f32 * CELL_W, CELL_H],
                colour(frame, c),
            );
        }
        // Characters, each centred in its cell.
        let fgb = fg.as_bytes();
        for (x, ch) in text.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let s = ch.to_string();
            let cw = draw.text_width(&s);
            let px = x0 + x as f32 * CELL_W + ((CELL_W - cw) / 2.0).floor().max(0.0);
            draw.text(&s, [px, py + 1.0], colour(frame, *fgb.get(x).unwrap_or(&b'0')), false);
        }
    }

    // The cursor.
    let (cx, cy) = (frame.cursor_x.0, frame.cursor_y.0);
    if frame.blink.0 != 0 && blink_on() && cx >= 0 && cy >= 0 && cx < frame.width.0 && cy < frame.height.0 {
        let fg = frame.fg.get(cy as usize).and_then(|r| r.as_bytes().get(cx as usize)).copied().unwrap_or(b'0');
        draw.text("_", [x0 + cx as f32 * CELL_W, y0 + cy as f32 * CELL_H + 1.0], colour(frame, fg), false);
    }
}

/// Inputs waiting for the next client tick to send them (input hooks only get a read-only host).
pub static OUTBOX: Mutex<Vec<Input>> = Mutex::new(Vec::new());

fn send(_: &dyn ClientHost, kind: i32, code: i32, text: String) {
    let Some(computer) = TERMINAL.lock().unwrap().computer else {
        return;
    };
    push(Input { computer: VarInt(computer as i32), kind: VarInt(kind), code: VarInt(code), text, x: VarInt(0), y: VarInt(0) });
}

fn push(input: Input) {
    OUTBOX.lock().unwrap().push(input);
}

/// A key press on the terminal. Returns whether it was used (Escape isn't: it closes the screen).
pub fn key_pressed(host: &dyn ClientHost, key: &str, repeat: bool, modifiers: u32) -> bool {
    let Some(code) = crate::computers::keys::code(key) else {
        return false;
    };
    if code == 256 {
        return false;
    }
    // Ctrl+S saves in an add-on's editor: there it must not turn the computer off when it's held.
    if modifiers & MOD_CONTROL != 0 && key == "key.keyboard.s" && addon_key(host, Key::Down { code, repeat, modifiers }) {
        return true;
    }
    if modifiers & MOD_CONTROL != 0 {
        let held = match key {
            "key.keyboard.t" => Some(kind::TERMINATE),
            "key.keyboard.r" => Some(kind::REBOOT),
            "key.keyboard.s" => Some(kind::SHUTDOWN),
            _ => None,
        };
        if let Some(action) = held {
            // Held for a second, as in CC: a tap does nothing (client_tick sends it).
            if !repeat {
                *HOLD.lock().unwrap() = Some(Hold { key: key.to_string(), action, since: Instant::now(), fired: false });
            }
            return true;
        }
        match key {
            "key.keyboard.v" => {
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = host;
                    return true;
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(text) = host.clipboard_text().filter(|t| !t.is_empty()) {
                    if !addon_key(host, Key::Paste(&text)) {
                        send(host, kind::PASTE, 0, text);
                    }
                    return true;
                }
            }
            _ => {}
        }
    }
    if addon_key(host, Key::Down { code, repeat, modifiers }) {
        return true;
    }
    send(host, if repeat { kind::KEY_REPEAT } else { kind::KEY }, code, String::new());
    true
}

/// Ctrl+T, Ctrl+R or Ctrl+S being held.
struct Hold {
    key: String,
    action: i32,
    since: Instant,
    fired: bool,
}

static HOLD: Mutex<Option<Hold>> = Mutex::new(None);

/// How long Ctrl+T/R/S must be held.
const HOLD_SECS: f32 = 1.0;

/// Each client tick: send a held Ctrl shortcut once it's been held long enough.
pub fn tick_hold(host: &dyn ClientHost) {
    let action = {
        let mut hold = HOLD.lock().unwrap();
        match hold.as_mut() {
            Some(h) if !h.fired && h.since.elapsed().as_secs_f32() >= HOLD_SECS => {
                h.fired = true;
                Some(h.action)
            }
            _ => None,
        }
    };
    if let Some(action) = action {
        send(host, action, 0, String::new());
    }
}

pub fn key_released(host: &dyn ClientHost, key: &str) -> bool {
    {
        let mut hold = HOLD.lock().unwrap();
        if hold.as_ref().is_some_and(|h| h.key == key || key.ends_with("control")) {
            *hold = None;
        }
    }
    let Some(code) = crate::computers::keys::code(key) else {
        return false;
    };
    if code == 256 {
        return false;
    }
    if addon_key(host, Key::Up { code }) {
        return true;
    }
    send(host, kind::KEY_UP, code, String::new());
    true
}

pub fn char_typed(host: &dyn ClientHost, c: char, modifiers: u32) -> bool {
    if modifiers & MOD_CONTROL != 0 {
        return true;
    }
    if addon_key(host, Key::Char(c)) {
        return true;
    }
    send(host, kind::CHAR, 0, c.to_string());
    true
}

pub fn closed(host: &dyn ClientHost) {
    send(host, kind::CLOSE, 0, String::new());
    let computer = TERMINAL.lock().unwrap().computer;
    if let Some(computer) = computer {
        for a in addon::all() {
            a.closed(computer);
        }
    }
    let mut t = TERMINAL.lock().unwrap();
    t.computer = None;
    t.frame = None;
    t.uploaded = None;
    t.in_menu = false;
}

// Monitors in the world -------------------------------------------------------------------------

/// The screens of the monitor groups near this player, by their top left block.
pub static MONITORS: Mutex<Vec<crate::computers::protocol::MonitorFrame>> = Mutex::new(Vec::new());

pub fn monitor_frame(frame: crate::computers::protocol::MonitorFrame) {
    let mut all = MONITORS.lock().unwrap();
    // A group that grew or split has a new top left block: drop every old screen on its blocks too.
    let members = group_of(&frame).map(|g| g.members()).unwrap_or_default();
    all.retain(|m| {
        if m.dimension != frame.dimension {
            return true;
        }
        let same_origin = m.origin.iter().map(|v| v.0).eq(frame.origin.iter().map(|v| v.0));
        let overlaps = group_of(m).is_some_and(|g| members.iter().any(|&p| g.cell_of(p).is_some()));
        !same_origin && !overlaps
    });
    all.push(frame);
}

fn group_of(m: &crate::computers::protocol::MonitorFrame) -> Option<crate::computers::monitor::Group> {
    let origin = [m.origin.first()?.0, m.origin.get(1)?.0, m.origin.get(2)?.0];
    let front = *crate::computers::server::DIRS.get(m.front.0 as usize)?;
    Some(crate::computers::monitor::Group { origin, w: m.width.0, h: m.height.0, front })
}

/// Lit as brightly as possible: a monitor glows, whatever the light around it.
const FULL_BRIGHT: u32 = 0xF0 | (0xF0 << 8);
const SPRITE: &str = "mainframe:block/white";

/// Draw monitor block `pos`'s part of its group's screen on its front face.
pub fn draw_monitor(host: &dyn ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, pos: [i32; 3]) {
    use crate::computers::monitor::{BORDER, CELL_H, CELL_W};
    let dimension = host.dimension();
    let all = MONITORS.lock().unwrap();
    let Some((group, (col, row))) = all
        .iter()
        .filter(|m| m.dimension == dimension)
        .filter_map(group_of)
        .find_map(|g| g.cell_of(pos).map(|c| (g, c)))
    else {
        return;
    };
    // Turn the pose so the screen faces +z; then x runs to the viewer's right and the face is z = 1.
    let degrees = match group.front {
        mod_api::Direction::South => 0.0,
        mod_api::Direction::East => 90.0,
        mod_api::Direction::North => 180.0,
        mod_api::Direction::West => 270.0,
        _ => return,
    };
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], degrees, [0.5, 0.5, 0.5]);
    draw.set_light(FULL_BRIGHT);
    // Not while an add-on is called: it may want the monitors too.
    drop(all);
    if crate::computers::addon::all().iter().any(|a| a.draw_monitor(host, draw, &group, (col, row))) {
        draw.pop();
        return;
    }
    let all = MONITORS.lock().unwrap();
    let Some(m) = all.iter().find(|m| m.dimension == dimension && group_of(m) == Some(group)) else {
        draw.pop();
        return;
    };
    let frame = &m.frame;
    let scale = f64::from(m.scale_halves.0.max(1)) / 2.0;
    let (cw, ch) = (CELL_W * scale, CELL_H * scale);
    // Layers in front of the face, each a little further out so none fight for the same depth: the
    // frame, then the cell backgrounds, then the characters.
    let z_frame = 1.0 + 0.002;
    let z_cells = z_frame + 0.001;
    let z_text = z_cells + 0.001;
    // This block covers [bx, bx + 1] x [by, by + 1] of the group's face, from its top left.
    let (bx, by) = (f64::from(col), f64::from(row));
    let quad = |draw: &mut dyn mod_api::BlockEntityDrawContext, x0: f64, y0: f64, x1: f64, y1: f64, z: f32, rgb: u32| {
        // Group coordinates to this block's face: x across, y down from the top.
        let (x0, x1) = ((x0 - bx).clamp(0.0, 1.0) as f32, (x1 - bx).clamp(0.0, 1.0) as f32);
        let (y0, y1) = ((y0 - by).clamp(0.0, 1.0) as f32, (y1 - by).clamp(0.0, 1.0) as f32);
        if x1 > x0 && y1 > y0 {
            let corners = [[x0, 1.0 - y0, z], [x0, 1.0 - y1, z], [x1, 1.0 - y1, z], [x1, 1.0 - y0, z]];
            draw.quad(SPRITE, corners, [0.0, 0.0, 16.0, 16.0], rgb & 0xFF_FFFF);
        }
    };
    // The frame around the screen, then each cell's background.
    quad(draw, bx, by, bx + 1.0, by + 1.0, z_frame, 0x11_1111);
    let palette = |hex: u8| -> u32 {
        let i = match hex {
            b'0'..=b'9' => hex - b'0',
            b'a'..=b'f' => hex - b'a' + 10,
            _ => 15,
        } as usize;
        frame.palette.get(i).map_or(0x11_1111, |c| c.0 as u32)
    };
    for (y, bg) in frame.bg.iter().enumerate() {
        let cy = BORDER + y as f64 * ch;
        if cy + ch < by || cy > by + 1.0 {
            continue;
        }
        for (x, c) in bg.bytes().enumerate() {
            let cx = BORDER + x as f64 * cw;
            if cx + cw < bx || cx > bx + 1.0 {
                continue;
            }
            quad(draw, cx, cy, cx + cw, cy + ch, z_cells, palette(c));
        }
    }
    // Characters: drawn by the block their cell starts in, in font pixels (6 to a cell).
    let px = (cw / 6.0) as f32;
    for (y, (text, fg)) in frame.text.iter().zip(&frame.fg).enumerate() {
        let cy = BORDER + y as f64 * ch;
        for (x, (c, f)) in text.chars().zip(fg.bytes()).enumerate() {
            let cx = BORDER + x as f64 * cw;
            if c == ' ' || cx < bx || cx >= bx + 1.0 || cy < by || cy >= by + 1.0 {
                continue;
            }
            let t = mod_api::Text::literal(c.to_string());
            let width = draw.text_width(&t).unwrap_or(5.0);
            draw.push();
            draw.translate([(cx - bx) as f32, (1.0 - (cy - by)) as f32, z_text]);
            draw.scale([px, -px, px]);
            let _ = draw.text(&t, [(6.0 - width) / 2.0, 1.0], palette(f), true, None);
            draw.pop();
        }
    }
    draw.pop();
}

// Turtles in the world --------------------------------------------------------------------------

/// A turtle near this player, and how it goes from where it was seen to where its latest view says.
pub struct Shown {
    view: crate::computers::protocol::TurtleView,
    since: Instant,
    /// How long it takes to get there, in seconds.
    takes: f32,
    /// Where it was seen when the view arrived, from its new block, and how far it had to turn, in degrees.
    start: [f32; 3],
    turn: f32,
    /// The block it came from. Its view arrives before the blocks change (some 40 ms on this computer), so for some frames that one draws it.
    was: Option<[i32; 3]>,
    /// The block that drew it this frame.
    drawn: Option<[i32; 3]>,
}

impl Shown {
    fn pos(&self) -> [i32; 3] {
        std::array::from_fn(|i| self.view.pos.get(i).map_or(0, |c| c.0))
    }
    fn facing(&self) -> mod_api::Direction {
        crate::computers::server::DIRS.get(self.view.facing.0 as usize).copied().unwrap_or(mod_api::Direction::South)
    }
    /// What is left of its way, 1 to 0, at an even pace: one move goes on into the next.
    fn left(&self, now: Instant) -> f32 {
        if self.takes <= 0.0 { 0.0 } else { (1.0 - now.duration_since(self.since).as_secs_f32() / self.takes).clamp(0.0, 1.0) }
    }

    /// The turtle once `view` arrives, going on from where `before` shows it.
    fn next(before: Option<Shown>, view: crate::computers::protocol::TurtleView, now: Instant) -> Shown {
        let takes = view.ticks.0.max(0) as f32 / 20.0;
        let mut new = Shown { view, since: now, takes, start: [0.0; 3], turn: 0.0, was: None, drawn: None };
        let Some(old) = before.filter(|old| old.view.dimension == new.view.dimension) else { return new };
        let (at, to, left) = (old.pos(), new.pos(), old.left(now));
        let start: [f32; 3] = std::array::from_fn(|i| (at[i] - to[i]) as f32 + old.start[i] * left);
        // Further than it goes by itself: it was carried, or this client missed something.
        if start.iter().any(|d| d.abs() > 3.0) {
            return new;
        }
        new.start = start;
        new.turn = (yaw(old.facing()) + old.turn * left - yaw(new.facing()) + 540.0).rem_euclid(360.0) - 180.0;
        new.was = if at == to { old.was } else { Some(at) };
        new.drawn = old.drawn;
        // Only its tools changed: it finishes what it was doing.
        if new.takes == 0.0 {
            new.takes = old.takes * left;
        }
        new
    }
}

/// Each turtle near this player.
static TURTLES: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

pub fn turtle_view(view: crate::computers::protocol::TurtleView) {
    let mut all = TURTLES.lock().unwrap();
    let before = all.iter().position(|s| s.view.computer.0 == view.computer.0).map(|i| all.swap_remove(i));
    all.push(Shown::next(before, view, Instant::now()));
}

/// A new frame: no block has drawn its turtle yet.
pub fn turtles_frame() {
    TURTLES.lock().unwrap().iter_mut().for_each(|s| s.drawn = None);
}

/// The yaw that turns a south-facing model to face `d` (as the monitor renderer turns its face).
fn yaw(d: mod_api::Direction) -> f32 {
    match d {
        mod_api::Direction::East => 90.0,
        mod_api::Direction::North => 180.0,
        mod_api::Direction::West => 270.0,
        _ => 0.0,
    }
}

/// Draw the turtle of the block at `pos`, or the one that just left it: its model where it is on its way, and its tools on its
/// sides. False when this client has no view of it yet.
pub fn draw_turtle(host: &dyn ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, pos: [i32; 3]) -> bool {
    let mut all = TURTLES.lock().unwrap();
    let here = |s: &Shown| s.view.dimension == host.dimension();
    let found = all.iter().position(|s| here(s) && s.pos() == pos).or_else(|| all.iter().position(|s| here(s) && s.was == Some(pos)));
    let Some(shown) = found.map(|i| &mut all[i]) else { return false };
    // Once a frame, though a frame may ask the same block again (for shadows).
    if shown.drawn.is_some_and(|by| by != pos) {
        return true;
    }
    let Some(block) = host.block_key(crate::computers::TURTLE) else { return false };
    shown.drawn = Some(pos);
    let (view, facing, at) = (&shown.view, shown.facing(), shown.pos());
    let left = shown.left(Instant::now());
    draw.push();
    draw.translate(std::array::from_fn(|i| (at[i] - pos[i]) as f32 + shown.start[i] * left));
    let turn = shown.turn * left;
    // The model in the south-facing frame, turned to face its way (and back through the turn).
    draw.rotate_about([0.0, 1.0, 0.0], yaw(facing) + turn, [0.5, 0.5, 0.5]);
    draw.block(block, &[("facing", "south")]);
    // Its tools: a turtle facing +z has its left at +x.
    for (item, x, spin) in [(&view.left, 1.02_f32, 90.0_f32), (&view.right, -0.02, -90.0)] {
        if item.is_empty() {
            continue;
        }
        let Some(key) = mod_api::Identifier::parse(item).ok().and_then(|id| host.item_key(&id)) else { continue };
        draw.push();
        draw.translate([x, 0.45, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], spin, [0.0, 0.0, 0.0]);
        draw.scale([0.6, 0.6, 0.6]);
        draw.item(&mod_api::ItemStack::of(key), mod_api::ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    draw.pop();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turtle_goes_on_from_where_it_is_seen() {
        use std::time::Duration;
        let n = mod_api::VarInt;
        let view = |x: i32, facing: i32, ticks: i32| crate::computers::protocol::TurtleView {
            computer: n(1), dimension: "d".into(), pos: vec![n(x), n(0), n(0)], facing: n(facing), left: "".into(), right: "".into(), ticks: n(ticks),
        };
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let at = |s: &Shown, ms| s.pos()[0] as f32 + s.start[0] * s.left(after(ms));
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
        let one = Shown::next(None, view(0, 5, 0), start);
        near(at(&one, 0), 0.0);
        let one = Shown::next(Some(one), view(1, 5, 8), after(0));
        assert_eq!(one.was, Some([0, 0, 0]));
        near(at(&one, 200), 0.5);
        // The next move comes a little early: no jump.
        let one = Shown::next(Some(one), view(2, 5, 8), after(380));
        near(at(&one, 380), 0.95);
        near(at(&one, 780), 2.0);
        // A new tool halfway doesn't stop it.
        let one = Shown::next(Some(one), view(2, 5, 0), after(580));
        near(at(&one, 580), 1.475);
        near(at(&one, 780), 2.0);
        // Carried away: it doesn't fly there.
        near(at(&Shown::next(Some(one), view(90, 5, 8), after(900)), 900), 90.0);
    }

    #[test]
    fn the_mouse_hits_cells_from_one() {
        let hit = |m| mouse_input(m, [10.0, 20.0], [51, 19]);
        assert_eq!(hit(Mouse::Down { at: [10.0, 20.0], button: 0 }), Some((kind::MOUSE_CLICK, 1, 1, 1)));
        assert_eq!(hit(Mouse::Down { at: [16.0, 29.0], button: 1 }), Some((kind::MOUSE_CLICK, 2, 2, 2)));
        assert_eq!(hit(Mouse::Down { at: [9.0, 20.0], button: 0 }), None);
        assert_eq!(hit(Mouse::Drag { at: [0.0, 999.0], button: 0 }), Some((kind::MOUSE_DRAG, 1, 1, 19)));
        assert_eq!(hit(Mouse::Up { at: [999.0, 0.0], button: 2 }), Some((kind::MOUSE_UP, 3, 51, 1)));
        assert_eq!(hit(Mouse::Scroll { at: [10.0, 20.0], by: 1.0 }), Some((kind::MOUSE_SCROLL, -1, 1, 1)));
        assert_eq!(hit(Mouse::Scroll { at: [10.0, 20.0], by: 0.0 }), None);
    }
}
