// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Puts the planets in place of the game's list of worlds, and does with the game's own buttons
//! what is asked over them.
use super::{
    Game,
    fnr_dreams_camera::Pose,
    fnr_dreams_create::{self as create, Create},
    fnr_dreams_debris::Tile,
    fnr_dreams_edit::{Desk, Step},
    fnr_dreams_layout::Layout,
    fnr_dreams_orbit::{Look, Orbit, Phase, Sky},
    fnr_dreams_skins::decode,
};
use horizon_client::{
    lang,
    save::Level,
    title::{Action, Mode, Title, WorldEntry},
};
use mod_dreamsmenu::{
    lang::{game as words, tr, trf},
    worlds::{
        self, Ask, Row, Scene, World, icons,
        order::{self, Facts, Prefs},
        paging, sizes,
    },
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// How long a world may take until it starts to load.
pub const PATIENCE: f32 = 20.0;

/// Whether the title itself was the last screen that wasn't the list of worlds or servers.
pub static FROM_TITLE: AtomicBool = AtomicBool::new(true);
/// Whether the player had the list open last.
static LISTED: AtomicBool = AtomicBool::new(false);

pub struct Worlds {
    pub orbit: Orbit,
    /// The panel a new world is made in.
    create: Create,
    entries: Vec<WorldEntry>,
    /// Which of them are shown, in their order, and what the list says of each.
    order: Vec<usize>,
    rows: Arc<Vec<Row>>,
    /// What they were put in order by.
    ordered: Ordered,
    shown: Vec<World>,
    page: usize,
    /// The list is shown.
    listed: bool,
    /// The folder of the world picked in it.
    selected: Option<String>,
    /// That world opens once the camera is there.
    plays: bool,
    /// The world to open at the dive's end.
    launched: Option<String>,
    /// Each world's seed and time, and when it was saved with them.
    levels: HashMap<String, (SystemTime, i64, i64)>,
    desk: Desk,
}

#[derive(Clone, Default, PartialEq)]
struct Ordered {
    query: String,
    choices: u32,
    sizes: u32,
}

impl Ordered {
    fn now() -> Self {
        let sizes = if order::prefs().sort == order::SIZE { sizes::revision() } else { 0 };
        Self { query: worlds::query(), choices: order::revision(), sizes }
    }
}

/// The worlds the game lists now, if the planets take the place of that.
fn listed(title: Option<&Title>) -> Option<&Vec<WorldEntry>> {
    match &title.filter(|_| worlds::wanted())?.mode {
        Mode::Select { worlds, .. } => Some(worlds),
        _ => None,
    }
}

/// Begins the scene if the list of worlds was opened.
pub fn begin(title: Option<&Title>, room: &Layout, pose: Pose, tiles: &[Tile]) -> Option<Worlds> {
    let Some(entries) = listed(title) else {
        // The warning is on the way from the title to the servers.
        if let Some(title) = title.filter(|t| !matches!(t.mode, Mode::MultiplayerWarning { .. })) {
            FROM_TITLE.store(matches!(title.mode, Mode::Main), Ordering::Relaxed);
        }
        return None;
    };
    let saves = &title?.saves;
    let mut levels = HashMap::new();
    let ordered = Ordered::now();
    let (order, rows) = arrange(entries, &ordered.query, saves);
    let shown = page(entries, &order, 0, saves, &mut levels);
    // They may have other pictures since they were last played.
    icons::forget();
    let falls = FROM_TITLE.load(Ordering::Relaxed);
    let orbit = Orbit::new(room, pose, Sky::Worlds(&looks(&shown)), tiles.to_vec(), falls);
    Some(Worlds {
        orbit,
        create: Create::default(),
        entries: entries.clone(),
        order,
        rows,
        ordered,
        shown,
        page: 0,
        listed: LISTED.load(Ordering::Relaxed),
        selected: None,
        plays: false,
        launched: None,
        levels,
        desk: Desk::default(),
    })
}

/// Follows the game's screen and does what was asked. False once the scene is over.
pub fn serve(game: &mut Game<'_>, scene: &mut Worlds, loads: bool) -> bool {
    let asks = worlds::take_asks();
    game.settle_title_mode();
    let Some(saves) = game.title.as_ref().filter(|_| !loads).map(|title| title.saves.clone()) else {
        // Only a world that has a planet is loaded in it.
        scene.orbit.load();
        return loads && scene.orbit.focused.is_some_and(|i| i < scene.shown.len());
    };
    if !worlds::wanted() {
        scene.desk.free_buttons(game);
        return false;
    }
    match scene.desk.serve(game, &asks) {
        Step::Other => {}
        Step::Stays => {
            scene.plays = false;
            return true;
        }
        Step::Gone(folder) => {
            // The game may go on to its screen for a new world, with no list to follow.
            scene.entries.retain(|entry| entry.folder != folder);
            scene.refresh(&saves);
            return true;
        }
    }
    let Some(title) = game.title.as_mut() else { return false };
    if create::is_open(title) {
        scene.make(game);
        return true;
    }
    scene.create.leave();
    match &title.mode {
        Mode::Main => {
            FROM_TITLE.store(true, Ordering::Relaxed);
            scene.orbit.rise();
            return scene.orbit.phase() != Phase::Done;
        }
        Mode::Select { worlds, .. } => {
            if *worlds != scene.entries {
                scene.entries.clone_from(worlds);
                scene.refresh(&saves);
            }
        }
        Mode::Multiplayer(_) | Mode::Realms(_) => return false,
        _ => {
            scene.launched = None;
            scene.orbit.see_all();
            return !matches!(scene.orbit.phase(), Phase::Rising | Phase::Done);
        }
    }
    if scene.orbit.phase() == Phase::Done {
        title.set_mode(Mode::Main);
        return true;
    }
    if scene.makes() {
        scene.orbit.see_all();
    }
    for ask in asks {
        scene.answer(game, ask, &saves);
    }
    // The panel comes up in the same frame as the game's screen under it.
    game.settle_title_mode();
    if game.title.as_ref().is_some_and(create::is_open) {
        scene.make(game);
        return true;
    }
    scene.follow_choices(&saves);
    scene.go_to_selected(game, &saves);
    read_icons(&saves, &scene.create);
    if scene.orbit.phase() == Phase::Loading && scene.orbit.phase_time() > PATIENCE {
        worlds::say(tr("space.load_failed.timeout"));
        scene.orbit.see_all();
    }
    if scene.orbit.is_launched() && let Some(folder) = scene.launched.take() {
        scene.orbit.load();
        if let Err(e) = game.open_existing_world(&folder) {
            eprintln!("dreamsmenu: the world {folder} can't be opened: {e:#}");
            worlds::say(tr("space.load_failed.title"));
            scene.orbit.see_all();
        }
    }
    true
}

impl Worlds {
    fn answer(&mut self, game: &mut Game<'_>, ask: Ask, saves: &Path) {
        let phase = self.orbit.phase();
        let focused = self.orbit.focused.and_then(|i| self.shown.get(i)).map(|w| w.folder.clone());
        let picked = if self.listed { self.selected.clone() } else { focused.clone() };
        let picks = phase == Phase::Focus || self.listed && phase == Phase::Overview;
        match (ask, phase) {
            (Ask::Back, Phase::Focus | Phase::Launch) => {
                self.launched = None;
                self.orbit.see_all();
            }
            (Ask::Back, Phase::Overview | Phase::Falling) => self.orbit.rise(),
            (Ask::List, Phase::Overview | Phase::Focus) => {
                self.listed = !self.listed;
                (self.selected, self.plays) = (None, false);
                LISTED.store(self.listed, Ordering::Relaxed);
                self.orbit.see_all();
            }
            (Ask::Select(folder), Phase::Overview | Phase::Focus) if self.listed => self.select(folder, saves),
            (Ask::Folder, _) => {
                if let Err(e) = horizon_client::desktop::open_path(saves) {
                    eprintln!("dreamsmenu: the saves folder can't be opened: {e}");
                    worlds::say(tr("space.saves_folder_failed"));
                }
            }
            (Ask::Page(by), Phase::Overview) => {
                let to = paging::further(self.page, by, self.order.len());
                if to != self.page {
                    let side = if to > self.page { 1.0 } else { -1.0 };
                    self.turn_to(to, Some(side), saves);
                }
            }
            (Ask::Focus(i), Phase::Overview) if i < self.shown.len() => self.orbit.focus(i),
            (Ask::New, Phase::Overview) => {
                self.create.recreates = false;
                press(game, None, &["create-new-world"]);
            }
            (Ask::Play, Phase::Focus) => {
                let pressed = press(game, focused.as_deref(), &["play-selected-world", "upgrade-and-play", "attempt-to-recover"]);
                if let Some(Action::Play { folder }) = pressed {
                    self.launched = Some(folder);
                    self.orbit.launch();
                }
            }
            (Ask::Play, Phase::Overview) if self.listed && self.selected.is_some() => self.plays = true,
            (Ask::Edit, _) if picks => {
                press(game, picked.as_deref(), &["edit"]);
            }
            (Ask::Recreate, _) if picks => {
                self.create.recreates = true;
                press(game, picked.as_deref(), &["re-create"]);
            }
            (Ask::Delete, _) if picks => {
                press(game, picked.as_deref(), &["delete"]);
            }
            _ => {}
        }
    }

    /// Whether the camera is at the planet for a new world.
    fn makes(&self) -> bool {
        self.orbit.focused == Some(self.shown.len())
    }

    /// Goes on with a new world, at its planet.
    fn make(&mut self, game: &mut Game<'_>) {
        self.launched = None;
        if !self.makes() {
            self.orbit.focus(self.shown.len());
        }
        self.create.serve(game);
        if let Some(title) = &game.title {
            read_icons(&title.saves, &self.create);
        }
    }

    /// Picks a world in the list; its planet may be on another page.
    fn select(&mut self, folder: String, saves: &Path) {
        let Some(page) = self.page_of(&folder) else { return };
        self.plays = false;
        self.selected = Some(folder);
        if page != self.page {
            self.turn_to(page, Some(if page > self.page { 1.0 } else { -1.0 }), saves);
        } else if self.orbit.phase() == Phase::Focus {
            self.focus_selected();
        }
    }

    fn page_of(&self, folder: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.folder == folder).map(|i| i / paging::PER_PAGE)
    }

    fn focus_selected(&mut self) {
        let index = self.shown.iter().position(|w| Some(&w.folder) == self.selected.as_ref());
        if let Some(i) = index.filter(|i| self.orbit.focused != Some(*i)) {
            self.orbit.focus(i);
        }
    }

    /// Brings the camera to the world picked in the list, once the planets are in their places.
    fn go_to_selected(&mut self, game: &mut Game<'_>, saves: &Path) {
        if !self.listed || self.orbit.is_flying() {
            return;
        }
        if self.orbit.phase() == Phase::Overview {
            self.focus_selected();
        }
        if self.orbit.phase() == Phase::Focus && std::mem::take(&mut self.plays) {
            self.answer(game, Ask::Play, saves);
        }
    }

    /// Puts the worlds in the order and behind the filters that are wanted now.
    fn follow_choices(&mut self, saves: &Path) {
        let wanted = Ordered::now();
        let settled = match self.orbit.phase() {
            Phase::Overview => !self.orbit.is_flying(),
            Phase::Focus => self.listed,
            _ => false,
        };
        // Each size that comes to be known moves the planets, so these wait for each other.
        let only_sizes = wanted.query == self.ordered.query && wanted.choices == self.ordered.choices;
        if wanted == self.ordered || only_sizes && !settled || !matches!(self.orbit.phase(), Phase::Overview | Phase::Focus) {
            return;
        }
        let searched = wanted.query != self.ordered.query;
        self.rearrange(saves);
        if self.listed && searched && self.selected.is_none() && !self.ordered.query.is_empty() {
            self.selected = self.rows.first().map(|row| row.folder.clone());
        }
        let picked = self.selected.as_ref().and_then(|folder| self.page_of(folder));
        let to = picked.unwrap_or(if only_sizes { self.page } else { 0 });
        let to = paging::further(to, 0, self.order.len());
        let there = paging::page(&self.order, to).iter().map(|&i| &self.entries[i].folder);
        if there.eq(self.shown.iter().map(|w| &w.folder)) {
            self.page = to;
        } else {
            self.turn_to(to, Some((to as f32 - self.page as f32).clamp(-1.0, 1.0)), saves);
        }
        if self.selected.is_none() && self.listed {
            self.orbit.see_all();
        }
    }

    fn rearrange(&mut self, saves: &Path) {
        self.ordered = Ordered::now();
        (self.order, self.rows) = arrange(&self.entries, &self.ordered.query, saves);
        let is_shown = |folder: &String| self.rows.iter().any(|row| row.folder == *folder);
        self.selected = self.selected.take().filter(is_shown);
    }

    /// Takes the worlds as they are now, and stays at the one the camera is at.
    fn refresh(&mut self, saves: &Path) {
        let focused = self.orbit.focused.and_then(|i| self.shown.get(i)).map(|w| w.folder.clone()).or_else(|| self.selected.clone());
        self.rearrange(saves);
        let page = focused.as_ref().and_then(|folder| self.page_of(folder)).unwrap_or(self.page);
        let before = std::mem::take(&mut self.shown);
        self.page = paging::further(page, 0, self.order.len());
        self.shown = self::page(&self.entries, &self.order, self.page, saves, &mut self.levels);
        let planet = |w: &World| (w.folder.clone(), w.seed, w.days, w.hardcore);
        // The planets would start from their first places again.
        if before.iter().map(planet).eq(self.shown.iter().map(planet)) {
            return;
        }
        self.launched = None;
        self.orbit.set(Sky::Worlds(&looks(&self.shown)), None);
        if let Some(i) = self.shown.iter().position(|w| Some(&w.folder) == focused.as_ref()) {
            self.orbit.focus(i);
        }
    }

    fn turn_to(&mut self, to: usize, side: Option<f32>, saves: &Path) {
        self.page = paging::further(to, 0, self.order.len());
        self.launched = None;
        self.shown = page(&self.entries, &self.order, self.page, saves, &mut self.levels);
        self.orbit.set(Sky::Worlds(&looks(&self.shown)), side);
    }

    /// Tells the mod what is to be written over the planets.
    pub fn tell(&mut self, aspect: f32, gui: [f32; 2]) {
        self.orbit.aside = match () {
            () if !self.listed || self.makes() => 1.1,
            () if worlds::is_narrow(gui[0]) => 0.7,
            () => 0.0,
        };
        let hovered = self.orbit.hovered.and_then(|i| Some((i, self.orbit.label(i, aspect, gui)?)));
        worlds::show(Some(Scene {
            phase: match self.orbit.phase() {
                Phase::Overview => worlds::Phase::Overview,
                Phase::Focus => worlds::Phase::Focus,
                Phase::Launch | Phase::Loading => worlds::Phase::Launch,
                _ => worlds::Phase::Flying,
            },
            worlds: self.shown.clone(),
            hovered,
            focused: self.orbit.focused,
            over_focused: self.orbit.over_focused,
            launch: self.orbit.dive(),
            page: self.page,
            pages: paging::count(self.order.len()),
            listed: self.listed,
            rows: self.rows.clone(),
            total: self.entries.len(),
            selected: self.selected.clone(),
            panel: self.desk.panel.clone(),
        }));
    }
}

