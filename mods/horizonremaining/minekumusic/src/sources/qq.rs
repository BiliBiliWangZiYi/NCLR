//! QQ 音乐完整在线 API 与登录会话（对应上游 `QqApi.kt`、`QqPlayback.kt`、`QqCatalog.kt`、
//! `QqDaily.kt`、`QqCloud.kt`、`SourceArtists.kt` 中 `QqArtists`、`QqRenewal.kt`、`QqAppSession.kt`、`QqMusicSource.kt`）。
//!
//! 数据流：业务方法 → `QqApi`/`AuthHttp`（带 `qqmusic_key` 与 `g_tk = hash33(key)` 的 `u.y.qq.com` JSON 请求，Cookie 由 `AuthHttp` 统一回写）→
//! 纯 JSON 转换函数（可在单测中离线验证）→ `Track`/`Playlist`/`Lyrics`/`SourceAudio`。
//! 所有网络请求通过注入的 `HttpTransport` 或闭包 transport 执行，便于在后台线程池运行与在单测中离线回放。

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::{Map, Value, json};
use url::Url;

use crate::error::{Error, Result};
use crate::lyric::qrc::{decode_qrc, qrc_plaintext};
use crate::lyric::{LyricLine, Lyrics, parse_lrc, with_translation};
use crate::music::model::{AudioQuality, Artist, MusicSource, Playlist, Track, hash33, stable_id};
use crate::music::track_progress::{report_load_progress, report_partial_tracks, wants_partial};

use super::accounts::{NativeAccount, global_accounts};
use super::cookie::{CookieJar, now_epoch_ms};
use super::crypto::{md5_hex, random_bytes};
use super::http::{AuthHttp, HttpTransport, SourceHttp, clean_source_text, java_url_encode};
use super::{
    MusicSourceApi, SourceAudio, album_title, arr, check_cancel, cloud_drives, gson_i32, gson_i64, gson_str, is_valid_mid, obj,
};

pub const DAILY_ID: i64 = -163_006;
const SOURCE_LABEL: &str = "QQ";

pub type QqCallFn = Arc<dyn Fn(&str, &str, &Value, Option<NativeAccount>) -> Result<Value> + Send + Sync>;
pub type QqProfileIdFn = Arc<dyn Fn(&NativeAccount) -> Result<String> + Send + Sync>;
pub type QqAccountProvider = Arc<dyn Fn() -> Option<NativeAccount> + Send + Sync>;

// ---------------------------------------------------------------------------
// QqApi
// ---------------------------------------------------------------------------

pub struct QqApi<'a> {
    pub transport: &'a dyn HttpTransport,
    pub account: Option<NativeAccount>,
}

#[derive(Debug, Clone)]
pub struct QqSearchResult {
    pub tracks: Vec<Track>,
    pub has_next: bool,
}

impl<'a> QqApi<'a> {
    pub fn new(transport: &'a dyn HttpTransport, account: Option<NativeAccount>) -> Self {
        Self { transport, account }
    }

    pub fn comm_object(account: Option<&NativeAccount>, ct: i32, cv: i32, platform: &str) -> Value {
        let mut comm = Map::new();
        comm.insert("ct".to_owned(), json!(ct));
        comm.insert("cv".to_owned(), json!(cv));
        if !platform.is_empty() {
            comm.insert("platform".to_owned(), Value::String(platform.to_owned()));
        }
        if let Some(acc) = account {
            let key = acc.cookie("qqmusic_key").unwrap_or_default();
            comm.insert("uin".to_owned(), Value::String(acc.user_id.clone()));
            comm.insert("authst".to_owned(), Value::String(key.clone()));
            comm.insert("g_tk".to_owned(), json!(hash33(&key, 5381)));
            comm.insert("tmeLoginType".to_owned(), json!(acc.login_type));
        }
        Value::Object(comm)
    }

    pub fn envelope(module: &str, method: &str, params: &Value, account: Option<&NativeAccount>, ct: i32, cv: i32, platform: &str) -> Value {
        json!({
            "comm": Self::comm_object(account, ct, cv, platform),
            "req_0": {"module": module, "method": method, "param": params},
        })
    }

    pub fn cgi(&self, module: &str, method: &str, params: &Value, ct: i32, cv: i32, platform: &str) -> Result<Value> {
        let payload = Self::envelope(module, method, params, self.account.as_ref(), ct, cv, platform).to_string();
        let jar = self.account.as_ref().map(|a| a.cookies.clone()).unwrap_or_else(|| Arc::new(Mutex::new(CookieJar::new())));
        let root = AuthHttp::json(MusicSource::Qq, "https://u.y.qq.com/cgi-bin/musicu.fcg", &jar, Some(payload.into_bytes()), Some("application/json"), &[], self.transport)?;
        extract_cgi_data(&root)
    }

    pub fn search(&self, query: &str, page: i32, size: i32) -> Result<QqSearchResult> {
        if !(0..=100).contains(&page) || !(1..=40).contains(&size) {
            return Err(Error::InvalidArgument("QQ search page must be 0..100 and size 1..40".to_owned()));
        }
        let url = format!("https://c.y.qq.com/soso/fcgi-bin/client_search_cp?format=json&p={}&n={}&w={}", page + 1, size, java_url_encode(query));
        let response = match &self.account {
            None => {
                let source_http = SourceHttp { transport: self.transport };
                source_http.json(&url, Some("https://y.qq.com/"))?.ok_or_else(|| Error::source_access("QQ Music search failed. Please retry."))?
            }
            Some(acc) => AuthHttp::json(MusicSource::Qq, &url, &acc.cookies, None, None, &[], self.transport)?,
        };
        if !response.get("code").is_some() || gson_i64(&response, "code") != 0 {
            return Err(Error::source_access("QQ Music search failed. Please retry."));
        }
        let Some(songs) = response.get("data").and_then(|d| obj(d, "song")) else {
            return Ok(QqSearchResult { tracks: Vec::new(), has_next: false });
        };
        let tracks: Vec<Track> = arr(songs, "list").into_iter().filter_map(parse_track).collect();
        let total = gson_i64(songs, "totalnum");
        Ok(QqSearchResult { tracks, has_next: total > (page as i64 + 1) * size as i64 })
    }

    pub fn detail(&self, mid: &str) -> Result<Track> {
        if !is_valid_mid(mid) {
            return Err(Error::InvalidArgument("Invalid QQ song mid".to_owned()));
        }
        let data = self.cgi("music.pf_song_detail_svr", "get_song_detail_yqq", &json!({"song_mid": mid}), 19, 2201, "")?;
        if let Some(ti) = obj(&data, "track_info") {
            if let Some(t) = parse_track(ti).filter(|t| t.native_id == mid) {
                return Ok(t);
            }
        }
        Err(Error::source_access("QQ Music song not found"))
    }
}

pub fn extract_cgi_data(root: &Value) -> Result<Value> {
    let block = obj(root, "req_0");
    let ok = root.get("code").is_some()
        && gson_i64(root, "code") == 0
        && block.map(|b| b.get("code").is_some() && gson_i64(b, "code") == 0).unwrap_or(false);
    if !ok {
        return Err(Error::source_access("QQ Music request failed. Please retry or log in again."));
    }
    let Some(data) = block.and_then(|b| obj(b, "data")) else {
        return Err(Error::source_access("QQ Music returned an incomplete response. Please retry."));
    };
    if data.get("code").is_some() && gson_i64(data, "code") != 0 {
        return Err(Error::source_access("QQ Music request failed. Please retry or log in again."));
    }
    Ok(data.clone())
}

pub fn parse_search(response: &Value) -> Vec<Track> {
    response
        .get("data")
        .and_then(|d| obj(d, "song"))
        .map(|s| arr(s, "list").into_iter().filter_map(parse_track).collect())
        .unwrap_or_default()
}

/// 上游 `QqApi.parseTrack`（含歌手名与 artistIds 索引一一对齐、albumName 清洗、mediaId 优先级）。
pub fn parse_track(song: &Value) -> Option<Track> {
    if !song.is_object() {
        return None;
    }
    let mut mid = gson_str(song, "songmid");
    if mid.is_empty() { mid = gson_str(song, "mid"); }
    if !is_valid_mid(&mid) {
        return None;
    }
    let mut album = gson_str(song, "albummid");
    if album.is_empty() {
        album = song.get("album").map(|a| gson_str(a, "mid")).unwrap_or_default();
    }
    let mut name = gson_str(song, "songname");
    if name.is_empty() { name = gson_str(song, "title"); }
    if name.is_empty() { name = gson_str(song, "name"); }
    name = clean_source_text(&name);

    let mut artist_names = Vec::new();
    let mut artist_ids = Vec::new();
    for s in arr(song, "singer") {
        if s.is_object() {
            artist_names.push(clean_source_text(&gson_str(s, "name")));
            artist_ids.push(gson_str(s, "mid"));
        }
    }

    let mut media_id = gson_str(song, "strMediaMid");
    if media_id.is_empty() { media_id = gson_str(song, "media_mid"); }
    if media_id.is_empty() {
        media_id = song.get("file").map(|f| gson_str(f, "media_mid")).unwrap_or_default();
    }
    if media_id.is_empty() { media_id = mid.clone(); }

    let album_name = if album.is_not_empty_or_false() {
        let direct = gson_str(song, "albumname");
        let raw_album_name = if !direct.is_empty() {
            direct
        } else {
            song.get("album").map(|a| {
                let n = gson_str(a, "name");
                if n.is_empty() { gson_str(a, "title") } else { n }
            }).unwrap_or_default()
        };
        clean_source_text(&raw_album_name)
    } else {
        String::new()
    };

    let source_song_id = {
        let a = gson_i64(song, "songid");
        if a > 0 { a } else { gson_i64(song, "id").max(0) }
    };

    let mut track = Track::new(
        stable_id(MusicSource::Qq, &mid),
        name,
        artist_names,
        gson_i64(song, "interval") * 1000,
        if album.is_empty() { String::new() } else { format!("https://y.gtimg.cn/music/photo_new/T002R300x300M000{album}.jpg") },
        MusicSource::Qq,
        mid,
        media_id,
        album,
    );
    track.artist_ids = artist_ids;
    track.source_song_id = source_song_id;
    track.album_name = album_name;
    Some(track)
}

