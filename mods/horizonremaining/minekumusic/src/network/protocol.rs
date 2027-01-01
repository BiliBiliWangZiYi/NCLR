//! Byte-exact port of `common/protocol/.../MusicProtocol.java`.
//!
//! Wire format: up to 24 KiB frames carrying a 21-byte big-endian header:
//! `[0..4] i32 MAGIC (0x44474d53)`, `[4] u8 VERSION (1)`, `[5..13] i64 message id`,
//! `[13..15] u16 chunk index`, `[15..17] u16 chunk count`, `[17..21] i32 total bytes`, then payload.
//! Messages are JSON objects `{ "type": ..., "requestId": ..., "body": { ... } }`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::music::model::{MusicSource, Track};

pub const CHANNEL: &str = "dangomusic:channel";
pub const VERSION: u8 = 1;
pub const PAGE_SIZE: usize = 20;
pub const MAX_FRAME: usize = 24 * 1024;
pub const MAGIC: i32 = 0x44474d53;
pub const HEADER: usize = 21;
pub const MAX_MESSAGE: usize = 1024 * 1024;
const CHUNK_SIZE: usize = MAX_FRAME - HEADER;
const MAX_TRANSFERS: usize = 4;
const EXPIRE_MS: u64 = 10_000;

static NEXT_ID: AtomicI64 = AtomicI64::new(0);

#[cfg(not(target_arch = "wasm32"))]
fn process_epoch() -> Instant {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

#[cfg(target_arch = "wasm32")]
static WASM_MONOTONIC_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Advance the WASM monotonic clock from the host's ClientHost::millis value.
#[cfg(target_arch = "wasm32")]
pub fn sync_wasm_monotonic(host_ms: u64) {
    let current = WASM_MONOTONIC_MS.load(Ordering::Relaxed);
    if host_ms > current {
        let _ = WASM_MONOTONIC_MS.compare_exchange(current, host_ms, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// Monotonic milliseconds since process start (equivalent to `System.nanoTime() / 1_000_000`).
pub fn monotonic_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        WASM_MONOTONIC_MS.load(Ordering::Relaxed)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Instant::now().saturating_duration_since(process_epoch()).as_millis() as u64
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    MessageTooLarge,
    InvalidFrameSize,
    UnsupportedProtocol,
    InvalidTransfer,
    IncompleteFrame,
    TooManyTransfers,
    TransferChanged,
    InvalidJson,
    InvalidSongRef,
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::MessageTooLarge => "Music message is too large",
            Self::InvalidFrameSize => "Invalid music frame size",
            Self::UnsupportedProtocol => "Unsupported music protocol",
            Self::InvalidTransfer => "Invalid music transfer",
            Self::IncompleteFrame => "Incomplete music frame",
            Self::TooManyTransfers => "Too many music transfers",
            Self::TransferChanged => "Music transfer changed",
            Self::InvalidJson => "Invalid music message",
            Self::InvalidSongRef => "Invalid song reference",
        };
        f.write_str(text)
    }
}

impl std::error::Error for ProtocolError {}

/// `MusicProtocol.SongRef` validation and legacy id mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongRef {
    pub source: String,
    pub native_id: String,
}

