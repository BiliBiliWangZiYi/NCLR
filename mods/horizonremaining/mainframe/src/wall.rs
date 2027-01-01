//! A computer's desktop on the monitor that touches it, for everybody near.
//!
//! The server (`Walls`) says which monitor shows which computer, and who is near enough to get its desktop. The client keeps a desktop
//! for each (`client::Ui`, the same as a computer's screen has) and draws it in the world: a [`Record`] takes the drawing down, works out
//! what lies over what, and each block of the monitor draws its part.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mod_api::{BlockEntityDrawContext, Camera, ClientHost, CursorShape, Direction, DrawContext, GuiClipRefusal, GuiVertex, Identifier, ItemDisplayContext, ItemKey, ItemStack, PayloadCodec, Text, VarInt};
use crate::computers::addon::{Computer, Group};

use crate::client::Ui;
use crate::desk::{Act, Update};
use crate::ground::Tiles;

/// The smallest screen a monitor is, in pixels, however small it is in the world: windows are sized for a player's.
const LEAST: [f32; 2] = [427.0, 240.0];
/// The dark rim around it, in blocks.
const RIM: f32 = 1.0 / 16.0;
/// How far apart things that lie over each other are, in blocks.
const STEP: f32 = 0.001;
/// It's drawn again this often, for what moves by itself and the pointer.
const AGAIN: Duration = Duration::from_millis(50);
/// From here a player's pointer shows on it, in blocks.
const REACH: f64 = 5.5;
const WHITE: &str = "mainframe:block/white";

/// The monitors around a player that show a desktop: all of them.
#[derive(PayloadCodec, Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub all: Vec<Wall>,
}

#[derive(PayloadCodec, Clone, Debug, Default, PartialEq)]
pub struct Wall {
    pub dimension: String,
    /// Its top left block.
    pub x: VarInt,
    pub y: VarInt,
    pub z: VarInt,
    pub computer: VarInt,
}

impl Wall {
    fn is(&self, dimension: &str, origin: [i32; 3]) -> bool {
        self.dimension == dimension && [self.x.0, self.y.0, self.z.0] == origin
    }
}

/// A player touched a monitor, so far right and down of its corner, in thousandths of a block.
#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Touch {
    pub wall: Wall,
    pub right: VarInt,
    pub down: VarInt,
}

// The server ---------------------------------------------------------------------------------------------

