// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What is written and pressed over the planets the player's worlds are. The planets themselves are
//! in `engine/worlds.rs`, which tells of them with `show` and does what `take_asks` says.
mod bar;
mod card;
pub mod create;
mod delete;
mod edit;
pub mod icons;
mod list;
pub mod order;
pub mod paging;
pub mod servers;
pub mod sizes;

use crate::{
    config,
    kit::Rect,
    lang::{tr, trf},
    loading,
    ui::{Button, ERROR, MUTED, Memory, Ui, WHITE, half},
};
use mod_api::{ClientHost, DrawContext};
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// Two clicks this close are a double click.
const DOUBLE: Duration = Duration::from_millis(300);
const SUBTITLE: u32 = 0xFF9A_A6BC;
/// How long the reason a world stays closed is shown.
const ERROR_SHOWN: Duration = Duration::from_secs(6);

/// One of the player's worlds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub folder: String,
    pub name: String,
    /// The game mode in the game's words.
    pub mode: String,
    pub hardcore: bool,
    pub cheats: bool,
    pub experimental: bool,
    pub version: String,
    /// The version is a newer one than the game.
    pub newer: bool,
    pub last_played: String,
    pub days: i64,
    pub seed: i64,
    /// Why it can't be opened.
    pub reason: Option<String>,
    /// What the button that opens it says.
    pub play: String,
    pub playable: bool,
    pub editable: bool,
    /// Whether another world has the same name.
    pub shares_name: bool,
}

/// A world in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub folder: String,
    pub name: String,
    /// The two lines under its name.
    pub second: String,
    pub third: String,
    /// What to know before it is opened.
    pub warning: Vec<String>,
}

/// How far the scene is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// On the way down, on the way back up, or into a world.
    #[default]
    Flying,
    Overview,
    Focus,
    Launch,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub phase: Phase,
    /// The page's worlds; the planet after the last one makes a new world.
    pub worlds: Vec<World>,
    /// The planet under the mouse and where its name goes.
    pub hovered: Option<(usize, [f32; 2])>,
    pub focused: Option<usize>,
    pub over_focused: bool,
    /// How far the flight into a world is.
    pub launch: f32,
    pub page: usize,
    pub pages: usize,
    /// The list is shown in place of the planets' buttons.
    pub listed: bool,
    /// All the worlds the search and the filters leave, and how many there are without them.
    pub rows: Arc<Vec<Row>>,
    pub total: usize,
    /// The folder of the world picked in the list.
    pub selected: Option<String>,
    /// Shown in place of the list and the card.
    pub panel: Option<Panel>,
}

/// What is asked about one world, in place of a screen of the game's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    Edit { folder: String, name: String, has_icon: bool, offers_regions: bool },
    /// `busy`: the world is being deleted.
    Delete { folder: String, name: String, busy: bool },
}

impl Panel {
    /// Which question it is, and about which world.
    fn subject(&self) -> (bool, &str) {
        match self {
            Self::Edit { folder, .. } => (false, folder),
            Self::Delete { folder, .. } => (true, folder),
        }
    }
}

/// What the panels' buttons do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Save,
    ResetIcon,
    Folder,
    Backup,
    Backups,
    Optimize,
    /// Takes the installed mods' biomes for new chunks.
    Regions,
    Cancel,
    /// Deletes the world for good.
    Erase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Back,
    /// To the list, or back from it.
    List,
    /// Picks the world in this folder in the list.
    Select(String),
    Folder,
    /// To a page so much further.
    Page(isize),
    Focus(usize),
    New,
    Play,
    Edit,
    Recreate,
    /// Asks whether to delete it.
    Delete,
    /// A button of the panel about the world in this folder.
    Press(String, Act),
}

