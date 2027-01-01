//! The editor's screen. The game's frame calls [`frame`] with the client's game before it draws:
//! egui runs there, tools get the mouse, and what they want drawn is left in [`paint::FRAME`]
//! (windows) and [`OVERLAY`] (world) for the drawing hooks.
mod bar;
mod biomes;
pub mod camera;
pub mod config;
pub mod form;
pub mod icons;
pub mod input;
pub mod keys;
pub mod layout;
mod library;
pub mod measure;
mod menu;
pub mod numbers;
pub mod paint;
pub mod presets;
pub mod server;
mod search;
mod welcome;
mod status;
pub mod theme;
pub mod toast;
pub mod thumbnail;
mod toolbox;
pub mod versions;
mod views;
pub mod widgets;

use crate::api::{BlockMask, Client, Cx, Operation, Overlay, Panel, Phase, Pointer, Ray, Tool};
use crate::world::edit::Edit;
use crate::world::history::{self, Answer, History};
use crate::world::mask::Selection;
use crate::placement::{Placement, Take};
use crate::world::clip::Clip;
use crate::world::mesh;
use crate::world::states::States;
use crate::{EDITOR_KEY, ID, tuning};
use egui::{Key, PointerButton, Sense, vec2};
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, TabViewer};
use layout::Tab;
use mod_api::{ClientHost, Flow};
pub use status::grouped;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use views::{Spot, Views};
use widgets::Dragged;

static OPEN: AtomicBool = AtomicBool::new(false);
static LEFT: AtomicBool = AtomicBool::new(false);
/// egui points per GUI pixel, as bits: input events arrive in GUI pixels.
static POINTS: AtomicU32 = AtomicU32::new(0x3F80_0000);
static INPUT: Mutex<Option<input::Input>> = Mutex::new(None);
static POSE: Mutex<([f64; 3], f32, f32)> = Mutex::new(([0.0; 3], 0.0, 0.0));
/// The movement keys held in the editor, for the game's own player.
static MOVES: Mutex<camera::Held> = Mutex::new([false; 7]);
/// Where all of `b` is seen, looking the same way as before but never up from below.
fn whole_of(b: crate::world::Bounds, yaw: f32, pitch: f32) -> Spot {
    let size: [f64; 3] = std::array::from_fn(|i| f64::from(b.max[i]) - f64::from(b.min[i]) + 1.0);
    let far = (size.iter().map(|v| v * v).sum::<f64>().sqrt() * 1.1 + 4.0).min(400.0);
    let pitch = pitch.clamp(20.0, 80.0);
    let way = camera::facing(yaw, pitch);
    Spot { pos: std::array::from_fn(|i| f64::from(b.min[i]) + size[i] / 2.0 - way[i] * far), yaw, pitch }
}
/// When the game last closed the editor by itself.
static TAKEN: Mutex<Option<Instant>> = Mutex::new(None);
static TOGGLED: Mutex<bool> = Mutex::new(false);
static COMMANDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static EDITOR: Mutex<Option<Editor>> = Mutex::new(None);
/// What the world pass draws; None hides it.
pub static OVERLAY: Mutex<Option<Overlay>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// The player left the world or server; a change of dimension is no leaving.
pub fn left() {
    LEFT.store(true, Ordering::Release);
}
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}
/// The game closed the screen: `closed` came first if we did it.
pub fn taken() {
    if is_open() {
        *lock(&TAKEN) = Some(Instant::now());
        closed();
    }
}
pub fn closed() {
    OPEN.store(false, Ordering::Release);
}
/// The player's eyes, which are the editor's camera.
pub fn pose() -> Option<([f64; 3], f32, f32)> {
    is_open().then(|| *lock(&POSE))
}
/// The movement keys as the editor hands them to the player; None while it is shut.
pub fn moves() -> Option<camera::Held> {
    is_open().then(|| *lock(&MOVES))
}
/// Blocks do not stop the player: in the editor, in one's own world, until they are told to.
pub fn passes() -> bool {
    is_open() && config::OWN_WORLD.load(Ordering::Relaxed) && !config::with(|c| c.collide)
}
pub fn command(text: &str) {
    lock(&COMMANDS).push(text.to_owned());
}
/// Gives an event to the open editor; `f` gets the points per GUI pixel too.
pub fn input(_: &dyn ClientHost, f: impl FnOnce(&mut input::Input, f32)) -> Flow {
    if !is_open() {
        return Flow::Continue;
    }
    f(lock(&INPUT).get_or_insert_default(), f32::from_bits(POINTS.load(Ordering::Relaxed)));
    Flow::Cancel
}
/// The keys held now, for the keybind window.
pub fn peek<T>(f: impl FnOnce(&input::Input) -> T) -> T {
    f(lock(&INPUT).get_or_insert_default())
}
pub fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: i64) -> Flow {
    // The editor's own key closes it too; a repeat of the press that opened it does not.
    if is_open() && host.mod_key(ID, EDITOR_KEY).is_some_and(|k| k.0 == key) {
        *lock(&TOGGLED) = !lock(&INPUT).as_ref().is_some_and(|i| i.down(key));
    }
    input(host, |i, _| i.key(key, true, modifiers, || clipboard_text(host)))
}

/// What windows and menus ask of the editor; done after the frame's windows are drawn.
pub enum Wish {
    /// An action of `keys.rs`, or `tool.<id>`, `operation.<id>`.
    Action(String),
    /// Takes a tool in hand, if it is not already.
    Tool(&'static str),
    Toggle(&'static str),
    Show(&'static str),
    /// Loads a blueprint and puts it in front of the camera.
    Place(std::path::PathBuf),
    /// Takes a block in hand.
    Block(u32),
    Layout(Arrange),
    NewView,
    /// Turns the camera to a place.
    LookAt([f64; 3]),
    OpenImage,
    Close,
}
pub enum Arrange {
    Keep,
    Restore,
    First,
    Copy,
    Paste,
}
static WISHES: Mutex<Vec<Wish>> = Mutex::new(Vec::new());
pub fn wish(w: Wish) {
    lock(&WISHES).push(w);
}
/// A line for the user, shown over the world for a while.
pub fn say(text: impl Into<String>) {
    toast::push(text.into());
}
const HELP: &[&str] = &[
    "/buildedit open, /buildedit close: the editor (also its key)",
    "/buildedit reset layout: every window back to its place",
    "/buildedit block_drops [on|off]: broken blocks drop items",
    "/buildedit trampling [on|off]: farmland is trampled",
    "/buildedit invulnerable [on|off]: players take no damage",
    "/buildedit gravity [on|off]: sand, gravel and the like fall",
];
/// The last text copied here, for where the system's clipboard is out of reach.
static COPIED: Mutex<String> = Mutex::new(String::new());
fn clipboard_text(host: &dyn ClientHost) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        return host.clipboard_text().filter(|t| !t.is_empty());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = host;
        let local = lock(&COPIED).clone();
        (!local.is_empty()).then_some(local)
    }
}
pub fn copy_text(host: &mut dyn ClientHost, text: &str) {
    *lock(&COPIED) = text.to_owned();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = host.set_clipboard_text(text);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = host;
    }
}
pub fn pasted_text(host: &dyn ClientHost) -> String {
    clipboard_text(host).unwrap_or_else(|| lock(&COPIED).clone())
}
/// A line in the player's chat.
/// What the windows have: all but the tool rail and the two bars.
fn inner(points: egui::Vec2) -> egui::Vec2 {
    points - vec2(if config::with(|c| c.rail) { toolbox::wide() } else { 0.0 }, 68.0)
}
pub(crate) fn tell(game: &mut dyn Client, line: String) {
    if let Err(e) = game.host().chat_line(mod_api::Text::literal(line)) {
        log::warn!("no chat line: {e:?}");
    }
}
/// A block was used: it goes to the front of the palette's row of recent ones.
fn used(states: &States, state: u32) {
    let text = states.text(state);
    if widgets::item_of(states, state).is_some() {
        config::with(|c| {
            c.recent.retain(|b| *b != text);
            c.recent.insert(0, text);
            c.recent.truncate(tuning::RECENT);
        });
    }
}

/// The parts of the editor tools and windows may change.
macro_rules! cx {
    ($e:ident, $game:expr) => {
        Cx {
            game: &mut *$game,
            dimension: &$e.dimension,
            selection: &mut $e.selection,
            history: &mut $e.history,
            active: &mut $e.active,
            mix: &mut $e.mix,
            states: &$e.states,
            mask: &mut $e.mask,
            clipboard: &mut $e.clipboard,
            placement: &mut $e.placement,
            camera: &mut $e.camera,
        }
    };
}

#[cfg(test)]
mod whole;