impl SongRef {
    pub fn new(source: &str, native_id: &str) -> Result<Self, ProtocolError> {
        let source = if source.is_empty() { "netease" } else { source };
        match source {
            "netease" => {
                let value: i64 = native_id.parse().map_err(|_| ProtocolError::InvalidSongRef)?;
                if value <= 0 {
                    return Err(ProtocolError::InvalidSongRef);
                }
                Ok(Self { source: source.to_owned(), native_id: value.to_string() })
            }
            "qq" => {
                let ok = (1..=64).contains(&native_id.len())
                    && native_id.bytes().all(|b| b.is_ascii_alphanumeric());
                if !ok {
                    return Err(ProtocolError::InvalidSongRef);
                }
                Ok(Self { source: source.to_owned(), native_id: native_id.to_owned() })
            }
            _ => Err(ProtocolError::InvalidSongRef),
        }
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.source, self.native_id)
    }

    pub fn legacy_id(&self) -> i64 {
        if self.source == "netease" {
            return self.native_id.parse::<i64>().unwrap_or(0);
        }
        let digest = Sha256::digest(self.key().as_bytes());
        let mut be = [0u8; 8];
        be.copy_from_slice(&digest[..8]);
        i64::from_be_bytes(be) | i64::MIN
    }

    pub fn from_body(body: &Value) -> Result<Self, ProtocolError> {
        let source = string_field(body, "source", "netease");
        let native = string_field(body, "nativeId", &number_field(body, "songId", 0).to_string());
        Self::new(&source, &native)
    }

    pub fn write_fields(&self, body: &mut Map<String, Value>) {
        body.insert("source".to_owned(), Value::String(self.source.clone()));
        body.insert("nativeId".to_owned(), Value::String(self.native_id.clone()));
        body.insert("songId".to_owned(), Value::Number(self.legacy_id().into()));
    }
}

/// `MusicProtocol.formatWait` (`h:mm:ss` or `mm:ss` or `m:ss`).
pub fn format_wait(ms: i64) -> String {
    let seconds = (ms.max(0)) / 1000;
    let two = |v: i64| if v < 10 { format!("0{v}") } else { v.to_string() };
    if seconds >= 3600 {
        format!("{}:{}:{}", seconds / 3600, two(seconds / 60 % 60), two(seconds % 60))
    } else {
        format!("{}:{}", seconds / 60, two(seconds % 60))
    }
}

/// `MusicProtocol.Track` (Gson field names preserved; `source`/`nativeId` optional on wire).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageTrack {
    #[serde(default)]
    pub id: i64,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default, rename = "nativeId")]
    pub native_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artists: Vec<String>,
    #[serde(default, rename = "durationMs")]
    pub duration_ms: i64,
    #[serde(default, rename = "coverUrl")]
    pub cover_url: String,
}

fn default_source() -> String {
    "netease".to_owned()
}

impl MessageTrack {
    pub fn song_ref(&self) -> Result<SongRef, ProtocolError> {
        let native = if self.native_id.is_empty() { self.id.to_string() } else { self.native_id.clone() };
        SongRef::new(&self.source, &native)
    }

    pub fn key(&self) -> String {
        self.song_ref().map(|r| r.key()).unwrap_or_default()
    }