/// Presses one of the game's own buttons under its list, with this world chosen in it.
pub fn press(game: &mut Game<'_>, folder: Option<&str>, ids: &[&str]) -> Option<Action> {
    if let Some(folder) = folder
        && let Mode::Select { worlds, selected } = &mut game.title.as_mut()?.mode
    {
        *selected = Some(worlds.iter().position(|w| w.folder == folder)?);
    }
    create::press(game, ids, None)
}

fn looks(worlds: &[World]) -> Vec<Look> {
    worlds.iter().map(|w| Look { seed: w.seed, days: w.days, hardcore: w.hardcore }).collect()
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as i64)
}

/// The worlds to show in their order, and their rows in the list.
fn arrange(entries: &[WorldEntry], query: &str, saves: &Path) -> (Vec<usize>, Arc<Vec<Row>>) {
    let prefs = order::prefs();
    let facts: Vec<_> = entries.iter().map(|entry| facts(entry, &prefs, saves)).collect();
    let order = order::shown(&facts, query, &prefs, millis(SystemTime::now()));
    let rows = order.iter().map(|&i| row(&entries[i], &facts[i], &prefs)).collect();
    (order, Arc::new(rows))
}

fn facts(entry: &WorldEntry, prefs: &Prefs, saves: &Path) -> Facts {
    let folder = saves.join(&entry.folder);
    let played = millis(entry.modified);
    let created = || std::fs::symlink_metadata(&folder).and_then(|m| m.created()).ok().map(millis);
    Facts {
        folder: entry.folder.clone(),
        name: name(entry),
        played,
        mode: (!entry.corrupted).then(|| if entry.hardcore { 4 } else { entry.game_mode.clamp(0, 3) as usize }),
        cheats: entry.commands,
        other_version: entry.file_fixing || entry.downgrade || entry.incompatible.is_some(),
        warnings: entry.downgrade || entry.corrupted || reason(entry).is_some(),
        created: if prefs.sort == order::CREATED { created() } else { None },
        size: if prefs.sort == order::SIZE { sizes::of(&folder, played) } else { None },
    }
}

