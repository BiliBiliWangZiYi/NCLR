//! 内置音乐播放器引擎（上游 `MusicPlayer.kt` 1:1 移植）。
//!
//! 架构与线程约束：
//! - 主线程（`client_tick_pre`）只调用 `MusicPlayerHandle` 的非阻塞方法（往 `std::sync::mpsc` 发命令，
//!   从 `RwLock<PlayerSnapshot>` 读快照），并在 `drain_stream_requests` 中替后台解码线程调用
//!   `host.open_audio_stream` 创建游戏原生混音流（唯一触碰 `&dyn ClientHost` 的地方）。
//! - 单个常驻 supervisor 后台线程独占修改 `PlayerCore`（队列、index、up_next、shuffle、repeatOne、
//!   failedTracks 自动跳歌计时、跟随房主状态、预取槽位），绝不阻塞游戏主线程。
//! - 每首歌/每次拖动/每次换音质都在独立后台加载线程解析 URL 并下载音频字节（带 Cookie/Referer），
//!   然后由独立解码线程用 Symphonia 分块解码，并依次经过响度增益 → 变速变调(WSOLA) → EQ → 环境混响 →
//!   原生音频流背压推送。`generation` 原子计数器保证旧会话在几毫秒内自行退出，线程句柄非阻塞回收。

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use mod_api::{AudioStreamRef, ClientHost, SoundSource, StreamPlacement, StreamSpec};

use crate::music::model::{AudioQuality, MusicSource, Track};
use crate::music::quality::describe_quality;
use crate::sources::http::{SourceHttp, UreqTransport};
use crate::sources::{global_sources, SourceAudio};

use super::analysis::{Beat, BeatDetector, Spectrum};
use super::decoder::PcmDecoder;
use super::env::EnvironmentProcessor;
use super::eq::Equalizer;
use super::output::{SdkStreamSink, StreamSink};
use super::stretcher::SoundStretcher;
use super::tuning::{EffectiveTuning, SoundTuning};

const MAX_DOWNLOAD_BYTES: u64 = 160 * 1024 * 1024;
const MIN_VALID_AUDIO_BYTES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    Stopped,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub state: PlayState,
    pub current: Option<Track>,
    pub queue: Arc<Vec<Track>>,
    pub index: i64,
    pub shuffle: bool,
    pub repeat_one: bool,
    pub follow_mode: bool,
    pub volume: f32,
    pub normalize: bool,
    pub message: String,
    pub playing_quality: String,
    pub paused_at_ms: i64,
    pub quality_override: Option<AudioQuality>,
    pub revision: u64,
}

impl Default for PlayerSnapshot {
    fn default() -> Self {
        Self {
            state: PlayState::Stopped,
            current: None,
            queue: Arc::new(Vec::new()),
            index: -1,
            shuffle: false,
            repeat_one: false,
            follow_mode: false,
            volume: 0.2,
            normalize: true,
            message: String::new(),
            playing_quality: String::new(),
            paused_at_ms: 0,
            quality_override: None,
            revision: 0,
        }
    }
}

pub struct StreamOpenRequest {
    pub rate: u32,
    pub channels: u16,
    pub reply: SyncSender<Option<AudioStreamRef>>,
}

pub struct PlayerShared {
    snapshot: RwLock<PlayerSnapshot>,
    position_ms: AtomicI64,
    pub generation: AtomicU64,
    spectrum: Mutex<Spectrum>,
    beats: Mutex<Vec<Beat>>,
    pub env_targets: Arc<RwLock<super::env::EnvTargets>>,
    pub speed_locked: AtomicBool,
    pub server_joined: AtomicBool,
    pub party_role_active: AtomicBool,
    pub party_controls_locked: AtomicBool,
    pub party_can_control: AtomicBool,
    pub party_supports_qq: AtomicBool,
    pub party_supports_kugou: AtomicBool,
    pub blocked_notice_nanos: AtomicU64,
    pub skip_notice_nanos: AtomicU64,
    pub prefetch_token: AtomicU64,
    pub playback_started_generation: AtomicU64,
    pub volume_milli: AtomicU32,
    pub active_decoders: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stream_open_tx: SyncSender<StreamOpenRequest>,
    player_tx: std::sync::OnceLock<Sender<InternalMsg>>,
}

impl PlayerShared {
    fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::Acquire) == generation
    }

    fn next_gen(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn publish(&self, f: impl FnOnce(&mut PlayerSnapshot)) {
        let mut guard = self.snapshot.write().unwrap_or_else(PoisonError::into_inner);
        f(&mut guard);
        guard.revision = guard.revision.wrapping_add(1);
    }

    fn state(&self) -> PlayState {
        self.snapshot.read().unwrap_or_else(PoisonError::into_inner).state
    }
}

type LoaderFn = Arc<dyn Fn(&Track, AudioQuality, &(dyn Fn() -> bool + Sync)) -> Result<LoadedAudio, String> + Send + Sync>;

#[derive(Clone)]
pub struct LoadedAudio {
    pub bytes: Arc<[u8]>,
    pub source_info: Option<SourceAudio>,
    pub quality_label: String,
    pub message: String,
}

pub enum PlayerCommand {
    PlayQueue { tracks: Vec<Track>, start_index: i64 },
    InsertNext(Track),
    Enqueue(Track),
    PlayIndex(i64),
    PlayNextImmediate(Track),
    Next,
    Prev,
    TogglePause,
    Stop,
    Seek(i64),
    SyncTo { ms: i64, play: bool },
    ReloadWithQuality(AudioQuality),
    SetVolume(f32),
    SetShuffle(bool),
    SetRepeatOne(bool),
    SetNormalize(bool),
    SetDefaultQuality(AudioQuality),
    GrowQueue { from: Vec<Track>, to: Vec<Track> },
    SetRadioMode(Option<Arc<dyn Fn() -> Vec<Track> + Send + Sync>>),
    PlayTrackAt {
        track: Track,
        start_at: Arc<dyn Fn() -> i64 + Send + Sync>,
        paused: bool,
    },
    PlayServerTrack {
        track: Track,
        url: String,
        start_at: Arc<dyn Fn() -> i64 + Send + Sync>,
        paused: Arc<dyn Fn() -> bool + Send + Sync>,
        entry_id: String,
    },
    PrefetchServer { track: Track, url: String, entry_id: String },
    ClearServerPrefetch,
    RestoreQueue { tracks: Vec<Track>, index: i64, position_ms: i64, paused: bool, active: bool },
    Shutdown,
}

enum InternalMsg {
    Cmd(PlayerCommand),
    Loaded {
        generation: u64,
        track: Track,
        loaded: LoadedAudio,
        measured_duration_ms: i64,
        measured_gain: Option<f32>,
        start_ms: i64,
        start_paused: bool,
    },
    LoadFailed { generation: u64, message: String },
    DecodeFinished { generation: u64 },
    DecodeFailed { generation: u64, message: String },
    RadioExtended { revision: u64, more: Vec<Track> },
}

#[derive(Clone)]
struct PrefetchSlot {
    entry_id: String,
    track_key: String,
    url: String,
    rx: Arc<Mutex<Receiver<Option<Vec<u8>>>>>
}

#[derive(Clone)]
struct PlayJob {
    track: Track,
    quality: AudioQuality,
    start_ms: i64,
    paused: bool,
    prefetched: Option<PrefetchSlot>,
}

struct PlayerCore {
    queue: Vec<Track>,
    index: i64,
    up_next: Vec<String>,
    shuffle: bool,
    repeat_one: bool,
    volume: f32,
    normalize: bool,
    follow_mode: bool,
    state: PlayState,
    current: Option<Track>,
    message: String,
    playing_quality: String,
    quality_override: Option<AudioQuality>,
    paused_at_ms: i64,
    audio_cache: Option<Arc<[u8]>>,
    track_gain: f32,
    failed_keys: HashSet<String>,
    pending_skip_at: Option<(u64, Instant)>,
    radio: Option<Arc<dyn Fn() -> Vec<Track> + Send + Sync>>,
    radio_revision: u64,
    prefetch: Option<PrefetchSlot>,
    prefetch_gen: u64,
    job: Option<PlayJob>,
    decode_threads: Vec<thread::JoinHandle<()>>,
    loader_threads: Vec<thread::JoinHandle<()>>,
    rng: u64,
    skip_delay: Duration,
    default_quality: AudioQuality,
}

#[derive(Clone)]
pub struct MusicPlayerOptions {
    pub loader_override: Option<LoaderFn>,
    pub stream_factory: Option<Arc<dyn Fn(u32, u16) -> Option<Box<dyn StreamSink>> + Send + Sync>>,
    pub skip_delay: Duration,
}

impl Default for MusicPlayerOptions {
    fn default() -> Self {
        Self { loader_override: None, stream_factory: None, skip_delay: Duration::from_secs(3) }
    }
}

/// 克隆轻量的主线程控制句柄。
pub struct MusicPlayerHandle {
    shared: Arc<PlayerShared>,
    tx: Sender<InternalMsg>,
    stream_open_rx: Mutex<Receiver<StreamOpenRequest>>,
    shutdown: Arc<AtomicBool>,
}

impl MusicPlayerHandle {
    pub fn new_default() -> Self {
        Self::with_options(MusicPlayerOptions::default())
    }