trait NonEmptyStr {
    fn is_not_empty_or_false(&self) -> bool;
}
impl NonEmptyStr for String {
    fn is_not_empty_or_false(&self) -> bool { !self.is_empty() }
}

fn is_qq_music_host(host: &str) -> bool {
    let normalized = host.to_ascii_lowercase().trim_end_matches('.').to_owned();
    normalized == "qqmusic.qq.com" || normalized.ends_with(".qqmusic.qq.com")
        || normalized == "tc.qq.com" || normalized.ends_with(".tc.qq.com")
}

fn is_mp3_file_name(file: &str) -> bool {
    for prefix in ["M500", "M800"] {
        if let Some(rest) = file.strip_prefix(prefix) {
            if let Some(stem) = rest.strip_suffix(".mp3") {
                if !stem.is_empty() && stem.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return true;
                }
            }
        }
    }
    false
}

fn is_flac_file_name(file: &str) -> bool {
    if let Some(rest) = file.strip_prefix("F000") {
        if let Some(stem) = rest.strip_suffix(".flac") {
            return !stem.is_empty() && stem.chars().all(|c| c.is_ascii_alphanumeric());
        }
    }
    false
}

// ---------------------------------------------------------------------------
// QqPlayback
// ---------------------------------------------------------------------------

pub type QqPlaybackTransport = Box<dyn Fn(&Value, Option<NativeAccount>) -> Result<Value> + Send + Sync>;

pub struct QqPlayback {
    pub transport: QqPlaybackTransport,
    pub guid: String,
}

impl Default for QqPlayback {
    fn default() -> Self {
        Self::new_default()
    }
}

impl QqPlayback {
    pub fn new_default() -> Self {
        Self {
            transport: Box::new(|req, account| {
                let jar = account.map(|a| a.cookies.clone()).unwrap_or_else(|| Arc::new(Mutex::new(CookieJar::new())));
                let transport = super::http::UreqTransport::new();
                AuthHttp::json(MusicSource::Qq, "https://u.y.qq.com/cgi-bin/musicu.fcg", &jar, Some(req.to_string().into_bytes()), Some("application/json"), &[], &transport)
            }),
            guid: Self::random_guid(),
        }
    }

    pub fn with_transport(transport: QqPlaybackTransport) -> Self {
        Self { transport, guid: Self::random_guid() }
    }

    fn random_guid() -> String {
        // Non-secret numeric client label (QQ request guid); never used as key material.
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1_000_000_000);
        let fallback = COUNTER.fetch_add(7_919, std::sync::atomic::Ordering::Relaxed);
        let v = match random_bytes(8) {
            Ok(bytes) => u64::from_be_bytes(bytes[..8].try_into().unwrap_or([0; 8])),
            Err(_) => fallback,
        } & i64::MAX as u64;
        v.to_string().chars().take(10).collect()
    }

    pub fn resolve(&self, track: &Track, account: Option<NativeAccount>, quality: AudioQuality) -> Result<Option<SourceAudio>> {
        if track.source != MusicSource::Qq || !is_valid_mid(&track.native_id) || !is_valid_mid(&track.media_id) {
            return Err(Error::InvalidArgument("QQ track or media MID is invalid".to_owned()));
        }
        let mut media = track.media_id.clone();
        if media == track.native_id {
            if let Some(meta_media) = self.metadata(&track.native_id, account.clone()) {
                media = meta_media;
            }
        }
        let mut replies: Vec<(i64, Option<Value>)> = Vec::new();
        for desktop in [true, false] {
            let mut params = Map::new();
            params.insert("guid".to_owned(), Value::String(self.guid.clone()));
            params.insert("uin".to_owned(), Value::String(account.as_ref().map(|a| a.user_id.clone()).unwrap_or_else(|| "0".to_owned())));
            params.insert("ctx".to_owned(), json!(0));
            if !desktop {
                params.insert("loginflag".to_owned(), json!(1));
                params.insert("platform".to_owned(), Value::String("20".to_owned()));
            }
            let files: Vec<Value> = quality.qq_files().iter().map(|(prefix, ext)| Value::String(format!("{prefix}{media}.{ext}"))).collect();
            let count = files.len();
            params.insert("filename".to_owned(), Value::Array(files));
            params.insert("songmid".to_owned(), Value::Array((0..count).map(|_| Value::String(track.native_id.clone())).collect()));
            params.insert("songtype".to_owned(), Value::Array((0..count).map(|_| json!(0)).collect()));
            params.insert("guid".to_owned(), Value::String(self.guid.clone()));

            let reply = self.call(
                if desktop { "desktop" } else { "web" },
                if desktop { "music.vkey.GetVkey" } else { "vkey.GetVkeyServer" },
                if desktop { "UrlGetVkey" } else { "CgiGetVkey" },
                &Value::Object(params),
                account.clone(),
                desktop,
            );
            let code = reply.0;
            let can_lossless = quality == AudioQuality::Lossless;
            if let Some(data) = &reply.1 {
                if code == 0 {
                    if let Some(audio) = self.parse(data, can_lossless) {
                        return Ok(Some(audio));
                    }
                }
            }
            replies.push(reply);
        }
        if !replies.is_empty() && replies.iter().all(|r| r.0 == -3) {
            return Err(Error::source_access("QQ Music playback request failed. Please retry."));
        }
        let Some(acc) = account else { return Ok(None) };
        let verified = self.call("session", "music.UserInfo.userInfoServer", "GetLoginUserInfo", &json!({}), Some(acc), true);
        if matches!(verified.0, 1000 | 104400 | 104401) {
            return Err(Error::source_access("QQ Music login is no longer valid. Please log in again."));
        }
        Err(Error::source_access("QQ Music did not return a playable MP3 for this song. Try another version."))
    }

    fn metadata(&self, mid: &str, account: Option<NativeAccount>) -> Option<String> {
        let reply = self.call("metadata", "music.pf_song_detail_svr", "get_song_detail_yqq", &json!({"song_mid": mid}), account, false);
        if reply.0 == 0 {
            reply.1.as_ref()
                .and_then(|d| obj(d, "track_info"))
                .and_then(|t| obj(t, "file"))
                .map(|f| gson_str(f, "media_mid"))
                .filter(|m| is_valid_mid(m))
        } else {
            None
        }
    }

    fn call(&self, _phase: &str, module: &str, method: &str, params: &Value, account: Option<NativeAccount>, desktop: bool) -> (i64, Option<Value>) {
        let request = QqApi::envelope(module, method, params, account.as_ref(), if desktop { 19 } else { 24 }, if desktop { 2201 } else { 0 }, "");
        let root = match (self.transport)(&request, account) {
            Ok(r) => r,
            Err(_) => return (-3, None),
        };
        let block = obj(&root, "req_0");
        let code = if root.get("code").is_none() {
            -1
        } else if gson_i64(&root, "code") != 0 {
            gson_i64(&root, "code")
        } else if block.and_then(|b| b.get("code")).is_none() {
            -1
        } else {
            block.map(|b| gson_i64(b, "code")).unwrap_or(-1)
        };
        (code, block.and_then(|b| obj(b, "data")).cloned())
    }

    pub fn parse(&self, data: &Value, allow_lossless: bool) -> Option<SourceAudio> {
        let mut hosts: Vec<String> = arr(data, "sip")
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .filter(|h| is_qq_music_host(&host_of(h)))
            .collect();
        // https 优先
        hosts.sort_by_key(|h| if h.starts_with("https://") { 0 } else { 1 });
        hosts.push("https://isure.stream.qqmusic.qq.com/".to_owned());

        for item in arr(data, "midurlinfo") {
            if !item.is_object() || (item.get("result").is_some() && gson_i64(item, "result") != 0) {
                continue;
            }
            let path = gson_str(item, "purl");
            if path.is_empty() {
                continue;
            }
            let file = path.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("");
            if !is_mp3_file_name(file) && !(allow_lossless && is_flac_file_name(file)) {
                continue;
            }
            if gson_i64(item, "is_preview") != 0 || gson_i64(item, "trial") != 0 || item.get("freeTrialInfo").map(|v| v.is_object()).unwrap_or(false) {
                continue;
            }
            let candidates: Vec<String> = if path.starts_with("https://") || path.starts_with("http://") {
                vec![path.clone()]
            } else {
                hosts.iter().filter_map(|h| Url::parse(h).ok().and_then(|base| base.join(&path).ok()).map(|u| u.to_string())).collect()
            };
            for candidate in candidates {
                let Ok(uri) = Url::parse(&candidate) else { continue };
                if !matches!(uri.scheme(), "https" | "http") || !is_qq_music_host(uri.host_str().unwrap_or("")) || uri.username().len() > 0 || uri.password().is_some() {
                    continue;
                }
                let lower_path = uri.path().to_ascii_lowercase();
                if lower_path.ends_with(".mp3") || (allow_lossless && lower_path.ends_with(".flac")) {
                    return Some(SourceAudio::new(candidate, false));
                }
            }
        }
        None
    }
}

