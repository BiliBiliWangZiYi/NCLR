//! What a server tells Tweakeroo (`entityDataSync`): Servux' channel (`ServuxTweaksHandler`, `ServuxTweaksPacket`) and
//! the vanilla tag query for operators (`entityDataSyncBackup`), kept as `EntityDataManager` and `EntityDataCache` do.
//! Nothing goes out on a channel the server has not announced. The bytes are MiniHUD's (`minihud/src/servux.rs`).
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Instant;

use mod_api::{Compound, Tag};

use crate::tools::field;

const CHANNEL: &str = "servux:tweaks";
const PROTOCOL: i32 = 2;
const MAX_FAILURES: u32 = 2;
/// `PacketSplitter.DEFAULT_MAX_RECEIVE_SIZE_S2C`
const MAX_WHOLE: usize = 16_777_216;
/// The game's own queries, MiniHUD's and Tweakeroo's share one counter in the Java; here each has its own range.
const FIRST_QUERY: i32 = 0x2000_0000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Block([i32; 3]),
    Entity(i32),
}
/// A packet for the server.
#[derive(Clone, PartialEq, Debug)]
pub enum Out {
    Payload(&'static str, Vec<u8>),
    Query(i32, Key),
}
/// `NetworkState`, as the message a player can switch on in MaLiLib.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Note {
    Connected,
    Disconnected,
    Mismatch(u32),
    Error(u32),
}
/// The settings the Java reads, once a tick.
#[derive(Clone, Default)]
pub struct Settings {
    pub on: bool,
    pub backup: bool,
    /// Seconds.
    pub refresh: f32,
    pub timeout: f32,
    pub rate: i32,
}

#[derive(Default)]
pub struct Sync {
    offered: bool,
    receiver: bool,
    connected: bool,
    errors: u32,
    mismatches: u32,
    locked: bool,
    asked: u64,
    out: Vec<Out>,
    pub notes: Vec<Note>,
    settings: Settings,
    /// When, and what is known.
    cache: HashMap<Key, (u64, Compound)>,
    requested: HashMap<Key, u64>,
    blocks: VecDeque<Key>,
    entities: VecDeque<Key>,
    transactions: HashMap<i32, Key>,
    transaction: i32,
    check_op: bool,
    op: bool,
    op_check: u64,
    /// `checkTweaksConfigs`: `stackingShulkers` and `stackingShulkersMax`.
    pub shulkers: (Option<bool>, Option<i32>),
}
static SYNC: LazyLock<Mutex<Sync>> = LazyLock::new(Mutex::default);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
pub fn sync() -> MutexGuard<'static, Sync> {
    SYNC.lock().unwrap_or_else(|e| e.into_inner())
}
/// Milliseconds, never 0.
pub fn now() -> u64 {
    START.elapsed().as_millis() as u64 + 1
}

// ---- the bytes

/// The packet's id and body.
pub fn packet(o: &Out) -> (&'static str, Vec<u8>) {
    let mut b = Vec::new();
    match o {
        Out::Payload(channel, data) => {
            varint(&mut b, channel.len() as i32);
            b.extend(channel.bytes());
            b.extend(data);
            ("minecraft:custom_payload", b)
        }
        Out::Query(id, Key::Block(p)) => {
            varint(&mut b, *id);
            b.extend(pack(*p).to_be_bytes());
            ("minecraft:block_entity_tag_query", b)
        }
        Out::Query(id, Key::Entity(e)) => {
            varint(&mut b, *id);
            varint(&mut b, *e);
            ("minecraft:entity_tag_query", b)
        }
    }
}

