//! The client half: the mode and its clicks, the preview, the HUD line and the radial menu.
//! Nothing here changes the world: a finished shape goes to the server as its clicks
//! (`effortless:c2s`), and the server works it out again, pays for it and places it.

use crate::core::modifiers::{self, Modifiers};
use crate::core::protocol::{Build, HELLO, Limits, ToClient, ToServer, C2S};
use crate::core::radial;
use crate::core::shapes::{self, Mode, OptionKind, Options, P};
use crate::MOD_ID;
use crate::draw;
use crate::words::{self, t};
use mod_api::*;
use std::time::{Duration, Instant};

/// Keys: id and default (Options > Controls; the labels are in assets/hub_effortless/lang). The arrows
/// and Z are free in the game and in the server's other mods.
pub const KEYS: &[(&str, &str)] = &[
    ("menu", "key.keyboard.z"),
    ("cycle", "key.keyboard.up"),
    ("undo", "key.keyboard.left"),
    ("redo", "key.keyboard.right"),
];


/// The first click picks a block within the vanilla reach.
const FIRST_REACH: f32 = 5.0;
/// Two uses closer than this are one click held down (the use key repeats every 4 ticks).
const DEBOUNCE: Duration = Duration::from_millis(220);
const HELLO_EVERY: Duration = Duration::from_secs(10);
/// Single-block mode with the use key held: a block this often (vanilla's repeat is 4 ticks).
const FAST: Duration = Duration::from_millis(100);
/// The menu key held at least this long picks on release; a shorter tap leaves the menu open.
const HOLD: Duration = Duration::from_millis(300);
/// Block outlines drawn at most; past this only the shape's box.
const MAX_OUTLINES: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hover {
    Mode(usize),
    Option(OptionKind),
    Undo,
    Redo,
    Modifier(ModKind),
    Random,
}

/// The modifier buttons of the menu (shown when the server opened the modifiers).
#[derive(Clone, Copy, Debug, PartialEq)]
enum ModKind {
    Mirror,
    Array,
    Gap,
    Radial,
    Center,
}

const MOD_KINDS: [ModKind; 5] = [ModKind::Mirror, ModKind::Array, ModKind::Gap, ModKind::Radial, ModKind::Center];
/// A mode's name on the ring: capitals, a long first word cut to four letters ("ДІАГ. СТІНА").
fn short_label(name: &str) -> String {
    let name = name.to_uppercase();
    match name.split_once(' ') {
        Some((first, rest)) if name.chars().count() > 12 => format!("{}. {rest}", first.chars().take(4).collect::<String>()),
        _ => name,
    }
}

/// Mirror planes the button steps through (bit 0 x, 1 y, 2 z) and their labels.
const MIRRORS: [(u8, &str); 6] = [(0, "вимк."), (1, "X"), (4, "Z"), (5, "X і Z"), (2, "Y"), (7, "X, Y, Z")];
const ARRAYS: [u8; 6] = [1, 2, 3, 4, 6, 8];
const GAPS: [i32; 4] = [0, 1, 2, 4];
const RADIALS: [u8; 6] = [1, 2, 3, 4, 6, 8];

/// The player's modifier choices (kept for the session; the step of an array follows the look
/// when a build is sent).
#[derive(Clone, Copy, Debug, Default)]
struct ModChoice {
    mirror: usize,
    array: usize,
    gap: usize,
    radial: usize,
    /// Twice the centre (a block's middle: odd); None until set.
    center2: Option<P>,
}

impl ModChoice {
    fn active(&self) -> bool {
        MIRRORS[self.mirror].0 != 0 || ARRAYS[self.array] > 1 || RADIALS[self.radial] > 1
    }

    /// The modifiers for a shape of these blocks, with the array stepping the way `yaw` faces.
    fn modifiers(&self, blocks: &[P], yaw: f32) -> Modifiers {
        let array = ARRAYS[self.array];
        Modifiers {
            mirror: MIRRORS[self.mirror].0,
            array: if array > 1 { array } else { 0 },
            offset: if array > 1 { modifiers::array_step(blocks, yaw, GAPS[self.gap]) } else { [0, 0, 0] },
            radial: if RADIALS[self.radial] > 1 { RADIALS[self.radial] } else { 0 },
            center2: self.center2.unwrap_or([0, 0, 0]),
        }
    }