fn row(entry: &WorldEntry, facts: &Facts, prefs: &Prefs) -> Row {
    let said = match prefs.sort {
        order::SIZE => sizes::text(facts.size),
        order::CREATED => {
            let at = facts.created.map(|at| date(UNIX_EPOCH + std::time::Duration::from_millis(at.max(0) as u64)));
            trf("space.worlds.created_on", &[&at.as_deref().unwrap_or("...")])
        }
        _ => date(entry.modified),
    };
    let third = reason(entry).unwrap_or_else(|| {
        let mode = if entry.hardcore { words("gameMode.hardcore") } else { mode(entry) };
        let cheats = entry.commands.then(|| words("selectWorld.commands"));
        let experimental = entry.experimental.then(|| words("selectWorld.experimental"));
        let version = format!("{} {}", words("selectWorld.version"), entry.version);
        [Some(mode), cheats, experimental, Some(version)].into_iter().flatten().collect::<Vec<_>>().join(", ")
    });
    let warning = match () {
        () if entry.manual_conversion => vec![words("selectWorld.conversion.tooltip")],
        () if entry.downgrade => vec![words("selectWorld.tooltip.fromNewerVersion1"), words("selectWorld.tooltip.fromNewerVersion2")],
        () => reason(entry).into_iter().collect(),
    };
    Row { folder: entry.folder.clone(), name: facts.name.clone(), second: format!("{} ({said})", entry.folder), third, warning }
}

