//! The client half: the terminal screen. It draws the last frame the server sent and sends the
//! player's keys back.

use std::sync::Mutex;
use std::time::Instant;

use mod_api::{ClientHost, DrawContext, VarInt};

use crate::protocol::{kind, Frame, Input};

/// The mod screen's id.
pub const SCREEN: &str = "wasmcraft";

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
    pub uploaded: Option<crate::protocol::Graphics>,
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
fn shown_size(image: &crate::protocol::Graphics) -> Option<[f32; 2]> {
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

/// Draw the terminal centred on the screen.
pub fn draw(draw: &mut dyn DrawContext) {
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
    OUTBOX.lock().unwrap().push(Input {
        computer: VarInt(computer as i32),
        kind: VarInt(kind),
        code: VarInt(code),
        text,
    });
}

/// A key press on the terminal. Returns whether it was used (Escape isn't: it closes the screen).
pub fn key_pressed(host: &dyn ClientHost, key: &str, repeat: bool, modifiers: u32) -> bool {
    let Some(code) = crate::keys::code(key) else {
        return false;
    };
    if code == 256 {
        return false;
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
                    send(host, kind::PASTE, 0, text);
                }
                return true;
            }
            _ => {}
        }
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
    let Some(code) = crate::keys::code(key) else {
        return false;
    };
    if code == 256 {
        return false;
    }
    send(host, kind::KEY_UP, code, String::new());
    true
}

pub fn char_typed(host: &dyn ClientHost, c: char, modifiers: u32) -> bool {
    if modifiers & MOD_CONTROL != 0 {
        return true;
    }
    send(host, kind::CHAR, 0, c.to_string());
    true
}

pub fn closed(host: &dyn ClientHost) {
    send(host, kind::CLOSE, 0, String::new());
    let mut t = TERMINAL.lock().unwrap();
    t.computer = None;
    t.frame = None;
    t.uploaded = None;
    t.in_menu = false;
}

// Monitors in the world -------------------------------------------------------------------------

/// The screens of the monitor groups near this player, by their top left block.
pub static MONITORS: Mutex<Vec<crate::protocol::MonitorFrame>> = Mutex::new(Vec::new());

pub fn monitor_frame(frame: crate::protocol::MonitorFrame) {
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

fn group_of(m: &crate::protocol::MonitorFrame) -> Option<crate::monitor::Group> {
    let origin = [m.origin.first()?.0, m.origin.get(1)?.0, m.origin.get(2)?.0];
    let front = *crate::server::DIRS.get(m.front.0 as usize)?;
    Some(crate::monitor::Group { origin, w: m.width.0, h: m.height.0, front })
}

/// Lit as brightly as possible: a monitor glows, whatever the light around it.
const FULL_BRIGHT: u32 = 0xF0 | (0xF0 << 8);
const SPRITE: &str = "wasmcraft:block/white";

/// Draw monitor block `pos`'s part of its group's screen on its front face.
pub fn draw_monitor(dimension: &str, draw: &mut dyn mod_api::BlockEntityDrawContext, pos: [i32; 3]) {
    use crate::monitor::{BORDER, CELL_H, CELL_W};
    let all = MONITORS.lock().unwrap();
    let Some((m, group, (col, row))) = all
        .iter()
        .filter(|m| m.dimension == dimension)
        .filter_map(|m| group_of(m).map(|g| (m, g)))
        .find_map(|(m, g)| g.cell_of(pos).map(|c| (m, g, c)))
    else {
        return;
    };
    let frame = &m.frame;
    let scale = f64::from(m.scale_halves.0.max(1)) / 2.0;
    let (cw, ch) = (CELL_W * scale, CELL_H * scale);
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

/// How long a turtle's move or turn takes to animate (8 ticks, as in CC).
const ANIM_SECS: f32 = 0.4;

/// Each turtle near this player, by computer ID, with when its latest view arrived.
pub static TURTLES: Mutex<Vec<(crate::protocol::TurtleView, Instant)>> = Mutex::new(Vec::new());

pub fn turtle_view(view: crate::protocol::TurtleView) {
    let mut all = TURTLES.lock().unwrap();
    all.retain(|(v, _)| v.computer.0 != view.computer.0);
    all.push((view, Instant::now()));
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

/// Draw the turtle at `pos`: its model, sliding from where it moved from and turning through its
/// turn, and its tools on its sides. False when this client has no view of it yet.
pub fn draw_turtle(host: &dyn ClientHost, draw: &mut dyn mod_api::BlockEntityDrawContext, pos: [i32; 3]) -> bool {
    let all = TURTLES.lock().unwrap();
    let Some((view, since)) = all.iter().find(|(v, _)| {
        v.dimension == host.dimension() && v.pos.iter().map(|c| c.0).eq(pos)
    }) else {
        return false;
    };
    let Some(block) = host.block_key(crate::TURTLE) else { return false };
    let dirs = &crate::server::DIRS;
    let facing = dirs.get(view.facing.0 as usize).copied().unwrap_or(mod_api::Direction::South);
    // Ease out over the animation.
    let t = (since.elapsed().as_secs_f32() / ANIM_SECS).clamp(0.0, 1.0);
    let left = 1.0 - (1.0 - (1.0 - t) * (1.0 - t));
    draw.push();
    if view.from.len() == 3 {
        draw.translate([view.from[0].0 as f32 * left, view.from[1].0 as f32 * left, view.from[2].0 as f32 * left]);
    }
    let mut turn = 0.0;
    if let Some(was) = dirs.get(view.turned_from.0.max(0) as usize).filter(|_| view.turned_from.0 >= 0) {
        let mut d = yaw(*was) - yaw(facing);
        if d > 180.0 {
            d -= 360.0;
        }
        if d < -180.0 {
            d += 360.0;
        }
        turn = d * left;
    }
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