    fn label(&self, k: ModKind) -> String {
        match k {
            ModKind::Mirror => words::f("Дзеркало: {}", &[&t(MIRRORS[self.mirror].1)]),
            ModKind::Array => match ARRAYS[self.array] {
                1 => t("Масив: вимк.").to_owned(),
                n => words::f("Масив: {} копій", &[&n]),
            },
            ModKind::Gap => words::f("Проміжок: {}", &[&GAPS[self.gap]]),
            ModKind::Radial => match RADIALS[self.radial] {
                1 => t("Радіально: вимк.").to_owned(),
                n => words::f("Радіально: {}", &[&n]),
            },
            ModKind::Center => t("Центр сюди").to_owned(),
        }
    }
}

pub struct Client {
    pub mode: Mode,
    pub options: Options,
    /// What the server allows (`modes:`); vanilla placing only until it says.
    pub allowed: Vec<Mode>,
    /// The modifiers (mirror, array, radial mirror) are open: kept for phase 3, nothing uses it yet.
    pub modifiers: bool,
    pub limits: Limits,
    mods: ModChoice,
    clicks: Vec<P>,
    face: P,
    last_click: Option<Instant>,
    hello_at: Option<Instant>,
    outgoing: Vec<String>,
    /// The held item when it is a block, and how many of it the player carries (each frame).
    held_block: Option<String>,
    /// The held block is one the server places as the game would (`orient::server_places`).
    held_simple: bool,
    /// Each block a random one of the hotbar's (the randomizer).
    random: bool,
    /// The use button is down (single-block mode places while it is held).
    use_down: bool,
    /// The last single block sent, and where.
    fast_at: Option<Instant>,
    fast_target: Option<P>,
    carried: u32,
    hover: Option<Hover>,
    note: Option<(String, Instant)>,
    /// When the menu key opened the menu: a tap leaves it open (click to choose), a hold
    /// picks what the pointer is on when the key comes up.
    menu_at: Option<Instant>,
    /// A click in the menu chose a mode: close it at the next frame (that needs `&mut Host`).
    close_menu: bool,
    /// The screen's size in GUI pixels, as last drawn.
    gui: [f32; 2],
}