/// Reads the pictures of worlds the list wants to show, and those of packs.
fn read_icons(saves: &Path, create: &Create) {
    for folder in icons::take_asked() {
        if let Some(rgba) = create.icon(&folder) {
            icons::bring(folder, rgba);
            continue;
        }
        let file = saves.join(&folder).join("icon.png");
        // Not one a link leads to.
        if !std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
            continue;
        }
        if let Some((_, _, rgba)) = std::fs::read(&file).ok().and_then(|bytes| decode(&bytes)) {
            icons::bring(folder, rgba);
        }
    }
}

fn name(entry: &WorldEntry) -> String {
    if entry.name.is_empty() { entry.folder.clone() } else { entry.name.clone() }
}

fn mode(entry: &WorldEntry) -> String {
    let mode = ["survival", "creative", "adventure", "spectator"].get(entry.game_mode as usize).unwrap_or(&"survival");
    words(&format!("gameMode.{mode}"))
}

fn date(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(time).format("%d/%m/%Y, %H:%M").to_string()
}

/// Why the world can't be opened.
fn reason(entry: &WorldEntry) -> Option<String> {
    match () {
        () if entry.locked => Some(words("selectWorld.locked")),
        () if entry.manual_conversion => Some(words("selectWorld.conversion")),
        () if entry.corrupted => Some(words("recover_world.warning")),
        () => entry.incompatible.as_ref().map(|version| lang::tr("selectWorld.incompatible.info", &[version])),
    }
}

