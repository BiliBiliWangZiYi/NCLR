//! The whole editor in a test, without the game: a flat world, a window, and a mouse that clicks
//! on everything. `test/check.sh ui` runs it; with `SHEET=folder` it also leaves pictures of all
//! tools, operations and windows side by side there (blocks are plain squares).
use super::*;
use crate::api::Hit;
use crate::world::blocks::Blocks;
use crate::world::states::{Block, State, is};
use crate::world::{Bounds, P, S};
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;

/// What was copied as text.
static COPIED: Mutex<String> = Mutex::new(String::new());
struct Plain;
impl mod_api::Host for Plain {}
mod_api::impl_host_areas!(Plain, except(config, items, entities));
impl ClientHost for Plain {}
mod_api::impl_client_host_areas!(Plain, except(screens, client_input, client_view, menus));
impl mod_api::prelude::ConfigHost for Plain {
    fn instance_dir(&self) -> std::path::PathBuf { std::env::temp_dir() }
}
impl mod_api::prelude::ItemsHost for Plain {
    fn item_ids(&self) -> Vec<mod_api::Identifier> { Vec::new() }
}
impl mod_api::prelude::EntitiesHost for Plain {
    fn level(&self, _: &str) -> Option<mod_api::LevelRef> { None }
}
impl mod_api::prelude::MenusClientHost for Plain {
    fn local_player(&self) -> Option<mod_api::PlayerRef> { None }
}
impl mod_api::prelude::ClientViewClientHost for Plain {
    fn camera(&self) -> Option<mod_api::Camera> { None }
}
impl mod_api::prelude::ScreensClientHost for Plain {
    fn mod_screen_open(&mut self, _: &str) -> bool { true }
    fn mod_screen_close(&mut self, _: &str) {}
    fn mod_screen_grab_pointer(&mut self, _: &str, _: bool) -> bool { true }
    fn mod_screen_mouse_motion(&self, _: &str) -> Option<[f64; 2]> { None }
}
impl mod_api::prelude::ClientInputClientHost for Plain {
    fn clipboard_text(&self) -> Option<String> { None }
    fn set_clipboard_text(&self, t: &str) -> bool { *lock(&COPIED) = t.into(); true }
    fn mapping_physical_down(&self, _: &str) -> Result<Option<bool>, mod_api::LevelReadError> { Ok(None) }
    fn mod_key(&self, _: &str, _: &str) -> Option<(String, mod_api::ClientModifiers)> { None }
}

