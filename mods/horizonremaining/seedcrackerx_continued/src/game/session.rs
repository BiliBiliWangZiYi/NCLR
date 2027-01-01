//! The mod's side of the game: the world or server being played, what was found in it, and the little that has to happen on
//! the game's own thread. That part is timed, so it never takes more than about 2.5 ms of a tick.
use super::scx_cracker_data::Host as CrackerHost;
use super::scx_cracker_storage::DataStorage;
use super::scx_cracker_time_machine::Phase;
use super::scx_dimension::Dimension;
use super::scx_feature::Feature;
use super::scx_features::Features;
use super::scx_finder::{FinderContext, FinderControl, FinderType, SearchPositions};
use super::scx_finder_piece::Cuboid;
use super::scx_known::{Book, Verdict};
use super::scx_save as save;
use super::scx_scanner::{bit, Kinds, Message, ScannerThread, Setup, SIGNATURES};
use super::scx_snapshot::{Chunk, Section};
use super::scx_version::MCVersion;
use super::scx_wait::Progress;
use mod_api::{BlockKey, ChunkDeltaCursor, ClientHost, ConfigPath, LevelRef, Text, WorldDepth, WorldLine};
use mod_api::text::{TextClick, TextHover, TextStyle};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const ID: &str = "seedcrackerx_continued";

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The time a tick may give to testing new chunks, and to copying the ones the scanner asked for.
const TEST_TIME: Duration = Duration::from_micros(500);
const COPY_TIME: Duration = Duration::from_micros(2000);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Render {
    Off,
    On,
    Xray,
}

/// The settings, as Horizon keeps them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub active: bool,
    pub debug: bool,
    pub render: Render,
    /// How far outlines are drawn, in blocks.
    pub distance: f64,
    pub kinds: Kinds,
    /// Two threads for a search, not one.
    pub fast: bool,
}

impl Settings {
    pub fn read(host: &dyn ClientHost) -> Settings {
        let mut kinds = 0;
        for t in FinderType::ALL {
            if host.setting_bool(&t.setting()).unwrap_or(true) {
                kinds |= bit(t);
            }
        }
        Settings {
            active: host.setting_bool("active").unwrap_or(true),
            debug: host.setting_bool("debug").unwrap_or(false),
            render: match host.setting_choice("render") {
                Some(0) => Render::Off,
                Some(1) => Render::On,
                _ => Render::Xray,
            },
            distance: match host.setting_choice("distance") {
                Some(0) => 64.0,
                Some(2) => 256.0,
                Some(3) => f64::INFINITY,
                _ => 128.0,
            },
            kinds,
            fast: host.setting_choice("search") == Some(1),
        }
    }
}

enum Line {
    Say(String),
    Seed(String, i64),
}

/// What the search says, from its thread; the game's thread puts it in the chat.
#[derive(Default)]
struct Mailbox {
    lines: Mutex<Vec<Line>>,
    debug: AtomicBool,
}

impl CrackerHost for Mailbox {
    fn tell(&self, message: &str) {
        lock(&self.lines).push(Line::Say(message.to_owned()));
    }
    fn debug(&self, message: &str) {
        if self.debug.load(Ordering::Relaxed) {
            self.tell(message);
        }
    }
    fn print_seed(&self, message: &str, seed: i64) {
        lock(&self.lines).push(Line::Seed(message.to_owned(), seed));
    }
    fn version(&self) -> MCVersion {
        MCVersion::latest()
    }
    fn world_seed_found(&self, _seed: i64) {}
}

fn styled(text: &str, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    Text::literal(text).with_style(style)
}

pub fn say(host: &mut dyn ClientHost, line: Text) {
    let _ = host.chat_line(styled("[SeedCrackerX] ", "gray").append(line));
}

pub fn say_plain(host: &mut dyn ClientHost, line: &str) {
    say(host, styled(line, "white"));
}

/// A line with something to click.
fn clickable(text: &str, color: &str, click: TextClick, hint: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    style.click = Some(click);
    // Named without its brackets: Horizon's check of what a mod uses takes `TextHover::Text(..)` for the API's own `Text`.
    let tip: fn(Box<Text>) -> TextHover = TextHover::Text;
    style.hover = Some(tip(Box::new(Text::literal(hint))));
    Text::literal(text).with_style(style)
}

