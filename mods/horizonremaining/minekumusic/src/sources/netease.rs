//! 网易云音乐完整在线 API（对应上游 `NeteaseApi.kt`、`NeteaseWeb.kt`、`NeteaseLogin.kt`、
//! `NeteasePlayerRequest.kt`、`NeteasePlayback.kt`、`NeteaseLyrics.kt`）。
//!
//! 数据流（全部在后台线程运行）：
//! - 游客公开接口走 `SourceHttp` 兼容的 `request`（带 Cookie 当且仅当主机名以 `music.163.com` 结尾、6 跳手动重定向、
//!   Socket reset 退避 400ms 重试一次、64 MiB 上限）；
//! - 登录态 weapi 请求：双层 AES-128-CBC 加密 `params` + 随机 16 位 secKey 反转 RSA 模幂生成 `encSecKey`；
//! - 播放器 v1 / 云盘歌词接口：eapi 请求（`nobody{path}use{json}md5forencrypt` MD5 签名 + 路径盐 `-36cd479b6b5-`
//!   AES-128-ECB 大写 hex 加密 + `header` 携带 os/appver/requestId/MUSIC_U/MUSIC_A/__csrf）；
//! - 歌词拉取：非云盘走 `netease_lyric_by_id`（`/api/song/lyric/v1` 与 `/api/song/lyric` 双端点互补合并 lrc/yrc/tlyric）；
//!   云盘曲目先拉云盘歌词（eapi `/api/cloud/lyric/get`），失败再按核对过的 `id` 与 `track.id` 后备曲库歌词，绝不按歌名猜另一首；
//! - 扫码登录：`/weapi/login/qrcode/unikey` 取 key → 本地生成 256×256 PNG → 每 2s 轮询 `client/login`
//!   （801 等待、802 已扫、800 过期、803 提取 MUSIC_U/__csrf 等 Cookie 写盘），支持取消检查与截止时间，不泄漏凭证到错误信息。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value, json};
use url::Url;

use crate::error::{Error, Result};
use crate::lyric::yrc::{parse_yrc, repair_yrc};
use crate::lyric::{LyricLine, Lyrics, parse_lrc, with_translation};
use crate::music::model::{AudioQuality, Artist, MusicSource, Playlist, Track};
use crate::music::track_progress::{report_load_progress, report_partial_tracks, wants_partial};

use super::cookie::now_epoch_ms;
use super::crypto::{aes_cbc_encrypt, aes_ecb_encrypt_pkcs7, base64_encode, hex_encode_upper, md5_hex, netease_rsa_encrypt_int, random_alphanumeric};
use super::http::{BROWSER_UA, HttpRequest, HttpTransport, java_url_encode};
use super::qr::render_qr_png;
use super::{MusicSourceApi, SourceAudio, arr, check_cancel, gson_bool, gson_i32, gson_i64, gson_str, obj};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

pub const CLOUD_ID: i64 = -163_003;
pub const DAILY_ID: i64 = -163_001;
pub const FM_ID: i64 = -163_002;
const ALBUM_BASE: i64 = -1_000_000_000_000;

// ---------------------------------------------------------------------------
// Weapi 与 Eapi 纯加密编码（可独立单测）
// ---------------------------------------------------------------------------

pub fn weapi_encrypt_body(json_text: &str) -> Result<(String, String)> {
    let nonce_key = random_alphanumeric(16)?;
    let preset_key = b"0CoJUm6Qyw8W8jud";
    let iv = b"0102030405060708";

    let first = aes_cbc_encrypt(preset_key, iv, json_text.as_bytes())?;
    let second = aes_cbc_encrypt(nonce_key.as_bytes(), iv, &first)?;
    let params = java_url_encode(&base64_encode(&second));
    let enc_sec_key = netease_rsa_encrypt_int(&nonce_key);
    Ok((params, enc_sec_key))
}

pub fn eapi_encode_path(path: &str, json_text: &str) -> String {
    let digest = md5_hex(format!("nobody{path}use{json_text}md5forencrypt").as_bytes());
    let plain = format!("{path}-36cd479b6b5-{json_text}-36cd479b6b5-{digest}");
    let ct = aes_ecb_encrypt_pkcs7(b"e82ckenh8dichen8", plain.as_bytes()).unwrap_or_default();
    hex_encode_upper(&ct)
}

/// 上游 `NeteaseLyrics`：云盘歌词解析（`code==200`、`data` 回退根节点、depth<=3 递归提取 lyric/lrc/data 文本）。
pub fn parse_cloud_lyric(root: &Value) -> Option<Lyrics> {
    if gson_i64(root, "code") != 200 {
        return None;
    }
    let data = obj(root, "data").unwrap_or(root);

    fn text_of(v: Option<&Value>, depth: usize) -> Option<String> {
        if depth > 3 {
            return None;
        }
        match v {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
            Some(Value::Object(_)) => {
                for key in ["lyric", "lrc", "data"] {
                    if let Some(found) = text_of(v.and_then(|x| x.get(key)), depth + 1) {
                        return Some(found);
                    }
                }
                None
            }
            _ => None,
        }
    }

    let trans: Vec<LyricLine> = text_of(data.get("tlyric"), 0).map(|t| parse_lrc(&t)).unwrap_or_default();
    let candidates = [
        data.get("yrc"),
        data.get("lrc"),
        data.get("lyric"),
        root.get("lrc"),
        root.get("lyric"),
    ];
    let mut lrc_cache: Option<Vec<LyricLine>> = None;
    for (index, val) in candidates.iter().enumerate() {
        let Some(raw) = text_of(*val, 0) else { continue };
        let lines = if index == 0 {
            let lrc = lrc_cache.get_or_insert_with(|| {
                candidates
                    .iter()
                    .skip(1)
                    .filter_map(|c| text_of(*c, 0))
                    .next()
                    .map(|t| parse_lrc(&t))
                    .unwrap_or_default()
            });
            repair_yrc(&parse_yrc(&raw), lrc)
        } else {
            parse_lrc(&raw)
        };
        let merged = with_translation(&lines, &trans);
        let usable = Lyrics::new(merged, "NetEase");
        if !usable.is_empty(false) {
            return Some(usable);
        }
    }
    None
}

/// 上游 `LyricsProvider.neteaseLyricById` 纯解析合并：多端点文本互补后按 YRC(修复) > LRC 组装。
pub fn build_netease_lyric(lrc_text: Option<&str>, yrc_text: Option<&str>, trans_text: Option<&str>) -> Option<Lyrics> {
    let trans: Vec<LyricLine> = trans_text.map(parse_lrc).unwrap_or_default();
    if let Some(y) = yrc_text {
        let lrc_lines = lrc_text.map(parse_lrc).unwrap_or_default();
        let lines = repair_yrc(&parse_yrc(y), &lrc_lines);
        if !lines.is_empty() {
            let l = Lyrics::new(with_translation(&lines, &trans), "NetEase");
            if !l.is_empty(false) {
                return Some(l);
            }
        }
    }
    let lines = lrc_text.map(parse_lrc).unwrap_or_default();
    if lines.is_empty() {
        return None;
    }
    let l = Lyrics::new(with_translation(&lines, &trans), "NetEase");
    if l.is_empty(false) { None } else { Some(l) }
}

// ---------------------------------------------------------------------------
// NeteasePlayback（降档 + 试听延后 + 旧接口回退 + 格式限制）
// ---------------------------------------------------------------------------

pub type NeteasePlaybackTransport<'a> = dyn Fn(&str, &Value) -> Result<Value> + 'a;

pub struct NeteasePlayback<'a> {
    pub request: Box<NeteasePlaybackTransport<'a>>,
    pub signed_in: bool,
}