struct Ground;
fn ground(p: P) -> u32 {
    if p[1] < 60 { 1 } else if p[1] < 64 { 2 } else { 0 }
}
impl Blocks for Ground {
    fn get(&self, p: P) -> u32 {
        ground(p)
    }
    fn section(&self, s: S, out: &mut [u32; 4096]) -> bool {
        out.iter_mut().enumerate().for_each(|(i, v)| *v = ground([0, s[1] * 16 + (i as i32 >> 8), 0]));
        true
    }
}
struct Fake {
    plain: Plain,
    size: [u32; 2],
    mouse: [f32; 2],
    textures: HashMap<String, ([u32; 2], Vec<u8>)>,
}
impl Client for Fake {
    fn host(&mut self) -> &mut dyn ClientHost {
        &mut self.plain
    }
    fn window(&mut self) -> Option<([u32; 2], f32, [f32; 2])> {
        Some((self.size, 1.0, self.mouse))
    }
    fn texture(&mut self, name: &str, at: Option<[u32; 2]>, size: [u32; 2], rgba: &[u8]) -> Result<(), String> {
        let Some(at) = at else {
            self.textures.insert(name.into(), (size, rgba.to_vec()));
            return Ok(());
        };
        let (whole, to) = self.textures.get_mut(name).ok_or("no texture")?;
        for y in 0..size[1] {
            let (from, n) = ((y * size[0] * 4) as usize, (size[0] * 4) as usize);
            let into = (((at[1] + y) * whole[0] + at[0]) * 4) as usize;
            to[into..into + n].copy_from_slice(&rgba[from..from + n]);
        }
        Ok(())
    }
    fn in_world(&self) -> bool { true }
    fn world(&self) -> String { "test".into() }
    fn own_world(&self) -> bool { true }
    fn dimension(&self) -> String { "minecraft:overworld".into() }
    fn state(&self, p: P) -> u32 { ground(p) }
    fn section(&self, s: S, out: &mut [u32; 4096]) -> bool { Ground.section(s, out) }
    fn ray(&self, ray: Ray, reach: f64) -> Option<Hit> {
        let far = (64.0 - ray.from[1]) / ray.dir[1];
        let point: [f64; 3] = std::array::from_fn(|i| ray.from[i] + ray.dir[i] * far);
        (far > 0.0 && far < reach).then(|| Hit { pos: [point[0].floor() as i32, 63, point[2].floor() as i32], face: [0, 1, 0], point })
    }
    fn snapshot(&self, _: Bounds) -> Arc<dyn Blocks> { Arc::new(Ground) }
    fn biomes(&self) -> Vec<String> { ["plains", "desert", "cherry_grove", "old_growth_spruce_taiga"].map(|b| format!("minecraft:{b}")).into() }
    fn biome_colors(&self) -> Vec<[u32; 3]> { vec![[0x91BD59, 0x77AB2F, 0x3F76E4], [0xBFB755, 0xAEA42A, 0x3F76E4], [0xB6DB61, 0xB6DB61, 0x5DB7EF], [0x86B87F, 0x68A55F, 0x3F76E4]] }
    fn open_folder(&mut self, _: &std::path::Path) -> Result<(), String> { Err("not in a test".into()) }
    fn biome(&self, _: P) -> u16 { 0 }
    fn states(&self) -> States { blocks() }
    fn pending(&self) -> usize { 0 }
}
fn blocks() -> States {
    let names = ["air", "stone", "grass_block", "dirt", "cobblestone", "andesite", "stone_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "oak_planks", "oak_log", "spruce_planks", "white_wool", "red_wool", "blue_wool", "sand", "gravel", "terracotta", "bricks", "glass", "snow_block", "water", "oak_leaves", "polished_blackstone_brick_stairs"];
    let states = (0..names.len() as u32).map(|b| State { block: b, properties: vec![], is: if b == 0 { is::AIR } else { is::SOLID | is::FULL | is::OPAQUE } }).collect();
    let blocks = names.iter().enumerate().map(|(i, n)| Block { id: format!("minecraft:{n}"), name: widgets::words(n), default: i as u32, states: vec![], item: i > 0 }).collect();
    States::new(states, blocks)
}

/// The editor and the hand at it.
struct Desk {
    e: Editor,
    game: Fake,
    /// Frames so far, and what is being done: read by the watch while a frame hangs.
    frames: Arc<AtomicU64>,
    doing: Arc<Mutex<String>>,
    folder: std::path::PathBuf,
}
/// What the game tells of the camera as it draws the world; depth is reversed as there.
fn see(c: &camera::Camera, size: [u32; 2]) {
    let way = camera::facing(c.yaw, c.pitch).as_vec3();
    let up = if way.y.abs() > 0.999 { glam::Vec3::Z } else { glam::Vec3::Y };
    let view = glam::Mat4::look_to_rh(glam::Vec3::ZERO, way, up);
    camera::drawn((glam::Mat4::perspective_infinite_reverse_rh(1.2, size[0] as f32 / size[1] as f32, 0.05) * view).to_cols_array(), c.pos);
}
impl Desk {
    fn new(size: [u32; 2]) -> Self {
        let folder = std::env::temp_dir().join(format!("buildedit-whole-{}", std::process::id()));
        config::load(&folder);
        let mut e = Editor::default();
        e.states = Arc::new(blocks());
        e.dimension = "minecraft:overworld".into();
        e.camera.start([0.5, 80.0, 0.5], 0.0, 50.0);
        see(&e.camera, size);
        OPEN.store(true, Ordering::Release);
        Self { e, game: Fake { plain: Plain, size, mouse: [0.0; 2], textures: HashMap::new() }, frames: Arc::default(), doing: Arc::default(), folder }
    }
    fn frame(&mut self) {
        // A click may have closed it; the next one finds it open again.
        OPEN.store(true, Ordering::Release);
        for a in history::answers() {
            match a {
                Answer::Done { inverse, left, kind, stats } => self.e.history.done(inverse, left, kind, stats),
                Answer::Refused { why, kind } => self.e.history.refused(why, kind),
                _ => {}
            }
        }
        let (e, game) = (&mut self.e, &mut self.game);
        for t in &mut e.tools {
            t.each_frame(&mut cx!(e, game));
        }
        self.e.screen(&mut self.game, 0.016);
        self.e.overlay();
        see(&self.e.camera, self.game.size);
        self.frames.fetch_add(1, Ordering::Relaxed);
    }
    fn say(&self, what: String) {
        *lock(&self.doing) = what;
    }
    fn to(&mut self, p: egui::Pos2) {
        self.game.mouse = [p.x, p.y];
        self.frame();
    }
    fn button(&mut self, n: i64, down: bool) {
        lock(&INPUT).get_or_insert_default().mouse(self.game.mouse, n, down, 0);
        self.frame();
    }
    fn click(&mut self, p: egui::Pos2, n: i64) {
        self.to(p);
        // Long enough for a hover card.
        self.frame();
        self.button(n, true);
        self.button(n, false);
        self.frame();
    }
    fn key(&mut self, name: &str) {
        for down in [true, false] {
            lock(&INPUT).get_or_insert_default().key(&format!("key.keyboard.{name}"), down, 0, || None);
            self.frame();
        }
    }
    /// What can be clicked or dragged inside `part`, as shown now.
    fn controls(&self, part: egui::Rect) -> Vec<egui::Rect> {
        let mut all: Vec<egui::Rect> = self.e.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|l| l.1.iter()).filter(|w| w.enabled && w.sense.interactive() && w.interact_rect.is_positive() && w.interact_rect.width() < 0.8 * self.game.size[0] as f32).map(|w| w.interact_rect).filter(|r| part.contains(r.center())).collect());
        all.sort_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap());
        all.dedup();
        all
    }
    /// Uses everything in `part` in turn with every kind of input.
    fn use_all(&mut self, name: &str, mut part: impl FnMut(&mut Self) -> Option<egui::Rect>) {
        let mut n = 0;
        while let Some(area) = part(self) {
            let Some(r) = self.controls(area).get(n).copied() else { break };
            self.say(format!("{name}: control {n} at {r:?}"));
            n += 1;
            let at = r.center();
            self.click(at, 0);
            lock(&INPUT).get_or_insert_default().scroll([0.0, 1.0]);
            self.frame();
            lock(&INPUT).get_or_insert_default().text('7');
            self.frame();
            self.key("enter");
            // Along a slider and back.
            self.button(0, true);
            self.to(at + vec2(25.0, 3.0));
            self.to(at - vec2(10.0, 3.0));
            self.button(0, false);
            self.click(at, 1);
            self.close_small();
            // A tab that was pulled off is put back: two docks at once share ids inside egui_dock,
            // which a debug build does not forgive.
            if self.e.dock.iter_surfaces().count() > 1 {
                self.e.dock = layout::first(vec2(1500.0, 830.0));
                (0..2).for_each(|_| self.frame());
            }
            if n > 150 {
                break;
            }
        }
    }
    /// Moves, presses and lets go within one frame.
    fn quick(&mut self, at: egui::Pos2) {
        self.game.mouse = [at.x, at.y];
        for down in [true, false] {
            lock(&INPUT).get_or_insert_default().mouse(self.game.mouse, 0, down, 0);
        }
        (0..2).for_each(|_| self.frame());
    }
    /// Menus, the block choice, the search and fields end, as with Escape.
    fn close_small(&mut self) {
        egui::Popup::close_all(&self.e.ctx);
        widgets::stop_choosing();
        crate::panels::keybinds::stop();
        self.e.ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
        if search::is_open() {
            search::close();
        }
        self.frame();
    }
    fn hold(&mut self, id: &str) {
        self.e.tool = self.e.tools.iter().position(|t| t.id() == id);
        assert!(self.e.tool.is_some(), "no tool {id}");
        layout::show(&mut self.e.dock, "options");
        (0..3).for_each(|_| self.frame());
    }
    /// The options of the tool in hand.
    fn options(&self) -> egui::Rect {
        let at = self.e.dock.find_tab(&Tab::Window("options".into())).unwrap();
        self.e.dock[egui_dock::NodePath { surface: at.surface, node: at.node }].rect().unwrap()
    }
    /// A window alone, floating and wide enough.
    fn window(&self, id: &str) -> Option<egui::Rect> {
        let at = self.e.dock.find_tab(&Tab::Window(id.into()))?;
        self.e.dock[egui_dock::NodePath { surface: at.surface, node: at.node }].rect()
    }
    fn operation(&self) -> Option<egui::Rect> {
        let id = self.e.ops[self.e.op?.0].id();
        self.e.ctx.memory(|m| m.area_rect(egui::Id::unique(("buildedit operation", id))))
    }
    /// Frames until everything that fades or grows has come to rest.
    fn rest(&mut self) {
        for _ in 0..8 {
            self.frame();
            std::thread::sleep(Duration::from_millis(30));
        }
        self.frame();
    }
    /// The part `r` of the frame as a picture; the world is a flat green.
    fn picture(&self, r: egui::Rect) -> (usize, usize, Vec<u8>) {
        let (w, h) = (self.game.size[0] as usize, self.game.size[1] as usize);
        let r = r.intersect(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(w as f32, h as f32)));
        let (left, top, right, bottom) = (r.left() as usize, r.top() as usize, r.right() as usize, r.bottom() as usize);
        let mut out: Vec<u8> = [96, 128, 84, 255].repeat(w * h);
        let mut dot = |x: usize, y: usize, c: [f32; 4]| {
            if x < left || y < top || x >= right || y >= bottom {
                return;
            }
            let i = (y * w + x) * 4;
            for k in 0..3 {
                out[i + k] = (f32::from(out[i + k]) * (1.0 - c[3]) + c[k] * 255.0 * c[3]).round() as u8;
            }
        };
        for d in lock(&paint::FRAME).iter() {
            match d {
                paint::Draw::Icon { item, rect, clip } => {
                    let hash = item.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
                    let c = [hash & 255, hash >> 8 & 255, hash >> 16 & 255].map(|v| (90 + v / 3) as f32 / 255.0);
                    let inside = rect[2] * 0.12;
                    let span = |a: f32, b: f32, lo: f32, hi: f32, most: usize| a.max(lo).max(0.0) as usize..(b.min(hi).max(0.0) as usize).min(most);
                    for y in span(rect[1] + inside, rect[1] + rect[3] - inside, clip[1], clip[3], h) {
                        for x in span(rect[0] + inside, rect[0] + rect[2] - inside, clip[0], clip[2], w) {
                            dot(x, y, [c[0], c[1], c[2], 1.0]);
                        }
                    }
                }
                paint::Draw::Triangles { texture, corners } => {
                    let Some((size, pixels)) = self.game.textures.get(texture) else { continue };
                    for t in corners.as_chunks::<3>().0 {
                        triangle(t, *size, pixels, [left, top, right, bottom], &mut dot);
                    }
                }
            }
        }
        let mut rows: Vec<&[u8]> = (top..bottom).map(|y| &out[(y * w + left) * 4..(y * w + right) * 4]).collect();
        // Nothing but ground at the lower end is left out.
        let plain = |row: &[u8]| row.as_chunks::<4>().0.iter().skip(12).take(right.saturating_sub(left + 24)).all(|c| c.iter().zip(&row[12 * 4..]).all(|(a, b)| a.abs_diff(*b) < 6));
        while rows.len() > 60 && plain(rows[rows.len() - 1]) && plain(rows[rows.len() - 16]) {
            rows.pop();
        }
        (right - left, rows.len(), rows.concat())
    }
}
fn triangle(t: &[paint::Corner; 3], size: [u32; 2], pixels: &[u8], room: [usize; 4], dot: &mut impl FnMut(usize, usize, [f32; 4])) {
    let edge = |a: [f32; 2], b: [f32; 2], x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    let [a, b, c] = t.map(|c| c.pos);
    let all = edge(a, b, c[0], c[1]);
    if all.abs() < 1e-6 {
        return;
    }
    let span = |i: usize| {
        let (lo, hi) = (a[i].min(b[i]).min(c[i]), a[i].max(b[i]).max(c[i]));
        ((lo - 0.5).ceil().max(0.0) as usize).max(room[i])..((hi - 0.5).ceil().max(0.0) as usize).min(room[i + 2])
    };
    for y in span(1) {
        for x in span(0) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let part = [edge(b, c, px, py) / all, edge(c, a, px, py) / all, edge(a, b, px, py) / all];
            // An edge belongs to one of two neighbours only.
            if part.iter().zip([(b, c), (c, a), (a, b)]).any(|(p, (f, g))| *p < 0.0 || *p == 0.0 && ((g[1] - f[1], g[0] - f[0]) < (0.0, 0.0)) == (all > 0.0)) {
                continue;
            }
            let of = |f: &dyn Fn(&paint::Corner) -> f32| t.iter().zip(part).map(|(c, p)| f(c) * p).sum::<f32>();
            let (u, v) = (of(&|c| c.uv[0]), of(&|c| c.uv[1]));
            let place = |v: f32, n: u32| (((v * n as f32) as u32).min(n - 1)) as usize;
            let i = (place(v, size[1]) * size[0] as usize + place(u, size[0])) * 4;
            dot(x, y, std::array::from_fn(|k| of(&|c| f32::from(c.rgba[k]) / 255.0) * f32::from(pixels[i + k]) / 255.0));
        }
    }
}