/// What the mouse does since its button went down over the world.
enum Drag {
    Use,
    /// As the game does outside the editor.
    Look,
    /// The world is turned by hand and stays under the mouse: where that was last, and since when
    /// it is only a click.
    Turn([f32; 2], Option<Instant>),
    /// Round a point.
    Orbit([f64; 3]),
    /// The point under the mouse.
    Pan([f64; 3]),
    /// The radius at the start, and how far the mouse went.
    Radius(f64, f64),
    /// A block taken from the world, and where; without a place once it is on its way to a slot.
    Carry(u32, Option<[f32; 2]>),
}
/// What the wheel does over the world until it rests.
#[derive(Clone, Copy, PartialEq)]
enum Wheel {
    Zoom,
    Size,
    Nothing,
}
/// How much the game's settings speed up the mouse and turn it round, against its 50 %.
fn turning(o: &mod_api::ClientInputOptions) -> [f64; 2] {
    let v = f64::from(o.sensitivity) * 0.6 + 0.2;
    let by = v * v * v * 8.0;
    [if o.invert_x { -by } else { by }, if o.invert_y { -by } else { by }]
}
/// The sprint key as a switch. It counts at once, and is taken back if it turns out to be part of
/// a shortcut like Ctrl+Z or Ctrl+click.
#[derive(Default)]
struct Tap {
    down: bool,
    flipped: bool,
}
impl Tap {
    fn step(&mut self, down: bool, used: bool) -> bool {
        let fresh = down && !self.down;
        self.down = down;
        if fresh && !used {
            self.flipped = true;
            return true;
        }
        let back = used && down && self.flipped;
        self.flipped &= down && !back;
        back
    }
}
struct Editor {
    tap: Tap,
    ctx: egui::Context,
    dock: DockState<Tab>,
    panels: Vec<Box<dyn Panel>>,
    tools: Vec<Box<dyn Tool>>,
    tool: Option<usize>,
    ops: Vec<Box<dyn Operation>>,
    /// The operation whose window is open, and whether it just opened.
    op: Option<(usize, bool)>,
    selection: Selection,
    /// The selection's revision its mesh was made from.
    meshed: u64,
    mesh: Arc<Vec<mesh::Quad>>,
    history: History,
    active: u32,
    mix: crate::mix::Mix,
    states: Arc<States>,
    mask: Option<Arc<dyn BlockMask>>,
    clipboard: Option<Arc<Clip>>,
    placement: Option<Placement>,
    camera: camera::Camera,
    views: Views,
    dimension: String,
    /// What the mouse does, and its button; None is the key for looking around.
    drag: Option<(Drag, Option<PointerButton>)>,
    /// Pixels a press went before it turns the camera; None once it does.
    slack: Option<[f64; 2]>,
    /// Factors of the game's own mouse settings, right and down.
    turning: [f64; 2],
    wheel: Option<(Wheel, Instant)>,
    /// Lines still to zoom, and the part of a line that changes the size of a tool.
    zooming: f64,
    sizing: f64,
    motion: Option<[f64; 2]>,
    /// Motion a test asks for.
    pushed: [f64; 2],
    cursor: [f32; 2],
    /// The window's size in points, zero before the first frame.
    points: egui::Vec2,
    /// The block under the mouse, for the status bar.
    under: Option<crate::world::P>,
    /// Microseconds the windows take a frame, smoothed (`/buildedit state`).
    cost: f32,
    /// Where the steadied tool is, 0 to 1 across the window.
    steady: Option<[f32; 2]>,
    /// The server was asked to let the player fly.
    floats: bool,
    /// The game's view before the editor opened: it works in first person.
    person: Option<mod_api::CameraType>,
    /// Blocks selected, as last told.
    told: usize,
    look: Option<config::Look>,
    started: Instant,
    last: Instant,
    saved: Instant,
    /// Keys to show, with the time they came.
    typed: Vec<(String, Instant)>,
    bench: Option<crate::bench::Bench>,
    /// `/buildedit open`, once the chat has closed.
    wanted: Option<Instant>,
    /// When the dimension last changed.
    travelled: Option<Instant>,
    /// The world its undo steps belong to.
    world: String,
    /// `/buildedit click` and `/buildedit texts`: what to look for in the next frame's windows.
    seek: Option<Seek>,
    /// The tool in hand, and the one before it.
    before: (Option<usize>, Option<usize>),
    /// The operation run last, for "Repeat operation".
    ran: Option<usize>,
}
/// A click a test asks for on a text of the windows; an empty text lists all.
struct Seek {
    text: String,
    button: i64,
    by: [f32; 2],
    /// Takes the text drawn first (the menu bar), not the one on top.
    first: bool,
    up: Option<egui::Pos2>,
}
/// The texts of a frame and where they stand.
fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
    match shape {
        egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
        egui::Shape::Vec(l) => l.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// Tells the keybinds about all tools and operations.
fn name_keys(tools: &[Box<dyn Tool>], ops: &[Box<dyn Operation>]) {
    let word = |k: egui::Key| match k {
        Key::OpenBracket => "left.bracket".to_owned(),
        Key::CloseBracket => "right.bracket".into(),
        k => k.name().to_lowercase(),
    };
    let d = |id: String, group: &str, name: &str, default: String| keys::Dynamic { id, group: group.into(), name: name.into(), default };
    let tool_keys = tools.iter().map(|t| d(format!("tool.{}", t.id()), "Tools", t.name(), t.about().map_or_else(|| t.key().map(word).unwrap_or_default(), |a| a[2].into())));
    let op_keys = ops.iter().map(|o| d(format!("operation.{}", o.id()), "Operations", o.name(), o.key().into()));
    let mut all: Vec<keys::Dynamic> = tool_keys.chain(op_keys).collect();
    // A custom tool never takes a key that means something already.
    let taken: std::collections::HashSet<String> = keys::ACTIONS.iter().map(|a| a.default).chain(all.iter().filter(|d| !d.id.contains(".custom_")).map(|d| d.default.as_str())).flat_map(str::split_whitespace).map(str::to_owned).collect();
    all.iter_mut().filter(|d| d.id.contains(".custom_") && taken.contains(&d.default)).for_each(|d| d.default.clear());
    keys::set_dynamic(all);
}

impl Default for Editor {
    fn default() -> Self {
        let (panels, mut tools, ops) = (crate::panels::all(), crate::tools::all(), crate::ops::all());
        toolbox::sort(&mut tools);
        name_keys(&tools, &ops);
        let exists = |t: &Tab| match t {
            Tab::View(id) => *id == 0,
            Tab::Window(id) => id == "options" || panels.iter().any(|p| p.id() == id && !p.floats()),
        };
        let points = egui::Vec2::ZERO;
        let mut dock = layout::load(&config::with(|c| c.layout.clone()), exists).unwrap_or_else(|| layout::first(points));
        dock.retain_tabs(|t| exists(t));
        Self {
            tap: Tap::default(),
            ctx: egui::Context::default(),
            dock,
            panels,
            tools,
            tool: None,
            ops,
            op: None,
            selection: Selection::default(),
            meshed: 0,
            mesh: Arc::default(),
            history: History::default(),
            active: 1,
            mix: crate::mix::Mix::default(),
            states: Arc::default(),
            mask: None,
            clipboard: None,
            placement: None,
            camera: camera::Camera::default(),
            views: Views::default(),
            dimension: String::new(),
            drag: None,
            slack: None,
            turning: [1.0; 2],
            wheel: None,
            zooming: 0.0,
            sizing: 0.0,
            motion: None,
            pushed: [0.0; 2],
            cursor: [f32::NAN; 2],
            points,
            under: None,
            cost: 0.0,
            steady: None,
            floats: false,
            person: None,
            told: 0,
            look: None,
            started: Instant::now(),
            last: Instant::now(),
            saved: Instant::now(),
            typed: Vec::new(),
            bench: None,
            wanted: None,
            travelled: None,
            world: String::new(),
            seek: None,
            before: (None, None),
            ran: None,
        }
    }
}

/// Draws one frame's tabs.
struct Tabs<'a, 'b> {
    panels: &'a mut [Box<dyn Panel>],
    tools: &'a mut [Box<dyn Tool>],
    tool: &'a mut Option<usize>,
    views: &'a mut Views,
    /// The views on screen.
    worlds: Vec<(u32, egui::Response)>,
    /// Blocks dropped on a view.
    fallen: Option<Dragged>,
    /// A view whose tab was closed.
    closed: Option<u32>,
    /// A window that was closed from its menu.
    shut: Option<String>,
    /// The tabs in front of their windows.
    fronts: Vec<Tab>,
    /// The tabs of windows that float, which have a cross.
    floats: Vec<Tab>,
    cx: Cx<'b>,
}
impl TabViewer for Tabs<'_, '_> {
    type Tab = Tab;
    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::unique(("buildedit tab", &*tab))
    }
    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        match tab {
            Tab::View(id) => self.views.get(*id).map_or("", |v| &v.name).to_owned(),
            Tab::Window(id) if id == "options" => "Tool options".into(),
            // Its whole name does not fit beside the other three.
            Tab::Window(id) => self.panels.iter().find(|p| p.id() == id).map_or("", |p| if p.title() == "Custom tools" { "Custom" } else { p.title() }).into(),
        }
        .into()
    }
    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        match tab {
            Tab::View(id) => {
                let r = ui.interact(ui.max_rect(), ui.scope_id().with("world"), Sense::click_and_drag());
                self.fallen = widgets::dropped(ui, &r).or(self.fallen.take());
                self.worlds.push((*id, r));
            }
            Tab::Window(id) if id == "options" => {
                // What is held over the world comes first: nothing else works until it is put down.
                // What the tool in hand makes anew all the time keeps the tool's options above it.
                let made = self.tool.and_then(|i| self.tools.get(i)).is_some_and(|t| self.cx.placement.as_ref().is_some_and(|p| p.is_made() && p.name == t.name()));
                if self.cx.placement.is_some() && !made {
                    if let Some(p) = self.panels.iter_mut().find(|p| p.id() == "placement") {
                        ui.add_space(3.0);
                        ui.label(egui::RichText::new(p.title()).font(theme::bold(theme::NAME)));
                        ui.add_space(4.0);
                        form::form(|| p.show(ui, &mut self.cx));
                    }
                    return;
                }
                let Some(t) = self.tool.and_then(|i| self.tools.get_mut(i)) else {
                    ui.add_space(3.0);
                    ui.label(egui::RichText::new("Selection").font(theme::bold(theme::NAME)));
                    crate::tools::select::popup::actions(ui, &mut self.cx);
                    ui.add_space(8.0);
                    bar::show(ui, None, &mut self.cx);
                    form::note(ui, &format!("No tool is in hand. Choose one at the left: its options come here, and the {} uses it.", keys::using().1));
                    return;
                };
                let id = t.id();
                toolbox::options(ui, &mut **t, &mut self.cx, || crate::tools::all().into_iter().find(|t| t.id() == id));
                if made {
                    if let Some(p) = self.panels.iter_mut().find(|p| p.id() == "placement") {
                        form::group(ui, "Placement", true, |ui| form::form(|| p.show(ui, &mut self.cx)));
                    }
                    return;
                }
                if id != "box_select" && !self.cx.selection.is_empty() {
                    ui.add_space(theme::GAP);
                    form::group(ui, "Selection", true, |ui| crate::tools::select::popup::actions(ui, &mut self.cx));
                }
            }
            Tab::Window(id) => {
                if let Some(p) = self.panels.iter_mut().find(|p| p.id() == id) {
                    form::form(|| p.show(ui, &mut self.cx));
                }
            }
        }
    }
    fn context_menu(&mut self, ui: &mut egui::Ui, tab: &mut Tab, _: egui_dock::NodePath) {
        form::entries(ui);
        if (!tab.is_view() || self.views.all.len() > 1) && ui.button("Close").clicked() {
            match tab {
                Tab::View(id) => self.closed = Some(*id),
                Tab::Window(id) => self.shut = Some(id.clone()),
            }
        }
        let Tab::View(id) = tab else { return };
        let (here, now) = (Spot::of(self.cx.camera), self.views.now == *id);
        let Some(v) = self.views.get_mut(*id) else { return };
        form::line(ui, "view name", egui::TextEdit::singleline(&mut v.name), 130.0);
        if form::tick(ui, &mut v.pin_world, "Stay in this world", "").changed() && now {
            v.dimension = self.cx.dimension.into();
        }
        if form::tick(ui, &mut v.pin_place, "Stay at this place", "").changed() && now {
            v.spot = Some(here);
        }
    }
    /// The tab in front has a blue line under its name.
    fn on_tab_button(&mut self, tab: &mut Tab, r: &egui::Response) {
        if self.fronts.contains(tab) {
            let line = egui::Rect::from_min_max(egui::pos2(r.rect.left() + 8.0, r.rect.bottom() - 2.0), egui::pos2(r.rect.right() - 8.0, r.rect.bottom()));
            r.ctx.layer_painter(r.layer_id).with_clip_rect(r.interact_rect.expand2(vec2(0.0, 4.0))).rect_filled(line, 0.0, theme::now().accent);
        }
    }
    fn on_close(&mut self, tab: &mut Tab) -> OnCloseResponse {
        if let Tab::View(id) = tab {
            self.closed = Some(*id);
        }
        OnCloseResponse::Close
    }
    fn clear_background(&self, tab: &Tab) -> bool {
        !tab.is_view()
    }
    fn is_closeable(&self, tab: &Tab) -> bool {
        // The others are closed from their menu, or in "Window".
        self.floats.contains(tab) || tab.is_view() && self.views.all.len() > 1
    }
    fn allowed_in_windows(&self, tab: &mut Tab) -> bool {
        !tab.is_view()
    }
    fn scroll_bars(&self, tab: &Tab) -> [bool; 2] {
        [false, !tab.is_view()]
    }
}
/// Once a frame, before the game draws it.
pub fn frame(game: &mut dyn Client) {
    let mut slot = lock(&EDITOR);
    let here = game.in_world();
    let another = here && slot.as_ref().is_some_and(|e| e.world != game.world());
    if (LEFT.swap(false, Ordering::AcqRel) || another)
        && let Some(e) = slot.take()
    {
        e.keep();
        history::left_world();
        crate::world::journal::left_world();
        server::left_world();
        crate::placement::left_world();
        thumbnail::forget();
        crate::ingame::left_world();
        crate::panels::image::left_world();
        crate::tools::build::fetch::left_world();
        crate::entities::left_world();
    }
    if !here {
        // On the way to another dimension the game closes every screen: the editor opens again there.
        if let Some(e) = slot.as_mut() {
            if is_open() || e.wanted.is_some() {
                e.wanted = Some(Instant::now());
            }
        }
        *lock(&OVERLAY) = None;
        closed();
        return;
    }
    if slot.is_none() {
        config::load(&game.host().instance_dir());
    }
    let e = slot.get_or_insert_default();
    if e.world.is_empty() {
        e.world = game.world();
    }
    let now = Instant::now();
    let seconds = (now - e.last).as_secs_f64();
    e.last = now;
    if e.states.states.is_empty() {
        e.states = Arc::new(game.states());
        e.active = e.states.block("stone").map_or(1, |b| b.default);
    }
    let dimension = game.dimension();
    if e.dimension != dimension {
        if !e.dimension.is_empty() {
            // Tools and selection start over in another dimension.
            e.selection.clear();
            e.placement = None;
            e.stop(game);
            e.travelled = Some(now);
        }
        e.dimension = dimension;
        for t in &mut e.tools {
            t.came(&e.world, &e.dimension);
        }
    }
    for t in &mut e.tools {
        t.each_frame(&mut cx!(e, game));
    }
    for text in std::mem::take(&mut *lock(&COMMANDS)) {
        e.command(game, &text);
    }
    for a in history::answers() {
        if let Some(b) = &mut e.bench {
            b.heard(&a);
        }
        match a {
            Answer::Done { inverse, left, kind, stats } => e.history.done(inverse, left, kind, stats),
            Answer::Refused { why, kind } => {
                log::warn!("edit refused: {why}");
                e.history.refused(why, kind);
            }
            Answer::Copied(clip) => {
                let n = count(clip.edit.blocks());
                if crate::placement::copied(clip, &mut cx!(e, game)) {
                    say(format!("Copied {n}"));
                }
            }
            Answer::Fixed { columns, tiles } => say(if tiles > 0 { format!("Light fixed in {columns} chunks, and {tiles} chests or other blocks with data") } else { format!("Light fixed in {columns} chunks") }.replace(" 1 chunks", " 1 chunk")),
            Answer::Probe { blocks, light, tiles, tile_count } if e.bench.is_none() => log::info!("probe: blocks {blocks:016x} light {light:016x} tiles {tiles:016x} ({tile_count})"),
            Answer::Probe { .. } => {}
        }
    }
    if let Some(n) = e.history.notice.take() {
        // What keeps a tool from working is easy to forget.
        let tool = e.tool.is_some_and(|t| toolbox::lays(&*e.tools[t]));
        say(match n.as_str() {
            "nothing to change" if tool && !e.selection.is_empty() => "Nothing changed: tools only work inside the selection. Deselect to work everywhere".into(),
            "nothing to change" if tool && e.mask.is_some() => "Nothing changed: the tool mask leaves these blocks out".into(),
            _ => n,
        });
    }
    if let Some(mut b) = e.bench.take()
        && !b.frame(seconds, game, &mut e.history, &e.dimension)
    {
        e.bench = Some(b);
    }
    if is_open() {
        let (from, look) = (e.camera.pos, e.tool.is_some_and(|t| e.tools[t].id() == crate::entities::windows::TOOL));
        crate::entities::hands::with(|h| h.frame(&mut cx!(e, game), from, look, false));
    }
    crate::entities::play::frame(&mut cx!(e, game));
    crate::ops::rebuild::frame(&mut cx!(e, game));
    if is_open() {
        let ctx = e.ctx.clone();
        thumbnail::make(&mut cx!(e, game), &ctx);
    }
    crate::placement::frame(&mut cx!(e, game));
    crate::world::journal::frame(&mut cx!(e, game));
    if is_open() && crate::tools::custom::frame(&mut cx!(e, game)) {
        e.custom_tools(game);
    }
    let by_key = game.host().consume_click(ID, EDITOR_KEY);
    if (by_key || e.wanted.is_some()) && !is_open() {
        e.open(game, by_key);
    }
    // The game closes every screen somewhere on the way to another dimension.
    let recent = |t: Option<Instant>| t.is_some_and(|t| t.elapsed().as_secs() < 5);
    if recent(e.travelled) && recent(*lock(&TAKEN)) {
        (e.wanted, e.travelled, *lock(&TAKEN)) = (Some(now), None, None);
    }
    // Another screen may be in the way for a while.
    e.wanted = e.wanted.filter(|w| !is_open() && w.elapsed().as_secs() < 10);
    if is_open() {
        e.screen(game, seconds);
        if (now - e.saved).as_secs() >= 5 || !is_open() {
            e.saved = now;
            e.keep();
        }
    }
    e.settle(game);
    crate::ingame::frame(&mut cx!(e, game));
    if is_open() && config::with(|c| c.show_biomes) {
        biomes::look(game, e.camera.pos, &e.dimension);
    } else {
        biomes::forget();
    }
    e.overlay();
}