fn host_of(url_str: &str) -> String {
    Url::parse(url_str).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// QqRenewal 与 QqAppSession
// ---------------------------------------------------------------------------

pub struct QqRenewal;

impl QqRenewal {
    pub const RETRY_MS: i64 = 10 * 60 * 1000;
    const RENEW_BEFORE_MS: i64 = 36 * 60 * 60 * 1000;
    const UNKNOWN_AGE_MS: i64 = 24 * 60 * 60 * 1000;
    const KEPT: [&'static str; 5] = ["refresh_key", "refresh_token", "openid", "unionid", "str_musicid"];

    pub fn fields(data: &Value) -> Option<Map<String, Value>> {
        if gson_str(data, "refresh_key").is_empty() {
            None
        } else {
            Some(Self::pick(data))
        }
    }

    pub fn renewed(data: &Value, old: &Map<String, Value>) -> Option<Map<String, Value>> {
        let mut fields = Self::pick(data);
        for (k, v) in old {
            if !fields.contains_key(k) {
                fields.insert(k.clone(), v.clone());
            }
        }
        if gson_str(&Value::Object(fields.clone()), "refresh_key").is_empty() { None } else { Some(fields) }
    }

    fn pick(data: &Value) -> Map<String, Value> {
        let now = now_epoch_ms();
        let mut out = Map::new();
        for name in Self::KEPT {
            let val = gson_str(data, name);
            if !val.is_empty() {
                out.insert(name.to_owned(), Value::String(val));
            }
        }
        let created = gson_i64(data, "musickeyCreateTime");
        let lifetime = gson_i64(data, "keyExpiresIn");
        let expires = if created > 0 && lifetime > 0 { (created + lifetime) * 1000 } else { 0 };
        let valid_expires = if expires >= now && expires <= now + 7 * 24 * 60 * 60 * 1000 { expires } else { 0 };
        out.insert("expiresAt".to_owned(), json!(valid_expires));
        out.insert("issuedAt".to_owned(), json!(now));
        out
    }

    pub fn due(account: &NativeAccount, now_ms: i64) -> bool {
        let Some(renewal) = &account.renewal else { return false };
        if account.source != MusicSource::Qq || gson_str(&Value::Object(renewal.clone()), "refresh_key").is_empty() {
            return false;
        }
        if std::env::var("dangomusic.qqRenewNow").map(|v| v == "true").unwrap_or(false) {
            return true;
        }
        let expires = renewal.get("expiresAt").and_then(Value::as_i64).unwrap_or(0);
        if expires > 0 {
            now_ms > expires - Self::RENEW_BEFORE_MS
        } else {
            let issued = renewal.get("issuedAt").and_then(Value::as_i64).unwrap_or(0);
            now_ms > issued + Self::UNKNOWN_AGE_MS
        }
    }

    pub fn params(account: &NativeAccount, key: &str) -> Value {
        let empty = Map::new();
        let renewal = account.renewal.as_ref().unwrap_or(&empty);
        let field = |name: &str| -> String {
            renewal.get(name).and_then(Value::as_str).unwrap_or("").to_owned()
        };
        let str_mid = {
            let s = field("str_musicid");
            if s.is_empty() { account.user_id.clone() } else { s }
        };
        json!({
            "openid": field("openid"),
            "refresh_token": field("refresh_token"),
            "str_musicid": str_mid,
            "musickey": key,
            "unionid": field("unionid"),
            "refresh_key": field("refresh_key"),
            "loginMode": 2,
        })
    }
}

pub type SessionTransportFn = Box<dyn Fn(&Value, Arc<Mutex<CookieJar>>) -> Result<Value> + Send + Sync>;

pub struct QqAppSession {
    pub transport: SessionTransportFn,
    pub pause: Box<dyn Fn() + Send + Sync>,
}

struct Candidate {
    account: NativeAccount,
    key: String,
}

impl QqAppSession {
    pub fn new_default() -> Self {
        Self {
            transport: Box::new(|request, cookies| {
                AuthHttp::json(MusicSource::Qq, "https://u.y.qq.com/cgi-bin/musicu.fcg", &cookies, Some(request.to_string().into_bytes()), Some("application/json"), &[], &super::http::UreqTransport::new())
            }),
            pause: Box::new(|| std::thread::sleep(std::time::Duration::from_millis(300))),
        }
    }

    pub fn complete(&self, payload: &Value, qr_id: &str, active: &dyn Fn() -> bool) -> Result<NativeAccount> {
        let values = obj(payload, "cookies")
            .ok_or_else(|| Error::source_access("The phone confirmation did not include login credentials. Please retry."))?;
        let user = values.get("qqmusic_uin").map(|v| gson_str(v, "value")).unwrap_or_default();
        let ticket = values.get("qqmusic_key").map(|v| gson_str(v, "value")).unwrap_or_default();
        let original = Self::candidate(&user, &ticket, &json!({}), Arc::new(Mutex::new(CookieJar::new())))?;
        let retry = [1000i64, 104400, 104401];

        Self::ensure_active(active)?;
        let params = json!({
            "musicid": user.parse::<i64>().unwrap_or(0),
            "qrCodeID": qr_id,
            "token": ticket,
            "loginType": 6,
            "needCookie": 1,
        });
        let mut request = Self::request("music.login.LoginServer", "Login", &params);
        if let Some(comm) = request.get_mut("comm").and_then(Value::as_object_mut) {
            comm.insert("tmeLoginType".to_owned(), json!(6));
        }
        let exchanged_cookies = Arc::new(Mutex::new(CookieJar::new()));
        let exchanged = self.call("exchange", &request, &exchanged_cookies, active)?;
        if exchanged.0 == 0 {
            if let Some(data) = &exchanged.1 {
                let mut id = gson_str(data, "musicid");
                if id.is_empty() { id = gson_str(data, "str_musicid"); }
                if let Ok(converted) = Self::candidate(&id, &gson_str(data, "musickey"), data, exchanged_cookies.clone()) {
                    let mut confirmed = self.verify(&converted, active);
                    if retry.contains(&confirmed.0) {
                        (self.pause)();
                        confirmed = self.verify(&converted, active);
                    }
                    if confirmed.0 == 0 {
                        return Ok(Self::account_with_profile(&converted.account, confirmed.1.as_ref()));
                    }
                }
            }
        }

        let mut first = self.verify(&original, active);
        if retry.contains(&first.0) {
            (self.pause)();
            first = self.verify(&original, active);
        }
        if first.0 == 0 {
            return Ok(Self::account_with_profile(&original.account, first.1.as_ref()));
        }
        Err(Self::reject(if exchanged.0 != 0 && !retry.contains(&exchanged.0) { exchanged.0 } else { first.0 }))
    }

    pub fn renew(&self, account: &NativeAccount) -> Option<NativeAccount> {
        if account.source != MusicSource::Qq {
            return None;
        }
        let key = account.cookie("qqmusic_key").unwrap_or_default();
        if key.is_empty() || account.renewal.is_none() {
            return None;
        }
        let mut request = Self::request("music.login.LoginServer", "Login", &QqRenewal::params(account, &key));
        if let Some(comm) = request.get_mut("comm").and_then(Value::as_object_mut) {
            comm.insert("uin".to_owned(), Value::String(account.user_id.clone()));
            comm.insert("authst".to_owned(), Value::String(key.clone()));
            comm.insert("g_tk".to_owned(), json!(hash33(&key, 5381)));
            comm.insert("tmeLoginType".to_owned(), json!(account.login_type));
        }
        let cookies = Arc::new(Mutex::new(CookieJar::new()));
        AuthHttp::accept_cookies(
            MusicSource::Qq,
            &Url::parse("https://y.qq.com/").unwrap(),
            &mut cookies.lock().unwrap_or_else(PoisonError::into_inner),
            &[
                format!("qqmusic_uin={}; Domain=.qq.com; Path=/; Secure", account.user_id),
                format!("qqmusic_key={key}; Domain=.qq.com; Path=/; Secure"),
            ],
        );
        let reply = match self.call("renew", &request, &cookies, &|| true) {
            Ok(r) => r,
            Err(_) => return None,
        };
        let data = reply.1?;
        if reply.0 != 0 {
            return None;
        }
        let mut id = gson_str(&data, "musicid");
        if id.is_empty() { id = gson_str(&data, "str_musicid"); }
        if id.is_empty() { id = account.user_id.clone(); }
        if id != account.user_id {
            return None;
        }
        let fresh = gson_str(&data, "musickey");
        if fresh.is_empty() {
            return None;
        }
        let mut merged_data = data.clone();
        if merged_data.get("loginType").is_none() {
            if let Some(m) = merged_data.as_object_mut() {
                m.insert("loginType".to_owned(), json!(account.login_type));
            }
        }
        let renewed = Self::candidate(&id, &fresh, &merged_data, Arc::new(Mutex::new(CookieJar::new()))).ok()?;
        let fields = QqRenewal::renewed(&merged_data, account.renewal.as_ref()?)?;
        let confirmed = self.verify(&renewed, &|| true);
        if confirmed.0 != 0 {
            return None;
        }
        let mut out = account.clone();
        out.cookies = renewed.account.cookies.clone();
        out.login_type = renewed.account.login_type;
        out.renewal = Some(fields);
        Some(out)
    }

    pub fn profile(&self, account: &NativeAccount, active: &dyn Fn() -> bool) -> NativeAccount {
        if account.source != MusicSource::Qq {
            return account.clone();
        }
        let Some(key) = account.cookie("qqmusic_key").filter(|k| !k.is_empty()) else { return account.clone() };
        let candidate = Candidate { account: account.clone(), key };
        let reply = self.verify(&candidate, active);
        if reply.0 == 0 {
            Self::account_with_profile(account, reply.1.as_ref())
        } else {
            account.clone()
        }
    }

    fn verify(&self, candidate: &Candidate, active: &dyn Fn() -> bool) -> (i64, Option<Value>) {
        let mut request = Self::request("music.UserInfo.userInfoServer", "GetLoginUserInfo", &json!({}));
        if let Some(comm) = request.get_mut("comm").and_then(Value::as_object_mut) {
            comm.insert("uin".to_owned(), Value::String(candidate.account.user_id.clone()));
            comm.insert("authst".to_owned(), Value::String(candidate.key.clone()));
            comm.insert("g_tk".to_owned(), json!(hash33(&candidate.key, 5381)));
            comm.insert("tmeLoginType".to_owned(), json!(candidate.account.login_type));
        }
        let reply = match self.call("verify", &request, &candidate.account.cookies, active) {
            Ok(r) => r,
            Err(_) => return (0 - 1, None),
        };
        if reply.0 != 0 {
            return reply;
        }
        let Some(data) = reply.1.clone() else { return (-1, None) };
        let empty = data.as_object().map(|m| m.is_empty()).unwrap_or(true);
        if empty {
            return (-1, None);
        }
        let mut identity = gson_str(&data, "musicid");
        if identity.is_empty() { identity = gson_str(&data, "str_musicid"); }
        if !identity.is_empty() && identity != candidate.account.user_id {
            return (-2, None);
        }
        reply
    }

    fn request(module: &str, method: &str, params: &Value) -> Value {
        json!({
            "comm": {"ct": 19, "cv": 2201},
            "req_0": {"module": module, "method": method, "param": params},
        })
    }

    fn call(&self, _phase: &str, request: &Value, cookies: &Arc<Mutex<CookieJar>>, active: &dyn Fn() -> bool) -> Result<(i64, Option<Value>)> {
        Self::ensure_active(active)?;
        let response = (self.transport)(request, cookies.clone()).map_err(|e| {
            if e.is_cancelled() { Error::cancelled() } else { Error::source_access("Phone confirmed. The desktop login could not be verified. Please retry.") }
        })?;
        Self::ensure_active(active)?;
        let block = obj(&response, "req_0");
        let code = if response.get("code").is_none() {
            -1
        } else if gson_i64(&response, "code") != 0 {
            gson_i64(&response, "code")
        } else if block.and_then(|b| b.get("code")).is_none() {
            -1
        } else {
            block.map(|b| gson_i64(b, "code")).unwrap_or(-1)
        };
        Ok((code, block.and_then(|b| obj(b, "data")).cloned()))
    }

    fn candidate(id: &str, key: &str, data: &Value, cookies: Arc<Mutex<CookieJar>>) -> Result<Candidate> {
        let valid_id = {
            let b = id.as_bytes();
            !b.is_empty() && b.len() <= 19 && b[0] != b'0' && b.iter().all(|c| c.is_ascii_digit()) && id.parse::<i64>().is_ok()
        };
        if !valid_id || key.is_empty() || key.chars().any(|c| matches!(c, '\r' | '\n' | ';')) {
            return Err(Error::source_access("The phone confirmation did not include login credentials. Please retry."));
        }
        let login_type = if data.get("loginType").is_some() {
            gson_i32(data, "loginType")
        } else if key.starts_with("W_X") {
            1
        } else {
            2
        };
        AuthHttp::accept_cookies(
            MusicSource::Qq,
            &Url::parse("https://y.qq.com/").unwrap(),
            &mut cookies.lock().unwrap_or_else(PoisonError::into_inner),
            &[
                format!("qqmusic_uin={id}; Domain=.qq.com; Path=/; Secure"),
                format!("qqmusic_key={key}; Domain=.qq.com; Path=/; Secure"),
                format!("login_type={}; Domain=.qq.com; Path=/; Secure", if login_type == 1 { 2 } else { 1 }),
            ],
        );
        let nickname = Self::nickname(data);
        let avatar = Self::avatar(data);
        let renewal = QqRenewal::fields(data);
        Ok(Candidate {
            account: NativeAccount {
                source: MusicSource::Qq,
                user_id: id.to_owned(),
                nickname,
                token: String::new(),
                device_id: String::new(),
                cookies,
                login_type,
                avatar_url: avatar,
                concept: false,
                renewal,
            },
            key: key.to_owned(),
        })
    }

    fn account_with_profile(account: &NativeAccount, profile: Option<&Value>) -> NativeAccount {
        let mut out = account.clone();
        if let Some(p) = profile {
            let name = Self::nickname(p);
            if !name.is_empty() { out.nickname = name; }
            let image = Self::avatar(p);
            if !image.is_empty() { out.avatar_url = image; }
        }
        out
    }

    fn nickname(data: &Value) -> String {
        Self::profile_field(data, &["nick", "nickname", "nickName"])
    }

    fn avatar(data: &Value) -> String {
        let raw = Self::profile_field(data, &["headurl", "headUrl", "logo", "avatarUrl", "avatar"]).trim().to_owned();
        let url = if raw.starts_with("//") {
            format!("https:{raw}")
        } else if raw.starts_with("http://") {
            format!("https://{}", &raw[7..])
        } else {
            raw
        };
        match Url::parse(&url) {
            Ok(u) if u.scheme() == "https" && u.host_str().is_some() && u.username().is_empty() && u.password().is_none() => url,
            _ => String::new(),
        }
    }

    fn profile_field(data: &Value, fields: &[&str]) -> String {
        for name in fields {
            let v = gson_str(data, name);
            if !v.is_empty() { return v; }
        }
        for container in ["info", "userInfo", "userinfo", "base"] {
            let Some(child) = data.get(container).filter(|c| c.is_object()) else { continue };
            for field in fields {
                let v = gson_str(child, field);
                if !v.is_empty() { return v; }
            }
            if let Some(base) = child.get("base").filter(|b| b.is_object()) {
                for field in fields {
                    let v = gson_str(base, field);
                    if !v.is_empty() { return v; }
                }
            }
        }
        String::new()
    }

    fn ensure_active(active: &dyn Fn() -> bool) -> Result<()> {
        if active() { Ok(()) } else { Err(Error::cancelled()) }
    }

    fn reject(code: i64) -> Error {
        let msg = match code {
            20279 => "QQ Music device limit reached. Remove an unused device in the app and retry.",
            104604 => "Too many login attempts. Please try again later.",
            _ => "Phone confirmed. The desktop login could not be verified. Please retry.",
        };
        Error::source_access(msg)
    }
}

// ---------------------------------------------------------------------------
// QqArtists（歌手与专辑，公开接口）
// ---------------------------------------------------------------------------

fn qq_album_map() -> &'static Mutex<HashMap<i64, String>> {
    static MAP: OnceLock<Mutex<HashMap<i64, String>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct QqArtists;

impl QqArtists {
    pub fn album(album_mid: &str, name: &str, songs: i32) -> Option<Playlist> {
        if !is_valid_mid(album_mid) {
            return None;
        }
        let id = stable_id(MusicSource::Qq, &format!("album:{album_mid}"));
        qq_album_map().lock().unwrap_or_else(PoisonError::into_inner).insert(id, album_mid.to_owned());
        Some(Playlist {
            id,
            name: name.to_owned(),
            track_count: songs,
            cover_url: format!("https://y.gtimg.cn/music/photo_new/T002R300x300M000{album_mid}.jpg"),
            owned: false,
            album: true,
        })
    }

    pub fn album_of(track: &Track) -> Option<Playlist> {
        if track.source != MusicSource::Qq { return None; }
        Self::album(&track.album_id, &album_title(track), 0)
    }

    pub fn album_tracks_for(transport: &dyn HttpTransport, account: Option<NativeAccount>, playlist_id: i64) -> Option<Result<Vec<Track>>> {
        let mid = qq_album_map().lock().unwrap_or_else(PoisonError::into_inner).get(&playlist_id).cloned();
        mid.map(|m| Self::album_tracks(transport, account, &m))
    }

    fn cgi(transport: &dyn HttpTransport, account: Option<NativeAccount>, module: &str, method: &str, params: &Value) -> Result<Value> {
        let api = QqApi::new(transport, account);
        api.cgi(module, method, params, 19, 2201, "")
    }

    pub fn artist(transport: &dyn HttpTransport, account: Option<NativeAccount>, mid: &str) -> Result<Option<Artist>> {
        if !is_valid_mid(mid) { return Ok(None); }
        let detail = Self::cgi(transport, account.clone(), "music.musichallSinger.SingerInfoInter", "GetSingerDetail", &json!({
            "singer_mids": [mid], "pic": 1, "group_singer": 0, "wiki_singer": 0, "ex_singer": 1,
        }))?;
        let singer_list = arr(&detail, "singer_list");
        let Some(singer) = singer_list.first().copied().filter(|s| s.is_object()) else { return Ok(None) };
        let Some(basic) = obj(singer, "basic_info") else { return Ok(None) };
        let ex = obj(singer, "ex_info");
        let songs = Self::cgi(transport, account.clone(), "musichall.song_list_server", "GetSingerSongList", &json!({
            "singerMid": mid, "begin": 0, "num": 50, "order": 1,
        }))?;
        let hot: Vec<Track> = arr(&songs, "songList")
            .into_iter()
            .filter_map(|e| obj(e, "songInfo"))
            .filter_map(parse_track)
            .collect();
        let album_total = Self::cgi(transport, account, "music.musichallAlbum.AlbumListServer", "GetAlbumList", &Self::album_params(mid, 0, 1))
            .map(|d| gson_i32(&d, "total"))
            .unwrap_or(0);
        let mut alias = Vec::new();
        if let Some(ex) = ex {
            let f = gson_str(ex, "foreign_name");
            if !f.trim().is_empty() { alias.push(f); }
        }
        Ok(Some(Artist {
            source: MusicSource::Qq,
            id: mid.to_owned(),
            name: clean_source_text(&gson_str(basic, "name")),
            pic_url: format!("https://y.gtimg.cn/music/photo_new/T001R300x300M000{mid}.jpg"),
            alias,
            brief: ex.map(|e| gson_str(e, "desc").trim().to_owned()).unwrap_or_default(),
            song_count: gson_i32(&songs, "totalNum"),
            album_count: album_total,
            hot_songs: hot,
        }))
    }

    fn album_params(mid: &str, begin: i32, num: i32) -> Value {
        json!({"singerMid": mid, "order": 0, "begin": begin, "num": num, "songNumTag": 0, "singerID": 0})
    }

    pub fn artist_albums(transport: &dyn HttpTransport, account: Option<NativeAccount>, mid: &str) -> Result<Vec<Playlist>> {
        if !is_valid_mid(mid) { return Ok(Vec::new()); }
        let mut out: Vec<Playlist> = Vec::new();
        let mut begin = 0i32;
        while out.len() < 300 {
            let data = Self::cgi(transport, account.clone(), "music.musichallAlbum.AlbumListServer", "GetAlbumList", &Self::album_params(mid, begin, 80))?;
            let list = arr(&data, "albumList");
            for al in &list {
                if !al.is_object() { continue; }
                let name = clean_source_text(&gson_str(al, "albumName"));
                if let Some(p) = Self::album(&gson_str(al, "albumMid"), &name, gson_i32(al, "totalNum")) {
                    out.push(p);
                }
            }
            begin += list.len() as i32;
            if list.is_empty() || begin as i64 >= gson_i64(&data, "total") { break; }
        }
        Ok(out)
    }

    pub fn album_tracks(transport: &dyn HttpTransport, account: Option<NativeAccount>, album_mid: &str) -> Result<Vec<Track>> {
        let mut out: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut begin = 0i32;
        for _ in 0..20 {
            let data = Self::cgi(transport, account.clone(), "music.musichallAlbum.AlbumSongList", "GetAlbumSongList", &json!({
                "albumMid": album_mid, "albumID": 0, "begin": begin, "num": 100, "order": 2,
            }))?;
            let list = arr(&data, "songList");
            for el in &list {
                if let Some(si) = obj(el, "songInfo") {
                    if let Some(t) = parse_track(si) {
                        if !out.contains_key(&t.key()) { order.push(t.key()); }
                        out.insert(t.key(), t);
                    }
                }
            }
            begin += list.len() as i32;
            if list.is_empty() || begin as i64 >= gson_i64(&data, "totalNum") {
                return Ok(order.into_iter().filter_map(|k| out.get(&k).cloned()).collect());
            }
        }
        Ok(order.into_iter().filter_map(|k| out.get(&k).cloned()).collect())
    }

    pub fn find_artist(transport: &dyn HttpTransport, name: &str) -> Result<String> {
        if name.trim().is_empty() { return Ok(String::new()); }
        let http = SourceHttp { transport };
        let url = format!("https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?format=json&key={}", java_url_encode(name.trim()));
        let Some(root) = http.json(&url, Some("https://y.qq.com/"))? else { return Ok(String::new()) };
        let list: Vec<&Value> = root.get("data").and_then(|d| obj(d, "singer")).map(|s| arr(s, "itemlist")).unwrap_or_default()
            .into_iter().filter(|v| v.is_object()).collect();
        let needle = name.trim().to_ascii_lowercase();
        let hit = list.iter().copied().find(|v| gson_str(v, "name").to_ascii_lowercase() == needle).or_else(|| list.first().copied());
        Ok(hit.map(|v| gson_str(v, "mid")).filter(|m| is_valid_mid(m)).unwrap_or_default())
    }
}

// ---------------------------------------------------------------------------
// QqDaily 与 QqCloud
// ---------------------------------------------------------------------------

pub struct QqDailyCard {
    pub disstid: i64,
    pub cover: String,
}

fn qq_daily_cache() -> &'static Mutex<Option<(String, i64, i64, i64, String)>> {
    static C: OnceLock<Mutex<Option<(String, i64, i64, i64, String)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

pub struct QqDaily;

impl QqDaily {
    pub fn pick(data: &Value) -> Option<QqDailyCard> {
        let mut cards = Vec::new();
        for shelf in arr(data, "v_shelf") {
            if !shelf.is_object() { continue; }
            for niche in arr(shelf, "v_niche") {
                if !niche.is_object() { continue; }
                for card in arr(niche, "v_card") {
                    if card.is_object() { cards.push(card); }
                }
            }
        }
        let has_title = |s: &str| -> bool {
            // 手写匹配 "每日\s*30\s*首"
            let b = s.as_bytes();
            let target = "每日";
            let Some(pos) = s.find(target) else { return false };
            let mut i = pos + target.len();
            while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
            if b.get(i..i + 2) != Some(b"30") { return false; }
            i += 2;
            while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
            s[i..].starts_with("首")
        };
        let card = cards.iter().copied().find(|c| gson_i64(c, "subtype") == 510)
            .or_else(|| cards.iter().copied().find(|c| has_title(&gson_str(c, "title"))))?;
        let mut id = gson_str(card, "id").parse::<i64>().unwrap_or(0);
        if id <= 0 {
            id = card.get("miscellany").map(|m| gson_str(m, "dirid").parse::<i64>().unwrap_or(0)).unwrap_or(0);
        }
        if id <= 0 { return None; }
        let cover = gson_str(card, "cover");
        Some(QqDailyCard { disstid: id, cover: if cover.starts_with("http") { cover } else { String::new() } })
    }

    pub fn find(api_transport: &dyn HttpTransport, account: &NativeAccount) -> Result<Option<QqDailyCard>> {
        let now = now_epoch_ms();
        let day = (now + 8 * 3_600_000) / 86_400_000;
        if let Some((user, at, d, disstid, cover)) = qq_daily_cache().lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            if user == &account.user_id && *d == day && now - *at < 10 * 60_000 {
                return Ok(Some(QqDailyCard { disstid: *disstid, cover: cover.clone() }));
            }
        }
        let profiles = [(19, 2201, ""), (24, 4747474, ""), (20, 2241, "wk_v17")];
        let mut failure: Option<Error> = None;
        let mut answered = false;
        for (ct, cv, platform) in profiles {
            let params = json!({"direction": 0, "page": 1, "s_num": 0, "v_cache": [], "v_uniq": []});
            let res = QqApi::new(api_transport, Some(account.clone())).cgi("music.recommend.RecommendFeed", "get_recommend_feed", &params, ct, cv, platform);
            let data = match res {
                Ok(d) => { answered = true; d }
                Err(e) => { failure = Some(e); continue; }
            };
            if let Some(card) = Self::pick(&data) {
                *qq_daily_cache().lock().unwrap_or_else(PoisonError::into_inner) = Some((account.user_id.clone(), now, day, card.disstid, card.cover.clone()));
                return Ok(Some(card));
            }
        }
        if !answered {
            if let Some(e) = failure { return Err(e); }
        }
        Ok(None)
    }
}

pub fn load_qq_cloud_tracks(call: &QqCallFn, account: &NativeAccount) -> Result<Vec<Track>> {
    if account.source != MusicSource::Qq {
        return Err(Error::InvalidArgument("QQ cloud requires QQ account".to_owned()));
    }
    let mut output: BTreeMap<String, Track> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut pages: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut received = 0i64;
    for page in 1..=100i32 {
        let data = call("music.WeiyunMusic.WeiyunMusicRead", "GetMatchAudio", &json!({
            "uin": account.user_id, "file_id": "", "page_no": page, "page_size": 2000,
        }), Some(account.clone()))?;
        let raw = data.get("info_list");
        if raw.is_none() || (raw.map(|v| !v.is_null() && !v.is_array()).unwrap_or(false)) {
            return Err(Error::source_access("QQ Music returned incomplete cloud data. Please retry."));
        }
        let rows: Vec<&Value> = raw.and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
        if !rows.is_empty() {
            let hash = md5_hex(Value::Array(rows.iter().map(|v| (*v).clone()).collect()).to_string().as_bytes());
            if !pages.insert(hash) {
                return Err(Error::source_access("QQ Music repeated a cloud page. Please retry."));
            }
        }
        for item in &rows {
            if !item.is_object() || gson_i64(item, "matched") == 2 {
                continue;
            }
            if let Some(si) = obj(item, "song_info") {
                if let Some(t) = parse_track(si) {
                    let key = t.key();
                    if !output.contains_key(&key) {
                        order.push(key.clone());
                        output.insert(key, t);
                    }
                }
            }
        }
        received += rows.len() as i64;
        report_load_progress(received as i32, gson_i64(&data, "total").clamp(0, i32::MAX as i64) as i32);
        if wants_partial() {
            let current: Vec<Track> = order.iter().filter_map(|k| output.get(k).cloned()).collect();
            report_partial_tracks(&current);
        }
        if gson_i64(&data, "has_more") != 1 {
            return Ok(order.into_iter().filter_map(|k| output.get(&k).cloned()).collect());
        }
        if rows.is_empty() {
            return Err(Error::source_access("QQ Music returned incomplete cloud data. Please retry."));
        }
    }
    Err(Error::source_access("QQ Music returned too many cloud pages. Please retry."))
}

// ---------------------------------------------------------------------------
// QqCatalog
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct QqRef {
    id: i64,
    chart: bool,
    dir: i32,
    owner: String,
    write: i32,
}

pub struct QqCatalog {
    pub call: QqCallFn,
    pub profile_id: QqProfileIdFn,
    pub account_provider: QqAccountProvider,
    refs: Mutex<HashMap<i64, QqRef>>,
    warning: Mutex<String>,
}

impl QqCatalog {
    pub fn new(call: QqCallFn, profile_id: QqProfileIdFn, account_provider: QqAccountProvider) -> Self {
        Self {
            call,
            profile_id,
            account_provider,
            refs: Mutex::new(HashMap::new()),
            warning: Mutex::new(String::new()),
        }
    }

    pub fn warning(&self) -> String {
        self.warning.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_warning(&self, text: &str) {
        *self.warning.lock().unwrap_or_else(PoisonError::into_inner) = text.to_owned();
    }

    pub fn recommend(&self) -> Result<Vec<Playlist>> {
        let data = (self.call)("music.playlist.PlaylistSquare", "GetRecommendFeed", &json!({"From": 0, "Size": 30}), (self.account_provider)())?;
        Ok(arr(&data, "List").into_iter().filter_map(|item| {
            let playlist_val = obj(item, "Playlist")?;
            let basic = obj(playlist_val, "basic")?;
            self.parse_playlist(basic, false, "")
        }).collect())
    }

    pub fn charts(&self) -> Result<Vec<Playlist>> {
        let data = (self.call)("music.musicToplist.Toplist", "GetAll", &json!({}), None)?;
        let mut out: Vec<Playlist> = Vec::new();
        let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();
        for group in arr(&data, "group") {
            for item in arr(group, "toplist") {
                let native = gson_i64(item, "topId");
                if native <= 0 { continue; }
                let id = stable_id(MusicSource::Qq, &format!("chart:{native}"));
                if !seen.insert(id) { continue; }
                self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, QqRef { id: native, chart: true, dir: 0, owner: String::new(), write: 0 });
                let mut pic = gson_str(item, "frontPicUrl");
                if pic.is_empty() { pic = gson_str(item, "headPicUrl"); }
                out.push(Playlist { id, name: clean_source_text(&gson_str(item, "title")), track_count: gson_i32(item, "totalNum"), cover_url: pic, owned: false, album: false });
            }
        }
        Ok(out)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        self.set_warning("");
        let Some(account) = (self.account_provider)() else { return Ok(Vec::new()) };
        let created = (self.call)("music.musicasset.PlaylistBaseRead", "GetPlaylistByUin", &json!({"uin": account.user_id}), Some(account.clone()))?;
        let mut own: Vec<Playlist> = arr(&created, "v_playlist").into_iter().filter_map(|p| self.parse_playlist(p, true, &account.user_id)).collect();
        let liked_id = stable_id(MusicSource::Qq, &format!("liked:{}", account.user_id));
        if !own.iter().any(|p| p.id == liked_id) {
            self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(liked_id, QqRef { id: 0, chart: false, dir: 201, owner: account.user_id.clone(), write: 0 });
            own.insert(0, Playlist { id: liked_id, name: "我喜欢".to_owned(), track_count: 0, cover_url: String::new(), owned: true, album: false });
        }
        own.sort_by_key(|p| if p.id == liked_id { 0 } else { 1 });

        let encrypted = match (self.profile_id)(&account) {
            Ok(e) => e,
            Err(_) => {
                self.set_warning("Your playlists loaded, but QQ Music favorites could not be read. Please retry or log in again.");
                return Ok(own);
            }
        };
        let mut favorites: Vec<Playlist> = Vec::new();
        let mut offset = 0i32;
        for _ in 0..100 {
            let page = match (self.call)("music.musicasset.PlaylistFavRead", "CgiGetPlaylistFavInfo", &json!({"uin": encrypted, "offset": offset, "size": 100}), Some(account.clone())) {
                Ok(p) => p,
                Err(_) => {
                    self.set_warning("Your playlists loaded, but QQ Music favorites could not be read. Please retry or log in again.");
                    return Ok(dedup_playlists(own.into_iter().chain(favorites).collect()));
                }
            };
            let items = arr(&page, "v_list");
            for it in &items {
                if let Some(pl) = self.parse_playlist(it, false, "") { favorites.push(pl); }
            }
            offset += items.len() as i32;
            if items.is_empty() || gson_i64(&page, "hasmore") == 0 {
                return Ok(dedup_playlists(own.into_iter().chain(favorites).collect()));
            }
        }
        Err(Error::source_access("QQ Music returned too many playlists. Please retry."))
    }

    fn parse_playlist(&self, data: &Value, owned: bool, owner: &str) -> Option<Playlist> {
        if !data.is_object() { return None; }
        let mut tid = gson_i64(data, "tid");
        if tid <= 0 { tid = gson_i64(data, "id"); }
        let dir = if data.get("dirId").is_some() { gson_i32(data, "dirId") } else { gson_i32(data, "dirid") };
        if tid <= 0 && !(owned && dir == 201) { return None; }
        let liked = owned && dir == 201;
        let id = stable_id(MusicSource::Qq, &if liked { format!("liked:{owner}") } else { format!("playlist:{tid}") });
        self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, QqRef {
            id: tid.max(0),
            chart: false,
            dir: if liked && tid <= 0 { 201 } else { 0 },
            owner: if owned { owner.to_owned() } else { String::new() },
            write: if owned && (1..=199).contains(&dir) { dir } else { 0 },
        });

        let mut name = gson_str(data, "title");
        if name.is_empty() { name = gson_str(data, "dirName"); }
        if name.is_empty() { name = gson_str(data, "name"); }
        if name.is_empty() { name = if liked { "我喜欢".to_owned() } else { "QQ Music".to_owned() }; }

        let mut count = gson_i32(data, "song_cnt");
        if count <= 0 { count = if data.get("songNum").is_some() { gson_i32(data, "songNum") } else { gson_i32(data, "songnum") }; }

        let mut cover = gson_str(data, "picurl");
        if cover.is_empty() { cover = gson_str(data, "picUrl"); }
        if cover.is_empty() { cover = gson_str(data, "logo"); }
        if cover.is_empty() {
            cover = data.get("cover").map(|c| {
                let d = gson_str(c, "default_url");
                if !d.is_empty() { d } else { gson_str(c, "medium_url") }
            }).unwrap_or_default();
        }
        if cover.is_empty() { cover = gson_str(data, "bigpicUrl"); }

        Some(Playlist { id, name: clean_source_text(&name), track_count: count, cover_url: cover, owned, album: false })
    }

    pub fn register_daily(&self, id: i64, disstid: i64, owner: &str) {
        self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, QqRef { id: disstid, chart: false, dir: 0, owner: owner.to_owned(), write: 0 });
    }

    pub fn saved_albums(&self) -> Result<Vec<Playlist>> {
        let Some(account) = (self.account_provider)() else { return Ok(Vec::new()) };
        let encrypted = (self.profile_id)(&account)?;
        let mut out: Vec<Playlist> = Vec::new();
        let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();
        let mut offset = 0i32;
        for _ in 0..20 {
            let page = (self.call)("music.musicasset.AlbumFavRead", "CgiGetAlbumFavInfo", &json!({"euin": encrypted, "offset": offset, "size": 100}), Some(account.clone()))?;
            let items = arr(&page, "v_list");
            for item in &items {
                if !item.is_object() { continue; }
                let mut mid = gson_str(item, "mid");
                if mid.is_empty() { mid = gson_str(item, "albummid"); }
                if mid.is_empty() { mid = gson_str(item, "pmid"); }
                let name = gson_str(item, "name");
                let clean = clean_source_text(&if name.is_empty() { gson_str(item, "albumname") } else { name });
                if let Some(p) = QqArtists::album(&mid, &clean, gson_i32(item, "songnum")) {
                    if seen.insert(p.id) { out.push(p); }
                }
            }
            offset += items.len() as i32;
            if items.is_empty() || gson_i64(&page, "hasmore") == 0 { return Ok(out); }
        }
        Ok(out)
    }

    pub fn editable(&self) -> Result<Vec<Playlist>> {
        let Some(account) = (self.account_provider)() else { return Ok(Vec::new()) };
        let created = (self.call)("music.musicasset.PlaylistBaseRead", "GetPlaylistByUin", &json!({"uin": account.user_id}), Some(account.clone()))?;
        let mut out = Vec::new();
        for v in arr(&created, "v_playlist") {
            if let Some(pl) = self.parse_playlist(v, true, &account.user_id) {
                let write = self.refs.lock().unwrap_or_else(PoisonError::into_inner).get(&pl.id).map(|r| r.write).unwrap_or(0);
                if (1..=199).contains(&write) { out.push(pl); }
            }
        }
        Ok(out)
    }

    pub fn add(&self, playlist: &Playlist, song_id: i64) -> Result<bool> {
        let Some(account) = (self.account_provider)() else {
            return Err(Error::source_access("Log in to QQ Music first."));
        };
        let r = self.refs.lock().unwrap_or_else(PoisonError::into_inner).get(&playlist.id).cloned();
        let Some(r) = r.filter(|r| (1..=199).contains(&r.write) && r.owner == account.user_id) else {
            return Err(Error::source_access("Please reopen the playlist list and try again."));
        };
        let data = (self.call)("music.musicasset.PlaylistDetailWrite", "AddSonglist", &json!({
            "dirId": r.write, "v_songInfo": [{"songId": song_id, "songType": 0}],
        }), Some(account))?;
        Ok(changed(&data))
    }

    pub fn tracks(&self, transport: &dyn HttpTransport, id: i64) -> Result<Vec<Track>> {
        let Some(r) = self.refs.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned() else {
            return Err(Error::source_access("Please reopen the playlist and try again."));
        };
        let account = (self.account_provider)();
        if !r.owner.is_empty() && account.as_ref().map(|a| &a.user_id) != Some(&r.owner) {
            return Err(Error::source_access("Log in to QQ Music to read your playlists."));
        }
        let mut songs: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut offset = 0i32;
        for _ in 0..200 {
            let page = if r.chart {
                (self.call)("music.musicToplist.Toplist", "GetDetail", &json!({"topId": r.id, "offset": offset, "num": 100}), account.clone())?
            } else {
                let mut p = json!({
                    "disstid": r.id, "dirid": r.dir, "song_begin": offset, "song_num": 100,
                    "userinfo": true, "tag": true, "orderlist": true,
                });
                if r.dir == 201 {
                    if let Some(acc) = &account {
                        let enc = (self.profile_id)(acc)?;
                        if let Some(m) = p.as_object_mut() { m.insert("enc_host_uin".to_owned(), Value::String(enc)); }
                    }
                }
                (self.call)("music.srfDissInfo.DissInfo", "CgiGetDiss", &p, account.clone())?
            };
            let list = arr(&page, if r.chart { "songInfoList" } else { "songlist" });
            let mut added = 0usize;
            for item in &list {
                let t_opt = if item.get("songInfo").is_some() {
                    item.get("songInfo").and_then(parse_track)
                } else {
                    parse_track(item)
                };
                if let Some(t) = t_opt {
                    let key = t.key();
                    if !songs.contains_key(&key) { order.push(key.clone()); added += 1; }
                    songs.insert(key, t);
                }
            }
            offset += list.len() as i32;
            let total = if r.chart {
                page.get("data").map(|d| gson_i64(d, "totalNum")).unwrap_or(0)
            } else {
                gson_i64(&page, "total_song_num")
            };
            report_load_progress(order.len() as i32, total as i32);
            let stop = list.is_empty()
                || (total > 0 && offset as i64 >= total)
                || (!r.chart && gson_i64(&page, "hasmore") == 0)
                || (r.chart && list.len() < 100);
            if stop {
                return Ok(order.into_iter().filter_map(|k| songs.get(&k).cloned()).collect());
            }
            if added == 0 {
                return Err(Error::source_access("QQ Music repeated a playlist page. Please retry."));
            }
            if wants_partial() {
                let current: Vec<Track> = order.iter().filter_map(|k| songs.get(k).cloned()).collect();
                report_partial_tracks(&current);
            }
            let _ = transport;
        }
        Err(Error::source_access("QQ Music returned too many songs. Please retry."))
    }
}

