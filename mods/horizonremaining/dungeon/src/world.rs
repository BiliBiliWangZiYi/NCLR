//! What the mod knows of the game: where the player is, the dungeon around, and what is owed to
//! the game. What happens is told to the features one after the other (`crate::HEARS`).
use crate::compat::ClientCompat as _;
use crate::compat::SessionCompat as _;

use crate::item;
use crate::rooms::{Block, Blocks, Grid, Point, Secret, State};
use crate::run::{Moment, Run};
use crate::text::{between, flat, plain, styled};
use crate::wire::{self, Pin};
use mod_api::{BlockState, ClientHost, ClipBlock, ClipFluid, CrosshairTarget, EntityRef, EntityTypeKey, EquipmentSlot, Hand, ItemStack, LevelRef, SoundPlay};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError, RwLock, TryLockError};

/// What a feature is told of.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Each tick of the game, and each of the server's.
    Tick,
    Beat,
    /// The world was left.
    Left,
    /// A message of the chat, with its `§` codes and without.
    Said(String, String),
    /// A line over the hotbar.
    Bar(String),
    Sound { name: String, at: Point, volume: f32, pitch: f32 },
    Block { at: Block, old: &'static str, new: &'static str },
    Room { from: Option<usize>, to: usize },
    State { room: usize, old: State, new: State, who: Vec<String> },
    Secret { kind: Secret, at: Block },
    /// The player used a block.
    Use { at: Block, name: &'static str },
    /// The player struck a block, and used or struck an entity.
    Punch { at: Block, name: &'static str },
    Hit(u32),
    /// What someone did in a section of the third phase.
    Task { section: u8, task: Task, who: String },
    BossBar { name: String, progress: f32 },
    Start,
    BloodOpen,
    Boss,
    /// The phase of the seventh floor's fight, and the part of its third.
    Phase(u8),
    Section(u8),
    Over,
    Death { who: String, how: String },
    Mimic,
    Prince,
    Bat,
    Score { old: u32, new: u32 },
    NecronDied,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    Terminal,
    Device,
    Lever,
}
/// "Steve activated a lever! (3/7)"
pub fn task(line: &str) -> Option<(&str, Task, u32, u32)> {
    let (who, rest) = line.split_once(' ')?;
    let rest = rest.strip_prefix("activated a ").or(rest.strip_prefix("completed a "))?;
    let (task, rest) = rest.split_once("! (")?;
    let task = match task { "terminal" => Task::Terminal, "device" => Task::Device, "lever" => Task::Lever, _ => return None };
    let (done, all) = rest.strip_suffix(')')?.split_once('/')?;
    Some((who, task, done.parse().ok()?, all.parse().ok()?))
}
/// What a click is about to land on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Block { at: Block, name: &'static str, strikes: bool },
    Entity(u32),
}
/// Whether a feature refuses a click.
pub type Stops = fn(&World, &dyn ClientHost, &Target) -> bool;
pub type Hears = fn(&mut World, &dyn ClientHost, &What);

/// Something of the world with a name or a kind worth knowing.
#[derive(Clone, Debug)]
pub struct Near {
    pub entity: EntityRef,
    pub id: u32,
    pub kind: &'static str,
    /// With `§` codes; only armour stands and players are asked.
    pub name: String,
    pub at: Point,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub lines: [String; 2],
    /// In ticks.
    pub stays: i32,
}
/// What is owed to the game, given to it as soon as it lends itself.
#[derive(Debug, Default)]
pub struct Out {
    pub lines: Vec<String>,
    /// Lines that do a command once clicked, and the command.
    pub links: Vec<(String, String)>,
    commands: VecDeque<String>,
    next: u64,
    pub sounds: Vec<(String, f32, f32)>,
    pub title: Option<Title>,
    pub bar: Option<String>,
    /// The game's own title goes.
    pub hush: bool,
}
/// How long between two commands.
const BETWEEN: u64 = 350;
impl Out {
    /// A line of the chat only the player sees.
    pub fn tell(&mut self, line: impl AsRef<str>) {
        self.lines.push(format!("§bDungeon Explorer §8»§r {}", crate::text::amp(line.as_ref())));
    }
    pub fn command(&mut self, command: impl Into<String>) {
        self.commands.push_back(command.into());
    }
    #[cfg(test)]
    pub fn next_command(&mut self) -> Option<String> {
        self.commands.pop_front()
    }
    pub fn party(&mut self, line: &str) {
        self.command(format!("pc {line}"));
    }
    pub fn sound(&mut self, name: &str, volume: f32, pitch: f32) {
        self.sounds.push((name.to_owned(), volume, pitch));
    }
    pub fn title(&mut self, title: &str, below: &str, seconds: f64) {
        self.title = Some(Title { lines: [title, below].map(crate::text::amp), stays: (seconds * 20.0) as i32 });
    }
    /// Takes what was owed meanwhile.
    pub fn join(&mut self, new: Self) {
        self.lines.extend(new.lines);
        self.links.extend(new.links);
        self.commands.extend(new.commands);
        self.sounds.extend(new.sounds);
        self.title = new.title.or(self.title.take());
        self.bar = new.bar.or(self.bar.take());
        self.hush |= new.hush;
    }
    pub fn give(&mut self, host: &mut dyn ClientHost) {
        for line in self.lines.drain(..) {
            let _ = host.chat_line(styled(&line));
        }
        for (line, command) in self.links.drain(..) {
            let mut line = styled(&crate::text::amp(&line));
            if !command.is_empty() {
                line.style.click = Some(mod_api::text::TextClick::RunCommand(command));
            }
            let _ = host.chat_line(line);
        }
        for (name, volume, pitch) in self.sounds.drain(..) {
            let _ = host.play_local_sound(&SoundPlay::ui(&name).with_volume(volume).with_pitch(pitch), 0);
        }
        if std::mem::take(&mut self.hush) && self.title.is_none() {
            let _ = host.set_subtitle(styled(""));
            let _ = host.set_title(styled(""));
        }
        if let Some(title) = self.title.take() {
            host.set_title_times(0, title.stays, 5);
            let _ = host.set_subtitle(styled(&title.lines[1]));
            let _ = host.set_title(styled(&title.lines[0]));
        }
        if let Some(bar) = self.bar.take() {
            let _ = host.show_action_bar(styled(&bar));
        }
        if host.millis() >= self.next && let Some(command) = self.commands.pop_front() {
            self.next = host.millis() + BETWEEN;
            let _ = host.send_chat(&format!("/{command}"));
        }
    }
}

