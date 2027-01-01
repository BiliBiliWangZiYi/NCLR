//! What the zones share (the Rift, the Crimson Isle, the End, the factory, the markets): one look
//! around for all of them, the marks in the world, the blocks of text, the alerts, the counts and
//! what is kept from one time to the next.
use crate::compat::ClientCompat as _;

use crate::data::plain;
use crate::digs::{edges, held_id, tracer};
use crate::haul::{Hauls, Kind};
use crate::hollows::Fate;
use crate::ui::{Ui, World};
use crate::waters::ring;
use crate::{Game, aids, board, combat, crimson, factory, market, diana, etherwarp, hud, lockable, on, own_feet, own_place, paint, rift, souls, ui};
use mod_api::{BlockState, ClientHost, DrawContext, EntityRef, Hand, Identifier, ItemStack, SubmitCustomGeometryEvent, WorldDepth, WorldLine};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

pub type Point = [f64; 3];
pub type Block = [i32; 3];
pub type Rect = [f32; 4];

/// The blocks of text, by their place in `hud::ZONE_AT`.
pub const TEXTS: usize = 22;
pub const RIFT: usize = 0;
pub const TASK: usize = 1;
pub const VERMIN: usize = 2;
pub const QUESTS: usize = 3;
pub const BOSSES: usize = 4;
pub const DOJO: usize = 5;
pub const KUUDRA: usize = 6;
pub const DRAGON: usize = 7;
pub const EYES_AT: usize = 8;
pub const NODES: usize = 9;
pub const GHOSTS: usize = 10;
pub const DEN: usize = 11;
pub const BEASTS: usize = 12;
pub const ORBS: usize = 13;
pub const ARROWS: usize = 14;
pub const HUNTED: usize = 15;
pub const CHOCO: usize = 16;
pub const STRAYS: usize = 17;
pub const ORDERS: usize = 18;
pub const PURSE: usize = 19;
pub const LIMIT: usize = 20;
pub const RELAY: usize = 21;
/// Those that start hidden.
pub const OFF: [usize; 3] = [ARROWS, HUNTED, PURSE];
/// Whether block `n` is of use on island `area`.
pub fn belongs(n: usize, area: &str) -> bool {
    match n {
        RIFT..=VERMIN => area == rift::AREA,
        QUESTS..=DOJO => area == "Crimson Isle",
        KUUDRA => area == "Kuudra",
        DRAGON..=NODES => area == "The End",
        GHOSTS => area == "Dwarven Mines",
        DEN => area == "Spider's Den",
        RELAY => area == "Hub" || area == "The Farming Islands",
        _ => true,
    }
}

const OFTEN: u64 = 250;
/// How far one looks for those around.
const REACH: f64 = 48.0;
/// The particles that tell something.
const PUFFS: [&str; 5] = ["firework", "happy_villager", "portal", "witch", "heart"];
pub const FIREWORK: usize = 0;
pub const HAPPY: usize = 1;
pub const PORTAL: usize = 2;
pub const WITCH: usize = 3;

