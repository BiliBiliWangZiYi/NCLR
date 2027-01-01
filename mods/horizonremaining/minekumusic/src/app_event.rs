//! 后台工作线程回传给游戏主线程的事件消息。

use crate::config::store::LoadOutcome;
use crate::lyric::Lyrics;
use crate::music::model::{MusicSource, Playlist, Track};
use crate::sources::SourceAudio;

#[derive(Debug)]
pub enum WorkerEvent {
    ConfigLoaded(Box<LoadOutcome>),
    /// `Ok(true)` = 写入了新内容；`Ok(false)` = 内容未变化跳过写盘；`Err` = 错误描述。
    ConfigSaved(std::result::Result<bool, String>),
    /// M2 在线音源、歌词、账号与扫码登录后台任务回传事件。
    Source(Box<SourceWorkerEvent>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrLoginKind {
    Netease,
    Qq,
    KugouNormal,
    KugouConcept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrUiPhase {
    Idle,
    Loading,
    WaitingScan,
    Scanned,
    Success,
    Expired,
    Failed,
}

#[derive(Debug)]
pub enum SourceWorkerEvent {
    AccountsWarmed,
    AccountChanged { source: MusicSource, logged_in: bool },
    Search { request_id: u64, source: MusicSource, result: std::result::Result<Vec<Track>, String> },
    SongUrl { request_id: u64, track_key: String, source: MusicSource, result: std::result::Result<Option<SourceAudio>, String> },
    Lyrics { request_id: u64, track_key: String, source: MusicSource, result: std::result::Result<Option<Lyrics>, String> },
    Playlists { request_id: u64, source: MusicSource, tab: PlaylistTab, result: std::result::Result<Vec<Playlist>, String> },
    PlaylistTracks { request_id: u64, source: MusicSource, playlist_id: i64, result: std::result::Result<Vec<Track>, String> },
    Liked { source: MusicSource, track_id: String, liked: bool, ok: bool },
    PlaylistsChanged { source: MusicSource },
    QrPng { session_id: u64, png: Vec<u8> },
    QrPhase { session_id: u64, phase: QrUiPhase, message: String },
    QrFinished { session_id: u64, ok: bool, message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaylistTab {
    Library,
    Recommend,
    Charts,
}