#[derive(Default)]
pub struct World {
    pub now: u64,
    /// The server's ticks since the world was entered.
    pub beat: u64,
    pub ticks: u64,
    pub dungeon: bool,
    pub floor: u8,
    pub master: bool,
    pub boss: bool,
    /// Of the seventh floor's fight: its phase, where the player stands in the third, and which
    /// part of it is being fought: 1 to 4, then 5 for the way to Goldor.
    pub phase: u8,
    pub place: u8,
    pub section: u8,
    pub own: String,
    pub feet: Point,
    pub eye: Point,
    pub turn: [f32; 2],
    /// The id of what is held, and of what is worn, from the head down.
    pub held: String,
    pub worn: [String; 4],
    pub grid: Grid,
    pub run: Run,
    pub room: Option<usize>,
    pub last_room: Option<usize>,
    /// The secrets of the room over the hotbar: found, and all.
    pub secrets: Option<[u32; 2]>,
    pub near: Vec<Near>,
    /// The numbers of all the server shows of the world.
    shown: HashSet<u32>,
    pub out: Out,
    pub paul: bool,
    /// The map in the last slot.
    map: Option<i32>,
    map_due: bool,
    pins: Option<Vec<Pin>>,
    items: HashMap<u32, Point>,
    /// Those of them that are secrets.
    finds: HashSet<u32>,
    taken: HashSet<u32>,
    news: VecDeque<What>,
    necron: bool,
    /// Whom to outline this tick, in which colour, if in sight; whom not to draw.
    pub glow: Vec<(u32, u32)>,
    pub hidden: Vec<u32>,
    /// Whose name the game shall not write.
    pub nameless: Vec<u32>,
    /// Who was in sight, and until which tick that holds.
    sights: HashMap<u32, (u64, bool)>,
    /// In milliseconds, as the player list has it.
    pub ping: i32,
    /// What the teams of the scoreboard write, by their names.
    pub rows: HashMap<String, String>,
    bars: HashMap<u128, (String, f32)>,
    /// The title of the open menu, empty without one.
    pub menu: String,
    /// What was done of the section being fought for, and whether its gate is down.
    tasks: u32,
    gate: bool,
    pub records: Records,
    pub all: crate::All,
}
/// The best times, kept from one game to the next.
#[derive(Debug, Default)]
pub struct Records {
    pub all: std::collections::BTreeMap<String, f64>,
    pub dirty: bool,
}
impl Records {
    pub fn read(said: &str) -> Self {
        Self { all: said.lines().filter_map(|l| l.split_once('\t')).filter_map(|(k, v)| Some((k.to_owned(), v.parse().ok()?))).collect(), dirty: false }
    }
    pub fn best(&self, key: &str) -> Option<f64> {
        self.all.get(key).copied()
    }
    pub fn write(&self) -> String {
        self.all.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect()
    }
}
/// Which part of the third phase a place is in, 0 for none.
pub fn part_of(at: Point) -> u8 {
    PARTS.iter().position(|p| within(at, p[0], p[1])).map_or(0, |n| n as u8 + 1)
}
/// What the tick settled, for the frames until the next.
static GLOWS: LazyLock<RwLock<(HashMap<u32, u32>, HashSet<u32>, HashSet<u32>)>> = LazyLock::new(RwLock::default);
pub fn glows(id: u32) -> Option<u32> {
    GLOWS.read().unwrap_or_else(PoisonError::into_inner).0.get(&id).copied()
}
pub fn nameless(id: u32) -> bool {
    GLOWS.read().unwrap_or_else(PoisonError::into_inner).2.contains(&id)
}
pub fn hides(id: u32) -> bool {
    GLOWS.read().unwrap_or_else(PoisonError::into_inner).1.contains(&id)
}
static WORLD: LazyLock<Mutex<World>> = LazyLock::new(|| Mutex::new(World { grid: Grid::new(), ..World::default() }));
pub fn world() -> MutexGuard<'static, World> {
    WORLD.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Never waited for: the game may ask while something of ours is being done.