#[derive(Default)]
struct State {
    scene: Option<Scene>,
    asks: Vec<Ask>,
    /// What the worlds are searched for.
    query: String,
    bar: bar::Bar,
    list: list::View,
    create: create::Panel,
    memory: Memory,
    clicked: Option<Instant>,
    error: Option<(String, Instant)>,
    edit: edit::View,
    servers: servers::View,
    /// Since when the panel is there.
    opened: Option<Instant>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

struct Held(MutexGuard<'static, Option<State>>);

impl Held {
    fn get(&mut self) -> &mut State {
        self.0.get_or_insert_default()
    }
}

fn state() -> Held {
    Held(STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn wanted() -> bool {
    config::read(|c| c.enabled && c.space_menus && c.monitor_screens)
}

/// Tells what the scene shows; nothing while it isn't there.
pub fn show(scene: Option<Scene>) {
    let mut held = state();
    let state = held.get();
    if scene.is_none() && state.scene.is_some() {
        *state = State { query: std::mem::take(&mut state.query), ..State::default() };
    }
    let before = state.scene.as_ref().and_then(|s| s.panel.as_ref());
    let now = scene.as_ref().and_then(|s| s.panel.as_ref());
    if before.map(Panel::subject) != now.map(Panel::subject) {
        // What was pressed so far was meant for what was there before.
        state.memory = Memory::default();
        state.bar.close();
        state.opened = Some(Instant::now());
        if let Some(Panel::Edit { name, .. }) = now {
            state.edit = edit::View::new(name.clone());
        }
    }
    state.scene = scene;
}

/// The name in the panel that edits the world in this folder, if it is there.
pub fn typed_name(folder: &str) -> Option<String> {
    let mut held = state();
    let state = held.get();
    match state.scene.as_ref()?.panel.as_ref()? {
        Panel::Edit { folder: edited, .. } if edited == folder => Some(state.edit.name.clone()),
        _ => None,
    }
}

/// Says why a world stays closed.
pub fn say(error: String) {
    state().get().error = Some((error, Instant::now()));
}

pub fn take_asks() -> Vec<Ask> {
    std::mem::take(&mut state().get().asks)
}

pub fn query() -> String {
    state().get().query.clone()
}

pub use list::is_narrow;

/// Whether the worlds or the servers are in space now.
pub fn is_up() -> bool {
    let mut held = state();
    let state = held.get();
    state.scene.is_some() || state.servers.is_up()
}

/// Whether the planets take the place of this screen of the game's.
pub fn covers(screen: &str) -> bool {
    create::covers(screen) || servers::covers(state().get(), screen) || match screen {
        "title" | "world_select" | "world_edit" | "world_delete" => state().get().scene.is_some(),
        // What went wrong is said over the panel.
        "error" => state().get().scene.as_ref().is_some_and(|s| s.panel.is_some()),
        _ => false,
    }
}

pub fn press(button: i32, at: [f32; 2]) {
    let mut held = state();
    let input = &mut held.get().memory.input;
    input.pressed.push((button, at));
    input.held |= button == 0;
}

pub fn release() {
    state().get().memory.input.held = false;
}

pub fn wheel(steps: f32) {
    state().get().memory.input.scrolled += steps;
}

/// `repeat`: it is held down.
pub fn key(name: &str, modifiers: u32, repeat: bool) {
    // One press answers one screen, not the next one as well.
    if repeat && ["enter", "keypad.enter", "space", "escape", "delete"].iter().any(|k| name.strip_prefix("key.keyboard.") == Some(k)) {
        return;
    }
    state().get().memory.input.keys.push((name.to_owned(), modifiers));
}

pub fn typed(c: char) {
    state().get().memory.input.typed.push(c);
}

pub fn draw(host: &dyn ClientHost, out: &mut dyn DrawContext, size: [f32; 2], mouse: [f32; 2], scale: f32, dt: f32) {
    let mut held = state();
    let state = held.get();
    if state.servers.is_up() {
        let mut ui = Ui::new(host, out, size, mouse, scale, dt, &mut state.memory);
        state.servers.draw(&mut ui);
        complain(&mut ui, &mut state.error);
        return ui.finish();
    }
    let Some(scene) = &state.scene else { return };
    let whole = [0.0, 0.0, size[0], size[1]];
    let mut ui = Ui::new(host, out, size, mouse, scale, dt, &mut state.memory);
    if state.create.is_up() {
        create::draw(&mut ui, &mut state.create);
        complain(&mut ui, &mut state.error);
        return ui.finish();
    }
    let prefs = order::prefs();
    let settled = matches!(scene.phase, Phase::Overview | Phase::Focus);
    if !settled {
        state.bar.close();
    }
    // What is open over the rest is reached before it.
    let under = state.bar.is_open().then(|| {
        if ui.key("escape").is_some() {
            state.bar.close();
        }
        let input = ui.input();
        input.keys.clear();
        let scrolled = std::mem::take(&mut input.scrolled);
        (std::mem::take(&mut input.pressed), scrolled, std::mem::replace(&mut ui.mouse, [-1.0e3; 2]))
    });
    let mut asks = if scene.panel.is_some() { Vec::new() } else { keys(&ui, scene) };
    match &scene.panel {
        Some(Panel::Edit { folder, has_icon, offers_regions, .. }) => {
            state.edit.draw(&mut ui, folder, [*has_icon, *offers_regions], &mut asks);
        }
        Some(Panel::Delete { folder, name, busy }) => {
            let open_for = state.opened.map_or(Duration::ZERO, |at| at.elapsed());
            delete::draw(&mut ui, folder, name, *busy, open_for, &mut asks);
        }
        None => {}
    }
    match scene.phase {
        _ if scene.panel.is_some() => {}
        // Escape works on the way as well.
        Phase::Flying => {}
        Phase::Launch => {
            let name = scene.focused.and_then(|i| scene.worlds.get(i)).map_or("", |w| w.name.as_str());
            flight(&mut ui, scene.launch, &trf("space.flying", &[&name]));
        }
        Phase::Overview | Phase::Focus if scene.listed => {
            let parts = (&mut state.list, &mut state.bar, &mut state.query, &prefs);
            list::draw(&mut ui, host, scene, parts, &mut asks);
            if let Some((i, at)) = scene.hovered.filter(|_| under.is_none() && !list::covers(size, ui.mouse)) {
                name(&mut ui, scene.worlds.get(i), at);
            }
            if let Some((i, _)) = scene.hovered.filter(|_| ui.pressed(whole, 0)) {
                asks.push(scene.worlds.get(i).map_or(Ask::New, |w| Ask::Select(w.folder.clone())));
            }
        }
        Phase::Overview => {
            overview(&mut ui, scene, &mut asks);
            search(&mut ui, host, scene, (&mut state.bar, &mut state.query, &prefs));
            if let Some((i, _)) = scene.hovered.filter(|_| ui.pressed(whole, 0)) {
                asks.push(if i < scene.worlds.len() { Ask::Focus(i) } else { Ask::New });
            }
            let turned = ui.scrolled(whole);
            if turned.abs() >= 0.5 {
                asks.push(Ask::Page(if turned < 0.0 { 1 } else { -1 }));
            }
        }
        Phase::Focus => {
            if let Some(world) = scene.focused.and_then(|i| scene.worlds.get(i)) {
                card::draw(&mut ui, world, false, &mut asks);
                if scene.over_focused && ui.pressed(whole, 0) {
                    let now = Instant::now();
                    let twice = state.clicked.is_some_and(|before| now - before < DOUBLE);
                    state.clicked = (!twice).then_some(now);
                    if twice {
                        asks.push(Ask::Play);
                    }
                }
            }
        }
    }
    complain(&mut ui, &mut state.error);
    if let Some((pressed, scrolled, mouse)) = under {
        let input = ui.input();
        (input.pressed, input.scrolled) = (pressed, scrolled);
        ui.mouse = mouse;
        if state.bar.is_open()
            && let Some(change) = state.bar.popup(&mut ui, &prefs)
        {
            order::change(host, |prefs| prefs.apply(change));
        }
    }
    ui.finish();
    state.asks.append(&mut asks);
}

fn complain(ui: &mut Ui<'_>, said: &mut Option<(String, Instant)>) {
    if said.as_ref().is_some_and(|(_, at)| at.elapsed() > ERROR_SHOWN) {
        *said = None;
    }
    if let Some((error, _)) = said {
        let wide = ui.width(error) + 12.0;
        let at = [half(ui.w - wide).max(4.0), ui.h - 58.0];
        ui.fill([at[0], at[1], wide, 14.0], 0xC020_1414);
        ui.text(error, [at[0] + 6.0, at[1] + 3.0], ERROR);
    }
}

fn keys(ui: &Ui<'_>, scene: &Scene) -> Vec<Ask> {
    let key = |names: &[&str]| names.iter().any(|name| ui.key(name).is_some());
    let mut asks = Vec::new();
    if key(&["escape"]) {
        let closes_list = scene.listed && matches!(scene.phase, Phase::Overview | Phase::Focus);
        asks.push(if closes_list { Ask::List } else { Ask::Back });
    }
    if scene.listed {
        return asks;
    }
    match scene.phase {
        Phase::Overview if key(&["page.down"]) => asks.push(Ask::Page(1)),
        Phase::Overview if key(&["page.up"]) => asks.push(Ask::Page(-1)),
        Phase::Focus if key(&["enter", "keypad.enter"]) => asks.push(Ask::Play),
        Phase::Focus if key(&["delete"]) => asks.push(Ask::Delete),
        _ => {}
    }
    asks
}

/// The buttons under the planets, and the name of the one under the mouse.
fn overview(ui: &mut Ui<'_>, scene: &Scene, asks: &mut Vec<Ask>) {
    ui.draw.text(&tr("space.worlds"), [14.0, 12.0], WHITE, true);
    let y = ui.h - 32.0;
    let mut x = 12.0;
    for (key, ask, gap) in [("back", Ask::Back, 4.0), ("list", Ask::List, 4.0), ("saves_folder", Ask::Folder, 12.0)] {
        let label = tr(&format!("space.{key}"));
        let wide = (ui.width(&label) + 16.0).max(40.0);
        if ui.button(&Button::new([x, y, wide, 20.0], label)) {
            asks.push(ask);
        }
        x += wide + gap;
    }
    if scene.pages > 1 {
        let label = trf("space.page", &[&(scene.page + 1), &scene.pages]);
        let wide = (ui.width(&label) + 10.0).max(36.0);
        let [px, py] = pager([ui.w, ui.h], x, wide + 44.0);
        if ui.button(&Button::new([px, py, 20.0, 20.0], "<").active(scene.page > 0)) {
            asks.push(Ask::Page(-1));
        }
        if ui.button(&Button::new([px + 24.0 + wide, py, 20.0, 20.0], ">").active(scene.page + 1 < scene.pages)) {
            asks.push(Ask::Page(1));
        }
        ui.centered(&label, [px + 22.0 + half(wide), py + 6.0], WHITE);
    }
    if let Some((i, at)) = scene.hovered {
        name(ui, scene.worlds.get(i), at);
    }
}

/// The search over the planets, and what to say when it leaves none of them.
fn search(ui: &mut Ui<'_>, host: &dyn ClientHost, scene: &Scene, (bar, query, prefs): (&mut bar::Bar, &mut String, &order::Prefs)) {
    let wide = (ui.w / 3.0).floor().clamp(120.0, 200.0) + 46.0;
    bar.draw(ui, [ui.w - 12.0 - wide, 10.0, wide], query, prefs);
    if !scene.rows.is_empty() || scene.total == 0 {
        return;
    }
    let said = if query.is_empty() { tr("space.worlds.none") } else { trf("space.no_match", &[&query]) };
    let said = ui.cut(&said, (ui.w - 24.0 - wide).max(40.0), "...");
    ui.draw.text(&said, [14.0, 26.0], 0xFFA8_B4CC, true);
    if prefs.filters() > 0 {
        let (x, y) = (half(ui.w), (ui.h * 0.75).floor());
        ui.centered(&tr("space.worlds.none"), [x, y - 6.0], MUTED);
        list::clear_button(ui, host, [x, y + 6.0], ui.w - 24.0);
    }
}

/// Where the buttons for the pages go, beside those that end at `left` or over them.
fn pager([w, h]: [f32; 2], left: f32, wide: f32) -> [f32; 2] {
    let x = half(w - wide).max(left);
    if x + wide > w - 12.0 { [(w - 12.0 - wide).max(12.0), h - 56.0] } else { [x, h - 32.0] }
}

/// The name over a planet; the one without a world makes a new one.
fn name(ui: &mut Ui<'_>, world: Option<&World>, at: [f32; 2]) {
    let (title, color) = match world {
        Some(world) => (world.name.clone(), if world.hardcore { 0xFFFF_5555 } else { WHITE }),
        None => (tr("space.new_world"), WHITE),
    };
    let title = ui.cut(&title, (ui.w - 20.0).min(240.0), "...");
    let under = world.map(|w| match () {
        () if w.shares_name => (w.folder.clone(), SUBTITLE),
        () if w.hardcore => (tr("space.hardcore"), 0xFFFF_5555),
        () => (w.mode.clone(), SUBTITLE),
    });
    let wide = under.iter().map(|(text, _)| ui.width(text)).fold(ui.width(&title), f32::max) + 10.0;
    let tall = if under.is_some() { 24.0 } else { 14.0 };
    let x = (at[0] - wide / 2.0).clamp(2.0, (ui.w - wide - 2.0).max(2.0)).floor();
    let y = (at[1] - tall - 4.0).clamp(2.0, ui.h - tall - 2.0).floor();
    ui.fill([x, y, wide, tall], 0xB010_1420);
    ui.centered(&title, [x + half(wide), y + 3.0], color);
    if let Some((text, color)) = under {
        ui.centered(&text, [x + half(wide), y + 13.0], color);
    }
}

fn flight(ui: &mut Ui<'_>, progress: f32, status: &str) {
    let bar = loading::bar([ui.w, ui.h], progress, status, |text| ui.width(text));
    for (rect, color) in bar.fills {
        let rect: Rect = rect;
        ui.fill(rect, color);
    }
    for (text, at) in bar.texts {
        ui.text(&text, at, loading::TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_buttons_stay_on_the_screen() {
        for w in [320.0, 427.0, 534.0, 960.0] {
            let [x, y] = pager([w, 240.0], 180.0, 90.0);
            assert!(x >= 12.0 && x + 90.0 <= w, "{w}");
            assert!(y < 208.0 || x >= 180.0, "{w}");
        }
    }

    /// One test, as they share the state.
    #[test]
    fn the_planets_cover_the_games_list() {
        assert!(!covers("world_select") && !covers("title"));
        show(Some(Scene { phase: Phase::Overview, ..Scene::default() }));
        assert!(covers("world_select") && covers("title") && !covers("world_create"));
        create::tell(Some(create::Page::Form(create::Form::default())));
        assert!(covers("world_create") && !covers("world_create_flat") && !covers("world_preset_editor"));
        create::tell(None);
        assert!(!covers("world_create"));
        state().get().asks.push(Ask::Back);
        state().get().query = "mine".into();
        assert_eq!(take_asks(), [Ask::Back]);
        assert!(take_asks().is_empty());
        a_panel_takes_nothing_from_the_screen_before();
        show(None);
        assert!(!covers("title") && query() == "mine");
        state().get().query.clear();
        servers::covers_only_its_own_screens();
    }

    fn a_panel_takes_nothing_from_the_screen_before() {
        let shows = |panel| show(Some(Scene { phase: Phase::Focus, panel, ..Scene::default() }));
        let edit = |name: &str| Some(Panel::Edit { folder: "a".into(), name: name.into(), has_icon: true, offers_regions: false });
        let delete = |busy| Some(Panel::Delete { folder: "a".into(), name: "A".into(), busy });
        let pending = || {
            let mut held = state();
            let input = &held.get().memory.input;
            (input.keys.len(), input.pressed.len())
        };
        assert!(!covers("error") && typed_name("a").is_none());

        key("key.keyboard.enter", 0, false);
        press(0, [50.0, 180.0]);
        assert_eq!(pending(), (1, 1));
        shows(delete(false));
        assert!(covers("world_delete") && covers("error"));
        assert_eq!(pending(), (0, 0));

        key("key.keyboard.enter", 0, true);
        assert_eq!(pending(), (0, 0));
        key("key.keyboard.tab", 0, false);
        shows(delete(true));
        assert_eq!(pending(), (1, 0));

        shows(edit("A"));
        assert_eq!((pending(), typed_name("a").as_deref()), ((0, 0), Some("A")));
        assert!(typed_name("b").is_none());
        state().get().edit.name.push('!');
        shows(edit("A"));
        assert_eq!(typed_name("a").as_deref(), Some("A!"));
        key("key.keyboard.enter", 0, false);
        shows(None);
        assert_eq!(pending(), (0, 0));
        assert!(typed_name("a").is_none() && !covers("error"));
    }
}