/// The first computer that `shows` its desktop on each monitor.
pub fn find(monitors: &[(&'static str, Group)], computers: &[Computer], shows: impl Fn(u32) -> bool) -> Vec<Wall> {
    let touches = |c: &Computer, dimension: &str, g: &Group| c.dimension == dimension && c.peripherals.iter().filter_map(|p| p.pos).any(|p| g.cell_of(p).is_some());
    let mut all: Vec<Wall> = monitors
        .iter()
        .filter_map(|(dimension, g)| {
            let computer = computers.iter().filter(|c| c.on && touches(c, dimension, g) && shows(c.id)).map(|c| c.id).min()?;
            let [x, y, z] = g.origin.map(VarInt);
            Some(Wall { dimension: dimension.to_string(), x, y, z, computer: VarInt(computer as i32) })
        })
        .collect();
    all.sort_by_key(|w| (w.dimension.clone(), w.x.0, w.y.0, w.z.0));
    all
}

/// Whether one of its peripherals is a monitor.
pub fn has_monitor(c: &Computer) -> bool {
    c.peripherals.iter().any(|p| p.kind == "monitor" && p.pos.is_some())
}

/// Bits of `Update::to`: the player's screen, and the monitors around them.
pub const SCREEN: i32 = 1;
pub const WALL: i32 = 2;

#[derive(Default)]
pub struct Walls {
    pub all: Vec<Wall>,
    /// What each player was told.
    told: HashMap<u128, Shown>,
    /// Who sees which computer, and where.
    sees: HashMap<(u128, u32), i32>,
}

pub static WALLS: Mutex<Option<Walls>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut Walls) -> R) -> R {
    f(WALLS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

impl Walls {
    /// What to tell the players that see other monitors than before. `near` has every player.
    pub fn tell(&mut self, near: &[(u128, Vec<Wall>)]) -> Vec<(u128, Shown)> {
        self.told.retain(|player, _| near.iter().any(|(p, _)| p == player));
        let mut news = Vec::new();
        for (player, walls) in near {
            let shown = Shown { all: walls.clone() };
            if self.told.get(player).is_none_or(|t| *t != shown) && !(shown.all.is_empty() && !self.told.contains_key(player)) {
                self.told.insert(*player, shown.clone());
                news.push((*player, shown));
            }
        }
        news
    }

    /// Every (player, computer) that gets its desktop, given those with its screen open, and those of them that need all of it again.
    pub fn viewers(&mut self, screens: &[(u128, u32)]) -> (Vec<(u128, u32)>, Vec<(u128, u32)>) {
        let mut sees: HashMap<(u128, u32), i32> = HashMap::new();
        for key in screens {
            *sees.entry(*key).or_default() |= SCREEN;
        }
        for (player, shown) in &self.told {
            for w in &shown.all {
                *sees.entry((*player, w.computer.0 as u32)).or_default() |= WALL;
            }
        }
        let fresh = sees.iter().filter(|(key, to)| self.sees.get(key).is_some_and(|had| *to & !had != 0)).map(|(key, _)| *key).collect();
        let mut all: Vec<_> = sees.keys().copied().collect();
        all.sort_unstable();
        self.sees = sees;
        (all, fresh)
    }

    /// Where an update goes. What a program copied, or a screen to close, is only for who has it open.
    pub fn address(&self, player: u128, update: &mut Update) {
        let to = self.sees.get(&(player, update.computer.0 as u32)).copied().unwrap_or(SCREEN);
        update.to = VarInt(to);
        if to & SCREEN == 0 {
            update.copied = None;
            update.leave = VarInt(0);
        }
    }

    /// Whether this player is near a monitor that shows that computer.
    pub fn near(&self, player: u128, computer: u32) -> bool {
        self.told.get(&player).is_some_and(|s| s.all.iter().any(|w| w.computer.0 as u32 == computer))
    }

    pub fn at(&self, dimension: &str, origin: [i32; 3]) -> Option<&Wall> {
        self.all.iter().find(|w| w.is(dimension, origin))
    }
}

// The client ---------------------------------------------------------------------------------------------

struct Drawn {
    wall: Wall,
    ui: Ui,
    size: [f32; 2],
    /// Pixels a block.
    dots: f32,
    ops: Vec<Op>,
    /// What each of its blocks draws, by column and row.
    parts: HashMap<(i32, i32), Vec<usize>>,
    at: Option<Instant>,
}

static DRAWN: Mutex<Vec<Drawn>> = Mutex::new(Vec::new());

fn drawn() -> std::sync::MutexGuard<'static, Vec<Drawn>> {
    DRAWN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn shown(news: Shown) {
    let mut all = drawn();
    all.retain(|d| news.all.contains(&d.wall));
    for (n, wall) in news.all.into_iter().enumerate() {
        if !all.iter().any(|d| d.wall == wall) {
            let ui = Ui::on_wall(wall.computer.0 as u32, format!("mainframe:wall_{}_{}_{}_{}", n, wall.x.0, wall.y.0, wall.z.0).replace('-', "m"));
            all.push(Drawn { wall, ui, size: [0.0; 2], dots: 1.0, ops: Vec::new(), parts: HashMap::new(), at: None });
        }
    }
}

pub fn receive(update: &Update) {
    for d in drawn().iter_mut().filter(|d| d.wall.computer == update.computer) {
        d.ui.receive(update.clone());
        d.at = None;
    }
}

pub fn receive_tiles(tiles: &Tiles) {
    for d in drawn().iter_mut().filter(|d| d.wall.computer == tiles.computer) {
        d.ui.receive_tiles(tiles.clone());
    }
}

/// Once a client tick.
pub fn prepare(host: &mut dyn ClientHost) {
    let mut all = drawn();
    if host.local_player().is_none() {
        all.clear();
    }
    for d in all.iter_mut() {
        d.ui.prepare(host);
    }
}

pub fn touched(touch: &Touch) {
    if let Some(d) = drawn().iter_mut().find(|d| d.wall == touch.wall && d.size[0] > 0.0) {
        let at = [touch.right.0, touch.down.0].map(|v| (v as f32 / 1000.0 - RIM) * d.dots);
        d.ui.touch([at[0].clamp(0.0, d.size[0] - 1.0), at[1].clamp(0.0, d.size[1] - 1.0)]);
        d.at = None;
    }
}

/// What the touches did, for each computer.
pub fn take_acts() -> Vec<(u32, Vec<Act>)> {
    drawn().iter_mut().filter_map(|d| Some((d.wall.computer.0 as u32, d.ui.take_wall_acts()?))).collect()
}

/// A monitor's size in pixels, and how many a block has.
fn measure(w: i32, h: i32) -> ([f32; 2], f32) {
    let room = [w, h].map(|n| n as f32 - 2.0 * RIM);
    let dots = (LEAST[0] / room[0]).max(LEAST[1] / room[1]);
    (room.map(|n| (n * dots).floor()), dots)
}

/// Where the player points on a monitor, in blocks from its top left corner.
fn pointed(eye: [f64; 3], yaw: f32, pitch: f32, g: &Group) -> Option<[f64; 2]> {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let way = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let o = g.origin.map(f64::from);
    // The axis it looks along, where its face is, and which way.
    let (axis, face, sign) = match g.front {
        Direction::North => (2, o[2], -1.0),
        Direction::South => (2, o[2] + 1.0, 1.0),
        Direction::East => (0, o[0] + 1.0, 1.0),
        Direction::West => (0, o[0], -1.0),
        _ => return None,
    };
    let far = (face - eye[axis]) / way[axis];
    if way[axis] * sign >= 0.0 || !(0.0..REACH).contains(&far) {
        return None;
    }
    let p: [f64; 3] = std::array::from_fn(|i| eye[i] + way[i] * far);
    let right = match g.front {
        Direction::North => o[0] + 1.0 - p[0],
        Direction::South => p[0] - o[0],
        Direction::East => o[2] + 1.0 - p[2],
        _ => p[2] - o[2],
    };
    let down = o[1] + 1.0 - p[1];
    (right >= 0.0 && down >= 0.0 && right < f64::from(g.w) && down < f64::from(g.h)).then_some([right, down])
}

/// Draw a monitor's block, if it shows a desktop.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, g: &Group, cell: (i32, i32)) -> bool {
    let mut all = drawn();
    let dimension = host.dimension();
    let Some(d) = all.iter_mut().find(|d| d.wall.is(dimension, g.origin)) else { return false };
    let (size, dots) = measure(g.w, g.h);
    if d.at.is_none_or(|at| at.elapsed() > AGAIN) || d.size != size {
        (d.size, d.dots, d.at) = (size, dots, Some(Instant::now()));
        let you: Option<Camera> = host.camera().filter(|c| c.dimension == dimension);
        let mouse = you.and_then(|c| pointed(c.position, c.yaw, c.pitch, g)).map(|at| at.map(|v| (v as f32 - RIM) * dots));
        let mut record = Record::new(size, draw);
        if !d.ui.paint(host, &mut record, size, mouse) {
            d.ops.clear();
            return false;
        }
        if let Some(at) = mouse {
            pointer(&mut record, at);
        }
        d.ops = record.finish();
        d.parts.clear();
        for (n, op) in d.ops.iter().enumerate() {
            let [x0, y0, x1, y1] = op.seen.map(|v| v / dots + RIM);
            // Text and items belong to the block they start in.
            let (x1, y1) = if op.whole() { (x0, y0) } else { (x1 - 0.0001, y1 - 0.0001) };
            for row in y0.floor() as i32..=y1.floor() as i32 {
                for col in x0.floor() as i32..=x1.floor() as i32 {
                    d.parts.entry((col, row)).or_default().push(n);
                }
            }
        }
    }
    if d.ops.is_empty() {
        return false;
    }
    let corner = [cell.0 as f32, cell.1 as f32];
    draw.unlit(true);
    face(draw, WHITE, [0.0, 0.0, 1.0, 1.0], 1.0 + STEP, [0.0, 0.0, 16.0, 16.0], 0x12_1618);
    for op in d.parts.get(&cell).into_iter().flatten().map(|n| &d.ops[*n]) {
        op.draw(host, draw, corner, dots);
    }
    draw.unlit(false);
    true
}

/// An arrow where the player points.
fn pointer(draw: &mut dyn DrawContext, [x, y]: [f32; 2]) {
    let [x, y] = [x.floor(), y.floor()];
    for n in 0..9 {
        let wide = if n < 7 { n as f32 + 1.0 } else { 9.0 - n as f32 };
        draw.fill([x - 1.0, y + n as f32 - 1.0, wide + 2.0, 3.0], 0xFF12_1618);
    }
    for n in 0..9 {
        let wide = if n < 7 { n as f32 + 1.0 } else { 9.0 - n as f32 };
        draw.fill([x, y + n as f32, wide, 1.0], 0xFFFF_FFFF);
    }
}

/// A rectangle of a block's face, [left, top, right, bottom] from its top left corner, in blocks.
fn face(draw: &mut dyn BlockEntityDrawContext, sprite: &str, [x0, y0, x1, y1]: [f32; 4], z: f32, uv: [f32; 4], tint: u32) {
    draw.quad(sprite, [[x0, 1.0 - y0, z], [x0, 1.0 - y1, z], [x1, 1.0 - y1, z], [x1, 1.0 - y0, z]], uv, tint & 0xFF_FFFF);
}

#[derive(Clone, Debug)]
enum What {
    Fill(u32),
    /// Its texture, the part of it in sixteenths, and a tint.
    Sprite(String, [f32; 4], u32),
    /// A texture made here, whole.
    Texture(String),
    Text(String, u32),
    Item(ItemStack),
    Triangle([[f32; 2]; 3], u32),
}

#[derive(Clone, Debug)]
struct Op {
    what: What,
    /// Its rectangle, and what is left of it after clipping: [left, top, right, bottom] in pixels.
    rect: [f32; 4],
    seen: [f32; 4],
    layer: u8,
}

impl Op {
    fn whole(&self) -> bool {
        matches!(self.what, What::Text(..) | What::Item(_) | What::Triangle(..))
    }

    /// The part in the block whose top left corner is `corner`.
    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, corner: [f32; 2], dots: f32) {
        let z = 1.0 + STEP * (2.0 + f32::from(self.layer));
        let place = |x: f32, y: f32| [x / dots + RIM - corner[0], y / dots + RIM - corner[1]];
        let [x0, y0] = place(self.seen[0], self.seen[1]).map(|v| v.max(0.0));
        let [x1, y1] = place(self.seen[2], self.seen[3]).map(|v| v.min(1.0));
        // How far along the whole rectangle this part goes, 0 to 1.
        let part = || {
            let ([l, t], [r, b]) = (place(self.rect[0], self.rect[1]), place(self.rect[2], self.rect[3]));
            [(x0 - l) / (r - l), (y0 - t) / (b - t), (x1 - l) / (r - l), (y1 - t) / (b - t)]
        };
        match &self.what {
            What::Fill(_) | What::Sprite(..) | What::Texture(_) if x1 <= x0 || y1 <= y0 => {}
            What::Fill(colour) => face(draw, WHITE, [x0, y0, x1, y1], z, [0.0, 0.0, 16.0, 16.0], *colour),
            What::Sprite(name, uv, tint) => {
                let p = part();
                let [w, h] = [uv[2] - uv[0], uv[3] - uv[1]];
                face(draw, name, [x0, y0, x1, y1], z, [uv[0] + p[0] * w, uv[1] + p[1] * h, uv[0] + p[2] * w, uv[1] + p[3] * h], *tint);
            }
            What::Texture(name) => {
                let [u0, v0, u1, v1] = part();
                let corners = [[x0, 1.0 - y0, z], [x0, 1.0 - y1, z], [x1, 1.0 - y1, z], [x1, 1.0 - y0, z]];
                let _ = host;
                let _ = draw.quad(name, corners, [u0, v0, u1, v1], 0xFF_FFFF);
            }
            What::Text(text, colour) => {
                let [x, y] = place(self.rect[0], self.rect[1]);
                draw.push();
                draw.translate([x, 1.0 - y, z]);
                draw.scale([1.0 / dots, -1.0 / dots, 1.0 / dots]);
                let _ = draw.text(&Text::literal(text.clone()), [0.0, 0.0], colour & 0xFF_FFFF, true, None);
                draw.pop();
            }
            What::Item(stack) => {
                let [x, y] = place((self.rect[0] + self.rect[2]) / 2.0, (self.rect[1] + self.rect[3]) / 2.0);
                let size = (self.rect[2] - self.rect[0]) / dots;
                draw.push();
                draw.translate([x, 1.0 - y, z]);
                draw.scale([size, size, 0.005]);
                draw.item(stack, ItemDisplayContext::Gui, None, 0);
                draw.pop();
            }
            What::Triangle(points, colour) => {
                let [a, b, c] = points.map(|[x, y]| {
                    let [x, y] = place(x, y);
                    [x, 1.0 - y, z]
                });
                let left = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0;
                draw.quad(WHITE, if left { [a, b, c, c] } else { [a, c, b, b] }, [0.0, 0.0, 16.0, 16.0], colour & 0xFF_FFFF);
            }
        }
    }
}