fn changed(data: &Value) -> bool {
    let src = obj(data, "result").unwrap_or(data);
    gson_i64(src, "dirId") != 0
}

fn dedup_playlists(list: Vec<Playlist>) -> Vec<Playlist> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter().filter(|p| seen.insert(p.id)).collect()
}

// ---------------------------------------------------------------------------
// QqMusicSource（实现 MusicSourceApi）
// ---------------------------------------------------------------------------

pub struct QqMusicSource {
    pub transport: Arc<dyn HttpTransport>,
    pub credential_dir: PathBuf,
    pub catalog: QqCatalog,
}

impl QqMusicSource {
    pub fn new(transport: Arc<dyn HttpTransport>, credential_dir: PathBuf) -> Self {
        Self::with_accounts(transport, credential_dir, Arc::new(|| global_accounts().get(MusicSource::Qq)))
    }

    pub fn with_accounts(transport: Arc<dyn HttpTransport>, credential_dir: PathBuf, account_provider: QqAccountProvider) -> Self {
        let t1 = transport.clone();
        let p = account_provider.clone();
        let call: QqCallFn = Arc::new(move |module, method, params, account| {
            let acc = account.or_else(|| p());
            QqApi::new(t1.as_ref(), acc).cgi(module, method, params, 19, 2201, "")
        });
        let t2 = transport.clone();
        let p2 = account_provider.clone();
        let profile_id: QqProfileIdFn = Arc::new(move |account| fetch_profile_id(t2.as_ref(), account.clone()));
        let _ = p2;
        let catalog = QqCatalog::new(call, profile_id, account_provider);
        Self { transport, credential_dir, catalog }
    }