/// Someone around, with the name over them.
pub struct Thing {
    pub entity: EntityRef,
    /// "zombie", "armor_stand".
    pub kind: String,
    /// The name with its `§` codes, and without.
    pub tag: String,
    pub name: String,
    pub at: Point,
}
/// The skins of the heads worn, by who wears them: asked again a few times where there is none yet.
type Skins = HashMap<(u32, bool), (Option<String>, u8)>;
/// What one look around finds.
pub struct Sight<'a> {
    pub host: &'a dyn ClientHost,
    pub now: u64,
    pub unix: u64,
    pub feet: Point,
    pub eye: Point,
    pub area: String,
    /// The zone the scoreboard names.
    pub place: String,
    pub rows: Vec<String>,
    pub tab: Vec<String>,
    pub held: String,
    /// Whether a menu is open.
    pub menu: bool,
    shown: [bool; TEXTS],
    things: OnceCell<Vec<Thing>>,
    skins: &'a RefCell<Skins>,
}
impl Sight<'_> {
    pub fn on(&self, key: &str) -> bool {
        on(self.host, key)
    }
    pub fn say(&self, key: &str) -> String {
        Game(self.host).say(key)
    }
    pub fn sees(&self, at: Point) -> bool {
        crate::digs::sees(self.host, self.eye, at)
    }
    pub fn far(&self, at: Point) -> f64 {
        diana::far(self.feet, at)
    }
    /// The name of the block at `at`, without what it is like.
    pub fn block(&self, at: Block) -> Option<String> {
        let state = self.host.client_session().client_level()?.block_state(self.host, at)?;
        Some(crate::trees::block(&self.host.block_state_string(state)?).to_owned())
    }
    pub fn things(&self) -> &[Thing] {
        self.things.get_or_init(|| {
            let host = self.host;
            let Some(level) = host.client_session().client_level() else { return Vec::new() };
            let all = level.entities_in(host, self.feet.map(|n| n - REACH), self.feet.map(|n| n + REACH)).unwrap_or_default();
            all.into_iter().filter_map(|entity| {
                let kind = entity.kind(host)?.id(host).to_string();
                let tag = entity.custom_name(host).ok().flatten().map(|n| board::flat(&n)).unwrap_or_default();
                Some(Thing { entity, kind: kind.rsplit(':').next().unwrap_or("").to_owned(), name: plain(&tag).trim().to_owned(), tag, at: entity.position(host)? })
            }).collect()
        })
    }
    /// The armour stands without a name within `reach`, farther than `things` looks.
    pub fn stands(&self, reach: f64) -> Vec<Thing> {
        let host = self.host;
        let Some(level) = host.client_session().client_level() else { return Vec::new() };
        let all = level.entities_in(host, self.feet.map(|n| n - reach), self.feet.map(|n| n + reach)).unwrap_or_default();
        all.into_iter().filter_map(|entity| {
            let stands = entity.kind(host)?.id(host).to_string().ends_with("armor_stand") && entity.custom_name(host).ok().flatten().is_none();
            let at = entity.position(host).filter(|_| stands)?;
            Some(Thing { entity, kind: "armor_stand".into(), tag: String::new(), name: String::new(), at })
        }).collect()
    }
    /// The skin on the head of an armour stand, or of what it holds.
    pub fn skin(&self, thing: &Thing, hand: bool) -> Option<String> {
        let mut skins = self.skins.borrow_mut();
        let (skin, tries) = skins.entry((thing.entity.id(), hand)).or_default();
        if skin.is_none() && *tries < 12 {
            *tries += 1;
            *skin = if hand {
                crate::carnival::worn(self.host, thing.entity, mod_api::EquipmentSlot::MainHand)
                    .and_then(|s| self.host.item_to_snbt(&s))
                    .and_then(|s| crate::carnival::skin(s.as_bytes()))
            } else {
                crate::carnival::head(self.host, thing.entity)
            };
        }
        skin.clone()
    }
    /// The rest of the first line of the player list that starts so.
    pub fn listed(&self, start: &str) -> Option<String> {
        self.tab.iter().find_map(|l| Some(plain(l).trim().strip_prefix(start)?.trim().to_owned()))
    }
    /// How much health the player has left, of 1.
    pub fn life(&self) -> Option<f32> {
        let own = self.host.client_living_snapshot(self.host.local_player()?.entity())?;
        Some(own.health? / own.max_health.filter(|m| *m > 0.0)?)
    }
    /// Whether the player wears it on their head.
    pub fn wears(&self, id: &str) -> bool {
        let head = || mod_api::LivingRef::new(self.host.local_player()?.entity()).equipment(self.host, mod_api::EquipmentSlot::Head);
        held_id(head().as_ref()) == id
    }
    /// The kind of what is in the main hand: "minecraft:bow".
    pub fn kind(&self) -> String {
        self.host.local_held_stack(Hand::Main).map(|s| s.item().id(self.host).to_string()).unwrap_or_default()
    }
    /// How many of what is named `name` the player has on them.
    pub fn count(&self, name: &str) -> u32 {
        let game = Game(self.host);
        let named = |s: &&ItemStack| crate::ui::World::lines(&game, s).first().is_some_and(|l| plain(l).trim() == name);
        self.host.local_inventory().unwrap_or_default().iter().flatten().filter(named).map(|s| s.count() as u32).sum()
    }
    /// Whether block of text `n` is not hidden.
    pub fn shows(&self, n: usize) -> bool {
        self.shown[n]
    }
    /// Whether one of these items is among those the player has on them.
    pub fn carries(&self, wanted: &dyn Fn(&str) -> bool) -> bool {
        self.host.local_inventory().unwrap_or_default().iter().flatten().any(|s| wanted(&held_id(Some(s))))
    }
}

