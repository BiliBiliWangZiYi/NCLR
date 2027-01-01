//! Legacy Listen-Together party wire layer (`dangomusic:party`), ported from upstream `party/`:
//! - `PartyNet` chunk framing (`id|index|count|body`, max 256 chunks, 30 s partial expiry, per-sender reassembly)
//! - `PartyRequest` room control requests (`read`/`write`/`accept`, `PartyRequest.kt` rules)
//! - `PartyEvent::fromSse` + `RoomMirror` (`PartyTransport.kt` / `RoomMirror.kt`)
//! - `PartyServer` in-memory room tree with `database.rules.json`-equivalent write checks & ETag CAS
//!
//! Upstream v1.9.6 note: `ListenParty.ENABLED` is `false` (upstream MineKUmusic replaced standalone
//! rooms with the server-managed `dangomusic:channel` Server Music channel). These types implement
//! the underlying protocol state machines faithfully and are unit-tested, and stay isolated from
//! `ServerMusic` playback control when `ListenParty` is inactive.

use std::collections::HashMap;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::music::model::Track;
use crate::music::party_codec::{read_party_track, write_party_track};
use crate::network::protocol::monotonic_ms;

pub const PARTY_CHANNEL: &str = "dangomusic:party";
pub const PARTY_PROTOCOL: i64 = 1;
const CHUNK: usize = 8000;

// ---------------------------------------------------------------------------
// PartyNet chunk framing and reassembly
// ---------------------------------------------------------------------------

pub fn frames(message: &str) -> Vec<String> {
    static NEXT_MSG_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT_MSG_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let chars: Vec<char> = message.chars().collect();
    let count = ((chars.len() + CHUNK - 1) / CHUNK).max(1);
    (0..count)
        .map(|i| {
            let start = i * CHUNK;
            let end = (start + CHUNK).min(chars.len());
            let body: String = chars[start..end].iter().collect();
            format!("{id}|{i}|{count}|{body}")
        })
        .collect()
}

#[derive(Default)]
struct Partial {
    parts: Vec<Option<String>>,
    got: usize,
    at_ms: u64,
}

#[derive(Default)]
pub struct PartyAssembler {
    partial: HashMap<String, Partial>,
}

impl PartyAssembler {
    pub fn new() -> Self {
        Self { partial: HashMap::new() }
    }

    pub fn clear(&mut self) {
        self.partial.clear();
    }

    pub fn forget(&mut self, sender: &str) {
        let prefix = format!("{sender}|");
        self.partial.retain(|k, _| !k.starts_with(&prefix));
    }

    pub fn accept(&mut self, sender: &str, frame: &str) -> Option<String> {
        self.accept_at(sender, frame, monotonic_ms())
    }