pub fn free() -> Option<MutexGuard<'static, World>> {
    match WORLD.try_lock() {
        Ok(world) => Some(world),
        Err(TryLockError::Poisoned(world)) => Some(world.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}
/// The sounds heard since the last tick.
static HEARD: Mutex<Vec<What>> = Mutex::new(Vec::new());
pub fn heard(name: &str, at: Point, volume: f32, pitch: f32) {
    // The others are told by their packets: the game may not have them.
    if let Ok(mut all) = HEARD.try_lock() && all.len() < 64 && name.trim_start_matches("minecraft:").find(':').is_none() {
        all.push(What::Sound { name: name.trim_start_matches("minecraft:").to_owned(), at, volume, pitch });
    }
}

/// The names of the blocks, each asked once.
static NAMES: LazyLock<Mutex<(HashMap<BlockState, &'static str>, HashSet<&'static str>)>> = LazyLock::new(Mutex::default);
pub fn block_name(host: &dyn ClientHost, state: BlockState) -> &'static str {
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(name) = names.0.get(&state) {
        return name;
    }
    let Some(said) = host.block_state_string(state) else { return "" };
    let said = said.split('[').next().unwrap_or("").trim_start_matches("minecraft:");
    let name = names.1.get(said).copied().unwrap_or_else(|| {
        // As many as the game has kinds of blocks, for good.
        let name: &'static str = Box::leak(said.to_owned().into_boxed_str());
        names.1.insert(name);
        name
    });
    names.0.insert(state, name);
    name
}
static KINDS: LazyLock<Mutex<HashMap<EntityTypeKey, &'static str>>> = LazyLock::new(Mutex::default);
pub fn kind_name(host: &dyn ClientHost, kind: EntityTypeKey) -> &'static str {
    let mut kinds = KINDS.lock().unwrap_or_else(PoisonError::into_inner);
    *kinds.entry(kind).or_insert_with(|| Box::leak(kind.id(host).to_string().trim_start_matches("minecraft:").to_owned().into_boxed_str()))
}
/// The blocks around, as the game has them.
pub struct Ground<'a> {
    pub host: &'a dyn ClientHost,
    pub level: LevelRef,
}
impl<'a> Ground<'a> {
    pub fn of(host: &'a dyn ClientHost) -> Option<Self> {
        Some(Self { host, level: host.client_session().client_level()? })
    }
    pub fn property(&self, at: Block, key: &str) -> Option<String> {
        self.level.block_property(self.host, at, key)
    }
}
impl Blocks for Ground<'_> {
    fn name(&self, at: Block) -> Option<&'static str> {
        self.level.block_state(self.host, at).map(|state| block_name(self.host, state))
    }
    fn loaded(&self, x: i32, z: i32) -> bool {
        self.level.is_loaded(self.host, [x, 70, z])
    }
}
/// Everyone in the world, as the server shows it: the game lists them all at once (`all_entities`)
/// on a server only, but tells a client who is in a box.
pub fn everyone(ground: &Ground) -> Vec<EntityRef> {
    const FAR: f64 = 4096.0;
    ground.level.entities_in(ground.host, [-FAR; 3], [FAR; 3]).unwrap_or_default()
}
/// Whether nothing stands between the eye and `to`.
pub fn sees(host: &dyn ClientHost, eye: Point, to: Point) -> bool {
    let hit = host.client_session().client_level().and_then(|level| level.clip(host, eye, to, ClipBlock::Collider, ClipFluid::None));
    hit.is_some_and(|hit| hit.miss || far(hit.location, to) < 0.8)
}
pub fn far(a: Point, b: Point) -> f64 {
    (0..3).map(|n| (a[n] - b[n]).powi(2)).sum::<f64>().sqrt()
}
pub fn block_of(at: Point) -> Block {
    at.map(|n| n.floor() as i32)
}
pub fn middle(at: Block) -> Point {
    at.map(|n| f64::from(n) + 0.5)
}
/// Where one looks, from the yaw and the pitch in degrees.
pub fn look([yaw, pitch]: [f32; 2]) -> Point {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}
pub fn within([x, y, z]: Point, a: Point, b: Point) -> bool {
    [x, y, z].iter().enumerate().all(|(n, v)| (a[n].min(b[n])..=a[n].max(b[n])).contains(v))
}
pub fn here(host: &dyn ClientHost) -> bool {
    // A server that hasn't said its name yet counts too.
    host.client_session().client_server_brand().is_none_or(|brand| brand.to_lowercase().contains("hypixel"))
}

