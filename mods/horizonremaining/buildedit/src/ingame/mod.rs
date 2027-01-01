//! Normal play: the context menu, switches (replace mode, infinite reach, ...) and builder tools.
//! `lib.rs` calls these from its hooks; code that needs the game's private parts is in
//! `native/ingame.rs`, which asks [`on`], [`settings`] and [`slot`] and hands clicks over with [`act`].
//! Everything here is only for an operator in creative in their own world: else [`on`] is false and
//! no key, click or number is touched.
pub mod blocks;
pub mod creative;
pub mod hotbars;
pub mod menu;
mod pictures;
pub mod tools;

use crate::api::{Cx, Ghost, Hit, Overlay};
use crate::editor::server::{self, Ask};
use crate::world::edit::Builder;
use crate::world::P;
use crate::world::clip::Clip;
use crate::world::states::States;
use crate::{ID, tuning};
use mod_api::{HostBlockStates, ClientHost, Flow, KeyRegistration, ServerHost};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The switches, kept in `config/buildedit/ingame.json`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub bulldozer: bool,
    pub replace: bool,
    pub type_replace: bool,
    /// The block to come is shown in replace mode and in the air; `ghost_always`: on the ground too.
    pub ghost: bool,
    pub ghost_always: bool,
    /// How many connected blocks a middle click takes, and how far the symmetry reaches.
    pub connected_limit: i32,
    pub symmetry_range: i32,
    pub force: bool,
    pub no_updates: bool,
    pub tinker: bool,
    pub infinite_reach: bool,
    /// Blocks; below 5 there is none.
    pub reach_limit: i32,
    pub fast_place: bool,
    pub angel: bool,
    pub no_clip: bool,
    /// The builder tools' slot right of the hotbar.
    pub tool_slot: bool,
    pub direction_lock: bool,
    /// The middle click selects the connected blocks of a kind instead of growing the box.
    pub middle_connected: bool,
    /// Right click takes displays and markers, left click opens their window.
    pub swap_entity_clicks: bool,
    /// One set of hotbars for all worlds.
    pub shared_hotbars: bool,
    pub keep_existing: bool,
    pub copy_entities: bool,
    pub copy_air: bool,
    /// The context menu in another gamemode switches to creative; off, it stays shut there.
    pub auto_creative: bool,
    /// The context menu's key opens and shuts it instead of holding it.
    pub menu_toggles: bool,
    /// Flight in play, percent.
    pub fly_speed: f64,
    pub fly_camera: bool,
    /// 0 to 1; None is the game's own.
    pub momentum: Option<f64>,
    /// Block attributes: what is outlined, and what the crosshair meets.
    pub show_collision: bool,
    pub show_light: bool,
    pub show_voids: bool,
    pub show_moving: bool,
    pub expand_hitboxes: bool,
    pub solid_fluids: bool,
    /// A block in hand is placed against a chest instead of opening it.
    pub prevent_interactions: bool,
    pub key_hints: bool,
    /// The creative inventory: Enter in the search, and our two tabs.
    pub search_add: bool,
    pub color_tab: bool,
    pub gradient_tab: bool,
    /// The blocks both tabs offer: full cubes, solid, opaque, the same on all sides.
    pub color_filter: [bool; 4],
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            bulldozer: true,
            replace: false,
            type_replace: false,
            ghost: true,
            ghost_always: false,
            connected_limit: tuning::BUILDER_CONNECTED_LIMIT as i32,
            symmetry_range: tuning::SYMMETRY_RANGE,
            force: false,
            no_updates: false,
            tinker: false,
            infinite_reach: false,
            reach_limit: -1,
            fast_place: true,
            angel: true,
            no_clip: false,
            tool_slot: true,
            direction_lock: true,
            middle_connected: false,
            swap_entity_clicks: false,
            shared_hotbars: false,
            keep_existing: false,
            copy_entities: true,
            copy_air: false,
            auto_creative: false,
            menu_toggles: false,
            fly_speed: 100.0,
            fly_camera: false,
            momentum: None,
            show_collision: false,
            show_light: false,
            show_voids: false,
            show_moving: false,
            expand_hitboxes: false,
            solid_fluids: false,
            search_add: true,
            color_tab: true,
            gradient_tab: true,
            color_filter: [true, true, true, false],
            prevent_interactions: false,
            key_hints: true,
        }
    }
}
impl Settings {
    fn shows(&self) -> bool {
        self.show_collision || self.show_light || self.show_voids || self.show_moving
    }
}
/// The square buttons of the context menu: name, two letters, its switch.
pub type Switch = (&'static str, fn(&mut Settings) -> &mut bool);
pub const SWITCHES: &[Switch] = &[
    ("Bulldozer", |s| &mut s.bulldozer),
    ("Replace mode", |s| &mut s.replace),
    ("Force place", |s| &mut s.force),
    ("No updates", |s| &mut s.no_updates),
    ("Tinker", |s| &mut s.tinker),
    ("Infinite reach", |s| &mut s.infinite_reach),
    ("Fast place", |s| &mut s.fast_place),
    ("Angel placement", |s| &mut s.angel),
    ("No clip", |s| &mut s.no_clip),
];
const MENU: &str = "key.buildedit.context_menu";
const TOOL: &str = "key.buildedit.tool_slot";
const JUMP: &str = "key.buildedit.jump_to_block";
const ORBIT: &str = "key.buildedit.orbit_camera";
const INVISIBLE: &str = "key.buildedit.invisible_blocks";
const NUDGE: [&str; 2] = ["key.buildedit.nudge_forwards", "key.buildedit.nudge_backwards"];
/// A key for each switch, in their order; only Replace Mode has one at first.
/// What is outlined and which entities have dots, a key for each.
const VIEW_KEYS: [(&str, &str); 5] = [
    ("key.buildedit.view_collision", "collision mesh"),
    ("key.buildedit.view_light", "light blocks"),
    ("key.buildedit.view_voids", "structure voids"),
    ("key.buildedit.view_displays", "dots of displays"),
    ("key.buildedit.view_markers", "dots of markers"),
];
const SWITCH_KEYS: [&str; 9] = [
    "key.buildedit.bulldozer", "key.buildedit.replace_mode", "key.buildedit.force_place", "key.buildedit.no_updates", "key.buildedit.tinker", "key.buildedit.infinite_reach", "key.buildedit.fast_place",
    "key.buildedit.angel_placement", "key.buildedit.no_clip",
];

/// A click taken from the game, for the next frame.
#[derive(Clone, Debug)]
pub enum Act {
    /// The held block's state at a place, a second half, and what was there. `exact` holds the
    /// states its item names (Ctrl+C); `replaces` in Replace Mode.
    Place { at: P, state: u32, second: Option<(P, u32)>, exact: Vec<(String, String)>, replaces: bool },
    Break(P),
    Tinker(Hit),
    /// Tinker with an item: the name of the new block ([`blocks::tinker_with`]).
    Turn(Hit, String),
    /// A block's data changed by hand: its place and all of it as binary NBT.
    Data(P, Vec<u8>),
    /// The builder tool: left, right, middle.
    Click(usize, Option<Hit>),
    Scroll(i32),
    Key(String),
}

#[derive(Default)]
struct State {
    /// The hotbar's slot when the tools' slot was taken.
    selected: Option<Option<u8>>,
    settings: Settings,
    /// As it is on disk.
    saved: Settings,
    loaded: bool,
    acts: Vec<Act>,
    /// Blocks to write at the next chance, with or without telling their neighbours.
    pending: Vec<(P, u32)>,
    name: &'static str,
    updates: bool,
    /// Written, their neighbours not told yet.
    told: Option<Vec<P>>,
    /// Written a moment ago: a held button must not write them again.
    fresh: HashMap<P, (u32, Instant)>,
    tools: tools::Tools,
    menu: menu::Menu,
    message: Option<(String, Instant)>,
    /// Boxes to outline, with their colour.
    invisible: Vec<([f64; 6], [u8; 4])>,
    /// The boxes of states whose collision is not what one sees.
    odd: HashMap<u32, Vec<[f64; 6]>>,
    looked: Option<Instant>,
    /// The block a click would place, and its picture once made.
    ghosted: (Option<Ghosted>, Option<Option<Arc<Clip>>>),
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
const LEVEL: [[f64; 6]; 1] = [[-3.1e7, -4096.0, -3.1e7, 3.1e7, 4096.0, 3.1e7]];
/// No Clip is on and the player flies; the server has been told.
static CLIPPED: AtomicBool = AtomicBool::new(false);
static CLIPS: AtomicBool = AtomicBool::new(false);
static SLOT: AtomicBool = AtomicBool::new(false);
static MENU_OPEN: AtomicBool = AtomicBool::new(false);
static DRAWING: AtomicBool = AtomicBool::new(false);
static FAR: AtomicBool = AtomicBool::new(false);
static ORBITS: AtomicBool = AtomicBool::new(false);
/// Light blocks can be aimed at; every block is aimed at as a full cube.
static AIMS: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
/// Fluids stop the crosshair, by our wish.
static FLUIDS: AtomicBool = AtomicBool::new(false);
type Order = Box<dyn FnOnce(&mut dyn ServerHost) + Send>;
static ORDERS: Mutex<Vec<Order>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(lock(&STATE).get_or_insert_default())
}
/// The player may use these: set each frame by the game's side.
pub fn on() -> bool {
    ON.load(Relaxed)
}
pub fn set_on(on: bool) {
    ON.store(on, Relaxed);
}
/// The builder tools' slot is in hand.
pub fn slot() -> bool {
    on() && SLOT.load(Relaxed)
}
pub fn menu_open() -> bool {
    MENU_OPEN.load(Relaxed)
}
/// The key of the orbit camera is held.
pub fn orbits() -> bool {
    on() && ORBITS.load(Relaxed)
}
/// Whether light blocks can be aimed at, and all blocks as full cubes.
pub fn aims() -> [bool; 2] {
    if on() && !crate::editor::is_open() { [AIMS[0].load(Relaxed), AIMS[1].load(Relaxed)] } else { [false; 2] }
}
/// The world's name and its save folder, for its hotbars.
pub fn set_world(name: &str, folder: &str) {
    with(|s| {
        if s.menu.world != name || s.menu.folder != folder {
            (s.menu.world, s.menu.folder) = (name.to_owned(), folder.to_owned());
        }
    });
}
/// Something of ours is drawn in the world.
pub fn drawing() -> bool {
    DRAWING.load(Relaxed)
}
pub fn settings() -> Settings {
    with(|s| s.settings)
}
pub fn act(a: Act) {
    with(|s| s.acts.push(a));
}
/// The mirrors of Setup Symmetry are on.
pub fn symmetry() -> bool {
    with(|s| s.tools.node.is_some_and(|n| n.active()))
}
/// Runs on the server's thread at its next tick.
fn order(f: impl FnOnce(&mut dyn ServerHost) + Send + 'static) {
    lock(&ORDERS).push(Box::new(f));
}
fn say(s: &mut State, text: impl Into<String>) {
    s.message = Some((text.into(), Instant::now()));
}

pub fn register(r: &mut dyn mod_api::Registrar) {
    let mut key = |id: &str, key: &str, label: &str| r.register_key_mapping(KeyRegistration::new(id, key).label(label).category("BuildEdit"));
    key(MENU, "key.keyboard.left.alt", "Context menu");
    key(TOOL, "key.keyboard.0", "Builder tool slot");
    for (id, s) in SWITCH_KEYS.iter().zip(SWITCHES) {
        key(id, if *id == SWITCH_KEYS[1] { "key.keyboard.r" } else { "key.keyboard.unknown" }, &format!("Toggle {}", s.0));
    }
    for (id, name) in VIEW_KEYS {
        key(id, "key.keyboard.unknown", &format!("Toggle {name}"));
    }
    key(JUMP, "key.keyboard.unknown", "Jump to block");
    key(ORBIT, "key.keyboard.unknown", "Orbit camera");
    key(INVISIBLE, "key.keyboard.unknown", "Toggle invisible blocks");
    key(NUDGE[0], "key.keyboard.unknown", "Nudge selection forwards");
    key(NUDGE[1], "key.keyboard.unknown", "Nudge selection backwards");
}
pub fn tick(_: &mut dyn ClientHost) {}
pub fn server_tick(host: &mut dyn ServerHost) {
    let all = std::mem::take(&mut *lock(&ORDERS));
    all.into_iter().for_each(|f| f(host));
    // The blocks of the whole level do not stop the player while No Clip flies; once per change,
    // so another mod's boxes stay as they are.
    let clips = CLIPS.load(Relaxed);
    if clips != CLIPPED.load(Relaxed) && let Some(p) = host.players().server_players().first().copied() {
        match p.entity().set_collision_exclusions(host, if clips { &LEVEL } else { &[] }) {
            Ok(()) => CLIPPED.store(clips, Relaxed),
            Err(e) => log::warn!("No clip: {e:?}"),
        }
    }
}
/// The server lets the player reach as far as the client does.
pub fn reaches() -> bool {
    FAR.load(Relaxed)
}

/// Up or down. With Shift held a Mac turns the wheel sideways; the game takes that for its hotbar too.
fn turned([x, y]: [i32; 2]) -> i32 {
    if y != 0 { y.signum() } else { -x.signum() }
}
// Input, before the game acts on it. Another mod's cancel stands.
pub fn scrolled(host: &mut dyn ClientHost, e: &mod_api::MouseScrollingEvent) -> Flow {
    let by = turned(e.accumulated);
    if !on() || e.cancelled || by == 0 || crate::editor::is_open() {
        return Flow::Continue;
    }
    if menu_open() {
        act(Act::Scroll(by));
        return Flow::Cancel;
    }
    if !with(|s| s.settings.tool_slot) {
        return Flow::Continue;
    }
    if slot() {
        if with(|s| s.tools.takes_scroll()) {
            act(Act::Scroll(by));
        } else {
            SLOT.store(false, Relaxed);
            let _ = host.select_hotbar_slot(if by > 0 { 8 } else { 0 });
        }
        return Flow::Cancel;
    }
    let now = host.local_player().and_then(|p| p.selected_slot(host)).unwrap_or(1);
    if now == 8 && by < 0 || now == 0 && by > 0 {
        SLOT.store(true, Relaxed);
        return Flow::Cancel;
    }
    Flow::Continue
}
/// Clicks on the open context menu; everything else goes to the game.
pub fn mouse(host: &mut dyn ClientHost, e: &mod_api::MouseButtonPreEvent) -> Flow {
    if !menu_open() || e.cancelled {
        return Flow::Continue;
    }
    let at = host.cursor();
    with(|s| s.menu.mouse(at, e.button, e.pressed));
    // A release still lets go of what the game holds.
    if e.pressed { Flow::Cancel } else { Flow::Continue }
}
/// Only two of the game's keys are kept from it: swap hands, for Ctrl+F of a builder tool in hand,
/// and nothing else.
pub fn mapping(host: &dyn ClientHost, e: &mod_api::KeyMappingPreEvent<'_>) -> Flow {
    if e.pressed && slot() && e.mapping.starts_with("key.hotbar.") {
        SLOT.store(false, Relaxed);
    }
    let m = host.modifiers();
    if slot() && e.pressed && e.mapping == "key.swapOffhand" && (m.control() || m.super_key()) { Flow::Cancel } else { Flow::Continue }
}
/// Tells; the game and other mods have had the key.
pub fn key(host: &dyn ClientHost, e: &mod_api::InputKeyEvent<'_>) {
    if !on() || e.action == mod_api::KeyAction::Release || crate::editor::is_open() || !host.playing() {
        return;
    }
    let name = e.layout_key.unwrap_or(e.key).trim_start_matches("key.keyboard.");
    let ctrl = e.modifiers & (2 | 8) != 0;
    if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() && name != "0" && !ctrl {
        SLOT.store(false, Relaxed);
    }
    let ours = ctrl && ["z", "y", "c", "r", "f"].contains(&name) || ["delete", "backspace"].contains(&name);
    // Ctrl is sprint, so while the player runs Ctrl+Z is a zoom key and no undo.
    if !slot() && e.modifiers & 8 == 0 && host.is_key_down("key.keyboard.w") {
        return;
    }
    if ours && (e.action == mod_api::KeyAction::Press || ["z", "y"].contains(&name)) {
        act(Act::Key(name.to_owned()));
    }
}
pub fn left_world() {
    CLIPPED.store(false, Relaxed);
    CLIPS.store(false, Relaxed);
    with(|s| {
        let kept = (s.settings, s.saved, s.loaded);
        *s = State::default();
        (s.settings, s.saved, s.loaded) = kept;
    });
    lock(&ORDERS).clear();
    creative::closed();
    [&ON, &SLOT, &MENU_OPEN, &DRAWING, &FAR, &ORBITS].iter().for_each(|f| f.store(false, Relaxed));
}

/// Once a frame, after the editor has heard the server's answers. The builder tools, switches and
/// the menu work only while the editor is shut.
pub fn frame(cx: &mut Cx<'_>) {
    let mut held = lock(&STATE);
    let s = held.get_or_insert_default();
    if !s.loaded {
        s.loaded = true;
        if let Ok(b) = std::fs::read(crate::editor::config::dir().join("ingame.json")) {
            match serde_json::from_slice(&b) {
                Ok(v) => s.settings = v,
                Err(e) => {
                    log::warn!("ingame.json is not readable ({e}): kept as ingame.json.bad");
                    let file = crate::editor::config::dir().join("ingame.json");
                    let _ = std::fs::rename(&file, file.with_extension("json.bad"));
                }
            }
        }
        s.saved = s.settings;
    }
    if s.saved != s.settings {
        s.saved = s.settings;
        let kept = serde_json::to_vec_pretty(&s.settings).map_err(|e| e.to_string()).and_then(|b| crate::editor::config::write(&crate::editor::config::dir().join("ingame.json"), &b));
        if let Err(e) = kept {
            log::warn!("ingame.json was not written: {e}");
        }
    }
    // Both sides move the player, so both must let it through.
    let clips = crate::editor::passes() || !crate::editor::is_open() && on() && s.settings.no_clip && cx.game.host().local_is_flying();
    if clips != CLIPS.load(Relaxed) {
        match cx.game.host().set_collision_exclusions(if clips { &LEVEL } else { &[] }) {
            Ok(()) => CLIPS.store(clips, Relaxed),
            Err(e) => log::warn!("No clip: {e:?}"),
        }
    }
    FAR.store(on() && s.settings.infinite_reach, Relaxed);
    AIMS[0].store(s.settings.show_light, Relaxed);
    AIMS[1].store(s.settings.expand_hitboxes, Relaxed);
    creative::set_states(cx.states);
    if let (Some(g), made @ None) = &mut s.ghosted {
        let new = becomes(cx.states, g.old, g.state, &g.exact, g.replaces, s.settings.type_replace);
        // Nothing would change there.
        *made = Some((new != g.old).then(|| {
            let second = g.second.filter(|_| g.exact.is_empty());
            let min: P = second.map_or(g.at, |b| std::array::from_fn(|i| g.at[i].min(b.0[i])));
            let mut b = Builder::default();
            let mut size = [1; 3];
            for (p, state) in std::iter::once((g.at, new)).chain(second) {
                let p: P = std::array::from_fn(|i| p[i] - min[i]);
                size = std::array::from_fn(|i| size[i].max(p[i] + 1));
                b.set(p, state);
            }
            Arc::new(Clip { edit: b.finish(""), size, ..Default::default() })
        }));
    }
    let host = cx.game.host();
    // Taken back only if it was ours, so another mod's wish stays.
    let fluids = on() && s.settings.solid_fluids && !crate::editor::is_open();
    if fluids != FLUIDS.load(Relaxed) || fluids && !host.targeting().pick_liquids {
        let mut t = host.targeting();
        t.pick_liquids = fluids;
        if host.set_targeting(t) {
            FLUIDS.store(fluids, Relaxed);
        }
    }
    ORBITS.store(host.is_down(ID, ORBIT) && host.playing() && !crate::editor::is_open(), Relaxed);
    // Clicks are taken in any case, so none waits for later.
    let mut clicked = |id: &str| std::iter::from_fn(|| host.consume_click(ID, id).then_some(())).count() > 0;
    let switches: Vec<usize> = (0..SWITCHES.len()).filter(|&i| clicked(SWITCH_KEYS[i])).collect();
    let (tool, jump, invisible, nudge) = (clicked(TOOL), clicked(JUMP), clicked(INVISIBLE), NUDGE.map(&mut clicked));
    let views = VIEW_KEYS.map(|(id, _)| clicked(id));
    let menu_key = clicked(MENU);
    let free = on() && !crate::editor::is_open();
    if !free {
        SLOT.store(false, Relaxed);
        s.acts.clear();
        if menu_open() {
            menu::close(s, cx);
        } else if menu_key && !crate::editor::is_open() && s.settings.auto_creative && server::here() && cx.game.host().playing() {
            order(|h| {
                if let Some(p) = h.players().server_players().first().copied().filter(|p| p.permission_level(h).is_some_and(|l| l >= 2)) {
                    p.set_game_mode(h, mod_api::GameMode::Creative);
                }
            });
        }
        s.tools.held = None;
        write(s, cx);
        return;
    }
    let m = host.modifiers();
    let ctrl = m.control() || m.super_key();
    for i in switches.into_iter().filter(|_| !(slot() && ctrl)) {
        let v = (SWITCHES[i].1)(&mut s.settings);
        *v ^= true;
        let text = format!("{}: {}", SWITCHES[i].0, if *v { "on" } else { "off" });
        say(s, text);
    }
    if tool && s.settings.tool_slot {
        if SLOT.swap(true, Relaxed) {
            s.tools.choose(s.tools.tool as i32 + 1);
        }
    }
    // Whoever picks a slot of the hotbar, by key, wheel or another mod, leaves the tools.
    let selected = host.local_selected_slot();
    if !s.settings.tool_slot || slot() && s.selected.is_some() && s.selected != Some(selected) {
        SLOT.store(false, Relaxed);
    }
    s.selected = slot().then_some(selected);
    if invisible {
        let v = &mut s.settings;
        let on = !v.shows();
        (v.show_collision, v.show_light, v.show_voids, v.show_moving) = (on, on, on, on);
        say(s, if on { "Invisible blocks: shown" } else { "Invisible blocks: hidden" });
    }
    for (i, (_, name)) in VIEW_KEYS.iter().enumerate().filter(|(i, _)| views[*i]) {
        let v = &mut s.settings;
        let turn = |on: &mut bool| {
            *on ^= true;
            *on
        };
        let on = match i {
            0 => turn(&mut v.show_collision),
            1 => turn(&mut v.show_light),
            2 => turn(&mut v.show_voids),
            _ => crate::entities::hands::with(|h| turn(if i == 3 { &mut h.options.displays } else { &mut h.options.markers })),
        };
        let mut text = format!("{name}: {}", if on { "shown" } else { "hidden" });
        text[..1].make_ascii_uppercase();
        say(s, text);
    }
    if jump {
        jump_to(cx);
    }
    menu::frame(s, cx, menu_key);
    for a in std::mem::take(&mut s.acts) {
        perform(s, cx, a);
    }
    for (i, _) in nudge.iter().enumerate().filter(|n| *n.1) {
        s.tools.nudge(cx, if i == 0 { 1 } else { -1 });
    }
    s.tools.frame(cx, s.settings, slot());
    if let Some(t) = s.tools.said.take() {
        say(s, t);
    }
    write(s, cx);
    if s.settings.shows() && s.looked.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
        s.looked = Some(Instant::now());
        s.invisible = invisible_blocks(s, cx);
    }
}
fn eye(cx: &mut Cx<'_>) -> Option<([f64; 3], [f64; 3], f32)> {
    let c = cx.game.host().camera()?;
    let (yaw, pitch) = (f64::from(c.yaw).to_radians(), f64::from(c.pitch).to_radians());
    Some((c.position, [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()], c.yaw))
}
fn jump_to(cx: &mut Cx<'_>) {
    let Some((from, dir, yaw)) = eye(cx) else { return };
    let pitch = cx.game.host().camera().map_or(0.0, |c| c.pitch);
    if let Some(h) = cx.game.ray(crate::api::Ray { from, dir }, tuning::EDITOR_REACH) {
        // Onto the block, or beside the side looked at.
        let y = if h.face[1] < 0 { h.pos[1] - 2 } else { h.pos[1] + h.face[1] };
        let at = [f64::from(h.pos[0] + h.face[0]) + 0.5, f64::from(y) + 1.62, f64::from(h.pos[2] + h.face[2]) + 0.5];
        server::ask(Ask::Goto { dimension: cx.dimension.into(), eye: at, yaw, pitch });
    }
}
/// The outlines of the block attributes round the eye.
fn invisible_blocks(s: &mut State, cx: &mut Cx<'_>) -> Vec<([f64; 6], [u8; 4])> {
    let Some((at, ..)) = eye(cx) else { return Vec::new() };
    let r = tuning::ingame::INVISIBLE_REACH;
    let at = at.map(|v| v.floor() as i32);
    let kinds: [(&str, bool, f64, [u8; 4]); 3] = [("light", s.settings.show_light, 0.25, [255, 220, 60, 220]), ("structure_void", s.settings.show_voids, 0.3125, [90, 200, 255, 220]), ("moving_piston", s.settings.show_moving, 0.02, [120, 255, 120, 220])];
    let shown: Vec<(Vec<u32>, f64, [u8; 4])> = kinds.iter().filter(|k| k.1).filter_map(|k| Some((cx.states.block(k.0)?.states.clone(), k.2, k.3))).collect();
    let mut out = Vec::new();
    for y in -r..=r {
        for z in -r..=r {
            for x in -r..=r {
                let p = [at[0] + x, at[1] + y, at[2] + z];
                let state = cx.game.state(p);
                if state == 0 || out.len() >= 4096 {
                    continue;
                }
                let from = p.map(f64::from);
                if let Some((_, gap, color)) = shown.iter().find(|k| k.0.contains(&state)) {
                    out.push((std::array::from_fn(|i| from[i % 3] + if i < 3 { *gap } else { 1.0 - gap }), *color));
                } else if s.settings.show_collision {
                    let boxes = s.odd.entry(state).or_insert_with(|| odd_boxes(cx, state));
                    out.extend(boxes.iter().map(|b| (std::array::from_fn(|i| from[i % 3] + b[i]), [255, 60, 60, 220])));
                }
            }
        }
    }
    out
}
/// The collision of a state that is not what one sees of it: barriers, and blocks whose outline is
/// another. Grass and the like, which stop nobody, are left out.
fn odd_boxes(cx: &mut Cx<'_>, state: u32) -> Vec<[f64; 6]> {
    let name = cx.states.text(state);
    let host = cx.game.host();
    let Some(key) = host.block_state_id(&name) else { return Vec::new() };
    let boxes = match host.block_states().collision(key) {
        Some(mod_api::StateCollision::Fixed(b) | mod_api::StateCollision::Contextual(b)) => b,
        _ => return Vec::new(),
    };
    let seen = host.state_outline(key).unwrap_or_default();
    let ends = |b: &[[f64; 6]]| -> [f64; 6] { std::array::from_fn(|i| b.iter().map(|b| b[i]).fold(if i < 3 { 9.0 } else { -9.0 }, if i < 3 { f64::min } else { f64::max })) };
    let same = !seen.is_empty() && ends(&boxes).iter().zip(ends(&seen)).all(|(a, b)| (a - b).abs() < 1e-4);
    if boxes.is_empty() || same && !name.starts_with("minecraft:barrier") { Vec::new() } else { boxes }
}