/// Pictures side by side in rows.
struct Sheet {
    folder: std::path::PathBuf,
    parts: Vec<(usize, usize, Vec<u8>)>,
}
impl Sheet {
    fn add(&mut self, d: &Desk, r: egui::Rect) {
        self.parts.push(d.picture(r));
    }
    /// Writes them in as many files as they need, `wide` by at most `high`.
    fn write(&mut self, name: &str, wide: usize, high: usize) {
        let mut parts = std::mem::take(&mut self.parts).into_iter().peekable();
        let mut n = 0;
        while parts.peek().is_some() {
            let (mut out, mut top) = (vec![70u8; wide * high * 4], 0);
            while let Some(first) = parts.peek() {
                if top > 0 && top + first.1 > high {
                    break;
                }
                let (mut left, mut row) = (0, 0);
                while let Some((w, h, p)) = parts.next_if(|p| left + p.0 <= wide && (left == 0 || top + p.1 <= high)) {
                    for y in 0..h.min(high - top) {
                        let to = ((top + y) * wide + left) * 4;
                        out[to..to + w * 4].copy_from_slice(&p[y * w * 4..(y + 1) * w * 4]);
                    }
                    (left, row) = (left + w + 8, row.max(h));
                }
                top += row + 8;
            }
            let high = top.clamp(1, high);
            let file = std::fs::File::create(self.folder.join(format!("{name}-{n}.png"))).unwrap();
            let mut to = png::Encoder::new(std::io::BufWriter::new(file), wide as u32, high as u32);
            to.set_color(png::ColorType::Rgba);
            to.write_header().unwrap().write_image_data(&out[..wide * high * 4]).unwrap();
            n += 1;
        }
    }
}

/// Runs `f` with a desk; fails when one frame takes longer than anybody would wait.
fn watched(size: [u32; 2], f: impl FnOnce(&mut Desk) + Send + 'static) {
    let (send, get) = std::sync::mpsc::channel();
    let hand = std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
        let mut d = Desk::new(size);
        config::with(|c| c.tools_with = config::Hand::Right);
        send.send((d.frames.clone(), d.doing.clone())).unwrap();
        f(&mut d);
        let _ = std::fs::remove_dir_all(&d.folder);
    }).unwrap();
    let (frames, doing) = get.recv().unwrap();
    let (mut seen, mut since) = (0, Instant::now());
    while !hand.is_finished() {
        std::thread::sleep(Duration::from_millis(50));
        let now = frames.load(Ordering::Relaxed);
        if now != seen {
            (seen, since) = (now, Instant::now());
        }
        assert!(since.elapsed().as_secs() < 20, "a frame hangs: {}", lock(&doing));
        assert!(HEAP.load(Ordering::Relaxed) < 3 << 30, "gigabytes are taken: {}", lock(&doing));
    }
    if let Err(e) = hand.join() {
        eprintln!("while at {}", lock(&doing));
        std::panic::resume_unwind(e);
    }
}
/// Counts the bytes in use, so that a number that asks for gigabytes fails a test and not the Mac.
struct Counting;
static HEAP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[global_allocator]
static ALL: Counting = Counting;
// SAFETY: everything is left to the system's own allocator.
#[allow(unsafe_code)]
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        HEAP.fetch_add(l.size(), Ordering::Relaxed);
        unsafe { std::alloc::System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        HEAP.fetch_sub(l.size(), Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(p, l) }
    }
    unsafe fn alloc_zeroed(&self, l: std::alloc::Layout) -> *mut u8 {
        HEAP.fetch_add(l.size(), Ordering::Relaxed);
        unsafe { std::alloc::System.alloc_zeroed(l) }
    }
}
/// Threads of this program.
fn threads() -> usize {
    let all = std::process::Command::new("ps").args(["-M", "-p", &std::process::id().to_string()]).output();
    all.map_or(0, |o| o.stdout.iter().filter(|b| **b == b'\n').count())
}

fn sheet() -> Option<Sheet> {
    let folder = std::path::PathBuf::from(std::env::var_os("SHEET")?);
    std::fs::create_dir_all(&folder).ok()?;
    Some(Sheet { folder, parts: Vec::new() })
}

#[test]
#[ignore = "changes the settings all tests share: test/check.sh ui"]
fn everything_can_be_clicked() {
    watched([1600, 900], |d| {
        d.say("the first start".into());
        assert!(welcome::is_open());
        d.rest();
        d.key("escape");
        d.frame();
        assert!(!welcome::is_open(), "the card of the first start stays");
        let tools: Vec<_> = d.e.tools.iter().map(|t| t.id()).collect();
        for id in tools {
            d.hold(id);
            d.use_all(id, |d| {
                // A click on another tab puts it in front.
                layout::show(&mut d.e.dock, "options");
                d.frame();
                Some(d.options())
            });
            // And in the world, with a stroke.
            d.say(format!("{id} in the world"));
            for n in [0, 1] {
                d.to(egui::pos2(800.0, 450.0));
                d.button(n, true);
                d.to(egui::pos2(840.0, 470.0));
                d.button(n, false);
            }
            d.key("enter");
            d.key("escape");
            d.e.op = None;
        }
        d.e.tool = None;
        for n in 0..d.e.ops.len() {
            let id = d.e.ops[n].id();
            for i in 0..60 {
                d.say(format!("operation {id}, control {i}"));
                d.e.op = Some((n, false));
                (0..2).for_each(|_| d.frame());
                let Some(at) = d.operation().and_then(|r| d.controls(r).get(i).copied()) else { break };
                d.click(at.center(), 0);
                d.close_small();
            }
            d.e.op = None;
        }
        let panels: Vec<_> = d.e.panels.iter().filter(|p| !p.floats()).map(|p| p.id()).collect();
        for id in panels {
            wish(Wish::Show(id));
            (0..3).for_each(|_| d.frame());
            d.use_all(id, |d| {
                if !layout::shown(&d.e.dock, id) {
                    layout::show(&mut d.e.dock, id);
                    (0..2).for_each(|_| d.frame());
                }
                d.window(id)
            });
        }
        d.say("the settings that were met".into());
        let seen = lock(&form::glossary::SEEN).clone();
        let silent: Vec<_> = seen.iter().filter(|s| !s.0.0.is_empty() && !*s.1).map(|s| format!("{}: {}", s.0.0, s.0.1)).collect();
        assert!(silent.is_empty(), "nothing says what these do: {}", silent.join(", "));
    });
}