    /// Upstream `ServerMusic.toTrack` — requires a valid `SongRef` source (`netease` or `qq`).
    pub fn to_local_track(&self) -> Option<Track> {
        let song = self.song_ref().ok()?;
        let source = MusicSource::from_key(&song.source)?;
        Some(Track::new(
            self.id,
            self.name.clone(),
            self.artists.clone(),
            self.duration_ms,
            self.cover_url.clone(),
            source,
            song.native_id,
            String::new(),
            String::new(),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageEntry {
    #[serde(default, rename = "entryId")]
    pub entry_id: String,
    #[serde(default, rename = "requesterId")]
    pub requester_id: String,
    #[serde(default, rename = "requesterName")]
    pub requester_name: String,
    #[serde(default = "empty_track")]
    pub track: MessageTrack,
}

fn empty_track() -> MessageTrack {
    MessageTrack {
        id: 0,
        source: default_source(),
        native_id: String::new(),
        name: String::new(),
        artists: Vec::new(),
        duration_ms: 0,
        cover_url: String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryItem {
    #[serde(default = "empty_track")]
    pub track: MessageTrack,
    #[serde(default, rename = "requesterName")]
    pub requester_name: String,
    #[serde(default, rename = "playedAt")]
    pub played_at: i64,
    #[serde(default)]
    pub automatic: bool,
}

pub fn string_field(obj: &Value, key: &str, fallback: &str) -> String {
    match obj.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => fallback.to_owned(),
    }
}

pub fn number_field(obj: &Value, key: &str, fallback: i64) -> i64 {
    match obj.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|v| v as i64)).unwrap_or(fallback),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or_else(|_| s.trim().parse::<f64>().map(|v| v as i64).unwrap_or(fallback)),
        Some(Value::Bool(b)) => if *b { 1 } else { 0 },
        _ => fallback,
    }
}

pub fn bool_field(obj: &Value, key: &str, fallback: bool) -> bool {
    match obj.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => fallback,
    }
}

pub fn message(msg_type: &str, request_id: &str, body: Value) -> Value {
    json!({ "type": msg_type, "requestId": request_id, "body": body })
}

pub fn frames(msg: &Value) -> Result<Vec<Vec<u8>>, ProtocolError> {
    let bytes = serde_json::to_vec(msg).map_err(|_| ProtocolError::InvalidJson)?;
    if bytes.len() > MAX_MESSAGE {
        return Err(ProtocolError::MessageTooLarge);
    }
    let count = (bytes.len() + CHUNK_SIZE - 1) / CHUNK_SIZE;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let mut out = Vec::with_capacity(count.max(1));
    if count == 0 {
        // Java `frames` of an empty byte array would produce 0 frames; JSON object is never empty.
        return Ok(out);
    }
    for i in 0..count {
        let start = i * CHUNK_SIZE;
        let end = (start + CHUNK_SIZE).min(bytes.len());
        let mut frame = Vec::with_capacity(HEADER + (end - start));
        frame.extend_from_slice(&MAGIC.to_be_bytes());
        frame.push(VERSION);
        frame.extend_from_slice(&id.to_be_bytes());
        frame.extend_from_slice(&(i as u16).to_be_bytes());
        frame.extend_from_slice(&(count as u16).to_be_bytes());
        frame.extend_from_slice(&(bytes.len() as i32).to_be_bytes());
        frame.extend_from_slice(&bytes[start..end]);
        out.push(frame);
    }
    Ok(out)
}

struct PendingTransfer {
    parts: Vec<Option<Vec<u8>>>,
    count: usize,
    total: usize,
    created_ms: u64,
    received: usize,
}

#[derive(Default)]
pub struct Assembler {
    pending: HashMap<i64, PendingTransfer>,
    clock_ms: u64,
}

impl Assembler {
    pub fn new() -> Self {
        Self { pending: HashMap::new(), clock_ms: 0 }
    }

    pub fn clear(&mut self) {
        self.pending.clear();
    }

    pub fn accept(&mut self, frame: &[u8]) -> Result<Option<Value>, ProtocolError> {
        let now = monotonic_ms();
        self.accept_at(frame, now)
    }

    pub fn accept_at(&mut self, frame: &[u8], now_ms: u64) -> Result<Option<Value>, ProtocolError> {
        self.clock_ms = self.clock_ms.max(now_ms);
        let now = self.clock_ms;
        self.pending.retain(|_, p| now.saturating_sub(p.created_ms) <= EXPIRE_MS);

        if frame.len() < HEADER || frame.len() > MAX_FRAME {
            return Err(ProtocolError::InvalidFrameSize);
        }
        if i32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) != MAGIC || frame[4] != VERSION {
            return Err(ProtocolError::UnsupportedProtocol);
        }
        let id = i64::from_be_bytes(frame[5..13].try_into().map_err(|_| ProtocolError::InvalidTransfer)?);
        let index = u16::from_be_bytes([frame[13], frame[14]]) as usize;
        let count = u16::from_be_bytes([frame[15], frame[16]]) as usize;
        let total = i32::from_be_bytes(frame[17..21].try_into().map_err(|_| ProtocolError::InvalidTransfer)?);
        if total < 1 || (total as usize) > MAX_MESSAGE {
            return Err(ProtocolError::InvalidTransfer);
        }
        let total = total as usize;
        let expected_count = (total + CHUNK_SIZE - 1) / CHUNK_SIZE;
        if count != expected_count || index >= count {
            return Err(ProtocolError::InvalidTransfer);
        }
        let expected_len = CHUNK_SIZE.min(total - index * CHUNK_SIZE);
        if frame.len() - HEADER != expected_len {
            return Err(ProtocolError::IncompleteFrame);
        }