/// Where the fight of each floor is.
const LAIRS: [[Point; 2]; 7] = [
    [[-14.0, 55.0, 49.0], [-72.0, 146.0, -40.0]],
    [[-40.0, 99.0, -40.0], [24.0, 54.0, 59.0]],
    [[-40.0, 118.0, -40.0], [42.0, 64.0, 37.0]],
    [[-40.0, 112.0, -40.0], [50.0, 53.0, 47.0]],
    [[-40.0, 112.0, -8.0], [50.0, 53.0, 118.0]],
    [[-40.0, 51.0, -8.0], [22.0, 110.0, 134.0]],
    [[-8.0, 0.0, -8.0], [134.0, 254.0, 147.0]],
];
/// The four parts of the third phase.
const PARTS: [[Point; 2]; 4] = [
    [[90.0, 158.0, 123.0], [111.0, 105.0, 32.0]],
    [[16.0, 158.0, 122.0], [111.0, 105.0, 143.0]],
    [[19.0, 158.0, 48.0], [-3.0, 106.0, 142.0]],
    [[91.0, 158.0, 50.0], [-3.0, 106.0, 30.0]],
];
/// What lies on the ground as a secret.
const FINDS: [&str; 17] = [
    "Health Potion VIII Splash Potion", "Healing Potion 8 Splash Potion", "Healing Potion VIII Splash Potion", "Healing VIII Splash Potion", "Healing 8 Splash Potion", "Decoy", "Inflatable Jerry", "Spirit Leap", "Trap",
    "Training Weights", "Defuse Kit", "Dungeon Chest Key", "Treasure Talisman", "Revive Stone", "Architect's First Draft", "Secret Dye", "Candycomb",
];
/// The owners of the heads that are secrets.
const ESSENCE: [u128; 2] = [0x2865274b_3097_394e_8149_ec629c72d850, 0xe0f3e929_869e_3dca_9504_54c666ee6f23];
const REDSTONE: u128 = 0xfed95410_aba1_39df_9b95_1d4f361eb66e;

