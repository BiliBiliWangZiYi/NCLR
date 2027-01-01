//! The rooms of a dungeon: which there are, where, how they are turned, and how far each is done.
//! After NoammAddons' scanner, whose table of rooms this reads.

use crate::json::Json;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::LazyLock;

pub type Block = [i32; 3];
pub type Point = [f64; 3];
/// Where the first room's middle is, and how far apart two are.
pub const START: i32 = -185;
pub const SIZE: i32 = 32;
const HALF: i32 = 15;
pub const SIDE: usize = 11;

/// How far a room is done, in the order of what can happen to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Green,
    Cleared,
    Discovered,
    Failed,
    Unopened,
    Undiscovered,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Blood,
    Fairy,
    Rare,
    Champion,
    Puzzle,
    Trap,
    Normal,
    Entrance,
}
impl Kind {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "BLOOD" => Self::Blood,
            "FAIRY" => Self::Fairy,
            "RARE" => Self::Rare,
            "CHAMPION" => Self::Champion,
            "PUZZLE" => Self::Puzzle,
            "TRAP" => Self::Trap,
            "NORMAL" => Self::Normal,
            "ENTRANCE" => Self::Entrance,
            _ => return None,
        })
    }
    fn of_colour(colour: u8) -> Option<Self> {
        Some(match colour {
            18 => Self::Blood,
            82 => Self::Fairy,
            34 => Self::Rare,
            74 => Self::Champion,
            66 => Self::Puzzle,
            62 => Self::Trap,
            63 | 85 => Self::Normal,
            30 => Self::Entrance,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    Blood,
    Wither,
    Normal,
    Entrance,
}
impl Door {
    fn of_colour(colour: u8) -> Option<Self> {
        Some(match colour {
            18 => Self::Blood,
            30 => Self::Entrance,
            119 => Self::Wither,
            74 | 82 | 66 | 62 | 85 | 63 => Self::Normal,
            _ => return None,
        })
    }
    fn of_block(name: &str) -> Self {
        match name {
            "red_terracotta" => Self::Blood,
            "coal_block" => Self::Wither,
            "infested_chiseled_stone_bricks" => Self::Entrance,
            _ => Self::Normal,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Unknown,
    L,
    One,
    Two,
    Three,
    Four,
    Square,
}
impl Shape {
    fn tiles(self) -> usize {
        match self {
            Self::Unknown => 0,
            Self::One => 1,
            Self::Two => 2,
            Self::L | Self::Three => 3,
            Self::Four | Self::Square => 4,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Secret {
    Key,
    Wither,
    Bat,
    Item,
    Chest,
    Lever,
}
const SECRETS: [(&str, Secret); 6] =
    [("redstoneKey", Secret::Key), ("wither", Secret::Wither), ("bat", Secret::Bat), ("item", Secret::Item), ("chest", Secret::Chest), ("lever", Secret::Lever)];

#[derive(Debug)]
pub struct Data {
    pub name: String,
    pub kind: Kind,
    pub shape: Shape,
    pub secrets: u32,
    pub crypts: u32,
    /// Where the secrets are, from the room's corner.
    pub spots: Vec<(Secret, Block)>,
}
struct Table {
    rooms: Vec<Data>,
    cores: HashMap<i32, usize>,
}
static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let json = Json::parse(include_str!("../assets/dungeon/data/rooms-modern.json")).expect("the table of rooms is sound");
    let whole = |json: &Json, key: &str| json.get(key).and_then(Json::number).unwrap_or(0.0) as i32;
    let mut table = Table { rooms: Vec::new(), cores: HashMap::new() };
    for room in json.items() {
        let text = |key: &str| room.get(key).and_then(Json::text).unwrap_or_default();
        let shape = match text("shape") {
            "L" => Shape::L,
            "1x1" => Shape::One,
            "1x2" => Shape::Two,
            "1x3" => Shape::Three,
            "1x4" => Shape::Four,
            "2x2" => Shape::Square,
            _ => Shape::Unknown,
        };
        let mut spots = Vec::new();
        if let Some(all) = room.get("secretCoords") {
            for (key, kind) in SECRETS {
                spots.extend(all.get(key).map_or(&[][..], Json::items).iter().map(|at| (kind, ["x", "y", "z"].map(|k| whole(at, k)))));
            }
        }
        for core in room.get("cores").map_or(&[][..], Json::items) {
            table.cores.insert(core.number().unwrap_or(0.0) as i32, table.rooms.len());
        }
        let kind = Kind::named(text("type")).unwrap_or(Kind::Normal);
        table.rooms.push(Data { name: text("name").to_owned(), kind, shape, secrets: whole(room, "secrets") as u32, crypts: whole(room, "crypts") as u32, spots });
    }
    table
});
pub fn by_name(name: &str) -> Option<&'static Data> {
    TABLE.rooms.iter().find(|r| r.name == name)
}
fn by_core(core: i32) -> Option<&'static Data> {
    TABLE.cores.get(&core).map(|n| &TABLE.rooms[*n])
}
/// The table is read ahead of the first dungeon.
pub fn prepare() {
    LazyLock::force(&TABLE);
}

/// The blocks of the world.
pub trait Blocks {
    /// The name of a block, without `minecraft:` or what it is like; none where nothing is loaded.
    fn name(&self, at: Block) -> Option<&'static str>;
    fn loaded(&self, x: i32, z: i32) -> bool;
}
/// Java's hash of a text.
fn hash(text: &str) -> i32 {
    text.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}
/// What a block counts for in the core of a room.
pub fn token(name: &str) -> i32 {
    let none = matches!(name, "chest" | "trapped_chest" | "piston_head" | "moving_piston" | "water" | "lava" | "fire" | "soul_fire") || name.ends_with("_planks");
    hash(&format!("minecraft:{}", if none { "air" } else { name }))
}
/// The number that says which room this column is the middle of.
pub fn core(blocks: &dyn Blocks, x: i32, z: i32) -> i32 {
    let (mut hash, mut last) = (1i32, ("", 0));
    for y in (12..=140).rev() {
        let name = blocks.name([x, y, z]).unwrap_or("air");
        if last.0 != name {
            last = (name, token(name));
        }
        hash = hash.wrapping_mul(31).wrapping_add(last.1);
    }
    hash
}
pub fn is_air(name: &str) -> bool {
    matches!(name, "air" | "cave_air" | "void_air")
}
pub fn roof(blocks: &dyn Blocks, x: i32, z: i32) -> Option<i32> {
    (1..=256).rev().find(|y| blocks.name([x, *y, z]).is_some_and(|n| !is_air(n) && n != "gold_block"))
}
pub fn turned([x, y, z]: Block, by: i32) -> Block {
    match by.rem_euclid(360) {
        90 => [z, y, -x],
        180 => [-x, y, -z],
        270 => [-z, y, x],
        _ => [x, y, z],
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    Room {
        /// Which of the rooms, when that is known.
        room: Option<usize>,
        kind: Kind,
        /// Whether it only joins two parts of a room.
        link: bool,
    },
    Door {
        door: Door,
        opened: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub is: Is,
    pub state: State,
}
#[derive(Clone, Debug)]
pub struct Room {
    pub data: &'static Data,
    /// The places it takes on the grid, links and all.
    pub tiles: Vec<usize>,
    /// The first of them, which says how far the room is done.
    pub main: usize,
    /// Its middle, in columns and rows.
    pub centre: [f32; 2],
    /// Its first corner, and how it is turned.
    pub corner: Option<Block>,
    pub turn: i32,
    pub found: u32,
    roof: Option<i32>,
    pub secrets: Vec<(Secret, Block)>,
}
impl Room {
    pub fn new(data: &'static Data, at: usize) -> Self {
        let centre = [(at % SIDE) as f32, (at / SIDE) as f32];
        Self { data, tiles: vec![at], main: at, centre, corner: None, turn: 0, found: 0, roof: None, secrets: Vec::new() }
    }
    pub fn add(&mut self, at: usize) {
        if !self.tiles.contains(&at) {
            self.tiles.push(at);
        }
        self.settle();
    }
    /// Its parts, without what links them.
    fn own(&self) -> impl Iterator<Item = usize> {
        self.tiles.iter().copied().filter(|t| t % SIDE % 2 == 0 && t / SIDE % 2 == 0)
    }
    fn settle(&mut self) {
        // The leftmost column first, then the top of it.
        self.main = self.tiles.iter().copied().min_by_key(|t| (t % SIDE, t / SIDE)).unwrap_or(self.main);
        let own: Vec<[usize; 2]> = self.own().map(|t| [t % SIDE, t / SIDE]).collect();
        if own.is_empty() {
            return;
        }
        let groups = |axis: usize| {
            let mut all: Vec<(usize, usize)> = Vec::new();
            for tile in &own {
                match all.iter_mut().find(|g| g.0 == tile[axis]) {
                    Some(group) => group.1 += 1,
                    None => all.push((tile[axis], 1)),
                }
            }
            all.sort_by_key(|g| std::cmp::Reverse(g.1));
            all
        };
        let (columns, rows) = (groups(0), groups(1));
        let middle = |all: &[(usize, usize)]| all.iter().map(|g| g.0).sum::<usize>() as f32 / all.len() as f32;
        self.centre = if rows.len() == 1 || rows[0].1 != rows[1].1 {
            [middle(&columns), rows[0].0 as f32]
        } else if columns.len() == 1 || columns[0].1 != columns[1].1 {
            [columns[0].0 as f32, middle(&rows)]
        } else {
            [(columns[0].0 + columns[1].0) as f32 / 2.0, (rows[0].0 + rows[1].0) as f32 / 2.0]
        };
    }
    /// How many parts wide and tall it is.
    pub fn span(&self) -> [usize; 2] {
        let edge = |axis: fn(usize) -> usize| {
            let (low, high) = self.own().map(axis).fold((SIDE, 0), |(low, high), n| (low.min(n), high.max(n)));
            high.saturating_sub(low) / 2 + 1
        };
        [edge(|t| t % SIDE), edge(|t| t / SIDE)]
    }
    /// A place given from its corner, in the world.
    pub fn real(&self, at: Block) -> Option<Block> {
        let [cx, _, cz] = self.corner?;
        let [x, y, z] = turned(at, 360 - self.turn);
        Some([x + cx, y, z + cz])
    }
    /// A place of the world, from its corner.
    pub fn relative(&self, [x, y, z]: Block) -> Option<Block> {
        let [cx, _, cz] = self.corner?;
        Some(turned([x - cx, y, z - cz], self.turn - 360))
    }
    fn turn_to(&mut self, n: usize, corner: Block) {
        self.corner = Some([corner[0], 0, corner[2]]);
        self.turn = n as i32 * 90;
        self.secrets = self.data.spots.iter().filter_map(|(kind, at)| Some((*kind, self.real(*at)?))).collect();
    }
    fn find_turn(&mut self, blocks: &dyn Blocks) -> bool {
        if self.corner.is_some() {
            return false;
        }
        let [mx, mz] = place(self.main);
        if self.data.kind == Kind::Fairy {
            self.turn_to(0, [mx - HALF, 0, mz - HALF]);
            return true;
        }
        let own: Vec<[i32; 2]> = self.own().map(place).collect();
        if own.len() < self.data.shape.tiles() || own.is_empty() {
            return false;
        }
        if self.roof.is_none() {
            self.roof = roof(blocks, mx, mz);
        }
        let Some(roof) = self.roof else { return false };
        let corners = |low: [i32; 2], high: [i32; 2]| [[low[0] - HALF, low[1] - HALF], [high[0] + HALF, low[1] - HALF], [high[0] + HALF, high[1] + HALF], [low[0] - HALF, high[1] + HALF]];
        let bent = self.data.shape == Shape::L;
        let sets = if bent {
            own.iter().map(|t| corners(*t, *t)).collect()
        } else {
            let least = |axis: usize| own.iter().map(|t| t[axis]).min().unwrap_or(0);
            let most = |axis: usize| own.iter().map(|t| t[axis]).max().unwrap_or(0);
            vec![corners([least(0), least(1)], [most(0), most(1)])]
        };
        for set in sets {
            for (n, [x, z]) in set.into_iter().enumerate() {
                if !blocks.loaded(x, z) {
                    if bent {
                        return false;
                    }
                    continue;
                }
                if blocks.name([x, roof, z]) == Some("blue_terracotta") {
                    self.turn_to(n, [x, 0, z]);
                    return true;
                }
            }
        }
        false
    }
}
/// The middle of a place of the grid, in the world.
pub fn place(at: usize) -> [i32; 2] {
    [START + (at % SIDE) as i32 * SIZE / 2, START + (at / SIDE) as i32 * SIZE / 2]
}
/// The room's place on the grid a point of the world is in.
pub fn place_of(at: Point) -> usize {
    let n = |v: f64| (((v - f64::from(START)) / f64::from(SIZE)).round() as i32 * 2).clamp(0, 10) as usize;
    n(at[2]) * SIDE + n(at[0])
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    State { room: usize, old: State, new: State },
    Turned(usize),
}
/// How the map in the last slot is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub corner: [i32; 2],
    pub room: i32,
    pub known: bool,
}
impl Default for Layout {
    fn default() -> Self {
        Self { corner: [5, 5], room: 16, known: false }
    }
}
impl Layout {
    fn times(self) -> f64 {
        f64::from(self.room + 4) / f64::from(SIZE)
    }
    /// The corner things are drawn from.
    pub fn from(self) -> [f32; 2] {
        self.corner.map(|n| if n == 5 { 6.0 } else { n as f32 })
    }
    pub fn on_map(self, at: Point) -> [f32; 2] {
        let from = self.from();
        [((at[0] - f64::from(START) + 15.0) * self.times()) as f32 + from[0], ((at[2] - f64::from(START) + 15.0) * self.times()) as f32 + from[1]]
    }
    pub fn in_world(self, [x, z]: [f32; 2]) -> Point {
        let back = |n: f32, corner: i32| (f64::from(n) - f64::from(corner)) / self.times() + f64::from(START - 15);
        [back(x, self.corner[0]), 0.0, back(z, self.corner[1])]
    }
    /// Finds the entrance on the map, which says how large its rooms are.
    fn find(&mut self, colours: &[u8], floor: u8) -> bool {
        let (mut from, mut long) = (0, 0);
        for (n, colour) in colours.iter().enumerate() {
            if *colour == 30 {
                if long == 0 {
                    from = n;
                }
                long += 1;
            } else if long >= 16 {
                break;
            } else {
                long = 0;
            }
        }
        if long != 16 && long != 18 {
            return false;
        }
        self.room = long;
        self.corner = match floor {
            0 => [22, 22],
            1 => [22, 11],
            2 | 3 => [11, 11],
            _ => [(from & 127) as i32 % (long + 4), (from >> 7) as i32 % (long + 4)],
        };
        self.known = true;
        true
    }
}

#[derive(Default)]
pub struct Grid {
    pub tiles: Vec<Option<Tile>>,
    pub rooms: Vec<Room>,
    pub layout: Layout,
    pub wither_doors: u32,
    pub special: Special,
    all_seen: bool,
    /// What the map showed last.
    shown: Vec<Option<Tile>>,
    /// The rooms on the way to the blood, in order.
    pub way: Vec<usize>,
    /// The room before the fairy's, hers, and the one after.
    fairy: Option<[usize; 3]>,
    pub news: Vec<News>,
}
impl Grid {
    pub fn new() -> Self {
        Self { tiles: vec![None; SIDE * SIDE], ..Self::default() }
    }
    pub fn tile(&self, at: usize) -> Option<Tile> {
        self.tiles.get(at).copied().flatten()
    }
    /// The room at a point of the world.
    pub fn at(&self, at: Point) -> Option<usize> {
        match self.tile(place_of(at))?.is {
            Is::Room { room, .. } => room,
            Is::Door { .. } => None,
        }
    }
    pub fn named(&self, name: &str) -> Option<&Room> {
        self.rooms.iter().find(|r| r.data.name == name)
    }
    pub fn state(&self, room: &Room) -> State {
        self.tile(room.main).map_or(State::Undiscovered, |t| t.state)
    }
    pub fn set_state(&mut self, at: usize, new: State) {
        let Some(tile) = self.tiles.get_mut(at).and_then(Option::as_mut) else { return };
        let old = std::mem::replace(&mut tile.state, new);
        if let Is::Room { room: Some(room), .. } = tile.is
            && old != new
            && self.rooms[room].main == at
        {
            if new == State::Green {
                self.rooms[room].found = self.rooms[room].data.secrets;
            }
            self.news.push(News::State { room, old, new });
        }
    }
    /// The two places a door joins.
    pub fn beside(at: usize) -> impl Iterator<Item = usize> {
        let (x, y) = (at % SIDE, at / SIDE);
        let across = y % 2 == 0;
        let low = if across { (x > 0).then(|| at - 1) } else { Some(at - SIDE) };
        let high = if across { (x < 10).then_some(at + 1) } else { (y < 10).then_some(at + SIDE) };
        low.into_iter().chain(high)
    }
    pub fn rooms_beside(&self, at: usize) -> impl Iterator<Item = (Tile, Kind, Option<usize>)> {
        Self::beside(at).filter_map(|n| match self.tile(n)? {
            tile @ Tile { is: Is::Room { kind, room, .. }, .. } => Some((tile, kind, room)),
            _ => None,
        })
    }
    pub fn join(&mut self, data: &'static Data, at: usize) -> usize {
        match self.rooms.iter().position(|r| std::ptr::eq(r.data, data)) {
            Some(n) => {
                self.rooms[n].add(at);
                n
            }
            None => {
                self.rooms.push(Room::new(data, at));
                self.rooms.len() - 1
            }
        }
    }
    pub fn put(&mut self, at: usize, tile: Tile) {
        // A place seen anew keeps what is known of it.
        let state = match (self.tile(at), tile.is) {
            (Some(Tile { is: Is::Room { room, .. }, state }), Is::Room { room: new, .. }) if room == new && room.is_some() => state,
            (Some(Tile { is: Is::Door { .. }, state }), Is::Door { .. }) => state,
            _ => tile.state,
        };
        self.tiles[at] = Some(Tile { state, ..tile });
    }
    /// Looks at the places not known yet.
    pub fn scan(&mut self, blocks: &dyn Blocks) {
        if !self.all_seen {
            let (mut all, mut changed) = (true, false);
            for x in 0..SIDE {
                for y in 0..SIDE {
                    let at = y * SIDE + x;
                    let [wx, wz] = place(at);
                    if !blocks.loaded(wx, wz) {
                        all = false;
                        continue;
                    }
                    let known = match self.tile(at).map(|t| t.is) {
                        None => false,
                        Some(Is::Room { room, .. }) => room.is_some(),
                        Some(Is::Door { .. }) => true,
                    };
                    if !known
                        && let Some(roof) = roof(blocks, wx, wz)
                        && let Some(is) = self.look(blocks, at, roof)
                    {
                        self.put(at, Tile { is, state: State::Undiscovered });
                        changed = true;
                    }
                }
            }
            self.all_seen = all;
            if changed {
                self.follow_map(blocks);
                self.find_way();
            }
        }
        for n in 0..self.rooms.len() {
            if self.rooms[n].find_turn(blocks) {
                self.news.push(News::Turned(n));
            }
        }
    }
    fn look(&mut self, blocks: &dyn Blocks, at: usize, roof: i32) -> Option<Is> {
        let [wx, wz] = place(at);
        match (at % SIDE % 2, at / SIDE % 2) {
            (0, 0) => {
                let data = by_core(core(blocks, wx, wz))?;
                Some(Is::Room { room: Some(self.join(data, at)), kind: data.kind, link: false })
            }
            // The middle of four that are one room.
            (1, 1) => self.linked(at, at - 1 - SIDE),
            _ if matches!(roof, 73 | 74 | 81 | 82) => Some(Is::Door { door: Door::of_block(blocks.name([wx, 69, wz]).unwrap_or("air")), opened: false }),
            (odd, _) => {
                let from = if odd == 1 { at - 1 } else { at - SIDE };
                match self.tile(from)?.is {
                    Is::Room { kind: Kind::Entrance, .. } => Some(Is::Door { door: Door::Entrance, opened: false }),
                    _ => self.linked(at, from),
                }
            }
        }
    }
    fn linked(&mut self, at: usize, from: usize) -> Option<Is> {
        let Is::Room { room: Some(room), kind, .. } = self.tile(from)?.is else { return None };
        self.rooms[room].add(at);
        Some(Is::Room { room: Some(room), kind, link: true })
    }
    /// Reads the map the player holds: `colours` are its 128 by 128 pixels.
    pub fn read_map(&mut self, colours: &[u8], floor: u8) -> bool {
        if colours.len() < 128 * 128 || !self.layout.known && !self.layout.find(colours, floor) {
            return false;
        }
        let half = self.layout.room / 2;
        let from = self.layout.corner.map(|n| n + half);
        let pixel = |x: i32, y: i32| if (0..128).contains(&x) && (0..128).contains(&y) { colours[(y * 128 + x) as usize] } else { 0 };
        let look = |at: usize| {
            let (x, y) = ((at % SIDE) as i32, (at / SIDE) as i32);
            let [mx, my] = [from[0] + x * (half + 2), from[1] + y * (half + 2)];
            let middle = pixel(mx, my);
            if middle == 0 {
                return None;
            }
            if x % 2 == 0 && y % 2 == 0 {
                let kind = Kind::of_colour(pixel(mx - half, my - half))?;
                let state = match (middle, kind) {
                    (18, Kind::Blood) => State::Discovered,
                    (18, Kind::Puzzle) => State::Failed,
                    (18, _) => State::Undiscovered,
                    (30, Kind::Entrance) => State::Discovered,
                    (30, _) => State::Green,
                    (34, _) => State::Cleared,
                    (85 | 119, _) => State::Unopened,
                    _ => State::Discovered,
                };
                return Some(Tile { is: Is::Room { room: None, kind, link: false }, state });
            }
            let side = if y % 2 == 1 { pixel(mx - 4, my) } else { pixel(mx, my - 4) };
            if side == 0 {
                let state = if middle == 85 { State::Unopened } else { State::Discovered };
                return Some(Tile { is: Is::Door { door: Door::of_colour(middle)?, opened: false }, state });
            }
            Some(Tile { is: Is::Room { room: None, kind: Kind::of_colour(side)?, link: true }, state: State::Discovered })
        };
        self.shown = (0..SIDE * SIDE).map(look).collect();
        true
    }
    /// The known room a part shown on the map belongs to, through those beside it.
    fn joined(&self, at: usize) -> Option<usize> {
        let shown = |n: usize| matches!(self.shown.get(n).copied().flatten().map(|t| t.is), Some(Is::Room { .. }));
        let (mut seen, mut queue) = (HashSet::from([at]), VecDeque::from([at]));
        while let Some(now) = queue.pop_front() {
            if let Some(Tile { is: Is::Room { room: Some(room), .. }, .. }) = self.tile(now) {
                return Some(room);
            }
            let (x, y) = (now % SIDE, now / SIDE);
            let next = [(x > 0).then(|| now - 1), (x < 10).then_some(now + 1), (y > 0).then(|| now - SIDE), (y < 10).then_some(now + SIDE)];
            for n in next.into_iter().flatten().filter(|n| shown(*n)) {
                if seen.insert(n) {
                    queue.push_back(n);
                }
            }
        }
        None
    }
    /// Takes what the map showed into what is known.
    pub fn follow_map(&mut self, blocks: &dyn Blocks) {
        if self.shown.is_empty() {
            return;
        }
        let mut changed = false;
        for at in 0..SIDE * SIDE {
            let Some(new) = self.shown[at] else { continue };
            let Some(old) = self.tile(at) else {
                let mut new = new;
                if let Is::Room { kind, link, .. } = new.is
                    && let Some(room) = self.joined(at)
                {
                    self.rooms[room].add(at);
                    new.is = Is::Room { room: Some(room), kind, link };
                }
                self.put(at, new);
                changed = true;
                continue;
            };
            let puzzle = matches!((new.is, old.is), (Is::Room { kind: Kind::Puzzle, .. }, Is::Room { .. }));
            if new.state < old.state || puzzle {
                self.set_state(at, new.state);
            }
            let Is::Door { mut door, mut opened } = old.is else { continue };
            let shown = match new.is {
                Is::Door { door, .. } => Some(door),
                Is::Room { .. } => None,
            };
            if shown == Some(Door::Wither) {
                (door, opened) = (Door::Wither, false);
            } else if door != Door::Normal && !opened {
                let [x, z] = place(at);
                if blocks.loaded(x, z) {
                    opened = blocks.name([x, 69, z]).is_some_and(|n| is_air(n) || n == "barrier");
                } else if shown.is_some() && new.state == State::Discovered {
                    let blood = self.tiles.iter().flatten().find(|t| matches!(t.is, Is::Room { kind: Kind::Blood, .. }));
                    opened = door != Door::Blood || blood.is_some_and(|b| b.state != State::Unopened);
                }
            }
            if let Some(tile) = &mut self.tiles[at] {
                tile.is = Is::Door { door, opened };
            }
        }
        if changed {
            self.find_way();
        }
        self.count_doors();
    }
    fn doors(&self) -> impl Iterator<Item = (usize, Door)> {
        (0..SIDE * SIDE).filter_map(|at| match self.tile(at)?.is {
            Is::Door { door, .. } => Some((at, door)),
            Is::Room { .. } => None,
        })
    }
    fn count_doors(&mut self) {
        let fairy = self.rooms.iter().filter(|r| r.data.kind == Kind::Fairy).count();
        let doors = self.doors().filter(|(at, door)| *door == Door::Wither && self.rooms_beside(*at).all(|r| r.1 != Kind::Fairy)).count();
        self.wither_doors = (doors + fairy) as u32;
    }
    /// The two rooms a door joins.
    pub fn joins(&self, door: usize) -> Option<[usize; 2]> {
        let mut rooms = self.rooms_beside(door).filter_map(|r| r.2);
        Some([rooms.next()?, rooms.next()?])
    }
    /// The way from the entrance to the blood.
    pub fn find_way(&mut self) {
        self.count_doors();
        (self.way, self.fairy) = (Vec::new(), None);
        let doors: Vec<[usize; 2]> = self.doors().filter_map(|(at, _)| self.joins(at)).filter(|r| r[0] != r[1]).collect();
        let Some(start) = self.rooms.iter().position(|r| r.data.kind == Kind::Entrance) else { return };
        let (mut before, mut queue) = (HashMap::from([(start, start)]), VecDeque::from([start]));
        while let Some(room) = queue.pop_front() {
            for [a, b] in &doors {
                let next = if *a == room {
                    *b
                } else if *b == room {
                    *a
                } else {
                    continue;
                };
                before.entry(next).or_insert_with(|| {
                    queue.push_back(next);
                    room
                });
            }
        }
        let Some(mut at) = before.keys().copied().find(|r| self.rooms[*r].data.kind == Kind::Blood) else { return };
        let mut way = vec![at];
        while at != start {
            at = before[&at];
            way.push(at);
        }
        way.reverse();
        if let Some(n) = way.iter().position(|r| self.rooms[*r].data.kind == Kind::Fairy)
            && n > 0
            && let Some(next) = way.get(n + 1)
        {
            self.fairy = Some([way[n - 1], way[n], *next]);
        }
        self.way = way;
    }
    /// Whether this door leads out of the fairy's room, or into it.
    pub fn fairy_door(&self, door: usize, out: bool) -> bool {
        let (Some([before, fairy, after]), Some([a, b])) = (self.fairy, self.joins(door)) else { return false };
        let other = if out { after } else { before };
        [a, b] == [fairy, other] || [b, a] == [fairy, other]
    }
    /// Whether the player, now in `now` and before in `last`, has the door out of the fairy's
    /// room to open next.
    pub fn next_fairy(&self, door: usize, now: Option<usize>, last: Option<usize>) -> bool {
        let Some([before, ..]) = self.fairy else { return false };
        now.is_some() && last.is_some() && self.fairy_door(door, true) && (now == Some(before) || last == Some(before))
    }
    pub fn follow_special(&mut self, floor: u8, puzzles: usize) {
        let mut special = std::mem::take(&mut self.special);
        special.follow(self, floor, puzzles);
        self.special = special;
    }
}

/// What rooms of one place not opened yet can be, from how the server lays them out.
/// After SpecialColumn of dtMap, by rice.who (BSD-3-Clause), as NoammAddons changed it.
#[derive(Default)]
pub struct Special {
    column: Option<usize>,
    wide: usize,
    tall: usize,
    trap: bool,
    puzzles: usize,
    sure: usize,
    known: HashSet<usize>,
    opened: HashMap<usize, Kind>,
}
impl Special {
    fn follow(&mut self, grid: &Grid, floor: u8, puzzles: usize) {
        let count = |start: i32| ((128 - start * 2 + 4) / (grid.layout.room + 4)).clamp(0, 6) as usize;
        (self.wide, self.tall) = (count(grid.layout.corner[0]), count(grid.layout.corner[1]));
        (self.trap, self.puzzles) = (floor >= 3, puzzles);
        let whole = self.wide == 6 && ((floor == 5 || floor == 6) && self.tall == 6 || floor == 4 && self.tall == 5);
        self.column = whole.then_some(5);
        let at = |x: usize, z: usize| z * 2 * SIDE + x * 2;
        let seen = |x: usize, z: usize| grid.tile(at(x, z)).is_some_and(|t| t.state != State::Undiscovered);
        for x in 0..self.wide {
            for z in 0..self.tall {
                let Some(Tile { is: Is::Room { kind, .. }, state }) = grid.tile(at(x, z)) else { continue };
                if matches!(kind, Kind::Blood | Kind::Entrance) || state == State::Undiscovered {
                    continue;
                }
                if state == State::Unopened {
                    let right = x + 1 == self.wide || Some(x + 1) == self.column || seen(x + 1, z);
                    let shut = right && (x == 0 || seen(x - 1, z)) && (z + 1 == self.tall || seen(x, z + 1)) && (z == 0 || seen(x, z - 1));
                    if Some(x) == self.column || shut {
                        self.known.insert(at(x, z));
                    }
                } else if matches!(kind, Kind::Champion | Kind::Trap | Kind::Puzzle) {
                    self.opened.insert(at(x, z), kind);
                }
            }
        }
        if self.known.len() == self.all() {
            self.sure = self.tall;
        } else if let Some(column) = self.column {
            let unsure = |z: &usize| {
                let n = at(column - 1, *z);
                let tile = grid.tile(n);
                let state = tile.map_or(State::Undiscovered, |t| t.state);
                let blood = matches!(tile.map(|t| t.is), Some(Is::Room { kind: Kind::Blood, .. }));
                !self.known.contains(&n) && (state == State::Undiscovered || state == State::Unopened && !blood)
            };
            self.sure = self.tall - (0..self.tall).filter(unsure).count();
        }
    }
    fn all(&self) -> usize {
        self.puzzles + if self.trap { 2 } else { 1 }
    }
    fn special(&self, at: usize) -> bool {
        self.column == Some(at % SIDE / 2)
    }
    pub fn guess(&self, grid: &Grid, at: usize) -> Option<Vec<Kind>> {
        use Kind::{Champion, Puzzle, Trap};
        if !self.known.contains(&at) || self.puzzles == 0 {
            return None;
        }
        let (x, y) = (at % SIDE, at / SIDE);
        let around = [(x > 0).then(|| at - 1), (x < 10).then_some(at + 1), (y > 0).then(|| at - SIDE), (y < 10).then_some(at + SIDE)];
        let door = |n: &usize| grid.tile(*n).is_some_and(|t| matches!(t.is, Is::Door { .. }) && t.state != State::Undiscovered);
        if around.into_iter().flatten().filter(door).count() != 1 {
            return None;
        }
        let mut column = self.known.iter().filter(|n| self.special(**n)).count();
        if self.column.is_some() && column == 0 {
            column = 1;
        }
        let has = |kind: Kind| self.opened.values().any(|k| *k == kind);
        let (trap, champion) = (!self.trap || has(Trap), has(Champion));
        let rest = self.known.len().saturating_sub(column);
        if self.special(at) {
            let size = self.tall - self.sure + column;
            let elsewhere = self.opened.iter().any(|(n, k)| *k == Trap && !self.special(*n));
            return Some(if size <= self.puzzles || rest >= 2 || elsewhere {
                vec![Puzzle]
            } else if size == self.puzzles + 1 || rest == 1 {
                vec![Trap, Puzzle]
            } else if champion {
                vec![Champion, Trap]
            } else {
                vec![Champion, Trap, Puzzle]
            });
        }
        let puzzles = column + self.opened.iter().filter(|(n, k)| **k == Puzzle && !self.special(**n)).count();
        Some(if puzzles == self.puzzles {
            match (trap, champion) {
                (true, _) => vec![Champion],
                (_, true) => vec![Trap],
                _ => vec![Champion, Trap],
            }
        } else if column == self.puzzles + 1 {
            vec![Champion]
        } else if trap && champion {
            vec![Puzzle]
        } else if self.opened.len() + 1 == self.all() {
            vec![if trap { Champion } else { Trap }]
        } else {
            [Some(Puzzle), (!trap).then_some(Trap), (!champion).then_some(Champion)].into_iter().flatten().collect()
        })
    }
}
