//! `serverDataSyncer`: block entities and entities asked from the server with the game's own tag queries
//! (`ServerDataSyncer`, `DataQueryHandlerPro`, `LimitedTaskRunner`). Everything is refused while the option is off,
//! in an own world and without permission level 2.
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mod_api::{Compound, Host, ItemStack, Tag};

use crate::flags::{number, on};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Of {
    Block([i32; 3]),
    Entity(i32),
}

/// What to do with an answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Then {
    /// `syncBlockEntityToWorld` and `syncEntityToWorld`
    World,
    /// A block of Tweakeroo's preview: `IDataSyncer.handleBlockEntityData`.
    Preview,
    /// The own player, for `EnderChestItemFetcher`.
    Ender,
    /// One of the selection's.
    Area(u32),
}

/// `SchematicUtilsMixin.syncEverything`
struct Area {
    id: u32,
    blocks: [usize; 2],
    entities: [usize; 2],
    shown: Instant,
    show: fn(Shown),
}
/// Its messages.
pub enum Shown {
    Progress([usize; 2], [usize; 2]),
    Synced(usize, usize),
}

#[derive(Default)]
struct Syncer {
    allowed: bool,
    dimension: String,
    /// `syncBlockEntityPos` and `syncedEntityId`: this tick's futures.
    asked: HashMap<Of, u32>,
    futures: HashMap<u32, Vec<Then>>,
    last: u32,
    queued: VecDeque<(u32, Of)>,
    executed: usize,
    cooldown: i64,
    /// Transaction to future; forgotten after 30 seconds.
    callbacks: HashMap<i32, (Instant, u32, Of)>,
    counter: i32,
    out: Vec<(i32, Of)>,
    inbox: Vec<(i32, Option<Compound>)>,
    /// What the server said of a block of that name, and of an entity.
    blocks: HashMap<[i32; 3], (String, Compound)>,
    entities: HashMap<i32, Compound>,
    ender: Option<(Instant, Option<Compound>)>,
    ender_asked: Option<Instant>,
    areas: Vec<Area>,
}
static SYNCER: Mutex<Option<Syncer>> = Mutex::new(None);

struct Held(MutexGuard<'static, Option<Syncer>>);
impl std::ops::Deref for Held {
    type Target = Syncer;
    fn deref(&self) -> &Syncer {
        self.0.as_ref().unwrap()
    }
}
impl std::ops::DerefMut for Held {
    fn deref_mut(&mut self) -> &mut Syncer {
        self.0.as_mut().unwrap()
    }
}
fn lock() -> Held {
    let mut g = SYNCER.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(Syncer::default);
    Held(g)
}

/// The game's side of it.
pub trait Native {
    fn send(&mut self, transaction: i32, of: Of);
    /// The name of the block there.
    fn block(&self, pos: [i32; 3]) -> String;
    /// `BlockEntity.loadWithComponents`
    fn load(&mut self, pos: [i32; 3], data: &Compound);
    /// The other half of a double chest whose chunk is there.
    fn other_half(&self, pos: [i32; 3]) -> Option<[i32; 3]>;
}

impl Syncer {
    /// `runTask`
    fn run(&mut self, future: u32, of: Of) -> bool {
        if self.executed >= number("serverDataSyncerQueryLimit") as usize {
            return false;
        }
        self.executed += 1;
        // `generateTransactionId`: far from the ids of the game's own queries, which count up from -1.
        let id = (-1i32 ^ i32::MIN).wrapping_add(self.counter);
        self.counter = (self.counter + 1) % (1 << 20);
        self.callbacks.insert(id, (Instant::now(), future, of));
        self.out.push((id, of));
        true
    }
    /// `fetchBlockEntity` and `fetchEntity`
    fn fetch(&mut self, of: Of, then: Then) -> bool {
        if !self.allowed {
            return false;
        }
        if let Some(f) = self.asked.get(&of) {
            let list = self.futures.entry(*f).or_default();
            if !list.contains(&then) {
                list.push(then);
            }
            return true;
        }
        self.last = self.last.wrapping_add(1);
        let f = self.last;
        self.asked.insert(of, f);
        self.futures.insert(f, vec![then]);
        if !self.run(f, of) {
            self.queued.push_back((f, of));
        }
        true
    }
    /// `tickTask`
    fn tick_tasks(&mut self) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        self.cooldown = number("serverDataSyncerQueryInterval") as i64 - 1;
        self.executed = 0;
        while let Some(&(f, of)) = self.queued.front() {
            if !self.run(f, of) {
                break;
            }
            self.queued.pop_front();
        }
    }
    fn area_done(&mut self, id: u32, of: Of) {
        let Some(a) = self.areas.iter_mut().find(|a| a.id == id) else { return };
        match of {
            Of::Block(_) => a.blocks[0] += 1,
            Of::Entity(_) => a.entities[0] += 1,
        }
        if a.shown.elapsed() > Duration::from_millis(500) {
            a.shown = Instant::now();
            (a.show)(Shown::Progress(a.blocks, a.entities));
        }
        if a.blocks[0] == a.blocks[1] && a.entities[0] == a.entities[1] {
            (a.show)(Shown::Synced(a.blocks[1], a.entities[1]));
            self.areas.retain(|a| a.id != id);
        }
    }
}

/// `ClientboundTagQueryPacket`; an answer nobody here asked for is left to the others.
pub fn receive(transaction: i32, tag: &Tag) {
    if !on("serverDataSyncer") {
        return;
    }
    let mut s = lock();
    if s.callbacks.contains_key(&transaction) {
        let data = if let Tag::Compound(c) = tag { Some(c.clone()) } else { None };
        s.inbox.push((transaction, data));
    }
}