pub fn seed_line(template: &str, seed: i64) -> Text {
    let (before, after) = template.split_once("${SEED}").unwrap_or((template, ""));
    let number = seed.to_string();
    let link = clickable(&format!("[{number}]"), "green", TextClick::CopyToClipboard(number.clone()), "Click to copy");
    styled(before, "white").append(link).append(styled(after, "white"))
}

/// The part of a level that is being read.
struct Reading {
    level: LevelRef,
    /// The player's chunk, as last told to the scanner.
    at: Option<(i32, i32)>,
    cursor: Option<ChunkDeltaCursor>,
    /// The chunks the client holds, and the ones among them not tested yet.
    held: HashSet<(i32, i32)>,
    new: VecDeque<(i32, i32)>,
    queued: HashSet<(i32, i32)>,
    /// `None` in a dimension with nothing to find.
    scanner: Option<ScannerThread>,
}

pub struct Session {
    /// The world's folder or the server's address.
    key: String,
    file: Option<ConfigPath>,
    mailbox: Arc<Mailbox>,
    storage: Arc<DataStorage>,
    features: Arc<Features>,
    control: Arc<FinderControl>,
    enabled: Arc<AtomicUsize>,
    settings: Settings,
    signatures: Vec<(Kinds, BlockKey)>,
    reading: Option<Reading>,
    /// What is remembered of this world.
    book: Book,
    last_save: Instant,
    last_hint: String,
    ticks: u64,
}

/// The lines of the frame, worked out now and then on a tick.
static OUTLINES: Mutex<Vec<WorldLine>> = Mutex::new(Vec::new());

pub fn outlines() -> MutexGuard<'static, Vec<WorldLine>> {
    lock(&OUTLINES)
}

/// How many boxes are outlined at most, the nearest ones: 12 lines each, of the 4096 a view has for all mods.
const MOST_BOXES: usize = 100;
pub const LINES_OF_A_BOX: usize = 12;

/// How many of our lines may go into a view: at most half of what is free, so the mods asked after this one have room too.
pub fn share(ours: usize, used: u32, capacity: u32) -> usize {
    let free = capacity.saturating_sub(used) as usize;
    ours.min(free / 2) / LINES_OF_A_BOX * LINES_OF_A_BOX
}

/// How solid a box is drawn at a distance: fully up to half of the setting, then fading; `None` past it.
pub fn alpha(away: f64, distance: f64) -> Option<u32> {
    if away > distance {
        return None;
    }
    let part = if distance.is_finite() { ((distance - away) / (distance * 0.5)).min(1.0) } else { 1.0 };
    Some((part * 255.0) as u32).filter(|a| *a > 8)
}

/// How the boxes are drawn. Through walls only in a world this game hosts: on a server they are hidden behind blocks, whatever the
/// setting says.
pub fn depth(render: Render, own_world: bool) -> Option<WorldDepth> {
    match render {
        Render::Off => None,
        Render::Xray if own_world => Some(WorldDepth::ThroughWalls),
        Render::On | Render::Xray => Some(WorldDepth::Tested),
    }
}

/// How far a point is from a box, whose own size can be large.
pub fn away(at: [f64; 3], min: [f64; 3], max: [f64; 3]) -> f64 {
    (0..3).map(|i| (min[i] - at[i]).max(at[i] - max[i]).max(0.0).powi(2)).sum::<f64>().sqrt()
}

fn box_lines(c: &Cuboid, alpha: u32, depth: WorldDepth, out: &mut Vec<WorldLine>) {
    let corner = |i: usize| [if i & 1 == 0 { c.min[0] } else { c.max[0] }, if i & 2 == 0 { c.min[1] } else { c.max[1] }, if i & 4 == 0 { c.min[2] } else { c.max[2] }];
    for a in 0..8usize {
        for side in [1usize, 2, 4] {
            if a & side == 0 {
                out.push(WorldLine::new(corner(a), corner(a | side), c.argb & 0xFF_FFFF | alpha << 24, 2.0, depth));
            }
        }
    }
}

fn dimension_of(name: &str) -> Dimension {
    match name {
        "minecraft:the_nether" => Dimension::Nether,
        "minecraft:the_end" => Dimension::End,
        _ => Dimension::Overworld,
    }
}

impl Session {
    /// The session of the world being played; `None` outside one.
    fn key(host: &dyn ClientHost) -> Option<String> {
        let server = host.client_session().client_server()?;
        Some(match (server.save_folder, server.address) {
            (Some(folder), _) => save::file_name("world", &folder),
            (None, Some(address)) => save::file_name("server", &address),
            (None, None) => save::file_name("server", "unknown"),
        })
    }