impl Editor {
    /// What the player needs while the editor is open, and gets back after: also when the game shut it.
    fn settle(&mut self, game: &mut dyn Client) {
        let floats = is_open() && server::here() && game.own_world();
        if floats != self.floats {
            self.floats = floats;
            server::ask(server::Ask::Float(floats));
        }
        if !is_open() && let Some(p) = self.person.take() {
            game.host().set_camera_type(p);
        }
    }
    /// Files of custom tools came, went or changed their name.
    fn custom_tools(&mut self, game: &mut dyn Client) {
        let held = self.tool.map(|t| self.tools[t].id());
        let open = self.op.map(|o| self.ops[o.0].id());
        crate::tools::custom::sync(&mut self.tools, &mut self.ops);
        toolbox::sort(&mut self.tools);
        name_keys(&self.tools, &self.ops);
        let now = held.and_then(|id| self.tools.iter().position(|t| t.id() == id));
        if now.is_none() {
            // The tool in hand is gone, and with it whatever it was doing.
            self.tool = None;
            self.stop(game);
        }
        self.tool = now;
        self.op = open.and_then(|id| self.ops.iter().position(|o| o.id() == id)).map(|o| (o, false));
    }
    /// Settings and arrangement to disk, if they changed.
    fn keep(&self) {
        let v = layout::save(&self.dock);
        config::with(|c| c.layout = v);
        config::save();
    }
    fn command(&mut self, game: &mut dyn Client, text: &str) {
        let words: Vec<&str> = text.split_whitespace().collect();
        match words[..] {
            ["entity", ref rest @ ..] => crate::entities::windows::command(rest, &mut cx!(self, game)),
            ["files", ref rest @ ..] => crate::files::trial::command(rest, &mut cx!(self, game)),
            ["bench", x, y, z, w, h, d, ref block @ ..] => match [x, y, z, w, h, d].map(str::parse::<i32>) {
                [Ok(x), Ok(y), Ok(z), Ok(w), Ok(h), Ok(d)] if w > 0 && h > 0 && d > 0 => {
                    let state = block.first().and_then(|b| self.states.parse(b));
                    self.bench = Some(crate::bench::Bench::new([x, y, z], [w, h, d], state.unwrap_or(self.active)));
                }
                _ => log::warn!("/buildedit bench x y z width height depth [block]"),
            },
            // For measuring the drawing: a box, or its every other block.
            ["select", x, y, z, w, h, d, ref checker @ ..] => {
                let [Ok(x), Ok(y), Ok(z), Ok(w), Ok(h), Ok(d)] = [x, y, z, w, h, d].map(str::parse::<i32>) else { return };
                let box_ = crate::world::Bounds::of([x, y, z], [x + w - 1, y + h - 1, z + d - 1]);
                if box_.too_large() {
                    return log::warn!("this box is too large to select");
                }
                let all = Selection::of_box(box_);
                let mut out = Selection::default();
                for (s, m) in all.sections() {
                    let mut m = (**m).clone();
                    if !checker.is_empty() {
                        m.0.iter_mut().enumerate().for_each(|(i, w)| *w &= if i >> 2 & 1 == 0 { 0xAAAA_5555_AAAA_5555 } else { 0x5555_AAAA_5555_AAAA });
                    }
                    out.put(s, m);
                }
                let began = Instant::now();
                self.selection.join(out, crate::world::mask::Join::Replace);
                self.overlay();
                log::info!("selected {} blocks: {} faces in {:.1} ms, {} KiB", self.selection.count(), self.mesh.len(), began.elapsed().as_secs_f64() * 1e3, self.selection.heap_bytes() / 1024);
            }
            // Hashes of the server's blocks, light and block entities in the box, once its light is done.
            ["probe", x, y, z, w, h, d] => {
                let [Ok(x), Ok(y), Ok(z), Ok(w), Ok(h), Ok(d)] = [x, y, z, w, h, d].map(str::parse::<i32>) else { return };
                let all = Selection::of_box(crate::world::Bounds::of([x, y, z], [x + w - 1, y + h - 1, z + d - 1]));
                history::send(history::Job::Probe { sections: all.sections().map(|(s, _)| s).collect(), dimension: self.dimension.clone() });
            }
            // The blocks in the box as the client has them, the most frequent first.
            ["count", x, y, z, w, h, d] => {
                let [Ok(x), Ok(y), Ok(z), Ok(w), Ok(h), Ok(d)] = [x, y, z, w, h, d].map(str::parse::<i32>) else { return };
                let mut n: std::collections::HashMap<&str, u64> = Default::default();
                for p in (x..x + w).flat_map(|x| (y..y + h).flat_map(move |y| (z..z + d).map(move |z| [x, y, z]))) {
                    *n.entry(self.states.of(game.state(p)).map_or("?", |b| b.id.trim_start_matches("minecraft:"))).or_default() += 1;
                }
                let mut n: Vec<_> = n.into_iter().collect();
                n.sort_unstable_by_key(|v| std::cmp::Reverse(v.1));
                log::info!("count: {n:?}");
            }
            // Undoes (negative) or redoes so many steps.
            ["jump", n] => self.history.jump(n.parse().unwrap_or(0)),
            ["history"] => {
                let (undo, redo) = self.history.steps();
                let last = undo.last().map(|s| format!("{} {} {}", s.name, s.blocks, s.dimension));
                log::info!("history: {} to undo, {} to redo, {} KiB, busy {}, last {last:?}", undo.len(), redo.len(), self.history.heap_bytes() / 1024, self.history.busy);
            }
            // Another key for the editor, if its own cannot be pressed.
            ["key", key] => {
                if !game.host().set_keybind(ID, EDITOR_KEY, key, 0) {
                    log::warn!("{key} is no key");
                }
            }
            ["open"] => self.wanted = Some(Instant::now()),
            ["ingame", ref rest @ ..] => crate::ingame::command(rest, game.host()),
            // For tests without a keyboard: a key with modifiers (`press ctrl+shift+page.up`), the camera.
            ["press", keys] => {
                let mut parts: Vec<&str> = keys.split('+').collect();
                let key = format!("key.keyboard.{}", parts.pop().unwrap_or_default());
                let bits = parts.iter().map(|m| match *m { "shift" => 1, "ctrl" => 2, "alt" => 4, _ => 0 }).sum();
                let mut i = lock(&INPUT);
                let i = i.get_or_insert_default();
                i.key(&key, true, bits, || None);
                i.key(&key, false, bits, || None);
            }
            // `mouse ctrl+left down 0.5 0.6`, places from 0 to 1; `motion 100 20` while it is held.
            ["mouse", keys, way, x, y] => {
                let mut parts: Vec<&str> = keys.split('+').collect();
                let button = ["left", "right", "middle"].iter().position(|b| parts.last() == Some(b)).unwrap_or(0);
                parts.pop();
                let bits = parts.iter().map(|m| match *m { "shift" => 1, "ctrl" => 2, "alt" => 4, _ => 0 }).sum();
                let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) else { return };
                let size = self.ctx.content_rect().size();
                let mut i = lock(&INPUT);
                let i = i.get_or_insert_default();
                match way {
                    "move" => {
                        i.modifiers = input::modifiers(bits);
                        i.moved([x * size.x, y * size.y]);
                    }
                    _ => i.mouse([x * size.x, y * size.y], button as i64, way == "down", bits),
                }
            }
            // `click Undo`, `click first Select` (the menu), `click right Main View`, `click 30,0 Radius` (points beside the text); `texts` lists them.
            ["texts"] => self.seek = Some(Seek { text: String::new(), button: 0, by: [0.0; 2], first: false, up: None }),
            ["click", ref rest @ ..] => {
                let (button, rest) = match rest { ["right", r @ ..] => (1, r), r => (0, r) };
                let (first, rest) = match rest { ["first", r @ ..] => (true, r), r => (false, r) };
                let by = rest.first().and_then(|w| w.split_once(',')).and_then(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?]));
                self.seek = Some(Seek { text: rest[usize::from(by.is_some())..].join(" "), button, by: by.unwrap_or_default(), first, up: None });
            }
            ["scale", n] => config::with(|c| c.ui_scale = n.parse().unwrap_or(1.0)),
            ["scroll", n] => lock(&INPUT).get_or_insert_default().scroll([0.0, n.parse().unwrap_or(0.0)]),
            ["type", ..] => {
                let mut i = lock(&INPUT);
                let i = i.get_or_insert_default();
                i.modifiers = egui::Modifiers::NONE;
                text.trim()[4..].trim().chars().for_each(|c| i.text(c));
            }
            ["motion", x, y] => self.pushed = [x, y].map(|v| v.parse().unwrap_or(0.0)),
            ["state"] => {
                let c = &self.camera;
                log::info!("camera {:.2?} yaw {:.1} pitch {:.1}, view {} of {}, drag {}, windows {:.0} us, selection {} {:?}, placement {:?}", c.pos, c.yaw, c.pitch, self.views.now, self.views.all.len(), self.drag.is_some(), self.cost, self.selection.count(), self.selection.bounds(), self.placement.as_ref().map(|p| (p.at, p.clip.size, p.form)));
                log::info!("keys down {:?}, focus {:?}, menu {}", lock(&INPUT).as_ref().map(|i| &i.held), self.ctx.memory(|m| m.focused()), egui::Popup::is_any_open(&self.ctx));
            }
            ["biome", id] => {
                if let Some(n) = game.biomes().iter().position(|b| b.trim_start_matches("minecraft:") == id) {
                    self.history.run(Edit::set_biomes("Set biome", &self.selection, n as u16), &self.dimension);
                }
            }
            // A tool in hand, its options as JSON: `/buildedit tool smooth {"radius":32}`.
            ["tool", id, ..] => match self.tools.iter().position(|t| t.id() == id) {
                Some(i) => {
                    self.tool = Some(i);
                    if let Some(Ok(v)) = text.trim().splitn(3, ' ').nth(2).map(serde_json::from_str) {
                        self.tools[i].set_settings(&v);
                    }
                    log::info!("tool {id} {}", self.tools[i].settings());
                }
                None => log::warn!("no tool {id}"),
            },
            // The tool's button over a block, step by step: `/buildedit hand press 1 64 1`, `drag`, `release`.
            ["hand", phase, x, y, z] => {
                let phase = match phase { "press" => Phase::Press, "drag" => Phase::Drag, "release" => Phase::Release, "hover" => Phase::Hover, _ => Phase::Cancel };
                if let [Ok(x), Ok(y), Ok(z)] = [x, y, z].map(str::parse::<f64>) {
                    let from = self.camera.pos;
                    let ray = crate::api::Ray { from, dir: [x + 0.5 - from[0], y + 0.5 - from[1], z + 0.5 - from[2]] };
                    let long = ray.dir.iter().map(|v| v * v).sum::<f64>().sqrt();
                    let ray = crate::api::Ray { from, dir: ray.dir.map(|v| v / long) };
                    self.hand(game, phase, ray, egui::Modifiers::default());
                }
            }
            ["block", name] => self.active = self.states.parse(name).unwrap_or(self.active),
            // The blocks in hand with their shares: `/buildedit mix patches stone=3 andesite=1`.
            ["mix", ref words @ ..] => {
                if let Err(e) = crate::mix::command(words, &mut self.mix, &mut self.active, &self.states) {
                    log::warn!("mix: {e}");
                }
            }
            // The active tool mask, until its window sets it.
            ["mask", ..] => {
                let mask = text.trim().strip_prefix("mask").unwrap_or_default().trim();
                match crate::masks::parse(mask, &self.states) {
                    Ok(m) => self.mask = Some(m),
                    Err(e) => {
                        self.mask = None;
                        log::info!("no mask: {e}");
                    }
                }
            }
            // How long the steps of brush strokes took since this was last asked.
            ["brush"] => {
                let (longest, all, n) = crate::tools::brush::times();
                log::info!("brush: {n} steps, longest {longest:.1} ms, mean {:.1} ms", all / f64::from(n.max(1)));
            }
            // Runs an operation by its id, with its options as they are.
            // Opens a window or an operation's options.
            ["window", id] => match self.panels.iter().find(|p| p.id() == id) {
                Some(p) => wish(Wish::Show(p.id())),
                None => wish(Wish::Action(format!("operation.{id}"))),
            },
            ["run", id] => {
                if let Some(o) = self.ops.iter_mut().find(|o| o.id() == id) {
                    o.run(&mut cx!(self, game));
                    log::info!("{id}: {} selected, bounds {:?}", self.selection.count(), self.selection.bounds());
                }
            }
            ["look", x, y, z, yaw, pitch] => {
                if let [Ok(x), Ok(y), Ok(z), Ok(yaw), Ok(pitch)] = [x, y, z, yaw, pitch].map(str::parse::<f64>) {
                    self.put(game, Spot { pos: [x, y, z], yaw: yaw as f32, pitch: pitch as f32 });
                }
            }
            // Shut already, the wish would wait and shut it the next time.
            ["close"] => if is_open() { wish(Wish::Close) },
            ["reset", "layout"] => {
                self.dock = layout::first(inner(self.points));
                tell(game, "The windows are where they were at first.".into());
            }
            [] | ["help"] => {
                for l in HELP {
                    tell(game, (*l).into());
                }
            }
            [what @ ("block_drops" | "trampling" | "invulnerable" | "gravity"), ref rest @ ..] if rest.len() < 2 => {
                if !server::here() {
                    return tell(game, "Only in your own world.".into());
                }
                let flag = match what {
                    "trampling" => Some((&server::NO_TRAMPLING, true)),
                    "invulnerable" => Some((&server::INVULNERABLE, false)),
                    "gravity" => Some((&server::NO_GRAVITY, true)),
                    _ => None,
                };
                let now = match flag {
                    Some((f, inverted)) => f.load(Ordering::Acquire) != inverted,
                    None => server::seen().is_some_and(|s| s.rules.iter().any(|(k, v)| k.ends_with("block_drops") && matches!(v, mod_api::GameRuleValue::Bool(true)))),
                };
                let on = match rest.first() {
                    Some(&"on") => true,
                    Some(&"off") => false,
                    None => !now,
                    Some(_) => return tell(game, format!("/buildedit {what} [on|off]")),
                };
                match flag {
                    Some((f, inverted)) => f.store(on != inverted, Ordering::Release),
                    None => server::ask(server::Ask::Rule("block_drops".into(), mod_api::GameRuleValue::Bool(on))),
                }
                tell(game, format!("{what}: {}", if on { "on" } else { "off" }));
            }
            _ => tell(game, format!("Unknown: /buildedit {text}. See /buildedit help")),
        }
    }
    /// `by_key`: the key is still down.
    fn open(&mut self, game: &mut dyn Client, by_key: bool) {
        let Some(c) = game.host().camera() else { return };
        if !game.host().mod_screen_open(ID) {
            return;
        }
        // It opens with the tool that was in hand last.
        if self.tool.is_none() {
            let last = config::with(|c| c.tool.clone());
            self.tool = self.tools.iter().position(|t| t.id() == last);
        }
        self.camera.start(c.position, c.yaw, c.pitch);
        (self.drag, self.motion, self.told) = (None, None, self.selection.count() as usize);
        self.person = Some(game.host().camera_type());
        game.host().set_camera_type(mod_api::CameraType::FirstPerson);
        *lock(&MOVES) = [false; 7];
        (self.wheel, self.zooming, self.sizing) = (None, 0.0, 0.0);
        self.turning = turning(&game.host().input_options());
        let mut input = input::Input::default();
        // After a quick tap the key is up again by now, and its release will never come.
        let own = game.host().mod_key(ID, EDITOR_KEY).map(|k| k.0).filter(|k| by_key && game.host().is_key_down(k));
        input.held.extend(own.map(|k| k.strip_prefix("key.keyboard.").unwrap_or(&k).to_owned()));
        *lock(&INPUT) = Some(input);
        *lock(&TOGGLED) = false;
        *lock(&POSE) = (self.camera.pos, self.camera.yaw, self.camera.pitch);
        OPEN.store(true, Ordering::Release);
        log::info!("open; own world: {}, server here: {}", game.own_world(), server::here());
    }
    fn close(&mut self, game: &mut dyn Client) {
        self.stop(game);
        self.views.leave(Spot::of(&self.camera), &self.dimension);
        widgets::stop_choosing();
        self.rise(game);
        closed();
        game.host().mod_screen_close(ID);
        self.keep();
    }
    /// Ends what the mouse is doing; a tool hears of it.
    fn stop(&mut self, game: &mut dyn Client) {
        match self.drag.take() {
            Some((Drag::Use, _)) => self.tell(self.tool, Phase::Cancel, game, None, Default::default()),
            Some((Drag::Look | Drag::Orbit(_) | Drag::Radius(..), _)) => _ = game.host().mod_screen_grab_pointer(ID, false),
            _ => {}
        }
        self.steady = None;
    }
    fn looking(&self) -> bool {
        matches!(self.drag, Some((Drag::Look | Drag::Orbit(_) | Drag::Radius(..), _)))
    }
    fn screen(&mut self, game: &mut dyn Client, seconds: f64) {
        let from = Instant::now();
        let Some((size, gui, mouse)) = game.window() else { return };
        // The player moved by itself since: keys, or another mod.
        if let Some((pos, yaw, pitch)) = game.eye() {
            (self.camera.pos, self.camera.yaw, self.camera.pitch) = (pos, yaw, pitch);
        }
        let eye = self.camera.pos;
        keys::refresh();
        let look = config::with(|c| c.look.clone());
        if self.look.as_ref() != Some(&look) {
            if self.look.is_none() {
                self.ctx.set_fonts(theme::fonts());
                icons::forget();
            }
            theme::apply(&self.ctx, &look);
            self.look = Some(look);
        }
        // Small windows get fewer things instead of smaller ones. Whole quarters keep the text sharp.
        let ppp = ((size[1] as f32 / tuning::UI_HEIGHT).max(1.0) * config::with(|c| c.ui_scale) * 4.0).round().max(2.0) / 4.0;
        POINTS.store((gui / ppp).to_bits(), Ordering::Relaxed);
        camera::window(size[1]);
        let mouse = mouse.map(|v| v * gui / ppp);
        let focused = game.focused();
        let (mut events, keys, scrolled) = {
            let mut i = lock(&INPUT);
            let i = i.get_or_insert_default();
            // A key let go while another window is in front is never heard of.
            if !focused {
                i.rest();
            }
            i.step(from);
            i.now = std::mem::take(&mut i.pressed);
            let keys = keys::Frame { pressed: i.now.clone(), held: i.held.clone(), modifiers: i.modifiers };
            (i.take(), keys, std::mem::take(&mut i.scrolled))
        };
        let modifiers = keys.modifiers;
        if scrolled != 0.0 && keys.down("speed") {
            events.retain(|e| !matches!(e, egui::Event::MouseWheel { .. }));
            config::with(|c| c.fly_speed = (c.fly_speed * 1.15f64.powf(f64::from(scrolled))).clamp(1.0, 100_000.0));
        }
        // Moves without a button bring no event.
        if self.cursor != mouse && !events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::PointerMoved(_))) && !self.looking() {
            events.insert(0, egui::Event::PointerMoved(egui::pos2(mouse[0], mouse[1])));
        }
        self.cursor = mouse;
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let chord = keys.pressed.iter().any(|k| !keys::moves(&k.0)) || events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. }));
        let points = [size[0] as f32 / ppp, size[1] as f32 / ppp];
        let old = std::mem::replace(&mut self.points, points.into());
        if old == egui::Vec2::ZERO && config::with(|c| c.layout.is_null()) {
            self.dock = layout::first(inner(self.points));
        }
        layout::arrange(&mut self.dock, if old.x > 200.0 { inner(self.points).x / inner(old).x } else { 1.0 });
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, points.into())),
            time: Some(self.started.elapsed().as_secs_f64()),
            predicted_dt: seconds as f32,
            max_texture_side: Some(4096),
            focused: true,
            events,
            ..Default::default()
        };
        raw.viewports.entry(raw.viewport_id).or_default().native_pixels_per_point = Some(ppp);
        let ctx = self.ctx.clone();
        self.mix.follow(self.active);
        let before = (self.tool, self.active);
        let held = self.tool.and_then(|i| self.tools.get(i));
        let under = self.under.map(|p| format!("{} at {}, {}, {}", widgets::name(&self.states, game.state(p)), p[0], p[1], p[2]).replace('-', "\u{2212}"));
        let shown = status::Shown { tool: held.map(|t| t.describe()), sized: held.is_some_and(|t| !t.settings()["radius"].is_null()), under, placing: self.placement.is_some() };
        let mut tabs = Tabs {
            panels: &mut self.panels,
            tools: &mut self.tools,
            tool: &mut self.tool,
            views: &mut self.views,
            worlds: Vec::new(),
            fallen: None,
            closed: None,
            shut: None,
            floats: self.dock.iter_leaves().filter(|(p, _)| p.surface != egui_dock::SurfaceIndex::main()).flat_map(|(_, l)| l.tabs.clone()).collect(),
            fronts: self.dock.iter_leaves().filter_map(|(_, l)| l.tabs.get(l.active.0).cloned()).collect(),
            cx: cx!(self, game),
        };
        let (dock, ops, op, ran, typed) = (&mut self.dock, &mut self.ops, &mut self.op, &mut self.ran, &self.typed);
        // Escape and Enter end these within the frame, and must do nothing else then.
        let (wrote, menu) = (ctx.egui_wants_keyboard_input(), egui::Popup::is_any_open(&ctx));
        let bar = egui::Frame::new().fill(theme::now().deep).inner_margin(egui::Margin { left: 8, right: 12, top: 0, bottom: 0 });
        let rail = config::with(|c| c.rail);
        let mut out = ctx.run_ui(raw, |ui| {
            egui::Panel::top("buildedit menu").frame(bar).exact_size(38.0).show_separator_line(false).show(ui, |ui| menu::show(ui, &mut tabs.cx, ops, tabs.panels, dock));
            egui::Panel::bottom("buildedit status").frame(bar.inner_margin(egui::Margin::symmetric(14, 0))).exact_size(30.0).show_separator_line(false).show(ui, |ui| status::show(ui, &mut tabs.cx, &shown));
            if rail {
                let frame = egui::Frame::new().fill(theme::now().ground).inner_margin(egui::Margin { left: 8, right: 7, top: 8, bottom: 6 });
                let side = egui::Panel::left("buildedit tools").frame(frame).exact_size(toolbox::wide()).resizable(false).show_separator_line(false).show(ui, |ui| toolbox::rail(ui, tabs.tools, tabs.tool)).response.rect;
                ui.painter().vline(side.right() - 0.5, side.y_range(), egui::Stroke::new(1.0, theme::now().deep));
            }
            let style = theme::dock(ui);
            let area = ui.available_rect_before_wrap();
            // Windows that float: a solid frame round the dock's own ground.
            ui.spacing_mut().window_margin = egui::Margin::same(3);
            DockArea::new(dock).style(style).window_bounds(area).hidable_tab_bars(true).show_close_buttons(true).show_leaf_close_all_buttons(false).show_leaf_collapse_buttons(false).show_inside(ui, &mut tabs);
            let world = tabs.worlds.first().map_or(area, |w| w.1.rect);
            let ctx = ui.ctx().clone();
            if let Some(i) = operation(&ctx, ops, op, &mut tabs.cx, world) {
                *ran = Some(i);
            }
            floating(&ctx, &mut tabs, world, points);
            widgets::picker(&ctx, &mut tabs.cx, world);
            widgets::carried(&ctx, tabs.cx.states);
            crate::panels::image::show(&ctx);
            form::glossary::show(&ctx);
            crate::tools::custom::window::show(&ctx);
            crate::tools::custom::blocks::show(&ctx, &mut tabs.cx, world);
            welcome::show(&ctx, world);
            search::show(&ctx, tabs.cx.states, world);
            pressed_keys(&ctx, typed, world);
            measure::show(&ctx, world);
            toast::show(&ctx, world);
        });
        let textures = std::mem::take(&mut out.textures_delta);
        let (worlds, gone, fallen, shut) = (std::mem::take(&mut tabs.worlds), tabs.closed, tabs.fallen.take(), tabs.shut.take());
        if let Some(s) = self.seek.take() {
            self.seek(s, &out.shapes);
        }
        self.mix.follow(self.active);
        if before.1 != self.active {
            used(&self.states, self.active);
        }
        if let Some(t) = self.tool && config::with(|c| c.tool != self.tools[t].id()) {
            config::with(|c| c.tool = self.tools[t].id().into());
        }
        if before.0 != self.tool {
            let now = self.tool;
            self.tool = before.0;
            self.stop(game);
            self.tool = now;
        }
        if let Some(id) = shut && let Some(at) = self.dock.find_tab(&Tab::Window(id)) {
            self.dock.remove_tab(at);
        }
        if let Some(id) = gone {
            if let Some(at) = self.dock.find_tab(&Tab::View(id)) {
                self.dock.remove_tab(at);
            }
            self.views.remove(id);
        }
        self.pick_view(game, &worlds);
        if let Some((_, world)) = worlds.iter().find(|w| w.0 == self.views.now) {
            self.mouse(game, world, points, &keys, seconds, fallen, wrote);
        }
        let typing = wrote || ctx.egui_wants_keyboard_input();
        self.keys(game, menu, &keys, typing);
        for w in std::mem::take(&mut *lock(&WISHES)) {
            self.grant(game, w);
        }
        // Even if this frame closed the editor: they are not offered again.
        self.textures(game, textures);
        if !is_open() {
            return;
        }
        self.turn(game, &keys);
        let mut held = if typing || modifiers.command && !keys.down("quick") { [false; 7] } else { self.held(game, &keys) };
        let flip = self.tap.step(!typing && held[6], chord);
        if let Some(on) = game.sprint(flip) {
            held[6] = on;
        }
        *lock(&MOVES) = held;
        let c = &self.camera;
        *lock(&POSE) = (c.pos, c.yaw, c.pitch);
        game.go(std::array::from_fn(|i| c.pos[i] - eye[i]), c.yaw, c.pitch);
        let n = self.selection.count() as usize;
        if self.drag.is_none() && n != self.told {
            self.told = n;
            say(if n == 0 { "Selection cleared".into() } else { format!("Selected {}", count(n as u64)) });
        }
        *lock(&paint::FRAME) = paint::convert(ctx.tessellate(out.shapes, out.pixels_per_point), out.pixels_per_point);
        self.cost += (from.elapsed().as_secs_f32() * 1e6 - self.cost) * 0.01;
        for c in out.platform_output.commands {
            match c {
                egui::OutputCommand::CopyText(t) => copy_text(game.host(), &t),
                // ABI 1 has no client method for opening an external browser.
                egui::OutputCommand::OpenUrl(_) => {}
                _ => {}
            }
        }
    }
    fn seek(&mut self, mut s: Seek, shapes: &[egui::epaint::ClippedShape]) {
        let mut i = lock(&INPUT);
        let i = i.get_or_insert_default();
        if let Some(at) = s.up {
            i.mouse([at.x, at.y], s.button, false, 0);
            return;
        }
        let mut all = Vec::new();
        for c in shapes {
            let from = all.len();
            texts(&c.shape, &mut all);
            let mut n = 0;
            all.retain_mut(|(t, r)| {
                n += 1;
                // "!!" marks what is cut off at the side of its window.
                if n > from && s.text.is_empty() && (r.right() > c.clip_rect.right() + 1.0 || r.left() < c.clip_rect.left() - 1.0) {
                    t.insert_str(0, "!!");
                }
                n <= from || c.clip_rect.contains(r.center()) || t.starts_with("!!")
            });
        }
        if s.text.is_empty() {
            log::info!("texts: {}", all.iter().map(|(t, r)| format!("{} @{:.0},{:.0}", t.replace('\n', " "), r.center().x, r.center().y)).collect::<Vec<_>>().join(" | "));
            return;
        }
        // What lies on top was drawn last.
        if s.first {
            all.reverse();
        }
        let found = all.iter().rev().find(|t| t.0 == s.text).or_else(|| all.iter().rev().find(|t| t.0.starts_with(&s.text)));
        let Some((_, r)) = found else { return log::warn!("no text {:?} in the windows", s.text) };
        let at = r.center() + s.by.into();
        i.mouse([at.x, at.y], s.button, true, 0);
        s.up = Some(at);
        self.seek = Some(s);
    }
    /// The movement keys: the game's own if "use vanilla movement" is on.
    fn held(&self, game: &mut dyn Client, keys: &keys::Frame) -> camera::Held {
        let vanilla = config::with(|c| c.vanilla_movement);
        keys::MOVEMENT.map(|(own, theirs)| {
            if vanilla && let Ok(Some(down)) = game.host().mapping_physical_down(theirs) {
                return down;
            }
            keys.down(own)
        })
    }
    /// The player goes to a place at once.
    fn put(&mut self, game: &mut dyn Client, s: Spot) {
        let eye = game.eye().map_or(self.camera.pos, |e| e.0);
        self.camera.start(s.pos, s.yaw, s.pitch);
        game.go(std::array::from_fn(|i| s.pos[i] - eye[i]), s.yaw, s.pitch);
    }
    /// Out of the ground, before blocks stop the player again.
    fn rise(&mut self, game: &mut dyn Client) {
        if !passes() {
            return;
        }
        let eye = self.camera.pos;
        let at = eye.map(|v| v.floor() as i32);
        let full = |y: i32| self.states.states.get(game.state([at[0], y, at[2]]) as usize).is_some_and(|s| s.is & crate::world::states::is::FULL != 0);
        if !full(at[1]) && !full(at[1] - 1) {
            return;
        }
        if let Some(y) = (at[1]..at[1] + 400).find(|&y| !full(y) && !full(y - 1)) {
            game.go([0.0, f64::from(y) + 0.65 - eye[1], 0.0], self.camera.yaw, self.camera.pitch);
        }
    }
    /// The view of the tab in front takes over the camera.
    fn pick_view(&mut self, game: &mut dyn Client, worlds: &[(u32, egui::Response)]) {
        let clicked = worlds.iter().find(|w| w.1.is_pointer_button_down_on()).map(|w| w.0);
        let still = worlds.iter().any(|w| w.0 == self.views.now).then_some(self.views.now);
        if let Some(id) = clicked.or(still).or(worlds.first().map(|w| w.0)) {
            self.to_view(game, id);
        }
    }
    fn to_view(&mut self, game: &mut dyn Client, id: u32) {
        if id == self.views.now {
            return;
        }
        self.stop(game);
        let go = self.views.change(id, Spot::of(&self.camera), &self.dimension);
        let Some(s) = go.spot else { return };
        match go.dimension.filter(|_| server::here()) {
            Some(dimension) => server::ask(server::Ask::Goto { dimension, eye: s.pos, yaw: s.yaw, pitch: s.pitch }),
            None => self.camera.start(s.pos, s.yaw, s.pitch),
        }
    }
    /// The camera follows the mouse, which is held in place meanwhile.
    fn turn(&mut self, game: &mut dyn Client, keys: &keys::Frame) {
        let motion = game.host().mod_screen_mouse_motion(ID);
        let by = match (self.motion, motion) {
            (Some(a), Some(b)) => [b[0] - a[0], b[1] - a[1]],
            _ => [0.0; 2],
        };
        self.motion = motion;
        let pushed = std::mem::take(&mut self.pushed);
        let mut by = [by[0] + pushed[0], by[1] + pushed[1]];
        if let Some(s) = &mut self.slack {
            *s = [s[0] + by[0], s[1] + by[1]];
            if s[0].hypot(s[1]) < tuning::TURN_SLACK {
                return;
            }
            by = *s;
            self.slack = None;
        }
        let (invert, speed) = config::with(|c| (if c.invert_rotation { -1.0 } else { 1.0 }, c.turn_speed));
        let turn = [by[0] * self.turning[0] * speed, by[1] * self.turning[1] * speed];
        match &mut self.drag {
            Some((Drag::Look, _)) => self.camera.turn(turn),
            Some((Drag::Orbit(center), _)) => {
                let center = *center;
                // The world goes with the hand, whatever way the game looks around.
                self.camera.orbit(center, [-by[0] * self.turning[0].abs() * speed * invert, -by[1] * self.turning[1].abs() * speed * invert]);
                if keys.down("snap") {
                    self.camera.snap(center);
                    self.stop(game);
                }
            }
            Some((Drag::Radius(from, way), _)) => {
                *way += by[0];
                let r = (*from + *way / tuning::RADIUS_DRAG).round().max(0.0);
                self.resize(|_| r);
            }
            _ => {}
        }
    }
    /// Another size for the tool in hand, from the one it has.
    fn resize(&mut self, new: impl FnOnce(f64) -> f64) {
        let Some(t) = self.tool.and_then(|i| self.tools.get_mut(i)) else { return };
        let mut s = t.settings();
        let Some(v) = s.get_mut("radius") else { return };
        let Some(r) = v.as_f64().map(new) else { return };
        *v = if v.is_f64() { r.into() } else { (r as i64).into() };
        t.set_settings(&s);
        say(format!("Size {r}"));
    }
    /// Hands the mouse over the world to the camera and the tool.
    fn mouse(&mut self, game: &mut dyn Client, world: &egui::Response, points: [f32; 2], keys: &keys::Frame, seconds: f64, fallen: Option<Dragged>, typing: bool) {
        const BUTTONS: [PointerButton; 5] = [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle, PointerButton::Extra1, PointerButton::Extra2];
        let modifiers = keys.modifiers;
        let (at, pressed, released) = world.ctx.input(|i| (i.pointer.latest_pos(), BUTTONS.into_iter().find(|b| i.pointer.button_pressed(*b)), BUTTONS.map(|b| i.pointer.button_released(b))));
        let over = world.contains_pointer();
        let Some(at) = at.map(|p| [p.x / points[0], p.y / points[1]]) else { return };
        let Some(ray) = camera::mouse_ray(at) else { return };
        // A block carried from the world and back stays as it was.
        if let Some(Dragged(b)) = fallen.filter(|_| !matches!(self.drag, Some((Drag::Carry(..), _))))
            && let Some(hit) = game.ray(ray, tuning::EDITOR_REACH)
        {
            drop_blocks(&mut cx!(self, game), b, hit.pos);
        }
        if over && self.drag.is_none() {
            self.under = game.ray(ray, tuning::EDITOR_REACH).map(|h| h.pos);
        } else if !over {
            self.under = None;
        }
        let flies = !typing && self.held(game, keys)[..6].contains(&true);
        self.wheel(game, world, ray, modifiers, over, seconds);
        // The end of a drag, wherever the mouse is.
        let ended = self.drag.as_ref().is_some_and(|d| match d.1 {
            Some(b) => BUTTONS.iter().zip(released).any(|(a, r)| r && *a == b),
            None => typing || !keys.down("glance"),
        });
        if ended && !matches!(self.drag, Some((Drag::Use, _))) {
            let clicked = matches!(self.drag, Some((Drag::Turn(_, Some(since)), _)) if since.elapsed().as_millis() < tuning::CLICK_MS);
            if let Some((Drag::Carry(state, Some(_)), _)) = self.drag {
                self.active = state;
                used(&self.states, state);
                say(format!("{} in hand", widgets::name(&self.states, state)));
            }
            self.stop(game);
            if clicked && over && self.placement.is_none() && self.tool.and_then(|i| self.tools.get(i)).is_some_and(|t| t.clicks()) {
                self.hand(game, Phase::Press, ray, modifiers);
                self.hand(game, Phase::Release, ray, modifiers);
            }
        }
        if self.drag.is_none() && over && pressed.is_none() && !typing && !modifiers.command && keys.down("glance") {
            (self.drag, self.slack) = (Some((Drag::Look, None)), None);
            game.host().mod_screen_grab_pointer(ID, true);
        }
        if over && self.drag.is_none() && pressed == Some(PointerButton::Primary) && crate::panels::masks::picking() {
            crate::panels::masks::picked(game.ray(ray, tuning::EDITOR_REACH).map(|h| game.state(h.pos)), &self.states);
            return;
        }
        // What the left button takes hold of, it takes: also while it turns the camera elsewhere.
        let plain = pressed == Some(PointerButton::Primary) && !modifiers.command && !modifiers.alt;
        let handle = plain && over && self.drag.is_none() && {
            crate::gizmo::found();
            self.hand(game, Phase::Hover, ray, modifiers);
            crate::gizmo::found()
        };
        if let (None, Some(button), true) = (&self.drag, pressed, over) {
            // A field that was typed in lets go of the movement keys.
            world.ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
            self.slack = Some([0.0; 2]);
            // Ctrl also flies faster: then it asks for nothing else.
            let with = egui::Modifiers { command: modifiers.command && !flies, ..modifiers };
            let button = Some(button);
            let hands = if self.tool.is_some() || self.placement.is_some() { "use" } else { "look" };
            let ids = ["rotate", "arcball", "pan", "radius", "pick", hands];
            match button.and_then(|b| if handle { Some("use") } else { keys::mouse(&ids, input::button_name(b), with) }) {
                Some("look") => self.drag = Some((Drag::Look, button)),
                Some("rotate") => self.drag = Some((Drag::Turn(at, plain.then(Instant::now)), button)),
                Some("arcball") => {
                    self.slack = None;
                    let from = if config::with(|c| c.arcball_center) { [0.5, 0.5] } else { at };
                    let center = self.point(game, from, 16.0);
                    self.drag = Some((Drag::Orbit(center), button));
                }
                Some("pan") => {
                    let point = self.point(game, at, 32.0);
                    self.drag = Some((Drag::Pan(point), button));
                }
                Some("radius") => {
                    let r = self.tool.and_then(|i| self.tools.get(i)).and_then(|t| t.settings().get("radius")?.as_f64());
                    self.drag = r.map(|r| (Drag::Radius(r, 0.0), button));
                }
                Some("pick") => {
                    self.drag = game.ray(ray, tuning::EDITOR_REACH).map(|hit| (Drag::Carry(game.state(hit.pos), Some(at)), button));
                }
                Some("use") => {
                    // A tool that lays the block in hand makes it a used one.
                    if !handle && let Some(t) = self.tool.and_then(|i| self.tools.get_mut(i)) && toolbox::lays(&**t) && t.blocks().is_none() {
                        used(&self.states, self.active);
                    }
                    self.drag = Some((Drag::Use, button));
                    self.steady = None;
                    self.hand(game, Phase::Press, ray, modifiers);
                    return;
                }
                _ => {}
            }
            if self.looking() {
                game.host().mod_screen_grab_pointer(ID, true);
            }
        }
        match self.drag {
            Some((Drag::Use, _)) => {
                if self.tool.and_then(|i| self.tools.get(i)).is_some_and(|t| t.every_move()) {
                    let on_way: Vec<egui::Pos2> = world.ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::PointerMoved(p) = e { Some(*p) } else { None }).collect());
                    for p in on_way.iter().take(on_way.len().saturating_sub(1)) {
                        if let Some(ray) = camera::mouse_ray([p.x / points[0], p.y / points[1]]) {
                            self.hand(game, Phase::Drag, ray, modifiers);
                        }
                    }
                }
                let ray = self.steadied(at, seconds, ended).and_then(camera::mouse_ray).unwrap_or(ray);
                self.hand(game, Phase::Drag, ray, modifiers);
                if ended {
                    // The tool saw where the drag ended, also if it all came in one frame.
                    self.hand(game, Phase::Release, ray, modifiers);
                    self.drag = None;
                }
            }
            Some((Drag::Pan(point), _)) => self.camera.pan(point, ray),
            Some((Drag::Turn(from, Some(_)), b)) => {
                if (vec2(at[0] - from[0], at[1] - from[1]) * vec2(points[0], points[1])).length() > tuning::CLICK {
                    self.drag = Some((Drag::Turn(at, None), b));
                }
            }
            Some((Drag::Carry(state, Some(from)), b)) => {
                if (vec2(at[0] - from[0], at[1] - from[1]) * vec2(points[0], points[1])).length() > tuning::CLICK {
                    self.drag = Some((Drag::Carry(state, None), b));
                    egui::DragAndDrop::set_payload(&world.ctx, Dragged(vec![state]));
                }
            }
            Some((Drag::Turn(from, None), b)) => {
                let (by, speed) = config::with(|c| (if c.invert_rotation { -1.0 } else { 1.0 }, c.turn_speed));
                self.camera.drag(from, at, by * speed);
                self.drag = Some((Drag::Turn(at, None), b));
            }
            None if over => self.hand(game, Phase::Hover, ray, modifiers),
            _ => {}
        }
    }
    /// The wheel over the world moves the player to what is under the mouse, or to what the camera
    /// goes round, and never changes the speed. With Alt it sets the size of the tool.
    fn wheel(&mut self, game: &mut dyn Client, world: &egui::Response, ray: Ray, m: egui::Modifiers, over: bool, seconds: f64) {
        // Shift turns the wheel sideways on some systems.
        let lines = f64::from(world.ctx.input(|i| i.events.iter().map(|e| if let egui::Event::MouseWheel { delta, .. } = e { delta.x + delta.y } else { 0.0 }).sum::<f32>()));
        if lines != 0.0 {
            let now = self.wheel.filter(|w| w.1.elapsed().as_millis() < tuning::WHEEL_REST).map(|w| w.0).unwrap_or_else(|| {
                self.sizing = 0.0;
                match () {
                    () if self.drag.as_ref().is_some_and(|d| !matches!(d.0, Drag::Use)) => Wheel::Zoom,
                    () if !over => Wheel::Nothing,
                    () if m.alt => Wheel::Size,
                    () => Wheel::Zoom,
                }
            });
            self.wheel = Some((now, Instant::now()));
            match now {
                Wheel::Zoom => self.zooming += lines,
                Wheel::Size => {
                    // A trackpad gives parts of a line.
                    self.sizing += lines;
                    let whole = self.sizing.trunc();
                    self.sizing -= whole;
                    if whole != 0.0 {
                        self.resize(|r| (0..whole.abs() as u32).fold(r, |r, _| (r + whole.signum() * if r >= 20.0 { (r / 10.0).floor() } else { 1.0 }).max(0.0)));
                    }
                }
                Wheel::Nothing => {}
            }
        }
        let round = if let Some((Drag::Orbit(c), _)) = self.drag { Some(c) } else { None };
        // The pointer is held in place while one looks around: ahead then.
        let ray = if self.looking() { camera::mouse_ray([0.5; 2]).unwrap_or(ray) } else { ray };
        if self.zooming != 0.0 {
            let part = if self.zooming.abs() < 0.02 { self.zooming } else { self.zooming * (1.0 - (-seconds / tuning::ZOOM_EASE).exp()) };
            self.zooming -= part;
            let eye = self.camera.pos;
            if let Some(c) = round {
                // To what it goes round.
                let to = glam::DVec3::from_array(c) - glam::DVec3::from_array(eye);
                if part < 0.0 || to.length() > tuning::ZOOM_NEAR {
                    self.camera.zoom(to.normalize_or_zero().to_array(), to.length(), part);
                }
            } else {
                let far = game.ray(ray, tuning::EDITOR_REACH).map_or(tuning::ZOOM_SKY, |h| glam::DVec3::from_array(h.point).distance(eye.into()));
                self.camera.zoom(ray.dir, far, part);
            }
        }
    }
    /// The mouse for the tool: with smoothing it lags behind, and catches up at the end.
    fn steadied(&mut self, at: [f32; 2], seconds: f64, ended: bool) -> Option<[f32; 2]> {
        let lag = config::with(|c| c.smoothing) * tuning::SMOOTHING;
        if lag <= 0.0 || ended {
            self.steady = None;
            return Some(at);
        }
        let old = self.steady.unwrap_or(at);
        let k = 1.0 - (-seconds / lag).exp() as f32;
        self.steady = Some([old[0] + (at[0] - old[0]) * k, old[1] + (at[1] - old[1]) * k]);
        self.steady
    }
    /// The world's or a held clip's point under a place of the window, else one `far` ahead.
    fn point(&self, game: &mut dyn Client, at: [f32; 2], far: f64) -> [f64; 3] {
        let Some(ray) = camera::mouse_ray(at) else { return self.camera.pos };
        let ground = game.ray(ray, tuning::EDITOR_REACH).map(|h| h.point);
        let along = |t: f64| std::array::from_fn(|i| ray.from[i] + ray.dir[i] * t);
        let way = |p: [f64; 3]| (0..3).map(|i| (p[i] - ray.from[i]) * ray.dir[i]).sum::<f64>();
        let held = self.placement.as_ref().and_then(|p| enters(ray, p.clip.bounds(p.at)));
        match (ground, held) {
            (Some(g), Some(t)) if t < way(g) => along(t),
            (Some(g), _) => g,
            (None, Some(t)) => along(t),
            _ => along(far),
        }
    }
    /// The gizmo of a placement comes first, then the tool.
    fn hand(&mut self, game: &mut dyn Client, phase: Phase, ray: Ray, modifiers: egui::Modifiers) {
        if crate::placement::pointer(&Pointer { phase, ray, hit: None, modifiers }, &mut cx!(self, game)) {
            return;
        }
        self.tell(self.tool, phase, game, Some(ray), modifiers);
    }
    fn tell(&mut self, tool: Option<usize>, phase: Phase, game: &mut dyn Client, ray: Option<Ray>, modifiers: egui::Modifiers) {
        let Some(t) = tool.and_then(|i| self.tools.get_mut(i)) else { return };
        let hit = ray.and_then(|r| game.ray(r, tuning::EDITOR_REACH));
        let ray = ray.unwrap_or(Ray { from: self.camera.pos, dir: [0.0, -1.0, 0.0] });
        let mut cx = cx!(self, game);
        t.pointer(Pointer { phase, ray, hit, modifiers }, &mut cx);
    }
    fn keys(&mut self, game: &mut dyn Client, menu: bool, keys: &keys::Frame, typing: bool) {
        self.typed.retain(|t| t.1.elapsed() < Duration::from_secs(2));
        if config::with(|c| c.show_keys) {
            self.typed.extend(keys.pressed.iter().map(|(k, m)| (keys::Chord { ctrl: m.command, shift: m.shift, alt: m.alt, key: k.clone() }.show(), Instant::now())));
        }
        if crate::panels::keybinds::catching() {
            return;
        }
        let toggled = std::mem::take(&mut *lock(&TOGGLED)) && !typing;
        let escape = keys.pressed.iter().any(|k| k.0 == "escape");
        if escape && !toggled {
            if widgets::choosing() {
                widgets::stop_choosing();
            } else if crate::panels::masks::stop_picking() {
            } else if self.drag.is_some() {
                self.stop(game);
            } else if self.op.is_some() {
                self.op = None;
            } else if !typing && !menu && !form::float::shut_last(&self.ctx) {
                self.close(game);
            }
            return;
        }
        if toggled {
            self.close(game);
            return;
        }
        if typing {
            return;
        }
        // While blocks are held over the world their keys win over fill and replace.
        if self.placement.is_some() && (keys.hit("confirm") || keys.hit("paste")) {
            crate::placement::confirm(&mut cx!(self, game), false, false);
            return;
        }
        if self.placement.is_some() && keys.hit("place_select") {
            crate::placement::confirm(&mut cx!(self, game), false, true);
            return;
        }
        if self.placement.is_some() && keys.hit("delete") {
            self.placement = None;
            return;
        }
        if self.placement.is_some() {
            let mut cx = cx!(self, game);
            if keys.keys().fold(false, |used, (k, m)| crate::placement::pressed(k, m, &mut cx) || used) {
                return;
            }
        }
        if keys.hit("confirm") && let Some((i, _)) = self.op.take_if(|o| self.ops[o.0].missing(&cx!(self, game)).is_none()) {
            self.ops[i].run(&mut cx!(self, game));
            if self.ops[i].menu() == "Operations" {
                self.ran = Some(i);
            }
            return;
        }
        if let Some(t) = self.tool {
            let mut cx = cx!(self, game);
            if keys.keys().fold(false, |used, (k, m)| self.tools[t].pressed(k, m, &mut cx) || used) {
                return;
            }
        }
        // Nothing waited for it: Enter lets the selection go.
        if keys.hit("confirm") {
            self.selection.clear();
            return;
        }
        let fixed = keys::ACTIONS.iter().filter(|a| !["Mouse", "Movement", "Placement"].contains(&a.group)).map(|a| a.id.to_owned());
        for id in fixed.chain(keys::dynamic().into_iter().map(|d| d.id)) {
            if keys.hit(&id) {
                self.act(game, &id);
            }
        }
    }
    /// Does an action, from its key or a menu.
    fn act(&mut self, game: &mut dyn Client, id: &str) {
        if let Some(t) = id.strip_prefix("tool.").and_then(|id| self.tools.iter().position(|t| t.id() == id)) {
            self.stop(game);
            self.tool = if self.tool == Some(t) { None } else { Some(t) };
            return;
        }
        if let Some(o) = id.strip_prefix("operation.").and_then(|id| self.ops.iter().position(|o| o.id() == id)) {
            self.op = Some((o, true));
            return;
        }
        if let Some(n) = keys::VIEWS.iter().position(|v| *v == id) {
            if let Some(v) = self.views.all.get(n).map(|v| v.id)
                && let Some(at) = self.dock.find_tab(&Tab::View(v))
            {
                let _ = self.dock.set_active_tab(at);
                self.to_view(game, v);
            }
            return;
        }
        match id {
            "search" => search::toggle(&self.tools, &self.ops, &self.panels, &self.states),
            "go_to" => {
                let held = self.placement.as_ref().map(|p| p.clip.bounds(p.at));
                let Some(b) = held.or_else(|| self.selection.bounds()) else { return say("Select blocks first") };
                // The player follows the camera at the end of the frame.
                let s = whole_of(b, self.camera.yaw, self.camera.pitch);
                self.camera.start(s.pos, s.yaw, s.pitch);
            }
            "copy" | "copy_air" | "cut" | "duplicate" | "delete" if self.selection.is_empty() => say("Select blocks first"),
            "undo" | "redo" => {
                if crate::placement::step(&mut cx!(self, game), id == "undo") == crate::placement::Went::Held {
                    return;
                }
                let went = if id == "undo" { self.history.undo(&self.dimension) } else { self.history.redo(&self.dimension) };
                if !went && self.history.notice.is_none() {
                    say(format!("Nothing to {id}"));
                }
            }
            "copy" => crate::placement::take(&mut cx!(self, game), Take::Clipboard, false),
            "copy_air" => crate::placement::take(&mut cx!(self, game), Take::Clipboard, true),
            "cut" => crate::placement::take(&mut cx!(self, game), Take::Cut, false),
            "duplicate" => crate::placement::take(&mut cx!(self, game), Take::Duplicate, false),
            "paste" => {
                if let Some(clip) = self.clipboard.clone() {
                    // Where the mouse points, and with it from there on; else in the middle of the view.
                    let mouse = self.ctx.input(|i| i.pointer.latest_pos()).filter(|_| self.under.is_some()).map(|p| [p.x / self.points.x, p.y / self.points.y]);
                    let ray = camera::mouse_ray(mouse.unwrap_or([0.5; 2]));
                    let hit = ray.and_then(|r| game.ray(r, tuning::EDITOR_REACH));
                    // In the open sky it hangs so far ahead that all of it is seen.
                    let far = f64::from(clip.size.into_iter().max().unwrap_or(1)) * 1.5 + 6.0;
                    let ahead = ray.map_or(self.camera.pos, |r| std::array::from_fn(|i| r.from[i] + r.dir[i] * far));
                    let mut p = Placement::new("Paste", clip.clone(), std::array::from_fn(|i| ahead[i].floor() as i32 - clip.size[i] / 2), None);
                    if let Some(h) = hit {
                        p.stand_on(h);
                    }
                    self.placement = Some(p);
                    say(crate::placement::hint());
                } else {
                    say("Nothing is copied yet");
                }
            }
            "delete" => self.history.run(Edit::fill("Delete", &self.selection, crate::world::AIR), &self.dimension),
            "show_selection" => shows("Selection", |c| &mut c.show_selection),
            "show_measures" => shows("Measurements", |c| &mut c.show_measures),
            "show_grid" => shows("Selection grid", |c| &mut c.show_grid),
            "show_biomes" => shows("Biomes", |c| &mut c.show_biomes),
            "show_annotations" => shows("Annotations", |c| &mut c.show_annotations),
            "show_ruler" => shows("Ruler", |c| &mut c.show_ruler),
            "collision" => {
                let on = config::with(|c| {
                    c.collide ^= true;
                    c.collide
                });
                say(if on { "Block collision on: blocks stop you" } else { "Block collision off: you fly through blocks" });
            }
            "show_displays" => crate::entities::hands::with(|h| h.options.displays ^= true),
            "show_markers" => crate::entities::hands::with(|h| h.options.markers ^= true),
            "repeat" => {
                let Some(o) = self.ran else { return say("Nothing to repeat yet: run something from Operations first") };
                match self.ops[o].missing(&cx!(self, game)) {
                    Some(why) => say(why),
                    None => {
                        say(format!("Again: {}", self.ops[o].name()));
                        self.ops[o].run(&mut cx!(self, game));
                    }
                }
            }
            "grow" | "shrink" if self.selection.is_empty() => say("Select blocks first"),
            "grow" | "shrink" => {
                let by = if id == "grow" { "select_expand" } else { "select_shrink" };
                if let Some(o) = self.ops.iter().position(|o| o.id() == by) {
                    self.ops[o].run(&mut cx!(self, game));
                }
            }
            "last_tool" => {
                if let Some(t) = self.before.1.filter(|t| *t < self.tools.len()) {
                    self.stop(game);
                    self.tool = Some(t);
                }
            }
            _ => {}
        }
    }
    fn grant(&mut self, game: &mut dyn Client, w: Wish) {
        match w {
            Wish::Action(id) => self.act(game, &id),
            Wish::Tool(id) => {
                if self.tool.is_none_or(|t| self.tools[t].id() != id) {
                    self.act(game, &format!("tool.{id}"));
                }
            }
            Wish::Toggle(id) => layout::toggle(&mut self.dock, id),
            Wish::Show(id) => layout::show(&mut self.dock, id),
            Wish::Block(s) => {
                self.active = s;
                used(&self.states, s);
            }
            Wish::Place(path) => match crate::panels::blueprints::load(&path, None, &mut cx!(self, game)) {
                Ok(()) => self.act(game, "paste"),
                Err(e) => say(e),
            },
            Wish::LookAt(p) => self.camera.look_at(p),
            Wish::NewView => {
                let id = self.views.add(Spot::of(&self.camera), &self.dimension);
                layout::add_view(&mut self.dock, id);
            }
            Wish::OpenImage => crate::panels::image::open(),
            Wish::Close => self.close(game),
            Wish::Layout(a) => self.arrange(game, a),
        }
    }
    fn arrange(&mut self, game: &mut dyn Client, a: Arrange) {
        let (panels, views) = (&self.panels, &self.views);
        let exists = |t: &Tab| match t {
            Tab::View(id) => views.get(*id).is_some(),
            Tab::Window(id) => id == "options" || panels.iter().any(|p| p.id() == id && !p.floats()),
        };
        let mut new = match a {
            Arrange::Keep => {
                let v = layout::save(&self.dock);
                config::with(|c| c.default_layout = v);
                say("Layout saved as default");
                return;
            }
            Arrange::Copy => {
                copy_text(game.host(), &layout::save(&self.dock).to_string());
                say("Layout copied");
                return;
            }
            Arrange::Restore => layout::load(&config::with(|c| c.default_layout.clone()), exists).unwrap_or_else(|| layout::first(inner(self.points))),
            Arrange::First => layout::first(inner(self.points)),
            Arrange::Paste => {
                let text = pasted_text(game.host());
                match serde_json::from_str(&text).ok().and_then(|v| layout::load(&v, exists)) {
                    Some(d) => d,
                    None => {
                        say("There is no layout in the clipboard");
                        return;
                    }
                }
            }
        };
        new.retain_tabs(|t| exists(t));
        for v in &self.views.all {
            if new.find_tab(&Tab::View(v.id)).is_none() {
                layout::add_view(&mut new, v.id);
            }
        }
        self.dock = new;
    }
    fn textures(&mut self, game: &mut dyn Client, mut delta: egui::TexturesDelta) {
        for (id, image) in std::mem::take(&mut delta.set).into_iter().flat_map(|(id, l)| l.into_iter().map(move |i| (id, i))) {
            let egui::ImageData::Color(pixels) = &image.image;
            let size = pixels.resolution().map(|n| n as u32);
            let rgba: Vec<u8> = pixels.pixels().iter().flat_map(|c| paint::straight(*c)).collect();
            if let Err(e) = game.texture(&paint::texture_name(id), image.pos.map(|p| p.map(|n| n as u32)), size, &rgba) {
                log::warn!("window texture {id:?}: {e}");
            }
        }
        for id in std::mem::take(&mut delta.free) {
            let _ = game.texture(&paint::texture_name(id), None, [0, 0], &[]);
        }
    }
    fn overlay(&mut self) {
        if self.meshed != self.selection.revision {
            self.meshed = self.selection.revision;
            self.mesh = Arc::new(mesh::build(&self.selection));
            crate::masks::selected(&self.selection);
        }
        if self.tool.is_some() && self.tool != self.before.0 {
            self.before = (self.tool, self.before.0);
        }
        let mut out = Overlay::default();
        let (biomes, annotations, ruler) = config::with(|c| (c.show_biomes, c.show_annotations, c.show_ruler));
        if biomes && is_open() {
            biomes::draw(&mut out);
        }
        let mut measured = None;
        if config::with(|c| c.show_selection) {
            (out.selection, out.selection_version) = (self.mesh.clone(), self.meshed);
            measured = self.selection.bounds().map(|b| (b, b.volume() == self.selection.count()));
            out.outlined = measured.is_some_and(|m| !m.1);
            out.grid = config::with(|c| c.show_grid);
        }
        if is_open() && !self.looking() && let Some(t) = self.tool.and_then(|i| self.tools.get(i)) {
            t.draw(&mut out);
        }
        if is_open() && let Some(o) = self.op.and_then(|o| self.ops.get(o.0)) {
            o.draw(&mut out);
        }
        // What a tool has open is measured rather than the selection; what is held has its own frame.
        out.measured = out.measured.or(measured.filter(|_| self.placement.is_none()));
        // Shut, only what stays of the tools and the builder tools of normal play draw.
        let open = is_open();
        if !open {
            out = Overlay::default();
        }
        for (_, t) in self.tools.iter().enumerate().filter(|(i, t)| (!open || self.tool != Some(*i)) && match t.id() { "annotation" => annotations, "ruler" => ruler, _ => true }) {
            t.leaves(&mut out);
        }
        if !open {
            let mut shown = !out.lines.is_empty() || !out.regions.is_empty() || !out.pictures.is_empty();
            shown |= crate::ingame::overlay(&mut out);
            shown |= crate::entities::play::overlay(&mut out);
            crate::world::ghosts::want(if shown { &out.ghosts } else { &[] });
            *lock(&OVERLAY) = shown.then_some(out);
            return;
        }
        crate::placement::draw(&mut self.placement, &self.states, &mut out);
        crate::ingame::outlines(&mut out);
        measure::draw(&mut out);
        crate::world::ghosts::want(&out.ghosts);
        *lock(&OVERLAY) = Some(out);
    }
}