impl World {
    /// The floor as Hypixel writes it: "F7", "M3", "E".
    pub fn floor_name(&self) -> String {
        match (self.floor, self.master) {
            (0, _) => "E".into(),
            (n, true) => format!("M{n}"),
            (n, false) => format!("F{n}"),
        }
    }
    pub fn clearing(&self) -> bool {
        self.dungeon && !self.boss
    }
    /// In the fight of the seventh floor.
    pub fn seventh(&self) -> bool {
        self.dungeon && self.boss && self.floor == 7
    }
    pub fn moment(&self) -> Moment {
        Moment { tick: self.beat, at: self.now }
    }
    pub fn room(&self) -> Option<&crate::rooms::Room> {
        self.grid.rooms.get(self.room?)
    }
    /// The room the player is in, when it is the one so named.
    pub fn inside(&self, name: &str) -> Option<&crate::rooms::Room> {
        self.room().filter(|r| r.data.name == name)
    }
    pub fn stands(&self) -> impl Iterator<Item = &Near> {
        self.near.iter().filter(|n| n.kind == "armor_stand")
    }
    pub fn news(&mut self, what: What) {
        self.news.push_back(what);
    }
    /// Tells the features all that happened, and what comes of it.
    pub fn settle(&mut self, host: &dyn ClientHost) {
        let mut left = 512;
        while let Some(what) = self.news.pop_front() {
            for hears in crate::HEARS {
                hears(self, host, &what);
            }
            left -= 1;
            if left == 0 {
                self.news.clear();
            }
        }
    }
    pub fn leave(&mut self, host: &dyn ClientHost) {
        self.news.clear();
        self.news(What::Left);
        self.settle(host);
        let (out, all, own, paul, records) = (std::mem::take(&mut self.out), std::mem::take(&mut self.all), std::mem::take(&mut self.own), self.paul, std::mem::take(&mut self.records));
        *self = Self { grid: Grid::new(), out, all, own, paul, records, now: self.now, ..Self::default() };
        if let Ok(mut all) = HEARD.try_lock() {
            all.clear();
        }
    }
    /// A line of the scoreboard changed.
    pub fn row(&mut self, line: &str) {
        let line = plain(line);
        if !self.dungeon && line.contains("The Catacombs (") && !line.contains("Queue") && let Some(floor) = between(&line, "(", ")") {
            self.dungeon = true;
            self.master = floor.starts_with('M');
            self.floor = floor.chars().last().and_then(|c| c.to_digit(10)).unwrap_or(0) as u8;
        }
        if self.dungeon {
            self.run.read_row(line.trim());
        }
    }
    fn follow_player(&mut self, host: &dyn ClientHost) -> bool {
        let Some(player) = host.local_player() else { return false };
        let entity = player.entity();
        if self.own.is_empty() {
            self.own = entity.name(host).unwrap_or_default();
        }
        self.feet = entity.position(host).unwrap_or(self.feet);
        self.eye = entity.eye_position(host).unwrap_or(self.feet);
        self.turn = entity.rotation(host).unwrap_or(self.turn);
        self.held = host.local_held_stack(Hand::Main).as_ref().map(item::id).unwrap_or_default();
        if self.ticks % 10 == 0 {
            self.worn = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet].map(|slot| host.local_equipment(slot).as_ref().map(item::id).unwrap_or_default());
        }
        true
    }
    fn look_around(&mut self, ground: &Ground) {
        let host = ground.host;
        self.near.clear();
        self.items.clear();
        let mut all = everyone(ground);
        // The game leaves some out of its walk, as the crystals.
        let walked: HashSet<u32> = all.iter().map(|e| e.id()).collect();
        all.extend(self.shown.iter().filter(|id| !walked.contains(id)).filter_map(|id| host.entity(*id)));
        for entity in all {
            let (Some(kind), Some(at)) = (entity.kind(host).map(|k| kind_name(host, k)), entity.position(host)) else { continue };
            let id = entity.id();
            // A part of a dragon is none.
            if kind == "ender_dragon" && !self.shown.contains(&id) {
                continue;
            }
            if kind == "item" {
                self.items.insert(id, at);
                continue;
            }
            let name = match kind {
                "armor_stand" => entity.custom_name(host).ok().flatten().map(|n| flat(&n)).unwrap_or_default(),
                "player" => entity.name(host).unwrap_or_default(),
                _ => String::new(),
            };
            self.near.push(Near { entity, id, kind, name, at });
        }
    }
    fn follow_team(&mut self, host: &dyn ClientHost) {
        let session = host.client_session();
        let Some(tab) = session.client_tab_list() else { return };
        let lines: Vec<String> = tab.entries.iter().map(|e| flat(&e.display)).collect();
        self.run.read_tab(&lines, &tab.footer.as_ref().map(flat).unwrap_or_default(), &self.own);
        self.ping = tab.entries.iter().find(|e| e.name == self.own).map_or(self.ping, |e| e.latency);
        let skins = session.client_player_skins().map(|s| s.entries).unwrap_or_default();
        let listed: Vec<(String, u128)> = lines.iter().zip(&tab.entries).filter_map(|(line, e)| Some((crate::run::who(line)?, e.uuid))).collect();
        for mate in &mut self.run.team {
            mate.entity = self.near.iter().find(|n| n.kind == "player" && n.name == mate.name).map(|n| n.entity);
            if mate.seen.is_none() {
                mate.seen = if mate.own { host.local_player().map(|p| p.uuid()) } else { mate.entity.and_then(|e| e.known_uuid(host)) };
            }
            let own = |uuid: u128| skins.iter().any(|s| s.uuid == uuid && !s.skin.starts_with("entity/"));
            let line = listed.iter().find(|l| l.0 == mate.name).map(|l| (l.1, own(l.1)));
            mate.uuid = crate::run::face(line, mate.seen);
        }
        if let Some(old) = self.run.count(self.floor, self.master, self.boss, self.paul) {
            let new = self.run.best;
            self.news(What::Score { old, new });
        }
    }
    /// Puts the heads of those the game shows where they are now: the map tells it late.
    fn follow_heads(&mut self, host: &dyn ClientHost) {
        let (feet, turn, now, layout) = (self.feet, self.turn, self.now, self.grid.layout);
        if !layout.known {
            return;
        }
        for mate in &mut self.run.team {
            let shown = if mate.own { Some((feet, turn)) } else { mate.entity.and_then(|e| Some((e.position(host)?, e.rotation(host)?))) };
            if let Some((at, [yaw, _])) = shown {
                mate.stands(at, Pin { kind: i32::from(mate.own), at: layout.on_map(at), yaw }, now);
            }
        }
    }
    fn follow_boss(&mut self) {
        let boss = self.floor > 0 && within(self.feet, LAIRS[usize::from(self.floor - 1).min(6)][0], LAIRS[usize::from(self.floor - 1).min(6)][1]);
        if boss != self.boss {
            self.boss = boss;
            if boss && self.run.boss.is_none() {
                self.run.boss = Some(self.moment());
                self.news(What::Boss);
            }
        }
        let phase = match self.feet[1] {
            _ if !boss || self.floor != 7 => 0,
            y if y > 210.0 => 1,
            y if y > 155.0 => 2,
            y if y > 100.0 => 3,
            y if y > 45.0 => 4,
            _ => 5,
        };
        if phase != self.phase {
            self.phase = phase;
            self.news(What::Phase(phase));
        }
        self.place = if phase == 3 { part_of(self.feet) } else { 0 };
    }
    fn follow_rooms(&mut self, ground: &Ground) {
        if self.map_due && let Some(id) = self.map {
            self.map_due = false;
            if let Some(map) = ground.host.map_data(id) {
                if self.grid.read_map(&map.colors, self.floor) && !self.run.started {
                    self.begin();
                }
                self.grid.follow_map(ground);
                self.grid.follow_special(self.floor, self.run.puzzles.len());
                self.grid.find_way();
            }
        }
        if let Some(pins) = self.pins.take() {
            self.run.read_pins(&pins, self.now);
        }
        if self.ticks % 5 == 0 {
            self.grid.scan(ground);
        }
        let room = self.grid.at(self.feet);
        if room.is_some() && room != self.room {
            self.last_room = self.room.or(self.last_room);
            self.room = room;
            if let Some(to) = room {
                self.news(What::Room { from: self.last_room, to });
            }
        }
        if let Some([found, all]) = self.secrets && let Some(room) = self.room.and_then(|n| self.grid.rooms.get_mut(n)) && room.data.secrets == all {
            room.found = found;
        }
        for news in std::mem::take(&mut self.grid.news) {
            if let crate::rooms::News::State { room, old, new } = news {
                let who = self.run.inside(&self.grid, room, self.feet);
                let data = self.grid.rooms[room].data;
                use crate::rooms::Kind;
                if matches!(old, State::Undiscovered | State::Discovered | State::Unopened) && matches!(new, State::Cleared | State::Green) && !matches!(data.kind, Kind::Fairy | Kind::Entrance) {
                    self.run.credit(&data.name, &who);
                }
                if data.kind == Kind::Blood && matches!(new, State::Discovered | State::Cleared | State::Green) {
                    self.run.opener = None;
                }
                self.news(What::State { room, old, new, who });
            }
        }
    }
    fn begin(&mut self) {
        self.run.started = true;
        self.run.start.get_or_insert(Moment { tick: self.beat, at: self.now });
        self.news(What::Start);
    }
    /// Each tick of the game.
    pub fn follow(&mut self, host: &dyn ClientHost) {
        self.now = host.millis();
        self.ticks += 1;
        if !self.follow_player(host) {
            return;
        }
        let Some(ground) = Ground::of(host) else { return };
        for sound in HEARD.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
            match &sound {
                What::Sound { name, at, volume, pitch } if self.dungeon => self.hear_sound(host, &name.clone(), *at, *volume, *pitch),
                _ => {}
            }
            self.news.push_back(sound);
        }
        if self.dungeon {
            if self.ticks % 2 == 0 {
                self.look_around(&ground);
            }
            if self.ticks % 5 == 0 {
                self.follow_team(host);
            }
            self.follow_boss();
            if self.ticks % 5 == 0 {
                let stack = host.local_inventory().and_then(|all| all.into_iter().nth(8)).flatten();
                if let Some(id) = stack.as_ref().and_then(item::map) {
                    self.map_due |= self.map != Some(id);
                    self.map = Some(id);
                }
            }
            if !self.boss {
                self.follow_rooms(&ground);
                self.follow_heads(host);
            }
        }
        self.news(What::Tick);
        self.settle(host);
        self.shine_all(host);
    }
    pub fn shine(&mut self, id: u32, argb: u32) {
        self.glow.push((id, argb));
    }
    fn shine_all(&mut self, host: &dyn ClientHost) {
        let mut glows = HashMap::new();
        for (id, argb) in std::mem::take(&mut self.glow) {
            let seen = match self.sights.get(&id) {
                Some((until, seen)) if self.ticks < *until => *seen,
                _ => {
                    let Some(near) = self.near.iter().find(|n| n.id == id) else { continue };
                    let [x, y, z] = near.at;
                    let seen = [1.6, 0.4].iter().any(|up| sees(host, self.eye, [x, y + up, z]));
                    // Spread over the ticks, whoever comes together.
                    self.sights.insert(id, (self.ticks + 2 + u64::from(id % 3), seen));
                    seen
                }
            };
            if seen {
                glows.insert(id, argb & 0xFF_FFFF);
            }
        }
        if self.sights.len() > 512 {
            self.sights.clear();
        }
        *GLOWS.write().unwrap_or_else(PoisonError::into_inner) = (glows, self.hidden.drain(..).collect(), self.nameless.drain(..).collect());
    }
    /// A tick of the server.
    pub fn beat(&mut self, host: &dyn ClientHost) {
        self.beat += 1;
        self.news(What::Beat);
        self.settle(host);
    }

    pub fn hear_bar(&mut self, host: &dyn ClientHost, line: &str) {
        let shown = plain(line);
        self.secrets = shown.split_once(" Secrets").and_then(|(before, _)| {
            let (found, all) = before.rsplit(' ').next()?.split_once('/')?;
            Some([found.parse().ok()?, all.parse().ok()?])
        });
        self.news(What::Bar(line.to_owned()));
        self.settle(host);
    }
    /// A message of the chat came.
    pub fn hear(&mut self, host: &dyn ClientHost, line: &str) {
        let said = plain(line);
        if self.dungeon {
            self.hear_run(&said, line);
        }
        if self.seventh() {
            self.hear_seventh(&said);
        }
        self.news(What::Said(line.to_owned(), said));
        self.settle(host);
    }
    fn hear_run(&mut self, said: &str, line: &str) {
        let low = said.to_lowercase();
        if low.contains("blaze done") {
            if let Some(puzzle) = self.run.puzzles.iter_mut().find(|p| p.name == Some("Higher Or Lower")) {
                puzzle.state = State::Cleared;
            }
            if let Some(main) = self.grid.rooms.iter().find(|r| r.data.name.contains("Blaze")).map(|r| r.main) {
                self.grid.set_state(main, State::Cleared);
            }
        } else if crate::run::over(said) {
            self.run.ended = true;
            self.run.end = Some(self.moment());
            self.news(What::Over);
        } else if said == "The BLOOD DOOR has been opened!" {
            self.run.blood_keys -= 1;
        } else if let Some((who, how)) = crate::run::death(said).filter(|_| line.contains('☠')) {
            let who = if who == "You" { self.own.clone() } else { who.to_owned() };
            self.run.deaths += 1;
            if let Some(mate) = self.run.team.iter_mut().find(|m| m.name == who) {
                mate.deaths.push(how.to_owned());
                mate.dead |= mate.own;
            }
            self.news(What::Death { who, how: how.to_owned() });
        } else if let Some(said) = said.strip_prefix("[BOSS] The Watcher: ") {
            let main = self.grid.named("Blood").map(|r| r.main);
            let done = match said {
                "You have proven yourself. You may pass." => {
                    self.run.cleared = Some(self.moment());
                    Some(State::Green)
                }
                "That will be enough for now." => {
                    self.run.spawned = Some(self.moment());
                    Some(State::Cleared)
                }
                _ => None,
            };
            if let (Some(main), Some(state)) = (main, done) {
                self.grid.set_state(main, state);
            }
            if self.run.blood.is_none() {
                self.run.blood = Some(self.moment());
                self.news(What::BloodOpen);
            }
        } else if said == "[NPC] Mort: Here, I found this map when I first entered the dungeon." {
            if !self.run.started {
                self.begin();
            }
            self.run.start = Some(self.moment());
        } else if let Some(who) = said.strip_suffix(" opened a WITHER door!") {
            self.run.opener = who.rsplit(' ').next().map(str::to_owned);
            self.run.wither_keys -= 1;
        } else if said.starts_with("RIGHT CLICK on ") && let Some(many) = between(said, "can only be used to open ", " door!").and_then(|n| n.parse::<i32>().ok()) {
            if said.contains("WITHER door") {
                self.run.wither_keys += many;
            } else if said.contains("BLOOD DOOR") {
                self.run.blood_keys += many;
            }
        }
        self.hear_bonus(&low);
    }
    fn hear_bonus(&mut self, low: &str) {
        const MIMIC: [&str; 11] = [
            "mimic dead", "mimic killed", "$skytils-dungeon-score-mimic$", "child destroyed!", "mimic obliterated!", "mimic exorcised!", "mimic destroyed!", "mimic annhilated!", "breefing killed", "breefing dead", "mimic slain",
        ];
        const PRINCE: [&str; 4] = ["prince dead", "$skytils-dungeon-score-prince$", "prince killed", "prince slain"];
        const BAT: [&str; 4] = ["bat dead", "$skytils-dungeon-score-bat$", "bat killed", "bat slain"];
        let party = crate::text::party(low);
        let has = |all: &[&str]| party.is_some_and(|(_, said)| all.iter().any(|w| said.contains(w)));
        if !self.run.prince {
            if low == "a prince falls. +1 bonus score" {
                self.run.prince = true;
                self.news(What::Prince);
            } else if has(&PRINCE) {
                self.run.prince = true;
            }
        }
        if !self.run.mimic && self.floor > 5 && !self.boss {
            if low.starts_with("charm you charmed a mimic and captured ") {
                self.run.mimic = true;
                self.news(What::Mimic);
            } else if has(&MIMIC) {
                self.run.mimic = true;
            }
        }
        let own = self.own.clone();
        if low == "a bat has been slain. +1 bonus score" && self.run.bat(&own) {
            self.news(What::Bat);
        } else if has(&BAT) && let Some((who, _)) = party && !who.eq_ignore_ascii_case(&own) {
            self.run.bat(who);
        }
    }
    fn hear_seventh(&mut self, said: &str) {
        let section = match said {
            "[BOSS] Goldor: Who dares trespass into my domain?" => 1,
            "The Core entrance is opening!" => 5,
            "[BOSS] Necron: ARGH!" => {
                self.necron = true;
                return;
            }
            _ => return self.hear_task(said),
        };
        self.enter(section);
    }
    fn hear_task(&mut self, said: &str) {
        if !(1..=4).contains(&self.section) {
            return;
        }
        if let Some((who, task, done, _)) = task(said) {
            self.tasks = done;
            self.news(What::Task { section: self.section, task, who: who.to_owned() });
        } else if said == "The gate has been destroyed!" {
            self.gate = true;
        }
        if self.gate && self.tasks >= [7, 8, 7, 7][usize::from(self.section) - 1] {
            self.enter(self.section + 1);
        }
    }
    /// Keeps a time when it is the best of its kind: whether it is.
    pub fn record(&mut self, key: &str, time: f64) -> bool {
        let best = self.records.all.get(key).is_none_or(|old| time < *old);
        if best {
            self.records.all.insert(key.to_owned(), time);
            self.records.dirty = true;
        }
        best
    }
    /// The fight for the terminals goes on to its next part.
    pub fn enter(&mut self, section: u8) {
        if section != self.section {
            self.section = section;
            (self.tasks, self.gate) = (0, section == 4);
            self.news(What::Section(section));
        }
    }
    /// A sound of the server's, as its packet tells it.
    pub fn hear_sound(&mut self, host: &dyn ClientHost, name: &str, at: Point, volume: f32, pitch: f32) {
        if self.dungeon && !self.boss && name == "entity.bat.death" {
            self.news(What::Secret { kind: Secret::Bat, at: block_of(at) });
        }
        if self.necron && name == "entity.wither.hurt" && volume == 15.0 && pitch == 1.0 {
            self.necron = false;
            self.news(What::NecronDied);
        }
        self.settle(host);
    }
    /// The player used a block: maybe a secret.
    pub fn uses(&mut self, host: &dyn ClientHost) {
        if !self.dungeon {
            return;
        }
        let (Some(CrosshairTarget::Block { pos, state, .. }), Some(ground)) = (host.crosshair_target(), Ground::of(host)) else { return };
        let at = [pos.x, pos.y, pos.z];
        let name = block_name(host, state);
        self.news(What::Use { at, name });
        self.settle(host);
        let kind = match name {
            "chest" | "trapped_chest" => Secret::Chest,
            "lever" => Secret::Lever,
            "player_head" | "player_wall_head" => match item::owner_at(host, ground.level, at) {
                Some(owner) if ESSENCE.contains(&owner) => Secret::Wither,
                Some(REDSTONE) => Secret::Key,
                _ => return,
            },
            _ => return,
        };
        self.news(What::Secret { kind, at });
        self.settle(host);
    }
    /// Entities are gone, or were picked up.
    pub fn gone(&mut self, host: &dyn ClientHost, ids: &[u32]) {
        for id in ids {
            let Some(at) = self.items.get(id).copied() else { continue };
            if self.finds.contains(id) && far(at, self.feet) <= 6.0 && self.taken.insert(*id) {
                self.news(What::Secret { kind: Secret::Item, at: block_of(at) });
            }
        }
        self.near.retain(|n| !ids.contains(&n.id));
        self.settle(host);
    }
    /// A packet whose body tells what no list of the game does.
    pub fn packet(&mut self, host: &dyn ClientHost, name: &str, body: &[u8]) {
        if name == "set_equipment" {
            crate::gear::read(self, host, name, body);
        }
        match name {
            "add_entity" => self.shown.extend(wire::Body(body).id()),
            "remove_entities" => wire::goes(body).iter().for_each(|id| {
                self.shown.remove(id);
            }),
            _ => {}
        }
        match name {
            "set_player_team" => {
                if let Some((team, line)) = wire::team(body) {
                    self.row(&line);
                    self.rows.insert(team, plain(&line));
                }
                return;
            }
            "open_screen" => {
                let mut body = wire::Body(body);
                (body.varint(), body.varint());
                self.menu = body.chat().map(|t| plain(&t)).unwrap_or_default();
            }
            "container_close" => self.menu.clear(),
            _ if !self.dungeon => return,
            "map_item_data" => {
                if let Some((id, pins)) = wire::map(body) {
                    self.map = self.map.or(Some(id));
                    self.map_due |= self.map == Some(id);
                    if self.map == Some(id) && pins.is_some() {
                        self.pins = pins;
                    }
                }
            }
            "boss_event" => {
                if let Some((id, name, progress)) = wire::bar(body) {
                    if name.is_none() && progress.is_none() {
                        self.bars.remove(&id);
                    } else {
                        let bar = self.bars.entry(id).or_default();
                        bar.0 = name.map(|n| plain(&n)).unwrap_or(std::mem::take(&mut bar.0));
                        bar.1 = progress.unwrap_or(bar.1);
                        let (name, progress) = bar.clone();
                        self.news(What::BossBar { name, progress });
                        self.settle(host);
                    }
                }
            }
            "sound" => {
                if let Some((name, at, volume, pitch)) = wire::sound(body).filter(|s| !s.0.starts_with("minecraft:")) {
                    self.news(What::Sound { name, at, volume, pitch });
                    self.settle(host);
                }
            }
            "set_entity_data" if body.len() > 40 && !self.boss => {
                let mut body = wire::Body(body);
                let id = body.id();
                if FINDS.iter().any(|f| body.0.windows(f.len()).any(|w| w == f.as_bytes())) {
                    self.finds.extend(id);
                }
            }
            "take_item_entity" => {
                if let Some(id) = wire::Body(body).id() {
                    self.gone(host, &[id]);
                }
            }
            "remove_entities" => {
                let ids = wire::goes(body);
                self.gone(host, &ids);
            }
            "entity_event" => {
                if let Some((id, 3)) = wire::event(body) && self.floor > 5 && !self.boss && !self.run.mimic {
                    let child = self.near.iter().find(|n| n.id == id && n.kind == "zombie").and_then(|n| host.client_living_snapshot(n.entity)).is_some_and(|s| s.baby == Some(true));
                    if child {
                        self.run.mimic = true;
                        self.news(What::Mimic);
                        self.settle(host);
                    }
                }
            }
            _ => {}
        }
        for reads in crate::READS {
            reads(self, host, name, body);
        }
    }
    /// The player hits or uses what the crosshair is on.
    pub fn hits(&mut self, host: &dyn ClientHost) {
        if let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() {
            self.news(What::Hit(entity.id()));
            self.settle(host);
        }
    }
    pub fn changed(&mut self, host: &dyn ClientHost, at: Block, old: BlockState, new: BlockState) {
        let (old, new) = (block_name(host, old), block_name(host, new));
        self.news(What::Block { at, old, new });
        self.settle(host);
    }
}

/// The item in slot `n` of the open menu.
pub fn slot(host: &dyn ClientHost, n: usize) -> Option<ItemStack> {
    host.screen_menu()?.slot(host, n)?
}