pub enum At {
    /// The middle of the bottom of what is marked.
    Spot(Point),
    /// Someone, and how far above their feet the mark starts.
    Of(EntityRef, f64),
}
pub struct Mark {
    pub at: At,
    /// Half as wide as it is, and how tall; nothing for a name alone.
    pub half: f64,
    pub tall: f64,
    pub rgb: u32,
    pub through: bool,
    /// Whether a line leads there.
    pub line: bool,
    pub label: String,
    /// How full a bar is over it, of 1.
    pub bar: Option<f32>,
}
impl Mark {
    pub fn block(at: Block, rgb: u32) -> Self {
        Self { at: At::Spot([f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5]), half: 0.5, tall: 1.0, rgb, through: true, line: false, label: String::new(), bar: None }
    }
    /// A mob, seen: the box follows it.
    pub fn mob(thing: &Thing, tall: f64, rgb: u32) -> Self {
        Self { at: At::Of(thing.entity, 0.0), half: 0.45, tall, rgb, through: false, line: false, label: String::new(), bar: None }
    }
    /// What an armour stand holds or wears.
    pub fn head(thing: &Thing, rgb: u32) -> Self {
        Self { at: At::Of(thing.entity, 1.4), half: 0.35, tall: 0.7, rgb, through: false, line: false, label: String::new(), bar: None }
    }
    /// The mob whose name this one is, `down` below.
    pub fn named(thing: &Thing, down: f64, rgb: u32) -> Self {
        Self { at: At::Of(thing.entity, -down), half: 0.5, tall: down, rgb, through: false, line: false, label: String::new(), bar: None }
    }
    pub fn told(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    pub fn led(mut self, line: bool) -> Self {
        self.line = line;
        self
    }
    pub fn tested(mut self) -> Self {
        self.through = false;
        self
    }
}
/// Lines between points: from, to, and the colour.
pub type Wire = (Point, Point, u32);

/// What is kept for a profile, by name.
#[derive(Default)]
pub struct Book {
    file: String,
    all: BTreeMap<String, String>,
    dirty: bool,
}
impl Book {
    pub fn read(text: &str) -> BTreeMap<String, String> {
        text.lines().filter_map(|l| l.split_once('\t')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
    }
    pub fn text(&self, key: &str) -> &str {
        self.all.get(key).map_or("", |v| v)
    }
    pub fn num(&self, key: &str) -> f64 {
        self.text(key).parse().unwrap_or(0.0)
    }
    pub fn put(&mut self, key: &str, value: impl ToString) {
        let value = value.to_string().replace(['\n', '\t'], " ");
        if self.text(key) != value {
            self.all.insert(key.to_owned(), value);
            self.dirty = true;
        }
    }
    pub fn drop(&mut self, key: &str) {
        self.dirty |= self.all.remove(key).is_some();
    }
    /// A list of names kept together.
    pub fn has(&self, key: &str, name: &str) -> bool {
        self.text(key).split('|').any(|n| n == name)
    }
    pub fn tick(&mut self, key: &str, name: &str, is: bool) {
        if self.has(key, name) == is || name.is_empty() {
            return;
        }
        let kept = self.text(key).split('|').filter(|n| !n.is_empty() && *n != name).chain(is.then_some(name)).collect::<Vec<_>>().join("|");
        self.put(key, kept);
    }
}
/// What the zones write to.
#[derive(Default)]
pub struct Cx {
    pub marks: Vec<Mark>,
    pub wires: Vec<Wire>,
    pub texts: [Vec<String>; TEXTS],
    pub hauls: Hauls,
    pub book: Book,
    told: BTreeMap<&'static str, u64>,
    alerts: Vec<(&'static str, String, String)>,
    /// Commands to send, that one press or one setting asks for.
    pub sends: Vec<String>,
    /// Lines to write in the chat, for the player alone.
    pub tells: Vec<String>,
}
impl Cx {
    pub fn alert(&mut self, key: &'static str, title: &str, line: String) {
        self.alerts.push((key, title.to_owned(), line));
    }
    /// The same, once every `every` milliseconds at most.
    pub fn remind(&mut self, key: &'static str, every: u64, now: u64, title: &str, line: String) {
        if self.due(key, every, now) {
            self.alert(key, title, line);
        }
    }
    pub fn due(&mut self, key: &'static str, every: u64, now: u64) -> bool {
        let is = self.told.get(key).is_none_or(|at| now.saturating_sub(*at) >= every);
        if is {
            self.told.insert(key, now);
        }
        is
    }
    /// The block of a tracker, while something came of late.
    pub fn tracker(&mut self, s: &Sight, text: usize, kind: Kind, within: u64) {
        if self.hauls.since(kind, within, s.now) || crate::haul::paused(Some(kind)) {
            let ui = ui();
            self.texts[text] = ui.hud.haul(&self.hauls, kind, s.on("zone_total"), s.menu, &ui.prices, &crate::DATA, &|k| s.say(k));
        }
    }
}
/// What is drawn over a menu: frames around slots, words on them, and a list beside.
#[derive(Default)]
pub struct Sheet {
    pub frames: Vec<(usize, u32)>,
    pub words: Vec<(usize, String)>,
    pub panel: Option<(String, Vec<(String, String)>)>,
}
/// A menu that is open: its title, and the lines of what each slot holds.
pub struct Menu<'a> {
    pub host: &'a dyn ClientHost,
    pub ui: &'a Ui,
    pub now: u64,
    pub unix: u64,
    pub area: &'a str,
    pub place: &'a str,
    pub title: &'a str,
    /// With their `§` codes, and without.
    pub coloured: Vec<Vec<String>>,
    pub items: Vec<Vec<String>>,
    pub stacks: Vec<Option<ItemStack>>,
}
impl Menu<'_> {
    pub fn on(&self, key: &str) -> bool {
        on(self.host, key)
    }
    pub fn say(&self, key: &str) -> String {
        Game(self.host).say(key)
    }
    /// The slots that hold something, with its lines.
    pub fn filled(&self) -> impl Iterator<Item = (usize, &Vec<String>)> {
        self.items.iter().enumerate().filter(|i| !i.1.is_empty())
    }
}
/// A message of the chat, a click, a block: when and where.
pub struct Heard<'a> {
    pub host: &'a dyn ClientHost,
    pub now: u64,
    pub unix: u64,
    pub area: &'a str,
    pub place: &'a str,
    pub held: &'a str,
    pub feet: Point,
}
impl Heard<'_> {
    pub fn on(&self, key: &str) -> bool {
        on(self.host, key)
    }
    pub fn say(&self, key: &str) -> String {
        Game(self.host).say(key)
    }
}
/// The block the player looks at.
pub fn aimed(host: &dyn ClientHost) -> Option<Block> {
    match host.crosshair_target()? {
        mod_api::CrosshairTarget::Block { pos, .. } => Some([pos.x, pos.y, pos.z]),
        _ => None,
    }
}
/// Twenty-four lines around a place.
pub fn circle(at: Point, reach: f64, rgb: u32) -> impl Iterator<Item = Wire> {
    let ring = move |n: usize| {
        let turn = n as f64 / 24.0 * std::f64::consts::TAU;
        [at[0] + reach * turn.cos(), at[1] + 0.1, at[2] + reach * turn.sin()]
    };
    (0..24).map(move |n| (ring(n), ring(n + 1), rgb))
}
/// The nearest block named `name`, within `by` of `at` on each side.
pub fn nearest(s: &Sight, at: Block, by: Block, name: &str) -> Option<Block> {
    let level = s.host.client_session().client_level()?;
    let mut known: HashMap<BlockState, bool> = HashMap::new();
    let mut best: Option<(f64, Block)> = None;
    for x in at[0] - by[0]..=at[0] + by[0] {
        for y in at[1] - by[1]..=at[1] + by[1] {
            for z in at[2] - by[2]..=at[2] + by[2] {
                let Some(state) = level.block_state(s.host, [x, y, z]) else { continue };
                let is = *known.entry(state).or_insert_with(|| s.host.block_state_string(state).is_some_and(|b| crate::trees::block(&b) == name));
                let far = diana::far(middle([x, y, z]), middle(at));
                if is && best.is_none_or(|b| far < b.0) {
                    best = Some((far, [x, y, z]));
                }
            }
        }
    }
    best.map(|b| b.1)
}
/// The blocks that are not air between two corners.
pub fn filled(s: &Sight, from: Block, to: Block) -> HashSet<Block> {
    let mut out = HashSet::new();
    let Some(level) = s.host.client_session().client_level() else { return out };
    let mut known: HashMap<BlockState, bool> = HashMap::new();
    for x in from[0]..=to[0] {
        for y in from[1]..=to[1] {
            for z in from[2]..=to[2] {
                let Some(state) = level.block_state(s.host, [x, y, z]) else { continue };
                if *known.entry(state).or_insert_with(|| s.host.block_state_string(state).is_some_and(|b| !crate::trees::block(&b).ends_with("air"))) {
                    out.insert([x, y, z]);
                }
            }
        }
    }
    out
}
/// The way the giants of Kuudra's Hollow face, as they are drawn.
static YAWS: Mutex<Option<HashMap<u32, f32>>> = Mutex::new(None);
pub fn turned(id: u32, kind: &str, yaw: f32) {
    if kind.ends_with(":giant") && EYES.load(Relaxed) && let Ok(mut yaws) = YAWS.try_lock() {
        yaws.get_or_insert_default().insert(id, yaw);
    }
}
pub fn yaws() -> HashMap<u32, f32> {
    YAWS.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}
