//! M2 三音源在线 API 总模块（对应上游 `MusicSources.kt` 中 `MusicSourceApi` 与 `CloudDrives.kt`）。
//!
//! 线程模型：本模块所有方法均为**同步阻塞 I/O**，只允许在后台工作线程（`WorkerPool` / 登录守护线程）调用；
//! 游戏主 Tick 通过 `WorkerPool::submit` 投递闭包并用 `bus::InboxSender` 异步收取结果事件，严禁主线程直接调用。
//! 所有 API 客户端支持注入 `Arc<dyn HttpTransport>`（或等价的闭包 transport），单测全部使用内存假传输层，零外网请求。

pub mod accounts;
pub mod cookie;
pub mod service;
pub mod credential;
pub mod crypto;
pub mod http;
pub mod kugou;
pub mod netease;
pub mod qq;
#[cfg(not(target_arch = "wasm32"))]
pub mod qq_channel;
#[cfg(target_arch = "wasm32")]
#[path = "qq_channel_wasm.rs"]
pub mod qq_channel;
pub mod qr;

use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use serde_json::Value;

use crate::error::{Error, Result};
use crate::lyric::Lyrics;
use crate::music::model::{AudioQuality, Artist, MusicSource, Playlist, Track};

/// 音源解析后的可播放音频地址（上游 `NeteaseApi.SongUrl` / `QqPlayback` / `KugouPlayback` 结果统一形态）。
#[derive(Debug, Clone, PartialEq)]
pub struct SourceAudio {
    pub url: String,
    pub trial_only: bool,
    pub gain_db: f32,
    pub peak: f32,
    pub replaced: bool,
}

impl SourceAudio {
    pub fn new(url: impl Into<String>, trial_only: bool) -> Self {
        Self { url: url.into(), trial_only, gain_db: 0.0, peak: 0.0, replaced: false }
    }
}

pub fn gson_str(obj: &Value, key: &str) -> String {
    match obj.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

pub fn gson_i64(obj: &Value, key: &str) -> i64 {
    match obj.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

pub fn gson_i32(obj: &Value, key: &str) -> i32 {
    gson_i64(obj, key) as i32
}

pub fn gson_bool(obj: &Value, key: &str, default: bool) -> bool {
    match obj.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().map(|v| v != 0).unwrap_or(default),
        Some(Value::String(s)) => s == "true" || s.parse::<i64>().map(|v| v != 0).unwrap_or(default),
        _ => default,
    }
}

pub fn arr<'a>(obj: &'a Value, key: &str) -> Vec<&'a Value> {
    obj.get(key).and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default()
}

pub fn obj<'a>(val: &'a Value, key: &str) -> Option<&'a Value> {
    val.get(key).filter(|v| v.is_object())
}

pub fn is_valid_mid(mid: &str) -> bool {
    let n = mid.len();
    (1..=64).contains(&n) && mid.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn is_valid_digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_digit())
}

/// 与上游 `CloudDrives` 完全一致的固定负数导航 ID（绝不与真实歌单 ID 冲突）。
pub mod cloud_drives {
    pub const QQ_ID: i64 = -163_004;
    pub const KUGOU_ID: i64 = -163_005;
    pub const NETEASE_ID: i64 = -163_003;

    pub fn id(source: crate::music::model::MusicSource) -> i64 {
        match source {
            crate::music::model::MusicSource::Netease => NETEASE_ID,
            crate::music::model::MusicSource::Qq => QQ_ID,
            crate::music::model::MusicSource::Kugou => KUGOU_ID,
        }
    }

    pub fn note(source: crate::music::model::MusicSource) -> &'static str {
        match source {
            crate::music::model::MusicSource::Qq => "Only uploads matched to QQ Music's catalog are shown. Original unmatched files are not supported.",
            crate::music::model::MusicSource::Kugou => "Cloud uploads support MP3, Ogg Vorbis and FLAC. Private cloud tracks cannot be shared in Listen Together.",
            crate::music::model::MusicSource::Netease => "",
        }
    }

    pub fn is_private_track(track: &crate::music::model::Track) -> bool {
        track.source == crate::music::model::MusicSource::Kugou && track.cloud
    }
}

pub fn album_title(track: &Track) -> String {
    if track.album_name.trim().is_empty() {
        "Unknown album".to_owned()
    } else {
        track.album_name.clone()
    }
}

/// 上游 `MusicSourceApi` 完整接口（参数/返回语义对齐上游，默认实现与上游一致）。
pub trait MusicSourceApi: Send + Sync {
    fn source(&self) -> MusicSource;
    fn library_warning(&self) -> String {
        String::new()
    }
    fn search(&self, query: &str, cancel: &dyn Fn() -> bool) -> Result<Vec<Track>>;
    fn song_url(&self, track: &Track, quality: AudioQuality, cancel: &dyn Fn() -> bool) -> Result<Option<SourceAudio>>;
    fn lyrics(&self, track: &Track, cancel: &dyn Fn() -> bool) -> Result<Option<Lyrics>>;
    fn playlists(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }
    fn recommend(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }
    fn charts(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }
    fn playlist_tracks(&self, _id: i64) -> Result<Vec<Track>> {
        Ok(Vec::new())
    }