/// The numbers in settings: ways to them.
fn numbers(v: &serde_json::Value, at: &str, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(a) => a.iter().for_each(|(k, v)| numbers(v, &format!("{at}/{k}"), out)),
        serde_json::Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| numbers(v, &format!("{at}/{i}"), out)),
        serde_json::Value::Number(_) => out.push(at.into()),
        _ => {}
    }
}
/// Other modes of the tools: there other numbers are in use.
const OTHERS: &[(&str, &str, &[&str])] = &[
    ("shape", "/shape", &["Torus", "Polygon", "Spiral", "Supersphere", "Capsule"]),
    ("path", "/profile", &["Flat", "Spike"]),
    ("path", "/type", &["Catenary", "Bresenham"]),
    ("modify", "/mode", &["Translate copies", "Rotate copies", "Twist"]),
    ("elevation", "/apply", &["Once"]),
    ("elevation", "/mode", &["Flatten"]),
    ("annotation", "/mode", &["Outline", "Text", "Image"]),
    ("smooth", "/mode", &["Grow"]),
    ("weld", "/shape", &["Cylinder"]),
    ("painter", "/shape", &["Cylinder"]),
    ("fluid_ball", "/shape", &["Cylinder"]),
];
fn flipped(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(a) => a.values_mut().for_each(flipped),
        serde_json::Value::Bool(b) => *b = !*b,
        _ => {}
    }
}
static PANICS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// Any number can be typed into any setting: whatever it is, tools go on or say why not. `ONLY=id`
/// takes one tool.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn any_number_can_be_typed() {
    watched([1600, 900], |d| {
        d.rest();
        d.key("escape");
        // Threads that fail are caught and only told of: here they count.
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |i| {
            lock(&PANICS).push(i.to_string());
            old(i);
        }));
        let only = std::env::var("ONLY").ok();
        let tools: Vec<_> = d.e.tools.iter().map(|t| t.id()).filter(|t| only.as_ref().is_none_or(|o| o.split(',').any(|o| o == *t))).collect();
        if only.as_deref() == Some("?") {
            return println!("tools: {}", d.e.tools.iter().map(|t| t.id()).collect::<Vec<_>>().join(" "));
        }
        d.e.active = 1;
        // Jobs reach a world that takes everything.
        let settle = |d: &mut Desk, most: u64| {
            let began = Instant::now();
            for n in 0.. {
                while let Some(j) = history::next() {
                    match j {
                        history::Job::Edit { edit, kind, .. } => history::answer(Answer::Done { inverse: edit, left: Default::default(), kind, stats: Default::default() }),
                        history::Job::Copy { at, origin, .. } => {
                            let size = at.bounds().map_or([1; 3], |b| b.size());
                            let edit = crate::world::edit::Edit::fill("", &at, 1).moved(origin.map(|v| -v));
                            history::answer(Answer::Copied(crate::world::clip::Clip { edit, size, ..Default::default() }));
                        }
                        _ => {}
                    }
                }
                d.frame();
                if n > 3 && !d.e.history.busy {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
                assert!(began.elapsed().as_secs() < most, "it does not end: {}", lock(&d.doing));
            }
            assert!(lock(&PANICS).is_empty(), "{} failed: {:?}", lock(&d.doing), lock(&PANICS));
        };
        let calm = threads();
        for id in tools {
            d.hold(id);
            let n = d.e.tool.unwrap();
            let first = d.e.tools[n].settings();
            let mut ways = Vec::new();
            numbers(&first, "", &mut ways);
            let mut all = vec![(String::new(), first.clone()), (" flipped".into(), { let mut v = first.clone(); flipped(&mut v); v })];
            for (_, at, names) in OTHERS.iter().filter(|o| o.0 == id) {
                all.extend(names.iter().map(|name| {
                    let mut v = first.clone();
                    *v.pointer_mut(at).unwrap_or_else(|| panic!("{id} has no {at}: {first}")) = (*name).into();
                    (format!(" {name}"), v)
                }));
            }
            // These walk over millions of blocks first: under a second in the game, a minute in a debug build.
            let most = if ["floodfill", "extrude"].contains(&id) { 150 } else { 20 };
            let began = Instant::now();
            for ((mode, first), w) in all.iter().flat_map(|a| ways.iter().map(move |w| (a, w))) {
                for v in [0i64, -7, 10_000, 1_000_000_000] {
                    d.say(format!("{id}{mode}{w} = {v}"));
                    let mut s = first.clone();
                    *s.pointer_mut(w).unwrap() = v.into();
                    d.e.tools[n].set_settings(&s);
                    if ["modify", "stamp"].contains(&id) {
                        d.e.selection = crate::world::mask::Selection::of_box(crate::world::Bounds::of([-9, 60, 6], [12, 70, 14]));
                    }
                    let one = Instant::now();
                    for (a, b) in [([760.0, 420.0], [800.0, 440.0]), ([700.0, 480.0], [720.0, 500.0])] {
                        d.to(a.into());
                        d.button(1, true);
                        d.to(b.into());
                        d.button(1, false);
                        settle(d, most);
                    }
                    d.key("enter");
                    settle(d, most);
                    d.key("escape");
                    settle(d, most);
                    if one.elapsed().as_secs_f32() > 2.0 {
                        eprintln!("slow: {id}{mode}{w} = {v}: {:.1} s, {} MiB", one.elapsed().as_secs_f32(), HEAP.load(Ordering::Relaxed) >> 20);
                    }
                    d.e.history.clear();
                    d.e.selection.clear();
                    d.e.placement = None;
                }
            }
            d.e.tools[n] = crate::tools::all().into_iter().find(|t| t.id() == id).unwrap();
            let quiet = Instant::now();
            while threads() > calm + 8 {
                assert!(quiet.elapsed().as_secs() < 20, "threads of {id} go on");
                std::thread::sleep(Duration::from_millis(100));
                d.frame();
            }
            eprintln!("{id}: {} numbers in {:.1} s", ways.len(), began.elapsed().as_secs_f32());
        }
    });
}

/// A click that comes whole in one frame, from elsewhere, as a fast hand and `horizon-ctl` make it.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn a_quick_click_reaches_windows_over_the_world() {
    watched([1600, 900], |d| {
        d.rest();
        d.hold("box_select");
        d.to(egui::pos2(60.0, 700.0));
        let card = d.e.ctx.memory(|m| m.area_rect(egui::Id::unique("buildedit first steps"))).expect("no card");
        let button = d.controls(card).last().copied().expect("no button").center();
        d.quick(button);
        assert!(!welcome::is_open(), "the click went through the card");
    });
}

