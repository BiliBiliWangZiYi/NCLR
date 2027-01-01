//! Which chunks to look at, and looking at them. The game's thread tells the scanner which chunks came, with a cheap test of
//! which structures each could hold; the scanner's one background thread asks for the few chunks it needs, copies them, runs
//! the finders and lets them go again.
use super::scx_dimension::Dimension;
use super::scx_finder::{scan_chunk, FinderContext, FinderControl, FinderType};
use super::scx_finders::BUILDERS;
use super::scx_level::ChunkPos;
use super::scx_snapshot::{Chunk, Chunks, Window};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Pos = (i32, i32);

/// A block each kind of structure always has, which is rare elsewhere: a chunk without it cannot hold that structure's part.
pub const SIGNATURES: [(FinderType, &str); 11] = [
    (FinderType::BuriedTreasure, "chest"),
    (FinderType::Shipwreck, "chest"),
    (FinderType::DesertTemple, "blue_terracotta"),
    (FinderType::JungleTemple, "tripwire_hook"),
    (FinderType::SwampHut, "cauldron"),
    (FinderType::Igloo, "crafting_table"),
    (FinderType::Monument, "prismarine_bricks"),
    (FinderType::PillagerOutpost, "birch_planks"),
    (FinderType::TrialChambers, "vault"),
    (FinderType::Dungeon, "spawner"),
    (FinderType::EndCity, "purpur_pillar"),
];

/// The kinds a chunk may hold a part of, as bits: `1 << (kind as u32)`.
pub type Kinds = u32;

pub fn bit(t: FinderType) -> Kinds {
    1 << (t as u32)
}

const OWN: Kinds = 1 << FinderType::Shipwreck as u32 | 1 << FinderType::BuriedTreasure as u32 | 1 << FinderType::Dungeon as u32;

/// Which of the `OWN` kinds the copy of a chunk still allows, so the chunks round it are only copied for a real chance. Most
/// chests and spawners are a mineshaft's, a village's or a dungeon's.
fn probe(chunk: &Chunk) -> Kinds {
    let mut kinds = 0;
    let mut spawners = 0;
    for (i, _) in chunk.sections.iter().enumerate().filter(|(_, s)| s.may_hold(&["chest", "spawner"])) {
        for at in 0..4096 {
            let (x, y, z) = (at & 15, (chunk.min_section + i as i32) * 16 + (at >> 8), at >> 4 & 15);
            let name = |dx: i32, dy: i32, dz: i32| chunk.state(x + dx, y + dy, z + dz).map_or("air", |s| s.name);
            // A block beside the chunk is not known here, so it counts for the chance.
            let near = |dy: i32, is: &dyn Fn(&str) -> bool| (-1..=1).any(|dx| (-1..=1).any(|dz| !(0..16).contains(&(x + dx)) || !(0..16).contains(&(z + dz)) || is(name(dx, dy, dz))));
            match name(0, 0, 0) {
                "chest" => {
                    if x == 9 && z == 9 {
                        kinds |= bit(FinderType::BuriedTreasure);
                    }
                    if (-1..=2).any(|dy| near(dy, &|b| ["_stairs", "_trapdoor", "_planks", "_log", "_wood", "_slab", "_fence"].iter().any(|e| b.ends_with(e)))) {
                        kinds |= bit(FinderType::Shipwreck);
                    }
                }
                "spawner" => {
                    spawners += 1;
                    if near(-1, &|b| matches!(b, "cobblestone" | "mossy_cobblestone")) {
                        kinds |= bit(FinderType::Dungeon);
                    }
                }
                _ => {}
            }
        }
    }
    // The finder takes a chunk with one spawner only.
    if spawners == 1 { kinds } else { kinds & !bit(FinderType::Dungeon) }
}

/// How far, in chunks, a finder reads round the chunk it scans.
fn reach(kinds: Kinds) -> i32 {
    if kinds & !bit(FinderType::BuriedTreasure) == 0 {
        return 0;
    }
    // A trial chamber's end piece can start 18 blocks before its chunk, and a wreck is up to 28 long.
    if kinds & (bit(FinderType::Shipwreck) | bit(FinderType::TrialChambers)) != 0 { 2 } else { 1 }
}

/// The game can still finish a chunk of a world it hosts after it first shows, so what changed this soon after it came is
/// looked at once more, when it has had this long to settle. Those second looks come after all first ones.
const SETTLING: Duration = Duration::from_secs(8);

pub enum Message {
    /// A chunk came, or changed; what it may hold.
    Came(Pos, Kinds),
    Gone(Pos),
    /// The copy the scanner asked for; `None` when the chunk is not there any more.
    Copy(Pos, Option<Chunk>),
    /// The chunk the player is in: what is near it goes first.
    At(Pos),
}