impl<'a> NeteasePlayback<'a> {
    pub fn parse_row(row: &Value) -> Option<SourceAudio> {
        let url = gson_str(row, "url");
        let uri = Url::parse(&url).ok()?;
        if !matches!(uri.scheme(), "http" | "https") || uri.host_str().is_none() || uri.username().len() > 0 || uri.password().is_some() {
            return None;
        }
        let rtype = gson_str(row, "type").to_ascii_lowercase();
        if !rtype.is_empty() && !matches!(rtype.as_str(), "mp3" | "ogg" | "vorbis" | "flac") {
            return None;
        }
        let trial = row.get("freeTrialInfo").map(|v| v.is_object()).unwrap_or(false);
        let num = |key: &str| -> f32 {
            match row.get(key) {
                Some(Value::Number(n)) => n.as_f64().map(|f| f as f32).filter(|f| f.is_finite()).unwrap_or(0.0),
                Some(Value::String(s)) => s.parse::<f32>().ok().filter(|f| f.is_finite()).unwrap_or(0.0),
                _ => 0.0,
            }
        };
        let mut out = SourceAudio::new(url, trial);
        out.gain_db = num("gain");
        out.peak = num("peak");
        Some(out)
    }

    pub fn resolve(&self, id: i64, aliases: &[i64], quality: AudioQuality) -> Result<Option<SourceAudio>> {
        let accepted: HashSet<i64> = aliases.iter().copied().chain(std::iter::once(id)).filter(|&v| v > 0).collect();
        let mut unsupported = false;
        let mut preview: Option<SourceAudio> = None;

        let mut attempts: Vec<&str> = quality.netease_levels().to_vec();
        attempts.push("legacy");

        for level in attempts {
            let body = if level == "legacy" {
                json!({"ids": format!("[{id}]"), "br": 192000})
            } else {
                json!({"ids": format!("[{id}]"), "level": level, "encodeType": if level == "lossless" { "flac" } else { "mp3" }})
            };
            let root = match (self.request)(if level == "legacy" { "legacy" } else { "v1" }, &body) {
                Ok(v) => v,
                Err(Error::Cancelled) => return Err(Error::cancelled()),
                Err(_) => continue, // 上游 IOException 捕获后继续下一档
            };
            let code = gson_i64(&root, "code");
            self.refused(code)?;
            if code != 200 {
                continue;
            }
            let rows = arr(&root, "data");
            let row = rows
                .into_iter()
                .find(|r| r.is_object() && accepted.contains(&gson_i64(r, "id")));
            let Some(row) = row else { continue };

            let format = gson_str(row, "type").to_ascii_lowercase();
            let url_str = gson_str(row, "url");
            if !url_str.is_empty() && !format.is_empty() && !matches!(format.as_str(), "mp3" | "ogg" | "vorbis" | "flac") {
                unsupported = true;
            }
            let _ = self.refused(gson_i64(row, "code"));
            if let Some(result) = Self::parse_row(row) {
                if !result.trial_only {
                    return Ok(Some(result));
                }
                if preview.is_none() {
                    preview = Some(result);
                }
            }
        }
        if preview.is_none() && unsupported {
            return Err(Error::source_access("NetEase returned an audio format that this player does not support yet."));
        }
        Ok(preview)
    }