/// Two clicks make a gradient, the third starts another; a copy goes with the mouse until a click
/// sets it down.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn gradients_cover_surfaces_and_a_copy_stays() {
    watched([1600, 900], |d| {
        d.rest();
        d.key("escape");
        d.hold("gradient_painter");
        let n = d.e.tool.unwrap();
        let mut set = d.e.tools[n].settings();
        set["surface_reach"] = 24.into();
        d.e.tools[n].set_settings(&set);
        d.say(format!("gradient settings {set}"));
        d.rest();
        let wait = |d: &mut Desk| {
            for n in 0..2000 {
                while let Some(j) = history::next() {
                    if let history::Job::Edit { edit, kind, .. } = j {
                        history::answer(Answer::Done { inverse: edit, left: Default::default(), kind, stats: Default::default() });
                    }
                }
                d.frame();
                std::thread::sleep(Duration::from_millis(5));
                if n > 60 && !d.e.history.busy {
                    break;
                }
            }
        };
        let runs = d.e.history.runs;
        d.to(egui::pos2(760.0, 500.0));
        wait(d);
        d.key("enter");
        wait(d);
        assert_eq!(d.e.history.runs, runs, "nothing was clicked yet");
        d.click(egui::pos2(760.0, 500.0), 1);
        wait(d);
        assert_eq!(d.e.history.runs, runs, "a click only takes the surface");
        d.key("enter");
        wait(d);
        assert_eq!(d.e.history.runs, runs + 1, "Enter paints it");
        d.click(egui::pos2(900.0, 560.0), 1);
        wait(d);
        d.key("delete");
        d.key("enter");
        wait(d);
        assert_eq!(d.e.history.runs, runs + 1, "Delete let go of it");

        d.say("two points on a surface".into());
        set["direction"] = "Between points".into();
        d.e.tools[n].set_settings(&set);
        let ends = |d: &Desk| d.e.tools[n].ends();
        d.click(egui::pos2(760.0, 500.0), 1);
        wait(d);
        assert_eq!((ends(d).len(), d.e.history.runs), (2, runs + 1), "one click sets both and paints nothing");
        let before = ends(d);
        d.click(egui::pos2(900.0, 560.0), 1);
        wait(d);
        assert_eq!(ends(d), before, "a click beside them moves nothing");
        d.key("enter");
        wait(d);
        assert_eq!((ends(d).len(), d.e.history.runs), (0, runs + 2), "from point to point");
        let pull = |d: &mut Desk| {
            d.to(egui::pos2(760.0, 500.0));
            d.button(1, true);
            for x in [800.0, 850.0, 900.0] {
                d.to(egui::pos2(x, 560.0));
                d.frame();
            }
            d.button(1, false);
            wait(d);
        };
        pull(d);
        assert_eq!((ends(d).len(), d.e.history.runs), (2, runs + 2), "held and dragged it is a line");
        d.key("delete");
        assert_eq!(ends(d).len(), 0, "Delete takes both away");

        d.say("the brush between two points".into());
        set["covers"] = "Brush".into();
        d.e.tools[n].set_settings(&set);
        d.click(egui::pos2(760.0, 500.0), 1);
        wait(d);
        assert_eq!((ends(d).len(), d.e.history.runs), (2, runs + 2), "a click sets both and paints nothing");
        d.key("enter");
        assert_eq!(ends(d).len(), 0, "Enter puts them away");
        d.key("enter");
        wait(d);
        assert_eq!(d.e.history.runs, runs + 2, "and does nothing more");
        pull(d);
        for n in 1..3 {
            d.to(egui::pos2(700.0, 640.0));
            d.button(1, true);
            for x in [720.0, 760.0, 800.0] {
                d.to(egui::pos2(x, 640.0));
                wait(d);
            }
            d.button(1, false);
            wait(d);
            assert_eq!((ends(d).len(), d.e.history.runs), (2, runs + 2 + n), "each sweep is a stroke, and the points stay");
        }
        d.key("enter");

        d.say("a copy at the mouse".into());
        d.hold("box_select");
        let mut b = crate::world::edit::Builder::default();
        (0..5).for_each(|x| (0..3).for_each(|y| (0..5).for_each(|z| b.set([x, y, z], 1))));
        d.e.clipboard = Some(std::sync::Arc::new(crate::world::clip::Clip { edit: b.finish(""), size: [5, 3, 5], entities: vec![], biomes: None }));
        let ground = |d: &mut Desk, p: egui::Pos2| d.game.ray(camera::mouse_ray([p.x / 1600.0, p.y / 900.0]).unwrap(), 2048.0).map(|h| h.pos).unwrap();
        d.to(egui::pos2(700.0, 500.0));
        d.frame();
        wish(Wish::Action("paste".into()));
        d.frame();
        d.frame();
        let (on, at) = (ground(d, egui::pos2(700.0, 500.0)), d.e.placement.as_ref().unwrap().at);
        assert_eq!(at, [on[0] - 2, on[1] + 1, on[2] - 2], "at the mouse");
        d.to(egui::pos2(900.0, 600.0));
        d.frame();
        d.frame();
        assert_eq!(d.e.placement.as_ref().unwrap().at, at, "it stays where it was put");
    });
}


/// The block library lies wholly on the screen, whatever its size, and stays so.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn the_library_fits_every_screen() {
    for size in [[1024, 640], [1280, 720], [1512, 982], [1600, 900], [2560, 1080], [3024, 1964]] {
        watched(size, move |d| {
            d.rest();
            d.key("escape");
            let id = egui::Id::unique("sizes");
            widgets::choose(id);
            let mut last = None;
            for n in 0..150 {
                widgets::chosen(id);
                d.frame();
                let r = d.e.ctx.memory(|m| m.area_rect(egui::Id::unique("buildedit choose block")));
                if n > 20 {
                    let (r, all) = (r.expect("the library"), d.e.ctx.content_rect());
                    assert!(all.contains_rect(r), "{size:?}: {r:?} is not in {all:?}");
                    assert!(r.width() > 300.0 && r.height() > 250.0, "{size:?}: {r:?} is too small");
                    assert!(last.is_none_or(|l| l == r), "{size:?}: it moved from {last:?} to {r:?}");
                    last = Some(r);
                }
            }
            widgets::stop_choosing();
        });
    }
}