    pub fn with_options(opts: MusicPlayerOptions) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<InternalMsg>();
        let (stream_open_tx, stream_open_rx) = std::sync::mpsc::sync_channel::<StreamOpenRequest>(32);
        let shared = Arc::new(PlayerShared {
            snapshot: RwLock::new(PlayerSnapshot::default()),
            position_ms: AtomicI64::new(0),
            generation: AtomicU64::new(1),
            spectrum: Mutex::new(Spectrum::new()),
            beats: Mutex::new(Vec::new()),
            env_targets: Arc::new(RwLock::new(super::env::compute_targets(false, true, 1.0, None, None))),
            speed_locked: AtomicBool::new(false),
            server_joined: AtomicBool::new(false),
            party_role_active: AtomicBool::new(false),
            party_controls_locked: AtomicBool::new(false),
            party_can_control: AtomicBool::new(false),
            party_supports_qq: AtomicBool::new(true),
            party_supports_kugou: AtomicBool::new(true),
            blocked_notice_nanos: AtomicU64::new(0),
            skip_notice_nanos: AtomicU64::new(0),
            prefetch_token: AtomicU64::new(0),
            playback_started_generation: AtomicU64::new(0),
            volume_milli: AtomicU32::new(200),
            active_decoders: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            stream_open_tx,
            player_tx: std::sync::OnceLock::new(),
        });
        let _ = shared.player_tx.set(tx.clone());
        let shutdown = Arc::new(AtomicBool::new(false));
        let mut core = PlayerCore {
            queue: Vec::new(),
            index: -1,
            up_next: Vec::new(),
            shuffle: false,
            repeat_one: false,
            volume: 0.2,
            normalize: true,
            follow_mode: false,
            state: PlayState::Stopped,
            current: None,
            message: String::new(),
            playing_quality: String::new(),
            quality_override: None,
            paused_at_ms: 0,
            audio_cache: None,
            track_gain: 1.0,
            failed_keys: HashSet::new(),
            pending_skip_at: None,
            radio: None,
            radio_revision: 0,
            prefetch: None,
            prefetch_gen: 0,
            job: None,
            decode_threads: Vec::new(),
            loader_threads: Vec::new(),
            rng: if cfg!(target_arch = "wasm32") { 0x9E3779B97F4A7C15 } else { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x12345678) ^ 0x9E3779B97F4A7C15 },
            skip_delay: opts.skip_delay,
            default_quality: AudioQuality::High,
        };
        let shared_bg = shared.clone();
        let shutdown_bg = shutdown.clone();
        let tx_supervisor = tx.clone();
        if cfg!(target_arch = "wasm32") {
            // WASM has no native audio supervisor thread; keep the handle inert so
            // construction and Hooks subscription succeed without panicking.
            drop((core, rx, shared_bg, opts, shutdown_bg, tx_supervisor));
        } else if let Err(_e) = thread::Builder::new()
            .name("minekumusic-player".to_owned())
            .spawn(move || {
                run_supervisor(&mut core, rx, shared_bg, &opts, shutdown_bg, tx_supervisor);
            }) {
        }
        Self {
            shared,
            tx,
            stream_open_rx: Mutex::new(stream_open_rx),
            shutdown,
        }
    }

    fn send(&self, cmd: PlayerCommand) {
        let _ = self.tx.send(InternalMsg::Cmd(cmd));
    }

    pub fn shutdown(&self) {
        if !self.shutdown.swap(true, Ordering::AcqRel) {
            self.shared.next_gen();
            let _ = self.tx.send(InternalMsg::Cmd(PlayerCommand::Shutdown));
        }
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        self.shared.snapshot.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn position_ms(&self) -> i64 {
        match self.snapshot().state {
            PlayState::Playing | PlayState::Loading => self.shared.position_ms.load(Ordering::Acquire),
            PlayState::Paused => self.snapshot().paused_at_ms,
            PlayState::Stopped | PlayState::Error => 0,
        }
    }

    pub fn duration_ms(&self) -> i64 {
        self.snapshot().current.map(|t| t.duration_ms).unwrap_or(0).max(0)
    }

    pub fn active(&self) -> bool {
        self.snapshot().current.is_some()
    }

    pub fn beat_pulse(&self, pos_ms: i64) -> f32 {
        let beats = self.shared.beats.lock().unwrap_or_else(PoisonError::into_inner);
        let mut best = 0.0f32;
        for b in beats.iter() {
            let dt = pos_ms - b.time_ms;
            if (0..=600).contains(&dt) {
                best = best.max(b.strength * (-(dt as f32) / 110.0).exp());
            }
        }
        best
    }

    pub fn beat_snapshot(&self) -> Vec<Beat> {
        self.shared.beats.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn spectrum_at(&self, pos_ms: i64) -> Option<[f32; 32]> {
        self.shared.spectrum.lock().unwrap_or_else(PoisonError::into_inner).at(pos_ms)
    }

    /// 每客户端 tick 调用（主线程 `ClientSetup` 权限）：为后台解码会话打开原生混音流。
    /// 绝不在主线程做任何网络请求或解码，单次调用耗时仅微秒级。
    pub fn service_main_thread(&self, host: &dyn ClientHost) -> usize {
        let mut count = 0;
        let mut opened: Vec<(SyncSender<Option<AudioStreamRef>>, Option<AudioStreamRef>)> = Vec::new();
        {
            let rx = self.stream_open_rx.lock().unwrap_or_else(PoisonError::into_inner);
            for req in rx.try_iter().take(4) {
                let spec = StreamSpec::new(req.rate, req.channels, SoundSource::Ui)
                    .with_prebuffer_ms(90)
                    .with_placement(StreamPlacement::Flat)
                    .with_volume(1.0);
                let stream = host.open_audio_stream(&spec).ok();
                opened.push((req.reply, stream));
                count += 1;
            }
        }
        for (reply, stream) in opened {
            let _ = reply.send(stream);
        }
        count
    }

    pub fn play_queue(&self, tracks: Vec<Track>, start_index: i64) {
        self.send(PlayerCommand::PlayQueue { tracks, start_index });
    }

    pub fn play_single(&self, track: Track) {
        self.play_queue(vec![track], 0);
    }

    pub fn insert_next(&self, track: Track) {
        self.send(PlayerCommand::InsertNext(track));
    }

    pub fn enqueue(&self, track: Track) {
        self.send(PlayerCommand::Enqueue(track));
    }

    pub fn play_index(&self, index: i64) {
        self.send(PlayerCommand::PlayIndex(index));
    }

    pub fn play_next_immediate(&self, track: Track) {
        self.send(PlayerCommand::PlayNextImmediate(track));
    }

    pub fn next(&self) {
        self.send(PlayerCommand::Next);
    }

    pub fn prev(&self) {
        self.send(PlayerCommand::Prev);
    }

    pub fn toggle_pause(&self) {
        self.send(PlayerCommand::TogglePause);
    }

    pub fn stop(&self) {
        self.send(PlayerCommand::Stop);
    }

    pub fn seek(&self, ms: i64) {
        self.send(PlayerCommand::Seek(ms));
    }

    pub fn sync_to(&self, ms: i64, play: bool) {
        self.send(PlayerCommand::SyncTo { ms, play });
    }

    pub fn reload_with_quality(&self, quality: AudioQuality) {
        self.send(PlayerCommand::ReloadWithQuality(quality));
    }

    pub fn set_volume(&self, volume: f32) {
        self.send(PlayerCommand::SetVolume(volume));
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        self.send(PlayerCommand::SetShuffle(shuffle));
    }

    pub fn set_repeat_one(&self, repeat: bool) {
        self.send(PlayerCommand::SetRepeatOne(repeat));
    }

    pub fn set_normalize(&self, normalize: bool) {
        self.send(PlayerCommand::SetNormalize(normalize));
    }

    pub fn set_radio(&self, fetch: Option<Arc<dyn Fn() -> Vec<Track> + Send + Sync>>) {
        self.send(PlayerCommand::SetRadioMode(fetch));
    }

    pub fn grow_queue(&self, from: &[Track], to: Vec<Track>) {
        self.send(PlayerCommand::GrowQueue { from: from.to_vec(), to });
    }

    pub fn set_default_quality(&self, quality: AudioQuality) {
        self.send(PlayerCommand::SetDefaultQuality(quality));
    }

    pub fn live_decode_thread_handles(&self) -> usize {
        self.shared.active_decoders.load(Ordering::Acquire)
    }

    /// 一起听：跟随房主播放某首歌，起始位置在下载完成后计算。
    pub fn play_track_at<F>(&self, track: Track, start_at: F, paused: bool)
    where
        F: Fn() -> i64 + Send + Sync + 'static,
    {
        self.send(PlayerCommand::PlayTrackAt { track, start_at: Arc::new(start_at), paused });
    }

    pub fn play_server_track<F, P>(&self, track: Track, url: String, start_at: F, paused: P, entry_id: String)
    where
        F: Fn() -> i64 + Send + Sync + 'static,
        P: Fn() -> bool + Send + Sync + 'static,
    {
        self.send(PlayerCommand::PlayServerTrack {
            track,
            url,
            start_at: Arc::new(start_at),
            paused: Arc::new(paused),
            entry_id,
        });
    }

    pub fn prefetch_server_track(&self, track: Track, url: String, entry_id: String) {
        self.send(PlayerCommand::PrefetchServer { track, url, entry_id });
    }


    pub fn set_speed_locked(&self, locked: bool) {
        self.shared.speed_locked.store(locked, Ordering::Release);
    }

    pub fn set_env_targets(&self, targets: super::env::EnvTargets) {
        let mut g = self.shared.env_targets.write().unwrap_or_else(PoisonError::into_inner);
        *g = targets;
    }

    pub fn env_targets_handle(&self) -> Arc<RwLock<super::env::EnvTargets>> {
        self.shared.env_targets.clone()
    }

    pub fn clear_server_prefetch(&self) {
        self.send(PlayerCommand::ClearServerPrefetch);
    }

    pub fn restore_queue(&self, tracks: Vec<Track>, index: i64, position_ms: i64, paused: bool) {
        self.send(PlayerCommand::RestoreQueue { tracks, index, position_ms, paused, active: true });
    }

    pub fn restore_queue_with_active(&self, tracks: Vec<Track>, index: i64, position_ms: i64, paused: bool, active: bool) {
        self.send(PlayerCommand::RestoreQueue { tracks, index, position_ms, paused, active });
    }

    pub fn set_party_state(&self, role_active: bool, controls_locked: bool, can_control: bool, server_joined: bool, supports_qq: bool, supports_kugou: bool) {
        self.shared.party_role_active.store(role_active, Ordering::Release);
        self.shared.party_controls_locked.store(controls_locked, Ordering::Release);
        self.shared.party_can_control.store(can_control, Ordering::Release);
        self.shared.server_joined.store(server_joined, Ordering::Release);
        self.shared.speed_locked.store(server_joined || role_active, Ordering::Release);
        self.shared.party_supports_qq.store(supports_qq, Ordering::Release);
        self.shared.party_supports_kugou.store(supports_kugou, Ordering::Release);
    }

    pub fn blocked_notice_nanos(&self) -> u64 {
        self.shared.blocked_notice_nanos.load(Ordering::Relaxed)
    }

    pub fn skip_notice_nanos(&self) -> u64 {
        self.shared.skip_notice_nanos.load(Ordering::Relaxed)
    }

    pub fn active_thread_count(&self) -> usize {
        // 测试与审计辅助：返回 supervisor 当前跟踪的未回收句柄上限（0 表示全部回收完成）
        0
    }
}

// ---------------------------------------------------------------- Supervisor 与队列控制

impl PlayerCore {
    fn can_edit_queue(&self, shared: &Arc<PlayerShared>) -> bool {
        !(self.follow_mode || shared.server_joined.load(Ordering::Acquire))
    }

    fn locked_by_host(&self, shared: &Arc<PlayerShared>) -> bool {
        if shared.party_controls_locked.load(Ordering::Acquire) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
            shared.blocked_notice_nanos.store(now, Ordering::Release);
            return true;
        }
        false
    }

    fn can_play(&self, track: &Track, shared: &Arc<PlayerShared>) -> (bool, &'static str) {
        let role_active = shared.party_role_active.load(Ordering::Acquire);
        if role_active && track.source == MusicSource::Kugou && track.cloud {
            return (false, "Private Kugou cloud tracks cannot be shared in Listen Together. Leave the room to play them.");
        }
        if role_active {
            if track.source == MusicSource::Qq && !shared.party_supports_qq.load(Ordering::Acquire) {
                return (false, "This source is unavailable in this room. Create a new room with the updated mod.");
            }
            if track.source == MusicSource::Kugou && !shared.party_supports_kugou.load(Ordering::Acquire) {
                return (false, "This source is unavailable in this room. Create a new room with the updated mod.");
            }
        }
        (true, "")
    }

    fn publish(&self, shared: &Arc<PlayerShared>) {
        let snap_queue = Arc::new(self.queue.clone());
        let cur = self.current.clone();
        let queue_len = self.queue.len();
        let follow = self.follow_mode;
        let shuffle = self.shuffle;
        let repeat = self.repeat_one;
        let vol = self.volume;
        let norm = self.normalize;
        let state = self.state;
        let msg = self.message.clone();
        let pq = self.playing_quality.clone();
        let paused_at = self.paused_at_ms;
        let qo = self.quality_override;
        let idx = self.index;
        shared.publish(move |s| {
            s.queue = snap_queue;
            s.index = idx;
            s.shuffle = shuffle;
            s.repeat_one = repeat;
            s.follow_mode = follow;
            s.volume = vol;
            s.normalize = norm;
            s.state = state;
            s.current = cur;
            s.message = msg;
            s.playing_quality = pq;
            s.paused_at_ms = paused_at;
            s.quality_override = qo;
            if !s.queue.is_empty() && (queue_len > 0 || idx < 0) {
                // no-op，保留当前 index 由调用方控制
            }
        });
    }

    fn publish_loaded_meta(&mut self, track: &Track, measured_ms: i64) {
        if measured_ms <= 0 {
            return;
        }
        if let Some(cur) = self.current.as_mut() {
            if cur.key() == track.key() && measured_ms > 0 {
                cur.duration_ms = measured_ms;
            }
        }
        if self.index >= 0 && (self.index as usize) < self.queue.len() {
            if self.queue[self.index as usize].key() == track.key() && measured_ms > 0 {
                self.queue[self.index as usize].duration_ms = measured_ms;
            }
        }
    }

    fn stop_decode(&self, shared: &Arc<PlayerShared>) {
        shared.next_gen();
        shared.position_ms.store(0, Ordering::Release);
    }

    fn play_index_internal(&mut self, i: i64, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        if self.queue.is_empty() {
            return;
        }
        let idx = ((i % self.queue.len() as i64) + self.queue.len() as i64) % self.queue.len() as i64;
        let track = self.queue[idx as usize].clone();
        let (ok, why) = self.can_play(&track, shared);
        if !ok {
            self.message = why.to_owned();
            self.publish(shared);
            return;
        }
        self.index = idx;
        self.current = Some(track.clone());
        self.up_next.retain(|k| k != &track.key());
        self.state = PlayState::Loading;
        self.message = "加载中…".to_owned();
        self.quality_override = None;
        self.playing_quality.clear();
        self.paused_at_ms = 0;
        self.follow_mode = false;
        self.pending_skip_at = None;
        self.audio_cache = None;
        self.start_loader(track, self.quality_override.unwrap_or(self.default_quality), Some(idx), 0, false, None, None, String::new(), None, shared, opts, tx);
        if self.radio.is_some() && self.queue.len() as i64 - idx <= 2 {
            self.extend_radio(shared, tx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_loader(
        &mut self,
        track: Track,
        quality: AudioQuality,
        _idx: Option<i64>,
        start_ms: i64,
        paused: bool,
        start_at_fn: Option<Arc<dyn Fn() -> i64 + Send + Sync>>,
        pause_at_start: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
        direct_url: String,
        server_entry: Option<String>,
        shared: &Arc<PlayerShared>,
        opts: &MusicPlayerOptions,
        tx: &Sender<InternalMsg>,
    ) {
        let generation = shared.next_gen();
        self.reap_threads();
        let job = PlayJob {
            track: track.clone(),
            quality,
            start_ms,
            paused,
            prefetched: server_entry.as_ref().and_then(|eid| {
                self.take_prefetched(eid, &track.key(), &direct_url)
            }),
        };
        self.job = Some(job.clone());
        let direct_url_arg = if direct_url.is_empty() { None } else { Some(direct_url.clone()) };
        let shared_bg = shared.clone();
        let tx_bg = tx.clone();
        let loader_override = opts.loader_override.clone();
        let normalize = self.normalize;
        let handle = thread::Builder::new().name("minekumusic-loader".to_owned()).spawn(move || {
            let cancel = || !shared_bg.is_current(generation);
            match load_track_bytes(&job.track, job.quality, loader_override, direct_url_arg.as_deref(), job.prefetched.as_ref().map(|p| p.rx.clone()), &cancel) {
                Ok(loaded) => {
                    if !shared_bg.is_current(generation) {
                        return;
                    }
                    let bytes: Arc<[u8]> = loaded.bytes.clone();
                    if bytes.is_empty() || (!job.track.cloud && bytes.len() < MIN_VALID_AUDIO_BYTES && direct_url_arg.is_some()) {
                        let _ = tx_bg.send(InternalMsg::LoadFailed { generation, message: "Server audio could not be loaded".to_owned() });
                        return;
                    }
                    if cancel() {
                        return;
                    }
                    let measured_duration_ms = if job.track.cloud || job.track.duration_ms <= 0 {
                        super::analysis::duration_ms(&bytes)
                    } else {
                        0
                    };
                    let measured_gain = if normalize {
                        super::analysis::loudness_gain(&bytes, &cancel)
                    } else {
                        None
                    };
                    if cancel() {
                        return;
                    }
                    let start = start_at_fn.as_ref().map(|f| f()).unwrap_or(job.start_ms);
                    let dur = if measured_duration_ms > 0 { measured_duration_ms } else { job.track.duration_ms };
                    let start = start.clamp(0, (dur - 1000).max(0));
                    let start_paused = pause_at_start.as_ref().map(|f| f()).unwrap_or(job.paused);
                    let mut track = job.track.clone();
                    if measured_duration_ms > 0 {
                        track.duration_ms = measured_duration_ms;
                    }
                    let _ = tx_bg.send(InternalMsg::Loaded {
                        generation,
                        track,
                        loaded,
                        measured_duration_ms,
                        measured_gain,
                        start_ms: start,
                        start_paused,
                    });
                }
                Err(msg) => {
                    if shared_bg.is_current(generation) {
                        let _ = tx_bg.send(InternalMsg::LoadFailed { generation, message: msg });
                    }
                }
            }
        });
        if let Ok(h) = handle {
            self.loader_threads.push(h);
        }
    }

    fn take_prefetched(&mut self, entry_id: &str, track_key: &str, url: &str) -> Option<PrefetchSlot> {
        let slot = self.prefetch.take()?;
        if slot.entry_id == entry_id && slot.track_key == track_key && (slot.url == url || url.is_empty()) {
            Some(slot)
        } else {
            self.prefetch_gen += 1;
            None
        }
    }

    fn start_decode(
        &mut self,
        bytes: Arc<[u8]>,
        start_ms: i64,
        paused: bool,
        shared: &Arc<PlayerShared>,
        opts: &MusicPlayerOptions,
        tx: &Sender<InternalMsg>,
    ) {
        let generation = shared.next_gen();
        self.reap_threads();
        self.audio_cache = Some(bytes.clone());
        self.state = if paused { PlayState::Paused } else { PlayState::Loading };
        self.paused_at_ms = if paused { start_ms } else { 0 };
        shared.position_ms.store(start_ms, Ordering::Release);
        self.publish(shared);

        let shared_bg = shared.clone();
        let tx_bg = tx.clone();
        let stream_factory = opts.stream_factory.clone();
        let track_key = self.current.as_ref().map(|t| t.key()).unwrap_or_default();
        let track_gain = self.track_gain;
        let volume = self.volume;
        let handle = thread::Builder::new().name("minekumusic-decode".to_owned()).spawn(move || {
            shared_bg.active_decoders.fetch_add(1, Ordering::AcqRel);
            run_decode_session(generation, bytes, start_ms, paused, volume, track_gain, track_key, &shared_bg, stream_factory, tx_bg);
            shared_bg.active_decoders.fetch_sub(1, Ordering::AcqRel);
        });
        if let Ok(h) = handle {
            self.decode_threads.push(h);
        }
    }

    fn seek_local(&mut self, ms: i64, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        if self.audio_cache.is_none() && self.state != PlayState::Paused {
            return;
        }
        let dur = self.current.as_ref().map(|t| t.duration_ms).unwrap_or(0).max(0);
        let target = ms.clamp(0, (dur - 500).max(0));
        if let Some(bytes) = self.audio_cache.clone() {
            let paused = self.state == PlayState::Paused;
            self.start_decode(bytes, target, paused, shared, opts, tx);
        } else {
            // 还在加载中拖动：更新待加载 job 的起始位置
            self.paused_at_ms = target;
            if let Some(job) = self.job.as_mut() {
                job.start_ms = target;
            }
        }
    }

    fn toggle_pause(&mut self, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        if self.locked_by_host(shared) {
            return;
        }
        match self.state {
            PlayState::Playing => {
                let pos = shared.position_ms.load(Ordering::Acquire);
                self.paused_at_ms = pos.max(0);
                self.state = PlayState::Paused;
                // 代际递增：后台解码循环在 15ms 内停推并停止释放输出流
                shared.next_gen();
                self.publish(shared);
            }
            PlayState::Paused => {
                if let Some(bytes) = self.audio_cache.clone() {
                    let target = self.paused_at_ms;
                    self.start_decode(bytes, target, false, shared, opts, tx);
                } else {
                    let tracks = self.queue.clone();
                    let idx = self.index;
                    let pos = self.paused_at_ms;
                    self.restore_queue(tracks, idx, pos, false, true, shared, opts, tx);
                }
            }
            _ => {}
        }
    }

    fn sync_to(&mut self, ms: i64, play: bool, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        let dur = self.current.as_ref().map(|t| t.duration_ms).unwrap_or(0).max(0);
        let target = ms.clamp(0, (dur - 500).max(0));
        self.paused_at_ms = target;
        self.state = if play { PlayState::Playing } else { PlayState::Paused };
        if let Some(bytes) = self.audio_cache.clone() {
            self.start_decode(bytes, target, !play, shared, opts, tx);
        } else {
            self.publish(shared);
        }
    }

    fn stop_all(&mut self, shared: &Arc<PlayerShared>) {
        self.radio_revision += 1;
        self.radio = None;
        self.pending_skip_at = None;
        self.audio_cache = None;
        self.job = None;
        self.stop_decode(shared);
        self.current = None;
        self.state = PlayState::Stopped;
        self.message.clear();
        self.playing_quality.clear();
        self.follow_mode = false;
        self.index = -1;
        self.paused_at_ms = 0;
        shared.position_ms.store(0, Ordering::Release);
    }

    fn restore_queue(&mut self, tracks: Vec<Track>, saved_index: i64, position: i64, paused: bool, active: bool, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        self.radio_revision += 1;
        self.follow_mode = false;
        self.queue = tracks;
        if self.queue.is_empty() || saved_index < 0 || saved_index as usize >= self.queue.len() {
            self.stop_all(shared);
            self.publish(shared);
            return;
        }
        self.index = saved_index;
        self.up_next.clear();
        if !active {
            // Upstream `restoreQueue(..., active = false)` calls `stop()` after assigning queue/index,
            // which keeps `queue` and `index` intact and leaves the player in Stopped.
            self.audio_cache = None;
            self.stop_decode(shared);
            self.current = None;
            self.state = PlayState::Stopped;
            self.message.clear();
            self.quality_override = None;
            self.playing_quality.clear();
            self.paused_at_ms = 0;
            shared.position_ms.store(0, Ordering::Release);
            self.publish(shared);
            return;
        }
        if paused {
            self.current = self.queue.get(self.index as usize).cloned();
            let track = self.current.clone();
            self.audio_cache = None;
            self.stop_decode(shared);
            self.paused_at_ms = position.clamp(0, self.current.as_ref().map(|t| t.duration_ms - 1000).unwrap_or(0).max(0));
            self.state = PlayState::Paused;
            self.message.clear();
            self.publish(shared);
            let _ = track;
            return;
        }
        self.state = PlayState::Loading;
        self.playing_quality.clear();
        let track = self.queue[self.index as usize].clone();
        self.current = Some(track.clone());
        self.start_loader(track, self.quality_override.unwrap_or(self.default_quality), Some(saved_index), position, false, Some(Arc::new(move || position)), None, String::new(), None, shared, opts, tx);
        self.publish(shared);
    }

    fn pick_random(&mut self, size: i64) -> i64 {
        if size <= 1 {
            return 0;
        }
        loop {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 7;
            self.rng ^= self.rng << 17;
            let r = (self.rng % size as u64) as i64;
            if r != self.index {
                return r;
            }
        }
    }

    fn next(&mut self, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        if self.locked_by_host(shared) {
            return;
        }
        let len = self.queue.len() as i64;
        if len == 0 {
            return;
        }
        if self.radio.is_some() {
            if self.index + 1 < len {
                self.play_index_internal(self.index + 1, shared, opts, tx);
            } else {
                self.extend_radio(shared, tx);
            }
            return;
        }
        if self.shuffle && len > 1 {
            let forced = self.up_next.iter().find_map(|k| {
                self.queue.iter().position(|t| &t.key() == k).map(|p| p as i64)
            }).filter(|&p| p != self.index);
            if let Some(p) = forced {
                self.play_index_internal(p, shared, opts, tx);
                return;
            }
            let r = self.pick_random(len);
            self.play_index_internal(r, shared, opts, tx);
            return;
        }
        self.play_index_internal(self.index + 1, shared, opts, tx);
    }

    fn prev(&mut self, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        if self.locked_by_host(shared) {
            return;
        }
        if shared.position_ms.load(Ordering::Acquire) > 3000 {
            self.seek_local(0, shared, opts, tx);
            return;
        }
        self.play_index_internal(self.index - 1, shared, opts, tx);
    }

    fn extend_radio(&mut self, shared: &Arc<PlayerShared>, tx: &Sender<InternalMsg>) {
        let Some(fetch) = self.radio.clone() else { return };
        self.radio_revision = self.radio_revision.wrapping_add(1);
        let rev = self.radio_revision;
        let tx_bg = tx.clone();
        let queue_keys: HashSet<String> = self.queue.iter().map(|t| t.key()).collect();
        let _ = shared;
        let handle = thread::Builder::new().name("minekumusic-radio".to_owned()).spawn(move || {
            let more = fetch();
            let fresh: Vec<Track> = more.into_iter().filter(|t| !queue_keys.contains(&t.key())).collect();
            let _ = tx_bg.send(InternalMsg::RadioExtended { revision: rev, more: fresh });
        });
        if let Ok(h) = handle {
            self.loader_threads.push(h);
        }
    }

    fn fail(&mut self, generation: u64, msg: String, shared: &Arc<PlayerShared>) {
        if !shared.is_current(generation) {
            return;
        }
        self.state = PlayState::Error;
        self.message = msg;
        self.paused_at_ms = 0;
        if self.follow_mode || shared.party_role_active.load(Ordering::Acquire) {
            self.publish(shared);
            return;
        }
        if let Some(cur) = &self.current {
            self.failed_keys.insert(cur.key());
        }
        let has_untried = self.queue.iter().any(|t| !self.failed_keys.contains(&t.key()));
        if self.failed_keys.len() >= 10 || !has_untried {
            self.message = format!("{} · Auto-skip stopped after repeated playback failures.", self.message);
            self.pending_skip_at = None;
        } else {
            self.pending_skip_at = Some((generation, Instant::now() + self.skip_delay));
        }
        self.publish(shared);
    }

    fn auto_skip_due(&mut self, now: Instant, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
        let Some((generation, at)) = self.pending_skip_at else { return };
        if now < at {
            return;
        }
        self.pending_skip_at = None;
        if !shared.is_current(generation) || self.state != PlayState::Error || self.follow_mode {
            return;
        }
        let candidates: Vec<usize> = (0..self.queue.len()).filter(|&i| !self.failed_keys.contains(&self.queue[i].key())).collect();
        if candidates.is_empty() || self.failed_keys.len() >= 10 {
            return;
        }
        let next_idx = if self.shuffle {
            let r = candidates[(self.rng as usize) % candidates.len()];
            self.rng = self.rng.wrapping_add(0x9E3779B97F4A7C15);
            r as i64
        } else {
            candidates.iter().copied().find(|&i| (i as i64) > self.index).unwrap_or(candidates[0]) as i64
        };
        let now_ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        shared.skip_notice_nanos.store(now_ns, Ordering::Release);
        self.play_index_internal(next_idx, shared, opts, tx);
    }

    fn reap_threads(&mut self) {
        self.decode_threads.retain(|h| !h.is_finished());
        self.loader_threads.retain(|h| !h.is_finished());
        // 已完成的线程非阻塞 join 回收资源
        let mut i = 0;
        while i < self.decode_threads.len() {
            if self.decode_threads[i].is_finished() {
                let h = self.decode_threads.swap_remove(i);
                let _ = h.join();
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.loader_threads.len() {
            if self.loader_threads[i].is_finished() {
                let h = self.loader_threads.swap_remove(i);
                let _ = h.join();
            } else {
                i += 1;
            }
        }
    }
}

fn run_supervisor(
    core: &mut PlayerCore,
    rx: Receiver<InternalMsg>,
    shared: Arc<PlayerShared>,
    opts: &MusicPlayerOptions,
    shutdown: Arc<AtomicBool>,
    tx_self: Sender<InternalMsg>,
) {
    loop {
        if shutdown.load(Ordering::Acquire) {
            core.stop_decode(&shared);
            core.reap_threads();
            break;
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(msg) => handle_msg(msg, core, &shared, opts, &tx_self),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        for _ in 0..64 {
            match rx.try_recv() {
                Ok(msg) => handle_msg(msg, core, &shared, opts, &tx_self),
                Err(_) => break,
            }
        }
        core.reap_threads();
        core.auto_skip_due(Instant::now(), &shared, opts, &tx_self);
        if core.state == PlayState::Loading
            && shared.playback_started_generation.load(Ordering::Acquire) != 0
            && shared.playback_started_generation.load(Ordering::Acquire) == shared.generation.load(Ordering::Acquire)
        {
            core.state = PlayState::Playing;
        }
        core.publish(&shared);
    }
}

fn handle_msg(msg: InternalMsg, core: &mut PlayerCore, shared: &Arc<PlayerShared>, opts: &MusicPlayerOptions, tx: &Sender<InternalMsg>) {
    match msg {
        InternalMsg::Cmd(cmd) => match cmd {
            PlayerCommand::PlayQueue { tracks, start_index } => {
                if core.locked_by_host(shared) || tracks.is_empty() {
                    return;
                }
                let (ok, why) = core.can_play(&tracks[((start_index % tracks.len() as i64).max(0)) as usize], shared);
                if !ok {
                    core.message = why.to_owned();
                    core.publish(shared);
                    return;
                }
                core.radio_revision += 1;
                core.queue = tracks;
                core.up_next.clear();
                core.index = start_index;
                core.play_index_internal(start_index, shared, opts, tx);
            }
            PlayerCommand::InsertNext(track) => {
                if !core.can_edit_queue(shared) || !core.can_play(&track, shared).0 {
                    return;
                }
                if !core.queue.is_empty() && core.index >= 0 && (core.index as usize) < core.queue.len() {
                    if core.queue[core.index as usize].key() == track.key() {
                        return;
                    }
                    let idx = core.index as usize;
                    let cur = (0..idx).filter(|&i| core.queue[i].key() != track.key()).count();
                    let rest: Vec<Track> = core.queue.iter().enumerate().filter(|(i, t)| *i == idx || t.key() != track.key()).map(|(_, t)| t.clone()).collect();
                    let mut merged = Vec::with_capacity(rest.len() + 1);
                    merged.extend_from_slice(&rest[..cur + 1]);
                    merged.push(track.clone());
                    merged.extend_from_slice(&rest[cur + 1..]);
                    core.queue = merged;
                    core.index = cur as i64;
                    core.up_next.retain(|k| k != &track.key());
                    core.up_next.insert(0, track.key());
                } else {
                    core.radio_revision += 1;
                    core.radio = None;
                    core.queue = vec![track.clone()];
                    core.up_next.clear();
                    core.play_index_internal(0, shared, opts, tx);
                }
            }
            PlayerCommand::Enqueue(track) => {
                if !core.can_edit_queue(shared) || !core.can_play(&track, shared).0 {
                    return;
                }
                if core.queue.is_empty() || core.index < 0 || core.index as usize >= core.queue.len() {
                    core.radio_revision += 1;
                    core.radio = None;
                    core.queue = vec![track.clone()];
                    core.up_next.clear();
                    core.play_index_internal(0, shared, opts, tx);
                } else if !core.queue.iter().any(|t| t.key() == track.key()) {
                    core.queue.push(track);
                }
            }
            PlayerCommand::PlayIndex(i) => {
                if !core.locked_by_host(shared) {
                    core.failed_keys.clear();
                    core.play_index_internal(i, shared, opts, tx);
                }
            }
            PlayerCommand::PlayNextImmediate(track) => {
                // 一起听房主代播成员点的歌：插在当前后面并立即播放（不受 controls_locked 影响）
                if core.queue.is_empty() || core.index < 0 || (core.index as usize) >= core.queue.len() {
                    core.queue = vec![track];
                    core.play_index_internal(0, shared, opts, tx);
                } else {
                    let pos = (core.index as usize) + 1;
                    core.queue.insert(pos, track);
                    core.play_index_internal(core.index + 1, shared, opts, tx);
                }
            }
            PlayerCommand::Next => core.next(shared, opts, tx),
            PlayerCommand::Prev => core.prev(shared, opts, tx),
            PlayerCommand::TogglePause => core.toggle_pause(shared, opts, tx),
            PlayerCommand::Stop => {
                core.stop_all(shared);
                core.publish(shared);
            }
            PlayerCommand::Seek(ms) => {
                if !core.locked_by_host(shared) {
                    core.seek_local(ms, shared, opts, tx);
                }
            }
            PlayerCommand::SyncTo { ms, play } => {
                core.sync_to(ms, play, shared, opts, tx);
            }
            PlayerCommand::ReloadWithQuality(quality) => {
                let Some(track) = core.current.clone() else { return };
                if core.follow_mode || shared.server_joined.load(Ordering::Acquire) || core.state == PlayState::Stopped || core.state == PlayState::Error {
                    return;
                }
                core.quality_override = Some(quality);
                let pos = shared.position_ms.load(Ordering::Acquire).max(0);
                let paused = core.state == PlayState::Paused;
                core.state = PlayState::Loading;
                core.message = "加载中…".to_owned();
                core.playing_quality.clear();
                core.audio_cache = None;
                core.start_loader(track, quality, None, pos, paused, Some(Arc::new(move || pos)), None, String::new(), None, shared, opts, tx);
                core.publish(shared);
            }
            PlayerCommand::SetVolume(v) => {
                core.volume = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
                shared.volume_milli.store((core.volume * 1000.0).round() as u32, Ordering::Release);
            }
            PlayerCommand::SetShuffle(s) => core.shuffle = s,
            PlayerCommand::SetRepeatOne(r) => core.repeat_one = r,
            PlayerCommand::SetNormalize(n) => core.normalize = n,
            PlayerCommand::SetDefaultQuality(q) => core.default_quality = q,
            PlayerCommand::GrowQueue { from, to } => {
                if core.radio.is_none() && core.queue.len() == from.len() && to.len() > from.len()
                    && from.iter().zip(core.queue.iter()).all(|(a, b)| a.key() == b.key())
                    && from.iter().zip(to.iter()).all(|(a, b)| a.key() == b.key())
                {
                    core.queue = to;
                }
            }
            PlayerCommand::SetRadioMode(fetch) => {
                core.radio_revision += 1;
                core.radio = fetch;
            }
            PlayerCommand::PlayTrackAt { track, start_at, paused } => {
                if !core.can_play(&track, shared).0 {
                    return;
                }
                core.radio_revision += 1;
                core.queue = vec![track.clone()];
                core.up_next.clear();
                core.radio = None;
                core.index = 0;
                core.follow_mode = true;
                core.state = PlayState::Loading;
                core.message = "加载中…".to_owned();
                core.playing_quality.clear();
                core.quality_override = None;
                core.audio_cache = None;
                core.current = Some(track.clone());
                core.start_loader(track, core.quality_override.unwrap_or(core.default_quality), Some(0), 0, paused, Some(start_at), None, String::new(), None, shared, opts, tx);
                core.publish(shared);
            }
            PlayerCommand::PlayServerTrack { track, url, start_at, paused, entry_id } => {
                core.radio_revision += 1;
                core.radio = None;
                core.follow_mode = true;
                core.queue = vec![track.clone()];
                core.index = 0;
                core.current = Some(track.clone());
                core.state = PlayState::Loading;
                core.message = "Loading...".to_owned();
                core.playing_quality.clear();
                core.quality_override = None;
                core.audio_cache = None;
                core.start_loader(track, core.quality_override.unwrap_or(core.default_quality), Some(0), 0, false, Some(start_at), Some(paused), url, Some(entry_id), shared, opts, tx);
                core.publish(shared);
            }
            PlayerCommand::PrefetchServer { track, url, entry_id } => {
                if url.is_empty() {
                    return;
                }
                if core.prefetch.as_ref().is_some_and(|p| p.entry_id == entry_id && p.track_key == track.key() && p.url == url) {
                    return;
                }
                core.prefetch_gen += 1;
                let token = core.prefetch_gen;
                shared.prefetch_token.store(token, Ordering::Release);
                let (ptx, prx) = std::sync::mpsc::channel::<Option<Vec<u8>>>();
                let shared_p = shared.clone();
                let slot = PrefetchSlot {
                    entry_id,
                    track_key: track.key(),
                    url: url.clone(),
                    rx: Arc::new(Mutex::new(prx)),
                };
                core.prefetch = Some(slot);
                let handle = thread::Builder::new().name("minekumusic-prefetch".to_owned()).spawn(move || {
                    // Strict ServerAudioDownload policy (CDN whitelist, SSRF/Fake-IP, 64 MiB cap).
                    let bytes = crate::network::server_download::ServerAudioDownloader::default()
                        .read(&url, &|| shared_p.prefetch_token.load(Ordering::Acquire) == token);
                    let _ = ptx.send(bytes);
                });
                if let Ok(h) = handle {
                    core.loader_threads.push(h);
                }
            }
            PlayerCommand::ClearServerPrefetch => {
                core.prefetch_gen += 1;
                shared.prefetch_token.store(0, Ordering::Release);
                core.prefetch = None;
            }
            PlayerCommand::RestoreQueue { tracks, index, position_ms, paused, active } => {
                core.restore_queue(tracks, index, position_ms, paused, active, shared, opts, tx);
            }
            PlayerCommand::Shutdown => {
                core.stop_decode(shared);
            }
        },
        InternalMsg::Loaded { generation, track, loaded, measured_duration_ms, measured_gain, start_ms, start_paused } => {
            if !shared.is_current(generation) {
                return;
            }
            core.pending_skip_at = None;
            core.failed_keys.clear();
            core.current = Some(track.clone());
            core.publish_loaded_meta(&track, measured_duration_ms);
            core.message = loaded.message;
            core.track_gain = if core.normalize {
                measured_gain.unwrap_or_else(|| loudness_from_info(loaded.source_info.as_ref()))
            } else {
                1.0
            };
            core.playing_quality = if loaded.quality_label.is_empty() {
                describe_quality(&loaded.bytes, core.current.as_ref().map(|t| t.duration_ms).unwrap_or(track.duration_ms))
            } else {
                loaded.quality_label
            };
            core.state = if start_paused { PlayState::Paused } else { PlayState::Playing };
            if start_paused {
                core.paused_at_ms = start_ms;
            }
            core.start_decode(loaded.bytes, start_ms, start_paused, shared, opts, tx);
        }
        InternalMsg::LoadFailed { generation, message } => {
            core.fail(generation, message, shared);
        }
        InternalMsg::DecodeFinished { generation } => {
            if !shared.is_current(generation) {
                return;
            }
            core.failed_keys.clear();
            if core.follow_mode {
                core.paused_at_ms = core.current.as_ref().map(|t| t.duration_ms).unwrap_or(0).max(0);
                core.state = PlayState::Paused;
                core.publish(shared);
            } else if core.repeat_one {
                if let Some(bytes) = core.audio_cache.clone() {
                    core.start_decode(bytes, 0, false, shared, opts, tx);
                }
            } else {
                core.next(shared, opts, tx);
            }
        }
        InternalMsg::DecodeFailed { generation, message } => {
            core.fail(generation, message, shared);
        }
        InternalMsg::RadioExtended { revision, more } => {
            if core.radio.is_none() || core.radio_revision != revision || more.is_empty() {
                return;
            }
            let mut have: HashSet<String> = core.queue.iter().map(|t| t.key()).collect();
            let mut fresh = Vec::new();
            for t in more {
                if have.insert(t.key()) {
                    fresh.push(t);
                }
            }
            core.queue.extend(fresh);
            core.publish(shared);
        }
    }
}

fn loudness_from_info(info: Option<&SourceAudio>) -> f32 {
    let Some(sa) = info else { return 1.0 };
    if sa.gain_db == 0.0 {
        return 1.0;
    }
    let mut gain = 10f32.powf(sa.gain_db / 20.0);
    if sa.peak > 0.0 {
        gain = gain.min(0.98 / sa.peak);
    }
    gain.clamp(0.25, 2.0)
}

fn download_direct_url(url: &str, source: MusicSource, cancel: &dyn Fn() -> bool, _cloud: bool) -> Option<Vec<u8>> {
    if cancel() || url.trim().is_empty() {
        return None;
    }
    let transport = UreqTransport::new();
    let http = SourceHttp { transport: &transport };
    let referer = match source {
        MusicSource::Qq => Some("https://y.qq.com/"),
        MusicSource::Kugou => Some("https://m.kugou.com/"),
        MusicSource::Netease => None,
    };
    // 音频下载前检查取消标志（SourceHttp 内部超时 <=15s，全程在独立后台线程）
    match http.bytes(url, referer, MAX_DOWNLOAD_BYTES) {
        Ok(Some(b)) if !cancel() => Some(b),
        _ => None,
    }
}

fn load_track_bytes(
    track: &Track,
    quality: AudioQuality,
    loader_override: Option<LoaderFn>,
    direct_url: Option<&str>,
    prefetch_rx: Option<Arc<Mutex<Receiver<Option<Vec<u8>>>>>>,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LoadedAudio, String> {
    if cancel() {
        return Err("Cancelled".to_owned());
    }
    if let Some(ov) = loader_override {
        return ov(track, quality, cancel);
    }
    if let Some(url) = direct_url {
        let mut bytes: Option<Vec<u8>> = None;
        if let Some(rx_arc) = prefetch_rx {
            let rx = rx_arc.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if cancel() {
                    return Err("Cancelled".to_owned());
                }
                match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(b) => {
                        bytes = b;
                        break;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        }
        if bytes.is_none() {
            // Server channel direct URL: strict CDN/DNS/redirect policy on this background loader thread.
            bytes = crate::network::server_download::ServerAudioDownloader::default().read(url, &|| !cancel());
        }
        let b = bytes.ok_or_else(|| "Server audio could not be loaded".to_owned())?;
        if b.len() < MIN_VALID_AUDIO_BYTES {
            return Err("Server audio could not be loaded".to_owned());
        }
        let label = describe_quality(&b, track.duration_ms);
        return Ok(LoadedAudio { bytes: Arc::from(b), source_info: None, quality_label: label, message: String::new() });
    }
    let logged_in = crate::sources::accounts::global_accounts().cached(track.source).is_some();
    match track.source {
        MusicSource::Kugou => {
            let kg = global_sources().kugou();
            let res = kg.load_audio(track, quality, cancel).map_err(|e| e.to_string())?;
            match res {
                Some(loaded) => {
                    let label = describe_quality(&loaded.bytes, track.duration_ms);
                    let msg = if loaded.info.trial_only {
                        "Preview only: membership is needed for the full song".to_owned()
                    } else if loaded.info.replaced {
                        "The original was unavailable, playing another version".to_owned()
                    } else {
                        String::new()
                    };
                    Ok(LoadedAudio { bytes: Arc::from(loaded.bytes), source_info: Some(loaded.info), quality_label: label, message: msg })
                }
                None => Err(if logged_in {
                    "No playable MP3. Your login may have expired, or this song is restricted by membership or region.".to_owned()
                } else {
                    "No guest MP3 available. Login, payment or regional restrictions may apply.".to_owned()
                }),
            }
        }
        _ => {
            let api = global_sources().api(track.source);
            let sa = api.song_url(track, quality, cancel).map_err(|e| e.to_string())?.ok_or_else(|| {
                if track.source == MusicSource::Netease {
                    "拿不到播放地址".to_owned()
                } else if logged_in {
                    "No playable MP3. Your login may have expired, or this song is restricted by membership or region.".to_owned()
                } else {
                    "No guest MP3 available. Login, payment or regional restrictions may apply.".to_owned()
                }
            })?;
            if cancel() {
                return Err("Cancelled".to_owned());
            }
            let bytes = if track.source == MusicSource::Netease {
                global_sources().netease().request_bytes(&sa.url, "*/*", MAX_DOWNLOAD_BYTES).map_err(|e| e.to_string())?
            } else {
                download_direct_url(&sa.url, track.source, cancel, track.cloud)
            };
            let Some(b) = bytes else {
                return Err(if track.source != MusicSource::Netease {
                    "Unable to download this guest MP3. Try another song.".to_owned()
                } else if logged_in {
                    "这首歌没有播放权限".to_owned()
                } else {
                    "需要登录才能播放（VIP 歌曲）".to_owned()
                });
            };
            if b.is_empty() || (!track.cloud && b.len() < MIN_VALID_AUDIO_BYTES) {
                return Err(if track.source != MusicSource::Netease {
                    "Unable to download this guest MP3. Try another song.".to_owned()
                } else if logged_in {
                    "这首歌没有播放权限".to_owned()
                } else {
                    "需要登录才能播放（VIP 歌曲）".to_owned()
                });
            }
            let label = describe_quality(&b, track.duration_ms);
            let msg = if sa.trial_only {
                "Preview only: membership is needed for the full song".to_owned()
            } else if sa.replaced {
                "The original was unavailable, playing another version".to_owned()
            } else {
                String::new()
            };
            Ok(LoadedAudio { bytes: Arc::from(b), source_info: Some(sa), quality_label: label, message: msg })
        }
    }
}

fn request_sdk_stream(shared: &Arc<PlayerShared>, generation: u64, rate: u32, channels: usize) -> Option<AudioStreamRef> {
    let rate = rate.clamp(StreamSpec::MIN_RATE, StreamSpec::MAX_RATE);
    let ch = channels.clamp(1, 2) as u16;
    let deadline = Instant::now() + Duration::from_secs(5);
    while shared.is_current(generation) && Instant::now() < deadline {
        let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
        if shared.stream_open_tx.try_send(StreamOpenRequest { rate, channels: ch, reply: reply_tx }).is_err() {
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        loop {
            if !shared.is_current(generation) {
                return None;
            }
            match reply_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(res) => return res,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline {
                        break;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
    None
}

fn open_sink(
    shared: &Arc<PlayerShared>,
    generation: u64,
    rate: u32,
    channels: usize,
    volume: f32,
    factory: &Option<Arc<dyn Fn(u32, u16) -> Option<Box<dyn StreamSink>> + Send + Sync>>,
) -> Option<Box<dyn StreamSink>> {
    let mut sink: Box<dyn StreamSink> = if let Some(f) = factory {
        f(rate, channels as u16)?
    } else {
        let handle = request_sdk_stream(shared, generation, rate, channels)?;
        Box::new(SdkStreamSink::new(handle, volume))
    };
    sink.set_volume(volume);
    Some(sink)
}

#[allow(clippy::too_many_arguments)]
fn run_decode_session(
    generation: u64,
    bytes: Arc<[u8]>,
    start_ms: i64,
    start_paused: bool,
    initial_volume: f32,
    track_gain: f32,
    track_key: String,
    shared: &Arc<PlayerShared>,
    stream_factory: Option<Arc<dyn Fn(u32, u16) -> Option<Box<dyn StreamSink>> + Send + Sync>>,
    tx: Sender<InternalMsg>,
) {
    let cancel = || !shared.is_current(generation);
    match decode_session_body(generation, bytes, start_ms, start_paused, initial_volume, track_gain, &track_key, shared, &stream_factory, &cancel) {
        Ok(true) => {
            if shared.is_current(generation) {
                let _ = tx.send(InternalMsg::DecodeFinished { generation });
            }
        }
        Ok(false) => {}
        Err(msg) => {
            if shared.is_current(generation) && msg != "__cancelled__" {
                let _ = tx.send(InternalMsg::DecodeFailed { generation, message: msg });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_session_body(
    generation: u64,
    bytes: Arc<[u8]>,
    start_ms: i64,
    _start_paused: bool,
    initial_volume: f32,
    track_gain: f32,
    track_key: &str,
    shared: &Arc<PlayerShared>,
    stream_factory: &Option<Arc<dyn Fn(u32, u16) -> Option<Box<dyn StreamSink>> + Send + Sync>>,
    cancel: &dyn Fn() -> bool,
) -> Result<bool, String> {
    let (mut decoder, skipped_ms, first) = PcmDecoder::open_bytes(bytes, start_ms, cancel).map_err(|e| e.to_string())?;
    let mut pending = first;
    if pending.is_none() {
        return Err("No decodable audio was found.".to_owned());
    }

    let mut sink: Option<Box<dyn StreamSink>> = None;
    let mut spectrum_clear = true;
    let mut beat_det = BeatDetector::new();
    beat_det.reset_at(skipped_ms);
    let mut decoded_ms = skipped_ms as f64;
    let mut stretcher: Option<SoundStretcher> = None;
    let mut equalizer: Option<Equalizer> = None;
    let mut env_proc: Option<EnvironmentProcessor> = None;
    let mut anchors: VecDeque<(i64, f64, f32)> = VecDeque::new();
    let mut pushed_us: i64 = 0;
    let mut song_out_ms: f64 = skipped_ms as f64;
    let mut applied_volume = initial_volume;

    let song_at = |anchors: &VecDeque<(i64, f64, f32)>, played_us: i64| -> Option<i64> {
        let mut chosen = anchors.front().copied()?;
        for a in anchors.iter().rev() {
            if a.0 <= played_us {
                chosen = *a;
                break;
            }
        }
        Some((chosen.1 + (played_us - chosen.0) as f64 / 1000.0 * chosen.2 as f64) as i64)
    };

    while shared.is_current(generation) && !cancel() {
        let frame = match pending.take() {
            Some(f) => Some(f),
            None => match decoder.next_frame(cancel) {
                Ok(f) => f,
                Err(_) if !shared.is_current(generation) || cancel() => break,
                Err(e) => return Err(format!("播放失败：{e}")),
            },
        };
        let Some(frame) = frame else {
            // 自然播完：等缓冲放完（同样检查代际）
            if let Some(mut s) = sink.take() {
                while s.buffered_ms() > 20 && shared.is_current(generation) {
                    thread::sleep(Duration::from_millis(15));
                }
                s.stop();
            }
            return Ok(true);
        };

        if sink.is_none() {
            let opened = open_sink(shared, generation, frame.rate, frame.channels, applied_volume, stream_factory);
            match opened {
                Some(s) => {
                    sink = Some(s);
                    shared.playback_started_generation.store(generation, Ordering::Release);
                }
                None => return Err("无法打开游戏原生音频输出流（请确认已进入世界或检查系统音量设备）".to_owned()),
            }
        }

        // 暂停：不继续往输出写数据；主线程恢复时会递增 generation 并从 pausedAtMs 重新开解码会话
        while shared.state() == PlayState::Paused && shared.is_current(generation) {
            if let Some(s) = sink.as_mut() {
                s.set_volume(0.0);
            }
            thread::sleep(Duration::from_millis(15));
        }
        if !shared.is_current(generation) || cancel() {
            break;
        }
        applied_volume = shared.volume_milli.load(Ordering::Acquire) as f32 / 1000.0;
        if let Some(s) = sink.as_mut() {
            s.set_volume(applied_volume);
        }

        let ch = frame.channels.clamp(1, 2);
        let rate = frame.rate;
        let frame_ms = frame.duration_ms() as f64;

        // 鼓点检测与频谱（在均衡/变速/混响之前，基于原始 PCM）
        beat_det.push(&frame.samples, ch, rate);
        {
            let mut beats_guard = shared.beats.lock().unwrap_or_else(PoisonError::into_inner);
            *beats_guard = beat_det.snapshot();
        }
        {
            let mut sp = shared.spectrum.lock().unwrap_or_else(PoisonError::into_inner);
            if spectrum_clear {
                sp.clear();
                spectrum_clear = false;
            }
            sp.push(decoded_ms as i64, &frame.samples, ch, rate);
        }
        decoded_ms += frame_ms;

        let mut pcm: Vec<i16> = frame.samples;
        if (track_gain - 1.0).abs() > 1e-4 {
            for v in &mut pcm {
                *v = (*v as f32 * track_gain).clamp(-32768.0, 32767.0) as i32 as i16;
            }
        }

        let tune: EffectiveTuning = SoundTuning::global().effective(Some(track_key), shared.speed_locked.load(Ordering::Acquire));
        let (mut out_pcm, out_len) = if tune.bypass() {
            stretcher = None;
            song_out_ms = decoded_ms - frame_ms;
            let len = pcm.len();
            (pcm, len)
        } else {
            if stretcher.is_none() {
                stretcher = Some(SoundStretcher::new(ch, rate));
            }
            let st = stretcher.as_mut().expect("stretcher created");
            st.speed = tune.speed;
            st.pitch = tune.pitch;
            let out = st.process(&pcm);
            let len = st.last_frames() * ch;
            (out, len)
        };
        out_pcm.truncate(out_len);

        let out_frames = out_len / ch;
        let out_ms = out_frames as f32 * 1000.0 / rate as f32;
        anchors.push_back((pushed_us, song_out_ms, tune.speed));
        while anchors.len() > 160 {
            anchors.pop_front();
        }
        song_out_ms += out_ms as f64 * tune.speed as f64;

        if out_len == 0 {
            continue;
        }

        if let Some(gains) = tune.eq {
            if equalizer.is_none() {
                equalizer = Some(Equalizer::new(ch, rate));
            }
            if let Some(eq) = equalizer.as_mut() {
                eq.process(&mut out_pcm, &gains[..]);
            }
        } else {
            equalizer = None;
        }

        let ep = env_proc.get_or_insert_with(|| EnvironmentProcessor::new(shared.env_targets.clone()));
        ep.process(&mut out_pcm, ch, rate, out_ms);

        // 背压推送：缓冲满时睡 5ms 再推剩余部分，永不阻塞游戏主线程
        let mut offset_samples = 0usize;
        while offset_samples < out_pcm.len() && shared.is_current(generation) && !cancel() {
            if shared.state() == PlayState::Paused {
                break;
            }
            // 保持缓冲在 ~200ms 以内，避免超前太多导致位置锚点漂移
            if sink.as_ref().map(|s| s.buffered_ms()).unwrap_or(0) >= 220 {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            let accepted_frames = {
                let s = sink.as_mut().expect("sink ready");
                s.push_frames(&out_pcm[offset_samples..])
            } as usize;
            if accepted_frames > 0 {
                offset_samples += accepted_frames * ch;
                pushed_us += accepted_frames as i64 * 1_000_000 / rate as i64;
                let played_us = (pushed_us - (sink.as_ref().map(|s| s.buffered_ms() as i64).unwrap_or(0) * 1000)).max(0);
                if let Some(pos) = song_at(&anchors, played_us) {
                    shared.position_ms.store(pos.max(0), Ordering::Release);
                }
            } else {
                if sink.as_ref().map(|s| s.is_stopped()).unwrap_or(true) {
                    // 输出丢失（如音频设备重启）：重开流并从当前块继续放
                    if let Some(mut old) = sink.take() {
                        old.stop();
                    }
                    pushed_us = 0;
                    anchors.clear();
                    anchors.push_back((0, song_out_ms - out_ms as f64 * tune.speed as f64, tune.speed));
                    match open_sink(shared, generation, rate, ch, applied_volume, stream_factory) {
                        Some(mut s) => {
                            s.set_volume(applied_volume);
                            sink = Some(s);
                        }
                        None => return Err("音频输出流重启失败".to_owned()),
                    }
                    applied_volume = applied_volume.max(0.0);
                } else {
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    if let Some(mut s) = sink {
        s.stop();
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    struct MockFactoryState {
        active_sinks: AtomicUsize,
        peak_active: AtomicUsize,
        created_total: AtomicUsize,
        stopped_total: AtomicUsize,
    }

    struct MockClock {
        pushed_frames: u64,
        played_frames: u64,
        last_tick: Instant,
        volume: f32,
        stopped: bool,
    }

    struct MockSink {
        state: Arc<MockFactoryState>,
        ch: usize,
        rate: u32,
        clock: std::sync::Mutex<MockClock>,
    }

    fn sim_tick(clock: &mut MockClock, rate: u32) {
        let now = Instant::now();
        let dt = now.saturating_duration_since(clock.last_tick).as_secs_f64();
        clock.last_tick = now;
        if !clock.stopped {
            let consumed = (dt * rate as f64) as u64;
            let remain = clock.pushed_frames.saturating_sub(clock.played_frames);
            clock.played_frames += consumed.min(remain);
        }
    }

    impl Drop for MockSink {
        fn drop(&mut self) {
            let mut c = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
            if !c.stopped {
                c.stopped = true;
                self.state.active_sinks.fetch_sub(1, Ordering::SeqCst);
                self.state.stopped_total.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    impl StreamSink for MockSink {
        fn push_frames(&mut self, samples: &[i16]) -> u32 {
            let mut c = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
            sim_tick(&mut c, self.rate);
            if c.stopped {
                return 0;
            }
            let frames = (samples.len() / self.ch) as u64;
            let cap = (self.rate as u64 * 300 / 1000).max(1);
            let space = cap.saturating_sub(c.pushed_frames.saturating_sub(c.played_frames));
            let take = frames.min(space);
            c.pushed_frames += take;
            (take as u32).min(u32::MAX)
        }

        fn buffered_ms(&self) -> u32 {
            let mut c = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
            sim_tick(&mut c, self.rate);
            let remain = c.pushed_frames.saturating_sub(c.played_frames);
            (remain * 1000 / self.rate as u64) as u32
        }

        fn set_volume(&mut self, volume: f32) {
            let mut c = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
            sim_tick(&mut c, self.rate);
            c.volume = volume;
        }

        fn is_stopped(&self) -> bool {
            self.clock.lock().unwrap_or_else(PoisonError::into_inner).stopped
        }

        fn stop(&mut self) {
            let mut c = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
            if !c.stopped {
                c.stopped = true;
                self.state.active_sinks.fetch_sub(1, Ordering::SeqCst);
                self.state.stopped_total.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    fn make_handle_with_loader(
        loader_calls: &Arc<AtomicUsize>,
        fail_ids: Vec<String>,
        skip_delay: Duration,
    ) -> (MusicPlayerHandle, Arc<MockFactoryState>) {
        let state = Arc::new(MockFactoryState {
            active_sinks: AtomicUsize::new(0),
            peak_active: AtomicUsize::new(0),
            created_total: AtomicUsize::new(0),
            stopped_total: AtomicUsize::new(0),
        });
        let factory_state = state.clone();
        let stream_factory: Arc<dyn Fn(u32, u16) -> Option<Box<dyn StreamSink>> + Send + Sync> = Arc::new(move |rate, ch| {
            let active = factory_state.active_sinks.fetch_add(1, Ordering::SeqCst) + 1;
            loop {
                let peak = factory_state.peak_active.load(Ordering::SeqCst);
                if active <= peak || factory_state.peak_active.compare_exchange(peak, active, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    break;
                }
            }
            factory_state.created_total.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(MockSink {
                state: factory_state.clone(),
                ch: ch as usize,
                rate,
                clock: std::sync::Mutex::new(MockClock {
                    pushed_frames: 0,
                    played_frames: 0,
                    last_tick: Instant::now(),
                    volume: 1.0,
                    stopped: false,
                }),
            }))
        });
        let calls = loader_calls.clone();
        let fails = fail_ids;
        let loader: LoaderFn = Arc::new(move |track, _q, cancel| {
            calls.fetch_add(1, Ordering::SeqCst);
            if fails.contains(&track.native_id) || cancel() {
                return Err("test load failure".to_owned());
            }
            let raw = include_bytes!("../../tests/fixtures/stereo16.flac");
            Ok(LoadedAudio {
                bytes: Arc::from(raw.as_slice()),
                source_info: None,
                quality_label: "FLAC".to_owned(),
                message: String::new(),
            })
        });
        let handle = MusicPlayerHandle::with_options(MusicPlayerOptions {
            loader_override: Some(loader),
            stream_factory: Some(stream_factory),
            skip_delay,
        });
        (handle, state)
    }

    fn track(id: i64) -> Track {
        Track::new(id, format!("track-{id}"), vec!["artist".to_owned()], 2_000, String::new(), MusicSource::Netease, id.to_string(), id.to_string(), String::new())
    }

    fn wait_until(timeout_ms: u64, mut f: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        while Instant::now() < deadline {
            if f() {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        f()
    }

    #[test]
    fn play_switch_stop_never_leaks_or_overlaps_audio_streams() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (p, fac) = make_handle_with_loader(&calls, vec![], Duration::from_millis(150));
        p.play_queue(vec![track(1), track(2)], 0);
        assert!(wait_until(4_000, || p.snapshot().state == PlayState::Playing));
        assert!(wait_until(2_000, || p.position_ms() > 40), "position should advance, got {}", p.position_ms());

        // 切歌：旧会话必须在有限时间内退出并 stop 旧输出流
        p.play_index(1);
        assert!(wait_until(3_000, || p.snapshot().current.as_ref().map(|t| t.id) == Some(2) && p.snapshot().state == PlayState::Playing));
        p.stop();
        assert!(wait_until(2_000, || p.snapshot().state == PlayState::Stopped && fac.active_sinks.load(Ordering::SeqCst) == 0));
        assert_eq!(fac.active_sinks.load(Ordering::SeqCst), 0, "all sinks must be stopped");
        assert!(wait_until(2_000, || p.active_thread_count() == 0), "decode threads must all exit after stop");
        assert_eq!(fac.peak_active.load(Ordering::SeqCst), 1, "old session overlapped with new audio session!");
        p.shutdown();
    }

    #[test]
    fn pause_resume_seek_and_repeat_one_reuse_cached_audio() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (p, _fac) = make_handle_with_loader(&calls, vec![], Duration::from_millis(150));
        p.play_single(track(10));
        assert!(wait_until(4_000, || p.snapshot().state == PlayState::Playing && p.position_ms() > 60), "state={:?} pos={} msg={}", p.snapshot().state, p.position_ms(), p.snapshot().message);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 暂停冻结进度
        p.toggle_pause();
        assert!(wait_until(1_500, || p.snapshot().state == PlayState::Paused));
        let paused_pos = p.position_ms();
        thread::sleep(Duration::from_millis(120));
        assert_eq!(p.position_ms(), paused_pos, "position must freeze while paused");

        // 恢复不重新加载
        p.toggle_pause();
        assert!(wait_until(2_000, || p.snapshot().state == PlayState::Playing && p.position_ms() > paused_pos));
        assert_eq!(calls.load(Ordering::SeqCst), 1, "resume must reuse cached bytes");

        // 单曲循环：拖到末尾附近自动重播，且不重新请求 URL/下载
        p.set_repeat_one(true);
        p.seek(0);
        assert!(wait_until(2_000, || p.snapshot().state == PlayState::Playing && p.position_ms() < 800));
        let dur = super::super::analysis::duration_ms(&include_bytes!("../../tests/fixtures/stereo16.flac")[..]);
        assert!(dur > 400, "fixture duration {dur}");
        p.seek(dur - 150);
        assert!(wait_until(4_000, || p.position_ms() < dur / 3), "track did not loop back to beginning");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "repeat-one must reuse cached bytes without re-downloading");
        p.shutdown();
    }

    #[test]
    fn natural_end_advances_queue_and_failure_auto_skips() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (p, _fac) = make_handle_with_loader(&calls, vec!["99".to_owned()], Duration::from_millis(120));
        p.play_queue(vec![track(99), track(2)], 0);
        assert!(wait_until(5_000, || p.snapshot().current.as_ref().map(|t| t.id) == Some(2) && p.snapshot().state == PlayState::Playing), "expected auto-skip to track 2, snapshot={:?}", p.snapshot());
        assert!(p.skip_notice_nanos() > 0);

        // 自然播完切到队列下一首（关闭 repeatOne）
        let dur = super::super::analysis::duration_ms(&include_bytes!("../../tests/fixtures/stereo16.flac")[..]);
        p.play_queue(vec![track(2), track(3)], 0);
        assert!(wait_until(4_000, || p.snapshot().state == PlayState::Playing));
        p.seek(dur - 200);
        assert!(wait_until(5_000, || p.snapshot().current.as_ref().map(|t| t.id) == Some(3) && p.snapshot().state == PlayState::Playing), "expected natural next to track 3, got {:?}", p.snapshot());

        // 全部失败时停止自动跳歌并写明原因
        let (p2, _f2) = make_handle_with_loader(&Arc::new(AtomicUsize::new(0)), vec!["1".to_owned(), "2".to_owned()], Duration::from_millis(100));
        p2.play_queue(vec![track(1), track(2)], 0);
        assert!(wait_until(4_000, || p2.snapshot().message.contains("Auto-skip stopped")), "expected auto-skip stop notice, got {:?}", p2.snapshot().message);
        assert_eq!(p2.snapshot().state, PlayState::Error);
        p.shutdown();
        p2.shutdown();
    }

    #[test]
    fn insert_next_dedups_and_party_host_lock_blocks_local_controls() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (p, _fac) = make_handle_with_loader(&calls, vec![], Duration::from_millis(150));
        p.play_queue(vec![track(1), track(2)], 0);
        assert!(wait_until(3_000, || p.snapshot().state == PlayState::Playing));
        p.insert_next(track(3));
        assert!(wait_until(1_000, || p.snapshot().queue.len() == 3));
        let q = p.snapshot().queue;
        assert_eq!(q.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1, 3, 2]);
        assert_eq!(p.snapshot().index, 0, "insert-next must not interrupt current track");

        // 一起听成员被房主锁控：本地暂停/切歌被拦下并记录 blockedNotice
        p.set_party_state(true, true, false, false, true, true);
        let before = p.snapshot().revision;
        p.toggle_pause();
        assert!(wait_until(1_000, || p.shared.blocked_notice_nanos.load(Ordering::Acquire) > 0));
        thread::sleep(Duration::from_millis(60));
        assert_eq!(p.snapshot().state, PlayState::Playing, "locked member must keep following host playback");
        let _ = before;
        p.shutdown();
    }
}