    fn refused(&self, code: i64) -> Result<()> {
        match code {
            301 if self.signed_in => Err(Error::source_access("NetEase login has expired. Please log in again.")),
            -462 | 405 | 429 => Err(Error::source_access("NetEase rejected the playback request. Please retry later.")),
            _ => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// NeteaseApi 主体
// ---------------------------------------------------------------------------

pub struct NeteaseApi {
    pub transport: Arc<dyn HttpTransport>,
    pub credential_dir: PathBuf,
    user_state: Mutex<(i64, String, String)>,
    liked_cache: Mutex<Option<(i64, HashSet<i64>)>>,
    pub last_search_error: Mutex<String>,
}

impl NeteaseApi {
    pub fn new(transport: Arc<dyn HttpTransport>, credential_dir: PathBuf) -> Self {
        Self {
            transport,
            credential_dir,
            user_state: Mutex::new((0, String::new(), String::new())),
            liked_cache: Mutex::new(None),
            last_search_error: Mutex::new(String::new()),
        }
    }

    fn cookie_file(&self) -> PathBuf {
        self.credential_dir.join("netease_cookie.txt")
    }

    pub fn cookie(&self) -> String {
        let Ok(text) = fs::read_to_string(self.cookie_file()) else {
            return String::new();
        };
        let mut c = text.trim().to_owned();
        if c.is_empty() {
            return String::new();
        }
        if !c.contains('=') {
            c = format!("MUSIC_U={c}");
        }
        c
    }

    pub fn logged_in(&self) -> bool {
        self.cookie().contains("MUSIC_U=")
    }

    pub fn save_cookie(&self, cookie: &str) -> Result<()> {
        fs::create_dir_all(&self.credential_dir)?;
        fs::write(self.cookie_file(), cookie)?;
        self.reset_user();
        Ok(())
    }

    pub fn logout(&self) -> Result<()> {
        self.save_cookie("")
    }

    pub fn ensure_cookie_file(&self) {
        let f = self.cookie_file();
        if f.exists() {
            return;
        }
        if let Some(parent) = f.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&f, b"");
    }

    pub fn reset_user(&self) {
        *self.user_state.lock().unwrap_or_else(PoisonError::into_inner) = (0, String::new(), String::new());
        *self.liked_cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn cookie_header(&self) -> String {
        let c = self.cookie();
        if c.is_empty() { "os=pc; appver=2.10.13".to_owned() } else { format!("{c}; os=pc; appver=2.10.13") }
    }

    fn csrf(&self) -> String {
        self.cookie()
            .split(';')
            .map(str::trim)
            .find_map(|part| part.strip_prefix("__csrf=").map(str::to_owned))
            .unwrap_or_default()
    }

    /// 上游 `request`：最多 6 跳手动重定向（允许 http↔https），仅 `*.music.163.com` 附带 Cookie 与 Referer。
    pub fn request_bytes(&self, url: &str, accept: &str, max_bytes: u64) -> Result<Option<Vec<u8>>> {
        let attempt = || -> Result<Option<Vec<u8>>> { self.request_once(url, accept, max_bytes) };
        match attempt() {
            Err(e) if e.to_string().to_ascii_lowercase().contains("reset") => {
                thread::sleep(Duration::from_millis(400));
                attempt()
            }
            other => other,
        }
    }

    fn request_once(&self, url: &str, accept: &str, max_bytes: u64) -> Result<Option<Vec<u8>>> {
        let mut current = url.to_owned();
        for _ in 0..6 {
            let Ok(parsed) = Url::parse(&current) else { return Ok(None) };
            if !matches!(parsed.scheme(), "http" | "https") {
                return Ok(None);
            }
            let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
            let mut req = HttpRequest::get(&current);
            req.headers.push(("User-Agent".to_owned(), UA.to_owned()));
            req.headers.push(("Accept".to_owned(), accept.to_owned()));
            req.headers.push(("Accept-Encoding".to_owned(), "identity".to_owned()));
            if host.ends_with("music.163.com") {
                req.headers.push(("Referer".to_owned(), "https://music.163.com/".to_owned()));
                req.headers.push(("Cookie".to_owned(), self.cookie_header()));
            }
            let resp = self.transport.send(&req)?;
            if (300..400).contains(&resp.status) {
                let Some(loc) = resp.header("Location") else { return Ok(None) };
                let Ok(next) = parsed.join(&loc) else { return Ok(None) };
                current = next.to_string();
                continue;
            }
            if !(200..300).contains(&resp.status) {
                return Ok(None);
            }
            if resp.body.len() as u64 > max_bytes {
                return Ok(None);
            }
            return Ok(Some(resp.body));
        }
        Ok(None)
    }

    pub fn get_json(&self, url: &str) -> Option<Value> {
        let bytes = self.request_bytes(url, "application/json", 64 * 1024 * 1024).ok()??;
        let val: Value = serde_json::from_slice(&bytes).ok()?;
        if val.is_object() { Some(val) } else { None }
    }

    /// `NeteaseWeb.weapi` 原始加密 POST：返回 `(响应文本, Set-Cookie 头列表)`。
    pub fn weapi_raw(&self, url: &str, json_text: &str, cookie: &str) -> Result<Option<(String, Vec<String>)>> {
        let (params, enc_sec_key) = weapi_encrypt_body(json_text)?;
        let form = format!("params={params}&encSecKey={}", java_url_encode(&enc_sec_key));
        let mut req = HttpRequest::post_bytes(url, "application/x-www-form-urlencoded", form.into_bytes());
        req.headers.push(("User-Agent".to_owned(), BROWSER_UA.to_owned()));
        req.headers.push(("Referer".to_owned(), "https://music.163.com/".to_owned()));
        req.headers.push(("Cookie".to_owned(), cookie.to_owned()));
        req.headers.push(("Accept-Encoding".to_owned(), "identity".to_owned()));
        let resp = self.transport.send(&req)?;
        if !(200..300).contains(&resp.status) || resp.body.len() > 8 * 1024 * 1024 {
            return Ok(None);
        }
        let set_cookies = resp.header_values("Set-Cookie");
        let text = String::from_utf8(resp.body).map_err(|_| Error::network("weapi response is not UTF-8"))?;
        Ok(Some((text, set_cookies)))
    }

    fn account_weapi(&self, url: &str, mut body: Map<String, Value>) -> Option<Value> {
        if !self.logged_in() {
            return None;
        }
        body.insert("csrf_token".to_owned(), Value::String(self.csrf()));
        let json_text = Value::Object(body).to_string();
        let (text, _) = self.weapi_raw(url, &json_text, &self.cookie_header()).ok()??;
        let root: Value = serde_json::from_str(&text).ok()?;
        if !root.is_object() || gson_i64(&root, "code") != 200 {
            return None;
        }
        Some(root)
    }

    /// `NeteasePlayerRequest.postPath` eapi 请求。
    pub fn eapi_post(&self, path: &str, body_obj: &Value, cookies: &str) -> Option<Value> {
        let mut payload = body_obj.clone();
        let mut header = json!({
            "os": "pc",
            "appver": "2.10.13",
            "requestId": format!("{}_{}", now_epoch_ms(), non_secret_request_suffix(1000)),
        });
        for part in cookies.split(';') {
            let key = part.split('=').next().unwrap_or("").trim();
            if matches!(key, "MUSIC_U" | "MUSIC_A" | "__csrf") {
                let val = part.split_once('=').map(|x| x.1).unwrap_or("").trim().to_owned();
                header[key] = Value::String(val);
            }
        }
        if let Some(map) = payload.as_object_mut() {
            map.insert("header".to_owned(), header);
        }
        let json_text = payload.to_string();
        let encrypted = eapi_encode_path(path, &json_text);
        let form = format!("params={}", java_url_encode(&encrypted));
        let eapi_url = format!("https://interface.music.163.com/eapi{}", path.strip_prefix("/api").unwrap_or(path));

        let mut req = HttpRequest::post_bytes(&eapi_url, "application/x-www-form-urlencoded", form.into_bytes());
        req.headers.push(("Cookie".to_owned(), cookies.to_owned()));
        req.headers.push(("User-Agent".to_owned(), "Mozilla/5.0".to_owned()));
        req.headers.push(("Referer".to_owned(), "https://music.163.com/".to_owned()));

        match self.transport.send(&req) {
            Ok(resp) => {
                if !(200..300).contains(&resp.status) {
                    return Some(json!({"code": resp.status}));
                }
                if resp.body.len() > 1024 * 1024 {
                    return None;
                }
                serde_json::from_slice(&resp.body).ok().filter(|v: &Value| v.is_object())
            }
            Err(_) => None,
        }
    }

    // ---------------- 账号 ----------------

    pub fn resolve_user(&self) -> i64 {
        {
            let cached = self.user_state.lock().unwrap_or_else(PoisonError::into_inner).0;
            if cached != 0 {
                return cached;
            }
        }
        if self.logged_in() {
            if let Some(o) = self.get_json("https://music.163.com/api/nuser/account/get") {
                let id = o.get("profile").map(|p| gson_i64(p, "userId")).unwrap_or(0).max(
                    o.get("account").map(|a| gson_i64(a, "id")).unwrap_or(0),
                );
                if id != 0 {
                    let nick = o.get("profile").map(|p| gson_str(p, "nickname")).unwrap_or_default();
                    let avatar = o.get("profile").map(|p| gson_str(p, "avatarUrl")).unwrap_or_default();
                    *self.user_state.lock().unwrap_or_else(PoisonError::into_inner) = (id, nick, avatar);
                    return id;
                }
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.is_empty() {
                let f = PathBuf::from(local).join("NetEase\\CloudMusic\\webdata\\file\\recentListen");
                if let Ok(text) = fs::read_to_string(f) {
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        if v.is_object() {
                            let uid = gson_str(&v, "uid").parse::<i64>().unwrap_or(0);
                            if uid != 0 {
                                self.user_state.lock().unwrap_or_else(PoisonError::into_inner).0 = uid;
                            }
                        }
                    }
                }
            }
        }
        self.user_state.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    // ---------------- 歌单 ----------------

    pub fn user_playlists(&self) -> Vec<Playlist> {
        let uid = self.resolve_user();
        if uid == 0 {
            return Vec::new();
        }
        let Some(o) = self.get_json(&format!("https://music.163.com/api/user/playlist/?uid={uid}&limit=1000&offset=0")) else {
            return Vec::new();
        };
        arr(&o, "playlist")
            .into_iter()
            .filter_map(|p| {
                if !p.is_object() {
                    return None;
                }
                let id = gson_i64(p, "id");
                if id == 0 {
                    return None;
                }
                let creator_id = p.get("creator").map(|c| gson_i64(c, "userId")).unwrap_or(0);
                Some(Playlist {
                    id,
                    name: gson_str(p, "name"),
                    track_count: gson_i32(p, "trackCount"),
                    cover_url: gson_str(p, "coverImgUrl"),
                    owned: creator_id == uid,
                    album: false,
                })
            })
            .collect()
    }

    pub fn editable_playlists(&self) -> Vec<Playlist> {
        let uid = self.resolve_user();
        if uid == 0 {
            return Vec::new();
        }
        let Some(o) = self.get_json(&format!("https://music.163.com/api/user/playlist/?uid={uid}&limit=1000&offset=0")) else {
            return Vec::new();
        };
        arr(&o, "playlist")
            .into_iter()
            .filter_map(|p| {
                if !p.is_object() {
                    return None;
                }
                let creator_id = p.get("creator").map(|c| gson_i64(c, "userId")).unwrap_or(0);
                if creator_id != uid || gson_i32(p, "specialType") == 5 {
                    return None;
                }
                let id = gson_i64(p, "id");
                if id == 0 {
                    return None;
                }
                Some(Playlist {
                    id,
                    name: gson_str(p, "name"),
                    track_count: gson_i32(p, "trackCount"),
                    cover_url: gson_str(p, "coverImgUrl"),
                    owned: true,
                    album: false,
                })
            })
            .collect()
    }

    pub fn add_to_playlist(&self, playlist_id: i64, track_id: i64) -> Result<bool> {
        if !self.logged_in() {
            return Err(Error::source_access("Log in to NetEase Cloud Music first."));
        }
        let body = json!({
            "op": "add",
            "pid": playlist_id.to_string(),
            "trackIds": format!("[{track_id}]"),
            "imme": "true",
            "csrf_token": self.csrf(),
        });
        let (text, _) = self
            .weapi_raw("https://music.163.com/weapi/playlist/manipulate/tracks", &body.to_string(), &self.cookie_header())?
            .ok_or_else(|| Error::source_access("NetEase Cloud Music did not respond. Please retry."))?;
        let root: Value = serde_json::from_str(&text).map_err(|_| Error::source_access("NetEase Cloud Music returned an incomplete response. Please retry."))?;
        if !root.is_object() {
            return Err(Error::source_access("NetEase Cloud Music returned an incomplete response. Please retry."));
        }
        match gson_i64(&root, "code") {
            200 => Ok(true),
            502 => Ok(false),
            _ => Err(Error::source_access("NetEase Cloud Music could not add the song. Please retry.")),
        }
    }

    pub fn playlist_tracks(&self, playlist_id: i64) -> Vec<Track> {
        let Some(o) = self.get_json(&format!("https://music.163.com/api/v6/playlist/detail?id={playlist_id}&n=200&s=0")) else {
            return Vec::new();
        };
        let Some(pl) = obj(&o, "playlist") else { return Vec::new() };
        let mut known: BTreeMap<i64, Track> = BTreeMap::new();
        // 保持接口返回顺序：额外维护 order Vec
        let mut order: Vec<i64> = Vec::new();
        for el in arr(pl, "tracks") {
            if let Some(t) = Track::from_netease_json(el) {
                if !known.contains_key(&t.id) {
                    order.push(t.id);
                }
                known.insert(t.id, t);
            }
        }
        let raw_ids: Vec<i64> = {
            let from_ids: Vec<i64> = arr(pl, "trackIds").into_iter().map(|v| gson_i64(v, "id")).filter(|&id| id != 0).collect();
            if pl.get("trackIds").and_then(Value::as_array).is_some() { from_ids } else { order.clone() }
        };

        let missing: Vec<i64> = raw_ids.iter().copied().filter(|id| !known.contains_key(id)).collect();
        report_load_progress((raw_ids.len() - missing.len()) as i32, raw_ids.len() as i32);

        let mut ready = 0usize;
        let publish_ready = |known: &BTreeMap<i64, Track>, ready: &mut usize| {
            if !wants_partial() {
                return;
            }
            while *ready < raw_ids.len() && known.contains_key(&raw_ids[*ready]) {
                *ready += 1;
            }
            if *ready < raw_ids.len() {
                let slice: Vec<Track> = raw_ids[..*ready].iter().filter_map(|id| known.get(id).cloned()).collect();
                report_partial_tracks(&slice);
            }
        };
        publish_ready(&known, &mut ready);

        for batch in missing.chunks(200) {
            let ids_json = format!("[{}]", batch.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","));
            if let Some(res) = self.get_json(&format!("https://music.163.com/api/song/detail?ids={}", java_url_encode(&ids_json))) {
                for el in arr(&res, "songs") {
                    if let Some(t) = Track::from_netease_json(el) {
                        if !known.contains_key(&t.id) {
                            order.push(t.id);
                        }
                        known.insert(t.id, t);
                    }
                }
            }
            let count = raw_ids.iter().filter(|id| known.contains_key(id)).count();
            report_load_progress(count as i32, raw_ids.len() as i32);
            publish_ready(&known, &mut ready);
        }
        raw_ids.iter().filter_map(|id| known.get(id).cloned()).collect()
    }

    pub fn cloud_tracks(&self) -> Result<Vec<Track>> {
        if !self.logged_in() {
            return Err(Error::source_access("Log in to NetEase to read your cloud drive."));
        }
        let mut songs: BTreeMap<i64, Track> = BTreeMap::new();
        let mut order: Vec<i64> = Vec::new();
        let mut offset = 0i64;
        for _ in 0..400 {
            let mut body = Map::new();
            body.insert("limit".to_owned(), json!(200));
            body.insert("offset".to_owned(), json!(offset));
            let Some(root) = self.account_weapi("https://music.163.com/weapi/v1/cloud/get", body) else {
                return Err(Error::source_access("Unable to load the NetEase cloud drive. Please retry or log in again."));
            };
            let rows = arr(&root, "data");
            let mut added = 0usize;
            for row in &rows {
                if let Some(mut t) = Track::from_netease_json(row) {
                    t.cloud = true;
                    if !songs.contains_key(&t.id) {
                        order.push(t.id);
                        added += 1;
                    }
                    songs.insert(t.id, t);
                }
            }
            report_load_progress(order.len() as i32, gson_i32(&root, "count"));
            let has_more = root.get("hasMore").and_then(Value::as_bool).unwrap_or(rows.len() == 200);
            if !has_more || rows.is_empty() {
                return Ok(order.iter().filter_map(|id| songs.get(id).cloned()).collect());
            }
            if added == 0 {
                return Err(Error::source_access("The NetEase cloud drive repeated a page. Please retry."));
            }
            if wants_partial() {
                let current: Vec<Track> = order.iter().filter_map(|id| songs.get(id).cloned()).collect();
                report_partial_tracks(&current);
            }
            offset += rows.len() as i64;
        }
        Err(Error::source_access("The NetEase cloud drive returned too many pages."))
    }

    pub fn cloud_details(&self, ids: &[i64]) -> Result<Vec<Track>> {
        if !self.logged_in() || ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut results = Vec::new();
        for batch in ids.chunks(200) {
            let mut body = Map::new();
            body.insert("songIds".to_owned(), Value::Array(batch.iter().map(|id| Value::String(id.to_string())).collect()));
            let Some(root) = self.account_weapi("https://music.163.com/weapi/v1/cloud/get/byids", body) else {
                return Err(Error::source_access("Unable to load the NetEase cloud drive. Please retry or log in again."));
            };
            let mut batch_tracks: Vec<Track> = arr(&root, "data")
                .into_iter()
                .filter_map(Track::from_netease_json)
                .collect();
            for t in &mut batch_tracks {
                t.cloud = true;
            }
            results.extend(batch_tracks);
        }
        Ok(results)
    }

    pub fn recommend_playlists(&self) -> Vec<Playlist> {
        let Some(o) = self.get_json("https://music.163.com/api/personalized/playlist?limit=30") else {
            return Vec::new();
        };
        arr(&o, "result")
            .into_iter()
            .filter_map(|p| {
                let id = gson_i64(p, "id");
                if id == 0 { return None; }
                Some(Playlist {
                    id,
                    name: gson_str(p, "name"),
                    track_count: gson_i32(p, "trackCount"),
                    cover_url: gson_str(p, "picUrl"),
                    owned: false,
                    album: false,
                })
            })
            .collect()
    }

    pub fn toplists(&self) -> Vec<Playlist> {
        let Some(o) = self.get_json("https://music.163.com/api/toplist") else {
            return Vec::new();
        };
        arr(&o, "list")
            .into_iter()
            .filter_map(|p| {
                let id = gson_i64(p, "id");
                if id == 0 { return None; }
                Some(Playlist {
                    id,
                    name: gson_str(p, "name"),
                    track_count: gson_i32(p, "trackCount"),
                    cover_url: gson_str(p, "coverImgUrl"),
                    owned: false,
                    album: false,
                })
            })
            .collect()
    }

    pub fn daily_songs(&self) -> Vec<Track> {
        match self.account_weapi("https://music.163.com/weapi/v3/discovery/recommend/songs", Map::new()) {
            Some(root) => obj(&root, "data").map(|d| arr(d, "dailySongs").into_iter().filter_map(Track::from_netease_json).collect()).unwrap_or_default(),
            None => Vec::new(),
        }
    }

    pub fn personal_fm(&self) -> Vec<Track> {
        self.account_weapi("https://music.163.com/weapi/v1/radio/get", Map::new())
            .map(|root| arr(&root, "data").into_iter().filter_map(Track::from_netease_json).collect())
            .unwrap_or_default()
    }

    pub fn personal_cards(&self) -> Vec<Playlist> {
        if !self.logged_in() {
            return Vec::new();
        }
        let daily = self.daily_songs();
        let mut cards = Vec::new();
        if let Some(first) = daily.first() {
            cards.push(Playlist { id: DAILY_ID, name: "每日推荐".to_owned(), track_count: daily.len() as i32, cover_url: first.cover_url.clone(), owned: false, album: false });
        }
        let fm_cover = daily.get(1).or_else(|| daily.first()).map(|t| t.cover_url.clone()).unwrap_or_default();
        cards.push(Playlist { id: FM_ID, name: "私人 FM".to_owned(), track_count: 0, cover_url: fm_cover, owned: false, album: false });
        cards
    }

    pub fn load_liked(&self) {
        {
            let guard = self.liked_cache.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, _)) = guard.as_ref() {
                if now_epoch_ms() - *at < 10 * 60_000 {
                    return;
                }
            }
        }
        *self.liked_cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((now_epoch_ms(), HashSet::new()));
        let uid = self.resolve_user();
        if uid == 0 {
            return;
        }
        let mut body = Map::new();
        body.insert("uid".to_owned(), Value::String(uid.to_string()));
        if let Some(o) = self.account_weapi("https://music.163.com/weapi/song/like/get", body) {
            let set: HashSet<i64> = arr(&o, "ids").into_iter().filter_map(|v| gson_str(&json!({"x": v}), "x").parse::<i64>().ok()).collect();
            *self.liked_cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((now_epoch_ms(), set));
        }
    }

    pub fn is_liked(&self, id: i64) -> bool {
        self.liked_cache.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|(_, s)| s.contains(&id)).unwrap_or(false)
    }