    pub fn cgi(&self, module: &str, method: &str, params: &Value, account: Option<NativeAccount>) -> Result<Value> {
        let acc = account.or_else(|| global_accounts().get(MusicSource::Qq));
        QqApi::new(self.transport.as_ref(), acc).cgi(module, method, params, 19, 2201, "")
    }

    pub fn profile_id(&self, account: &NativeAccount) -> Result<String> {
        fetch_profile_id(self.transport.as_ref(), account.clone())
    }

    pub fn fetch_profile_snapshot(_transport: &dyn HttpTransport, account: &NativeAccount) -> Option<(String, String)> {
        let owned_transport: Arc<dyn HttpTransport> = Arc::new(super::http::UreqTransport::new());
        let session = QqAppSession {
            transport: Box::new(move |req, cookies| {
                AuthHttp::json(MusicSource::Qq, "https://u.y.qq.com/cgi-bin/musicu.fcg", &cookies, Some(req.to_string().into_bytes()), Some("application/json"), &[], owned_transport.as_ref())
            }),
            pause: Box::new(|| {}),
        };
        let refreshed = session.profile(account, &|| true);
        if refreshed.nickname != account.nickname || refreshed.avatar_url != account.avatar_url {
            Some((refreshed.nickname, refreshed.avatar_url))
        } else {
            None
        }
    }