    fn new(host: &dyn ClientHost, key: String) -> Session {
        let mailbox = Arc::new(Mailbox::default());
        let settings = Settings::read(host);
        mailbox.debug.store(settings.debug, Ordering::Relaxed);
        let file = ConfigPath::new(&format!("found/{key}")).ok();
        let text = file.as_ref().and_then(|f| host.data_files().read(f).ok()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        let storage = DataStorage::new(mailbox.clone());
        let book = Book::open(&text, &storage);
        let signatures = SIGNATURES.iter().filter_map(|(t, block)| Some((bit(*t), host.block_key(&format!("minecraft:{block}"))?))).collect();
        Session {
            key,
            file,
            storage,
            mailbox,
            features: Arc::new(Features::new(MCVersion::latest())),
            control: Arc::default(),
            enabled: Arc::new(AtomicUsize::new(settings.kinds as usize)),
            settings,
            signatures,
            reading: None,
            book,
            last_save: Instant::now(),
            last_hint: String::new(),
            ticks: 0,
        }
    }

    pub fn progress(&self) -> Progress {
        Progress::of(&self.storage)
    }

    /// How many chunks were scanned in this dimension, and the bytes of the copies held now.
    pub fn work(&self) -> (usize, usize) {
        self.reading.as_ref().and_then(|r| r.scanner.as_ref()).map_or((0, 0), |s| (s.scans.load(Ordering::Relaxed), s.held.load(Ordering::Relaxed)))
    }

    pub fn apply(&mut self, settings: Settings) {
        let more = settings.kinds & !self.settings.kinds != 0;
        self.mailbox.debug.store(settings.debug, Ordering::Relaxed);
        self.enabled.store(settings.kinds as usize, Ordering::Relaxed);
        self.settings = settings;
        if more {
            self.rescan();
        }
    }

    /// Reads every loaded chunk again from the start, with a new scanner.
    pub fn rescan(&mut self) {
        self.reading = None;
    }

    /// Forgets what was found, in the file too.
    pub fn clear(&mut self, host: &dyn ClientHost) {
        self.storage.clear();
        self.control.delete_finders();
        self.book.clear();
        self.last_hint.clear();
        if let Some(f) = &self.file {
            let _ = host.data_files().delete(f);
        }
        self.rescan();
    }

    /// Takes in what earlier visits found. Returns how much there was.
    pub fn restore(&mut self) -> usize {
        let mut n = 0;
        for d in self.book.finds(&self.features) {
            n += 1;
            self.storage.add_base_data(d, Arc::new(|s: &DataStorage| s.get_time_machine().poke(s, Some(Phase::Lifting))));
        }
        self.book.earlier = 0;
        n
    }

    /// Drops what earlier visits found. Returns how many finds of this visit stay.
    pub fn fresh(&mut self, host: &dyn ClientHost) -> usize {
        let n = self.book.fresh(&self.storage);
        self.control.delete_finders();
        self.last_hint.clear();
        self.save(host);
        self.rescan();
        n
    }

    fn save(&mut self, host: &dyn ClientHost) {
        if let (Some(text), Some(f)) = (self.book.save(&self.storage), &self.file) {
            let _ = host.data_files().write(f, text.as_bytes());
        }
    }

    /// Once a client tick.
    pub fn tick(slot: &mut Option<Session>, host: &mut dyn ClientHost) {
        let key = Session::key(host);
        if slot.as_ref().is_some_and(|s| Some(&s.key) != key.as_ref()) {
            Session::end(slot, host);
        }
        let Some(key) = key else { return };
        if slot.is_none() {
            let session = Session::new(host, key);
            if let Some((seed, ..)) = session.book.known() {
                say(host, seed_line("World seed, saved from an earlier visit: ${SEED}", seed));
            } else if session.book.earlier > 0 && session.settings.active {
                let link = clickable("[Use them now]", "green", TextClick::RunCommand("/seedcracker data restore".to_owned()), "/seedcracker data restore");
                say(host, styled(&format!("{} finds are saved from an earlier visit. They are used once you are near them and this is still the same world. ", session.book.earlier), "white").append(link));
            }
            *slot = Some(session);
        }
        if let Some(s) = slot {
            s.run(host);
        }
    }

    pub fn end(slot: &mut Option<Session>, host: &dyn ClientHost) {
        if let Some(mut s) = slot.take() {
            s.save(host);
            s.storage.clear();
        }
        outlines().clear();
    }

    fn run(&mut self, host: &mut dyn ClientHost) {
        self.ticks += 1;
        if self.settings.active {
            self.read_chunks(host);
        } else {
            // Switched off: the scanner's thread ends and its copies go. (It goes on once the seed is found, for the outlines.)
            self.reading = None;
        }
        self.storage.get_time_machine().set_threads(super::scx_threads::search_threads(self.settings.fast));
        self.storage.tick();
        for line in std::mem::take(&mut *lock(&self.mailbox.lines)) {
            match line {
                Line::Say(s) => say_plain(host, &s),
                Line::Seed(template, seed) => say(host, seed_line(&template, seed)),
            }
        }
        if self.ticks % 10 == 0 {
            self.outline(host);
        }
        if self.ticks % 20 == 0 {
            self.watch_seed(host);
            if self.settings.active {
                self.hint(host);
            }
        }
        if self.last_save.elapsed() > Duration::from_secs(10) {
            self.last_save = Instant::now();
            self.save(host);
        }
    }

    /// Saves the seed as soon as it is certain, and holds what is found against it.
    fn watch_seed(&mut self, host: &mut dyn ClientHost) {
        if self.book.learn(&self.storage) {
            self.save(host);
        }
        if self.book.known().is_none() {
            match self.book.visit.news(self.ticks) {
                Some(Verdict::Same) if self.book.earlier > 0 => {
                    let n = self.restore();
                    say_plain(host, &format!("Same world as on an earlier visit: using the {n} saved finds."));
                }
                Some(Verdict::Changed) => {
                    let (there, gone) = self.book.visit.count(self.ticks);
                    let link = clickable("[Start fresh]", "green", TextClick::RunCommand("/seedcracker data fresh".to_owned()), "/seedcracker data fresh");
                    let line = format!("This looks like a different world: {gone} of the {} saved dungeons near you are not here. ", there + gone);
                    say(host, styled(&line, "yellow").append(link));
                }
                _ => {}
            }
        }
        if self.book.stopped_fitting() {
            let link = clickable("[Check and change it]", "green", TextClick::RunCommand("/seedcracker seed check".to_owned()), "/seedcracker seed check");
            say(host, styled("What you find no longer fits the saved seed. The world was probably reset, or this is another one. ", "yellow").append(link));
        }
    }

    pub fn known(&self) -> Option<(i64, usize, usize)> {
        self.book.known()
    }

    pub fn check_seed(&mut self, host: &dyn ClientHost) -> Option<Verdict> {
        let verdict = self.book.check(&self.storage);
        if verdict == Some(Verdict::Changed) {
            self.last_hint.clear();
            self.save(host);
        }
        verdict
    }

    fn hint(&mut self, host: &mut dyn ClientHost) {
        let p = self.progress();
        if p.structures + p.dungeons == 0 || p.confirmed.is_some() || self.storage.get_time_machine().is_running() {
            return;
        }
        let next = p.next();
        if next != self.last_hint {
            say(host, styled(&format!("Found {} structure{} and {} dungeon{}. ", p.structures, if p.structures == 1 { "" } else { "s" }, p.dungeons, if p.dungeons == 1 { "" } else { "s" }), "gray").append(styled(&next, "yellow")));
            self.last_hint = next;
        }
    }

    fn read_chunks(&mut self, host: &dyn ClientHost) {
        let Some(level) = host.client_session().client_level() else {
            self.reading = None;
            return;
        };
        if self.reading.as_ref().is_none_or(|r| r.level != level) {
            self.reading = Some(self.start(level));
        }
        let Some(r) = &mut self.reading else { return };
        let Some(scanner) = &r.scanner else { return };
        if let Some(p) = host.local_player().and_then(|p| p.entity().position(host)) {
            let at = ((p[0].floor() as i32) >> 4, (p[2].floor() as i32) >> 4);
            if r.at != Some(at) {
                r.at = Some(at);
                scanner.send(Message::At(at));
            }
        }
        if let Some(deltas) = host.level_chunk_deltas(level, r.cursor) {
            r.cursor = Some(deltas.cursor);
            if deltas.full {
                let now: HashSet<(i32, i32)> = deltas.changes.iter().map(|c| (c.pos[0], c.pos[1])).collect();
                for gone in r.held.difference(&now) {
                    scanner.send(Message::Gone(*gone));
                }
                r.held.retain(|p| now.contains(p));
            }
            for c in &deltas.changes {
                let pos = (c.pos[0], c.pos[1]);
                if c.loaded {
                    r.held.insert(pos);
                    if r.queued.insert(pos) {
                        r.new.push_back(pos);
                    }
                } else if r.held.remove(&pos) {
                    scanner.send(Message::Gone(pos));
                }
            }
        }
        // A cheap look at the palettes of what came.
        let overworld = dimension_of(level.dimension_id()) == Dimension::Overworld;
        let start = Instant::now();
        while let Some(pos) = r.new.pop_front() {
            r.queued.remove(&pos);
            if let (true, Some(chunk)) = (r.held.contains(&pos), host.chunk(level, [pos.0, pos.1])) {
                let mut kinds = 0;
                for (bits, block) in &self.signatures {
                    if chunk.sections_with_block(host, *block).is_some_and(|s| !s.is_empty()) {
                        kinds |= bits;
                    }
                }
                if overworld {
                    self.book.visit.read(pos, kinds & bit(FinderType::Dungeon) != 0, self.ticks);
                }
                scanner.send(Message::Came(pos, kinds));
            }
            if start.elapsed() > TEST_TIME {
                break;
            }
        }
        // Copies of the few chunks the scanner wants to read.
        let start = Instant::now();
        while let Some(pos) = scanner.next_ask() {
            let copy = host.chunk(level, [pos.0, pos.1]).and_then(|c| c.sections(host)).filter(|s| !s.is_empty()).map(|sections| Chunk {
                min_section: sections[0].y,
                sections: sections.iter().map(|s| Section::new(&s.block_palette, &s.blocks, &s.biome_palette, &s.biomes)).collect(),
            });
            scanner.send(Message::Copy(pos, copy));
            if start.elapsed() > COPY_TIME {
                break;
            }
        }
    }

    fn start(&self, level: LevelRef) -> Reading {
        let dimension = dimension_of(level.dimension_id());
        let scanner = (dimension != Dimension::Nether).then(|| {
            let (min_y, max_y) = if dimension == Dimension::End { (0, 256) } else { (-64, 320) };
            ScannerThread::start(Setup {
                dimension,
                context: Arc::new(FinderContext { features: self.features.clone(), search: Arc::new(SearchPositions::reload_height(min_y, max_y)), storage: self.storage.clone() }),
                control: self.control.clone(),
                enabled: self.enabled.clone(),
            })
        });
        Reading { level, at: None, cursor: None, held: HashSet::new(), new: VecDeque::new(), queued: HashSet::new(), scanner }
    }

    fn outline(&self, host: &dyn ClientHost) {
        let own = host.client_session().client_server().is_some_and(|s| s.save_folder.is_some());
        let depth = depth(self.settings.render, own);
        let place = host.client_session().client_level().map(|l| dimension_of(l.dimension_id())).zip(host.local_player().and_then(|p| p.entity().position(host)));
        let mut lines = Vec::new();
        if let (Some(depth), Some((dimension, at)), true) = (depth, place, self.settings.active) {
            let mut boxes: Vec<(f64, Cuboid)> = Vec::new();
            self.control.with_active_finders(|finders| {
                for f in finders.filter(|f| f.base().dimension == dimension) {
                    for c in f.cuboids() {
                        boxes.push((away(at, c.min, c.max), *c));
                    }
                }
            });
            boxes.retain(|(d, _)| alpha(*d, self.settings.distance).is_some());
            boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (d, c) in boxes.iter().take(MOST_BOXES) {
                box_lines(c, alpha(*d, self.settings.distance).unwrap_or(0), depth, &mut lines);
            }
        }
        *outlines() = lines;
    }

    /// `data bits`: what was found, by name.
    pub fn found(&self) -> Vec<(String, usize)> {
        let mut counts = std::collections::BTreeMap::new();
        for d in self.storage.base_data() {
            let name = match &*d.feature {
                Feature::Structure(s) => s.name().replace('_', " "),
                Feature::Decorator(_) => "dungeon".to_owned(),
            };
            *counts.entry(name).or_insert(0) += 1;
        }
        counts.into_iter().collect()
    }
}