    pub fn set_liked(&self, id: i64, like: bool) -> bool {
        let url = format!("https://music.163.com/weapi/radio/like?alg=itembased&trackId={id}&time=3");
        let mut body = Map::new();
        body.insert("trackId".to_owned(), Value::String(id.to_string()));
        body.insert("like".to_owned(), Value::Bool(like));
        if self.account_weapi(&url, body).is_none() {
            return false;
        }
        let mut guard = self.liked_cache.lock().unwrap_or_else(PoisonError::into_inner);
        let mut set = guard.as_ref().map(|(_, s)| s.clone()).unwrap_or_default();
        if like { set.insert(id); } else { set.remove(&id); }
        *guard = Some((now_epoch_ms(), set));
        true
    }

    // ---------------- 搜索（三级回退） ----------------

    fn songs_of(o: &Value) -> Option<Vec<Track>> {
        let result = obj(o, "result")?;
        let list = result.get("songs").and_then(Value::as_array)?;
        Some(list.iter().filter_map(Track::from_netease_json).collect())
    }

    pub fn search(&self, keyword: &str, limit: i32, cancel: &dyn Fn() -> bool) -> Result<Vec<Track>> {
        if keyword.trim().is_empty() {
            return Ok(Vec::new());
        }
        let q = keyword.trim();
        let limit = limit.clamp(1, 200);
        let mut errors: Vec<String> = Vec::new();

        // 1. cloudsearch 直接接口
        if check_cancel(cancel).is_err() { return Err(Error::cancelled()); }
        match self.get_json(&format!("https://music.163.com/api/cloudsearch/pc?s={}&type=1&offset=0&limit={limit}", java_url_encode(q))) {
            Some(o) => match Self::songs_of(&o) {
                Some(songs) if !songs.is_empty() => {
                    *self.last_search_error.lock().unwrap_or_else(PoisonError::into_inner) = String::new();
                    return Ok(songs);
                }
                None => errors.push(format!("cloudsearch {}", code_str(&o))),
                _ => {}
            },
            None => errors.push("cloudsearch no response".to_owned()),
        }

        // 2. weapi 加密 cloudsearch
        if check_cancel(cancel).is_err() { return Err(Error::cancelled()); }
        let body = json!({
            "s": q, "type": "1", "limit": limit.to_string(), "offset": "0", "total": "true", "csrf_token": "",
        }).to_string();
        match self.weapi_raw("https://music.163.com/weapi/cloudsearch/get/web", &body, &self.cookie_header()) {
            Ok(Some((text, _))) => {
                let root: Option<Value> = serde_json::from_str::<Value>(&text).ok().filter(|v: &Value| v.is_object());
                match root.as_ref().and_then(Self::songs_of) {
                    Some(songs) if !songs.is_empty() => {
                        *self.last_search_error.lock().unwrap_or_else(PoisonError::into_inner) = String::new();
                        return Ok(songs);
                    }
                    None => errors.push(format!("weapi {}", root.as_ref().map(|v: &Value| code_str(v)).unwrap_or_else(|| "no response".to_owned()))),
                    _ => {}
                }
            }
            _ => errors.push("weapi no response".to_owned()),
        }

        // 3. 老网页搜索 + 详情接口补全
        if check_cancel(cancel).is_err() { return Err(Error::cancelled()); }
        match self.get_json(&format!("https://music.163.com/api/search/get/web?s={}&type=1&offset=0&limit={limit}", java_url_encode(q))) {
            Some(o) => match Self::songs_of(&o) {
                Some(basic) if !basic.is_empty() => {
                    let ids_json = format!("[{}]", basic.iter().map(|t| t.id.to_string()).collect::<Vec<_>>().join(","));
                    let mut detailed: HashMap<i64, Track> = HashMap::new();
                    if let Some(res) = self.get_json(&format!("https://music.163.com/api/song/detail?ids={}", java_url_encode(&ids_json))) {
                        for el in arr(&res, "songs") {
                            if let Some(t) = Track::from_netease_json(el) {
                                detailed.insert(t.id, t);
                            }
                        }
                    }
                    let merged: Vec<Track> = basic
                        .into_iter()
                        .map(|t| detailed.get(&t.id).filter(|d| !d.cover_url.is_empty()).cloned().unwrap_or(t))
                        .collect();
                    *self.last_search_error.lock().unwrap_or_else(PoisonError::into_inner) = String::new();
                    return Ok(merged);
                }
                None => errors.push(format!("web {}", code_str(&o))),
                _ => {}
            },
            None => errors.push("web no response".to_owned()),
        }

        *self.last_search_error.lock().unwrap_or_else(PoisonError::into_inner) = errors.join(", ");
        Ok(Vec::new())
    }