/// The hand of somebody who builds, with the buttons as in Axiom: the right one uses tools, the
/// left one turns the world and pulls arrows, and the wheel goes there.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn the_mouse_builds_looks_and_zooms() {
    watched([1600, 900], |d| {
        d.rest();
        d.key("escape");
        d.hold("box_select");
        let (a, b) = (egui::pos2(760.0, 420.0), egui::pos2(860.0, 500.0));
        let pose = |d: &Desk| (d.e.camera.pos, d.e.camera.yaw, d.e.camera.pitch);
        let push = |d: &mut Desk, by: [f64; 2]| {
            d.e.pushed = by;
            d.frame();
        };
        let hold = |d: &mut Desk, key: &str, down: bool, bits: i64| {
            lock(&INPUT).get_or_insert_default().key(&format!("key.keyboard.{key}"), down, bits, || None);
            d.frame();
        };
        let turn = |d: &mut Desk, lines: f32| {
            lock(&INPUT).get_or_insert_default().scroll([0.0, lines]);
            (0..40).for_each(|_| d.frame());
        };
        let start = pose(d);
        let bounds = |d: &Desk| d.e.selection.bounds().map(|b| (b.min, b.max));
        d.say("a box with the right button".into());
        d.to(a);
        d.button(1, true);
        push(d, [40.0, 30.0]);
        d.to(b);
        d.button(1, false);
        assert!(d.e.selection.count() > 1, "nothing selected");
        assert_eq!(pose(d), start, "selecting moved the camera");

        d.say("its arrows with the left button, by a hand that is not exact".into());
        let on = |p: [f64; 3]| camera::on_screen(p).map(|[x, y]| egui::pos2(x * 1600.0, y * 900.0)).expect("in the window");
        let ends = |d: &mut Desk| {
            let i = d.e.tool.unwrap();
            let t: &dyn std::any::Any = d.e.tools[i].as_any();
            t.downcast_ref::<crate::tools::select::box_select::BoxSelect>().unwrap().ends()
        };
        for off in [-12.0f32, 0.0, 12.0] {
            let was = bounds(d).unwrap();
            let end = ends(d)[1];
            // The arrow along x, which points out of the box.
            let from = on(end);
            let out = if end[0] > f64::from(was.1[0]) { 1.0 } else { -1.0 };
            let way = on([end[0] + out, end[1], end[2]]) - from;
            let n = way.normalized();
            let at = from + n * 80.0 + egui::vec2(-n.y, n.x) * off;
            d.to(at);
            d.button(0, true);
            d.to(at + way * 1.5);
            d.to(at + way * 3.0);
            d.button(0, false);
            let now = bounds(d).unwrap();
            let wide = |b: (P, P)| b.1[0] - b.0[0];
            assert!((2..=4).contains(&(wide(now) - wide(was))) && (now.0[1], now.1[1], now.0[2], now.1[2]) == (was.0[1], was.1[1], was.0[2], was.1[2]), "{off} beside the arrow: {was:?} became {now:?}");
            assert_eq!(pose(d), start, "pulling an arrow turned the camera");
        }
        let was = bounds(d);
        let first = ends(d)[0];
        d.to(on(first) + egui::vec2(9.0, -9.0));
        d.button(0, true);
        d.button(0, false);
        assert_eq!((bounds(d), pose(d)), (was, start), "a click on the other corner only chooses it");

        d.say("a click beside does nothing to it, a drag turns the world along".into());
        let free = egui::pos2(500.0, 300.0);
        d.to(free);
        d.button(0, true);
        d.button(0, false);
        assert_eq!((bounds(d), pose(d)), (was, start));
        let ground = |d: &mut Desk, p: egui::Pos2| d.game.ray(camera::mouse_ray([p.x / 1600.0, p.y / 900.0]).unwrap(), 2048.0).map(|h| h.point);
        let to = free + egui::vec2(160.0, 60.0);
        d.button(0, true);
        d.to(free + egui::vec2(6.0, 0.0));
        let under = ground(d, free + egui::vec2(6.0, 0.0)).unwrap();
        d.to(free + egui::vec2(80.0, 30.0));
        d.to(to);
        d.button(0, false);
        d.frame();
        assert_ne!(pose(d).1, start.1);
        assert!((on(under) - to).length() < 6.0, "the ground slipped from the hand: {:?} for {to:?}", on(under));
        assert_eq!(bounds(d), was);

        d.say("round a point, and nearer to it".into());
        d.e.camera.start(start.0, start.1, start.2);
        d.frame();
        d.to(b);
        let under = ground(d, b).unwrap();
        let far = |d: &Desk| (0..3).map(|i| (d.e.camera.pos[i] - under[i]).powi(2)).sum::<f64>().sqrt();
        let was = far(d);
        let at = d.game.mouse;
        lock(&INPUT).get_or_insert_default().mouse(at, 0, true, 2);
        d.frame();
        push(d, [120.0, 0.0]);
        d.frame();
        assert!((far(d) - was).abs() < 0.01 && (on(under) - b).length() < 2.0, "it left its middle");
        assert!(d.e.camera.yaw < start.1 - 10.0, "the world goes with the hand");
        turn(d, 4.0);
        assert!(far(d) < was * 0.8, "{} of {was}", far(d));
        assert_eq!(config::with(|c| c.fly_speed), 100.0);
        lock(&INPUT).get_or_insert_default().mouse(at, 0, false, 0);
        d.frame();
        d.e.camera.start(start.0, start.1, start.2);
        d.key("enter");
        std::thread::sleep(Duration::from_millis(300));

        d.say("Shift during a stroke".into());
        d.to(b);
        d.button(1, true);
        hold(d, "left.shift", true, 1);
        assert!(moves().unwrap()[5], "Shift goes down, also while a tool works");
        d.button(1, false);
        d.frame();
        hold(d, "left.shift", false, 0);

        d.say("two clicks of the left button are a box as well".into());
        d.key("escape");
        d.hold("box_select");
        d.e.selection.clear();
        for p in [a, b] {
            d.to(p);
            d.button(0, true);
            d.button(0, false);
        }
        assert!(d.e.selection.count() > 1, "two clicks selected nothing");
        d.key("enter");

        d.say("looking with a key".into());
        hold(d, "f", true, 0);
        push(d, [100.0, 0.0]);
        hold(d, "f", false, 0);
        push(d, [100.0, 0.0]);
        assert!((d.e.camera.yaw - start.1 - 15.0).abs() < 0.01, "{}", d.e.camera.yaw);
        d.e.camera.start(start.0, start.1, start.2);
        d.frame();

        d.say("zoom".into());
        let eye = d.e.camera.pos;
        turn(d, 3.0);
        let went = eye[1] - d.e.camera.pos[1];
        assert!(went > 2.0 && went < 16.0, "zoomed down by {went}");
        std::thread::sleep(Duration::from_millis(300));
        turn(d, -3.0);
        assert!((d.e.camera.pos[1] - eye[1]).abs() < 3.0, "and back to {:?}", d.e.camera.pos);

        d.say("the keys are the player's, and the wheel leaves the speed alone".into());
        hold(d, "w", true, 0);
        assert_eq!(moves(), Some([true, false, false, false, false, false, false]));
        let high = d.e.camera.pos[1];
        std::thread::sleep(Duration::from_millis(300));
        turn(d, 3.0);
        assert!(d.e.camera.pos[1] < high - 1.0, "the wheel did not go on with a key held");
        hold(d, "f", true, 0);
        let high = d.e.camera.pos[1];
        turn(d, 3.0);
        assert!(d.e.camera.pos[1] < high - 1.0, "nor while looking around");
        hold(d, "f", false, 0);
        hold(d, "w", false, 0);
        assert_eq!((moves(), config::with(|c| c.fly_speed)), (Some([false; 7]), 100.0));

        d.say("what happened is told".into());
        d.key("delete");
        d.e.selection.clear();
        d.frame();
        d.key("delete");
        assert!(toast::texts().iter().any(|t| t == "Select blocks first"), "{:?}", toast::texts());

        d.say("Alt: a block, and the size".into());
        std::thread::sleep(Duration::from_millis(300));
        d.e.camera.start(start.0, start.1, start.2);
        d.hold("freehand_select");
        d.e.active = 1;
        let at = d.game.mouse;
        for down in [true, false] {
            lock(&INPUT).get_or_insert_default().mouse(at, 1, down, 4);
            d.frame();
        }
        assert_eq!(d.e.active, 2, "Alt and a click take the block");
        hold(d, "left.alt", true, 4);
        (0..10).for_each(|_| turn(d, 0.25));
        hold(d, "left.alt", false, 0);
        let tool = &d.e.tools[d.e.tool.unwrap()];
        assert_eq!(tool.settings()["radius"], 5, "two whole lines of a trackpad");

        d.say("the buttons the other way round".into());
        config::with(|c| c.tools_with = config::Hand::Left);
        d.hold("box_select");
        d.e.selection.clear();
        d.to(a);
        d.button(0, true);
        d.to(b);
        d.button(0, false);
        assert!(d.e.selection.count() > 1);
        let yaw = d.e.camera.yaw;
        d.say("then holding left never turns the view, with a tool or without".into());
        for tool in [d.e.tool, None] {
            let had = std::mem::replace(&mut d.e.tool, tool);
            d.to(free);
            d.button(0, true);
            d.to(free + egui::vec2(9.0, 0.0));
            d.to(to);
            d.button(0, false);
            assert_eq!(d.e.camera.yaw, yaw);
            d.e.tool = had;
        }
        assert_eq!(config::Config::default().tools_with, config::Hand::Right);
        d.to(free);
        d.button(1, true);
        d.to(free + egui::vec2(9.0, 0.0));
        d.to(to);
        d.button(1, false);
        assert!((d.e.camera.yaw - yaw).abs() > 5.0);
        config::with(|c| c.tools_with = config::Hand::Right);
    });
}