impl Default for Client {
    fn default() -> Self {
        Client {
            mode: Mode::Disabled,
            options: Options::default(),
            allowed: vec![Mode::Disabled, Mode::Single],
            modifiers: false,
            limits: Limits::SURVIVAL,
            mods: ModChoice::default(),
            clicks: Vec::new(),
            face: [0, 1, 0],
            last_click: None,
            hello_at: None,
            outgoing: Vec::new(),
            held_block: None,
            held_simple: false,
            random: false,
            use_down: false,
            fast_at: None,
            fast_target: None,
            carried: 0,
            hover: None,
            note: None,
            menu_at: None,
            close_menu: false,
            gui: [0.0, 0.0],
        }
    }
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

impl Client {
    fn say(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), Instant::now()));
    }

    /// The modifiers are on and open to the player.
    fn modifying(&self) -> bool {
        self.modifiers && self.mods.active() && self.mods.center2.is_some()
    }

    /// The mode builds shapes (Disabled leaves placing to vanilla, and so does Single without
    /// modifiers: with a mirror or an array a single block is placed with its copies).
    fn shaping(&self) -> bool {
        let shape_mode = self.mode.clicks() >= 2 || self.single();
        shape_mode && self.allowed.contains(&self.mode) && self.held_block.is_some()
    }

    /// Single-block mode places through the server (quicker with the use key held, with the
    /// modifiers and the randomizer): for the blocks it places as the game would; the rest
    /// (doors, beds, wall torches, fences) the game places itself.
    fn single(&self) -> bool {
        self.mode == Mode::Single && (self.held_simple || self.modifying() || self.random)
    }

    /// One block in single-block mode where the player looks, if not just sent there.
    fn place_single(&mut self, host: &dyn ClientHost) {
        let Some(hit) = host.raycast(FIRST_REACH) else { return };
        if crate::core::orient::interactive(&hit.block.id(host)) {
            return;
        }
        let block = [hit.block_x, hit.block_y, hit.block_z];
        let face = shapes::hit_face(block, [hit.x, hit.y, hit.z]);
        let target = add(block, face);
        // The same spot again before the server's answer came back: wait for it.
        if self.fast_target == Some(target) && self.fast_at.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
            return;
        }
        let clicks = vec![target];
        let modifiers = self.modifiers_for(host, &clicks);
        let build = Build { mode: Mode::Single, options: self.options, face, clicks, modifiers, random: self.random };
        self.outgoing.push(ToServer::Build(build).encode());
        self.fast_at = Some(Instant::now());
        self.fast_target = Some(target);
    }

    /// The modifiers to send with a build of these blocks (none when they are off).
    fn modifiers_for(&self, host: &dyn ClientHost, blocks: &[P]) -> Modifiers {
        if !self.modifying() {
            return Modifiers::default();
        }
        let yaw = draw::view(host).map_or(0.0, |v| v.1);
        self.mods.modifiers(blocks, yaw)
    }

    /// The centre of the mirror at the block the player stands in (its middle).
    fn center_here(&mut self, host: &dyn ClientHost) {
        let Some((eye, _, _)) = draw::view(host) else { return };
        let feet = shapes::containing([eye[0], eye[1] - 1.62, eye[2]]);
        self.mods.center2 = Some([feet[0] * 2 + 1, feet[1] * 2 + 1, feet[2] * 2 + 1]);
        self.say(t("Центр дзеркала тут"));
    }

    fn set_mode(&mut self, mode: Mode) {
        if !self.allowed.contains(&mode) {
            self.say(words::f("«{}» ще не відкрито", &[&mode.label()]));
            return;
        }
        self.mode = mode;
        self.clicks.clear();
        self.say(words::f("Режим: {}", &[&mode.label()]));
    }

    fn cycle(&mut self) {
        let modes = &self.allowed;
        let at = modes.iter().position(|m| *m == self.mode).unwrap_or(0);
        let next = modes[(at + 1) % modes.len().max(1)];
        self.set_mode(next);
    }

    /// The eye and look of the local player, from the client state.
    fn view(host: &dyn ClientHost) -> Option<(shapes::V, shapes::V)> {
        let (eye, yaw, pitch) = draw::view(host)?;
        Some((eye, shapes::look_vec(yaw, pitch)))
    }

    /// The blocks the shape would have if the next click were made now, with the modifiers'
    /// copies.
    fn preview(&self, host: &dyn ClientHost) -> Vec<P> {
        if !self.shaping() {
            return Vec::new();
        }
        let mut clicks = self.clicks.clone();
        let shape = if clicks.is_empty() {
            // Before the first click: the block it would start at.
            if let Some(hit) = host.raycast(FIRST_REACH) {
                let block = [hit.block_x, hit.block_y, hit.block_z];
                clicks.push(add(block, shapes::hit_face(block, [hit.x, hit.y, hit.z])));
            }
            clicks
        } else {
            if let Some((eye, look)) = Self::view(host)
                && let Some(next) = shapes::next_click(self.mode, &clicks, eye, look, self.limits.reach as f64)
            {
                clicks.push(next);
            }
            shapes::blocks(self.mode, &self.options, &clicks, self.limits.axis_limit)
        };
        let m = self.modifiers_for(host, &shape);
        if !m.any() {
            return shape;
        }
        modifiers::apply(&shape, &m).into_iter().map(|(p, _)| p).collect()
    }

    // -- hooks ------------------------------------------------------------------------------

    /// The mod's keys, once a tick. The menu key opens the menu: held, letting it go picks what
    /// the pointer is on; tapped, the menu stays for a click (a second tap closes it).
    fn keys(&mut self, host: &mut dyn ClientHost) {
        let open = host.mod_screen() == Some(MOD_ID);
        if !open {
            self.menu_at = None;
        } else if let Some(at) = self.menu_at {
            let down = host.mod_key(MOD_ID, KEYS[0].0).is_some_and(|(key, _)| host.is_key_down(&key));
            if !down {
                self.menu_at = None;
                if at.elapsed() >= HOLD {
                    if let Some(Hover::Mode(i)) = self.hover
                        && let Some(m) = self.allowed.get(i).copied()
                    {
                        self.set_mode(m);
                    }
                    self.close_menu = true;
                }
            }
        }
        if host.consume_click(MOD_ID, KEYS[0].0) && !open {
            self.hover = None;
            if host.mod_screen_open(MOD_ID) {
                self.menu_at = Some(Instant::now());
            } else {
                self.say(t("Меню не відкривається поверх цього екрана"));
            }
        }
        if host.consume_click(MOD_ID, KEYS[1].0) {
            self.cycle();
        }
        if host.consume_click(MOD_ID, KEYS[2].0) {
            self.outgoing.push(ToServer::Undo.encode());
        }
        if host.consume_click(MOD_ID, KEYS[3].0) {
            self.outgoing.push(ToServer::Redo.encode());
        }
    }

    /// A key pressed over the menu: the menu's own key closes a menu left open by a tap.
    pub fn screen_key(&mut self, host: &dyn ClientHost, key: &str, repeat: bool) -> bool {
        let ours = host.mod_key(MOD_ID, KEYS[0].0).is_some_and(|(k, _)| k == key);
        if ours && !repeat && self.menu_at.is_none() {
            self.close_menu = true;
        }
        ours
    }

    /// The use key makes the clicks of a shape instead of placing one block; the attack key
    /// drops a shape begun.
    pub fn interaction_key(&mut self, host: &mut dyn ClientHost, button: i32, held: bool) -> Flow {
        if button == 0 && !self.clicks.is_empty() {
            self.clicks.clear();
            self.say(t("Побудову скасовано"));
            return Flow::Cancel;
        }
        if button != 1 {
            return Flow::Continue;
        }
        // A click on a chest, a door or a machine opens it, as without the mod.
        let on_interactive = host.raycast(FIRST_REACH).is_some_and(|h| crate::core::orient::interactive(&h.block.id(&*host)));
        if self.single() && self.allowed.contains(&self.mode) && self.held_block.is_some() && !on_interactive {
            // Placed by the server; held down, `frame` goes on placing.
            self.use_down = true;
            self.place_single(&*host);
            return Flow::Cancel;
        }
        if !self.shaping() {
            self.clicks.clear();
            return Flow::Continue;
        }
        if held || self.last_click.is_some_and(|t| t.elapsed() < DEBOUNCE) {
            return Flow::Cancel;
        }
        if self.clicks.is_empty() {
            let Some(hit) = host.raycast(FIRST_REACH) else {
                return Flow::Continue;
            };
            if crate::core::orient::interactive(&hit.block.id(&*host)) {
                return Flow::Continue;
            }
            let block = [hit.block_x, hit.block_y, hit.block_z];
            let face = shapes::hit_face(block, [hit.x, hit.y, hit.z]);
            self.face = face;
            self.clicks.push(add(block, face));
        } else {
            let Some((eye, look)) = Self::view(&*host) else {
                return Flow::Cancel;
            };
            match shapes::next_click(self.mode, &self.clicks, eye, look, self.limits.reach as f64) {
                Some(p) => self.clicks.push(p),
                // Aimed where the shape can't go: the click does nothing.
                None => return Flow::Cancel,
            }
        }
        self.last_click = Some(Instant::now());
        if self.clicks.len() >= self.mode.clicks() {
            let clicks = std::mem::take(&mut self.clicks);
            let shape = shapes::blocks(self.mode, &self.options, &clicks, self.limits.axis_limit);
            let modifiers = self.modifiers_for(&*host, &shape);
            let build = Build { mode: self.mode, options: self.options, face: self.face, clicks, modifiers, random: self.random };
            let n = if modifiers.any() { modifiers::apply(&shape, &modifiers).len() } else { shape.len() };
            if n as u32 > self.limits.max_blocks {
                self.say(words::f("Забагато блоків: {} (можна {})", &[&n, &self.limits.max_blocks]));
            } else {
                self.outgoing.push(ToServer::Build(build).encode());
            }
        }
        Flow::Cancel
    }

    /// Once a tick: the keys, what is held, the hello, and the messages waiting.
    pub fn tick(&mut self, host: &mut dyn ClientHost) {
        self.keys(host);
        if std::mem::take(&mut self.close_menu) && host.mod_screen() == Some(MOD_ID) {
            host.mod_screen_close(MOD_ID);
            self.hover = None;
        }
        let held = if self.mode == Mode::Disabled { None } else { draw::held_block(&*host) };
        self.carried = held.as_ref().map_or(0, |h| h.1);
        self.held_block = held.map(|h| h.0);
        self.held_simple = self.held_block.as_deref().is_some_and(crate::core::orient::server_places);
        if self.use_down && !host.is_key_down("key.mouse.right") {
            self.use_down = false;
        }
        if self.use_down && host.playing() && self.single() && self.allowed.contains(&self.mode) && self.held_block.is_some() {
            if self.fast_at.is_none_or(|t| t.elapsed() >= FAST) {
                self.place_single(&*host);
            }
        } else if !host.playing() {
            self.use_down = false;
        }
        if self.hello_at.is_none_or(|t| t.elapsed() >= HELLO_EVERY) {
            if draw::send(host, HELLO) {
                self.hello_at = Some(Instant::now());
            } else {
                // Not on a server with this mod (or not joined yet): vanilla only.
                self.hello_at = None;
                self.allowed = vec![Mode::Disabled, Mode::Single];
            }
        }
        for message in std::mem::take(&mut self.outgoing) {
            if !draw::send(host, &message) {
                self.say(t("Сервер не має Effortless Building"));
            }
        }
        if !self.allowed.contains(&self.mode) {
            self.mode = Mode::Disabled;
            self.clicks.clear();
        }
    }

    pub fn net_from_server(&mut self, data: &[u8]) {
        match ToClient::decode(data) {
            Some(ToClient::Modes(m, modifiers)) => {
                self.allowed = m;
                self.modifiers = modifiers;
            }
            Some(ToClient::Limits(l)) => self.limits = l,
            Some(ToClient::Say(line, values)) => {
                let values: Vec<String> = values.iter().map(|v| words::f(v, &[])).collect();
                let refs: Vec<&dyn std::fmt::Display> = values.iter().map(|v| v as &dyn std::fmt::Display).collect();
                self.say(words::f(&line, &refs));
            }
            None => {}
        }
    }

    pub fn reset(&mut self) {
        self.clicks.clear();
        self.hello_at = None;
        self.allowed = vec![Mode::Disabled, Mode::Single];
        self.modifiers = false;
    }

    /// The preview: each block's outline (green while the player has blocks for it, red past
    /// that in survival), and the shape's box.
    pub fn preview_lines(&self, host: &dyn ClientHost, primitives: &mut draw::Primitives) {
        let blocks = self.preview(host);
        self.draw_modifiers(primitives, &blocks);
        let Some((lo, hi)) = shapes::bounds(&blocks) else { return };
        let short = |i: usize| self.limits.max_blocks < Limits::CREATIVE.max_blocks && i as u32 >= self.carried;
        if blocks.len() <= MAX_OUTLINES {
            for (i, p) in blocks.iter().enumerate() {
                let color = if short(i) { 0xC0FF_4040 } else { 0xC040_FF60 };
                let min = [p[0] as f64 + 0.02, p[1] as f64 + 0.02, p[2] as f64 + 0.02];
                let max = [p[0] as f64 + 0.98, p[1] as f64 + 0.98, p[2] as f64 + 0.98];
                primitives.box_outline(min, max, color, 1.5, false);
            }
        }
        let min = [lo[0] as f64, lo[1] as f64, lo[2] as f64];
        let max = [hi[0] as f64 + 1.0, hi[1] as f64 + 1.0, hi[2] as f64 + 1.0];
        primitives.box_outline(min, max, 0xFFFF_FFFF, 2.0, true);
        if blocks.len() > 1 {
            let top = [(min[0] + max[0]) / 2.0, max[1] + 0.6, (min[2] + max[2]) / 2.0];
            let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
            let label = format!("{}  {}×{}×{}", words::f("{} блоків", &[&blocks.len()]), size[0], size[1], size[2]);
            primitives.label(top, &label);
        }
    }

    /// The modifiers' centre (a small box) and their mirror planes (thin boxes across the
    /// preview), while a mirror or radial mirror is on.
    fn draw_modifiers(&self, primitives: &mut draw::Primitives, blocks: &[P]) {
        if !self.modifiers || !self.mods.active() || self.mode == Mode::Disabled {
            return;
        }
        let Some(c2) = self.mods.center2 else { return };
        let c = [c2[0] as f64 / 2.0, c2[1] as f64 / 2.0, c2[2] as f64 / 2.0];
        let mirror = MIRRORS[self.mods.mirror].0;
        if mirror == 0 && RADIALS[self.mods.radial] <= 1 {
            return;
        }
        primitives.box_outline([c[0] - 0.15, c[1] - 0.15, c[2] - 0.15], [c[0] + 0.15, c[1] + 0.15, c[2] + 0.15], 0xFFFF_D040, 2.0, true);
        // The planes reach a little past the preview (or 8 blocks round the centre).
        let (lo, hi) = shapes::bounds(blocks).map_or(
            ([c[0] - 8.0, c[1] - 8.0, c[2] - 8.0], [c[0] + 8.0, c[1] + 8.0, c[2] + 8.0]),
            |(lo, hi)| {
                (
                    [lo[0].min(c[0] as i32) as f64 - 1.0, lo[1].min(c[1] as i32) as f64 - 1.0, lo[2].min(c[2] as i32) as f64 - 1.0],
                    [hi[0].max(c[0] as i32) as f64 + 2.0, hi[1].max(c[1] as i32) as f64 + 2.0, hi[2].max(c[2] as i32) as f64 + 2.0],
                )
            },
        );
        let colors = [0xA0FF_6060u32, 0xA060_FF60, 0xA060_80FF];
        for axis in 0..3 {
            if mirror & (1 << axis) == 0 {
                continue;
            }
            let (mut a, mut b) = (lo, hi);
            a[axis] = c[axis] - 0.01;
            b[axis] = c[axis] + 0.01;
            primitives.box_outline(a, b, colors[axis], 1.5, false);
        }
        if RADIALS[self.mods.radial] > 1 {
            // The radial mirror's axis: a thin vertical box through the centre.
            primitives.box_outline([c[0] - 0.02, lo[1], c[2] - 0.02], [c[0] + 0.02, hi[1], c[2] + 0.02], 0xFFFF_D040, 1.5, false);
        }
    }

    /// One line above the hotbar: the mode, the click it waits for, the blocks and the stock.
    pub fn hud(&self, batch: &mut dyn DrawContext) {
        let [w, h] = batch.size();
        let mut line = String::new();
        if self.mode != Mode::Disabled {
            line = format!("Effortless: {}", self.mode.label());
            if self.mode.clicks() >= 2 {
                line.push_str(&format!("  {}", words::f("клік {}/{}", &[&(self.clicks.len() + 1), &self.mode.clicks()])));
                if self.held_block.is_none() {
                    line.push_str(&format!("  {}", t("(візьміть блок у руку)")));
                } else if self.limits.max_blocks < Limits::CREATIVE.max_blocks {
                    line.push_str(&format!("  {}", words::f("є {}", &[&self.carried])));
                }
            }
            if self.random {
                line.push_str(&format!("  {}", t("[випадково з хотбару]")));
            }
            if self.modifiers && self.mods.active() {
                let mut on = Vec::new();
                if MIRRORS[self.mods.mirror].0 != 0 {
                    on.push(words::f("дзеркало {}", &[&t(MIRRORS[self.mods.mirror].1)]));
                }
                if ARRAYS[self.mods.array] > 1 {
                    on.push(words::f("масив ×{}", &[&ARRAYS[self.mods.array]]));
                }
                if RADIALS[self.mods.radial] > 1 {
                    on.push(words::f("радіально ×{}", &[&RADIALS[self.mods.radial]]));
                }
                line.push_str(&format!("  [{}]", on.join(", ")));
                if self.mods.center2.is_none() {
                    line.push_str(&format!(" {}", t("(центр: «Центр сюди» у меню)")));
                }
            }
        }
        if let Some((note, at)) = &self.note
            && at.elapsed() < Duration::from_secs(3)
        {
            line = note.clone();
        }
        if line.is_empty() {
            return;
        }
        let tw = batch.text_width(&line);
        let x = ((w - tw) / 2.0).round();
        let y = h - 72.0;
        // As the perk screen's bars: dark glass, pale text.
        batch.fill([x - 4.0, y - 3.0, tw + 8.0, 14.0], 0xB804_060A);
        batch.fill([x - 4.0, y + 11.0, tw + 8.0, 1.0], 0x803A_4458);
        batch.text(&line, [x, y], 0xFFE8_EEF6, true);
    }

    // -- the radial menu ----------------------------------------------------------------------

    fn layout(&self, gui: [f32; 2]) -> (Vec<[f32; 4]>, Vec<(Hover, [f32; 4])>) {
        let c = [gui[0] / 2.0, gui[1] / 2.0];
        let opts = self.mode.options();
        let right = radial::column(c[0] + radial::OUTER + 16.0, c[1] - 30.0, 120.0, 16.0, 3.0, opts.len());
        let mods: &[ModKind] = if self.modifiers { &MOD_KINDS } else { &[] };
        let count = 3 + mods.len();
        let top = c[1] - (count as f32 * 19.0) / 2.0;
        let left = radial::column(c[0] - radial::OUTER - 16.0 - 110.0, top, 110.0, 16.0, 3.0, count);
        let mut buttons: Vec<(Hover, [f32; 4])> = opts.iter().zip(right).map(|(k, r)| (Hover::Option(*k), r)).collect();
        buttons.push((Hover::Undo, left[0]));
        buttons.push((Hover::Redo, left[1]));
        buttons.push((Hover::Random, left[2]));
        for (k, r) in mods.iter().zip(left.iter().skip(3)) {
            buttons.push((Hover::Modifier(*k), *r));
        }
        let ring: Vec<[f32; 4]> = (0..self.allowed.len())
            .map(|i| {
                let p = radial::sector_center(c, i, self.allowed.len(), (radial::INNER + radial::OUTER) / 2.0);
                [p[0] - 34.0, p[1] - 7.0, 68.0, 14.0]
            })
            .collect();
        (ring, buttons)
    }

    pub fn screen_render_post(&mut self, batch: &mut dyn DrawContext, mouse: [f32; 2]) {
        let gui = batch.size();
        self.gui = gui;
        let c = [gui[0] / 2.0, gui[1] / 2.0];
        let (ring, buttons) = self.layout(gui);
        self.hover = radial::sector_at(c, mouse, self.allowed.len(), radial::OUTER + 30.0)
            .map(Hover::Mode)
            .or_else(|| buttons.iter().find(|(_, r)| radial::inside(*r, mouse)).map(|(h, _)| *h));
        // The ring, in the manner of the perk screen: a night glow, a thin silver circle and a
        // star for each mode; the chosen one shines warm, the hovered one white and underlined.
        for k in 0..4 {
            disc(batch, c, radial::OUTER * (1.25 - 0.15 * k as f32) + 20.0, 0x2004_060A);
        }
        let mid = (radial::INNER + radial::OUTER) / 2.0;
        circle(batch, c, mid, 0x705A_6478);
        disc(batch, c, 2.5, 0xFFE6_EEFA);
        let n = self.allowed.len();
        for i in 0..ring.len() {
            let m = self.allowed[i];
            let hovered = self.hover == Some(Hover::Mode(i));
            let chosen = m == self.mode;
            let p = radial::sector_center(c, i, n, mid);
            let (star, glow) = if chosen { (0xFFFF_F2D2, 0x40FF_E6A0) } else if hovered { (0xFFFF_FFFF, 0x40B8_D4FF) } else { (0xFF9A_A6BC, 0x209C_C0F0) };
            disc(batch, p, 9.0, glow);
            disc(batch, p, 2.5, star);
            let label = short_label(m.label());
            let tw = batch.text_width(&label);
            let color = if hovered { 0xFFFF_FFFFu32 } else if chosen { 0xFFFF_E6A0 } else { 0xFFC4_CAD4 };
            // Out from the ring, so the names of a full ring don't run into each other.
            let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
            let (lx, ly) = if dx.abs() < mid * 0.2 {
                (p[0] - tw / 2.0, if dy < 0.0 { p[1] - 15.0 } else { p[1] + 7.0 })
            } else {
                (if dx > 0.0 { p[0] + 7.0 } else { p[0] - 7.0 - tw }, p[1] - 4.0)
            };
            let (lx, ly) = (lx.round(), ly.round());
            batch.text(&label, [lx, ly], color, true);
            if hovered {
                batch.fill([lx, ly + 9.0, tw - 1.0, 1.0], 0xFFE6_EEFA);
            }
        }
        // The modes not open yet, greyed, under the ring.
        let locked: Vec<&str> = Mode::ALL.iter().filter(|m| !self.allowed.contains(m)).map(|m| m.label()).collect();
        if !locked.is_empty() {
            let text = words::f("Закрито: {}", &[&locked.join(", ")]);
            let tw = batch.text_width(&text);
            batch.text(&text, [(c[0] - tw / 2.0).round(), c[1] + radial::OUTER + 24.0], 0x6E78_8C, true);
        }
        for (h, r) in &buttons {
            let label = match h {
                Hover::Option(k) => self.options.label(*k).to_owned(),
                Hover::Undo => t("Скасувати").to_owned(),
                Hover::Redo => t("Повернути").to_owned(),
                Hover::Random => words::f("Випадково: {}", &[&t(if self.random { "так" } else { "ні" })]),
                Hover::Modifier(k) => self.mods.label(*k),
                Hover::Mode(_) => String::new(),
            };
            let on = match h {
                Hover::Modifier(ModKind::Mirror) => MIRRORS[self.mods.mirror].0 != 0,
                Hover::Modifier(ModKind::Array) => ARRAYS[self.mods.array] > 1,
                Hover::Modifier(ModKind::Radial) => RADIALS[self.mods.radial] > 1,
                Hover::Random => self.random,
                _ => false,
            };
            let hot = self.hover == Some(*h);
            batch.fill(*r, if hot { 0xE014_1A26 } else { 0xC80A_0E16 });
            batch.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], if hot { 0xFFE6_EEFA } else { 0xFF3A_4458 });
            let color = if hot { 0xFFFF_FFFFu32 } else if on { 0xFFFF_E6A0 } else { 0xFFC4_CAD4 };
            batch.text(&label, [r[0] + 4.0, r[1] + 4.0], color, true);
        }
    }

    /// A click in the menu: a mode, an option, undo or redo.
    pub fn menu_click(&mut self, host: &dyn ClientHost, mouse: [f32; 2]) {
        let gui = self.gui;
        let c = [gui[0] / 2.0, gui[1] / 2.0];
        let (_, buttons) = self.layout(gui);
        if let Some(i) = radial::sector_at(c, mouse, self.allowed.len(), radial::OUTER + 30.0) {
            let m = self.allowed[i];
            self.set_mode(m);
            // A mode chosen by a click: the menu has done its job.
            self.close_menu = true;
            return;
        }
        match buttons.iter().find(|(_, r)| radial::inside(*r, mouse)).map(|(h, _)| *h) {
            Some(Hover::Option(k)) => {
                self.options.cycle(k);
                self.clicks.clear();
            }
            Some(Hover::Undo) => self.outgoing.push(ToServer::Undo.encode()),
            Some(Hover::Redo) => self.outgoing.push(ToServer::Redo.encode()),
            Some(Hover::Random) => {
                self.random = !self.random;
                self.say(t(if self.random { "Кожен блок — випадковий з хотбару" } else { "Блок з руки" }));
            }
            Some(Hover::Modifier(k)) => {
                match k {
                    ModKind::Mirror => self.mods.mirror = (self.mods.mirror + 1) % MIRRORS.len(),
                    ModKind::Array => self.mods.array = (self.mods.array + 1) % ARRAYS.len(),
                    ModKind::Gap => self.mods.gap = (self.mods.gap + 1) % GAPS.len(),
                    ModKind::Radial => self.mods.radial = (self.mods.radial + 1) % RADIALS.len(),
                    ModKind::Center => self.center_here(host),
                }
                // A mirror or radial mirror turned on with no centre yet: here.
                let needs = MIRRORS[self.mods.mirror].0 != 0 || RADIALS[self.mods.radial] > 1 || ARRAYS[self.mods.array] > 1;
                if needs && self.mods.center2.is_none() {
                    self.center_here(host);
                }
                self.clicks.clear();
            }
            _ => {}
        }
    }
}

/// A filled circle, as the perk screen draws its stars.
fn disc(batch: &mut dyn DrawContext, c: [f32; 2], r: f32, argb: u32) {
    let segments = if r > 30.0 { 32 } else { 14 };
    let point = |i: usize| {
        let a = std::f32::consts::TAU * i as f32 / segments as f32;
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    };
    for i in 0..segments {
        let (a, b) = (point(i), point(i + 1));
        batch.quad([c, a, b, b], argb);
    }
}

/// A thin circle.
fn circle(batch: &mut dyn DrawContext, c: [f32; 2], r: f32, argb: u32) {
    const SEGMENTS: usize = 48;
    for i in 0..SEGMENTS {
        let a0 = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / SEGMENTS as f32;
        let (p, q) = ([c[0] + r * a0.cos(), c[1] + r * a0.sin()], [c[0] + r * a1.cos(), c[1] + r * a1.sin()]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let len = dx.hypot(dy).max(0.01);
        let (nx, ny) = (-dy / len * 0.5, dx / len * 0.5);
        batch.quad([[p[0] + nx, p[1] + ny], [q[0] + nx, q[1] + ny], [q[0] - nx, q[1] - ny], [p[0] - nx, p[1] - ny]], argb);
    }
}