/// The window of an operation: what it does, its options and the main button. One without options
/// runs at once. The one that ran, if it is worth doing again: it changes blocks.
fn operation(ctx: &egui::Context, ops: &mut [Box<dyn Operation>], open: &mut Option<(usize, bool)>, cx: &mut Cx<'_>, world: egui::Rect) -> Option<usize> {
    let (i, fresh) = (*open)?;
    let o = ops.get_mut(i)?;
    let (mut stay, mut run, mut empty) = (true, false, false);
    egui::Window::new(o.name()).id(egui::Id::unique(("buildedit operation", o.id()))).title_bar(false).resizable([true, false]).default_pos(world.left_top() + vec2(18.0, 18.0)).default_width(300.0).show(ctx, |ui| {
        if form::title(ui, o.name()) {
            stay = false;
        }
        form::note(ui, o.describe());
        ui.add_space(4.0);
        let r = ui.scope(|ui| form::glossary::within(o.id(), || form::form(|| o.options(ui, cx)))).response.rect;
        empty = r.height() < 1.0;
        let missing = o.missing(cx);
        let now = cx.history.busy || missing.is_some();
        ui.add_space(8.0);
        if let Some(m) = missing {
            form::note(ui, m);
        }
        ui.allocate_ui_with_layout(vec2(ui.available_width(), theme::TALL), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Enter in a field does what it does elsewhere: run and close.
            let entered = !now && form::entered(ui);
            run = form::primary(ui, !now, o.verb(), "confirm").clicked() || entered;
            stay &= !form::quiet(ui, "Cancel").clicked() && !entered;
        });
    });
    let ran = run || fresh && empty;
    if ran {
        o.run(cx);
    }
    let again = o.menu() == "Operations";
    *open = (stay && !(fresh && empty)).then_some((i, false));
    (ran && again).then_some(i)
}
/// Windows that stand at a place of the world.
fn floating(ctx: &egui::Context, tabs: &mut Tabs<'_, '_>, world: egui::Rect, points: [f32; 2]) {
    // The options' window has them, and the world stays free.
    let there = tabs.fronts.contains(&Tab::Window("options".into()));
    for p in tabs.panels.iter_mut().filter(|p| p.floats()) {
        if there && ["selection_popup", "placement"].contains(&p.id()) {
            continue;
        }
        let Some(at) = p.wanted(&tabs.cx) else { continue };
        let lower = world.center_bottom() - vec2(0.0, 120.0);
        let at = camera::on_screen(at).map_or(lower, |[x, y]| egui::pos2(x * points[0], y * points[1]));
        let id = egui::Id::unique(("buildedit floating", p.id()));
        let size = ctx.memory(|m| m.area_rect(id)).map_or(vec2(200.0, 120.0), |r| r.size());
        egui::Area::new(id).order(egui::Order::Middle).fixed_pos(world.shrink2(vec2(4.0, 4.0)).with_max_x((world.right() - size.x - 4.0).max(world.left() + 5.0)).with_max_y((world.bottom() - size.y - 4.0).max(world.top() + 5.0)).clamp(at + vec2(150.0, 14.0))).show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| p.show(ui, &mut tabs.cx));
        });
    }
}
/// Turns a layer of the view on or off, and says so.
fn shows(name: &str, of: impl Fn(&mut config::Config) -> &mut bool) {
    let on = config::with(|c| {
        *of(c) ^= true;
        *of(c)
    });
    say(format!("{name} {}", if on { "shown" } else { "hidden" }));
}
/// `1 block`, `1 234 blocks`
pub fn count(n: u64) -> String {
    format!("{} block{}", grouped(n), if n == 1 { "" } else { "s" })
}
/// Why work on `blocks` blocks is not begun, if they are more than `most`: numbers have no limit,
/// memory and patience do.
pub fn too_large(blocks: f64, most: f64) -> Option<String> {
    if blocks <= most {
        return None;
    }
    let of = [(1e12, "trillion"), (1e9, "billion"), (1e6, "million"), (1e3, "thousand")].into_iter().find(|u| blocks >= u.0 * 0.9995);
    Some(match of {
        _ if !(blocks < 1e15) => "Too large: more blocks than a world has. Make it smaller.".into(),
        Some((one, name)) => format!("Too large: about {:.0} {name} blocks. Make it smaller.", blocks / one),
        None => format!("Too large: {}. Make it smaller.", count(blocks as u64)),
    })
}
/// Nothing is placed before it is made.
pub const MAKING: &str = "Still being worked out. Try again in a moment.";
/// The same as [`too_large`] for work whose blocks nobody can count.
pub const TOO_LONG: &str = "This would take minutes. Make it smaller.";
fn pressed_keys(ctx: &egui::Context, typed: &[(String, Instant)], world: egui::Rect) {
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("buildedit typed")));
    let mut at = world.left_bottom() + vec2(12.0, -34.0);
    for (k, since) in typed.iter().rev().take(6) {
        let fade = (2.0 - since.elapsed().as_secs_f32()).clamp(0.0, 1.0);
        let t = theme::now();
        let text = p.layout_no_wrap(k.clone(), egui::FontId::proportional(theme::LARGE), t.text.gamma_multiply(fade));
        let r = egui::Rect::from_min_size(at, text.size() + vec2(3.0, 1.0) * theme::GAP);
        p.rect_filled(r, 0.0, t.deep.gamma_multiply(fade));
        p.galley(r.min + vec2(1.5, 0.5) * theme::GAP, text, t.text);
        at.y -= 30.0;
    }
}
/// Where a ray enters a box.
fn enters(ray: Ray, b: crate::world::Bounds) -> Option<f64> {
    let (mut near, mut far) = (0.0f64, f64::INFINITY);
    for i in 0..3 {
        let (a, z) = ((f64::from(b.min[i]) - ray.from[i]) / ray.dir[i], (f64::from(b.max[i]) + 1.0 - ray.from[i]) / ray.dir[i]);
        near = near.max(a.min(z));
        far = far.min(a.max(z));
    }
    (near <= far).then_some(near)
}
/// One of several blocks, the same for a position every time.
fn one_of(all: &[u32], p: crate::world::P) -> u32 {
    let h = p.iter().fold(0x9E37_79B9_7F4A_7C15u64, |h, &v| (h ^ v as u32 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9).rotate_left(31));
    all[((h ^ h >> 29) % all.len() as u64) as usize]
}
/// Blocks dropped on the world: into the selection they fill it, on any other block they take the
/// place of that block and all like it that touch.
fn drop_blocks(cx: &mut Cx<'_>, blocks: Vec<u32>, at: crate::world::P) {
    use crate::world::{Bounds, blocks::Reader, edit::Builder};
    if blocks.is_empty() {
        return;
    }
    let mask = cx.mask.clone();
    let states = cx.states.clone();
    let r = tuning::FLOOD_REACH;
    let inside = cx.selection.contains(at);
    let area = if inside { cx.selection.clone() } else { Selection::default() };
    let bounds = area.bounds().unwrap_or(Bounds { min: at.map(|v| v - r), max: at.map(|v| v + r) });
    let around = Bounds { min: bounds.min.map(|v| v - 1), max: bounds.max.map(|v| v + 1) };
    let snapshot = cx.game.snapshot(around);
    cx.history.compute(snapshot, cx.dimension, move |world| {
        let (mut read, mut out) = (Reader::new(world), Builder::default());
        let put = |p, old: u32, read: &mut Reader<'_>, out: &mut Builder| {
            if mask.as_ref().is_none_or(|m| m.test(read, &states, p)) {
                out.set(p, states.alike(old, one_of(&blocks, p)));
            }
        };
        if inside {
            for (s, m) in area.sections() {
                for i in m.iter() {
                    put(crate::world::block_at(s, i), 0, &mut read, &mut out);
                }
            }
            return out.finish("Fill");
        }
        let like = |state: u32| states.states.get(state as usize).map(|s| s.block);
        let kind = like(read.get(at));
        let (mut seen, mut next) = (std::collections::HashSet::from([at]), std::collections::VecDeque::from([at]));
        while let Some(p) = next.pop_front() {
            let old = read.get(p);
            put(p, old, &mut read, &mut out);
            for (axis, by) in [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)] {
                let mut q = p;
                q[axis] += by;
                if seen.len() < tuning::FLOOD_LIMIT && bounds.contains(q) && !seen.contains(&q) && like(read.get(q)) == kind {
                    seen.insert(q);
                    next.push_back(q);
                }
            }
        }
        out.finish("Replace")
    });
}
#[cfg(test)]
mod taps {
    use super::Tap;
    #[test]
    fn a_tap_switches_and_a_shortcut_does_not() {
        let mut on = false;
        let mut t = Tap::default();
        let mut go = |steps: &[(bool, bool)]| {
            for (down, used) in steps {
                on ^= t.step(*down, *used);
            }
            on
        };
        assert!(go(&[(true, false), (true, false), (false, false)]));
        // Ctrl+Z, twice with the key held.
        assert!(go(&[(true, false), (true, true), (true, true), (false, false)]));
        assert!(go(&[(true, true), (false, false)]));
        assert!(!go(&[(true, false), (false, false)]));
    }
}