    pub fn accept_at(&mut self, sender: &str, frame: &str, now_ms: u64) -> Option<String> {
        let p1 = frame.find('|')?;
        if p1 == 0 {
            return None;
        }
        let p2 = frame[p1 + 1..].find('|')? + p1 + 1;
        if p2 <= p1 + 1 {
            return None;
        }
        let p3 = frame[p2 + 1..].find('|')? + p2 + 1;
        if p3 <= p2 + 1 {
            return None;
        }
        let id = &frame[..p1];
        let index: usize = frame[p1 + 1..p2].parse().ok()?;
        let count: usize = frame[p2 + 1..p3].parse().ok()?;
        if !(1..=256).contains(&count) || index >= count {
            return None;
        }
        let body = &frame[p3 + 1..];
        if count == 1 {
            return Some(body.to_owned());
        }
        let key = format!("{sender}|{id}");
        self.partial.retain(|_, p| now_ms.saturating_sub(p.at_ms) <= 30_000);
        if self.partial.len() >= 256 && !self.partial.contains_key(&key) {
            return None;
        }
        let p = self.partial.entry(key.clone()).or_insert_with(|| Partial {
            parts: vec![None; count],
            got: 0,
            at_ms: now_ms,
        });
        if p.parts.len() != count || p.parts[index].is_some() {
            return None;
        }
        p.parts[index] = Some(body.to_owned());
        p.got += 1;
        if p.got < count {
            return None;
        }
        let done = self.partial.remove(&key)?;
        let mut out = String::new();
        for part in done.parts {
            out.push_str(&part.unwrap_or_default());
        }
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// PartyRequest
// ---------------------------------------------------------------------------

pub const REQ_PLAY: &str = "play";
pub const REQ_NEXT: &str = "next";
pub const REQ_PREV: &str = "prev";
pub const REQ_PAUSE: &str = "pause";
pub const REQ_RESUME: &str = "resume";
pub const REQ_SEEK: &str = "seek";
pub const MAX_TRACKS: usize = 200;
pub const MAX_AGE_MS: i64 = 15_000;

const VALID_OPS: [&str; 6] = [REQ_PLAY, REQ_NEXT, REQ_PREV, REQ_PAUSE, REQ_RESUME, REQ_SEEK];

#[derive(Debug, Clone, PartialEq)]
pub struct PartyRequest {
    pub id: String,
    pub by: String,
    pub name: String,
    pub op: String,
    pub pos: i64,
    pub at: i64,
    pub track: Option<Track>,
    pub tracks: Vec<Track>,
}

impl PartyRequest {
    pub fn write(&self, server_timestamp: Value) -> Value {
        let mut map: Map<String, Value> = match &self.track {
            Some(t) => write_party_track(t).as_object().cloned().unwrap_or_default(),
            None => Map::new(),
        };
        map.insert("id".into(), Value::String(self.id.clone()));
        map.insert("by".into(), Value::String(self.by.clone()));
        map.insert("byName".into(), Value::String(self.name.clone()));
        map.insert("op".into(), Value::String(self.op.clone()));
        map.insert("pos".into(), Value::Number(self.pos.into()));
        map.insert("at".into(), server_timestamp);
        if !self.tracks.is_empty() {
            let arr: Vec<Value> = self.tracks.iter().take(MAX_TRACKS).map(write_party_track).collect();
            map.insert("tracks".into(), Value::String(Value::Array(arr).to_string()));
        }
        Value::Object(map)
    }

    pub fn read(obj: &Value) -> Option<Self> {
        let op = obj.get("op")?.as_str()?;
        if !VALID_OPS.contains(&op) {
            return None;
        }
        let id: String = obj.get("id")?.as_str()?.chars().take(64).collect();
        let track = if op == REQ_PLAY { Some(read_party_track(obj)?) } else { None };
        let by = obj.get("by")?.as_str()?.to_owned();
        let name: String = obj.get("byName").and_then(Value::as_str).unwrap_or("?").chars().take(64).collect();
        let pos = json_i64(obj.get("pos")).unwrap_or(0).max(0);
        let at = json_i64(obj.get("at")).unwrap_or(0);
        let tracks = if op == REQ_PLAY { read_tracks(obj) } else { Vec::new() };
        Some(Self { id, by, name, op: op.to_owned(), pos, at, track, tracks })
    }

    pub fn accept(&self, last_id: &str, host_uid: &str, members: &[String], member_control: bool, server_now: i64) -> bool {
        member_control
            && self.id != last_id
            && self.by != host_uid
            && members.iter().any(|m| m == &self.by)
            && server_now - self.at < MAX_AGE_MS
    }
}

fn read_tracks(obj: &Value) -> Vec<Track> {
    let Some(raw) = obj.get("tracks").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    arr.iter().take(MAX_TRACKS).filter_map(read_party_track).collect()
}

// ---------------------------------------------------------------------------
// PartyEvent (Firebase SSE) and RoomMirror
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyEventType {
    Put,
    Patch,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartyEvent {
    pub event_type: PartyEventType,
    pub path: String,
    pub data: Option<Value>,
}

impl PartyEvent {
    pub fn from_sse(event: &str, data: &str) -> Option<Self> {
        let event_type = match event {
            "put" => PartyEventType::Put,
            "patch" => PartyEventType::Patch,
            _ => return None,
        };
        let o: Value = serde_json::from_str(data).ok()?;
        let path = o.get("path")?.as_str()?.to_owned();
        let data = o.get("data").filter(|v| !v.is_null()).cloned();
        Some(Self { event_type, path, data })
    }
}

fn segments(path: &str) -> Vec<String> {
    path.split('/').filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// Functional update mirroring Firebase `set`/`patch` where empty parent objects are pruned.
pub fn tree_set(node: Option<&Value>, path: &[String], value: Option<Value>) -> Option<Value> {
    if path.is_empty() {
        return value;
    }
    let mut obj = match node.and_then(Value::as_object) {
        Some(m) => m.clone(),
        None => Map::new(),
    };
    let key = &path[0];
    let child = tree_set(obj.get(key), &path[1..], value);
    match child {
        Some(v) => {
            obj.insert(key.clone(), v);
        }
        None => {
            obj.remove(key);
        }
    }
    if obj.is_empty() { None } else { Some(Value::Object(obj)) }
}

pub fn tree_get<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    let mut node = root;
    for k in path {
        node = node.get(k)?;
    }
    Some(node)
}

#[derive(Default)]
pub struct RoomMirror {
    root: Option<Value>,
}

impl RoomMirror {
    pub fn apply(&mut self, event: &PartyEvent) {
        let base = segments(&event.path);
        match event.event_type {
            PartyEventType::Put => {
                self.root = tree_set(self.root.as_ref(), &base, event.data.clone());
            }
            PartyEventType::Patch => {
                let Some(obj) = event.data.as_ref().and_then(Value::as_object) else { return };
                for (k, v) in obj {
                    let mut full = base.clone();
                    full.extend(segments(k));
                    let val: Option<Value> = if v.is_null() { None } else { Some(v.clone()) };
                    self.root = tree_set(self.root.as_ref(), &full, val);
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.root = None;
    }

    pub fn read(&self) -> Option<&Value> {
        self.root.as_ref()
    }
}

// ---------------------------------------------------------------------------
// PartyServer (in-memory room tree, upstream PartyServer.kt rules)
// ---------------------------------------------------------------------------

const MAX_ROOM_CHARS: usize = 1_000_000;
const ROOM_ABANDONED_MS: i64 = 600_000;

#[derive(Clone, Debug)]
struct RoomListener {
    player: String,
    sub: i32,
    path: Vec<String>,
}

pub struct PartyServer {
    root: Value,
    listeners: Vec<RoomListener>,
}

impl Default for PartyServer {
    fn default() -> Self {
        Self::new()
    }
}

impl PartyServer {
    pub fn new() -> Self {
        Self { root: json!({}), listeners: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.root = json!({});
        self.listeners.clear();
    }

    fn read(&self, path: &[String]) -> Option<&Value> {
        tree_get(&self.root, path)
    }

    fn write(&mut self, path: &[String], value: Option<Value>) {
        self.root = tree_set(Some(&self.root), path, value).unwrap_or_else(|| json!({}));
    }

    fn resolve(value: Option<&Value>, now: i64) -> Option<Value> {
        let value = value?;
        if value.is_null() {
            return None;
        }
        if !value.is_object() {
            return Some(value.clone());
        }
        let obj = value.as_object()?;
        if obj.len() == 1 && obj.get(".sv").and_then(Value::as_str) == Some("timestamp") {
            return Some(json!(now));
        }
        let mut out = Map::new();
        for (k, v) in obj {
            if let Some(rv) = Self::resolve(Some(v), now) {
                out.insert(k.clone(), rv);
            }
        }
        if out.is_empty() { None } else { Some(Value::Object(out)) }
    }

    fn etag(value: Option<&Value>) -> String {
        let text = value.map(|v| v.to_string()).unwrap_or_else(|| "null".to_owned());
        let digest = Sha256::digest(text.as_bytes());
        digest[..12].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn can_write(&self, uid: &str, path: &[String], now: i64) -> bool {
        if path.len() < 2 || path[0] != "rooms" {
            return false;
        }
        let code = &path[1];
        if code.len() > 16 {
            return false;
        }
        let room = self.read(&["rooms".into(), code.clone()]).and_then(Value::as_object);
        let host = room.and_then(|r| r.get("host")).and_then(Value::as_str);
        let host_seen = host
            .and_then(|h| room?.get("members")?.get(h)?.get("lastSeen"))
            .and_then(json_i64_val)
            .unwrap_or(0);
        if room.is_none() || host == Some(uid) || now - host_seen > ROOM_ABANDONED_MS {
            return true;
        }
        if path.len() >= 4 && path[2] == "members" {
            return path[3] == uid;
        }
        if path.len() >= 3 && path[2] == "req" {
            let member = room.and_then(|r| r.get("members")).and_then(Value::as_object).map(|m| m.contains_key(uid)).unwrap_or(false);
            let control = room.and_then(|r| r.get("memberControl")).and_then(Value::as_bool).unwrap_or(false);
            return member && control;
        }
        false
    }

    fn valid(&self, uid: &str, code: &str, before: Option<&Value>) -> bool {
        let Some(room) = self.read(&["rooms".into(), code.to_owned()]).and_then(Value::as_object) else {
            return true;
        };
        if Value::Object(room.clone()).to_string().len() > MAX_ROOM_CHARS {
            return false;
        }
        let Some(host) = room.get("host").and_then(Value::as_str) else { return false };
        let old_host = before.and_then(|b| b.get("host")).and_then(Value::as_str);
        host == uid || Some(host) == old_host
    }

    fn try_write(&mut self, uid: &str, path: &[String], now: i64, new_value: Option<Value>) -> bool {
        if !self.can_write(uid, path, now) {
            return false;
        }
        let code = path[1].clone();
        let before = self.read(&["rooms".into(), code.clone()]).cloned();
        self.write(path, new_value);
        if self.valid(uid, &code, before.as_ref()) {
            return true;
        }
        self.write(&["rooms".into(), code], before);
        false
    }

    fn affected(&self, path: &[String]) -> Vec<RoomListener> {
        self.listeners
            .iter()
            .filter(|l| {
                let n = l.path.len().min(path.len());
                l.path[..n] == path[..n]
            })
            .cloned()
            .collect()
    }

    fn push_to(&self, targets: &[RoomListener], out: &mut Vec<(String, Value)>) {
        for l in targets {
            let data = self.read(&l.path).cloned().unwrap_or(Value::Null);
            out.push((l.player.clone(), json!({ "ev": l.sub, "data": data })));
        }
    }

    pub fn handle(&mut self, player: &str, msg: &Value, now: i64) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        let Some(id) = json_i64(msg.get("id")) else { return out };
        let Some(op) = msg.get("op").and_then(Value::as_str) else { return out };
        let path = segments(msg.get("path").and_then(Value::as_str).unwrap_or(""));
        let mut reply = json!({ "re": id, "status": 200 });
        let mut changed: Vec<Vec<String>> = Vec::new();
        match op {
            "hello" => {
                reply["protocol"] = json!(PARTY_PROTOCOL);
                reply["uid"] = json!(player);
                reply["now"] = json!(now);
            }
            "time" => {
                reply["now"] = json!(now);
            }
            "get" => {
                let v = self.read(&path).cloned().unwrap_or(Value::Null);
                reply["value"] = v;
                reply["etag"] = json!(Self::etag(self.read(&path)));
            }
            "put" | "putIf" => {
                let value = Self::resolve(msg.get("value"), now);
                if op == "putIf" && msg.get("etag").and_then(Value::as_str) != Some(Self::etag(self.read(&path)).as_str()) {
                    reply["status"] = json!(412);
                } else if self.try_write(player, &path, now, value.clone()) {
                    reply["value"] = value.unwrap_or(Value::Null);
                    changed.push(path.clone());
                } else {
                    reply["status"] = json!(403);
                }
            }
            "patch" => {
                if let Some(data) = msg.get("value").and_then(Value::as_object) {
                    let targets: Vec<(Vec<String>, Option<Value>)> = data
                        .iter()
                        .map(|(k, v)| {
                            let mut p = path.clone();
                            p.extend(segments(k));
                            (p, Self::resolve(Some(v), now))
                        })
                        .collect();
                    let all_ok = targets.iter().all(|(p, _)| self.can_write(player, p, now));
                    // Apply via rollback-protected snapshot of room.
                    let code = path.get(1).cloned().unwrap_or_default();
                    let before = self.read(&["rooms".into(), code.clone()]).cloned();
                    if all_ok && self.can_write(player, &path, now) {
                        for (p, v) in &targets {
                            self.write(p, v.clone());
                        }
                        if self.valid(player, &code, before.as_ref()) {
                            reply["value"] = msg.get("value").cloned().unwrap_or(Value::Null);
                            changed.push(path.clone());
                        } else {
                            self.write(&["rooms".into(), code], before);
                            reply["status"] = json!(403);
                        }
                    } else {
                        reply["status"] = json!(403);
                    }
                } else {
                    reply["status"] = json!(400);
                }
            }
            "delete" => {
                if self.try_write(player, &path, now, None) {
                    changed.push(path.clone());
                } else {
                    reply["status"] = json!(403);
                }
            }
            "listen" => {
                let sub = json_i64(msg.get("sub")).unwrap_or(0) as i32;
                self.listeners.retain(|l| !(l.player == player && l.sub == sub));
                self.listeners.push(RoomListener { player: player.to_owned(), sub, path: path.clone() });
            }
            "unlisten" => {
                let sub = json_i64(msg.get("sub")).unwrap_or(0) as i32;
                self.listeners.retain(|l| !(l.player == player && l.sub == sub));
            }
            _ => reply["status"] = json!(400),
        }
        out.push((player.to_owned(), reply));
        if op == "listen" {
            let sub = json_i64(msg.get("sub")).unwrap_or(0) as i32;
            let mine: Vec<RoomListener> = self.listeners.iter().filter(|l| l.player == player && l.sub == sub).cloned().collect();
            self.push_to(&mine, &mut out);
        }
        for p in &changed {
            let targets = self.affected(p);
            self.push_to(&targets, &mut out);
        }
        out
    }

    pub fn player_left(&mut self, player: &str) -> Vec<(String, Value)> {
        self.listeners.retain(|l| l.player != player);
        let mut changed = Vec::new();
        if let Some(rooms) = self.root.get("rooms").and_then(Value::as_object).cloned() {
            for (code, v) in rooms {
                if v.get("host").and_then(Value::as_str) == Some(player) {
                    let p = vec!["rooms".into(), code.clone()];
                    self.write(&p, None);
                    changed.push(p);
                } else if v.get("members").and_then(Value::as_object).is_some_and(|m| m.contains_key(player)) {
                    let p = vec!["rooms".into(), code.clone(), "members".into(), player.to_owned()];
                    self.write(&p, None);
                    changed.push(p);
                }
            }
        }
        let mut out = Vec::new();
        for p in &changed {
            let targets = self.affected(p);
            self.push_to(&targets, &mut out);
        }
        out
    }
}

fn json_i64(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.parse::<i64>().ok(),
        _ => None,
    }
}

fn json_i64_val(v: &Value) -> Option<i64> {
    json_i64(Some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_net_chunk_roundtrip_duplicates_expiry_and_sender_isolation() {
        let mut asm = PartyAssembler::new();
        let long_text = "房间消息🎵".repeat(6000);
        let fs = frames(&long_text);
        assert!(fs.len() > 1);
        for f in &fs[..fs.len() - 1] {
            assert!(asm.accept("p1", f).is_none());
        }
        // Duplicate part must not double-count.
        assert!(asm.accept("p1", &fs[0]).is_none());
        assert_eq!(asm.accept("p1", &fs[fs.len() - 1]), Some(long_text.clone()));
        // Same id from different sender doesn't mix with expired partial.
        let mut asm2 = PartyAssembler::new();
        assert!(asm2.accept_at("alice", "7|0|2|hello-", 1_000).is_none());
        assert!(asm2.accept_at("bob", "7|1|2|WORLD", 1_001).is_none());
        assert_eq!(asm2.accept_at("alice", "7|1|2|WORLD", 1_002), Some("hello-WORLD".into()));
        assert!(asm2.accept_at("bad", "7|2|2|x", 1_003).is_none());
        assert!(asm2.accept_at("bad", "7|0|0|x", 1_004).is_none());
        assert!(asm2.accept_at("bad", "nonsense", 1_005).is_none());
        // 30s timeout drops partial
        let mut asm3 = PartyAssembler::new();
        assert!(asm3.accept_at("p", "1|0|2|A", 0).is_none());
        assert!(asm3.accept_at("p", "1|1|2|B", 31_000).is_none());
        assert_eq!(asm3.accept_at("p", "1|1|2|B", 31_001), None);
    }

    #[test]
    fn party_request_read_write_and_accept_rules() {
        let track = Track::new(101, "Song".into(), vec!["A".into()], 180_000, "https://c".into(), crate::music::model::MusicSource::Netease, "101".into(), "101".into(), "".into());
        let r = PartyRequest {
            id: "r1".into(), by: "member-1".into(), name: "M".into(), op: REQ_PLAY.to_owned(),
            pos: 1000, at: 10_000, track: Some(track), tracks: vec![],
        };
        let w = r.write(json!({ ".sv": "timestamp" }));
        let back = PartyRequest::read(&w).unwrap();
        assert_eq!(back.id, "r1");
        assert_eq!(back.track.as_ref().unwrap().id, 101);
        assert!(back.accept("", "host-0", &["member-1".into()], true, 12_000));
        assert!(!back.accept("", "host-0", &["member-1".into()], false, 12_000));
        assert!(!back.accept("r1", "host-0", &["member-1".into()], true, 12_000));
        assert!(!back.accept("", "host-0", &["other".into()], true, 12_000));
        assert!(!back.accept("", "host-0", &["member-1".into()], true, 10_000 + MAX_AGE_MS));
    }

    #[test]
    fn room_mirror_put_patch_and_empty_object_pruning() {
        let mut mirror = RoomMirror::default();
        mirror.apply(&PartyEvent::from_sse("put", "{\"path\":\"/\",\"data\":{\"rooms\":{\"D-ABC\":{\"host\":\"u1\",\"memberControl\":true}}}}").unwrap());
        mirror.apply(&PartyEvent::from_sse("patch", "{\"path\":\"/rooms/D-ABC\",\"data\":{\"members/u2/lastSeen\":12345}}").unwrap());
        assert_eq!(
            tree_get(mirror.read().unwrap(), &segments("/rooms/D-ABC/members/u2/lastSeen")).and_then(Value::as_i64),
            Some(12345)
        );
        mirror.apply(&PartyEvent { event_type: PartyEventType::Put, path: "/rooms".into(), data: None });
        assert!(mirror.read().is_none());
    }

    #[test]
    fn party_server_permissions_etag_cas_and_player_left_cleanup() {
        let mut server = PartyServer::new();
        let hello = server.handle("uid-host", &json!({"id":1,"op":"hello"}), 1000);
        assert_eq!(hello[0].1["status"], 200);
        assert_eq!(hello[0].1["protocol"], 1);

        // Create room as host
        let room = json!({
            "protocol": 3, "host": "uid-host", "hostName": "Host", "memberControl": true,
            "createdAt": 1000, "members": {"uid-host": {"name": "Host", "lastSeen": 1000}}
        });
        let created = server.handle("uid-host", &json!({"id":2,"op":"put","path":"rooms/D-ABC","value":room}), 2000);
        assert_eq!(created[0].1["status"], 200);

        // Member writes own member entry and req; non-member denied; listener pushed.
        let l = server.handle("uid-member", &json!({"id":3,"op":"listen","path":"rooms/D-ABC","sub":7}), 3000);
        assert!(l.iter().any(|(p, m)| p == "uid-member" && m.get("ev") == Some(&json!(7))));

        let m_add = server.handle("uid-member", &json!({"id":4,"op":"put","path":"rooms/D-ABC/members/uid-member","value":{"name":"M","lastSeen":4000}}), 4000);
        assert_eq!(m_add[0].1["status"], 200);
        let req_ok = server.handle("uid-member", &json!({"id":5,"op":"put","path":"rooms/D-ABC/req","value":{"id":"q1","by":"uid-member","byName":"M","op":"next","pos":0,"at":4000}}), 4100);
        assert_eq!(req_ok[0].1["status"], 200);

        // Outsider cannot overwrite room or req, and cannot spoof host field.
        let bad = server.handle("uid-outsider", &json!({"id":6,"op":"put","path":"rooms/D-ABC/state","value":{"pos":1}}), 4200);
        assert_eq!(bad[0].1["status"], 403);
        let spoof = server.handle("uid-member", &json!({"id":7,"op":"patch","path":"rooms/D-ABC","value":{"host":"uid-member"}}), 4300);
        assert_eq!(spoof[0].1["status"], 403);

        // ETag CAS: read etag, write with wrong etag -> 412, right etag -> 200.
        let got = server.handle("uid-member", &json!({"id":8,"op":"get","path":"rooms/D-ABC/req"}), 4400);
        let etag = got[0].1["etag"].as_str().unwrap().to_owned();
        let stale = server.handle("uid-member", &json!({"id":9,"op":"putIf","path":"rooms/D-ABC/req","etag":"deadbeef","value":{"id":"x","by":"uid-member","op":"prev"}}), 4500);
        assert_eq!(stale[0].1["status"], 412);
        let cas = server.handle("uid-member", &json!({"id":10,"op":"putIf","path":"rooms/D-ABC/req","etag":etag,"value":{"id":"q2","by":"uid-member","op":"prev"}}), 4600);
        assert_eq!(cas[0].1["status"], 200);

        // Player leaving cleans own hosted room and member entries in others, notifying listeners.
        let out = server.player_left("uid-host");
        assert!(out.iter().any(|(p, m)| p == "uid-member" && m["data"].is_null()));
    }
}