/// Once a client tick. `allowed`: `hasEnoughPermission` on a server.
pub fn tick(n: &mut dyn Native, allowed: bool, dimension: &str) {
    let mut s = lock();
    s.allowed = allowed && on("serverDataSyncer");
    if s.dimension != dimension {
        // `onDimensionChanged`
        let allowed = s.allowed;
        *s = Syncer { allowed, dimension: dimension.to_string(), last: s.last, counter: s.counter, ..Syncer::default() };
    }
    if !s.allowed {
        s.blocks.clear();
        s.entities.clear();
        s.inbox.clear();
        return;
    }
    let mut previews = Vec::new();
    for (transaction, data) in std::mem::take(&mut s.inbox) {
        let Some((_, future, of)) = s.callbacks.remove(&transaction) else { continue };
        let thens = s.futures.remove(&future).unwrap_or_default();
        match (of, &data) {
            (Of::Block(pos), Some(data)) => {
                n.load(pos, data);
                s.blocks.insert(pos, (n.block(pos), data.clone()));
                if thens.contains(&Then::Preview) {
                    previews.push((pos, data.clone()));
                }
            }
            (Of::Entity(id), Some(data)) => {
                if thens.contains(&Then::Ender) {
                    s.ender = Some((Instant::now(), Some(data.clone())));
                }
                if thens.iter().any(|t| matches!(t, Then::World | Then::Area(_))) {
                    s.entities.insert(id, data.clone());
                }
            }
            _ => {}
        }
        for t in thens {
            if let Then::Area(id) = t {
                s.area_done(id, of);
            }
        }
    }
    s.callbacks.retain(|_, c| c.0.elapsed() < Duration::from_secs(30));
    // A block that is another by now has nothing of what was told.
    s.blocks.retain(|pos, (name, _)| n.block(*pos) == *name);
    let mut out = std::mem::take(&mut s.out);
    s.asked.clear();
    s.tick_tasks();
    out.append(&mut s.out);
    let halves = std::mem::take(&mut *HALVES.lock().unwrap_or_else(|e| e.into_inner()));
    for pos in halves {
        for pos in std::iter::once(pos).chain(n.other_half(pos)) {
            s.fetch(Of::Block(pos), Then::Preview);
        }
    }
    out.append(&mut s.out);
    drop(s);
    for (id, of) in out {
        n.send(id, of);
    }
    for (pos, data) in previews {
        crate::link::preview_data(pos, data);
    }
}

/// `syncBlockEntityToWorldAt`
pub fn sync_block(pos: [i32; 3]) {
    lock().fetch(Of::Block(pos), Then::World);
}
/// Blocks of `syncBlockInventory`, looked at on the next tick.
static HALVES: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());
pub fn sync_inventory(pos: [i32; 3]) {
    if on("serverDataSyncer") {
        let mut h = HALVES.lock().unwrap_or_else(|e| e.into_inner());
        if !h.contains(&pos) {
            h.push(pos);
        }
    }
}
/// What the server last told of the block there.
pub fn block(pos: [i32; 3]) -> Option<Compound> {
    lock().blocks.get(&pos).map(|b| b.1.clone())
}
pub fn entity(id: i32) -> Option<Compound> {
    lock().entities.get(&id).cloned()
}
pub fn allowed() -> bool {
    lock().allowed
}
/// `syncEverythingToWorld`
pub fn sync_area(blocks: Vec<[i32; 3]>, entities: Vec<i32>, show: fn(Shown)) {
    let mut s = lock();
    if blocks.is_empty() && entities.is_empty() {
        drop(s);
        return show(Shown::Synced(0, 0));
    }
    s.last = s.last.wrapping_add(1);
    let id = s.last;
    s.areas.push(Area { id, blocks: [0, blocks.len()], entities: [0, entities.len()], shown: Instant::now(), show });
    for of in blocks.into_iter().map(Of::Block).chain(entities.into_iter().map(Of::Entity)) {
        s.fetch(of, Then::Area(id));
    }
}

/// `EnderChestItemFetcherMixin`: the own ender chest, asked every quarter of a second and kept for five.
pub fn ender_chest(host: &dyn Host, me: i32) -> Option<Vec<(i32, ItemStack)>> {
    let mut s = lock();
    if !s.allowed {
        return None;
    }
    if s.ender.as_ref().is_some_and(|e| e.0.elapsed() > Duration::from_secs(5)) {
        s.ender = None;
    }
    if s.ender_asked.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
        s.ender_asked = Some(Instant::now());
        s.fetch(Of::Entity(me), Then::Ender);
        match &mut s.ender {
            Some(e) => e.0 = Instant::now(),
            None => s.ender = Some((Instant::now(), None)),
        }
    }
    let data = s.ender.as_ref()?.1.clone();
    drop(s);
    let Some(data) = data else { return Some(Vec::new()) };
    let Some(Tag::List(list)) = data.iter().find(|(k, _)| k.to_string_lossy() == "EnderItems").map(|(_, v)| v) else { return Some(Vec::new()) };
    Some(
        list.iter()
            .filter_map(|e| {
                let Tag::Compound(c) = e else { return None };
                let slot = c.iter().find(|(k, _)| k.to_string_lossy() == "Slot").and_then(|(_, v)| if let Tag::Byte(b) = v { Some(i32::from(*b as u8)) } else { None })?;
                Some((slot, ItemStack::from_nbt(host, c)?))
            })
            .collect(),
    )
}