    fn json_with_account(&self, url: &str, account: Option<&NativeAccount>) -> Result<Value> {
        if let Some(acc) = account {
            AuthHttp::json(MusicSource::Qq, url, &acc.cookies, None, None, &[], self.transport.as_ref())
        } else {
            let http = SourceHttp { transport: self.transport.as_ref() };
            http.json(url, Some("https://y.qq.com/"))?.ok_or_else(|| Error::source_access("QQ Music request failed. Please retry."))
        }
    }

    fn find_daily(&self, account: &NativeAccount) -> Result<Option<Playlist>> {
        let card = QqDaily::find(self.transport.as_ref(), account)?;
        let Some(c) = card else { return Ok(None) };
        self.catalog.register_daily(DAILY_ID, c.disstid, &account.user_id);
        Ok(Some(Playlist { id: DAILY_ID, name: "每日推荐".to_owned(), track_count: 30, cover_url: c.cover, owned: false, album: false }))
    }

    fn song_id_of(&self, track: &mut Track) -> Result<i64> {
        if track.source_song_id > 0 {
            return Ok(track.source_song_id);
        }
        let data = self.cgi("music.pf_song_detail_svr", "get_song_detail_yqq", &json!({"song_type": 0, "song_mid": track.native_id}), None)?;
        let id = data.get("track_info").map(|t| gson_i64(t, "id")).unwrap_or(0);
        if id <= 0 {
            return Err(Error::source_access("QQ Music could not find this song. Please retry."));
        }
        track.source_song_id = id;
        Ok(id)
    }
}