        let p = match self.pending.get_mut(&id) {
            Some(p) => p,
            None => {
                if self.pending.len() >= MAX_TRANSFERS {
                    return Err(ProtocolError::TooManyTransfers);
                }
                self.pending.insert(id, PendingTransfer {
                    parts: vec![None; count],
                    count,
                    total,
                    created_ms: now,
                    received: 0,
                });
                self.pending.get_mut(&id).expect("just inserted")
            }
        };
        if p.count != count || p.total != total {
            return Err(ProtocolError::TransferChanged);
        }
        if p.parts[index].is_none() {
            p.parts[index] = Some(frame[HEADER..].to_vec());
            p.received += 1;
        }
        if p.received != count {
            return Ok(None);
        }
        let done = self.pending.remove(&id).expect("completed transfer exists");
        let mut all = Vec::with_capacity(done.total);
        for part in done.parts {
            all.extend_from_slice(&part.unwrap_or_default());
        }
        let value: Value = serde_json::from_slice(&all).map_err(|_| ProtocolError::InvalidJson)?;
        if !value.is_object() {
            return Err(ProtocolError::InvalidJson);
        }
        Ok(Some(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track_value() -> Value {
        json!({ "type": "audio", "requestId": "r1", "body": {
            "serverId": "srv", "lrc": "[00:01.00] line\n".repeat(3000), "name": "Synthetic song"
        }})
    }

    #[test]
    fn dmgs_frames_match_21_byte_big_endian_header() {
        let body = json!({ "hello": "world" });
        let msg = message("ping", "abc", body.clone());
        let f = frames(&msg).expect("frames");
        assert_eq!(f.len(), 1);
        assert_eq!(&f[0][0..4], &0x44474d53u32.to_be_bytes());
        assert_eq!(f[0][4], 1);
        assert_eq!(u16::from_be_bytes([f[0][13], f[0][14]]), 0);
        assert_eq!(u16::from_be_bytes([f[0][15], f[0][16]]), 1);
        let total = i32::from_be_bytes(f[0][17..21].try_into().unwrap()) as usize;
        assert_eq!(f[0].len(), HEADER + total);
        let mut asm = Assembler::new();
        let got = asm.accept(&f[0]).unwrap().unwrap();
        assert_eq!(got, msg);
    }

    #[test]
    fn large_message_roundtrip_and_interleaved_transfers() {
        let m1 = json!({"type":"audio","requestId":"1","body":{"text":"a".repeat(60000)}});
        let m2 = json!({"type":"audio","requestId":"2","body":{"text":"b".repeat(60000)}});
        let f1 = frames(&m1).unwrap();
        let f2 = frames(&m2).unwrap();
        assert!(f1.len() > 2);
        let mut asm = Assembler::new();
        assert!(asm.accept(&f1[0]).unwrap().is_none());
        assert!(asm.accept(&f2[0]).unwrap().is_none());
        // Out of order, duplicate middle chunk ignored.
        assert!(asm.accept(&f1[f1.len() - 1]).unwrap().is_none());
        assert!(asm.accept(&f1[f1.len() - 1]).unwrap().is_none());
        assert_eq!(f1.len(), 3);
        assert_eq!(asm.accept(&f1[1]).unwrap(), Some(m1));
        assert_eq!(asm.accept(&f2[f2.len() - 1]).unwrap(), None);
        // f2 still missing chunk 1; sending index 1 completes it out of order.
        assert_eq!(asm.accept(&f2[1]).unwrap(), Some(m2));
    }

    #[test]
    fn assembler_rejects_bad_magic_truncation_oversize_and_fifth_transfer() {
        let mut asm = Assembler::new();
        assert_eq!(asm.accept(&[0u8; 10]), Err(ProtocolError::InvalidFrameSize));
        let f = frames(&json!({"a": "b".repeat(30000)})).unwrap();
        let mut bad = f[0].clone();
        bad[0] = 0;
        assert_eq!(asm.accept(&bad), Err(ProtocolError::UnsupportedProtocol));
        let mut trunc = f[0].clone();
        trunc.pop();
        assert_eq!(asm.accept(&trunc), Err(ProtocolError::IncompleteFrame));
        // Open 4 partial transfers
        for i in 0..4 {
            let mut part = f[0].clone();
            let id = 100 + i as i64;
            part[5..13].copy_from_slice(&id.to_be_bytes());
            assert!(asm.accept(&part).is_ok());
        }
        let mut fifth = f[0].clone();
        fifth[5..13].copy_from_slice(&999i64.to_be_bytes());
        assert_eq!(asm.accept(&fifth), Err(ProtocolError::TooManyTransfers));
    }

    #[test]
    fn assembler_expires_transfers_after_ten_seconds() {
        let mut asm = Assembler::new();
        let f = frames(&json!({"a": "b".repeat(30000)})).unwrap();
        for i in 0..4 {
            let mut part = f[0].clone();
            part[5..13].copy_from_slice(&(500 + i as i64).to_be_bytes());
            assert!(asm.accept_at(&part, 1_000).unwrap().is_none());
        }
        // Before 10s, fifth still rejected.
        let mut fifth = f[0].clone();
        fifth[5..13].copy_from_slice(&999i64.to_be_bytes());
        assert_eq!(asm.accept_at(&fifth, 10_999), Err(ProtocolError::TooManyTransfers));
        // At 11_001 (>10_000 ms elapsed), expired slots are reclaimed.
        assert!(asm.accept_at(&fifth, 11_001).unwrap().is_none());
    }

    #[test]
    fn song_ref_validation_legacy_ids_and_wait_format() {
        assert_eq!(SongRef::new("netease", "1001").unwrap().legacy_id(), 1001);
        assert!(SongRef::new("netease", "-1").is_err());
        assert!(SongRef::new("netease", "abc").is_err());
        assert!(SongRef::new("qq", "bad;id").is_err());
        assert!(SongRef::new("kugou", "abcd").is_err());
        let qq = SongRef::new("qq", "001kI9mT3x").unwrap();
        assert!(qq.legacy_id() < 0);
        assert_eq!(qq.legacy_id(), qq.legacy_id());
        let mut map = Map::new();
        qq.write_fields(&mut map);
        let body = Value::Object(map);
        assert_eq!(SongRef::from_body(&body).unwrap(), qq);
        assert_eq!(format_wait(65_000), "1:05");
        assert_eq!(format_wait(3_661_000), "1:01:01");
        assert_eq!(format_wait(-5), "0:00");
    }

    #[test]
    fn track_entry_history_serde_defaults_and_conversion() {
        let e: MessageEntry = serde_json::from_value(json!({
            "entryId": "e1", "track": { "id": 42, "name": "Song", "artists": ["A"], "durationMs": 1000, "coverUrl": "" }
        })).unwrap();
        assert_eq!(e.entry_id, "e1");
        let local = e.track.to_local_track().unwrap();
        assert_eq!(local.id, 42);
        assert_eq!(local.source, MusicSource::Netease);
        assert_eq!(local.native_id, "42");
        let q = MessageTrack {
            id: 1, source: "qq".into(), native_id: "abc123".into(), name: "Q".into(),
            artists: vec![], duration_ms: 10, cover_url: "".into(),
        };
        let ql = q.to_local_track().unwrap();
        assert_eq!(ql.native_id, "abc123");
        assert_eq!(ql.source, MusicSource::Qq);
        assert_eq!(number_field(&json!({"x":"123"}), "x", 0), 123);
        assert!(bool_field(&json!({"b":"TRUE"}), "b", false));
    }
}