fn varint(out: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    while v & !0x7f != 0 {
        out.push((v & 0x7f | 0x80) as u8);
        v >>= 7;
    }
    out.push(v as u8);
}
fn read_varint(b: &mut &[u8]) -> Option<i32> {
    let mut v = 0u32;
    for i in 0..5 {
        let (first, rest) = b.split_first()?;
        *b = rest;
        v |= u32::from(first & 0x7f) << (7 * i);
        if first & 0x80 == 0 {
            return Some(v as i32);
        }
    }
    None
}
fn take<const N: usize>(b: &mut &[u8]) -> Option<[u8; N]> {
    let (a, rest) = b.split_first_chunk::<N>()?;
    *b = rest;
    Some(*a)
}
/// `BlockPos.asLong`
fn pack(p: [i32; 3]) -> i64 {
    (i64::from(p[0]) & 0x3ff_ffff) << 38 | (i64::from(p[2]) & 0x3ff_ffff) << 12 | i64::from(p[1]) & 0xfff
}
fn unpack(v: i64) -> [i32; 3] {
    [(v >> 38) as i32, (v << 52 >> 52) as i32, (v << 26 >> 38) as i32]
}
/// `FriendlyByteBuf.writeNbt`: the root has no name.
fn network(c: Tag) -> Vec<u8> {
    c.to_network_bytes().unwrap_or_else(|_| vec![0])
}
fn read_network(b: &[u8]) -> Option<Tag> {
    if b.first() == Some(&0) { Some(empty()) } else { Tag::from_network_bytes(b, None).ok().map(|t| t.0) }
}
fn empty() -> Tag {
    Tag::compound(Vec::<(&str, Tag)>::new())
}
/// `DataByteBufUtils.toByteBuf`: a length, then the gzipped compound with its (empty) name. An empty one is an end tag.
fn data(c: Tag) -> Vec<u8> {
    let plain = match &c {
        Tag::Compound(k) if k.iter().next().is_some() => [&[10, 0, 0], &network(c)[1..]].concat(),
        _ => vec![0],
    };
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let packed = e.write_all(&plain).and_then(|()| e.finish()).unwrap_or_default();
    [&(packed.len() as u32).to_be_bytes()[..], &packed].concat()
}
/// `DataByteBufUtils.fromByteBuf`
fn read_data(b: &mut &[u8]) -> Option<Tag> {
    let n = u32::from_be_bytes(take::<4>(b)?) as usize;
    let whole = b.get(..n)?;
    *b = &b[n..];
    let mut plain = Vec::new();
    if whole.starts_with(&[0x1f, 0x8b]) {
        // No more than a message may hold, whatever it claims.
        flate2::read::MultiGzDecoder::new(whole).take(MAX_WHOLE as u64 * 8).read_to_end(&mut plain).ok()?;
    } else {
        plain.extend(whole);
    }
    match plain.first()? {
        0 => Some(empty()),
        10 => {
            let name = usize::from(u16::from_be_bytes([*plain.get(1)?, *plain.get(2)?]));
            read_network(&[&[10], plain.get(3 + name..)?].concat())
        }
        _ => None,
    }
}
fn int(t: &Tag, key: &str) -> Option<i32> {
    match field(t, key)? {
        Tag::Int(v) => Some(*v),
        _ => None,
    }
}
fn flag(t: &Tag, key: &str) -> Option<bool> {
    match field(t, key)? {
        Tag::Byte(v) => Some(*v != 0),
        _ => None,
    }
}
fn text(t: &Tag, key: &str) -> Option<String> {
    match field(t, key)? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

impl Sync {
    fn failures(&self) -> u32 {
        self.errors + self.mismatches
    }
    /// `HANDLER.reset` with the manager's own part of it.
    fn reset(&mut self) {
        (self.connected, self.locked, self.errors, self.mismatches, self.asked) = (false, false, 0, 0, 0);
    }
    /// `encodeClientData`
    fn send(&mut self, kind: i32, body: &[u8]) {
        if !self.settings.on || self.failures() > MAX_FAILURES {
            return;
        }
        if self.offered {
            let mut b = Vec::with_capacity(body.len() + 1);
            varint(&mut b, kind);
            b.extend(body);
            self.out.push(Out::Payload(CHANNEL, b));
        } else {
            // `tickFailures`
            self.errors += 1;
            if self.failures() > MAX_FAILURES {
                self.locked = true;
                self.receiver(false);
                self.packet_failure();
            }
        }
    }
    /// `registerPlayReceiver` and its opposite. Fabric tells the server; here only one that has the channel itself.
    fn receiver(&mut self, on: bool) {
        if self.receiver != on && self.offered {
            self.receiver = on;
            self.out.push(Out::Payload(if on { "minecraft:register" } else { "minecraft:unregister" }, CHANNEL.into()));
        }
    }
    /// `onPacketFailure`
    fn packet_failure(&mut self) {
        self.connected = false;
        self.notes.extend((self.errors > 0).then_some(Note::Error(self.errors)));
        self.notes.extend((self.mismatches > 0).then_some(Note::Mismatch(self.mismatches)));
    }
    /// `reset(true)`
    pub fn logout(&mut self) {
        *self = Sync { settings: std::mem::take(&mut self.settings), ..Sync::default() };
    }
    /// `reset(false)`, on joining and on a new dimension.
    pub fn join(&mut self, now: u64) {
        self.commands(now);
        self.clear();
    }
    fn clear(&mut self) {
        self.cache.clear();
        self.requested.clear();
        self.blocks.clear();
        self.entities.clear();
        self.transactions.clear();
    }
    /// `resetOpCheck`: `ClientboundCommandsPacket`, the operator level may have changed.
    pub fn commands(&mut self, now: u64) {
        self.op = false;
        self.check_op = true;
        self.op_check = now;
    }

    /// `onClientTick`
    pub fn tick(&mut self, now: u64, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        if !self.settings.on {
            if self.connected {
                self.send(7, &data(empty()));
                self.connected = false;
                self.receiver(false);
                self.notes.push(Note::Disconnected);
            }
            self.locked = true;
            if !self.settings.backup {
                self.requested.clear();
                self.blocks.clear();
                self.entities.clear();
            }
        } else {
            if !old.on {
                // `onEntityDataSyncToggled`
                self.join(now);
                self.reset();
            }
            if !self.connected && !self.locked {
                if self.asked > 0 && now - self.asked > 4000 {
                    self.errors += 1;
                    self.locked = true;
                    self.notes.push(Note::Error(self.errors));
                } else {
                    self.receiver(true);
                    self.send(2, &network(Tag::compound(vec![("version", Tag::Int(PROTOCOL))])));
                    if self.asked == 0 {
                        self.asked = now;
                    }
                }
            }
        }
        let timeout = self.cache_timeout();
        self.cache.retain(|_, e| now - e.0 <= timeout);
        self.requested.retain(|_, at| now - *at <= timeout);
        for _ in 0..self.settings.rate {
            let next = [self.blocks.pop_front(), self.entities.pop_front()];
            if next == [None, None] {
                break;
            }
            for key in next.into_iter().flatten() {
                self.ask(key, now);
            }
        }
    }
    fn ask(&mut self, key: Key, now: u64) {
        if self.connected {
            match key {
                Key::Block(p) => self.send(3, &pack(p).to_be_bytes()),
                Key::Entity(id) => {
                    let mut b = Vec::new();
                    varint(&mut b, id);
                    self.send(4, &b);
                }
            }
        } else if self.use_query(now) && self.settings.backup {
            let id = FIRST_QUERY + self.transaction;
            self.transaction = (self.transaction + 1) % (1 << 20);
            self.transactions.insert(id, key);
            self.out.push(Out::Query(id, key));
        }
    }
    /// `shouldUseQuery`: a server is asked for a quarter of an hour, then only if it has answered.
    fn use_query(&mut self, now: u64) -> bool {
        if self.op {
            return true;
        }
        self.check_op &= now - self.op_check < 900_000;
        self.check_op
    }
    /// `getCacheTimeout`
    fn cache_timeout(&self) -> u64 {
        let modifier = match (self.connected, self.settings.backup && self.op) {
            (true, _) => 1.0,
            (_, true) => 5.0,
            _ => 10.0,
        };
        ((self.settings.timeout * modifier).clamp(1.0, 500.0) * 1000.0) as u64
    }
    pub fn take(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    /// `requestBlockEntity` and `requestEntity`: what is known of it; asks for it when that is old.
    pub fn get(&mut self, key: Key, now: u64) -> Option<Compound> {
        let refresh = ((self.settings.refresh.clamp(0.05, 1.0) * 1000.0) as u64).min(self.cache_timeout() / 2);
        let known = self.cache.get(&key);
        let fresh = known.is_some_and(|e| now - e.0 <= refresh) || self.requested.get(&key).is_some_and(|at| now - at <= refresh);
        let known = known.map(|e| e.1.clone());
        if !fresh && (self.settings.on || self.settings.backup) {
            self.requested.insert(key, now);
            match key {
                Key::Block(_) => self.blocks.push_back(key),
                Key::Entity(_) => self.entities.push_back(key),
            }
        }
        known
    }
    /// `refreshBlockEntityFromWorld` and `refreshEntityFromWorld`: the client's own; what was asked for still comes.
    pub fn keep(&mut self, key: Key, c: Compound, now: u64) {
        self.cache.insert(key, (now, c));
    }
    /// `handleBlockEntityData` and `handleEntityData`
    pub fn put(&mut self, key: Key, c: Compound, now: u64) {
        self.requested.remove(&key);
        self.cache.insert(key, (now, c));
    }
    fn answer(&mut self, key: Key, t: Tag, now: u64) {
        if let Tag::Compound(c) = t {
            self.put(key, c, now);
        }
    }
    /// `handleVanillaQueryNbt`
    pub fn query(&mut self, transaction: i32, t: &Tag, now: u64) {
        if self.check_op {
            self.op = true;
            self.check_op = false;
            self.op_check = now;
        }
        if let Some(key) = self.transactions.remove(&transaction) {
            self.answer(key, t.clone(), now);
        }
    }

    /// `receiveServuxMetadata`
    fn metadata(&mut self, t: &Tag) {
        self.shulkers = (flag(t, "stackingShulkers"), int(t, "stackingShulkersMax").map(|n| n.clamp(1, 99)));
        let version = int(t, "version").unwrap_or(-1);
        let servux = text(t, "servux").unwrap_or_else(|| "?".into());
        if version != PROTOCOL || !servux.starts_with("servux-fabric-") {
            log::warn!("tweaksDataChannel: Mis-matched protocol version! (Expected: {PROTOCOL} but got {version} running on: {servux})");
            if version >= PROTOCOL {
                self.send(7, &data(empty()));
            }
            self.mismatches += 1;
            self.locked = true;
            self.receiver(false);
            return self.packet_failure();
        }
        (self.connected, self.errors, self.mismatches) = (true, 0, 0);
        self.notes.push(Note::Connected);
    }

    /// A custom payload: Fabric's channel lists, and `decodeClientData`.
    pub fn receive(&mut self, channel: &str, mut b: &[u8], now: u64) {
        if let "minecraft:register" | "minecraft:unregister" = channel {
            if b.split(|c| *c == 0).any(|n| n == CHANNEL.as_bytes()) {
                let on = channel == "minecraft:register";
                if on && !self.offered && !self.connected {
                    // Announced after the first tries failed.
                    self.reset();
                }
                self.offered = on;
            }
            return;
        }
        if channel != CHANNEL || !self.receiver || !self.settings.on || self.failures() > MAX_FAILURES {
            return;
        }
        if self.decode(&mut b, now).is_none() {
            log::error!("{channel}: error reading packet");
        }
    }
    fn decode(&mut self, b: &mut &[u8], now: u64) -> Option<()> {
        match read_varint(b)? {
            1 => {
                let t = read_network(b)?;
                self.metadata(&t);
            }
            5 if self.connected => {
                let p = unpack(i64::from_be_bytes(take::<8>(b)?));
                let t = read_data(b)?;
                self.answer(Key::Block(p), t, now);
            }
            6 if self.connected => {
                let id = read_varint(b)?;
                let t = read_data(b)?;
                self.answer(Key::Entity(id), t, now);
            }
            5 | 6 => {}
            kind => log::warn!("{CHANNEL}: received unhandled packetType {kind} of size {} bytes.", b.len() + 2),
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