    fn has_artists(&self) -> bool {
        false
    }
    fn artist(&self, _id: &str) -> Result<Option<Artist>> {
        Ok(None)
    }
    fn artist_albums(&self, _id: &str) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }
    fn find_artist(&self, _name: &str) -> Result<String> {
        Ok(String::new())
    }
    fn album_of(&self, _track: &Track) -> Result<Option<Playlist>> {
        Ok(None)
    }

    fn has_saved_albums(&self) -> bool {
        false
    }
    fn saved_albums(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }

    fn can_like(&self) -> bool {
        false
    }
    fn liked_state(&self, _track: &Track) -> bool {
        false
    }
    fn set_liked(&self, _track: &Track, _like: bool) -> Result<()> {
        Err(Error::source_access("This source has no liked songs."))
    }

    fn can_add_to_playlist(&self) -> bool {
        false
    }
    fn editable_playlists(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }
    fn add_to_playlist(&self, _playlist: &Playlist, _track: &Track) -> Result<bool> {
        Err(Error::source_access("This source cannot add songs to playlists."))
    }
}

pub fn check_cancel(cancel: &dyn Fn() -> bool) -> Result<()> {
    if cancel() {
        Err(Error::cancelled())
    } else {
        Ok(())
    }
}

/// 全局注册中心（对应上游 `MusicSources` 单例）：持有三音源实现与当前选中音源。
/// 内部全部是不可变 Arc 实例 + Mutex/RwLock，无 unsafe `static mut`。
pub struct SourcesRegistry {
    selected: RwLock<MusicSource>,
    netease: Arc<netease::NeteaseApi>,
    qq: Arc<qq::QqMusicSource>,
    kugou: Arc<kugou::KugouMusicSource>,
}

fn shared_http_transport() -> Arc<dyn http::HttpTransport> {
    static T: OnceLock<Arc<dyn http::HttpTransport>> = OnceLock::new();
    T.get_or_init(|| Arc::new(http::UreqTransport::new())).clone()
}

pub fn global_sources() -> &'static SourcesRegistry {
    static REG: OnceLock<SourcesRegistry> = OnceLock::new();
    REG.get_or_init(|| {
        let transport = shared_http_transport();
        let cred_dir = credential::CredentialStore::user_dir();
        SourcesRegistry {
            selected: RwLock::new(MusicSource::Netease),
            netease: Arc::new(netease::NeteaseApi::new(transport.clone(), cred_dir.clone())),
            qq: Arc::new(qq::QqMusicSource::new(transport.clone(), cred_dir.clone())),
            kugou: Arc::new(kugou::KugouMusicSource::new(transport, cred_dir)),
        }
    })
}

impl SourcesRegistry {
    pub fn selected(&self) -> MusicSource {
        *self.selected.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_selected(&self, source: MusicSource) {
        *self.selected.write().unwrap_or_else(PoisonError::into_inner) = source;
    }

    pub fn netease(&self) -> &Arc<netease::NeteaseApi> {
        &self.netease
    }

    pub fn kugou(&self) -> &Arc<kugou::KugouMusicSource> {
        &self.kugou
    }

    pub fn api(&self, source: MusicSource) -> Arc<dyn MusicSourceApi> {
        match source {
            MusicSource::Netease => self.netease.clone(),
            MusicSource::Qq => self.qq.clone(),
            MusicSource::Kugou => self.kugou.clone(),
        }
    }
}

/// 供 QQ / 酷狗模块读取账号会话的便捷入口。
pub fn account_for(source: MusicSource) -> Option<accounts::NativeAccount> {
    accounts::global_accounts().get(source)
}

/// 串行化凭证文件目录锁（供模块内部持有 Mutex 引用使用）。
pub fn lock_unpoison<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gson_helpers_and_cloud_ids_match_upstream() {
        let v = serde_json::json!({"s": "12", "n": 34, "b": true});
        assert_eq!(gson_str(&v, "n"), "34");
        assert_eq!(gson_i64(&v, "s"), 12);
        assert!(gson_bool(&v, "b", false));
        assert_eq!(cloud_drives::id(MusicSource::Netease), -163_003);
        assert_eq!(cloud_drives::QQ_ID, -163_004);
        assert_eq!(cloud_drives::KUGOU_ID, -163_005);
        assert!(is_valid_mid("001Abc")); assert!(!is_valid_mid("../bad"));
    }
}