/// The state a placed block gets: what its item names, and in replace mode the shape of the old one.
fn becomes(states: &States, old: u32, state: u32, exact: &[(String, String)], replaces: bool, same_type: bool) -> u32 {
    let new = exact.iter().fold(state, |n, (k, v)| states.with(n, k, v).unwrap_or(n));
    if !replaces {
        return new;
    }
    same_type.then(|| blocks::same_shape(states, old, new)).flatten().unwrap_or_else(|| states.alike(old, new))
}
/// A block a click would place now.
#[derive(Clone, PartialEq, Debug)]
pub struct Ghosted {
    pub at: P,
    /// What stands there now.
    pub old: u32,
    pub state: u32,
    pub second: Option<(P, u32)>,
    pub exact: Vec<(String, String)>,
    pub replaces: bool,
}
/// Once a frame from the game's side.
pub fn ghost(shown: Option<Ghosted>) {
    with(|s| {
        if s.ghosted.0 != shown {
            s.ghosted = (shown, None);
        }
    });
}
fn perform(s: &mut State, cx: &mut Cx<'_>, a: Act) {
    let states = cx.states.clone();
    match a {
        Act::Place { at, state, second, exact, replaces } => {
            let new = becomes(&states, cx.game.state(at), state, &exact, replaces, s.settings.type_replace);
            let all = std::iter::once((at, new)).chain(second.filter(|_| exact.is_empty())).collect();
            if put(s, cx, if replaces { "Replace" } else { "Place" }, all) {
                sound(cx, at, new, true);
            }
        }
        Act::Break(at) => {
            let old = cx.game.state(at);
            if put(s, cx, "Break", vec![(at, blocks::broken(&states, old))]) {
                sound(cx, at, old, false);
            }
        }
        Act::Tinker(h) => {
            let old = cx.game.state(h.pos);
            let at = std::array::from_fn(|i| h.point[i] - f64::from(h.pos[i]));
            if let Some(new) = blocks::tinker(&states, old, h.face, at) {
                // A tinkered block stays as it was made.
                let updates = std::mem::replace(&mut s.settings.no_updates, true);
                put(s, cx, "Tinker", vec![(h.pos, new)]);
                s.settings.no_updates = updates;
            }
        }
        Act::Turn(h, id) => {
            let old = cx.game.state(h.pos);
            if let Some(b) = states.block(&id) {
                let updates = std::mem::replace(&mut s.settings.no_updates, true);
                put(s, cx, "Tinker", vec![(h.pos, states.alike(old, b.default))]);
                s.settings.no_updates = updates;
            }
        }
        Act::Data(pos, nbt) => cx.history.run(crate::world::edit::Edit { name: "Tinker".into(), tiles: vec![crate::world::edit::Tile { pos, nbt }], ..Default::default() }, cx.dimension),
        Act::Click(button, hit) => {
            let hit = hit.or_else(|| eye(cx).and_then(|(from, dir, _)| cx.game.ray(crate::api::Ray { from, dir }, tuning::EDITOR_REACH)));
            s.tools.click(cx, s.settings, button, hit);
        }
        Act::Scroll(by) if menu_open() => menu::scroll(s, by),
        Act::Scroll(by) => s.tools.scroll(cx, s.settings, by),
        Act::Key(k) => {
            if slot() && s.tools.key(cx, &k) {
                return;
            }
            match k.as_str() {
                "z" => drop(cx.history.undo(cx.dimension)),
                "y" => drop(cx.history.redo(cx.dimension)),
                "c" => copy_exact(s, cx),
                _ => {}
            }
        }
    }
}
/// The block looked at as an item that places this very state. A chest's items come with the game's
/// own Ctrl+pick.
fn copy_exact(s: &mut State, cx: &mut Cx<'_>) {
    let Some((from, dir, _)) = eye(cx) else { return };
    let Some(h) = cx.game.ray(crate::api::Ray { from, dir }, tuning::EDITOR_REACH) else { return };
    let state = cx.game.state(h.pos);
    let (Some(b), Some(st)) = (cx.states.of(state), cx.states.states.get(state as usize)) else { return };
    let id = if b.item { b.id.clone() } else { b.id.replace("_wall_", "_").replace(":wall_", ":") };
    let p: Vec<String> = st.properties.iter().map(|(k, v)| format!("{k}:\"{v}\"")).collect();
    let text = format!("{{id:\"{id}\",count:1,components:{{\"minecraft:block_state\":{{{}}}}}}}", p.join(","));
    let host = cx.game.host();
    let to = host.local_player().and_then(|p| p.selected_slot(host)).unwrap_or(0);
    match host.item_from_snbt(&text) {
        Some(stack) => {
            server::ask(Ask::Slot(to as u32, Some(stack)));
            let name = cx.states.text(state);
            say(s, format!("Copied {}", name.trim_start_matches("minecraft:")));
        }
        None => say(s, "This block has no item"),
    }
}
fn sound(cx: &mut Cx<'_>, at: P, state: u32, place: bool) {
    let name = cx.states.text(state);
    let host = cx.game.host();
    let Some(t) = host.block_state_id(&name).and_then(|b| host.block_states().sound(b)) else { return };
    let id = if place { &t.place } else { &t.break_sound };
    let mut play = mod_api::SoundPlay::at(&id.to_string(), mod_api::SoundSource::Blocks, at.map(|v| f64::from(v) + 0.5));
    play.volume = (t.volume + 1.0) / 2.0;
    play.pitch = t.pitch * 0.8;
    let _ = host.play_local_sound(&play, 0);
}
/// Changes by hand, their mirror images with them.
fn put(s: &mut State, cx: &mut Cx<'_>, name: &'static str, blocks: Vec<(P, u32)>) -> bool {
    let (node, waiting) = (s.tools.node.filter(blocks::Node::active), s.pending.len());
    s.fresh.retain(|_, f| f.1.elapsed() < Duration::from_millis(300));
    for (p, state) in blocks {
        let all = node.map_or_else(|| vec![(p, state)], |n| n.images(p, state, cx.states));
        for (p, state) in all {
            let there = s.fresh.get(&p).map_or_else(|| cx.game.state(p), |f| f.0);
            if there != state {
                s.fresh.insert(p, (state, Instant::now()));
                s.pending.push((p, state));
            }
        }
    }
    s.name = name;
    s.updates = !s.settings.no_updates;
    s.pending.len() > waiting
}
/// Everything that waits, as one step of the history.
fn write(s: &mut State, cx: &mut Cx<'_>) {
    if cx.history.busy {
        return;
    }
    if let Some(at) = s.told.take() {
        let dimension = cx.dimension.to_owned();
        order(move |h| tell_neighbours(h, &dimension, &at));
    }
    if s.pending.is_empty() {
        return;
    }
    let mut b = Builder::default();
    let all = std::mem::take(&mut s.pending);
    all.iter().for_each(|(p, state)| b.set(*p, *state));
    cx.history.run(b.finish(s.name), cx.dimension);
    s.told = s.updates.then(|| all.into_iter().map(|a| a.0).collect());
}
/// What the game does round a placed or broken block: fences join, sand falls, torches drop.
fn tell_neighbours(host: &mut dyn ServerHost, dimension: &str, at: &[P]) {
    let Some(level) = host.level(dimension) else { return };
    for &p in at {
        for (axis, by) in (0..3).flat_map(|a| [(a, 1), (a, -1)]) {
            let mut q = p;
            q[axis] += by;
            let Some(old) = level.block_state(host, q) else { continue };
            if let Some(new) = level.update_from_neighbour_shapes(host, q).filter(|n| *n != old) {
                let _ = level.set_block(host, q, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
            }
        }
        if let Some(now) = level.block_state(host, p) {
            let _ = level.update_neighbors(host, p, now, mod_api::NeighbourUpdate::Neighbours);
        }
    }
}

impl State {
    /// Round the blocks that cannot be seen.
    fn outlines(&self, out: &mut Overlay) {
        if self.settings.shows() {
            for (b, color) in &self.invisible {
                out.cuboid([b[0], b[1], b[2]], [b[3], b[4], b[5]], *color, 1.0);
            }
        }
    }
}
/// The same outlines while the editor is open.
pub fn outlines(out: &mut Overlay) {
    if on() {
        with(|s| s.outlines(out));
    }
}
/// Changes the settings, for the menus of the editor.
pub fn change<T>(f: impl FnOnce(&mut Settings) -> T) -> T {
    with(|s| f(&mut s.settings))
}
/// What is drawn in the world while the editor is shut; false: nothing.
pub fn overlay(out: &mut Overlay) -> bool {
    let any = with(|s| {
        if !on() {
            return false;
        }
        s.tools.draw(out, slot());
        if let (Some(g), Some(Some(clip))) = &s.ghosted {
            let at = g.second.map_or(g.at, |b| std::array::from_fn(|i| g.at[i].min(b.0[i])));
            out.ghosts.push(Ghost::new(clip.clone(), at));
            let b = clip.bounds(at);
            out.cuboid(b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0), [255, 255, 255, 140], 1.0);
        }
        s.outlines(out);
        !out.lines.is_empty() || !out.ghosts.is_empty() || !out.regions.is_empty()
    });
    DRAWING.store(any, Relaxed);
    any
}
/// Over the game's own interface, never while the editor is open.
pub fn draw(host: &dyn ClientHost, e: &mut mod_api::GuiRenderPostEvent<'_>) {
    if on() && !e.gui_hidden {
        with(|s| menu::draw(s, host, &mut *e.batch));
    }
}
/// For tests: `/buildedit ingame ...`.
pub fn command(words: &[&str], host: &mut dyn ClientHost) {
    match words {
        ["set", name, v] => with(|s| {
            let mut all = serde_json::to_value(s.settings).unwrap_or_default();
            all[*name] = serde_json::from_str(v).unwrap_or_default();
            match serde_json::from_value(all) {
                Ok(v) => s.settings = v,
                Err(e) => log::warn!("{e}"),
            }
        }),
        // A key for one of our mappings: the test game has no controls screen.
        ["bind", id, key] => log::info!("bound {}", host.set_keybind(ID, &format!("key.buildedit.{id}"), &format!("key.keyboard.{key}"), 0)),
        ["key", k] => act(Act::Key((*k).into())),
        ["scroll", n] => (0..n.parse::<i32>().unwrap_or(0).abs()).for_each(|_| act(Act::Scroll(if n.starts_with('-') { -1 } else { 1 }))),
        ["slot", t] => with(|s| {
            SLOT.store(true, Relaxed);
            s.tools.choose(t.parse().unwrap_or(0));
        }),
        ["mouse", x, y] => {
            let at = [x, y].map(|v| v.parse().unwrap_or(0.0));
            with(|s| {
                s.menu.mouse(at, 0, true);
                s.menu.mouse(at, 0, false);
            });
        }
        ["state"] => with(|s| log::info!("on {} slot {} menu {} {:?} tool {:?} cursor {:?} grabbed {}", on(), slot(), menu_open(), s.settings, s.tools, host.cursor(), host.mouse_grabbed())),
        _ => log::warn!("/buildedit ingame set NAME VALUE, key K, scroll N, slot N, mouse X Y, state"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_wheel_turned_sideways_counts_as_the_game_counts_it() {
        assert_eq!([[0, 3], [0, -1], [2, 0], [-1, 0], [5, -1], [0, 0]].map(super::turned), [1, -1, -1, 1, -1, 0]);
    }
}