struct Known {
    kinds: Kinds,
    first: Instant,
    scanned: bool,
    /// It changed after its first look, or a chunk beside it did: a second look is due.
    again: bool,
    second: bool,
}

/// What the scanner is told about a level when it starts on it.
pub struct Setup {
    pub dimension: Dimension,
    pub context: Arc<FinderContext>,
    pub control: Arc<FinderControl>,
    /// The kinds to look for, as bits; the settings change it while it runs.
    pub enabled: Arc<AtomicUsize>,
}

/// The chunks a scan of `pos` reads.
fn window(pos: Pos, reach: i32) -> impl Iterator<Item = Pos> {
    (-reach..=reach).flat_map(move |dz| (-reach..=reach).map(move |dx| (pos.0 + dx, pos.1 + dz)))
}

/// The scanner itself, without its thread: `step` does what can be done with what it has.
pub struct Scanner {
    setup: Setup,
    known: HashMap<Pos, Known>,
    chunks: Chunks,
    /// Copies of chunks that changed since: good enough for a first look, not for a second.
    stale: HashSet<Pos>,
    asked: HashSet<Pos>,
    at: Pos,
    pub scans: usize,
}

impl Scanner {
    pub fn new(setup: Setup) -> Scanner {
        Scanner { setup, known: HashMap::new(), chunks: Chunks::new(), stale: HashSet::new(), asked: HashSet::new(), at: (0, 0), scans: 0 }
    }

    pub fn take(&mut self, message: Message, now: Instant) {
        match message {
            Message::Came(pos, kinds) => match self.known.get_mut(&pos) {
                None => {
                    self.known.insert(pos, Known { kinds, first: now, scanned: false, again: false, second: false });
                }
                Some(k) => {
                    let new = kinds & !k.kinds != 0;
                    k.kinds |= kinds;
                    if !new && now.duration_since(k.first) > SETTLING {
                        return;
                    }
                    // A copy is only thrown away when it lacks something: chunks can change many times a second, and starting
                    // over each time would never end. The second look takes a new one.
                    if new {
                        self.chunks.remove(&pos);
                    } else if self.chunks.contains_key(&pos) {
                        self.stale.insert(pos);
                    }
                    for p in window(pos, 2) {
                        if let Some(k) = self.known.get_mut(&p) {
                            if new {
                                k.scanned = false;
                            } else if k.scanned && !k.second {
                                k.again = true;
                            }
                        }
                    }
                }
            },
            Message::Gone(pos) => {
                self.known.remove(&pos);
                self.chunks.remove(&pos);
                self.asked.remove(&pos);
            }
            Message::Copy(pos, chunk) => {
                self.asked.remove(&pos);
                if let (Some(chunk), true) = (chunk, self.known.contains_key(&pos)) {
                    self.chunks.insert(pos, Arc::new(chunk));
                    self.stale.remove(&pos);
                }
            }
            Message::At(pos) => self.at = pos,
        }
    }

    fn has(&self, pos: &Pos, second: bool) -> bool {
        self.chunks.contains_key(pos) && !(second && self.stale.contains(pos))
    }

    /// What a structure starting in `pos` could be, from what the chunks it can reach may hold.
    fn wanted(&self, pos: Pos) -> Kinds {
        let mut kinds = 0;
        for p in window(pos, 1) {
            let of = self.known.get(&p).map_or(0, |k| k.kinds);
            // These finders start from their block, so only the chunk it is in is worth a scan.
            kinds |= if p == pos { of } else { of & !OWN };
        }
        if self.setup.dimension == Dimension::End && pos.0.abs() <= 3 && pos.1.abs() <= 3 {
            kinds |= bit(FinderType::EndPillars);
        }
        kinds & self.setup.enabled.load(Ordering::Relaxed) as Kinds
    }