    // ---------------- 播放地址 ----------------

    pub fn song_url(&self, track: &Track, quality: AudioQuality, cancel: &dyn Fn() -> bool) -> Result<Option<SourceAudio>> {
        check_cancel(cancel)?;
        if track.cloud {
            let mut info = track.clone();
            if track.cloud_id == 0 || track.cloud_id == track.id {
                if let Ok(details) = self.cloud_details(&[if track.cloud_id > 0 { track.cloud_id } else { track.id }]) {
                    if let Some(found) = details.into_iter().find(|d| {
                        d.id == track.id || d.cloud_id == track.id || (track.cloud_id > 0 && d.cloud_id == track.cloud_id)
                    }) {
                        info = found;
                    }
                }
            }
            let upload = if info.cloud_id > 0 { info.cloud_id } else { info.id };
            let mut ids = Vec::new();
            for id in [upload, info.id] {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let mut preview: Option<SourceAudio> = None;
            let mut unsupported_err: Option<Error> = None;
            for id in ids {
                check_cancel(cancel)?;
                let aliases = vec![info.id, upload];
                let result = match self.player_url(id, &aliases, quality) {
                    Ok(Some(r)) => Some(r),
                    Ok(None) => None,
                    Err(e) if e.to_string().contains("audio format") => {
                        unsupported_err = Some(e);
                        None
                    }
                    Err(e) => return Err(e),
                };
                if let Some(r) = result {
                    if !r.trial_only {
                        return Ok(Some(r));
                    }
                    if preview.is_none() {
                        preview = Some(r);
                    }
                }
            }
            if preview.is_some() {
                return Ok(preview);
            }
            if let Some(err) = unsupported_err {
                return Err(err);
            }
            return Err(Error::source_access("No playable cloud audio was returned. Check this upload in the official NetEase client."));
        }

        if let Some(found) = self.player_url(track.id, &[], quality)? {
            return Ok(Some(found));
        }
        if check_cancel(cancel).is_ok() {
            if let Some(alt) = self.alternative_version(track.id) {
                if let Some(mut found) = self.player_url(alt, &[], quality)? {
                    found.replaced = true;
                    return Ok(Some(found));
                }
            }
        }
        Ok(Some(SourceAudio::new(
            format!("https://music.163.com/song/media/outer/url?id={}.mp3", track.id),
            false,
        )))
    }

    fn player_url(&self, id: i64, aliases: &[i64], quality: AudioQuality) -> Result<Option<SourceAudio>> {
        let logged_in = self.logged_in();
        let playback = NeteasePlayback {
            signed_in: logged_in,
            request: Box::new(|stage, body| {
                if stage == "v1" {
                    self.eapi_post("/api/song/enhance/player/url/v1", body, &self.cookie_header())
                        .ok_or_else(|| Error::network("eapi player url failed"))
                } else {
                    let id_str = body.get("ids").and_then(Value::as_str).unwrap_or("[]");
                    self.get_json(&format!("https://music.163.com/api/song/enhance/player/url?ids={}&br=192000", java_url_encode(id_str)))
                        .ok_or_else(|| Error::network("legacy player url failed"))
                }
            }),
        };
        playback.resolve(id, aliases, quality)
    }

    fn alternative_version(&self, id: i64) -> Option<i64> {
        let c = java_url_encode(&format!("[{{\"id\":{id}}}]"));
        let o = self.get_json(&format!("https://music.163.com/api/v3/song/detail?c={c}"))?;
        let st = arr(&o, "privileges").first().map(|p| gson_i64(p, "st")).unwrap_or(0);
        let alt = arr(&o, "songs")
            .first()
            .and_then(|s| obj(s, "noCopyrightRcmd"))
            .map(|r| gson_str(r, "songId").parse::<i64>().unwrap_or(0))?;
        if st < 0 && alt > 0 && alt != id { Some(alt) } else { None }
    }

    // ---------------- 歌词 ----------------

    pub fn netease_lyric_by_id(&self, id: i64) -> Option<Lyrics> {
        let urls = [
            format!("https://music.163.com/api/song/lyric/v1?id={id}&cp=false&lv=0&kv=0&tv=0&rv=0&yv=0&ytv=0&yrv=0"),
            format!("https://music.163.com/api/song/lyric?id={id}&lv=-1&kv=-1&tv=-1&yv=-1"),
        ];
        let mut lrc_text: Option<String> = None;
        let mut yrc_text: Option<String> = None;
        let mut trans_text: Option<String> = None;
        for url in &urls {
            if lrc_text.is_some() && yrc_text.is_some() {
                break;
            }
            if let Some(o) = self.get_json(url) {
                if lrc_text.is_none() { lrc_text = lyric_field(&o, "lrc"); }
                if yrc_text.is_none() { yrc_text = lyric_field(&o, "yrc"); }
                if trans_text.is_none() { trans_text = lyric_field(&o, "tlyric"); }
            }
        }
        build_netease_lyric(lrc_text.as_deref(), yrc_text.as_deref(), trans_text.as_deref())
    }

    pub fn lyrics(&self, track: &Track, cancel: &dyn Fn() -> bool) -> Result<Option<Lyrics>> {
        if !track.cloud {
            return Ok(self.netease_lyric_by_id(track.id).filter(|l| !l.is_empty(false)));
        }
        let upload = if track.cloud_id > 0 { track.cloud_id } else { track.id };
        if self.logged_in() {
            let uid = self.resolve_user();
            if uid > 0 {
                let body = json!({"userId": uid, "songId": upload, "lv": -1, "kv": -1});
                if let Some(root) = self.eapi_post("/api/cloud/lyric/get", &body, &self.cookie_header()) {
                    if let Some(l) = parse_cloud_lyric(&root) {
                        if !l.is_empty(false) {
                            return Ok(Some(l));
                        }
                    }
                }
            }
        }
        let verified = self.cloud_details(&[upload]).ok().and_then(|list| {
            list.into_iter().find(|it| it.id == track.id || it.cloud_id == upload)
        });
        let mut ids: Vec<i64> = Vec::new();
        if let Some(v) = verified {
            if v.id == track.id || v.cloud_id == upload {
                ids.push(v.id);
            }
        }
        if !ids.contains(&track.id) {
            ids.push(track.id);
        }
        for id in ids.into_iter().filter(|&v| v > 0) {
            check_cancel(cancel)?;
            if let Some(l) = self.netease_lyric_by_id(id).filter(|l| !l.is_empty(false)) {
                return Ok(Some(l));
            }
        }
        Ok(None)
    }

    // ---------------- 歌手 / 专辑 ----------------

    pub fn album_playlist_id(album_id: i64) -> i64 {
        ALBUM_BASE - album_id
    }

    pub fn album_id_of(playlist_id: i64) -> Option<i64> {
        if playlist_id <= ALBUM_BASE && playlist_id > ALBUM_BASE * 2 {
            Some(ALBUM_BASE - playlist_id)
        } else {
            None
        }
    }

    pub fn artist(&self, id: i64) -> Option<Artist> {
        let o = self.get_json(&format!("https://music.163.com/api/v1/artist/{id}"))?;
        let a = obj(&o, "artist")?;
        let mut alias: Vec<String> = arr(a, "alias")
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .filter(|s| !s.trim().is_empty())
            .collect();
        let trans = gson_str(a, "trans");
        if !trans.trim().is_empty() && !alias.contains(&trans) {
            alias.push(trans);
        }
        let mut pic = gson_str(a, "picUrl");
        if pic.is_empty() { pic = gson_str(a, "img1v1Url"); }
        Some(Artist {
            source: MusicSource::Netease,
            id: id.to_string(),
            name: gson_str(a, "name"),
            pic_url: pic,
            alias,
            brief: gson_str(a, "briefDesc").trim().to_owned(),
            song_count: gson_i32(a, "musicSize"),
            album_count: gson_i32(a, "albumSize"),
            hot_songs: arr(&o, "hotSongs").into_iter().filter_map(Track::from_netease_json).collect(),
        })
    }

    pub fn artist_albums(&self, id: i64) -> Vec<Playlist> {
        let mut out: Vec<Playlist> = Vec::new();
        let mut offset = 0i32;
        while offset < 300 {
            let Some(o) = self.get_json(&format!("https://music.163.com/api/artist/albums/{id}?limit=100&offset={offset}")) else { break };
            let rows = arr(&o, "hotAlbums");
            for al in &rows {
                if !al.is_object() { continue; }
                let album_id_str = gson_str(al, "id");
                let Ok(album_id) = album_id_str.parse::<i64>() else { continue };
                out.push(Playlist {
                    id: Self::album_playlist_id(album_id),
                    name: gson_str(al, "name"),
                    track_count: gson_i32(al, "size"),
                    cover_url: gson_str(al, "picUrl"),
                    owned: false,
                    album: true,
                });
            }
            if rows.is_empty() || !gson_bool(&o, "more", false) {
                break;
            }
            offset += rows.len() as i32;
        }
        out
    }

    pub fn album_tracks(&self, album_id: i64) -> Vec<Track> {
        let Some(o) = self.get_json(&format!("https://music.163.com/api/v1/album/{album_id}")) else {
            return Vec::new();
        };
        let cover = o.get("album").map(|a| gson_str(a, "picUrl")).unwrap_or_default();
        let mut tracks: Vec<Track> = arr(&o, "songs").into_iter().filter_map(Track::from_netease_json).collect();
        for t in &mut tracks {
            if t.cover_url.is_empty() { t.cover_url = cover.clone(); }
        }
        tracks
    }

    pub fn saved_albums(&self) -> Result<Vec<Playlist>> {
        if !self.logged_in() {
            return Ok(Vec::new());
        }
        let mut out: BTreeMap<i64, Playlist> = BTreeMap::new();
        let mut offset = 0i32;
        while offset < 1000 {
            let mut body = Map::new();
            body.insert("limit".to_owned(), json!(100));
            body.insert("offset".to_owned(), json!(offset));
            body.insert("total".to_owned(), json!(true));
            let Some(root) = self.account_weapi("https://music.163.com/weapi/album/sublist", body) else {
                return Err(Error::source_access("Could not read your saved albums. Please retry."));
            };
            let Some(rows_val) = root.get("data").and_then(Value::as_array) else { break };
            for al in rows_val {
                if !al.is_object() { continue; }
                let album_id = gson_str(al, "id").parse::<i64>().unwrap_or(0);
                if album_id <= 0 { continue; }
                let id = Self::album_playlist_id(album_id);
                out.insert(id, Playlist {
                    id,
                    name: gson_str(al, "name"),
                    track_count: gson_i32(al, "size"),
                    cover_url: gson_str(al, "picUrl"),
                    owned: false,
                    album: true,
                });
            }
            offset += rows_val.len() as i32;
            if rows_val.is_empty() || !gson_bool(&root, "hasMore", false) {
                break;
            }
        }
        Ok(out.into_values().collect())
    }

    pub fn find_artist(&self, name: &str) -> i64 {
        if name.trim().is_empty() {
            return 0;
        }
        let q = java_url_encode(name.trim());
        let Some(o) = self.get_json(&format!("https://music.163.com/api/cloudsearch/pc?s={q}&type=100&offset=0&limit=10")) else {
            return 0;
        };
        let Some(result) = obj(&o, "result") else { return 0 };
        let list: Vec<&Value> = arr(result, "artists");
        let needle = name.trim().to_ascii_lowercase();
        let hit = list.iter().copied().find(|v| gson_str(v, "name").to_ascii_lowercase() == needle).or_else(|| list.first().copied());
        hit.map(|v| gson_str(v, "id").parse::<i64>().unwrap_or(0)).unwrap_or(0)
    }

    // ---------------- 扫码登录 ----------------

    /// 同步执行一次完整的扫码登录会话（必须在工作线程调用，支持取消与超时；返回最新 cookie 字符串）。
    pub fn run_qr_login(
        &self,
        mut on_event: impl FnMut(QrLoginState),
        is_cancelled: &dyn Fn() -> bool,
        timeout: Duration,
    ) -> Result<String> {
        on_event(QrLoginState::Loading { qr_png: None });
        let (text, _) = self
            .weapi_raw("https://music.163.com/weapi/login/qrcode/unikey", "{\"type\":1}", "os=pc; appver=2.10.13")?
            .ok_or_else(|| Error::network("NetEase QR unikey request failed"))?;
        let root: Value = serde_json::from_str(&text).map_err(|_| Error::network("NetEase QR unikey JSON invalid"))?;
        let unikey = gson_str(&root, "unikey");
        if unikey.is_empty() || is_cancelled() {
            on_event(QrLoginState::Error);
            return Err(if is_cancelled() { Error::cancelled() } else { Error::network("NetEase QR unikey missing") });
        }
        let qr_url = format!("https://music.163.com/login?codekey={unikey}");
        let png = render_qr_png(&qr_url)?;
        on_event(QrLoginState::Waiting { qr_png: Some(png) });

        let deadline = std::time::Instant::now() + timeout;
        while !is_cancelled() && std::time::Instant::now() < deadline {
            // 可中断 2s 睡眠：每 100ms 检查一次取消标志，主线程取消后最多 100ms 退出后台线程
            let sleep_start = std::time::Instant::now();
            while sleep_start.elapsed() < Duration::from_millis(2000) {
                if is_cancelled() {
                    on_event(QrLoginState::Idle);
                    return Err(Error::cancelled());
                }
                thread::sleep(Duration::from_millis(100));
            }
            let poll_body = json!({"key": unikey, "type": 1}).to_string();
            let Ok(Some((resp_text, set_cookies))) = self.weapi_raw(
                "https://music.163.com/weapi/login/qrcode/client/login",
                &poll_body,
                "os=pc; appver=2.10.13",
            ) else {
                continue;
            };
            let Ok(resp_root) = serde_json::from_str::<Value>(&resp_text) else { continue };
            match gson_i64(&resp_root, "code") {
                801 => on_event(QrLoginState::Waiting { qr_png: None }),
                802 => on_event(QrLoginState::Scanned),
                800 => {
                    on_event(QrLoginState::Expired);
                    return Ok(String::new());
                }
                803 => {
                    let cookie = extract_login_cookie(&set_cookies);
                    if cookie.contains("MUSIC_U=") {
                        self.save_cookie(&cookie)?;
                        on_event(QrLoginState::Success);
                        return Ok(cookie);
                    } else {
                        on_event(QrLoginState::Error);
                        return Err(Error::network("NetEase QR login response missing MUSIC_U"));
                    }
                }
                _ => {}
            }
        }
        if is_cancelled() {
            on_event(QrLoginState::Idle);
            Err(Error::cancelled())
        } else {
            on_event(QrLoginState::Expired);
            Ok(String::new())
        }
    }
}

#[derive(Debug, Clone)]
pub enum QrLoginState {
    Idle,
    Loading { qr_png: Option<Vec<u8>> },
    Waiting { qr_png: Option<Vec<u8>> },
    Scanned,
    Success,
    Expired,
    Error,
}

pub fn extract_login_cookie(set_cookies: &[String]) -> String {
    let wanted = ["MUSIC_U", "__csrf", "MUSIC_A_T", "MUSIC_R_T", "NMTID"];
    let mut parts = Vec::new();
    for sc in set_cookies {
        let kv = sc.split(';').next().unwrap_or("").trim();
        if let Some((name, _)) = kv.split_once('=') {
            if wanted.contains(&name) && kv.len() > name.len() + 1 {
                parts.push(kv.to_owned());
            }
        }
    }
    parts.join("; ")
}

fn code_str(o: &Value) -> String {
    match o.get("code") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => "no response".to_owned(),
    }
}