/// A drawing on a screen, taken down to be drawn in the world.
pub struct Record<'a> {
    size: [f32; 2],
    ops: Vec<Op>,
    clips: Vec<[f32; 4]>,
    /// What knows how wide text is.
    font: &'a dyn BlockEntityDrawContext,
    widths: RefCell<HashMap<char, f32>>,
}

fn meet(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

fn mix(over: u32, under: u32) -> u32 {
    let alpha = over >> 24;
    let one = |shift: u32| (((over >> shift & 255) * alpha + (under >> shift & 255) * (255 - alpha)) / 255) << shift;
    0xFF00_0000 | one(16) | one(8) | one(0)
}

impl<'a> Record<'a> {
    fn new(size: [f32; 2], font: &'a dyn BlockEntityDrawContext) -> Self {
        Record { size, ops: Vec::new(), clips: Vec::new(), font, widths: RefCell::default() }
    }

    fn add(&mut self, what: What, [x, y, w, h]: [f32; 4]) {
        let rect = [x, y, x + w, y + h];
        let mut seen = meet(rect, [0.0, 0.0, self.size[0], self.size[1]]);
        if let Some(clip) = self.clips.last() {
            seen = meet(seen, *clip);
        }
        let op = Op { what, rect, seen, layer: 0 };
        // What can't be cut is left out when its middle would be.
        let middle = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
        let cut = op.whole() && !(middle[0] >= seen[0] && middle[0] <= seen[2] && middle[1] >= seen[1] && middle[1] <= seen[3]);
        if seen[2] > seen[0] && seen[3] > seen[1] && !cut {
            self.ops.push(op);
        }
    }

    /// The pixels a rectangle touches, as rows of the grid.
    fn cells(&self, [x0, y0, x1, y1]: [f32; 4]) -> impl Iterator<Item = std::ops::Range<usize>> + use<> {
        let wide = self.size[0] as usize;
        let (left, right) = (x0.floor() as usize, (x1.ceil() as usize).min(wide));
        (y0.floor() as usize..(y1.ceil() as usize).min(self.size[1] as usize)).map(move |y| y * wide + left..y * wide + right)
    }

    /// What can be seen, each over all it covers and no further out than it must.
    fn finish(mut self) -> Vec<Op> {
        let pixels = self.size[0] as usize * self.size[1] as usize;
        let ops = std::mem::take(&mut self.ops);
        let mut hidden = vec![false; pixels];
        let mut left: Vec<Op> = Vec::with_capacity(ops.len());
        for op in ops.into_iter().rev() {
            if self.cells(op.seen).all(|row| hidden[row].iter().all(|h| *h)) {
                continue;
            }
            if matches!(op.what, What::Fill(_)) && op.seen.iter().all(|v| v.fract() == 0.0) {
                self.cells(op.seen).for_each(|row| hidden[row].fill(true));
            }
            left.push(op);
        }
        left.reverse();
        let mut top = vec![0u8; pixels];
        for op in &mut left {
            let under = self.cells(op.seen).filter_map(|row| top[row].iter().max().copied()).max().unwrap_or(0);
            op.layer = under.saturating_add(1);
            self.cells(op.seen).for_each(|row| top[row].fill(op.layer));
        }
        left
    }
}

impl DrawContext for Record<'_> {
    fn size(&self) -> [f32; 2] {
        self.size
    }
    fn fill(&mut self, r: [f32; 4], argb: u32) {
        match argb >> 24 {
            0 => {}
            255 => self.add(What::Fill(argb), r),
            _ => {
                // Nothing here is seen through: mix it with the colour under it. Over a picture, only its outline.
                let middle = [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
                let under = self.ops.iter().rev().find(|o| middle[0] >= o.seen[0] && middle[0] < o.seen[2] && middle[1] >= o.seen[1] && middle[1] < o.seen[3]);
                match under.map(|o| &o.what) {
                    Some(What::Fill(colour)) => self.add(What::Fill(mix(argb, *colour)), r),
                    _ => {
                        let colour = What::Fill(argb | 0xFF00_0000);
                        for side in [[r[0], r[1], r[2], 1.0], [r[0], r[1] + r[3] - 1.0, r[2], 1.0], [r[0], r[1] + 1.0, 1.0, r[3] - 2.0], [r[0] + r[2] - 1.0, r[1] + 1.0, 1.0, r[3] - 2.0]] {
                            self.add(colour.clone(), side);
                        }
                    }
                }
            }
        }
    }
    fn fill_gradient(&mut self, [x, y, w, h]: [f32; 4], top: u32, bottom: u32) {
        let steps = h.clamp(1.0, 12.0).floor();
        for n in 0..steps as i32 {
            let [from, to] = [n as f32, n as f32 + 1.0].map(|v| (h * v / steps).floor());
            let part = (n as f32 / (steps - 1.0).max(1.0) * 255.0) as u32;
            self.fill([x, y + from, w, to - from], mix(bottom & 0xFF_FFFF | part << 24, top) & 0xFF_FFFF | top & 0xFF00_0000);
        }
    }
    fn triangles(&mut self, triangles: &[[GuiVertex; 3]]) {
        for t in triangles {
            let points = t.each_ref().map(|v| v.pos);
            let least = |i: usize| points.iter().map(|p| p[i]).fold(f32::MAX, f32::min);
            let most = |i: usize| points.iter().map(|p| p[i]).fold(f32::MIN, f32::max);
            self.add(What::Triangle(points, t[0].argb), [least(0), least(1), most(0) - least(0), most(1) - least(1)]);
        }
    }
    fn sprite(&mut self, name: &str, src: [f32; 4], dst: [f32; 4], tint: Option<u32>) -> bool {
        let Some(ours) = name.strip_prefix("mainframe:") else { return false };
        if ours.starts_with("wall_") {
            self.add(What::Texture(name.to_string()), dst);
            return true;
        }
        let Some((_, w, h)) = crate::sprites::SIZES.iter().find(|s| s.0 == ours) else { return false };
        let [u, v] = [16.0 / w, 16.0 / h];
        let uv = [src[0] * u, src[1] * v, (src[0] + src[2]) * u, (src[1] + src[3]) * v];
        self.add(What::Sprite(format!("mainframe:entity/{ours}"), uv, tint.unwrap_or(0xFF_FFFF)), dst);
        true
    }
    fn item(&mut self, item: ItemKey, at: [f32; 2], size: f32) -> bool {
        self.item_stack(&ItemStack::of(item), at, size)
    }
    fn item_stack(&mut self, stack: &ItemStack, at: [f32; 2], size: f32) -> bool {
        self.add(What::Item(stack.clone()), [at[0], at[1], size, size]);
        true
    }
    fn text(&mut self, text: &str, [x, y]: [f32; 2], argb: u32, shadow: bool) {
        if text.trim().is_empty() {
            return;
        }
        let r = [x, y, self.text_width(text), 9.0];
        if shadow {
            self.add(What::Text(text.to_string(), argb >> 2 & 0x3F_3F3F), [r[0] + 1.0, r[1] + 1.0, r[2], r[3]]);
        }
        self.add(What::Text(text.to_string(), argb), r);
    }
    fn text_width(&self, text: &str) -> f32 {
        let mut known = self.widths.borrow_mut();
        text.chars().map(|c| *known.entry(c).or_insert_with(|| self.font.text_width(&Text::literal(c.to_string())).unwrap_or(6.0))).sum()
    }
    fn push_clip(&mut self, [x, y, w, h]: [f32; 4]) -> Result<(), GuiClipRefusal> {
        let clip = [x, y, x + w, y + h];
        self.clips.push(self.clips.last().map_or(clip, |c| meet(*c, clip)));
        Ok(())
    }
    fn pop_clip(&mut self) -> Result<(), GuiClipRefusal> {
        self.clips.pop();
        Ok(())
    }
    fn request_cursor(&mut self, _: CursorShape) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Font;
    impl BlockEntityDrawContext for Font {
        fn text_width(&self, _: &Text) -> Result<f32, mod_api::TextFormError> {
            Ok(6.0)
        }
    }

    #[test]
    fn things_lie_over_what_they_cover_and_hidden_ones_are_left_out() {
        let mut r = Record::new([100.0, 50.0], &Font);
        r.fill([0.0, 0.0, 100.0, 50.0], 0xFF00_0000);
        r.text("gone", [10.0, 10.0], 0xFFFF_FFFF, false);
        r.text("here", [70.0, 10.0], 0xFFFF_FFFF, false);
        r.fill([0.0, 0.0, 50.0, 50.0], 0xFF20_2020);
        r.fill([10.0, 0.0, 10.0, 10.0], 0x80FF_FFFF); // seen through
        r.push_clip([0.0, 0.0, 30.0, 50.0]).unwrap();
        r.fill([20.0, 20.0, 60.0, 10.0], 0xFF11_1111);
        r.pop_clip().unwrap();
        r.fill([90.0, 40.0, 60.0, 60.0], 0xFF22_2222);
        let ops = r.finish();
        let layers: Vec<u8> = ops.iter().map(|o| o.layer).collect();
        assert_eq!(layers, [1, 2, 2, 3, 3, 2]);
        assert!(matches!(&ops[1].what, What::Text(t, _) if t == "here"));
        assert!(matches!(ops[3].what, What::Fill(0xFF8F_8F8F)));
        assert_eq!((ops[4].seen, ops[5].seen), ([20.0, 20.0, 30.0, 30.0], [90.0, 40.0, 100.0, 50.0]));
    }

    #[test]
    fn a_monitor_has_a_players_screen_at_least() {
        for (w, h) in [(1, 1), (3, 2), (5, 3), (8, 1), (1, 6)] {
            let ([x, y], dots) = measure(w, h);
            assert!(x >= 426.0 && y >= 239.0 && (x < 428.0 || y < 241.0), "{w} x {h}: {x} x {y}");
            assert!((x / dots + 2.0 * RIM - w as f32).abs() < 0.02);
        }
    }

    #[test]
    fn the_pointer_is_where_the_player_looks() {
        let g = Group { origin: [10, 70, 5], w: 3, h: 2, front: Direction::North };
        // From 2 blocks north of its middle, looking south; right of it is west.
        let at = pointed([9.5, 70.0, 3.0], 0.0, 0.0, &g).unwrap();
        assert!((at[0] - 1.5).abs() < 1e-9 && (at[1] - 1.0).abs() < 1e-9, "{at:?}");
        assert_eq!(pointed([9.5, 70.0, 3.0], 180.0, 0.0, &g), None);
        assert_eq!(pointed([9.5, 70.0, -9.0], 0.0, 0.0, &g), None);
        assert_eq!(pointed([9.5, 70.0, 7.0], 180.0, 0.0, &g), None, "from behind");
    }

    #[test]
    fn who_sees_a_desktop_gets_all_of_it_wherever_it_newly_shows() {
        let wall = Wall { dimension: "d".into(), computer: VarInt(3), ..Wall::default() };
        let mut w = Walls::default();
        assert!(w.tell(&[(1, vec![])]).is_empty());
        assert_eq!(w.tell(&[(1, vec![wall.clone()]), (2, vec![])]).len(), 1);
        assert!(w.tell(&[(1, vec![wall.clone()]), (2, vec![])]).is_empty());
        assert_eq!(w.viewers(&[]), (vec![(1, 3)], vec![]));
        let mut update = Update { computer: VarInt(3), copied: Some("secret".into()), ..Update::default() };
        w.address(1, &mut update);
        assert_eq!((update.to.0, update.copied), (WALL, None));
        assert_eq!(w.viewers(&[(1, 3), (2, 3)]), (vec![(1, 3), (2, 3)], vec![(1, 3)]));
        assert!(w.near(1, 3) && !w.near(2, 3));
        assert_eq!(w.tell(&[(1, vec![])]), [(1, Shown::default())]);
        assert_eq!(w.viewers(&[(1, 3)]), (vec![(1, 3)], vec![]));
    }
}