    /// Scans what is ready. Returns the chunks it needs a copy of, at most `limit`, and whether it has more to do.
    pub fn step(&mut self, now: Instant, limit: usize) -> (Vec<Pos>, bool) {
        let mut ready = Vec::new();
        // Whether it is a second look, how many copies are missing, where, and how far it reads.
        let mut waiting: Vec<(bool, usize, Pos, i32)> = Vec::new();
        let mut unsettled = false;
        let mut done = Vec::new();
        for (pos, k) in &self.known {
            if k.scanned && !k.again {
                continue;
            }
            let mut kinds = self.wanted(*pos);
            // Only when everything round it is there: a structure cut off by the edge would be missed for good.
            if !window(*pos, reach(kinds)).all(|p| self.known.contains_key(&p)) {
                continue;
            }
            if k.scanned && kinds != 0 && now.duration_since(k.first) < SETTLING {
                unsettled = true;
                continue;
            }
            if kinds & OWN != 0 {
                match self.chunks.get(pos).filter(|_| self.has(pos, k.scanned)) {
                    Some(chunk) => kinds &= probe(chunk) | !OWN,
                    None if kinds & !OWN == 0 => {
                        waiting.push((k.scanned, 1, *pos, 0));
                        continue;
                    }
                    None => {}
                }
            }
            if kinds == 0 {
                done.push(*pos);
                continue;
            }
            let reach = reach(kinds);
            let missing = window(*pos, reach).filter(|p| !self.has(p, k.scanned)).count();
            if missing == 0 { ready.push((*pos, kinds)) } else { waiting.push((k.scanned, missing, *pos, reach)) }
        }
        for pos in done {
            self.mark(pos);
        }
        ready.sort_unstable();
        for (pos, kinds) in &ready {
            let level = Window::new(self.setup.dimension, ChunkPos::new(pos.0, pos.1), &self.chunks);
            scan_chunk(&self.setup.context, &|t| kinds & bit(t) != 0, &level, ChunkPos::new(pos.0, pos.1), &self.setup.control, &BUILDERS);
            self.scans += 1;
            self.mark(*pos);
        }
        // The nearest first, in rings of two chunks, and of those the nearly complete ones, so few copies are held at a time.
        let ring = |p: Pos| (p.0 - self.at.0).abs().max((p.1 - self.at.1).abs()) / 2;
        waiting.sort_unstable_by_key(|(second, missing, pos, _)| (*second, ring(*pos), *missing, *pos));
        let mut asks = Vec::new();
        for (second, _, pos, reach) in &waiting {
            for p in window(*pos, *reach) {
                if asks.len() + self.asked.len() >= limit {
                    break;
                }
                if !self.has(&p, *second) && !self.asked.contains(&p) && !asks.contains(&p) {
                    asks.push(p);
                }
            }
        }
        self.asked.extend(asks.iter().copied());
        self.let_go(&waiting);
        (asks, unsettled || !waiting.is_empty())
    }

    fn mark(&mut self, pos: Pos) {
        if let Some(k) = self.known.get_mut(&pos) {
            k.second |= k.again;
            (k.scanned, k.again) = (true, false);
        }
    }

    /// Drops the copies nothing waits for. The End's middle is kept until its pillars were read.
    fn let_go(&mut self, waiting: &[(bool, usize, Pos, i32)]) {
        let mut needed: HashSet<Pos> = HashSet::new();
        for (_, _, pos, reach) in waiting {
            needed.extend(window(*pos, *reach));
        }
        let end = self.setup.dimension == Dimension::End;
        self.chunks.retain(|p, _| needed.contains(p) || end && p.0.abs() <= 4 && p.1.abs() <= 4);
        self.stale.retain(|p| self.chunks.contains_key(p));
    }

    /// How many chunks are held, and their size.
    pub fn held(&self) -> (usize, usize) {
        (self.chunks.len(), self.chunks.values().map(|c| c.bytes()).sum())
    }
}

/// The scanner on its thread. Dropping it ends the thread.
pub struct ScannerThread {
    sender: Sender<Message>,
    asks: Arc<Mutex<VecDeque<Pos>>>,
    pub scans: Arc<AtomicUsize>,
    pub held: Arc<AtomicUsize>,
}

/// How many copies may be on their way at once.
const ASK_LIMIT: usize = 32;

impl ScannerThread {
    pub fn start(setup: Setup) -> ScannerThread {
        let (sender, receiver) = channel();
        let asks: Arc<Mutex<VecDeque<Pos>>> = Arc::default();
        let (scans, held) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let shared = (asks.clone(), scans.clone(), held.clone());
        std::thread::spawn(move || {
            super::scx_threads::lower_priority();
            run(Scanner::new(setup), &receiver, &shared.0, &shared.1, &shared.2);
        });
        ScannerThread { sender, asks, scans, held }
    }

    pub fn send(&self, message: Message) {
        let _ = self.sender.send(message);
    }

    /// The next chunk the scanner waits for, the most wanted first.
    pub fn next_ask(&self) -> Option<Pos> {
        self.asks.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }
}

fn run(mut scanner: Scanner, receiver: &Receiver<Message>, asks: &Mutex<VecDeque<Pos>>, scans: &AtomicUsize, held: &AtomicUsize) {
    let mut more = false;
    loop {
        let first = if more {
            match receiver.recv_timeout(Duration::from_millis(250)) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match receiver.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        };
        let now = Instant::now();
        for m in first.into_iter().chain(receiver.try_iter()) {
            scanner.take(m, now);
        }
        let (wanted, again) = scanner.step(now, ASK_LIMIT);
        more = again;
        asks.lock().unwrap_or_else(|e| e.into_inner()).extend(wanted);
        scans.store(scanner.scans, Ordering::Relaxed);
        held.store(scanner.held().1, Ordering::Relaxed);
        // Chunks come many at a time; taking them in bunches keeps this from looking through all of them for each.
        std::thread::sleep(Duration::from_millis(20));
    }
}