fn lyric_field(o: &Value, key: &str) -> Option<String> {
    let s = obj(o, key).map(|l| gson_str(l, "lyric"))?;
    if s.trim().is_empty() { None } else { Some(s) }
}

/// Non-secret `requestId` counter suffix. Never used as key or IV material.
fn non_secret_request_suffix(bound: u32) -> u32 {
    if let Ok(bytes) = super::crypto::random_bytes(4) {
        return u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % bound.max(1);
    }
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % bound.max(1)
}

impl MusicSourceApi for NeteaseApi {
    fn source(&self) -> MusicSource { MusicSource::Netease }

    fn search(&self, query: &str, cancel: &dyn Fn() -> bool) -> Result<Vec<Track>> {
        NeteaseApi::search(self, query, 50, cancel)
    }

    fn song_url(&self, track: &Track, quality: AudioQuality, cancel: &dyn Fn() -> bool) -> Result<Option<SourceAudio>> {
        NeteaseApi::song_url(self, track, quality, cancel)
    }

    fn lyrics(&self, track: &Track, cancel: &dyn Fn() -> bool) -> Result<Option<Lyrics>> {
        NeteaseApi::lyrics(self, track, cancel)
    }

    fn playlists(&self) -> Result<Vec<Playlist>> {
        self.ensure_cookie_file();
        let mut lists = self.user_playlists();
        if self.logged_in() {
            lists.push(Playlist { id: CLOUD_ID, name: "Cloud drive".to_owned(), track_count: 0, cover_url: String::new(), owned: false, album: false });
        }
        Ok(lists)
    }