/// Every tool, operation and window as pictures side by side, all groups open and closed.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn a_block_is_found_and_escape_shuts_small_windows_first() {
    watched([1600, 900], |d| {
        d.rest();
        d.key("escape");
        d.frame();
        search::toggle(&d.e.tools, &d.e.ops, &d.e.panels, &d.e.states);
        d.rest();
        "oak log".chars().for_each(|c| lock(&INPUT).get_or_insert_default().text(c));
        d.rest();
        d.key("enter");
        d.rest();
        assert_eq!(d.e.states.text(d.e.active), "minecraft:oak_log");
        OPEN.store(true, Ordering::Release);
        // Not in the folder the tests share: one that ends takes it away.
        let script = std::env::temp_dir().join("buildedit escape test.lua");
        std::fs::write(&script, "-- Nothing.\n").unwrap();
        crate::tools::custom::window::edit(&script);
        d.rest();
        d.key("escape");
        d.rest();
        assert!(is_open(), "Escape shut the editor under a window");
        assert!(!form::float::shut_last(&d.e.ctx), "the window is still there");
        let _ = std::fs::remove_file(&script);
        welcome::again();
        d.rest();
        d.key("escape");
        d.rest();
        assert!(is_open() && !welcome::is_open(), "Escape shut the editor under the first steps");
    });
}
#[test]
#[ignore = "only draws, with SHEET=folder: test/check.sh sheet"]
fn sheets() {
    let Some(mut s) = sheet() else { return };
    watched([1500, 900], move |d| {
        let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1500.0, 900.0));
        d.rest();
        s.add(d, whole);
        s.write("start", 1500, 900);
        d.key("escape");
        config::with(|c| c.recent = ["stone", "oak_planks", "glass"].map(|b| format!("minecraft:{b}")).into());
        d.e.selection = crate::world::mask::Selection::of_box(crate::world::Bounds::of([-9, 60, 6], [12, 70, 14]));
        d.rest();
        s.add(d, whole);
        s.write("selection", 1500, 900);
        d.e.selection.clear();
        let tools: Vec<_> = d.e.tools.iter().map(|t| t.id()).collect();
        for id in tools {
            d.hold(id);
            d.say(id.into());
            let r = d.options();
            s.add(d, r);
        }
        s.write("tools", 1960, 1500);
        // Everything changed: each setting has its arrow back.
        for id in ["painter", "shape", "elevation", "smooth", "path", "noise_painter"] {
            d.hold(id);
            let n = d.e.tool.unwrap();
            let old = d.e.tools[n].settings();
            let (mut new, mut ways) = (old.clone(), Vec::new());
            flipped(&mut new);
            numbers(&old, "", &mut ways);
            ways.iter().for_each(|w| *new.pointer_mut(w).unwrap() = 300.into());
            d.e.tools[n].set_settings(&new);
            d.rest();
            let r = d.options();
            s.add(d, r);
            d.e.tools[n].set_settings(&old);
        }
        s.write("changed", 1960, 1500);
        d.e.tool = None;
        for n in 0..d.e.ops.len() {
            d.e.op = Some((n, false));
            d.say(d.e.ops[n].id().into());
            d.rest();
            if let Some(r) = d.operation() {
                s.add(d, r);
            }
        }
        d.e.op = None;
        s.write("operations", 1560, 1500);
        let panels: Vec<_> = d.e.panels.iter().filter(|p| !p.floats()).map(|p| p.id()).collect();
        for id in panels {
            d.say(id.into());
            d.e.dock = layout::first(vec2(1500.0, 830.0));
            wish(Wish::Show(id));
            d.rest();
            if let Some(r) = d.window(id) {
                s.add(d, r.expand2(vec2(6.0, 0.0)));
            }
        }
        s.write("windows", 1560, 1500);
        // What only comes up on the way: search, a held copy, menus, the script editor.
        d.e.dock = layout::first(vec2(1500.0, 830.0));
        d.say("library".into());
        widgets::choose(egui::Id::unique("sheet"));
        d.rest();
        // It keeps its size, however long it is open.
        let wide = |d: &Desk| d.e.ctx.memory(|m| m.area_rect(egui::Id::unique("buildedit choose block"))).map(|r| r.width());
        let first = wide(d);
        (0..60).for_each(|_| {
            widgets::chosen(egui::Id::unique("sheet"));
            d.frame();
        });
        assert!(first.is_some() && first == wide(d), "the library grew: {first:?} to {:?}", wide(d));
        s.add(d, egui::Rect::from_min_size(egui::pos2(370.0, 0.0), vec2(700.0, 700.0)));
        widgets::stop_choosing();
        d.rest();
        d.say("search".into());
        search::toggle(&d.e.tools, &d.e.ops, &d.e.panels, &d.e.states);
        d.rest();
        "cutoff".chars().for_each(|c| lock(&INPUT).get_or_insert_default().text(c));
        d.rest();
        let middle = egui::Rect::from_min_size(egui::pos2(368.0, 0.0), vec2(840.0, 560.0));
        s.add(d, middle);
        d.key("escape");
        d.e.selection = crate::world::mask::Selection::of_box(crate::world::Bounds::of([-9, 60, 6], [12, 70, 14]));
        d.e.placement = crate::placement::Placement::of_selection(&d.e.selection);
        d.rest();
        s.add(d, egui::Rect::from_min_size(egui::pos2(368.0, 300.0), vec2(840.0, 560.0)));
        d.e.placement = None;
        d.e.selection.clear();
        d.say("script editor".into());
        let script = d.folder.join("own.lua");
        std::fs::write(&script, "-- Lays the block in hand.\nreturn { name = \"Own\" }\n").unwrap();
        crate::tools::custom::window::edit(&script);
        d.rest();
        s.add(d, whole);
        crate::tools::custom::window::close();
        d.say("a menu".into());
        d.click(egui::pos2(120.0, 19.0), 0);
        d.rest();
        s.add(d, egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(420.0, 560.0)));
        d.close_small();
        d.click(egui::pos2(1248.0, 133.0), 1);
        d.rest();
        s.add(d, egui::Rect::from_min_size(egui::pos2(1080.0, 0.0), vec2(420.0, 560.0)));
        d.close_small();
        s.write("more", 1720, 1500);
        // A narrow window, as UI scale 2 makes it.
        d.game.size = [900, 620];
        // The first frame keeps the old widths, as when a window is made smaller.
        d.frame();
        d.e.dock = layout::first(vec2(900.0, 550.0));
        let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 620.0));
        d.e.selection = crate::world::mask::Selection::of_box(crate::world::Bounds::of([-9, 60, 6], [12, 70, 14]));
        d.hold("path");
        s.add(d, whole);
        s.write("narrow", 900, 620);
    });
}
/// The grips of its cards; the steppers of numbers are as large, but stand further right.
fn grips(d: &Desk) -> Vec<egui::Pos2> {
    let left = d.window("masks").map_or(0.0, |r| r.left());
    sized(d, 24.0, 17.0..19.0).into_iter().filter(|p| p.x < left + 60.0).collect()
}
/// The controls of the masks window that are `high` and as wide as `wide` says, from the top.
fn sized(d: &Desk, high: f32, wide: std::ops::Range<f32>) -> Vec<egui::Pos2> {
    let all = d.window("masks").map(|r| d.controls(r)).unwrap_or_default();
    all.iter().filter(|r| (r.height() - high).abs() < 0.6 && wide.contains(&r.width())).map(|r| r.center()).collect()
}
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn a_mask_is_made_by_hand() {
    watched([1600, 900], |d| {
        d.key("escape");
        wish(Wish::Show("masks"));
        d.rest();
        // Grass block at the top, dirt or stone below, air above.
        let lets = |d: &Desk| d.e.mask.clone().map(|m| [59, 62, 63, 64].map(|y| m.test(&mut crate::world::blocks::Reader::new(&Ground), &d.e.states, [0, y, 0])));
        assert_eq!(lets(d), None);
        let tile = |d: &Desk, n: usize| sized(d, 26.0, 60.0..200.0)[n];
        d.click(tile(d, 0), 0);
        assert_eq!(lets(d), Some([false, false, true, false]), "surface");
        // The pipette takes the block that is clicked in the world, and the tool nothing.
        d.click(tile(d, 0), 0);
        assert_eq!(lets(d), None);
        d.click(sized(d, 28.0, 27.0..29.0)[1], 0);
        assert!(crate::panels::masks::picking());
        d.click(egui::pos2(800.0, 450.0), 0);
        d.frame();
        assert!(!crate::panels::masks::picking());
        assert_eq!(lets(d), Some([false, true, true, false]), "what the pipette took");
        // Escape ends the pipette and nothing else.
        d.click(sized(d, 28.0, 27.0..29.0)[2], 0);
        assert!(crate::panels::masks::picking());
        d.key("escape");
        assert!(!crate::panels::masks::picking());
        // Over to the cards: the mask stays, and a dragged card gets another meaning with its frame.
        *lock(&crate::panels::masks::WANTED) = Some((1, "block = stone, or{ top, y > 80 }, y < 60"));
        d.rest();
        assert_eq!(lets(d), Some([false; 4]));
        let grips = grips(d);
        d.to(*grips.last().unwrap());
        d.button(0, true);
        d.to(grips[2] + vec2(8.0, 30.0));
        d.to(grips[2] + vec2(9.0, 30.0));
        d.button(0, false);
        d.rest();
        assert_eq!(lets(d), Some([true, false, false, false]), "stone, and top or high or low");
    });
}
#[test]
#[ignore = "only draws, with SHEET=folder: test/check.sh sheet"]
fn mask_sheets() {
    let Some(mut s) = sheet() else { return };
    watched([1500, 1250], move |d| {
        d.key("escape");
        d.frame();
        // A tall window is drawn larger.
        let scale = d.e.ctx.pixels_per_point();
        d.e.dock = layout::first(vec2(1500.0, 1180.0) / scale);
        wish(Wish::Show("masks"));
        d.rest();
        for (n, (view, text)) in [
            (0, ""),
            (0, "block = (stone, andesite), surface, y >= 64"),
            (0, "block != (@liquid, @leaves, oak_planks, glass), top, !(near(3) = water), random(40), patches(9, 30), slope <= 20, y <= 90, sky, neighbour = (stone, @logs)"),
            (0, "block = stone | surface"),
            (1, ""),
            (1, "block = (stone, andesite, dirt, cobblestone, gravel), above = @air, or{ y >= 80, and{ slope >= 45, !(near(3) = (water, @logs)) } }, !(selection | sky | wall)"),
            (1, "patches(6, 40), random(30), top, angle(45, 10), !(offset(0, -2, 0){ block = stone }), y < 90"),
            (2, "block = @stone & (slope >= 50 | y >= 120)"),
            (2, "surface & lua[[local step = $int(Step, 5, 2, 32)$\nreturn x % step == 0]] & blob"),
        ].into_iter().enumerate() {
            *lock(&crate::panels::masks::WANTED) = Some((view, text));
            d.rest();
            if let Some(r) = d.window("masks") {
                let whole = r.expand2(vec2(6.0, 0.0)) * scale;
                s.add(d, whole);
                // The rest of a long one.
                if text.len() > 60 {
                    d.to(whole.center());
                    lock(&INPUT).get_or_insert_default().scroll([0.0, -40.0]);
                    d.rest();
                    s.add(d, whole);
                }
                s.write(&format!("masks-{n}"), 800, 1200);
            }
        }
        // What opens, and a card on its way from the end into the frame.
        let part = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(760.0, 1240.0));
        *lock(&crate::panels::masks::WANTED) = Some((0, "block = (stone, dirt)"));
        d.rest();
        for (n, at) in [sized(d, 28.0, 60.0..90.0), sized(d, 28.0, 27.0..29.0)].into_iter().enumerate() {
            d.click(at[0], 0);
            d.rest();
            s.add(d, part);
            s.write(&format!("masks-menu-{n}"), 800, 1300);
            d.close_small();
        }
        *lock(&crate::panels::masks::WANTED) = Some((1, "block = stone, or{ top, y > 80 }, sky"));
        d.rest();
        let grips = grips(d);
        d.to(*grips.last().unwrap());
        d.button(0, true);
        let there = grips[2] + vec2(9.0, 30.0);
        for p in [there.to_vec2() * scale - vec2(1.0, 0.0), there.to_vec2() * scale] {
            d.to(p.to_pos2());
        }
        s.add(d, part);
        d.to(there);
        d.button(0, false);
        d.rest();
        s.add(d, part);
        s.write("masks-drag", 1600, 1300);
        let wide = sized(d, 28.0, 100.0..400.0);
        let add = wide[wide.len() - 2];
        d.click(add, 0);
        d.rest();
        for x in [30.0, 31.0] {
            d.to(((add + vec2(x, 110.0)).to_vec2() * scale).to_pos2());
        }
        d.rest();
        s.add(d, part);
        s.write("masks-add", 800, 1300);
    });
}