fn page(entries: &[WorldEntry], order: &[usize], at: usize, saves: &Path, levels: &mut HashMap<String, (SystemTime, i64, i64)>) -> Vec<World> {
    let known = |entry: &WorldEntry| entries.iter().filter(|e| e.name == entry.name).count() > 1;
    paging::page(order, at).iter().map(|&i| &entries[i]).map(|entry| World { shares_name: known(entry), ..world(entry, saves, levels) }).collect()
}

fn world(entry: &WorldEntry, saves: &Path, levels: &mut HashMap<String, (SystemTime, i64, i64)>) -> World {
    if levels.get(&entry.folder).is_none_or(|l| l.0 != entry.modified) {
        let level = Level::read_summary(&saves.join(&entry.folder)).filter(|_| !entry.corrupted);
        let (seed, time) = level.map_or_else(|| (hash(&entry.folder), 0), |l| (l.seed, l.time));
        levels.insert(entry.folder.clone(), (entry.modified, seed, time));
    }
    let (seed, time) = levels.get(&entry.folder).map_or((0, 0), |l| (l.1, l.2));
    let disabled = entry.locked || entry.manual_conversion || entry.incompatible.is_some();
    World {
        folder: entry.folder.clone(),
        name: name(entry),
        mode: if entry.corrupted { String::new() } else { mode(entry) },
        hardcore: entry.hardcore,
        cheats: entry.commands,
        experimental: entry.experimental,
        version: entry.version.clone(),
        newer: entry.downgrade,
        last_played: date(entry.modified),
        days: time / 24_000,
        seed,
        reason: reason(entry),
        play: match () {
            () if entry.corrupted => words("recover_world.button"),
            () if entry.file_fixing => words("selectWorld.upgrade_and_play"),
            () => tr("space.play"),
        },
        playable: entry.corrupted || !disabled,
        editable: !entry.corrupted && !disabled && !entry.file_fixing,
        shares_name: false,
    }
}

/// Something of its own for a world whose seed can't be read.
fn hash(folder: &str) -> i64 {
    folder.bytes().fold(7, |h: i64, b| h.wrapping_mul(31).wrapping_add(i64::from(b)))
}