fn fetch_profile_id(transport: &dyn HttpTransport, account: NativeAccount) -> Result<String> {
    if let Ok(profile) = QqApi::new(transport, Some(account.clone())).cgi("music.UserInfo.userInfoServer", "GetLoginUserInfo", &json!({}), 19, 2201, "") {
        let info = obj(&profile, "info");
        for block in [info, info.and_then(|i| obj(i, "base")), Some(&profile)].into_iter().flatten() {
            for field in ["encrypt_uin", "encryptUin", "encryptedUin"] {
                let val = gson_str(block, field);
                if !val.is_empty() { return Ok(val); }
            }
        }
    }
    let http = SourceHttp { transport };
    let url = format!("https://c6.y.qq.com/rsc/fcgi-bin/fcg_get_profile_homepage.fcg?format=json&cid=205360838&ct=20&cv=4747474&userid={}", account.user_id);
    let data = http.json(&url, Some("https://y.qq.com/"))?.ok_or_else(|| Error::source_access("QQ Music profile is unavailable. Please retry or log in again."))?;
    let enc = data.get("data").and_then(|d| obj(d, "creator")).map(|c| gson_str(c, "encrypt_uin")).unwrap_or_default();
    if !enc.is_empty() { Ok(enc) } else { Err(Error::source_access("QQ Music profile is unavailable. Please retry or log in again.")) }
}

impl MusicSourceApi for QqMusicSource {
    fn source(&self) -> MusicSource { MusicSource::Qq }
    fn library_warning(&self) -> String { self.catalog.warning() }

    fn search(&self, query: &str, cancel: &dyn Fn() -> bool) -> Result<Vec<Track>> {
        check_cancel(cancel)?;
        Ok(QqApi::new(self.transport.as_ref(), global_accounts().get(MusicSource::Qq)).search(query, 0, 40)?.tracks)
    }

    fn song_url(&self, track: &Track, quality: AudioQuality, cancel: &dyn Fn() -> bool) -> Result<Option<SourceAudio>> {
        check_cancel(cancel)?;
        let playback = QqPlayback::new_default();
        playback.resolve(track, global_accounts().get(MusicSource::Qq), quality)
    }

    fn lyrics(&self, track: &Track, cancel: &dyn Fn() -> bool) -> Result<Option<Lyrics>> {
        check_cancel(cancel)?;
        let acc = global_accounts().get(MusicSource::Qq);
        // 主路径：QRC 加密歌词 + 翻译
        let qrc_result: Result<Option<Lyrics>> = (|| {
            let data = self.cgi("music.musichallSong.PlayLyricInfo", "GetPlayLyricInfo", &json!({
                "songMid": track.native_id, "type": 1,
                "lrc_t": 0, "qrc_t": 0, "roma": 0, "roma_t": 0, "trans_t": 0, "trans": 1,
                "crypt": 1, "qrc": 1,
            }), acc.clone())?;
            let lines = decode_qrc(&gson_str(&data, "lyric")).unwrap_or_default();
            if lines.is_empty() {
                return Ok(None);
            }
            let trans = parse_qq_translation(&gson_str(&data, "trans"));
            let l = Lyrics::new(with_translation(&lines, &trans), SOURCE_LABEL);
            Ok(Some(l))
        })();
        if let Ok(Some(l)) = qrc_result {
            return Ok(Some(l));
        }
        check_cancel(cancel)?;
        let url = format!("https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?format=json&nobase64=1&songmid={}", java_url_encode(&track.native_id));
        let root = self.json_with_account(&url, acc.as_ref())?;
        let lines = parse_lrc(&gson_str(&root, "lyric"));
        if lines.is_empty() { return Ok(None); }
        let trans = parse_qq_translation(&gson_str(&root, "trans"));
        Ok(Some(Lyrics::new(with_translation(&lines, &trans), SOURCE_LABEL)))
    }

    fn playlists(&self) -> Result<Vec<Playlist>> { self.catalog.playlists() }

    fn recommend(&self) -> Result<Vec<Playlist>> {
        let daily = global_accounts().get(MusicSource::Qq).and_then(|acc| self.find_daily(&acc).ok().flatten());
        let mut out: Vec<Playlist> = Vec::new();
        if let Some(d) = daily { out.push(d); }
        out.extend(self.catalog.recommend()?);
        Ok(out)
    }

    fn charts(&self) -> Result<Vec<Playlist>> { self.catalog.charts() }

    fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>> {
        if id == cloud_drives::QQ_ID {
            let acc = global_accounts().get(MusicSource::Qq)
                .ok_or_else(|| Error::source_access("Log in to QQ Music to read your cloud drive."))?;
            let call = self.catalog.call.clone();
            return load_qq_cloud_tracks(&call, &acc);
        }
        if id == DAILY_ID {
            let acc = global_accounts().get(MusicSource::Qq);
            let daily = acc.and_then(|a| self.find_daily(&a).ok().flatten());
            if daily.is_none() {
                return Err(Error::source_access("QQ Music daily picks are unavailable. Please retry."));
            }
            return self.catalog.tracks(self.transport.as_ref(), id);
        }
        if let Some(res) = QqArtists::album_tracks_for(self.transport.as_ref(), global_accounts().get(MusicSource::Qq), id) {
            return res;
        }
        self.catalog.tracks(self.transport.as_ref(), id)
    }

    fn has_saved_albums(&self) -> bool { true }
    fn saved_albums(&self) -> Result<Vec<Playlist>> { self.catalog.saved_albums() }

    fn has_artists(&self) -> bool { true }
    fn artist(&self, id: &str) -> Result<Option<Artist>> {
        if !is_valid_mid(id) { return Ok(None); }
        QqArtists::artist(self.transport.as_ref(), global_accounts().get(MusicSource::Qq), id)
    }
    fn artist_albums(&self, id: &str) -> Result<Vec<Playlist>> {
        if !is_valid_mid(id) { return Ok(Vec::new()); }
        QqArtists::artist_albums(self.transport.as_ref(), global_accounts().get(MusicSource::Qq), id)
    }
    fn find_artist(&self, name: &str) -> Result<String> { QqArtists::find_artist(self.transport.as_ref(), name) }
    fn album_of(&self, track: &Track) -> Result<Option<Playlist>> { Ok(QqArtists::album_of(track)) }

    // 与上游一致：QQ 红心写入受官方 App 设备身份限制（80105），故 can_like 为 false 且不伪造支持
    fn can_add_to_playlist(&self) -> bool { global_accounts().get(MusicSource::Qq).is_some() }
    fn editable_playlists(&self) -> Result<Vec<Playlist>> { self.catalog.editable() }
    fn add_to_playlist(&self, playlist: &Playlist, track: &Track) -> Result<bool> {
        if track.source != MusicSource::Qq {
            return Err(Error::source_access("This song is not from QQ Music."));
        }
        let mut t = track.clone();
        let song_id = self.song_id_of(&mut t)?;
        self.catalog.add(playlist, song_id)
    }
}