/// Types into the field that has the keys, as a hand does, and says what is left in it.
fn typed_in(d: &mut Desk, name: &str) {
    let id = d.e.ctx.memory(|m| m.focused()).unwrap();
    // Everything that has a name in the window, to say what came or went if the field is lost.
    let named = |d: &Desk| -> Vec<String> { d.e.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|l| l.1.iter()).filter(|w| w.interact_rect.is_positive()).map(|w| format!("{:?} {:?} {:?}", w.id, w.sense, w.rect)).collect()) };
    let first = named(d);
    let kept = |d: &Desk, what: &str| {
        if d.e.ctx.memory(|m| m.focused()) != Some(id) {
            let now = named(d);
            let (gone, new): (Vec<_>, Vec<_>) = (first.iter().filter(|w| !now.contains(w)).collect(), now.iter().filter(|w| !first.contains(w)).collect());
            panic!("{name}: {what} takes the keys away from {id:?}, now {:?}\ngone {gone:#?}\nnew {new:#?}", d.e.ctx.memory(|m| m.focused()));
        }
    };
    let chord = |d: &mut Desk, key: &str| {
        for down in [true, false] {
            lock(&INPUT).get_or_insert_default().key(&format!("key.keyboard.{key}"), down, 2, || None);
            d.frame();
        }
        lock(&INPUT).get_or_insert_default().modifiers = Default::default();
    };
    let write = |d: &mut Desk, text: &str| {
        for c in text.chars() {
            lock(&INPUT).get_or_insert_default().key(&format!("key.keyboard.{c}"), true, 0, || None);
            lock(&INPUT).get_or_insert_default().text(c);
            d.frame();
            lock(&INPUT).get_or_insert_default().key(&format!("key.keyboard.{c}"), false, 0, || None);
            d.frame();
            kept(d, &format!("typing {c}"));
        }
    };
    let holds = |d: &mut Desk, want: &str| {
        chord(d, "a");
        lock(&COPIED).clear();
        chord(d, "c");
        kept(d, "Ctrl+C");
        assert_eq!(*lock(&COPIED), want, "{name}");
    };
    chord(d, "a");
    kept(d, "Ctrl+A");
    write(d, "12345");
    for key in ["backspace", "left", "delete", "left", "up", "down", "right", "home", "end"] {
        d.key(key);
        kept(d, key);
    }
    holds(d, "123");
    d.key("end");
    // Held down: the system repeats the press.
    for _ in 0..5 {
        lock(&INPUT).get_or_insert_default().key("key.keyboard.backspace", true, 0, || None);
        d.frame();
        kept(d, "holding Backspace");
    }
    d.key("backspace");
    d.key("delete");
    kept(d, "Backspace in an empty field");
    write(d, "64");
    holds(d, "64");
}
/// Whether what has the keys is a field to type in.
fn typing(d: &Desk) -> bool {
    d.e.ctx.memory(|m| m.focused()).is_some_and(|id| egui::text_edit::TextEditState::load(&d.e.ctx, id).is_some())
}

/// Types into every field of a window; `part` shows it and says where it is.
fn type_in_each(d: &mut Desk, name: &str, found: &mut Vec<String>, mut part: impl FnMut(&mut Desk) -> Option<egui::Rect>) {
    for n in 0..150 {
        let Some(area) = part(d) else { break };
        let all = d.controls(area);
        let Some(r) = all.get(n).copied() else { break };
        let what = format!("{name}, control {n}");
        d.say(what.clone());
        d.click(r.center(), 0);
        if typing(d) {
            let tool = d.e.tool;
            typed_in(d, &what);
            found.push(name.into());
            assert!(d.e.tool == tool && history::next().is_none(), "{what}: typing did something else");
        } else if part(d).is_some_and(|a| d.controls(a).len() + 2 < all.len()) {
            // It folded something: open again.
            d.click(r.center(), 0);
        }
        d.close_small();
        d.e.placement = None;
    }
}

/// Letters, Backspace, Delete and the arrows go into the field that was clicked, for as long as
/// one likes, and do nothing to the world.
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn typing_stays_in_the_fields_of_tools() {
    watched([1600, 900], |d| {
        d.rest();
        d.key("escape");
        let mut found = Vec::new();
        // The text tool first with nothing held, then with its letters over the world.
        d.hold("text");
        for held in [false, true] {
            if held {
                d.to(egui::pos2(800.0, 450.0));
                d.button(1, true);
                d.button(1, false);
                assert!(d.e.placement.is_some());
                (0..3).for_each(|_| d.frame());
            }
            let area = d.options();
            // The only one of several lines.
            let field = d.controls(area).into_iter().find(|r| r.height() > 40.0 && r.width() > 200.0).expect("the text tool has no field");
            d.click(field.center(), 0);
            typed_in(d, "the text tool");
            let tool = d.e.tool.unwrap();
            assert_eq!(d.e.tools[tool].settings()["text"], "64");
            assert_eq!(d.e.placement.is_some(), held, "typing changed what is held");
            if held {
                (0..8).for_each(|_| d.frame());
                // Two letters of five blocks, not the four of the standard text.
                let wide = d.e.placement.as_ref().map(|p| p.clip.size.into_iter().max());
                assert_eq!(wide, Some(Some(11)), "the letters held are not those typed");
            }
        }
        d.e.placement = None;
        d.close_small();
        for id in d.e.tools.iter().map(|t| t.id()).collect::<Vec<_>>() {
            d.hold(id);
            let n = d.e.tool;
            type_in_each(d, id, &mut found, |d| {
                d.e.tool = n;
                layout::show(&mut d.e.dock, "options");
                d.frame();
                Some(d.options())
            });
        }
        assert!(found.len() > 60, "only {} fields were found", found.len());
    });
}
#[test]
#[ignore = "whole editor: test/check.sh ui"]
fn typing_stays_in_the_fields_of_windows() {
    watched([1600, 900], |d| {
        d.rest();
        d.key("escape");
        let mut found = Vec::new();
        d.e.tool = None;
        for n in 0..d.e.ops.len() {
            let id = d.e.ops[n].id();
            type_in_each(d, id, &mut found, |d| {
                d.e.op = Some((n, false));
                (0..2).for_each(|_| d.frame());
                d.operation()
            });
            d.e.op = None;
            while history::next().is_some() {}
        }
        for id in d.e.panels.iter().filter(|p| !p.floats()).map(|p| p.id()).collect::<Vec<_>>() {
            type_in_each(d, id, &mut found, |d| {
                layout::show(&mut d.e.dock, id);
                (0..2).for_each(|_| d.frame());
                d.window(id)
            });
        }
        assert!(found.len() > 25, "only {} fields were found", found.len());
    });
}