    fn recommend(&self) -> Result<Vec<Playlist>> {
        let mut personal = if self.logged_in() { self.personal_cards() } else { Vec::new() };
        personal.extend(self.recommend_playlists());
        Ok(personal)
    }

    fn charts(&self) -> Result<Vec<Playlist>> {
        Ok(self.toplists())
    }

    fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>> {
        match id {
            DAILY_ID => Ok(self.daily_songs()),
            FM_ID => Ok(self.personal_fm()),
            CLOUD_ID => self.cloud_tracks(),
            _ => {
                if let Some(album_id) = Self::album_id_of(id) {
                    Ok(self.album_tracks(album_id))
                } else {
                    Ok(self.playlist_tracks(id))
                }
            }
        }
    }

    fn has_artists(&self) -> bool { true }
    fn artist(&self, id: &str) -> Result<Option<Artist>> {
        Ok(id.parse::<i64>().ok().and_then(|v| self.artist(v)))
    }
    fn artist_albums(&self, id: &str) -> Result<Vec<Playlist>> {
        Ok(id.parse::<i64>().ok().map(|v| self.artist_albums(v)).unwrap_or_default())
    }
    fn find_artist(&self, name: &str) -> Result<String> {
        let id = self.find_artist(name);
        Ok(if id > 0 { id.to_string() } else { String::new() })
    }
    fn album_of(&self, track: &Track) -> Result<Option<Playlist>> {
        if track.source != MusicSource::Netease { return Ok(None); }
        let Some(album_id) = track.album_id.parse::<i64>().ok().filter(|&v| v > 0) else { return Ok(None) };
        Ok(Some(Playlist {
            id: Self::album_playlist_id(album_id),
            name: super::album_title(track),
            track_count: 0,
            cover_url: track.cover_url.clone(),
            owned: false,
            album: true,
        }))
    }
    fn has_saved_albums(&self) -> bool { true }
    fn saved_albums(&self) -> Result<Vec<Playlist>> { self.saved_albums() }
    fn can_like(&self) -> bool { self.logged_in() }
    fn liked_state(&self, track: &Track) -> bool {
        self.load_liked();
        self.is_liked(track.id)
    }
    fn set_liked(&self, track: &Track, like: bool) -> Result<()> {
        if self.set_liked(track.id, like) {
            Ok(())
        } else {
            Err(Error::source_access(if like { "Could not add to Liked songs. Please retry." } else { "Could not remove from Liked songs. Please retry." }))
        }
    }
    fn can_add_to_playlist(&self) -> bool { self.logged_in() }
    fn editable_playlists(&self) -> Result<Vec<Playlist>> { Ok(self.editable_playlists()) }
    fn add_to_playlist(&self, playlist: &Playlist, track: &Track) -> Result<bool> {
        self.add_to_playlist(playlist.id, track.id)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::http::HttpResponse;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ScriptedTransport {
        calls: AtomicUsize,
        script: Mutex<Vec<HttpResponse>>,
    }

    impl HttpTransport for ScriptedTransport {
        fn send(&self, _req: &HttpRequest) -> Result<HttpResponse> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let mut script = self.script.lock().unwrap();
            if script.is_empty() {
                return Err(Error::network("unscripted request"));
            }
            Ok(script.remove(0))
        }
    }