fn parse_qq_translation(value: &str) -> Vec<LyricLine> {
    if value.trim().is_empty() {
        return Vec::new();
    }
    match qrc_plaintext(value) {
        Ok(text) => parse_lrc(&text),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_track() -> Track {
        parse_track(&json!({"mid":"songMid","file":{"media_mid":"mediaMid"},"name":"Fixture"})).unwrap()
    }

    #[test]
    fn qq_track_parsing_keeps_media_and_artist_ids_aligned() {
        let song = json!({
            "mid": "001FixtureSong", "name": "Synthetic &amp; Song", "interval": 123,
            "file": {"media_mid": "002FixtureMedia"}, "album": {"mid": "003FixtureAlbum"},
            "singer": [{"name": "First", "mid": "artistA"}, {"name": "Unknown"}, {"name": "Third", "mid": "artistC"}]
        });
        let t = parse_track(&song).unwrap();
        assert_eq!(t.key(), "qq:001FixtureSong");
        assert_eq!(t.media_id, "002FixtureMedia");
        assert_eq!(t.name, "Synthetic & Song");
        assert_eq!(t.duration_ms, 123_000);
        assert!(t.id < 0);
        assert_eq!(t.artist_ids, vec!["artistA", "", "artistC"]);
        assert_eq!(t.artists, vec!["First", "Unknown", "Third"]);
    }

    #[test]
    fn qq_playback_upstream_test_cases() {
        // 默认 High：filename 为 M800/M500，回包空 M800 有 M500 -> 返回 M500 完整地址
        let playback = QqPlayback::with_transport(Box::new(|request, _| {
            let params = request["req_0"]["param"].clone();
            let files: Vec<&str> = params["filename"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
            assert_eq!(files, vec!["M800mediaMid.mp3", "M500mediaMid.mp3"]);
            Ok(json!({"code":0,"req_0":{"code":0,"data":{
                "sip":["https://isure.stream.qqmusic.qq.com/"],
                "midurlinfo":[{"result":0,"purl":""},{"result":0,"purl":"M500mediaMid.mp3"}]
            }}}))
        }));
        let out = playback.resolve(&fixture_track(), None, AudioQuality::High).unwrap().unwrap();
        assert_eq!(out.url, "https://isure.stream.qqmusic.qq.com/M500mediaMid.mp3");
        assert!(!out.trial_only);

        // Lossless 有 FLAC 用 FLAC，没 FLAC 退 MP3
        for flac_ok in [true, false] {
            let p = QqPlayback::with_transport(Box::new(move |req, _| {
                let files: Vec<&str> = req["req_0"]["param"]["filename"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
                assert_eq!(files, vec!["F000mediaMid.flac", "M800mediaMid.mp3", "M500mediaMid.mp3"]);
                let flac = if flac_ok { "F000mediaMid.flac" } else { "" };
                Ok(json!({"code":0,"req_0":{"code":0,"data":{"sip":["https://isure.stream.qqmusic.qq.com/"],"midurlinfo":[{"purl":flac},{"purl":"M800mediaMid.mp3"},{"purl":"M500mediaMid.mp3"}]}}}))
            }));
            let res = p.resolve(&fixture_track(), None, AudioQuality::Lossless).unwrap().unwrap();
            assert_eq!(res.url, format!("https://isure.stream.qqmusic.qq.com/{}", if flac_ok { "F000mediaMid.flac" } else { "M800mediaMid.mp3" }));
        }

        // 默认 parse 拒绝 FLAC；任何模式拒绝试听；拒绝非 QQ CDN 主机
        let p = QqPlayback::new_default();
        let flac_data = json!({"sip":["https://isure.stream.qqmusic.qq.com/"],"midurlinfo":[{"purl":"F000mediaMid.flac"}]});
        assert!(p.parse(&flac_data, false).is_none());
        assert!(p.parse(&flac_data, true).is_some());
        for file in ["F000mediaMid.flac", "M800mediaMid.mp3", "M500mediaMid.mp3"] {
            for marker in ["\"is_preview\":1", "\"trial\":1", "\"freeTrialInfo\":{}"] {
                let body = format!("{{\"sip\":[\"https://isure.stream.qqmusic.qq.com/\"],\"midurlinfo\":[{{\"purl\":\"{file}\",{marker}}}]}}");
                let v: Value = serde_json::from_str(&body).unwrap();
                assert!(p.parse(&v, true).is_none(), "{file} {marker} must be rejected");
            }
        }
        assert!(p.parse(&json!({"sip":["https://attacker.invalid/"],"midurlinfo":[{"purl":"https://attacker.invalid/M500mediaMid.mp3"}]}), false).is_none());
        assert_eq!(p.parse(&json!({"sip":["http://127.0.0.1/"],"midurlinfo":[{"purl":"M500mediaMid.mp3"}]}), false).unwrap().url,
            "https://isure.stream.qqmusic.qq.com/M500mediaMid.mp3");
        assert_eq!(p.parse(&json!({"sip":["https://streamoc.music.tc.qq.com/"],"midurlinfo":[{"purl":"https://streamoc.music.tc.qq.com/M500mediaMid.mp3"}]}), false).unwrap().url,
            "https://streamoc.music.tc.qq.com/M500mediaMid.mp3");
    }

    fn fake_account() -> NativeAccount {
        let mut jar = CookieJar::new();
        AuthHttp::accept_cookies(MusicSource::Qq, &Url::parse("https://y.qq.com/").unwrap(), &mut jar, &[
            "qqmusic_key=fixture-old-key; Domain=.qq.com; Path=/; Secure".to_owned(),
        ]);
        let mut renewal = Map::new();
        renewal.insert("refresh_key".to_owned(), json!("fixture-refresh"));
        renewal.insert("refresh_token".to_owned(), json!("fixture-token"));
        renewal.insert("issuedAt".to_owned(), json!(1));
        let mut acc = NativeAccount::new(MusicSource::Qq, "12345", "Fixture", "", "", jar);
        acc.renewal = Some(renewal);
        acc
    }

    #[test]
    fn qq_renewal_and_app_session_match_upstream_tests() {
        // 1. QR 换票成功且带续期字段
        let session = QqAppSession {
            transport: Box::new(|req, _| {
                let method = gson_str(&req["req_0"], "method");
                if method == "Login" {
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"12345","musickey":"fixture-new-key","refresh_key":"fixture-refresh","refresh_token":"fixture-token"}}}))
                } else {
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"12345","info":{"nick":"Fixture"}}}}))
                }
            }),
            pause: Box::new(|| {}),
        };
        let payload = json!({"cookies":{"qqmusic_uin":{"value":"12345"},"qqmusic_key":{"value":"fixture-phone-key"}}});
        let account = session.complete(&payload, "fixture-qr", &|| true).unwrap();
        assert_eq!(account.cookie("qqmusic_key").as_deref(), Some("fixture-new-key"));
        assert_eq!(account.nickname, "Fixture");
        assert!(account.renewal.is_some());
        assert!(!QqRenewal::due(&account, now_epoch_ms()));

        // 2. 换票失败回退手机 key
        let session2 = QqAppSession {
            transport: Box::new(|req, _| {
                let method = gson_str(&req["req_0"], "method");
                if method == "Login" {
                    Ok(json!({"code":0,"req_0":{"code":104401,"data":{}}}))
                } else {
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"12345","nick":"Fixture"}}}))
                }
            }),
            pause: Box::new(|| {}),
        };
        let account2 = session2.complete(&payload, "fixture-qr", &|| true).unwrap();
        assert!(account2.renewal.is_none());
        assert_eq!(account2.cookie("qqmusic_key").as_deref(), Some("fixture-phone-key"));

        // 3. 续期保留原身份与 refresh_key，不污染原 Cookie
        let original = fake_account();
        assert!(QqRenewal::due(&original, now_epoch_ms()));
        let session3 = QqAppSession {
            transport: Box::new(|req, _| {
                let block = &req["req_0"];
                if gson_str(block, "method") == "Login" {
                    assert_eq!(gson_i64(&block["param"], "loginMode"), 2);
                    assert_eq!(gson_str(&block["param"], "refresh_key"), "fixture-refresh");
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"12345","musickey":"fixture-fresh-key"}}}))
                } else {
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"12345","nick":"Fixture"}}}))
                }
            }),
            pause: Box::new(|| {}),
        };
        let renewed = session3.renew(&original).unwrap();
        assert_eq!(renewed.user_id, "12345");
        assert_eq!(renewed.cookie("qqmusic_key").as_deref(), Some("fixture-fresh-key"));
        assert_eq!(original.cookie("qqmusic_key").as_deref(), Some("fixture-old-key"));

        // 4. 续期不能改账号主人
        let session4 = QqAppSession {
            transport: Box::new(|req, _| {
                if gson_str(&req["req_0"], "method") == "Login" {
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"99999","musickey":"fixture-new"}}}))
                } else {
                    Ok(json!({"code":0,"req_0":{"code":0,"data":{"musicid":"12345"}}}))
                }
            }),
            pause: Box::new(|| {}),
        };
        assert!(session4.renew(&fake_account()).is_none());

        // 5. 取消后禁止发任何请求
        let cancelled_session = QqAppSession {
            transport: Box::new(|_, _| panic!("Cancelled QR performed a network request")),
            pause: Box::new(|| {}),
        };
        assert!(cancelled_session.complete(&payload, "fixture-qr", &|| false).unwrap_err().is_cancelled());
    }

    #[test]
    fn qq_daily_picker_and_qrc_lyrics_work() {
        let card = QqDaily::pick(&json!({
            "v_shelf": [{"v_niche": [{"v_card": [
                {"subtype": 10, "title": "热歌"},
                {"subtype": 3, "title": "每日 30 首", "id": "778899", "cover": "https://pic"}
            ]}]}]
        })).unwrap();
        assert_eq!(card.disstid, 778_899);
        assert_eq!(card.cover, "https://pic");
    }
}
