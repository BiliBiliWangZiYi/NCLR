//! 1:1 port of upstream `ServerMusic.kt` (server-wide music channel client state machine).
//!
//! Ownership: lives inside `MainState` on the client thread. `receive`, `tick`, and UI command
//! methods run synchronously in memory; outbound wire frames are accumulated in an internal outbox
//! and flushed by `src/lib.rs` on the main tick via `ClientHost` payload send (no network I/O here).
//! Player position/pause closures capture shared atomics so background decode/loader threads never
//! lock `MainState`. Settings persistence files are written on the background worker pool.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::protocol::{
    self, Assembler, HistoryItem, MessageEntry, MessageTrack, SongRef, bool_field, frames, message, monotonic_ms,
    number_field, string_field,
};
use crate::audio::{MusicPlayerHandle, PlayState};
use crate::lyric::{Lyrics, parse_lrc, yrc::parse_yrc};
use crate::music::model::{MusicSource, Track};

const MAX_PENDING: usize = 128;
const MAX_DISMISSED_LOGINS: usize = 8;

fn uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    #[cfg(not(target_arch = "wasm32"))]
    if getrandom::getrandom(&mut bytes).is_err() {
        fill_local_uuid(&mut bytes);
    }
    #[cfg(target_arch = "wasm32")]
    {
        fill_local_uuid(&mut bytes);
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn fill_local_uuid(bytes: &mut [u8; 16]) {
    static FALLBACK: AtomicI64 = AtomicI64::new(0x51f0_0000_0000_0000);
    let n = FALLBACK.fetch_add(0x9e37, Ordering::Relaxed).to_be_bytes();
    let n2 = monotonic_ms().to_be_bytes();
    bytes[..8].copy_from_slice(&n);
    bytes[8..].copy_from_slice(&n2);
}

/// Non-blocking player operations required by `ServerMusic` (mirrors `MusicPlayer` singleton calls).
pub trait ServerPlayer: Send + Sync {
    fn stop(&self);
    fn play_server_track(&self, track: Track, url: String, start_at: Arc<dyn Fn() -> i64 + Send + Sync>, paused: Arc<dyn Fn() -> bool + Send + Sync>, entry_id: String);
    fn prefetch_server_track(&self, track: Track, url: String, entry_id: String);
    fn clear_server_prefetch(&self);
    fn toggle_pause(&self);
    fn sync_to(&self, pos_ms: i64, play: bool);
    fn state(&self) -> PlayState;
    fn position_ms(&self) -> i64;
    fn queue_and_index(&self) -> (Vec<Track>, i64);
    fn restore_queue(&self, tracks: Vec<Track>, index: i64, pos_ms: i64, paused: bool, active: bool);
    fn set_server_channel(&self, active: bool, supports_qq: bool);
}

impl ServerPlayer for MusicPlayerHandle {
    fn stop(&self) {
        MusicPlayerHandle::stop(self);
    }
    fn play_server_track(&self, track: Track, url: String, start_at: Arc<dyn Fn() -> i64 + Send + Sync>, paused: Arc<dyn Fn() -> bool + Send + Sync>, entry_id: String) {
        MusicPlayerHandle::play_server_track(self, track, url, move || start_at(), move || paused(), entry_id);
    }
    fn prefetch_server_track(&self, track: Track, url: String, entry_id: String) {
        MusicPlayerHandle::prefetch_server_track(self, track, url, entry_id);
    }
    fn clear_server_prefetch(&self) {
        MusicPlayerHandle::clear_server_prefetch(self);
    }
    fn toggle_pause(&self) {
        MusicPlayerHandle::toggle_pause(self);
    }
    fn sync_to(&self, pos_ms: i64, play: bool) {
        MusicPlayerHandle::sync_to(self, pos_ms, play);
    }
    fn state(&self) -> PlayState {
        self.snapshot().state
    }
    fn position_ms(&self) -> i64 {
        MusicPlayerHandle::position_ms(self)
    }
    fn queue_and_index(&self) -> (Vec<Track>, i64) {
        let s = self.snapshot();
        (s.queue.to_vec(), s.index)
    }
    fn restore_queue(&self, tracks: Vec<Track>, index: i64, pos_ms: i64, paused: bool, active: bool) {
        self.restore_queue_with_active(tracks, index, pos_ms, paused, active);
    }
    fn set_server_channel(&self, active: bool, supports_qq: bool) {
        self.set_party_state(false, false, false, active, supports_qq, true);
    }
}

struct ClockAtomics {
    position: AtomicI64,
    sampled_at_ms: std::sync::atomic::AtomicU64,
    duration: AtomicI64,
    paused: AtomicBool,
    ready: AtomicBool,
}

impl Default for ClockAtomics {
    fn default() -> Self {
        Self { position: AtomicI64::new(0), sampled_at_ms: std::sync::atomic::AtomicU64::new(0), duration: AtomicI64::new(0), paused: AtomicBool::new(false), ready: AtomicBool::new(false) }
    }
}

#[derive(Clone, Copy, Default)]
struct PlaybackClock {
    position: i64,
    sampled_at_ms: u64,
    duration: i64,
    paused: bool,
    ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerLoginInfo {
    pub session_id: String,
    pub source: String,
    pub state: String,
    pub image: String,
    pub expires_at_ms: u64,
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedAccountInfo {
    pub source: String,
    pub generation: String,
    pub state: String,
    pub contributor: String,
    pub own: bool,
    pub can_share: bool,
    pub can_remove: bool,
    pub free: bool,
    pub grace_until_ms: u64,
    pub busy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestConfirmation {
    pub quote_id: String,
    pub song_id: i64,
    pub song_name: String,
    pub amount: String,
    pub currency: String,
    pub expires_at_ms: u64,
    pub remote: bool,
    pub source: String,
    pub native_id: String,
    pub contribution: bool,
    pub updated: bool,
}

#[derive(Debug, Clone)]
pub struct PendingPersonal {
    pub tracks: Vec<Track>,
    pub index: i64,
}

struct PersonalSnapshot {
    queue: Vec<Track>,
    index: i64,
    position: i64,
    paused: bool,
    active: bool,
}

struct PendingOp {
    op: String,
    at_ms: u64,
}

pub struct ServerMusic {
    // Lifecycle / connection
    pub connected: bool,
    pub available: bool,
    pub joined: bool,
    pub locally_paused: bool,
    locally_paused_atomic: Arc<AtomicBool>,
    pub channel_name: String,
    pub server_id: String,
    pub player_id: String,
    pub can_request: bool,
    pub can_vote: bool,
    pub admin: bool,
    pub sources: Vec<MusicSource>,
    pub search_source: MusicSource,
    pub status: String,

    // Accounts / login prompts
    pub server_login: Option<ServerLoginInfo>,
    pub account_sharing: bool,
    pub accounts: Vec<SharedAccountInfo>,

    // Channel playback state
    pub current: Option<MessageEntry>,
    pub listeners: i64,
    pub votes: i64,
    pub votes_required: i64,
    pub queue: Vec<MessageEntry>,
    pub queue_page: i64,
    pub queue_total: i64,
    pub queue_has_next: bool,
    pub history_available: bool,
    pub history: Vec<HistoryItem>,
    pub history_page: i64,
    pub history_total: i64,
    pub automatic: bool,
    pub lyrics: Option<Lyrics>,

    // Search
    pub search_results: Vec<MessageTrack>,
    pub search_page: i64,
    pub search_has_next: bool,
    pub searching: bool,

    // Requests & payment
    pub pending_personal: Option<PendingPersonal>,
    pub pending_request: Option<RequestConfirmation>,
    pub requesting_song: bool,
    pub request_feedback: String,

    // Settings & outbox
    settings: BTreeMap<String, String>,
    settings_loaded: bool,
    settings_file: PathBuf,
    settings_dirty_content: Option<String>,
    outbox: Vec<Vec<u8>>,

    // Private protocol state
    transport_ready: bool,
    assembler: Assembler,
    pending: Vec<(String, PendingOp)>,
    dismissed_logins: VecDeque<String>,
    request_feedback_until_ms: u64,
    remote_confirmation: bool,
    compact_snapshots: bool,
    payment_request: String,
    last_receipt: String,
    quote_request: String,
    quoted_song_id: i64,
    quoted_song_ref: Option<SongRef>,
    quoted_song_name: String,
    desired: bool,
    epoch: String,
    revision: i64,
    queue_revision: i64,
    expected_queue_revision: i64,
    queue_request: String,
    before_page_ms: Option<i64>,
    history_request: String,
    history_revision: i64,
    expected_history_revision: i64,
    history_retry_at_ms: u64,
    instance: String,
    playing_instance: String,
    retried_instance: String,
    playback_clock: PlaybackClock,
    clock_atomics: Arc<ClockAtomics>,
    one_way_ms: i64,
    last_ping_ms: u64,
    last_received_ms: u64,
    last_sync_ms: u64,
    search_request: String,
    last_query: String,
    personal: Option<PersonalSnapshot>,
    menu_requested_at_ms: Option<u64>,
}

impl Default for ServerMusic {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerMusic {
    pub fn new() -> Self {
        Self {
            connected: false,
            available: false,
            joined: false,
            locally_paused: false,
            locally_paused_atomic: Arc::new(AtomicBool::new(false)),
            channel_name: "Server Music".to_owned(),
            server_id: String::new(),
            player_id: String::new(),
            can_request: false,
            can_vote: false,
            admin: false,
            sources: vec![MusicSource::Netease],
            search_source: MusicSource::Netease,
            status: "Not connected to a server".to_owned(),
            server_login: None,
            account_sharing: false,
            accounts: Vec::new(),
            current: None,
            listeners: 0,
            votes: 0,
            votes_required: 1,
            queue: Vec::new(),
            queue_page: 0,
            queue_total: 0,
            queue_has_next: false,
            history_available: false,
            history: Vec::new(),
            history_page: 0,
            history_total: 0,
            automatic: false,
            lyrics: None,
            search_results: Vec::new(),
            search_page: 0,
            search_has_next: false,
            searching: false,
            pending_personal: None,
            pending_request: None,
            requesting_song: false,
            request_feedback: String::new(),
            settings: BTreeMap::new(),
            settings_loaded: false,
            settings_file: PathBuf::new(),
            settings_dirty_content: None,
            outbox: Vec::new(),
            transport_ready: false,
            assembler: Assembler::new(),
            pending: Vec::new(),
            dismissed_logins: VecDeque::new(),
            request_feedback_until_ms: 0,
            remote_confirmation: false,
            compact_snapshots: false,
            payment_request: String::new(),
            last_receipt: String::new(),
            quote_request: String::new(),
            quoted_song_id: 0,
            quoted_song_ref: None,
            quoted_song_name: String::new(),
            desired: false,
            epoch: String::new(),
            revision: -1,
            queue_revision: -1,
            expected_queue_revision: -1,
            queue_request: String::new(),
            before_page_ms: None,
            history_request: String::new(),
            history_revision: -1,
            expected_history_revision: 0,
            history_retry_at_ms: 0,
            instance: String::new(),
            playing_instance: String::new(),
            retried_instance: String::new(),
            playback_clock: PlaybackClock::default(),
            clock_atomics: Arc::new(ClockAtomics::default()),
            one_way_ms: 0,
            last_ping_ms: 0,
            last_received_ms: 0,
            last_sync_ms: 0,
            search_request: String::new(),
            last_query: String::new(),
            personal: None,
            menu_requested_at_ms: None,
        }
    }

    pub fn set_settings_file(&mut self, path: PathBuf) {
        self.settings_file = path;
    }

    pub fn take_settings_write(&mut self) -> Option<(PathBuf, String)> {
        let content = self.settings_dirty_content.take()?;
        if self.settings_file.as_os_str().is_empty() {
            return None;
        }
        Some((self.settings_file.clone(), content))
    }

    pub fn drain_outbox(&mut self, max: usize) -> Vec<Vec<u8>> {
        let n = self.outbox.len().min(max);
        self.outbox.drain(..n).collect()
    }

    pub fn transport_ready(&self) -> bool {
        self.transport_ready
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn history_loading(&self) -> bool {
        !self.history_request.is_empty() && self.pending.iter().any(|(id, _)| id == &self.history_request)
    }

    pub fn history_current(&self) -> bool {
        self.history_available && !self.history_loading() && self.history_revision >= self.expected_history_revision
    }

    pub fn channel_paused(&self) -> bool {
        self.playback_clock.paused
    }

    pub fn consume_menu_request(&mut self, now_ms: u64) -> bool {
        let Some(requested) = self.menu_requested_at_ms.take() else { return false };
        now_ms.saturating_sub(requested) < 2_000
    }

    pub fn connection_opened(&mut self) {
        self.connected = true;
        self.status = "Server music is not available".to_owned();
    }

    pub fn play_ready(&mut self, now_ms: u64) {
        self.transport_ready = true;
        self.last_received_ms = now_ms;
        if !self.settings_loaded {
            self.settings_loaded = true;
            if !self.settings_file.as_os_str().is_empty() {
                if let Ok(text) = std::fs::read_to_string(&self.settings_file) {
                    self.settings = parse_properties(&text);
                }
            }
        }
        self.hello();
    }

    pub fn configuration_phase(&mut self) {
        self.menu_requested_at_ms = None;
        self.transport_ready = false;
        self.assembler.clear();
        self.history_request.clear();
        self.queue_request.clear();
        self.searching = false;
        self.search_request.clear();
        let payment_request = &self.payment_request;
        self.pending.retain(|(key, op)| {
            key == payment_request
                || !matches!(op.op.as_str(), "queue" | "history" | "search" | "ping" | "hello")
        });
    }

    fn reset_history(&mut self) {
        self.history_available = false;
        self.history.clear();
        self.history_page = 0;
        self.history_total = 0;
        self.history_request.clear();
        self.history_revision = -1;
        self.expected_history_revision = 0;
        self.history_retry_at_ms = 0;
    }

    fn reset_channel_lists(&mut self) {
        self.reset_history();
        self.queue.clear();
        self.queue_page = 0;
        self.queue_total = 0;
        self.queue_has_next = false;
        self.queue_revision = -1;
        self.expected_queue_revision = -1;
        self.queue_request.clear();
        self.before_page_ms = None;
        self.automatic = false;
        self.current = None;
        self.set_playback_clock(PlaybackClock::default());
    }

    fn set_locally_paused(&mut self, value: bool) {
        self.locally_paused = value;
        self.locally_paused_atomic.store(value, Ordering::Relaxed);
    }

    fn set_playback_clock(&mut self, c: PlaybackClock) {
        self.playback_clock = c;
        self.clock_atomics.position.store(c.position, Ordering::Relaxed);
        self.clock_atomics.sampled_at_ms.store(c.sampled_at_ms, Ordering::Relaxed);
        self.clock_atomics.duration.store(c.duration, Ordering::Relaxed);
        self.clock_atomics.paused.store(c.paused, Ordering::Relaxed);
        self.clock_atomics.ready.store(c.ready, Ordering::Relaxed);
    }

    pub fn disconnected(&mut self, player: &dyn ServerPlayer) {
        self.menu_requested_at_ms = None;
        player.clear_server_prefetch();
        self.restore_personal(true, player);
        self.connected = false;
        self.available = false;
        self.desired = false;
        self.transport_ready = false;
        self.server_login = None;
        self.dismissed_logins.clear();
        self.admin = false;
        self.sources = vec![MusicSource::Netease];
        self.account_sharing = false;
        self.accounts.clear();
        self.assembler.clear();
        self.pending.clear();
        self.reset_channel_lists();
        self.search_results.clear();
        self.searching = false;
        self.server_id.clear();
        self.epoch.clear();
        self.revision = -1;
        self.instance.clear();
        self.pending_request = None;
        self.requesting_song = false;
        self.quote_request.clear();
        self.remote_confirmation = false;
        self.compact_snapshots = false;
        self.payment_request.clear();
        self.last_receipt.clear();
        self.request_feedback.clear();
        self.listeners = 0;
        self.votes = 0;
        self.status = "Not connected to a server".to_owned();
    }

    pub fn receive(&mut self, frame: &[u8], player: &dyn ServerPlayer) {
        self.receive_at(frame, monotonic_ms(), player);
    }

    pub fn receive_at(&mut self, frame: &[u8], now_ms: u64, player: &dyn ServerPlayer) {
        let msg = match self.assembler.accept_at(frame, now_ms) {
            Ok(Some(m)) => m,
            Ok(None) => return,
            Err(_) => {
                self.status = "Incompatible server music response".to_owned();
                return;
            }
        };
        self.last_received_ms = now_ms;
        if let Err(_) = self.receive_message(msg, now_ms, player) {
            self.status = "Incompatible server music response".to_owned();
        }
    }

    fn receive_message(&mut self, msg: Value, now_ms: u64, player: &dyn ServerPlayer) -> Result<(), super::protocol::ProtocolError> {
        let body = msg.get("body").filter(|b| b.is_object()).cloned().ok_or(protocol::ProtocolError::InvalidJson)?;
        let msg_type = string_field(&msg, "type", "");
        let rid = string_field(&msg, "requestId", "");
        let mut keep_pending = false;
        if msg_type != "welcome" && string_field(&body, "serverId", "") != self.server_id {
            return Ok(());
        }
        match msg_type.as_str() {
            "welcome" => {
                let next_server = string_field(&body, "serverId", "");
                let next_epoch = string_field(&body, "epoch", "");
                if self.server_id != next_server || self.epoch != next_epoch {
                    self.menu_requested_at_ms = None;
                    player.clear_server_prefetch();
                    self.pending.clear();
                    self.payment_request.clear();
                    self.last_receipt.clear();
                    self.request_feedback.clear();
                    self.pending_request = None;
                    self.requesting_song = false;
                    self.quote_request.clear();
                    self.restore_personal(false, player);
                    self.reset_channel_lists();
                    self.revision = -1;
                    self.instance.clear();
                    self.server_login = None;
                    self.dismissed_logins.clear();
                    self.search_results.clear();
                    self.search_request.clear();
                    self.searching = false;
                    self.accounts.clear();
                    self.account_sharing = false;
                    self.server_id = next_server;
                    self.epoch = next_epoch;
                    self.desired = self.settings.get(&self.server_id).map(|v| v == "true").unwrap_or(false);
                }
                self.available = true;
                self.channel_name = string_field(&body, "channelName", "Server Music");
                self.player_id = string_field(&body, "playerId", "");
                self.can_request = bool_field(&body, "canRequest", false);
                self.can_vote = bool_field(&body, "canVote", false);
                self.admin = bool_field(&body, "admin", false);
                self.account_sharing = bool_field(&body, "accountSharing", false);
                if !self.account_sharing {
                    self.accounts.clear();
                }
                self.history_available = bool_field(&body, "history", false);
                if !self.history_available {
                    self.reset_history();
                }
                self.sources = body.get("sources").and_then(Value::as_array).map(|arr| {
                    arr.iter().filter_map(Value::as_str).filter_map(MusicSource::from_key)
                        .filter(|s| *s != MusicSource::Kugou).collect::<Vec<_>>()
                }).filter(|v| !v.is_empty()).unwrap_or_else(|| vec![MusicSource::Netease]);
                let saved_source = self.settings.get(&format!("source.{}", self.server_id)).map(String::as_str).unwrap_or("netease");
                self.search_source = self.sources.iter().copied().find(|s| s.key() == saved_source).unwrap_or(self.sources[0]);
                self.remote_confirmation = bool_field(&body, "requestConfirmation", false);
                self.compact_snapshots = bool_field(&body, "compactSnapshots", false);
                self.status = if self.joined { "Listening to server music" } else { "Not joined" }.to_owned();
                if let Some(payment) = body.get("payment").filter(|v| v.is_object()) {
                    let payment_id = string_field(payment, "requestId", "");
                    if !payment_id.is_empty() && (payment_id != self.last_receipt || payment_id == self.payment_request) {
                        self.payment_feedback(&payment_id, &body_payment_clone(payment), now_ms);
                    }
                } else if bool_field(&body, "paymentStatus", false) && !self.payment_request.is_empty() {
                    self.pending_retain_remove(&self.payment_request.clone());
                    self.payment_request.clear();
                    self.requesting_song = false;
                    self.request_feedback.clear();
                }
                if self.desired {
                    self.send("subscribe", json!({}));
                }
                self.request_queue(self.queue_page, now_ms);
            }
            "serverLogin" => {
                if self.admin || (self.account_sharing && bool_field(&body, "shared", false)) {
                    let id = string_field(&body, "sessionId", "");
                    let source = string_field(&body, "source", "");
                    let state = string_field(&body, "state", "");
                    let image = string_field(&body, "image", "");
                    if !id.is_empty() && !self.dismissed_logins.iter().any(|d| d == &id)
                        && (source == "netease" || source == "qq") && image.len() <= 512 * 1024
                    {
                        let expires = number_field(&body, "expiresInMs", 0).clamp(0, 180_000) as u64;
                        self.server_login = Some(ServerLoginInfo {
                            session_id: id,
                            source,
                            state,
                            image,
                            expires_at_ms: now_ms.saturating_add(expires),
                            shared: bool_field(&body, "shared", false),
                        });
                    }
                }
            }
            "openMenu" => {
                if self.available && self.transport_ready && !self.epoch.is_empty()
                    && string_field(&body, "epoch", "") == self.epoch
                {
                    self.menu_requested_at_ms = Some(now_ms);
                }
            }
            "joinChannel" => {
                if self.available && self.transport_ready && string_field(&body, "epoch", "") == self.epoch
                    && !self.joined && !self.pending.iter().any(|(_, op)| op.op == "subscribe")
                {
                    self.join(now_ms);
                }
            }
            "snapshot" => {
                if number_field(&body, "revision", -1) < self.revision {
                    if self.pending_op(&rid) == Some("ping") {
                        self.pending_retain_remove(&rid);
                    }
                    return Ok(());
                }
                if self.account_sharing && body.get("accounts").is_some() {
                    self.accounts = match body.get("accounts").and_then(Value::as_array) {
                        Some(arr) => arr.iter().take(2).filter_map(|row| {
                            let source = string_field(row, "source", "");
                            if source != "netease" && source != "qq" {
                                return None;
                            }
                            let grace = number_field(row, "graceRemainingMs", 0).clamp(0, 300_000) as u64;
                            let contributor: String = string_field(row, "contributorName", "").chars().take(64).collect();
                            Some(SharedAccountInfo {
                                source,
                                generation: string_field(row, "generation", ""),
                                state: string_field(row, "state", "checking"),
                                contributor,
                                own: bool_field(row, "ownContribution", false),
                                can_share: bool_field(row, "canShare", false),
                                can_remove: bool_field(row, "canRemove", false),
                                free: bool_field(row, "free", false),
                                grace_until_ms: now_ms.saturating_add(grace),
                                busy: bool_field(row, "busy", false),
                            })
                        }).collect(),
                        None => Vec::new(),
                    };
                }
                let sent = number_field(&body, "sentNanos", 0);
                if sent > 0 {
                    let now_nanos = now_ms as i128 * 1_000_000;
                    self.one_way_ms = ((now_nanos - sent as i128) / 2_000_000).clamp(0, 2000) as i64;
                }
                if self.apply_state(&body, now_ms, player)? {
                    if self.desired && bool_field(&body, "subscribed", false) {
                        self.enter(player);
                    }
                    if self.queue_revision < self.expected_queue_revision && !self.pending.iter().any(|(k, _)| k == &self.queue_request) {
                        self.request_queue(self.queue_page, now_ms);
                    }
                }
            }
            "audio" => {
                if !self.joined || !self.desired || !self.apply_state(&body, now_ms, player)? {
                    return Ok(());
                }
                if self.instance == self.playing_instance && !bool_field(&body, "refresh", false) {
                    return Ok(());
                }
                let Some(entry) = self.current.clone() else { return Ok(()) };
                let url = string_field(&body, "url", "");
                if url.is_empty() {
                    return Ok(());
                }
                let yrc = string_field(&body, "yrc", "");
                let lrc = string_field(&body, "lrc", "");
                let mut lines = if yrc.is_empty() { Vec::new() } else { parse_yrc(&yrc) };
                if lines.is_empty() && !lrc.is_empty() {
                    lines = parse_lrc(&lrc);
                }
                self.lyrics = if lines.is_empty() { None } else { Some(Lyrics::new(lines, "server")) };
                self.playing_instance = self.instance.clone();

                let atomics = self.clock_atomics.clone();
                let start_at = move || {
                    let pos = atomics.position.load(Ordering::Relaxed);
                    let dur = atomics.duration.load(Ordering::Relaxed);
                    let paused = atomics.paused.load(Ordering::Relaxed);
                    let ready = atomics.ready.load(Ordering::Relaxed);
                    let extra = if !paused && ready {
                        let now = monotonic_ms();
                        now.saturating_sub(atomics.sampled_at_ms.load(Ordering::Relaxed)) as i64
                    } else { 0 };
                    (pos + extra).clamp(0, dur)
                };
                let atomics2 = self.clock_atomics.clone();
                let locally_paused_atomic = self.locally_paused_atomic.clone();
                let paused_fn = move || atomics2.paused.load(Ordering::Relaxed) || locally_paused_atomic.load(Ordering::Relaxed);
                if let Some(track) = entry.track.to_local_track() {
                    player.play_server_track(track, url, Arc::new(start_at), Arc::new(paused_fn), entry.entry_id);
                }
            }
            "prefetchAudio" => {
                if !self.joined || !self.desired || string_field(&body, "instance", "") != self.instance
                    || number_field(&body, "revision", -1) < self.revision
                {
                    return Ok(());
                }
                let entry_id = string_field(&body, "entryId", "");
                let Some(track_val) = body.get("track").filter(|v| !v.is_null()) else { return Ok(()) };
                let track: MessageTrack = serde_json::from_value(track_val.clone()).map_err(|_| protocol::ProtocolError::InvalidJson)?;
                if entry_id.is_empty()
                    || (self.queue_revision == self.queue_version(&body) && self.queue_page == 0
                        && self.queue.first().map(|q| q.entry_id.as_str()) != Some(entry_id.as_str()))
                {
                    return Ok(());
                }
                let url = string_field(&body, "url", "");
                if !url.is_empty() {
                    if let Some(local) = track.to_local_track() {
                        player.prefetch_server_track(local, url, entry_id);
                    }
                }
            }
            "queuePage" => {
                if rid == self.queue_request && self.pending_op(&rid) == Some("queue") {
                    let received_revision = self.queue_version(&body);
                    if received_revision >= self.queue_revision.max(self.expected_queue_revision) {
                        self.queue_revision = received_revision;
                        self.before_page_ms = if body.get("beforePageMs").is_some() {
                            Some(number_field(&body, "beforePageMs", 0).max(0))
                        } else { None };
                        let arr = body.get("entries").and_then(Value::as_array).ok_or(protocol::ProtocolError::InvalidJson)?;
                        self.queue = arr.iter().filter_map(|v| serde_json::from_value::<MessageEntry>(v.clone()).ok()).collect();
                        self.queue_page = number_field(&body, "page", 0) as i64;
                        self.queue_total = number_field(&body, "total", 0) as i64;
                        self.queue_has_next = bool_field(&body, "hasNext", false);
                    } else {
                        self.request_queue(number_field(&body, "page", 0) as i64, now_ms);
                    }
                }
            }
            "historyPage" => {
                if self.history_available && rid == self.history_request && self.pending_op(&rid) == Some("history") {
                    let received = number_field(&body, "historyRevision", -1);
                    if received >= self.history_revision.max(self.expected_history_revision) {
                        let arr = body.get("entries").and_then(Value::as_array).ok_or(protocol::ProtocolError::InvalidJson)?;
                        self.history = arr.iter().take(protocol::PAGE_SIZE).filter_map(|v| serde_json::from_value::<HistoryItem>(v.clone()).ok()).collect();
                        self.history_page = number_field(&body, "page", 0).max(0);
                        self.history_total = number_field(&body, "total", 0).max(0);
                        self.history_revision = received;
                        self.history_retry_at_ms = 0;
                    }
                }
            }
            "searchResults" => {
                if rid == self.search_request {
                    let arr = body.get("tracks").and_then(Value::as_array).ok_or(protocol::ProtocolError::InvalidJson)?;
                    self.search_results = arr.iter().filter_map(|v| serde_json::from_value::<MessageTrack>(v.clone()).ok()).collect();
                    self.search_page = number_field(&body, "page", 0);
                    self.search_has_next = bool_field(&body, "hasNext", false);
                    self.searching = false;
                }
            }
            "requestQuote" => {
                let action = self.pending_op(&rid).map(str::to_owned);
                let allowed = rid == self.quote_request || rid.starts_with("cmd:")
                    || (bool_field(&body, "updated", false) && matches!(action.as_deref(), Some("confirmRequest" | "request")));
                if self.joined && allowed {
                    let song_id = number_field(&body, "songId", 0);
                    let song = SongRef::from_body(&body).map_err(|_| protocol::ProtocolError::InvalidSongRef)?;
                    let expires = number_field(&body, "expiresInMs", 60_000).clamp(0, 60_000) as u64;
                    let same_ref = self.quoted_song_ref.as_ref() == Some(&song);
                    self.pending_request = Some(RequestConfirmation {
                        quote_id: string_field(&body, "quoteId", ""),
                        song_id,
                        song_name: if same_ref { self.quoted_song_name.clone() } else { String::new() },
                        amount: string_field(&body, "amount", "0"),
                        currency: string_field(&body, "currencyName", "KU\u{5e01}"),
                        expires_at_ms: now_ms.saturating_add(expires),
                        remote: true,
                        source: song.source,
                        native_id: song.native_id,
                        contribution: string_field(&body, "discountReason", "") == "contribution",
                        updated: bool_field(&body, "updated", false),
                    });
                    self.quote_request.clear();
                    self.requesting_song = false;
                    self.request_feedback.clear();
                    self.pending_personal = None;
                }
            }
            "result" => {
                let action = self.pending_op(&rid).map(str::to_owned);
                let ok = bool_field(&body, "ok", false);
                let text = string_field(&body, "message", "");
                keep_pending = bool_field(&body, "pending", false);
                if keep_pending && (rid.trim().is_empty() || (rid != self.payment_request && action.as_deref() != Some("confirmRequest") && action.as_deref() != Some("request"))) {
                    return Ok(());
                }
                if !text.is_empty() && !(action.as_deref() == Some("subscribe") && ok && !self.request_feedback.is_empty()) {
                    self.status = text.clone();
                }
                if action.as_deref() == Some("subscribe") {
                    if ok && self.desired {
                        self.enter(player);
                        self.remember(true);
                    } else if !ok {
                        self.desired = false;
                    }
                }
                if action.as_deref() == Some("search") && rid == self.search_request {
                    self.searching = false;
                }
                if !rid.is_empty() && (rid == self.payment_request || keep_pending) {
                    self.payment_feedback(&rid, &body, now_ms);
                } else if self.payment_request.is_empty()
                    && matches!(action.as_deref(), Some("quoteRequest" | "confirmRequest" | "request"))
                {
                    self.requesting_song = false;
                    self.request_feedback = text;
                    self.request_feedback_until_ms = now_ms.saturating_add(15_000);
                }
            }
            _ => {}
        }
        if !rid.is_empty() && !keep_pending {
            self.pending_retain_remove(&rid);
        }
        Ok(())
    }

    fn payment_feedback(&mut self, rid: &str, body: &Value, now_ms: u64) {
        if !self.payment_request.is_empty() && self.payment_request != rid {
            self.pending_retain_remove(&self.payment_request.clone());
        }
        let waiting = bool_field(body, "pending", false);
        self.payment_request = if waiting { rid.to_owned() } else { String::new() };
        if !waiting {
            self.last_receipt = rid.to_owned();
            self.pending_retain_remove(&rid.to_owned());
        }
        self.requesting_song = waiting;
        self.request_feedback = string_field(body, "message", "");
        self.request_feedback_until_ms = now_ms.saturating_add(15_000);
        self.status = self.request_feedback.clone();
    }

    fn pending_op(&self, rid: &str) -> Option<&str> {
        self.pending.iter().find(|(k, _)| k == rid).map(|(_, op)| op.op.as_str())
    }

    fn pending_retain_remove(&mut self, rid: &str) {
        self.pending.retain(|(k, _)| k != rid);
    }

    fn queue_version(&self, body: &Value) -> i64 {
        number_field(body, "queueRevision", number_field(body, "revision", -1))
    }

    fn apply_state(&mut self, body: &Value, now_ms: u64, player: &dyn ServerPlayer) -> Result<bool, protocol::ProtocolError> {
        let rev = number_field(body, "revision", -1);
        if rev < self.revision {
            return Ok(false);
        }
        self.revision = rev;
        let next_instance = string_field(body, "instance", "");
        if self.instance != next_instance {
            self.instance = next_instance;
            self.playing_instance.clear();
            self.retried_instance.clear();
            self.lyrics = None;
            if self.joined {
                player.stop();
            }
        }
        self.current = match body.get("current") {
            Some(v) if !v.is_null() => Some(serde_json::from_value(v.clone()).map_err(|_| protocol::ProtocolError::InvalidJson)?),
            _ => None,
        };
        self.automatic = bool_field(&body, "automatic", false);
        self.expected_queue_revision = self.expected_queue_revision.max(self.queue_version(body));
        if self.history_available {
            self.expected_history_revision = self.expected_history_revision.max(number_field(body, "historyRevision", 0));
            self.history_total = number_field(body, "historySize", self.history_total);
        }
        let paused = bool_field(&body, "paused", false);
        let ready = bool_field(&body, "ready", false);
        let position = number_field(&body, "positionMs", 0) + if !paused && ready { self.one_way_ms } else { 0 };
        let duration = self.current.as_ref().map(|c| c.track.duration_ms).unwrap_or(0);
        self.set_playback_clock(PlaybackClock { position, sampled_at_ms: now_ms, duration, paused, ready });
        self.listeners = number_field(&body, "listeners", 0);
        self.votes = number_field(&body, "votes", 0);
        self.votes_required = number_field(&body, "votesRequired", 1);
        self.queue_total = number_field(&body, "queueSize", self.queue_total);
        Ok(true)
    }

    pub fn expected_position(&self) -> i64 {
        self.expected_position_at(monotonic_ms())
    }

    pub fn expected_position_at(&self, now_ms: u64) -> i64 {
        let s = self.playback_clock;
        let extra = if !s.paused && s.ready { now_ms.saturating_sub(s.sampled_at_ms) as i64 } else { 0 };
        (s.position + extra).clamp(0, s.duration)
    }

    pub fn tick(&mut self, player: &dyn ServerPlayer) {
        self.tick_at(monotonic_ms(), player);
    }

    pub fn tick_at(&mut self, now_ms: u64, player: &dyn ServerPlayer) {
        if !self.requesting_song && now_ms >= self.request_feedback_until_ms {
            self.request_feedback.clear();
        }
        let expired: Vec<String> = self.pending.iter()
            .filter(|(id, op)| id != &self.payment_request && now_ms.saturating_sub(op.at_ms) > 60_000)
            .map(|(id, _)| id.clone()).collect();
        if !expired.is_empty() {
            if self.payment_request.is_empty() && expired.iter().any(|id| matches!(self.pending_op(id), Some("quoteRequest" | "confirmRequest" | "request"))) {
                self.requesting_song = false;
            }
            if expired.iter().any(|id| id == &self.search_request) {
                self.searching = false;
            }
            self.pending.retain(|(id, _)| !expired.contains(id));
            if self.payment_request.is_empty() {
                self.status = "Server music request timed out".to_owned();
            }
        }
        if self.pending_request.as_ref().is_some_and(|q| now_ms >= q.expires_at_ms) {
            self.pending_request = None;
            self.status = "The song request confirmation expired; please select the song again".to_owned();
        }
        let interval = if self.compact_snapshots && !self.joined { 10_000 } else { 2_000 };
        if self.available && self.transport_ready && now_ms.saturating_sub(self.last_ping_ms) > interval {
            self.last_ping_ms = now_ms;
            self.send("ping", json!({ "sentNanos": (now_ms as i128 * 1_000_000) as i64 }));
            if self.last_received_ms > 0 && now_ms.saturating_sub(self.last_received_ms) > 30_000 {
                self.restore_personal(false, player);
                self.available = false;
                self.status = "Server music is not available".to_owned();
            }
        }
        if !self.available && self.transport_ready && now_ms.saturating_sub(self.last_ping_ms) > 5_000 {
            self.last_ping_ms = now_ms;
            self.hello();
        }
        if !self.joined || self.playing_instance.is_empty() || self.playing_instance != self.instance {
            return;
        }
        let state = player.state();
        if state == PlayState::Error && self.retried_instance != self.instance && self.transport_ready {
            if !self.send("refreshAudio", json!({ "instance": self.instance })).is_empty() {
                self.retried_instance = self.instance.clone();
            }
        }
        if now_ms.saturating_sub(self.last_sync_ms) < 1_000 || state == PlayState::Loading || state == PlayState::Error {
            return;
        }
        self.last_sync_ms = now_ms;
        let should_pause = self.playback_clock.paused || self.locally_paused;
        let expected = self.expected_position_at(now_ms);
        let pos = player.position_ms();
        if should_pause && state == PlayState::Playing {
            player.toggle_pause();
        } else if !should_pause && expected < self.playback_clock.duration
            && (state == PlayState::Paused || (pos - expected).abs() > 750)
        {
            player.sync_to(expected, true);
        }
    }

    pub fn join(&mut self, now_ms: u64) {
        if !self.available {
            self.status = "Server music is not available".to_owned();
            return;
        }
        self.desired = true;
        self.status = "Joining server music...".to_owned();
        self.send("subscribe", json!({}));
        let _ = now_ms;
    }

    pub fn leave(&mut self, now_ms: u64, player: &dyn ServerPlayer) {
        self.cancel_song_request(now_ms);
        self.desired = false;
        self.remember(false);
        self.send("unsubscribe", json!({}));
        self.restore_personal(false, player);
        self.status = "Not joined".to_owned();
    }

    fn enter(&mut self, player: &dyn ServerPlayer) {
        if self.joined {
            return;
        }
        let supports_qq = self.sources.contains(&MusicSource::Qq);
        player.set_server_channel(true, supports_qq);
        let (queue, index) = player.queue_and_index();
        let pos = player.position_ms();
        let st = player.state();
        let paused = st == PlayState::Paused;
        let active = st == PlayState::Playing || st == PlayState::Paused || st == PlayState::Loading;
        self.personal = Some(PersonalSnapshot { queue, index, position: pos, paused, active });
        player.stop();
        self.joined = true;
        self.set_locally_paused(false);
    }

    fn restore_personal(&mut self, pause: bool, player: &dyn ServerPlayer) {
        let saved = self.personal.take();
        if self.joined {
            player.stop();
            player.clear_server_prefetch();
            if let Some(s) = saved {
                player.restore_queue(s.queue, s.index, s.position, pause || s.paused, s.active);
            }
        }
        self.joined = false;
        self.set_locally_paused(false);
        self.lyrics = None;
        self.playing_instance.clear();
        self.pending_personal = None;
        self.pending_request = None;
        self.quote_request.clear();
        self.requesting_song = !self.payment_request.is_empty();
        player.set_server_channel(false, true);
    }

    fn remember(&mut self, value: bool) {
        if self.server_id.is_empty() {
            return;
        }
        self.settings.insert(self.server_id.clone(), value.to_string());
        self.save_settings();
    }

    fn save_settings(&mut self) {
        let text = format!("#Dango Music channel preferences\n{}", self.settings.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>());
        self.settings_dirty_content = Some(text);
    }

    fn hello(&mut self) {
        self.send("hello", json!({
            "openMenu": true,
            "chatJoin": true,
            "multiSource": true,
            "serverLogin": true,
            "accountSharing": true,
            "compactSnapshots": true,
            "paymentStatus": true,
        }));
    }

    fn send(&mut self, msg_type: &str, body: Value) -> String {
        if !self.transport_ready {
            return String::new();
        }
        if self.pending.len() >= MAX_PENDING {
            return String::new();
        }
        let id = uuid_v4();
        if msg_type != "refreshAudio" {
            self.pending.push((id.clone(), PendingOp { op: msg_type.to_owned(), at_ms: monotonic_ms() }));
        }
        let Ok(frame_list) = frames(&message(msg_type, &id, body)) else {
            self.pending_retain_remove(&id);
            return String::new();
        };
        if self.outbox.len() + frame_list.len() > 1024 {
            self.pending_retain_remove(&id);
            return String::new();
        }
        self.outbox.extend(frame_list);
        id
    }

    fn send_timed(&mut self, msg_type: &str, body: Value, now_ms: u64) -> String {
        let id = self.send(msg_type, body);
        if !id.is_empty() && msg_type != "refreshAudio" {
            if let Some((_, op)) = self.pending.iter_mut().find(|(k, _)| k == &id) {
                op.at_ms = now_ms;
            }
        }
        id
    }

    pub fn request_queue(&mut self, page: i64, now_ms: u64) {
        if self.available {
            self.queue_request = self.send_timed("queue", json!({ "page": page.max(0) }), now_ms);
        }
    }

    pub fn queue_wait_ms(&self, index: i64, now_ms: u64) -> Option<i64> {
        let prefix = self.before_page_ms?;
        if index < 0 || index as usize >= self.queue.len() || self.queue_revision < self.expected_queue_revision {
            return None;
        }
        let mut wait = prefix + self.playback_clock.duration - self.expected_position_at(now_ms);
        for i in 0..index {
            wait += self.queue[i as usize].track.duration_ms;
        }
        Some(wait.max(0))
    }

    pub fn refresh_history(&mut self, now_ms: u64) {
        if self.history_revision < self.expected_history_revision && !self.history_loading()
            && (self.history_retry_at_ms == 0 || now_ms >= self.history_retry_at_ms)
        {
            self.request_history(self.history_page, now_ms);
        }
    }

    pub fn request_history(&mut self, page: i64, now_ms: u64) {
        if !self.available || !self.history_available || !self.transport_ready {
            return;
        }
        self.history_request = self.send_timed("history", json!({ "page": page.max(0) }), now_ms);
        self.history_retry_at_ms = now_ms.saturating_add(1_000);
    }

    pub fn search(&mut self, query: &str, page: i64, now_ms: u64) {
        if !self.available || query.trim().is_empty() {
            return;
        }
        self.last_query = query.chars().take(120).collect();
        self.search_request = self.send_timed("search", json!({
            "query": self.last_query,
            "page": page.max(0),
            "source": self.search_source.key(),
        }), now_ms);
        self.searching = !self.search_request.is_empty();
        if !self.searching {
            self.status = "Wait until you have connected to a backend server before searching".to_owned();
        }
    }

    pub fn search_page(&mut self, page: i64, now_ms: u64) {
        let q = self.last_query.clone();
        self.search(&q, page, now_ms);
    }

    pub fn select_search_source(&mut self, source: MusicSource) {
        if !self.sources.contains(&source) || source == self.search_source {
            return;
        }
        self.search_source = source;
        self.search_results.clear();
        self.search_page = 0;
        self.search_has_next = false;
        self.search_request.clear();
        self.searching = false;
        self.settings.insert(format!("source.{}", self.server_id), source.key().to_owned());
        self.save_settings();
    }

    pub fn can_request_track(&self, track: &Track) -> bool {
        track.source != MusicSource::Kugou && self.sources.contains(&track.source)
    }

    pub fn request_track(&mut self, track: &Track, now_ms: u64) {
        if !self.can_request_track(track) {
            self.status = "This source is not supported by the server channel".to_owned();
            return;
        }
        if let Ok(song) = SongRef::new(track.source.key(), &track.native_id) {
            self.request_song_ref(&song, &track.name, now_ms);
        } else {
            self.status = "This source is not supported by the server channel".to_owned();
        }
    }

    pub fn request_message_track(&mut self, track: &MessageTrack, now_ms: u64) {
        if let Ok(song) = track.song_ref() {
            if !self.sources.iter().any(|s| s.key() == song.source) {
                self.status = "This source is not supported by the server channel".to_owned();
                return;
            }
            self.request_song_ref(&song, &track.name, now_ms);
        } else {
            self.status = "This source is not supported by the server channel".to_owned();
        }
    }

    pub fn request_song_id(&mut self, song_id: i64, name: &str, now_ms: u64) {
        if let Ok(song) = SongRef::new("netease", &song_id.to_string()) {
            self.request_song_ref(&song, name, now_ms);
        }
    }

    fn request_song_ref(&mut self, song: &SongRef, name: &str, now_ms: u64) {
        let id = song.legacy_id();
        if !self.joined {
            self.status = "Join the channel before requesting a song".to_owned();
            return;
        }
        if !self.can_request {
            self.status = "You do not have permission to request songs".to_owned();
            return;
        }
        if self.requesting_song || self.pending_request.is_some() {
            self.status = "A song request is already being processed".to_owned();
            return;
        }
        if !self.transport_ready {
            self.status = "Wait until you have connected to a backend server before requesting a song".to_owned();
            return;
        }
        self.pending_personal = None;
        self.quoted_song_id = id;
        self.quoted_song_name = name.to_owned();
        self.quoted_song_ref = Some(song.clone());
        if self.remote_confirmation {
            self.status = "Getting the song request price...".to_owned();
            self.requesting_song = true;
            let mut b = Map::new();
            song.write_fields(&mut b);
            self.quote_request = self.send_timed("quoteRequest", Value::Object(b), now_ms);
            if self.quote_request.is_empty() {
                self.requesting_song = false;
                self.status = "Server music is not available".to_owned();
            }
        } else {
            self.pending_request = Some(RequestConfirmation {
                quote_id: String::new(),
                song_id: id,
                song_name: name.to_owned(),
                amount: "0".to_owned(),
                currency: "KU\u{5e01}".to_owned(),
                expires_at_ms: now_ms.saturating_add(60_000),
                remote: false,
                source: song.source.clone(),
                native_id: song.native_id.clone(),
                contribution: false,
                updated: false,
            });
        }
    }

    pub fn confirm_song_request(&mut self, now_ms: u64) {
        let Some(quote) = self.pending_request.take() else { return };
        if !self.joined || !self.available || !self.transport_ready || now_ms >= quote.expires_at_ms {
            self.status = "The song request confirmation expired; please select the song again".to_owned();
            return;
        }
        self.requesting_song = true;
        self.status = "Adding song...".to_owned();
        self.request_feedback = self.status.clone();
        let rid = if quote.remote {
            self.send_timed("confirmRequest", json!({ "quoteId": quote.quote_id }), now_ms)
        } else {
            let mut b = Map::new();
            if let Ok(song) = SongRef::new(&quote.source, &quote.native_id) {
                song.write_fields(&mut b);
            }
            self.send_timed("request", Value::Object(b), now_ms)
        };
        if rid.is_empty() {
            self.requesting_song = false;
            self.status = "Server music is not available".to_owned();
        }
    }

    pub fn cancel_song_request(&mut self, now_ms: u64) {
        let quote = self.pending_request.take();
        if quote.is_some() || !self.quote_request.is_empty() {
            self.request_feedback.clear();
        }
        if !self.quote_request.is_empty() {
            self.quote_request.clear();
            self.requesting_song = false;
        }
        if quote.as_ref().is_some_and(|q| q.remote) {
            if let Some(q) = quote {
                self.send_timed("cancelRequest", json!({ "quoteId": q.quote_id }), now_ms);
            }
        }
    }

    pub fn withdraw(&mut self, entry_id: &str, now_ms: u64) {
        self.send_timed("withdraw", json!({ "entryId": entry_id }), now_ms);
    }

    pub fn vote(&mut self, now_ms: u64) {
        if self.joined && self.can_vote {
            self.send_timed("vote", json!({ "instance": self.instance }), now_ms);
        }
    }

    pub fn toggle_pause(&mut self, player: &dyn ServerPlayer) {
        if !self.joined {
            player.toggle_pause();
            return;
        }
        self.set_locally_paused(!self.locally_paused);
        if self.locally_paused && player.state() == PlayState::Playing {
            player.toggle_pause();
        } else if !self.locally_paused && !self.playback_clock.paused {
            player.sync_to(self.expected_position(), true);
        }
    }

    /// Returns `true` when handled by the server channel (sends vote); `false` means caller should
    /// use local `MusicPlayerHandle.next()` (upstream `if (joined) vote() else MusicPlayer.next()`).
    pub fn next(&mut self, now_ms: u64) -> bool {
        if self.joined {
            self.vote(now_ms);
            true
        } else {
            false
        }
    }

    pub fn play_personal(&mut self, tracks: Vec<Track>, index: i64, player: &dyn ServerPlayer) {
        if self.joined {
            self.pending_personal = Some(PendingPersonal { tracks, index });
        } else if let Some(t) = tracks.get(index as usize).cloned() {
            let idx = index.max(0);
            let _ = t;
            player.stop();
            player.restore_queue(tracks, idx, 0, false, true);
        }
    }

    pub fn confirm_personal(&mut self, now_ms: u64, player: &dyn ServerPlayer) {
        let Some(action) = self.pending_personal.take() else { return };
        self.leave(now_ms, player);
        player.stop();
        player.restore_queue(action.tracks, action.index, 0, false, true);
    }

    pub fn cancel_personal(&mut self) {
        self.pending_personal = None;
    }

    pub fn close_server_login(&mut self, now_ms: u64) {
        let Some(login) = self.server_login.take() else { return };
        self.dismissed_logins.push_back(login.session_id.clone());
        while self.dismissed_logins.len() > MAX_DISMISSED_LOGINS {
            self.dismissed_logins.pop_front();
        }
        self.send_timed("cancelLogin", json!({ "sessionId": login.session_id, "source": login.source }), now_ms);
    }

    pub fn share_account(&mut self, account: &SharedAccountInfo, now_ms: u64) {
        if !self.account_sharing || !account.can_share || account.busy || self.server_login.is_some() {
            return;
        }
        self.send_timed("contributeAccount", json!({ "source": account.source, "generation": account.generation }), now_ms);
    }

    pub fn withdraw_account(&mut self, account: &SharedAccountInfo, now_ms: u64) {
        if !self.account_sharing || !account.can_remove || account.busy {
            return;
        }
        self.send_timed("withdrawAccount", json!({ "source": account.source, "generation": account.generation }), now_ms);
    }

}

fn body_payment_clone(payment: &Value) -> Value {
    payment.clone()
}

fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let mut sep = None;
        let mut escaped = false;
        for (i, ch) in line.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '=' || ch == ':' || ch == ' ' || ch == '\t' {
                sep = Some(i);
                break;
            }
        }
        if let Some(idx) = sep {
            let key = line[..idx].replace("\\=", "=").replace("\\:", ":").replace("\\\\", "\\");
            let value = line[idx + 1..].trim_start_matches([' ', '\t', '=', ':']).replace("\\=", "=").replace("\\:", ":");
            out.insert(key, value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct MockPlayerState {
        queue: Vec<Track>,
        index: i64,
        pos: i64,
        state: PlayState,
        server_played: Vec<(i64, String, String)>,
        prefetched: Vec<String>,
        stops: u32,
        toggles: u32,
        syncs: Vec<(i64, bool)>,
        restored: Vec<(usize, i64, i64, bool, bool)>,
        server_channel: bool,
        restored_done: bool,
    }

    impl Default for MockPlayerState {
        fn default() -> Self {
            Self { queue: Vec::new(), index: -1, pos: 0, state: PlayState::Stopped, server_played: Vec::new(), prefetched: Vec::new(), stops: 0, toggles: 0, syncs: Vec::new(), restored: Vec::new(), server_channel: false, restored_done: false }
        }
    }

    struct MockPlayer(Mutex<MockPlayerState>);

    impl MockPlayer {
        fn new() -> Self {
            Self(Mutex::new(MockPlayerState { state: PlayState::Stopped, ..Default::default() }))
        }
    }

    impl ServerPlayer for MockPlayer {
        fn stop(&self) {
            let mut g = self.0.lock().unwrap();
            g.stops += 1;
            g.state = PlayState::Stopped;
            g.pos = 0;
        }
        fn play_server_track(&self, track: Track, url: String, _: Arc<dyn Fn() -> i64 + Send + Sync>, _: Arc<dyn Fn() -> bool + Send + Sync>, entry_id: String) {
            let mut g = self.0.lock().unwrap();
            g.queue = vec![track.clone()];
            g.index = 0;
            g.server_played.push((track.id, url, entry_id));
            g.state = PlayState::Playing;
        }
        fn prefetch_server_track(&self, _: Track, _: String, entry_id: String) {
            self.0.lock().unwrap().prefetched.push(entry_id);
        }
        fn clear_server_prefetch(&self) {}
        fn toggle_pause(&self) {
            let mut g = self.0.lock().unwrap();
            g.toggles += 1;
            g.state = if g.state == PlayState::Playing { PlayState::Paused } else { PlayState::Playing };
        }
        fn sync_to(&self, pos_ms: i64, play: bool) {
            let mut g = self.0.lock().unwrap();
            g.syncs.push((pos_ms, play));
            g.pos = pos_ms;
            g.state = if play { PlayState::Playing } else { PlayState::Paused };
        }
        fn state(&self) -> PlayState {
            self.0.lock().unwrap().state
        }
        fn position_ms(&self) -> i64 {
            self.0.lock().unwrap().pos
        }
        fn queue_and_index(&self) -> (Vec<Track>, i64) {
            let g = self.0.lock().unwrap();
            (g.queue.clone(), g.index)
        }
        fn restore_queue(&self, tracks: Vec<Track>, index: i64, pos_ms: i64, paused: bool, active: bool) {
            let mut g = self.0.lock().unwrap();
            g.restored.push((tracks.len(), index, pos_ms, paused, active));
            g.queue = tracks;
            g.index = if active { index } else { -1 };
            g.pos = if active { pos_ms } else { 0 };
            g.state = if !active { PlayState::Stopped } else if paused { PlayState::Paused } else { PlayState::Loading };
            g.restored_done = true;
        }
        fn set_server_channel(&self, active: bool, _: bool) {
            self.0.lock().unwrap().server_channel = active;
        }
    }

    fn decode_sent(outbox: Vec<Vec<u8>>) -> Vec<Value> {
        let mut asm = Assembler::new();
        outbox.into_iter().filter_map(|f| asm.accept(&f).ok().flatten()).collect()
    }

    struct Harness {
        music: ServerMusic,
        player: MockPlayer,
        now: u64,
        server_id: String,
        dir: PathBuf,
    }

    impl Harness {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("mineku-sm-test-{}", uuid_v4()));
            std::fs::create_dir_all(&dir).ok();
            let mut music = ServerMusic::new();
            music.set_settings_file(dir.join("server-music.properties"));
            Self { music, player: MockPlayer::new(), now: 100_000, server_id: uuid_v4(), dir }
        }

        fn welcome(&mut self, epoch: &str, confirmation: bool, history: bool) -> Vec<Value> {
            self.music.connection_opened();
            self.music.play_ready(self.now);
            self.music.drain_outbox(1024);
            self.deliver("welcome", json!({
                "epoch": epoch, "channelName": "Test channel", "playerId": "player",
                "canRequest": true, "canVote": true, "requestConfirmation": confirmation, "history": history,
            }), "");
            decode_sent(self.music.drain_outbox(1024))
        }

        fn deliver(&mut self, msg_type: &str, mut body: Value, rid: &str) {
            body.as_object_mut().unwrap().insert("serverId".into(), Value::String(self.server_id.clone()));
            let bytes = frames(&message(msg_type, rid, body)).unwrap();
            for f in bytes {
                self.music.receive_at(&f, self.now, &self.player);
            }
        }

        fn send_join(&mut self) {
            self.music.join(self.now);
            let sent = decode_sent(self.music.drain_outbox(1024));
            let sub = sent.iter().find(|m| m["type"] == "subscribe").unwrap();
            let rid = sub["requestId"].as_str().unwrap().to_owned();
            self.deliver("result", json!({ "ok": true, "message": "Joined server music" }), &rid);
            self.music.drain_outbox(1024);
        }

        fn last_request_id(&mut self, msg_type: &str) -> String {
            let sent = decode_sent(self.music.drain_outbox(1024));
            sent.into_iter().filter(|m| m["type"] == msg_type).last()
                .map(|m| m["requestId"].as_str().unwrap().to_owned()).unwrap_or_default()
        }
    }

    #[test]
    fn hello_first_visit_subscription_and_channel_join_leave_restore() {
        let mut h = Harness::new();
        // Seed personal queue with inactive track (upstream restoreQueue(..., active=false)).
        let personal_track = Track::new(101, "Personal".into(), vec!["A".into()], 180_000, "".into(), MusicSource::Netease, "101".into(), "".into(), "".into());
        h.player.0.lock().unwrap().queue = vec![personal_track];
        h.player.0.lock().unwrap().index = 0;

        // First visit does not auto-join.
        h.welcome("first", false, false);
        assert!(h.music.available);
        assert!(!h.music.joined);

        // Duplicate joinChannel frames coalesce into one subscribe; join restores on leave.
        h.music.server_login = None;
        h.deliver("joinChannel", json!({"epoch": "first"}), "");
        h.deliver("joinChannel", json!({"epoch": "first"}), "");
        let sent = decode_sent(h.music.drain_outbox(1024));
        assert_eq!(sent.iter().filter(|m| m["type"] == "subscribe").count(), 1);
        let rid = sent[0]["requestId"].as_str().unwrap().to_owned();
        h.deliver("result", json!({"ok": true}), &rid);
        assert!(h.music.joined);
        assert!(h.player.0.lock().unwrap().server_channel);

        h.music.toggle_pause(&h.player);
        assert!(h.music.locally_paused);
        h.deliver("joinChannel", json!({"epoch": "first"}), "");
        assert_eq!(decode_sent(h.music.drain_outbox(1024)).len(), 0);
        h.music.leave(h.now, &h.player);
        assert!(!h.music.joined);
        assert!(!h.player.0.lock().unwrap().server_channel);
        assert_eq!(h.player.0.lock().unwrap().restored.last().unwrap().4, false);

        // Remembered subscription across disconnect for same serverId, separate for new serverId.
        h.music.join(h.now);
        let rid = h.last_request_id("subscribe");
        h.deliver("result", json!({"ok": true}), &rid);
        assert!(h.music.joined);
        h.music.disconnected(&h.player);
        h.music.drain_outbox(1024);
        let welcome_sent = h.welcome("first", false, false);
        assert!(welcome_sent.iter().any(|m| m["type"] == "subscribe"));
        std::fs::remove_dir_all(&h.dir).ok();
    }

    #[test]
    fn remembered_subscription_persists_across_disconnect() {
        let mut h = Harness::new();
        h.welcome("first", false, false);
        h.send_join();
        h.music.disconnected(&h.player);
        // Persist settings synchronously like background writer would.
        let (path, text) = h.music.take_settings_write().unwrap();
        std::fs::write(&path, text).unwrap();
        h.music.settings_loaded = false;

        // New ServerMusic instance reading same properties file auto-subscribes on welcome.
        let mut fresh = ServerMusic::new();
        fresh.set_settings_file(path);
        fresh.connection_opened();
        fresh.play_ready(h.now);
        fresh.drain_outbox(1024);
        let msg = json!({ "epoch": "first", "serverId": h.server_id });
        let body: Value = {
            let mut b = msg;
            b["channelName"] = json!("Test");
            b
        };
        for f in frames(&message("welcome", "", body)).unwrap() {
            fresh.receive_at(&f, h.now, &h.player);
        }
        let sent = decode_sent(fresh.drain_outbox(1024));
        assert!(sent.iter().any(|m| m["type"] == "subscribe"));
        std::fs::remove_dir_all(&h.dir).ok();
    }

    #[test]
    fn history_on_demand_out_of_order_and_queue_wait_estimate_match_upstream() {
        let mut h = Harness::new();
        h.welcome("first", true, true);
        h.send_join();
        h.deliver("snapshot", json!({"revision": 2, "historyRevision": 2}), "");
        assert!(!decode_sent(h.music.drain_outbox(1024)).iter().any(|m| m["type"] == "history"));
        h.music.refresh_history(h.now);
        h.music.refresh_history(h.now);
        let rid = h.last_request_id("history");
        assert!(h.music.history_loading());
        assert!(!h.music.history_current());
        h.deliver("historyPage", json!({
            "historyRevision": 2, "page": 0, "total": 21,
            "entries": [{ "track": {"id":42,"name":"T42","artists":["A"],"durationMs":180000,"coverUrl":""}, "requesterName": "A", "playedAt": 1000, "automatic": false }]
        }), &rid);
        assert!(!h.music.history_loading());
        assert!(h.music.history_current());
        h.music.refresh_history(h.now);
        assert!(decode_sent(h.music.drain_outbox(1024)).is_empty());

        // Queue estimate uses beforePageMs and ignores stale queue pages.
        let first_q = h.last_request_id("queue"); // empty (already drained on welcome)
        let _ = first_q;
        h.music.request_queue(1, h.now);
        let qrid = h.last_request_id("queue");
        h.deliver("queuePage", json!({
            "page": 1, "total": 22, "queueRevision": 4, "beforePageMs": 3600000,
            "entries": [
                {"entryId":"e1","requesterId":"a","requesterName":"A","track":{"id":1,"name":"T","artists":["A"],"durationMs":180000,"coverUrl":""}},
                {"entryId":"e2","requesterId":"a","requesterName":"A","track":{"id":2,"name":"T2","artists":["A"],"durationMs":180000,"coverUrl":""}}
            ]
        }), &qrid);
        h.deliver("snapshot", json!({"revision": 6, "queueRevision": 4, "paused": true, "ready": true, "positionMs": 12000, "instance": "inst", "current": {"entryId": "cur", "track": {"id": 50, "name": "Cur", "durationMs": 180000}}}), "");
        // queue has 2 items: prefix 3600000 + remaining (180000-12000=168000) = 3768000; next adds 180000 -> 3948000.
        assert_eq!(h.music.queue_wait_ms(0, h.now), Some(3768000));
        assert_eq!(h.music.queue_wait_ms(1, h.now), Some(3948000));
        assert_eq!(h.music.queue_wait_ms(2, h.now), None);
        std::fs::remove_dir_all(&h.dir).ok();
    }

    #[test]
    fn paid_quote_flow_cancel_expiry_and_pending_payment_receipts() {
        let mut h = Harness::new();
        h.welcome("first", true, false);
        h.send_join();
        h.music.drain_outbox(1024);
        h.music.request_song_id(101, "Synthetic selection", h.now);
        let qrid = h.last_request_id("quoteRequest");
        assert_eq!(h.music.pending_request, None);
        h.deliver("requestQuote", json!({
            "quoteId": "synthetic-quote", "songId": 101, "amount": "12.5", "currencyName": "KU币", "expiresInMs": 60000
        }), &qrid);
        let q = h.music.pending_request.clone().unwrap();
        assert_eq!(q.amount, "12.5");
        assert_eq!(q.currency, "KU币");
        assert_eq!(q.song_name, "Synthetic selection");
        h.music.drain_outbox(1024);
        h.music.confirm_song_request(h.now);
        h.music.confirm_song_request(h.now);
        let sent = decode_sent(h.music.drain_outbox(1024));
        assert_eq!(sent.iter().filter(|m| m["type"] == "confirmRequest").count(), 1);
        let crid = sent[0]["requestId"].as_str().unwrap().to_owned();

        // Pending payment result stays requesting_song and survives 60s timeout.
        h.deliver("result", json!({"ok": false, "pending": true, "message": "Synthetic pending receipt"}), &crid);
        assert!(h.music.requesting_song);
        assert_eq!(h.music.request_feedback, "Synthetic pending receipt");
        h.music.tick_at(h.now + 61_000, &h.player);
        assert!(h.music.requesting_song);
        h.deliver("result", json!({"ok": true, "message": "Synthetic completed receipt"}), &crid);
        assert!(!h.music.requesting_song);
        assert_eq!(h.music.request_feedback, "Synthetic completed receipt");

        // Expired quote sends nothing.
        h.music.drain_outbox(1024);
        h.music.request_song_id(102, "", h.now);
        let qrid2 = h.last_request_id("quoteRequest");
        h.deliver("requestQuote", json!({"quoteId":"q2","songId":102,"expiresInMs":0}), &qrid2);
        h.music.confirm_song_request(h.now + 1);
        assert!(decode_sent(h.music.drain_outbox(1024)).is_empty());

        // Legacy free server local confirmation + cancelRequest for remote.
        h.music.configuration_phase();
        h.welcome("first", false, false);
        h.send_join();
        h.music.drain_outbox(1024);
        h.music.request_song_id(101, "Free", h.now);
        assert_eq!(h.music.pending_request.as_ref().unwrap().amount, "0");
        h.music.cancel_song_request(h.now);
        assert!(h.music.pending_request.is_none());
        std::fs::remove_dir_all(&h.dir).ok();
    }

    #[test]
    fn playback_clock_snapshot_monotonicity_and_drift_sync() {
        let mut h = Harness::new();
        h.welcome("first", false, false);
        h.send_join();
        h.deliver("snapshot", json!({
            "revision": 10, "instance": "song-a", "positionMs": 5000, "paused": false, "ready": true, "listeners": 4,
            "current": {"entryId": "e1", "track": {"id": 1, "name": "A", "durationMs": 200000}}
        }), "");
        assert_eq!(h.music.expected_position_at(h.now), 5000);
        assert_eq!(h.music.expected_position_at(h.now + 1000), 6000);
        h.deliver("snapshot", json!({"revision": 9, "instance": "song-a", "listeners": 2}), "");
        assert_eq!(h.music.listeners, 4);

        // Drift > 750ms triggers syncTo on tick.
        h.deliver("audio", json!({
            "revision": 11, "instance": "song-a", "positionMs": 0, "paused": false, "ready": true,
            "url": "https://m10.music.126.net/song.mp3", "lrc": "[00:00.00] hi",
            "current": {"entryId": "e9", "track": {"id": 99, "name": "A", "durationMs": 200000}}
        }), "");
        h.now += 2_000;
        // Simulate local player position drifted by 5s.
        h.player.0.lock().unwrap().pos = 7_000;
        h.player.0.lock().unwrap().state = PlayState::Playing;
        h.music.last_sync_ms = h.now - 1_500;
        h.music.tick_at(h.now, &h.player);
        assert!(h.player.0.lock().unwrap().syncs.iter().any(|(p, play)| *p >= 1990 && *p <= 2100 && *play));
        assert!(h.music.lyrics.is_some());

        // Pause freezes clock and disconnect resets to 0.
        h.deliver("snapshot", json!({"revision": 12, "instance": "song-a", "positionMs": 7000, "paused": true, "ready": true, "current": {"entryId": "e1", "track": {"id": 1, "name": "A", "durationMs": 200000}}}), "");
        assert_eq!(h.music.expected_position_at(h.now + 9_999), 7000);
        h.music.disconnected(&h.player);
        assert_eq!(h.music.expected_position_at(h.now), 0);
        std::fs::remove_dir_all(&h.dir).ok();
    }

    #[test]
    fn configuration_phase_preserves_quote_and_login_and_menu_one_shot() {
        let mut h = Harness::new();
        h.welcome("first", true, false);
        h.send_join();
        h.music.request_song_id(101, "Sel", h.now);
        let qrid = h.last_request_id("quoteRequest");
        h.deliver("requestQuote", json!({"quoteId":"q1","songId":101,"amount":"5","expiresInMs":60000}), &qrid);
        let original = h.music.pending_request.clone().unwrap();

        // Server login QR arrives and survives configurationPhase, dismissed once.
        h.music.admin = true;
        h.deliver("serverLogin", json!({"sessionId":"s1","source":"netease","state":"waiting","image":"data:image/png;base64,xx","expiresInMs":180000}), "");
        assert!(h.music.server_login.is_some());
        h.music.configuration_phase();
        h.welcome("first", true, false);
        assert_eq!(h.music.pending_request, Some(original));
        assert!(h.music.server_login.is_some());

        // openMenu one-shot with 2s validity, epoch check.
        h.deliver("openMenu", json!({"epoch":"wrong"}), "");
        assert!(!h.music.consume_menu_request(h.now));
        h.deliver("openMenu", json!({"epoch":"first"}), "");
        assert!(h.music.consume_menu_request(h.now));
        assert!(!h.music.consume_menu_request(h.now));

        // Incompatible JSON body field type must never panic and sets fallback status.
        h.music.drain_outbox(1024);
        h.deliver("snapshot", json!({"revision": 99, "current": "not-an-object"}), "");
        assert_eq!(h.music.status, "Incompatible server music response");
        std::fs::remove_dir_all(&h.dir).ok();
    }
}