/// "1:2:3" as a place.
pub fn block(text: &str) -> Option<Block> {
    let mut parts = text.trim().split(':').map(|n| n.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}
pub fn middle(at: Block) -> Point {
    at.map(|n| f64::from(n) + 0.5)
}

#[derive(Default)]
struct Zones {
    looked: u64,
    area: String,
    place: String,
    held: String,
    feet: Point,
    skins: RefCell<Skins>,
    cx: Cx,
    menu: (String, u64, Sheet),
    sells: bool,
    rift: rift::Rift,
    crimson: crimson::Crimson,
    combat: combat::Combat,
    factory: factory::Factory,
    market: market::Market,
    aids: aids::Aids,
}
static ZONES: LazyLock<Mutex<Zones>> = LazyLock::new(Mutex::default);
fn zones() -> MutexGuard<'static, Zones> {
    ZONES.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether particles, blocks and sounds are of any use where the player is.
static EYES: AtomicBool = AtomicBool::new(false);
static IDS: Mutex<Option<[i32; 5]>> = Mutex::new(None);
/// The sounds heard since the last tick: they come where nothing may be asked.
static NOTES: Mutex<Vec<(String, f32, f32)>> = Mutex::new(Vec::new());

pub fn leave() {
    let mut z = zones();
    let z = &mut *z;
    (z.looked, z.menu) = (0, Default::default());
    z.area.clear();
    z.place.clear();
    z.skins.get_mut().clear();
    z.cx.marks.clear();
    z.cx.wires.clear();
    z.cx.texts = Default::default();
    z.rift.leave();
    z.crimson.leave();
    z.combat.leave();
    z.factory.leave();
    z.aids.leave();
    *YAWS.lock().unwrap_or_else(PoisonError::into_inner) = None;
    EYES.store(false, Relaxed);
    *IDS.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
pub fn restart() {
    let mut z = zones();
    z.cx.hauls.restart();
    z.market.restart();
}
/// The group of popups `key` is in, by its switch.
fn grouped(key: &str) -> &'static str {
    hud::NOTICES.iter().find(|n| n.0 == key).map_or("", |n| crate::settings::group(n.1))
}
/// Gives the alerts and sends the commands asked for. The zones are let go of, the window is not held.
fn flush(host: &dyn ClientHost, cx: &mut Cx) {
    for (key, title, line) in std::mem::take(&mut cx.alerts) {
        if on(host, key) && on(host, grouped(key)) {
            ui().hud.announce(key, title, line, host.millis());
            ring(host);
        }
    }
    for line in cx.tells.drain(..) {
        crate::later().tell.push(line);
    }
    if !cx.sends.is_empty() {
        crate::later().run.append(&mut cx.sends);
    }
}
fn keep(host: &dyn ClientHost, cx: &mut Cx) {
    let game = Game(host);
    let file = {
        let mut ui = ui();
        ui.storage.load(&game);
        cx.hauls.at(&game, ui.storage.file("zonehauls"));
        ui.storage.file("zones")
    };
    if file != cx.book.file {
        cx.book = Book { all: Book::read(&game.load(&file).unwrap_or_default()), file, dirty: false };
    } else if std::mem::take(&mut cx.book.dirty) {
        game.keep(&cx.book.file, &cx.book.all.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect::<String>());
    }
}
/// The zone a row of the scoreboard names.
pub fn zone(row: &str) -> Option<String> {
    plain(row).split_once(['⏣', 'ф']).map(|(_, name)| name.trim().to_owned()).filter(|n| !n.is_empty())
}

/// At each tick.
pub fn follow(host: &dyn ClientHost) {
    if !lockable(host) {
        EYES.store(false, Relaxed);
        return;
    }
    let (now, Some(feet)) = (host.millis(), own_feet(host)) else { return };
    let mut z = zones();
    let z = &mut *z;
    z.feet = feet;
    let notes = std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner));
    z.rift.tick(&z.area, feet, now, &notes);
    z.aids.sounds(&notes, now);
    if now.saturating_sub(z.looked) >= if z.crimson.quick() { 45 } else { OFTEN } {
        z.looked = now;
        keep(host, &mut z.cx);
        let rows = board::latest().rows;
        let shown = {
            let ui = ui();
            std::array::from_fn(|n| ui.hud.has(hud::ZONE_AT + n))
        };
        let sight = Sight {
            host, now, feet,
            unix: hud::unix(),
            eye: own_place(host).unwrap_or(feet),
            area: souls::island(&Game(host).area()).to_owned(),
            place: rows.iter().find_map(|r| zone(r)).unwrap_or_else(|| z.place.clone()),
            rows,
            tab: host.client_session().client_tab_list().iter().flat_map(|t| &t.entries).map(|e| board::flat(&e.display)).collect(),
            held: held_id(host.local_held_stack(Hand::Main).as_ref()),
            menu: host.screen_menu().is_some(),
            shown,
            things: OnceCell::new(),
            skins: &z.skins,
        };
        let cx = &mut z.cx;
        cx.marks.clear();
        cx.wires.clear();
        cx.texts = Default::default();
        z.rift.follow(&sight, cx);
        z.crimson.follow(&sight, cx);
        z.combat.follow(&sight, cx);
        z.factory.follow(&sight, cx);
        z.market.follow(&sight, cx);
        z.aids.follow(&sight, cx);
        EYES.store(z.aids.listens() || [rift::AREA, crimson::ISLE, crimson::HOLLOW, "The End"].contains(&sight.area.as_str()), Relaxed);
        (z.area, z.place, z.held) = (sight.area, sight.place, sight.held);
        ui().hud.zone = std::mem::take(&mut z.cx.texts);
    }
    z.cx.hauls.tick(now);
    z.cx.hauls.save(&Game(host), now);
    flush(host, &mut z.cx);
}
macro_rules! heard {
    ($z:ident, $host:ident) => {
        Heard { host: $host, now: $host.millis(), unix: hud::unix(), area: &$z.area, place: &$z.place, held: &$z.held, feet: $z.feet }
    };
}
/// Hears a message of the chat.
pub fn hear(host: &dyn ClientHost, flat: &str) -> Fate {
    if !lockable(host) {
        return Fate::Stays;
    }
    let line = plain(flat);
    let said = line.trim();
    let mut z = zones();
    let z = &mut *z;
    let h = heard!(z, host);
    let fate = z.rift.hear(&h, said, &mut z.cx);
    z.crimson.hear(&h, said, &mut z.cx);
    z.combat.hear(&h, said, &mut z.cx);
    z.factory.hear(&h, said, &mut z.cx);
    z.market.hear(&h, said, &mut z.cx);
    z.aids.hear(&h, said, &mut z.cx);
    flush(host, &mut z.cx);
    fate
}
/// Hears the line over the hotbar.
pub fn hear_bar(host: &dyn ClientHost, line: &str) {
    let Ok(mut z) = ZONES.try_lock() else { return };
    let now = host.millis();
    z.rift.bar(line, now);
    z.combat.bar(line, now);
}
/// A sound is played; nothing of the game may be asked here.
pub fn note(sound: &str, pitch: f32, volume: f32) {
    if EYES.load(Relaxed) && let Ok(mut notes) = NOTES.try_lock() && notes.len() < 200 {
        notes.push((sound.rsplit(':').next().unwrap_or("").to_owned(), pitch, volume));
    }
}
/// Reads the body of a packet of particles.
pub fn puffs(host: &dyn ClientHost, body: &[u8]) {
    if !EYES.load(Relaxed) {
        return;
    }
    let ids = *IDS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| {
        let list = Identifier::parse("minecraft:particle_type").ok();
        PUFFS.map(|name| list.as_ref().zip(Identifier::parse(&format!("minecraft:{name}")).ok()).and_then(|(list, name)| host.registry_protocol_id(list, &name)).unwrap_or(-1))
    });
    let Some(puff) = diana::Puff::read(body, &ids) else { return };
    let Ok(mut z) = ZONES.try_lock() else { return };
    let z = &mut *z;
    let h = heard!(z, host);
    z.rift.puff(&h, &puff);
    z.combat.puff(&h, &puff);
}
/// The block at `at` changed.
pub fn changed(host: &dyn ClientHost, at: Block, old: BlockState, new: BlockState) {
    if !EYES.load(Relaxed) {
        return;
    }
    let (Some(old), Some(new)) = (host.block_state_string(old), host.block_state_string(new)) else { return };
    let Ok(mut z) = ZONES.try_lock() else { return };
    let z = &mut *z;
    let h = heard!(z, host);
    z.rift.changed(&h, at, &old, &new);
    z.crimson.changed(&h, at, &old, &new);
}
/// The player clicked: `packet` says how.
pub fn acts(host: &dyn ClientHost, packet: &str) {
    let Ok(mut z) = ZONES.try_lock() else { return };
    let z = &mut *z;
    let h = heard!(z, host);
    z.rift.acts(&h, packet);
    let now = h.now;
    if matches!(packet, "attack" | "interact") && let Some(mod_api::CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() {
        z.combat.strikes(entity.id(), now);
        z.crimson.strikes(entity.id(), now);
    }
    if packet == "use_item" && let Some(slot) = host.local_player().and_then(|p| p.selected_slot(host)) {
        z.combat.uses(usize::from(slot), now);
    }
}

/// The player clicked slot `n` of the menu that is open.
pub fn clicks(host: &dyn ClientHost, n: usize, right: bool) {
    let Ok(mut z) = ZONES.try_lock() else { return };
    let z = &mut *z;
    z.aids.clicks(&z.menu.0, n, right, host.millis());
    if z.aids.listens() {
        EYES.store(true, Relaxed);
    }
}
/// Whether a click on the player's own items, in the menu that is open, sells or breaks them.
pub fn sells() -> bool {
    ZONES.try_lock().is_ok_and(|z| z.sells)
}
/// The sacks took in, or gave, some items.
pub fn sacks(host: &dyn ClientHost, moved: &[(String, f64)]) {
    if lockable(host) {
        zones().market.sacks(moved, host.millis());
    }
}

fn foot(host: &dyn ClientHost, at: &At) -> Option<Point> {
    match at {
        At::Spot(at) => Some(*at),
        At::Of(entity, up) => entity.position(host).map(|[x, y, z]| [x, y + up, z]),
    }
}
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(z) = ZONES.try_lock() else { return };
    if z.cx.marks.is_empty() && z.cx.wires.is_empty() {
        return;
    }
    let camera = event.view.camera;
    let look = host.camera().map(|t| etherwarp::look([t.yaw, t.pitch]));
    let mut lines: Vec<_> = z.cx.wires.iter().map(|(a, b, rgb)| WorldLine::new(*a, *b, 0xD000_0000 | rgb, 2.5, WorldDepth::Tested)).collect();
    for mark in &z.cx.marks {
        let Some([x, y, z]) = foot(host, &mark.at) else { continue };
        if mark.half > 0.0 {
            lines.extend(edges([x - mark.half, y, z - mark.half], [x + mark.half, y + mark.tall, z + mark.half], mark.rgb, WorldDepth::Tested));
        }
        if mark.line {
            lines.extend(look.map(|look| tracer(camera, look, [x, y + mark.tall / 2.0, z], mark.rgb)));
        }
    }
    let _ = event.draw.lines(&lines);
}
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if !lockable(host) {
        return;
    }
    let (Ok(z), Some(camera)) = (ZONES.try_lock(), host.camera()) else { return };
    let eye: Point = std::array::from_fn(|n| camera.position[n]);
    let size = draw.size();
    if on(host, "cool_items") {
        for n in 0..9 {
            let Some(left) = z.combat.rest(n, host.millis()) else { continue };
            let [x, y] = crate::locks::hotbar(size, n);
            let word = if left < 1.6 { format!("{left:.1}") } else { format!("{:.0}", left.ceil()) };
            draw.fill([x, y, 16.0, 16.0], 0x9000_0000);
            let wide = draw.text_width(&word);
            draw.text(&word, [x + 8.0 - (wide / 2.0).floor(), y + 4.0], 0xFFFF_5555, true);
        }
    }
    for mark in &z.cx.marks {
        let Some(full) = mark.bar else { continue };
        let Some([x, y]) = foot(host, &mark.at).and_then(|at| host.project([at[0], at[1] + 0.75, at[2]])).map(|p| paint::on_screen(p, draw.size())) else { continue };
        let (x, y) = (x.floor() - 20.0, y.floor());
        draw.fill([x - 1.0, y - 1.0, 42.0, 5.0], 0xC000_0000);
        draw.fill([x, y, (40.0 * full).round(), 3.0], if full > 0.5 { 0xFF55_FF55 } else if full > 0.2 { 0xFFFF_FF55 } else { 0xFFFF_5555 });
    }
    for mark in z.cx.marks.iter().filter(|m| !m.label.is_empty()) {
        let Some([x, y, z]) = foot(host, &mark.at) else { continue };
        let top = [x, y + mark.tall + 0.4, z];
        let Some([x, y]) = host.project(top).map(|p| paint::on_screen(p, draw.size())) else { continue };
        let away = diana::far(eye, top);
        let label = if mark.through && away > 8.0 { format!("{} §7{away:.0}m", mark.label) } else { mark.label.clone() };
        let wide: f32 = paint::spans(&label).iter().map(|s| draw.text_width(&s.text)).sum();
        let mut left = (x - wide / 2.0).floor();
        for span in paint::spans(&label) {
            draw.text(&span.text, [left, y.floor() - 4.0], if span.rgb == 0xFF_FFFF { 0xFF00_0000 | mark.rgb } else { 0xFF00_0000 | span.rgb }, true);
            left += draw.text_width(&span.text);
        }
    }
}
/// The lines the zones add to an item's.
pub fn tip(host: &dyn ClientHost, ui: &Ui, stack: &ItemStack, lines: &[String]) -> Vec<String> {
    let Ok(z) = ZONES.try_lock() else { return Vec::new() };
    let mut out = z.rift.tip(host, &z.area, &z.cx.book, stack);
    out.extend(market::tip(host, &ui.prices, stack, lines));
    out
}
/// Reads the menus of the zones, and draws over them what serves there.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: Rect, ui: &Ui) {
    let (Some(menu), Ok(mut z), true) = (host.screen_menu(), ZONES.try_lock(), lockable(host)) else { return };
    let (z, now) = (&mut *z, host.millis());
    if z.menu.0 != title || now.saturating_sub(z.menu.1) >= if title.starts_with("Harp - ") { 0 } else { OFTEN } {
        let mut sheet = Sheet::default();
        if crate::own_menu(host).is_none() && !title.is_empty() {
            let game = Game(host);
            let stacks: Vec<_> = (0..54).map_while(|n| menu.slot(host, n)).collect();
            let coloured: Vec<Vec<String>> = stacks.iter().map(|s| s.as_ref().map(|s| game.lines(s)).unwrap_or_default()).collect();
            let items = coloured.iter().map(|l| l.iter().map(|l| plain(l)).collect()).collect();
            let m = Menu { host, ui, now, unix: hud::unix(), area: &z.area, place: &z.place, title, coloured, items, stacks };
            z.rift.menu(&m, &mut z.cx, &mut sheet);
            z.sells = market::takes(title, &m.items);
            z.crimson.menu(&m, &mut z.cx, &mut sheet);
            z.factory.menu(&m, &mut z.cx, &mut sheet);
            z.market.menu(&m, &mut z.cx, &mut sheet);
            z.aids.menu(&m, &mut sheet);
        }
        z.menu = (title.to_owned(), now, sheet);
    }
    let place = |n: usize| host.screen_slot(n).map(|[x, y]| [rect[0] + x, rect[1] + y]);
    for (n, rgb) in &z.menu.2.frames {
        if let Some([x, y]) = place(*n) {
            for edge in [[x, y, 16.0, 1.0], [x, y + 15.0, 16.0, 1.0], [x, y + 1.0, 1.0, 14.0], [x + 15.0, y + 1.0, 1.0, 14.0]] {
                draw.fill(edge, 0xFF00_0000 | rgb);
            }
        }
    }
    for (n, word) in &z.menu.2.words {
        if let Some([x, y]) = place(*n) {
            let mut p = paint::Painter { draw: &mut *draw, mouse: [-1.0; 2], zones: &mut Vec::<(Rect, crate::ui::Action)>::new(), plain: false };
            p.rich(word, x, y + 8.0, 60.0);
        }
    }
    if let Some((title, lines)) = &z.menu.2.panel {
        crate::woods::draw_deals(draw, lines, title, rect);
    }
}