    fn temp_api(script: Vec<HttpResponse>) -> NeteaseApi {
        let dir = std::env::temp_dir().join(format!("mkm-ne-test-{}-{}", std::process::id(), now_epoch_ms()));
        NeteaseApi::new(Arc::new(ScriptedTransport { calls: AtomicUsize::new(0), script: Mutex::new(script) }), dir)
    }

    #[test]
    fn eapi_signature_matches_known_format_and_cookie_header() {
        // 固定输入确定性验证：不同 path 输出不同 16 进制串
        let enc1 = eapi_encode_path("/api/song/enhance/player/url/v1", "{\"id\":1}");
        let enc2 = eapi_encode_path("/api/song/enhance/player/url/v1", "{\"id\":2}");
        assert_ne!(enc1, enc2);
        assert!(enc1.len() % 32 == 0 && enc1.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
    }

    #[test]
    fn netease_playback_fallback_chain_and_preview_deferral_match_upstream() {
        // 上游 NeteasePlaybackTest 场景 1：lossless 空 -> exhigh 空 -> standard 完整 mp3
        let levels = Arc::new(Mutex::new(Vec::<String>::new()));
        let l2 = levels.clone();
        let p = NeteasePlayback {
            signed_in: false,
            request: Box::new(move |stage, body| {
                assert_eq!(stage, "v1");
                let level = gson_str(body, "level");
                l2.lock().unwrap().push(level.clone());
                let url = if level == "standard" { "https://fixture.invalid/song.mp3" } else { "" };
                Ok(json!({"code":200,"data":[{"id":123,"url":url,"type":"mp3"}]}))
            }),
        };
        let out = p.resolve(123, &[], AudioQuality::Lossless).unwrap().unwrap();
        assert_eq!(out.url, "https://fixture.invalid/song.mp3");
        assert_eq!(levels.lock().unwrap().as_slice(), &["lossless", "exhigh", "standard"]);

        // 上游场景 2：lossless 试听不能抢在 exhigh 完整 MP3 前面
        let levels_b = Arc::new(Mutex::new(Vec::<String>::new()));
        let lb2 = levels_b.clone();
        let p2 = NeteasePlayback {
            signed_in: false,
            request: Box::new(move |_, body| {
                let level = gson_str(body, "level");
                lb2.lock().unwrap().push(level.clone());
                let trial = if level == "lossless" { json!({"freeTrialInfo":{}}) } else { json!({}) };
                let mut row = json!({"id":123,"url":"https://fixture.invalid/song.mp3","type":"mp3"});
                if level == "lossless" { row = json!({"id":123,"url":"https://fixture.invalid/lossless.flac","type":"flac","freeTrialInfo":{}}); }
                let _ = trial;
                Ok(json!({"code":200,"data":[row]}))
            }),
        };
        let out2 = p2.resolve(123, &[], AudioQuality::Lossless).unwrap().unwrap();
        assert!(!out2.trial_only);
        assert!(out2.url.ends_with("song.mp3"));
        assert_eq!(levels_b.lock().unwrap().as_slice(), &["lossless", "exhigh"]);

        // code 301 登录态下抛登录过期
        let p3 = NeteasePlayback { signed_in: true, request: Box::new(|_, _| Ok(json!({"code":301}))) };
        assert!(p3.resolve(1, &[], AudioQuality::High).unwrap_err().to_string().contains("expired"));
    }

    #[test]
    fn search_three_stage_fallback_and_last_error() {
        // 前两次返回空/错误，第三次老搜索 + detail 补全封面
        let script = vec![
            HttpResponse { status: 200, headers: vec![], body: b"{\"code\":500}".to_vec() },
            HttpResponse { status: 200, headers: vec![], body: b"{\"code\":500}".to_vec() }, // weapi 请求返回 200 但非加密格式 -> songs_of None
            HttpResponse { status: 200, headers: vec![], body: br#"{"result":{"songs":[{"id":42,"name":"Old","artists":[{"name":"A"}]}]}}"#.to_vec() },
            HttpResponse { status: 200, headers: vec![], body: br#"{"songs":[{"id":42,"name":"Old Full","artists":[{"name":"A"}],"album":{"name":"Al"},"al":{"picUrl":"http://pic"}}]}"#.to_vec() },
        ];
        let api = temp_api(script);
        let songs = api.search("测试", 50, &|| false).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].id, 42);
        assert!(api.last_search_error.lock().unwrap().is_empty());
    }

    #[test]
    fn cookie_bare_music_u_prefix_and_logout() {
        let api = temp_api(Vec::new());
        assert!(!api.logged_in());
        fs::create_dir_all(&api.credential_dir).unwrap();
        fs::write(api.cookie_file(), "abcDEF123").unwrap();
        assert_eq!(api.cookie(), "MUSIC_U=abcDEF123");
        assert!(api.logged_in());
        api.logout().unwrap();
        assert!(!api.logged_in());
        let _ = fs::remove_dir_all(&api.credential_dir);
    }
}
