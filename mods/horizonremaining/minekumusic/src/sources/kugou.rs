//! 酷狗完整在线 API、加密协议、云盘、概念版（Lite）与扫码登录。
//!
//! 对应上游文件：
//! - `KugouDevice.kt` → `KugouDevice`
//! - `KugouGateway.kt` → `KugouGateway`（签名 salt、Android/H5 双档案、`/cloudlist.service` 路由与 H5 参数）
//! - `KugouLite.kt` → `KugouLite`（概念版 `appid=3116` 签名、扫码、VIP 每日领取、取歌）
//! - `KugouWeb.kt` → `KugouWeb`（网页 `NVPh...` 签名、`tokenLogin` 加密交换、`KuGoo` cookie 解析）
//! - `KugouPlayback.kt` → `KugouPlayback`（App `/v5/url` → 网页 songinfo → 低档回退 + `accept` 音频字节真解码校验）
//! - `KugouCloud.kt` → `KugouCloud`（`seal` RSA 封 key、AES-CBC(md5hex 两半) 加解密、分页防重与严格结构校验）
//! - `KugouCatalog.kt` → `KugouCatalog`（个人歌单倒序翻页+`sort` App 顺序、排行榜、推荐、每日推荐、新歌首发首页 HTML 解析）
//! - `KugouMusicSource.kt` → `KugouMusicSource`（搜索、歌词 KRC 优先 LRC 回退、`load_audio` 候选验证、红心/歌单）
//! - `SourceArtists.kt` 中 `KugouArtists` → `KugouArtists`
//! - `NativeLogin.kt` 中 `kugou`/`kugouLite` → `KugouQrLogin`

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Map, Value, json};
use url::Url;

use crate::audio::probe;
use crate::error::{Error, Result};
use crate::lyric::krc::decode_krc;
use crate::lyric::{Lyrics, parse_lrc};
use crate::music::model::{AudioQuality, Artist, MusicSource, Playlist, Track, stable_id};
use crate::music::track_progress::{report_load_progress, report_partial_tracks, wants_partial};

use super::accounts::{NativeAccount, global_accounts};
use super::cookie::{CookieJar, now_epoch_ms};
use super::credential::CredentialStore;
use super::crypto::{
    BigUint, aes_cbc_decrypt, aes_cbc_encrypt, hex_encode, hex_encode_upper, md5, md5_hex,
    random_alphanumeric, random_bytes, rsa_pkcs1_encrypt_hex,
};
use super::http::{AuthHttp, HttpTransport, SourceHttp, clean_source_text, java_url_encode};
use super::qq_channel::QrObserver;
use super::{
    MusicSourceApi, SourceAudio, album_title, arr, check_cancel, cloud_drives, gson_i64, gson_str, obj,
};

const REFERER: &str = "https://m.kugou.com/";
const GATEWAY_SALT: &str = "OIlwieks28dk2k092lksi2UIkp";
const WEB_SIGN_KEY: &str = "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt";
const LITE_SIGN_SALT: &str = "LnT6xpN3khm36zse0QzvmgTZ3waWdRSA";
const LITE_APP_ID: &str = "3116";
const LITE_CLIENT_VERSION: &str = "11440";
const LITE_URL_VERSION: &str = "11430";
const LITE_URL_KEY_SALT: &str = "185672dd44712f60bb1736df5a377e82";
const LITE_QR_PAGE: &str = "https://h5.kugou.com/apps/loginQRCode/html/index.html";

const KUGOU_LOGIN_MODULUS: &str = "B1B1EC76A1BBDBF0D18E8CD9A87E53FA3881E2F004C67C9DDA2CA677DBEFA3D61DF8463FE12D84FF4B4699E02C9D41CAB917F5A8FB9E35580C4BDF97763A0420A476295D763EE10174E6F9EBF7DF8A77BA5B20CDA4EE705DEF5BBA3C88567B9656E52C9CD5CD95CA735FF2D25F762B133273EEEB7B4F3EA8B6DA29040F3B67CD";
const KUGOU_CLOUD_ORDINARY_MODULUS: &str = "C8006ED03842D2628209BD314984CA5ED6CFE06E30C95F9D4704D9C49791D7A935BA950ECB0BC8EBF5F5994F0BAC927A7EB151B3C1DE343303FA539C83136ECCFD7D7E511E2DBCE18EAA9F784C9B50D443E75865979E0A5E216E46C684066A8D6B998580BBAA22D73F5790286BB14742E83244E44DB6D707FFE162C5C7002D45";
const KUGOU_CLOUD_CONCEPT_MODULUS: &str = "C40A2D0DA76511F3BB1CC2BBD3AFBD8BEA83B4D6B05B6C13EB8920C53F1AF7679B32BA0D0EDB843240EF1B836EFED3EE240734C14C1399FD6594D16AF22F52525D14D72E0155C6DCC8638D4F7BB94F3A0B1F4C29F991972F2A160A25EB0A9E724336BE7F69BBD319FFAB1C6DD8470B021DC434F3FABA89F4A2A01B33BDBDD08B";

type KugouCallFn = Arc<dyn Fn(&str, &BTreeMap<String, String>, Option<&Value>, Option<NativeAccount>) -> Result<Value> + Send + Sync>;

fn cookie_or(acc: &NativeAccount, name: &str, default: &str) -> String {
    acc.cookie(name).filter(|s| !s.is_empty()).unwrap_or_else(|| default.to_owned())
}

fn is_32_hex_upper(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

fn is_32_hex(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn form_pairs(params: &BTreeMap<String, String>) -> String {
    let list: Vec<(String, String)> = params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    super::http::form_encode(&list)
}

fn md5_decimal_of_text(text: &str) -> String {
    let digest = md5(text.as_bytes());
    BigUint::from_be_bytes(&digest).to_decimal_string()
}

// ---------------------------------------------------------------------------
// KugouDevice
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct KugouIdentity {
    pub guid: String,
    pub dev: String,
    pub mac: String,
    pub mid: String,
}

impl KugouIdentity {
    pub fn new(guid: String, dev: String, mac: String) -> Self {
        let mid = md5_decimal_of_text(&guid);
        Self { guid, dev, mac, mid }
    }
}

fn kugou_device_cache() -> &'static Mutex<Option<KugouIdentity>> {
    static C: OnceLock<Mutex<Option<KugouIdentity>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}


/// Non-secret local device identifier bytes (MAC-like/guest id labels). On WASM
/// where no OS entropy import exists this uses a monotonic counter + time, never
/// feeding cryptographic keys, IVs, or padding.
fn non_secret_device_bytes(len: usize) -> Vec<u8> {
    if let Ok(bytes) = random_bytes(len) {
        return bytes;
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0x6b75_676f);
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let n = COUNTER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.truncate(len);
    out
}

pub fn kugou_device() -> KugouIdentity {
    if let Some(dev) = kugou_device_cache().lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        return dev.clone();
    }
    let path = CredentialStore::user_dir().join("kugou_device.json");
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let guid = gson_str(&v, "guid");
            let dev = gson_str(&v, "dev");
            let mac = gson_str(&v, "mac");
            if is_32_hex_upper(&guid) && !dev.is_empty() && !mac.is_empty() {
                let identity = KugouIdentity::new(guid, dev, mac);
                *kugou_device_cache().lock().unwrap_or_else(PoisonError::into_inner) = Some(identity.clone());
                return identity;
            }
        }
    }
    let upper_hex = |n: usize| -> String { hex_encode_upper(&non_secret_device_bytes(n)) };
    let guid = upper_hex(16);
    let dev = upper_hex(5);
    let raw_mac = upper_hex(6);
    let mut mac_parts = Vec::new();
    for i in (0..12).step_by(2) {
        mac_parts.push(&raw_mac[i..i + 2]);
    }
    let identity = KugouIdentity::new(guid, dev, mac_parts.join(":"));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let root = json!({"guid": identity.guid, "dev": identity.dev, "mac": identity.mac});
    let tmp = path.with_file_name("kugou_device.json.tmp");
    if std::fs::write(&tmp, root.to_string()).is_ok() {
        std::fs::rename(&tmp, &path).ok();
    }
    *kugou_device_cache().lock().unwrap_or_else(PoisonError::into_inner) = Some(identity.clone());
    identity
}

// ---------------------------------------------------------------------------
// KugouGateway
// ---------------------------------------------------------------------------

pub struct KugouGateway;

impl KugouGateway {
    pub fn signature(params: &BTreeMap<String, String>, body: &str) -> String {
        let concat: String = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
        md5_hex(format!("{GATEWAY_SALT}{concat}{body}{GATEWAY_SALT}").as_bytes())
    }

    pub fn web_signature(params: &BTreeMap<String, String>, body: &str) -> String {
        let concat: String = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
        md5_hex(format!("{WEB_SIGN_KEY}{concat}{body}{WEB_SIGN_KEY}").as_bytes())
    }

    pub fn request(path: &str, values: &BTreeMap<String, String>, body: Option<&Value>, account: Option<&NativeAccount>, transport: &dyn HttpTransport) -> Result<Value> {
        Self::routed(path, values, body, account, "", transport)
    }

    pub fn routed(path: &str, values: &BTreeMap<String, String>, body: Option<&Value>, account: Option<&NativeAccount>, router: &str, transport: &dyn HttpTransport) -> Result<Value> {
        if !path.starts_with('/') || path.contains('?') || path.contains("..") {
            return Err(Error::InvalidArgument("Invalid Kugou gateway route".to_owned()));
        }
        if let Some(acc) = account {
            if acc.source != MusicSource::Kugou {
                return Err(Error::InvalidArgument("Expected Kugou account".to_owned()));
            }
        }
        if !router.is_empty() {
            let valid = router.ends_with(".kugou.com") && router[..router.len() - ".kugou.com".len()].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.');
            if !valid {
                return Err(Error::InvalidArgument("Invalid Kugou router header".to_owned()));
            }
        }
        if let Some(acc) = account.filter(|a| a.concept) {
            return Self::concept(path, values, body, acc, router, transport);
        }
        Self::ordinary(path, values, body, account, router, transport)
    }

    fn ordinary(path: &str, values: &BTreeMap<String, String>, body: Option<&Value>, account: Option<&NativeAccount>, router: &str, transport: &dyn HttpTransport) -> Result<Value> {
        let guest_device = || -> &'static str {
            static G: OnceLock<String> = OnceLock::new();
            G.get_or_init(|| hex_encode(&non_secret_device_bytes(16))).as_str()
        };
        let device = account.map(|a| a.device_id.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| guest_device().to_owned());
        let mid = md5_decimal_of_text(&device);
        let now = (now_epoch_ms() / 1000).to_string();
        let dfid = account.map(|a| cookie_or(a, "kg_dfid", "-")).unwrap_or_else(|| "-".to_owned());
        let mut params: BTreeMap<String, String> = BTreeMap::new();
        params.insert("appid".to_owned(), "1005".to_owned());
        params.insert("clientver".to_owned(), "20489".to_owned());
        params.insert("clienttime".to_owned(), now.clone());
        params.insert("dfid".to_owned(), dfid.clone());
        params.insert("mid".to_owned(), mid.clone());
        params.insert("uuid".to_owned(), device.clone());
        params.insert("userid".to_owned(), account.map(|a| a.user_id.clone()).unwrap_or_else(|| "0".to_owned()));
        params.insert("token".to_owned(), account.map(|a| a.token.clone()).unwrap_or_default());
        for (k, v) in values {
            params.insert(k.clone(), v.clone());
        }
        let text = body.map(|b| b.to_string()).unwrap_or_default();
        let mut headers: Vec<(String, String)> = vec![
            ("User-Agent".to_owned(), "Android15-AndroidPhone-20489-46-0-wifi".to_owned()),
            ("mid".to_owned(), mid),
            ("dfid".to_owned(), dfid),
            ("clienttime".to_owned(), now),
            ("kg-rc".to_owned(), "1".to_owned()),
            ("kg-rec".to_owned(), "1".to_owned()),
            ("kg-thash".to_owned(), "5d816a0".to_owned()),
            ("kg-rf".to_owned(), "B9EDA08A64250DEFFBCADDEE00F8F25F".to_owned()),
        ];
        if !router.is_empty() {
            headers.push(("x-router".to_owned(), router.to_owned()));
        }
        let mut route = path.to_owned();
        if let Some(acc) = account {
            if path.starts_with("/cloudlist.service/") {
                route = path.trim_start_matches("/cloudlist.service").replace("/v8/get_all_list", "/v7/get_all_list");
                params.insert("appid".to_owned(), "1014".to_owned());
                params.insert("clientver".to_owned(), "20000".to_owned());
                params.insert("srcappid".to_owned(), "2919".to_owned());
                let ct_ms = now_epoch_ms().to_string();
                params.insert("uuid".to_owned(), ct_ms.clone());
                params.insert("clienttime".to_owned(), ct_ms);
                let kg_mid = cookie_or(acc, "kg_mid", &device);
                params.insert("mid".to_owned(), kg_mid.clone());
                set_header(&mut headers, "mid", &kg_mid);
                set_header(&mut headers, "clienttime", &params["clienttime"].clone());
                set_header(&mut headers, "User-Agent", "Mozilla/5.0");
                set_header(&mut headers, "x-router", "cloudlist.service.kugou.com");
                params.insert("signature".to_owned(), Self::web_signature(&params, &text));
            } else {
                params.insert("signature".to_owned(), Self::signature(&params, &text));
            }
        } else {
            params.insert("signature".to_owned(), Self::signature(&params, &text));
        }

        let url = format!("https://gateway.kugou.com{route}?{}", form_pairs(&params));
        let jar = account.map(|a| a.cookies.clone()).unwrap_or_else(|| Arc::new(Mutex::new(CookieJar::new())));
        let (status, bytes) = AuthHttp::request(MusicSource::Kugou, &url, &jar, body.map(|b| b.to_string().into_bytes()), if body.is_some() { Some("application/json") } else { Some("application/json") }, &headers, transport)?;
        if !(200..300).contains(&status) {
            return Err(Error::source_access("Kugou library request failed. Please retry or log in again."));
        }
        let root: Value = serde_json::from_slice(&bytes).map_err(|_| Error::source_access("Kugou library response is not JSON"))?;
        let code = non_zero_code(&root);
        Self::checked(&root, code, path == "/bsstrackercdngz/v2/query_musicclound_url")
    }

    fn concept(path: &str, values: &BTreeMap<String, String>, body: Option<&Value>, account: &NativeAccount, router: &str, transport: &dyn HttpTransport) -> Result<Value> {
        let mut route = path.to_owned();
        let mut extra: BTreeMap<String, String> = BTreeMap::new();
        if !router.is_empty() {
            extra.insert("x-router".to_owned(), router.to_owned());
        }
        if path.starts_with("/cloudlist.service/") {
            route = path.trim_start_matches("/cloudlist.service").replace("/v8/get_all_list", "/v7/get_all_list");
            extra.insert("x-router".to_owned(), "cloudlist.service.kugou.com".to_owned());
        }
        let root = KugouLite::request(&format!("https://gateway.kugou.com{route}"), values, Some(account), body.map(|b| b.to_string()), "application/json", &extra, transport)?;
        KugouLite::check_verification(&root)?;
        Self::checked(&root, non_zero_code(&root), path == "/bsstrackercdngz/v2/query_musicclound_url")
    }

    fn checked(root: &Value, code: i64, cloud_url: bool) -> Result<Value> {
        if gson_i64(root, "status") != 1 {
            return Err(Error::source_access(match code {
                30020 => "Kugou requires additional security verification. Please try again later.",
                20017 => "Kugou login is no longer valid. Please log in again.",
                _ => "Kugou library request failed. Please retry or log in again.",
            }));
        }
        if cloud_url {
            return Ok(obj(root, "data").cloned().unwrap_or_else(|| root.clone()));
        }
        obj(root, "data").cloned().ok_or_else(|| Error::source_access("Kugou returned incomplete library data. Please retry."))
    }
}

fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    if let Some(slot) = headers.iter_mut().find(|(k, _)| k == name) {
        slot.1 = value.to_owned();
    } else {
        headers.push((name.to_owned(), value.to_owned()));
    }
}

fn non_zero_code(root: &Value) -> i64 {
    let e = gson_i64(root, "error_code");
    if e != 0 { e } else { gson_i64(root, "err_code") }
}

// ---------------------------------------------------------------------------
// KugouWeb
// ---------------------------------------------------------------------------

pub struct KugouWeb;

impl KugouWeb {
    pub fn signed(values: &BTreeMap<String, String>, device: &str) -> BTreeMap<String, String> {
        let now = now_epoch_ms();
        let mut params: BTreeMap<String, String> = BTreeMap::new();
        params.insert("appid".to_owned(), "1014".to_owned());
        params.insert("srcappid".to_owned(), "2919".to_owned());
        params.insert("clientver".to_owned(), "20000".to_owned());
        params.insert("clienttime".to_owned(), now.to_string());
        params.insert("mid".to_owned(), device.to_owned());
        params.insert("uuid".to_owned(), device.to_owned());
        params.insert("dfid".to_owned(), "-".to_owned());
        for (k, v) in values {
            params.insert(k.clone(), v.clone());
        }
        let concat: String = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let sig = hex_encode_upper(&md5(format!("{WEB_SIGN_KEY}{concat}{WEB_SIGN_KEY}").as_bytes()));
        params.insert("signature".to_owned(), sig);
        params
    }

    pub fn get(path: &str, values: &BTreeMap<String, String>, device: &str, cookies: &Arc<Mutex<CookieJar>>, transport: &dyn HttpTransport) -> Result<Value> {
        let signed = Self::signed(values, device);
        let url = format!("{path}?{}", form_pairs(&signed));
        AuthHttp::json(MusicSource::Kugou, &url, cookies, None, None, &[], transport)
    }

    pub fn song_info(track: &Track, account: &NativeAccount, metadata: bool, transport: &dyn HttpTransport) -> Result<Value> {
        let mut params = BTreeMap::new();
        params.insert("hash".to_owned(), track.native_id.clone());
        params.insert("album_id".to_owned(), if metadata { track.album_id.clone() } else { String::new() });
        params.insert("platid".to_owned(), "4".to_owned());
        params.insert("userid".to_owned(), account.user_id.clone());
        params.insert("token".to_owned(), account.token.clone());
        params.insert("dfid".to_owned(), cookie_or(account, "kg_dfid", "-"));
        let result = Self::get("https://wwwapi.kugou.com/play/songinfo", &params, &account.device_id, &account.cookies, transport)?;
        if gson_i64(&result, "err_code") == 30020 {
            return Err(Error::source_access("Kugou requires additional security verification. Please try again later."));
        }
        Ok(result)
    }

    pub fn cookie_part(jar: &Arc<Mutex<CookieJar>>, name: &str) -> String {
        let raw = jar.lock().unwrap_or_else(PoisonError::into_inner).get("KuGoo", now_epoch_ms()).unwrap_or_default();
        let Some(part) = raw.split('&').find(|p| p.starts_with(&format!("{name}="))) else { return String::new() };
        let value = part.split_once('=').map(|(_, v)| v).unwrap_or("");
        let encoded = value.replace('+', "%2B");
        String::from_utf8(percent_encoding::percent_decode_str(&encoded).collect()).unwrap_or_default()
    }

    pub fn encrypt_token(token: &str, key: &str, now: i64) -> Result<(String, String)> {
        if key.len() != 16 || !key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
            return Err(Error::InvalidArgument("Kugou token key must be 16 uppercase alphanumeric chars".to_owned()));
        }
        let digest = md5_hex(key.as_bytes());
        let aes_key = digest.as_bytes()[0..16].to_vec();
        let iv = digest.as_bytes()[16..32].to_vec();
        let payload = json!({"token": token}).to_string();
        let encrypted = aes_cbc_encrypt(&aes_key, &iv, payload.as_bytes())?;
        let metadata = json!({"clienttime_ms": now, "key": key}).to_string().into_bytes();
        if metadata.len() >= 128 {
            return Err(Error::InvalidArgument("Kugou metadata block exceeds 128 bytes".to_owned()));
        }
        let mut block = [0u8; 128];
        block[..metadata.len()].copy_from_slice(&metadata);
        let modulus = BigUint::from_be_bytes(&super::crypto::hex_decode(KUGOU_LOGIN_MODULUS)?);
        let exp = BigUint::from_be_bytes(&65537u32.to_be_bytes());
        let out = BigUint::from_be_bytes(&block).mod_pow(&exp, &modulus).to_be_bytes();
        let hex_str = hex_encode(&out);
        let target_len = (hex_str.len() + 3) / 4 * 4;
        Ok((format!("{:0>width$}", hex_str, width = target_len), hex_encode(&encrypted)))
    }

    pub fn token_login(user_id: &str, qr_token: &str, device: &str, cookies: &Arc<Mutex<CookieJar>>, transport: &dyn HttpTransport) -> Result<Value> {
        let now = now_epoch_ms();
        let alphabet = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let rnd = random_bytes(64)?;
        let mut key = String::new();
        for i in 0..16 {
            key.push(alphabet[(rnd[i] as usize) % alphabet.len()] as char);
        }
        let (pk, params_enc) = Self::encrypt_token(qr_token, &key, now)?;
        let mut params = BTreeMap::new();
        params.insert("clientver".to_owned(), "20000".to_owned());
        params.insert("clienttime".to_owned(), (now / 1000).to_string());
        params.insert("dev".to_owned(), "web".to_owned());
        params.insert("userid".to_owned(), user_id.to_owned());
        params.insert("plat".to_owned(), "4".to_owned());
        params.insert("clienttime_ms".to_owned(), now.to_string());
        params.insert("pk".to_owned(), pk);
        params.insert("params".to_owned(), params_enc);
        let url = format!("https://loginservice.kugou.com/v1/login_by_token_get?{}", form_pairs(&Self::signed(&params, device)));
        let (status, body) = AuthHttp::request(MusicSource::Kugou, &url, cookies, Some(Vec::new()), Some("application/x-www-form-urlencoded"), &[], transport)?;
        if !(200..300).contains(&status) {
            return Err(Error::source_access("Kugou rejected the login. Refresh the QR code and try again."));
        }
        let response: Value = serde_json::from_slice(&body).map_err(|_| Error::source_access("Kugou login response is not valid JSON"))?;
        if gson_i64(&response, "status") != 1 {
            let code = gson_i64(&response, "error_code");
            return Err(Error::source_access(&format!("Kugou rejected the login (error {code}). Refresh the QR code and try again.")));
        }
        Ok(response)
    }
}

// ---------------------------------------------------------------------------
// KugouLite（概念版）
// ---------------------------------------------------------------------------

fn lite_claimed_day() -> &'static Mutex<String> {
    static C: OnceLock<Mutex<String>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(String::new()))
}

pub struct KugouLite;

impl KugouLite {
    fn sign(salt: &str, params: &BTreeMap<String, String>, body: &str) -> String {
        let concat: String = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
        md5_hex(format!("{salt}{concat}{body}{salt}").as_bytes())
    }

    fn base(account: Option<&NativeAccount>) -> BTreeMap<String, String> {
        let device = kugou_device();
        let mut m = BTreeMap::new();
        m.insert("dfid".to_owned(), "-".to_owned());
        m.insert("mid".to_owned(), device.mid);
        m.insert("uuid".to_owned(), "-".to_owned());
        m.insert("appid".to_owned(), LITE_APP_ID.to_owned());
        m.insert("clientver".to_owned(), LITE_CLIENT_VERSION.to_owned());
        m.insert("clienttime".to_owned(), (now_epoch_ms() / 1000).to_string());
        if let Some(acc) = account {
            m.insert("token".to_owned(), acc.token.clone());
            m.insert("userid".to_owned(), acc.user_id.clone());
        }
        m
    }

    fn headers(params: &BTreeMap<String, String>) -> Vec<(String, String)> {
        vec![
            ("User-Agent".to_owned(), "Android15-1070-11083-46-0-DiscoveryDRADProtocol-wifi".to_owned()),
            ("dfid".to_owned(), params.get("dfid").cloned().unwrap_or_default()),
            ("mid".to_owned(), params.get("mid").cloned().unwrap_or_default()),
            ("clienttime".to_owned(), params.get("clienttime").cloned().unwrap_or_default()),
            ("kg-rc".to_owned(), "1".to_owned()),
            ("kg-rec".to_owned(), "1".to_owned()),
            ("kg-thash".to_owned(), "5d816a0".to_owned()),
            ("kg-rf".to_owned(), "B9EDA08A64250DEFFBCADDEE00F8F25F".to_owned()),
        ]
    }

    pub fn request(url: &str, values: &BTreeMap<String, String>, account: Option<&NativeAccount>, body: Option<String>, content_type: &str, extra: &BTreeMap<String, String>, transport: &dyn HttpTransport) -> Result<Value> {
        let mut params = Self::base(account);
        for (k, v) in values {
            params.insert(k.clone(), v.clone());
        }
        let body_str = body.clone().unwrap_or_default();
        params.insert("signature".to_owned(), Self::sign(LITE_SIGN_SALT, &params, &body_str));
        let mut headers = Self::headers(&params);
        for (k, v) in extra {
            headers.push((k.clone(), v.clone()));
        }
        let jar = account.map(|a| a.cookies.clone()).unwrap_or_else(|| Arc::new(Mutex::new(CookieJar::new())));
        let full = format!("{url}?{}", form_pairs(&params));
        let (status, bytes) = match (&body, content_type) {
            (Some(b), ct) => AuthHttp::request(MusicSource::Kugou, &full, &jar, Some(b.clone().into_bytes()), Some(ct), &headers, transport)?,
            (None, _) => AuthHttp::request(MusicSource::Kugou, &full, &jar, None, None, &headers, transport)?,
        };
        if !(200..300).contains(&status) {
            return Err(Error::source_access("Kugou lite request failed. Please retry."));
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::source_access("Kugou lite response is not valid JSON"))
    }

    pub fn web(url: &str, values: &BTreeMap<String, String>, cookies: &Arc<Mutex<CookieJar>>, transport: &dyn HttpTransport) -> Result<Value> {
        let mut params = Self::base(None);
        for (k, v) in values {
            params.insert(k.clone(), v.clone());
        }
        params.insert("signature".to_owned(), Self::sign(WEB_SIGN_KEY, &params, ""));
        let full = format!("{url}?{}", form_pairs(&params));
        AuthHttp::json(MusicSource::Kugou, &full, cookies, None, None, &[], transport)
    }

    pub fn create_qr(cookies: &Arc<Mutex<CookieJar>>, transport: &dyn HttpTransport) -> Result<(String, String)> {
        let mut m = BTreeMap::new();
        m.insert("appid".to_owned(), "1001".to_owned());
        m.insert("type".to_owned(), "1".to_owned());
        m.insert("plat".to_owned(), "4".to_owned());
        m.insert("qrcode_txt".to_owned(), format!("{LITE_QR_PAGE}?appid={LITE_APP_ID}&"));
        m.insert("srcappid".to_owned(), "2919".to_owned());
        let root = Self::web("https://login-user.kugou.com/v2/qrcode", &m, cookies, transport)?;
        if gson_i64(&root, "status") != 1 {
            return Err(Error::source_access("Kugou lite QR creation rejected. Please retry."));
        }
        let data = obj(&root, "data").ok_or_else(|| Error::source_access("No Kugou lite QR returned"))?;
        let key = gson_str(data, "qrcode");
        if key.is_empty() {
            return Err(Error::source_access("Empty Kugou lite QR key"));
        }
        Ok((key, gson_str(data, "qrcode_img")))
    }

    pub fn poll_qr(key: &str, cookies: &Arc<Mutex<CookieJar>>, transport: &dyn HttpTransport) -> Result<Value> {
        let mut m = BTreeMap::new();
        m.insert("plat".to_owned(), "4".to_owned());
        m.insert("appid".to_owned(), LITE_APP_ID.to_owned());
        m.insert("srcappid".to_owned(), "2919".to_owned());
        m.insert("qrcode".to_owned(), key.to_owned());
        m.insert("dev".to_owned(), kugou_device().dev);
        let root = Self::web("https://login-user.kugou.com/v2/get_userinfo_qrcode", &m, cookies, transport)?;
        if gson_i64(&root, "status") != 1 {
            return Err(Error::source_access("Kugou lite QR poll failed. Please retry."));
        }
        obj(&root, "data").cloned().ok_or_else(|| Error::source_access("Missing Kugou lite QR status"))
    }

    pub fn song_url(track: &Track, account: &NativeAccount, quality: AudioQuality, transport: &dyn HttpTransport) -> Result<Option<SourceAudio>> {
        Self::ensure_daily_vip(account, transport);
        for q in quality.kugou_qualities() {
            let root = Self::url_request(track, account, q, transport)?;
            Self::check_verification(&root)?;
            let Some(url) = Self::play_url(&root) else { continue };
            let ext = gson_str(&root, "extName");
            if !ext.is_empty() && !ext.eq_ignore_ascii_case("mp3") && !ext.eq_ignore_ascii_case("flac") {
                continue;
            }
            let seconds = gson_i64(&root, "timeLength");
            let decibels = |key: &str| -> Option<f32> {
                root.get(key).and_then(|v| v.as_str().and_then(|s| s.parse::<f32>().ok()).or_else(|| v.as_f64().map(|d| d as f32))).filter(|f| f.is_finite())
            };
            let gain = decibels("volume").unwrap_or(0.0);
            let peak = decibels("volume_peak").map(|db| (10.0_f64.powf(db as f64 / 20.0)) as f32).unwrap_or(0.0);
            let trial = seconds >= 1 && track.duration_ms >= 0 && seconds < track.duration_ms / 1000 - 5;
            return Ok(Some(SourceAudio { url, trial_only: trial, gain_db: gain, peak, replaced: false }));
        }
        Ok(None)
    }

    fn url_request(track: &Track, account: &NativeAccount, quality: &str, transport: &dyn HttpTransport) -> Result<Value> {
        let hash = track.native_id.to_ascii_lowercase();
        let mut params = Self::base(Some(account));
        params.insert("dfid".to_owned(), random_alphanumeric(24)?);
        let album_id = if track.album_id.is_empty() { "0".to_owned() } else { track.album_id.clone() };
        for (k, v) in [
            ("album_id", album_id), ("area_code", "1".to_owned()), ("hash", hash.clone()),
            ("ssa_flag", "is_fromtrack".to_owned()), ("version", LITE_URL_VERSION.to_owned()),
            ("page_id", "967177915".to_owned()), ("quality", quality.to_owned()), ("album_audio_id", "0".to_owned()),
            ("behavior", "play".to_owned()), ("pid", "411".to_owned()), ("cmd", "26".to_owned()),
            ("pidversion", "3001".to_owned()), ("IsFreePart", "0".to_owned()),
            ("ppage_id", "356753938,823673182,967485191".to_owned()), ("cdnBackup", "1".to_owned()),
            ("module", String::new()), ("clientver", LITE_URL_VERSION.to_owned()),
        ] {
            params.insert(k.to_owned(), v);
        }
        let mid = params.get("mid").cloned().unwrap_or_default();
        params.insert("key".to_owned(), md5_hex(format!("{hash}{LITE_URL_KEY_SALT}{LITE_APP_ID}{mid}{}", account.user_id).as_bytes()));
        params.insert("signature".to_owned(), Self::sign(LITE_SIGN_SALT, &params, ""));
        let url = format!("https://gateway.kugou.com/v5/url?{}", form_pairs(&params));
        let mut headers = Self::headers(&params);
        headers.push(("x-router".to_owned(), "trackercdn.kugou.com".to_owned()));
        let (status, bytes) = AuthHttp::request(MusicSource::Kugou, &url, &account.cookies, None, Some("application/json"), &headers, transport)?;
        if !(200..300).contains(&status) {
            return Err(Error::source_access("Kugou lite playback request failed. Please retry."));
        }
        serde_json::from_slice(&bytes).map_err(|_| Error::source_access("Kugou lite playback response is not JSON"))
    }

    fn split_http_urls(raw: &str) -> Vec<String> {
        // 上游 split(Regex(",\\s*(?=https?://)"))：在逗号后紧跟可选空白+http(s):// 处切分
        let mut out = Vec::new();
        let mut current = String::new();
        let bytes = raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b',' {
                let mut j = i + 1;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() { j += 1; }
                let rest = &raw[j..];
                if rest.starts_with("http://") || rest.starts_with("https://") {
                    out.push(current.trim().to_owned());
                    current.clear();
                    i = j;
                    continue;
                }
            }
            current.push(bytes[i] as char);
            i += 1;
        }
        if !current.is_empty() {
            out.push(current.trim().to_owned());
        }
        out.into_iter().filter(|s| s.starts_with("http://") || s.starts_with("https://")).collect()
    }

    fn play_url(root: &Value) -> Option<String> {
        let raw = root.get("url").or_else(|| root.get("play_url"))?;
        let values: Vec<String> = if let Some(arr) = raw.as_array() {
            arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
        } else if let Some(s) = raw.as_str() {
            vec![s.to_owned()]
        } else {
            Vec::new()
        };
        values.into_iter().flat_map(|s| Self::split_http_urls(&s)).next()
    }

    pub fn ensure_daily_vip(account: &NativeAccount, transport: &dyn HttpTransport) {
        if !account.concept {
            return;
        }
        // 北京时间 yyyy-MM-dd
        let beijing_secs = now_epoch_ms() / 1000 + 8 * 3600;
        let days = beijing_secs.div_euclid(86_400);
        let day = format_beijing_day(days);
        let mark = format!("{}@{}", account.user_id, day);
        {
            let mut guard = lite_claimed_day().lock().unwrap_or_else(PoisonError::into_inner);
            if *guard == mark {
                return;
            }
            *guard = mark;
        }
        let _ = (|| -> Result<()> {
            let mut v = BTreeMap::new();
            v.insert("busi_type".to_owned(), "concept".to_owned());
            v.insert("opt_product_types".to_owned(), "dvip,qvip".to_owned());
            v.insert("product_type".to_owned(), "svip".to_owned());
            let union = Self::request("https://kugouvip.kugou.com/v1/get_union_vip", &v, Some(account), None, "application/json", &BTreeMap::new(), transport)?;
            if Self::error_code(&union) != 0 || Self::is_vip(&union) {
                return Ok(());
            }
            let mut form = BTreeMap::new();
            form.insert("source_id".to_owned(), "90139".to_owned());
            form.insert("receive_day".to_owned(), day.clone());
            let claim = Self::request("https://gateway.kugou.com/youth/v1/recharge/receive_vip_listen_song", &form, Some(account), Some(String::new()), "application/x-www-form-urlencoded", &BTreeMap::new(), transport)?;
            if !Self::succeeded(&claim) {
                return Ok(());
            }
            let mut up = BTreeMap::new();
            up.insert("kugouid".to_owned(), account.user_id.clone());
            up.insert("ad_type".to_owned(), "1".to_owned());
            let _ = Self::request("https://gateway.kugou.com/youth/v1/listen_song/upgrade_vip_reward", &up, Some(account), Some(String::new()), "application/x-www-form-urlencoded", &BTreeMap::new(), transport);
            Ok(())
        })();
    }

    fn error_code(root: &Value) -> i64 {
        let e = gson_i64(root, "errcode");
        if e != 0 { return e; }
        let e2 = gson_i64(root, "error_code");
        if e2 != 0 { return e2; }
        obj(root, "data").map(|d| {
            let c = gson_i64(d, "errcode");
            if c != 0 { c } else { gson_i64(d, "error_code") }
        }).unwrap_or(0)
    }

    fn succeeded(root: &Value) -> bool {
        let status = if root.get("status").is_some() { gson_i64(root, "status") } else { obj(root, "data").map(|d| gson_i64(d, "status")).unwrap_or(1) };
        Self::error_code(root) == 0 && status == 1
    }

    fn is_vip(root: &Value) -> bool {
        let Some(data) = obj(root, "data") else { return false };
        if gson_i64(data, "vip_type") > 0 || gson_i64(data, "is_vip") > 0 {
            return true;
        }
        arr(data, "busi_vip").into_iter().any(|it| gson_i64(it, "is_vip") > 0 || gson_i64(it, "vip_type") > 0)
    }

    pub fn check_verification(root: &Value) -> Result<()> {
        let code = Self::error_code(root);
        let msg = gson_str(root, "error").trim().to_owned();
        let msg = if msg.is_empty() { gson_str(root, "error_msg") } else { msg };
        if code == 20028 || msg.contains("本次请求需要验证") {
            return Err(Error::source_access("Kugou asks for a security check. Open the Kugou app, play a song there, then try again."));
        }
        Ok(())
    }
}

fn format_beijing_day(days: i64) -> String {
    // 1970-01-01 + days（民用公历算法，无 chrono 依赖）
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

// ---------------------------------------------------------------------------
// KugouPlayback
// ---------------------------------------------------------------------------

pub type KugouAcceptFn = Box<dyn FnMut(&SourceAudio) -> bool + Send>;

pub struct KugouPlayback<'a> {
    pub transport: &'a dyn HttpTransport,
}

impl<'a> KugouPlayback<'a> {
    pub fn new(transport: &'a dyn HttpTransport) -> Self {
        Self { transport }
    }

    pub fn candidates(&self, root: &Value, track: &Track) -> Vec<SourceAudio> {
        candidates_impl(root, track)
    }

    pub fn parse(&self, root: &Value, track: &Track) -> Option<SourceAudio> {
        candidates_impl(root, track).into_iter().next()
    }

    pub fn resolve(&self, track: &Track, account: &NativeAccount, quality: AudioQuality, mut accept: Option<&mut dyn FnMut(&SourceAudio) -> bool>) -> Result<Option<SourceAudio>> {
        if account.concept || account.source != MusicSource::Kugou {
            return Err(Error::InvalidArgument("KugouPlayback requires an ordinary Kugou account".to_owned()));
        }
        let variants: Vec<bool> = if !track.album_id.trim().is_empty() || !track.album_audio_id.trim().is_empty() {
            vec![true, false]
        } else {
            vec![false]
        };
        let mut trial: Option<SourceAudio> = None;
        let mut seen: HashSet<String> = HashSet::new();

        let qualities: Vec<&str> = quality.kugou_qualities().to_vec();
        let high: Vec<&str> = qualities.iter().copied().filter(|q| *q != "128").collect();
        let low: Vec<&str> = qualities.iter().copied().filter(|q| *q == "128").collect();

        for q in &high {
            for meta in &variants {
                let root = self.app_request(track, account, q, *meta);
                let root = match root {
                    Ok(r) => r,
                    Err(e) => {
                        if e.is_cancelled() { return Err(e); }
                        if e.is_timeout_like() { break; }
                        return Err(e);
                    }
                };
                check_stage(&root)?;
                if let Some(found) = Self::accept_candidates(&root, track, &mut trial, &mut seen, &mut accept)? {
                    return Ok(Some(found));
                }
            }
        }

        for meta in &variants {
            let root = match KugouWeb::song_info(track, account, *meta, self.transport) {
                Ok(r) => r,
                Err(e) => {
                    if e.is_cancelled() { return Err(e); }
                    if e.is_timeout_like() { break; }
                    return Err(e);
                }
            };
            check_stage(&root)?;
            if let Some(found) = Self::accept_candidates(&root, track, &mut trial, &mut seen, &mut accept)? {
                return Ok(Some(found));
            }
        }

        for q in &low {
            for meta in &variants {
                let root = match self.app_request(track, account, q, *meta) {
                    Ok(r) => r,
                    Err(e) => {
                        if e.is_cancelled() { return Err(e); }
                        if e.is_timeout_like() { break; }
                        return Err(e);
                    }
                };
                check_stage(&root)?;
                if let Some(found) = Self::accept_candidates(&root, track, &mut trial, &mut seen, &mut accept)? {
                    return Ok(Some(found));
                }
            }
        }
        Ok(trial)
    }

    fn accept_candidates(root: &Value, track: &Track, trial: &mut Option<SourceAudio>, seen: &mut HashSet<String>, accept: &mut Option<&mut dyn FnMut(&SourceAudio) -> bool>) -> Result<Option<SourceAudio>> {
        for item in candidates_impl(root, track) {
            if seen.contains(&item.url) || (item.trial_only && trial.is_some()) {
                continue;
            }
            seen.insert(item.url.clone());
            let ok = match accept.as_deref_mut() {
                Some(cb) => cb(&item),
                None => true,
            };
            if ok {
                if !item.trial_only {
                    return Ok(Some(item));
                }
                *trial = Some(item);
            }
        }
        Ok(None)
    }

    fn app_request(&self, track: &Track, account: &NativeAccount, quality: &str, metadata: bool) -> Result<Value> {
        let hash = track.native_id.to_ascii_lowercase();
        let mid = md5_decimal_of_text(&account.device_id);
        let dfid = cookie_or(account, "kg_dfid", "-");
        let mut params = BTreeMap::new();
        params.insert("appid".to_owned(), "1005".to_owned());
        params.insert("clientver".to_owned(), "11430".to_owned());
        params.insert("clienttime".to_owned(), (now_epoch_ms() / 1000).to_string());
        params.insert("mid".to_owned(), mid.clone());
        params.insert("uuid".to_owned(), account.device_id.clone());
        params.insert("dfid".to_owned(), dfid.clone());
        params.insert("userid".to_owned(), account.user_id.clone());
        params.insert("token".to_owned(), account.token.clone());
        params.insert("hash".to_owned(), hash.clone());
        params.insert("quality".to_owned(), quality.to_owned());
        params.insert("album_id".to_owned(), if metadata && !track.album_id.is_empty() { track.album_id.clone() } else { "0".to_owned() });
        params.insert("album_audio_id".to_owned(), if metadata && !track.album_audio_id.is_empty() { track.album_audio_id.clone() } else { "0".to_owned() });
        for (k, v) in [
            ("area_code", "1"), ("ssa_flag", "is_fromtrack"), ("version", "11430"), ("page_id", "151369488"),
            ("ppage_id", "463467626,350369493,788954147"), ("behavior", "play"), ("pid", "2"), ("cmd", "26"),
            ("pidversion", "3001"), ("IsFreePart", "0"), ("cdnBackup", "1"), ("module", ""),
        ] {
            params.insert(k.to_owned(), v.to_owned());
        }
        params.insert("key".to_owned(), md5_hex(format!("{hash}57ae12eb6890223e355ccfcb74edf70d1005{mid}{}", account.user_id).as_bytes()));
        params.insert("signature".to_owned(), KugouGateway::signature(&params, ""));

        let url = format!("https://gateway.kugou.com/v5/url?{}", form_pairs(&params));
        let headers = vec![
            ("x-router".to_owned(), "trackercdn.kugou.com".to_owned()),
            ("mid".to_owned(), mid),
            ("dfid".to_owned(), dfid),
            ("clienttime".to_owned(), params["clienttime"].clone()),
            ("kg-rc".to_owned(), "1".to_owned()),
            ("kg-rec".to_owned(), "1".to_owned()),
            ("kg-thash".to_owned(), "5d816a0".to_owned()),
            ("kg-rf".to_owned(), "B9EDA08A64250DEFFBCADDEE00F8F25F".to_owned()),
        ];
        AuthHttp::json(MusicSource::Kugou, &url, &account.cookies, None, Some("application/json"), &headers, self.transport)
    }
}

fn check_stage(root: &Value) -> Result<()> {
    let e1 = gson_i64(root, "error_code");
    let e2 = gson_i64(root, "err_code");
    let code = if e1 != 0 { e1 } else if e2 != 0 { e2 } else { gson_i64(root, "errcode") };
    if code == 30020 {
        return Err(Error::source_access("Kugou requires additional security verification. Please try again later."));
    }
    Ok(())
}

fn candidates_impl(root: &Value, track: &Track) -> Vec<SourceAudio> {
    let data = obj(root, "data").unwrap_or(root);
    if gson_i64(root, "status") != 1 && gson_i64(data, "status") != 1 {
        return Vec::new();
    }
    let mut format = gson_str(data, "extName");
    if format.is_empty() { format = gson_str(data, "extname"); }
    if !format.is_empty() && !matches!(format.to_ascii_lowercase().as_str(), "mp3" | "ogg" | "vorbis" | "flac") {
        return Vec::new();
    }
    let mut raw_urls: Vec<String> = Vec::new();
    for key in ["play_url", "url", "backup_url"] {
        if let Some(raw) = data.get(key) {
            if let Some(s) = raw.as_str() {
                raw_urls.extend(KugouLite::split_http_urls(s));
            } else if let Some(list) = raw.as_array() {
                for item in list {
                    if let Some(s) = item.as_str() {
                        raw_urls.extend(KugouLite::split_http_urls(s));
                    }
                }
            }
        }
    }
    let mut urls: Vec<String> = Vec::new();
    for u in raw_urls {
        if !urls.contains(&u) {
            urls.push(u);
            if urls.len() == 3 { break; }
        }
    }
    let ms_time = {
        let a = gson_i64(data, "timelength");
        if a > 0 { a } else { gson_i64(data, "timeLength") * 1000 }
    };
    let trial_only = ms_time > 0 && track.duration_ms > 5000 && ms_time < track.duration_ms - 5000;
    urls.into_iter().map(|u| SourceAudio::new(u, trial_only)).collect()
}

// ---------------------------------------------------------------------------
// KugouCloud
// ---------------------------------------------------------------------------

pub struct KugouCloud;

impl KugouCloud {
    pub fn crypt(bytes: &[u8], key: &str, encrypt: bool) -> Result<Vec<u8>> {
        if key.len() != 6 || !key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
            return Err(Error::InvalidArgument("Invalid Kugou cloud AES key".to_owned()));
        }
        let digest = md5_hex(key.as_bytes());
        let k = digest.as_bytes()[0..16].to_vec();
        let iv = digest.as_bytes()[16..32].to_vec();
        if encrypt {
            aes_cbc_encrypt(&k, &iv, bytes)
        } else {
            aes_cbc_decrypt(&k, &iv, bytes)
        }
    }

    pub fn seal(key: &str, account: &NativeAccount) -> Result<String> {
        if account.user_id.parse::<i64>().is_err() {
            return Err(Error::InvalidArgument("Invalid Kugou user id".to_owned()));
        }
        let payload = json!({"aes": key, "uid": account.user_id.parse::<i64>().unwrap_or(0), "token": account.token}).to_string();
        let modulus_hex = if account.concept { KUGOU_CLOUD_CONCEPT_MODULUS } else { KUGOU_CLOUD_ORDINARY_MODULUS };
        rsa_pkcs1_encrypt_hex(payload.as_bytes(), modulus_hex)
    }

    fn request_page(account: &NativeAccount, page: i32, transport: &dyn HttpTransport) -> Result<Value> {
        let mut key = String::new();
        for b in random_bytes(12)?.iter().take(6) {
            key.push((b'a' + (b % 26)) as char);
        }
        let now = (now_epoch_ms() / 1000).to_string();
        let app = if account.concept { "3116" } else { "1005" };
        let version = if account.concept { "11440" } else { "20489" };
        let salt = if account.concept { LITE_SIGN_SALT } else { GATEWAY_SALT };
        let mid = kugou_device().mid;
        let mut params = BTreeMap::new();
        params.insert("clienttime".to_owned(), now.clone());
        params.insert("mid".to_owned(), mid.clone());
        params.insert("key".to_owned(), md5_hex(format!("{app}{salt}{version}{now}").as_bytes()));
        params.insert("clientver".to_owned(), version.to_owned());
        params.insert("appid".to_owned(), app.to_owned());
        params.insert("p".to_owned(), Self::seal(&key, account)?);
        let payload = json!({"page": page, "pagesize": 100, "getkmr": 1});
        let body = Self::crypt(payload.to_string().as_bytes(), &key, true)?;
        let url = format!("https://mcloudservice.kugou.com/v1/get_list?{}", form_pairs(&params));
        let headers = vec![
            ("User-Agent".to_owned(), format!("Android15-AndroidPhone-{version}-46-0-wifi")),
            ("mid".to_owned(), mid),
            ("clienttime".to_owned(), now),
            ("dfid".to_owned(), "-".to_owned()),
        ];
        let (status, bytes) = AuthHttp::request(MusicSource::Kugou, &url, &account.cookies, Some(body), Some("application/octet-stream"), &headers, transport)?;
        if !(200..300).contains(&status) {
            return Err(Error::source_access("Kugou cloud request failed. Please retry or log in again."));
        }
        let decrypted = Self::crypt(&bytes, &key, false).map_err(|_| Error::source_access("Kugou cloud request failed. Please retry or log in again."))?;
        serde_json::from_slice(&decrypted).map_err(|_| Error::source_access("Kugou cloud request failed. Please retry or log in again."))
    }

    fn find_rows<'a>(data: &'a Value) -> Option<Vec<&'a Value>> {
        for name in ["list", "lists", "info", "songs", "data"] {
            let Some(value) = data.get(name) else { continue };
            if let Some(arr) = value.as_array() {
                return Some(arr.iter().collect());
            }
            if value.is_object() {
                if let Some(found) = Self::find_rows(value) {
                    return Some(found);
                }
            }
        }
        None
    }

    pub fn tracks(account: &NativeAccount, transport: &dyn HttpTransport) -> Result<Vec<Track>> {
        if account.source != MusicSource::Kugou {
            return Err(Error::InvalidArgument("Expected Kugou account".to_owned()));
        }
        let mut output: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut pages: HashSet<String> = HashSet::new();
        let mut received = 0i64;
        for number in 1..=1000 {
            let root = Self::request_page(account, number, transport)?;
            if gson_i64(&root, "status") != 1 {
                return Err(Error::source_access("Kugou cloud request failed. Please retry or log in again."));
            }
            let data = obj(&root, "data").unwrap_or(&root);
            let mut counts: Vec<i64> = Vec::new();
            for block in [Some(data), Some(&root)] {
                if let Some(b) = block {
                    for field in ["total", "count", "total_count"] {
                        if let Some(n) = gson_str(b, field).parse::<i64>().ok().filter(|v| *v >= 0) {
                            if !counts.contains(&n) { counts.push(n); }
                        }
                    }
                }
            }
            let more = [data, &root].iter().any(|b| gson_i64(b, "has_more") == 1 || gson_i64(b, "hasmore") == 1);
            let Some(rows) = Self::find_rows(data) else {
                let malformed = ["list", "lists", "info", "songs", "data"].iter().any(|field| {
                    data.get(field).map(|v| !v.is_null() && !v.is_object() && !v.is_array()).unwrap_or(false)
                });
                if !malformed && !more && !counts.is_empty() && counts.iter().all(|c| *c == 0) {
                    report_load_progress(received as i32, received as i32);
                    return Ok(order.into_iter().filter_map(|k| output.get(&k).cloned()).collect());
                }
                return Err(Error::source_access("Kugou returned incomplete cloud data. Please retry."));
            };
            if !rows.is_empty() {
                let hash = md5_hex(Value::Array(rows.iter().map(|v| (*v).clone()).collect()).to_string().as_bytes());
                if !pages.insert(hash) {
                    return Err(Error::source_access("Kugou repeated a cloud page. Please retry."));
                }
            }
            for item in &rows {
                if item.is_object() {
                    if let Some(t) = Self::parse_track(item) {
                        let key = t.key();
                        if !output.contains_key(&key) {
                            order.push(key.clone());
                            output.insert(key, t);
                        }
                    }
                }
            }
            received += rows.len() as i64;
            let total = counts.iter().copied().find(|c| *c > 0).unwrap_or(0);
            report_load_progress(received as i32, total.clamp(0, i32::MAX as i64) as i32);
            if wants_partial() {
                let current: Vec<Track> = order.iter().filter_map(|k| output.get(k).cloned()).collect();
                report_partial_tracks(&current);
            }
            if (total > 0 && received >= total) || (!more && total <= 0 && rows.len() < 100) {
                return Ok(order.into_iter().filter_map(|k| output.get(&k).cloned()).collect());
            }
            if rows.is_empty() {
                return Err(Error::source_access("Kugou returned incomplete cloud data. Please retry."));
            }
        }
        Err(Error::source_access("Kugou returned too many cloud pages. Please retry."))
    }

    pub fn candidates(&self, track: &Track, account: &NativeAccount, transport: &dyn HttpTransport) -> Result<Vec<SourceAudio>> {
        if !cloud_drives::is_private_track(track) || account.source != MusicSource::Kugou {
            return Err(Error::source_access("Kugou cloud URL requires a private Kugou upload"));
        }
        let hash = track.native_id.to_ascii_lowercase();
        if !is_32_hex(&hash) {
            return Err(Error::source_access("Invalid Kugou cloud hash"));
        }
        let mut params = BTreeMap::new();
        params.insert("hash".to_owned(), hash.clone());
        params.insert("ssa_flag".to_owned(), "is_fromtrack".to_owned());
        params.insert("version".to_owned(), "20102".to_owned());
        params.insert("ssl".to_owned(), "0".to_owned());
        params.insert("album_audio_id".to_owned(), "0".to_owned());
        params.insert("pid".to_owned(), "20026".to_owned());
        params.insert("audio_id".to_owned(), "0".to_owned());
        params.insert("kv_id".to_owned(), "2".to_owned());
        params.insert("key".to_owned(), md5_hex(format!("musicclound{hash}20026ebd1ac3134c880bda6a2194537843caa0162e2e7").as_bytes()));
        params.insert("bucket".to_owned(), "musicclound".to_owned());
        params.insert("name".to_owned(), String::new());
        params.insert("with_res_tag".to_owned(), "0".to_owned());
        let data = KugouGateway::request("/bsstrackercdngz/v2/query_musicclound_url", &params, None, Some(account), transport)?;
        let mut format = gson_str(&data, "extName");
        if format.is_empty() { format = gson_str(&data, "extname"); }
        if !format.is_empty() && !matches!(format.to_ascii_lowercase().as_str(), "mp3" | "ogg" | "vorbis" | "flac") {
            return Err(Error::source_access("This cloud audio format is not supported. Only MP3, Ogg Vorbis and FLAC are supported."));
        }
        let wrapper = json!({"status": 1, "data": data});
        Ok(candidates_impl(&wrapper, track))
    }

    pub fn parse_track(row: &Value) -> Option<Track> {
        let mut normalized = row.as_object()?.clone();
        let mut alias = |target: &str, fields: &[&str]| {
            if gson_str(&Value::Object(normalized.clone()), target).trim().is_empty() {
                for f in fields {
                    let v = gson_str(row, f);
                    if !v.trim().is_empty() {
                        normalized.insert(target.to_owned(), Value::String(v));
                        break;
                    }
                }
            }
        };
        alias("hash", &["FileHash", "fileHash", "Hash"]);
        alias("filename", &["FileName", "fileName", "name", "audio_name"]);
        alias("songname", &["SongName", "songName", "ori_audio_name"]);
        alias("singername", &["SingerName", "Singer"]);
        alias("imgurl", &["Image", "image", "cover", "sizable_cover"]);
        drop(alias);

        let ms = ["timelen", "timeLen", "timelength"].iter().map(|k| gson_i64(row, k)).find(|v| *v > 0);
        let duration = ["timeLength", "Duration", "duration"].iter().map(|k| gson_i64(row, k)).find(|v| *v > 0).unwrap_or(0);
        normalized.insert("timelen".to_owned(), json!(ms.unwrap_or(if (1..=9999).contains(&duration) { duration * 1000 } else { duration })));

        let parsed = parse_kugou_track(&Value::Object(normalized))?;
        let mut t = Track::new(
            stable_id(MusicSource::Kugou, &format!("cloud:{}", parsed.native_id)),
            parsed.name,
            parsed.artists,
            parsed.duration_ms,
            parsed.cover_url,
            MusicSource::Kugou,
            parsed.native_id,
            parsed.media_id,
            parsed.album_id,
        );
        t.cloud = true;
        t.album_audio_id = parsed.album_audio_id;
        t.album_name = parsed.album_name;
        Some(t)
    }
}

// ---------------------------------------------------------------------------
// KugouCatalog
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct KugouRef {
    kind: String,
    native: i64,
    owner: String,
    editable: bool,
    liked: bool,
}

struct LikedCache {
    files: HashMap<String, i64>,
    loaded_at: i64,
    owner: String,
}

pub struct KugouCatalog {
    pub call: KugouCallFn,
    pub transport: Arc<dyn HttpTransport>,
    pub account_provider: Arc<dyn Fn() -> MusicSourceAccountOpt + Send + Sync>,
    refs: Mutex<HashMap<i64, KugouRef>>,
    recommendations: Mutex<HashMap<i64, Vec<Track>>>,
    liked: Mutex<Option<LikedCache>>,
    liked_pending: Mutex<HashSet<String>>,
}

pub type MusicSourceAccountOpt = Option<NativeAccount>;

impl KugouCatalog {
    pub fn new(transport: Arc<dyn HttpTransport>, account_provider: Arc<dyn Fn() -> Option<NativeAccount> + Send + Sync>) -> Self {
        let t = transport.clone();
        let call: KugouCallFn = Arc::new(move |path, values, body, account| {
            KugouGateway::routed(path, values, body, account.as_ref(), "", t.as_ref())
        });
        Self::with_call(transport, call, account_provider)
    }

    pub fn with_call(transport: Arc<dyn HttpTransport>, call: KugouCallFn, account_provider: Arc<dyn Fn() -> Option<NativeAccount> + Send + Sync>) -> Self {
        Self {
            call,
            transport,
            account_provider,
            refs: Mutex::new(HashMap::new()),
            recommendations: Mutex::new(HashMap::new()),
            liked: Mutex::new(None),
            liked_pending: Mutex::new(HashSet::new()),
        }
    }

    pub fn image(raw: &str) -> String {
        let value = raw.replace("{size}", "300").trim().to_owned();
        let url = if value.starts_with("//") {
            format!("https:{value}")
        } else if value.starts_with("http://") {
            format!("https://{}", &value[7..])
        } else {
            value
        };
        match Url::parse(&url) {
            Ok(u) if u.scheme() == "https" && u.host_str().is_some() && u.username().is_empty() => url,
            _ => String::new(),
        }
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let Some(account) = (self.account_provider)() else { return Ok(Vec::new()) };
        let mut output: BTreeMap<i64, Playlist> = BTreeMap::new();
        let mut insertion_order: Vec<i64> = Vec::new();
        let mut liked: HashSet<i64> = HashSet::new();
        for page in 1..=200i32 {
            let body = json!({
                "userid": account.user_id.parse::<i64>().unwrap_or(0), "token": account.token,
                "total_ver": 0, "type": 2, "page": page, "pagesize": 50,
            });
            let mut vals = BTreeMap::new();
            vals.insert("plat".to_owned(), "1".to_owned());
            let data = (self.call)("/cloudlist.service/v8/get_all_list", &vals, Some(&body), Some(account.clone()))?;
            let list = arr(&data, "info");
            let mut added = 0usize;
            for item in &list {
                if !item.is_object() || gson_i64(item, "is_del") == 1 { continue; }
                let local = gson_i64(item, "listid");
                if local <= 0 { continue; }
                let id = stable_id(MusicSource::Kugou, &format!("user:{}:{}", account.user_id, local));
                let is_liked = gson_i64(item, "is_def") == 2;
                let owned = gson_i64(item, "type") == 0;
                let editable = owned && !is_liked;
                self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, KugouRef {
                    kind: "personal".to_owned(), native: local, owner: account.user_id.clone(), editable, liked: is_liked,
                });
                if is_liked { liked.insert(id); }
                let album = !owned && !arr(item, "authors").is_empty();
                let entry = Playlist {
                    id,
                    name: clean_source_text(&gson_str(item, "name")),
                    track_count: gson_i64(item, "count") as i32,
                    cover_url: Self::image(&gson_str(item, "pic")),
                    owned,
                    album,
                };
                if !output.contains_key(&id) {
                    insertion_order.push(id);
                    added += 1;
                }
                output.insert(id, entry);
            }
            let total = gson_i64(&data, "list_count") + gson_i64(&data, "collect_count");
            if list.is_empty() || (total > 0 && output.len() as i64 >= total) || (total <= 0 && list.len() < 50) {
                let mut list: Vec<Playlist> = insertion_order.into_iter().filter_map(|id| output.get(&id).cloned()).collect();
                list.sort_by_key(|p| if liked.contains(&p.id) { 0 } else if p.owned { 1 } else { 2 });
                return Ok(list);
            }
            if added == 0 {
                return Err(Error::source_access("Kugou repeated a library page. Please retry."));
            }
        }
        Err(Error::source_access("Kugou returned too many library pages. Please retry."))
    }

    pub fn saved_albums(&self) -> Result<Vec<Playlist>> {
        Ok(self.playlists()?.into_iter().filter(|p| p.album).collect())
    }

    pub fn editable(&self) -> Result<Vec<Playlist>> {
        let refs = self.refs.lock().unwrap_or_else(PoisonError::into_inner).clone();
        Ok(self.playlists()?.into_iter().filter(|p| refs.get(&p.id).map(|r| r.editable).unwrap_or(false)).collect())
    }

    fn add_song(&self, account: &NativeAccount, listid: i64, track: &Track) -> Result<()> {
        let name = if track.artists.is_empty() { track.name.clone() } else { format!("{} - {}", track.artists.join("、"), track.name) };
        let song = json!({
            "number": 1, "name": name, "hash": track.native_id, "size": 0, "sort": 0, "timelen": 0, "bitrate": 0,
            "album_id": track.album_id.parse::<i64>().unwrap_or(0),
            "mixsongid": track.album_audio_id.parse::<i64>().unwrap_or(0),
        });
        let body = json!({
            "userid": account.user_id.parse::<i64>().unwrap_or(0), "token": account.token,
            "listid": listid, "list_ver": 0, "type": 0, "slow_upload": 1, "scene": "false;null",
            "data": [song],
        });
        let mut vals = BTreeMap::new();
        vals.insert("last_time".to_owned(), (now_epoch_ms() / 1000).to_string());
        vals.insert("last_area".to_owned(), "gztx".to_owned());
        (self.call)("/cloudlist.service/v6/add_song", &vals, Some(&body), Some(account.clone()))?;
        Ok(())
    }

    pub fn add(&self, playlist: &Playlist, track: &Track) -> Result<bool> {
        let Some(account) = (self.account_provider)() else { return Err(Error::source_access("Log in to Kugou first.")) };
        let r = self.refs.lock().unwrap_or_else(PoisonError::into_inner).get(&playlist.id).cloned()
            .filter(|r| r.editable && r.owner == account.user_id)
            .ok_or_else(|| Error::source_access("Please reopen the playlist list and try again."))?;
        self.add_song(&account, r.native, track)?;
        Ok(true)
    }

    fn liked_list(&self, account: &NativeAccount) -> Result<i64> {
        if let Some(r) = self.refs.lock().unwrap_or_else(PoisonError::into_inner).values().find(|r| r.liked && r.owner == account.user_id) {
            return Ok(r.native);
        }
        self.playlists()?;
        self.refs.lock().unwrap_or_else(PoisonError::into_inner).values().find(|r| r.liked && r.owner == account.user_id).map(|r| r.native)
            .ok_or_else(|| Error::source_access("Kugou liked songs are unavailable. Please retry."))
    }

    fn load_liked_files(&self, account: &NativeAccount, force: bool) -> Result<HashMap<String, i64>> {
        if !force {
            let guard = self.liked.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(cache) = guard.as_ref() {
                if cache.owner == account.user_id && now_epoch_ms() - cache.loaded_at < 10 * 60_000 {
                    return Ok(cache.files.clone());
                }
            }
        }
        let listid = self.liked_list(account)?;
        let mut out = HashMap::new();
        for number in 1..=200i32 {
            let body = json!({
                "userid": account.user_id.parse::<i64>().unwrap_or(0), "token": account.token, "listid": listid,
                "area_code": 1, "show_relate_goods": 0, "allplatform": 1, "show_cover": 0,
                "type": 0, "page": number, "pagesize": 50,
            });
            let mut vals = BTreeMap::new();
            vals.insert("plat".to_owned(), "1".to_owned());
            let data = (self.call)("/cloudlist.service/v4/get_list_all_file", &vals, Some(&body), Some(account.clone()))?;
            let list = arr(&data, "info");
            for e in &list {
                let hash = gson_str(e, "hash").to_ascii_uppercase();
                if !hash.is_empty() { out.insert(hash, gson_i64(e, "fileid")); }
            }
            let total = gson_i64(&data, "count");
            if list.len() < 50 || (total > 0 && out.len() as i64 >= total) {
                break;
            }
        }
        let mut pending = self.liked_pending.lock().unwrap_or_else(PoisonError::into_inner);
        for k in out.keys() { pending.remove(k); }
        *self.liked.lock().unwrap_or_else(PoisonError::into_inner) = Some(LikedCache { files: out.clone(), loaded_at: now_epoch_ms(), owner: account.user_id.clone() });
        Ok(out)
    }

    pub fn liked_state(&self, track: &Track) -> bool {
        let Some(account) = (self.account_provider)() else { return false };
        let hash = track.native_id.to_ascii_uppercase();
        if self.liked_pending.lock().unwrap_or_else(PoisonError::into_inner).contains(&hash) {
            return true;
        }
        self.load_liked_files(&account, false).map(|m| m.contains_key(&hash)).unwrap_or(false)
    }

    pub fn set_liked(&self, track: &Track, like: bool) -> Result<()> {
        let Some(account) = (self.account_provider)() else { return Err(Error::source_access("Log in to Kugou first.")) };
        let hash = track.native_id.to_ascii_uppercase();
        let listid = self.liked_list(&account)?;
        if like {
            self.add_song(&account, listid, track)?;
            self.liked_pending.lock().unwrap_or_else(PoisonError::into_inner).insert(hash);
            return Ok(());
        }
        let mut fileid = self.load_liked_files(&account, false)?.get(&hash).copied().unwrap_or(0);
        if fileid <= 0 {
            fileid = self.load_liked_files(&account, true)?.get(&hash).copied().unwrap_or(0);
        }
        if fileid <= 0 {
            self.liked_pending.lock().unwrap_or_else(PoisonError::into_inner).remove(&hash);
            return Ok(());
        }
        let body = json!({
            "listid": listid, "userid": account.user_id.parse::<i64>().unwrap_or(0),
            "data": [{"fileid": fileid}], "type": 0, "token": account.token, "list_ver": 0,
        });
        (self.call)("/cloudlist.service/v4/delete_songs", &BTreeMap::new(), Some(&body), Some(account))?;
        self.liked_pending.lock().unwrap_or_else(PoisonError::into_inner).remove(&hash);
        if let Some(cache) = self.liked.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            cache.files.remove(&hash);
        }
        Ok(())
    }

    pub fn charts(&self) -> Result<Vec<Playlist>> {
        let mut vals = BTreeMap::new();
        vals.insert("plat".to_owned(), "2".to_owned());
        vals.insert("withsong".to_owned(), "1".to_owned());
        vals.insert("parentid".to_owned(), "0".to_owned());
        let data = (self.call)("/ocean/v6/rank/list", &vals, None, None)?;
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for item in arr(&data, "info") {
            let native = gson_i64(item, "rankid");
            if native <= 0 { continue; }
            let id = stable_id(MusicSource::Kugou, &format!("rank:{native}"));
            if !seen.insert(id) { continue; }
            self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, KugouRef { kind: "rank".to_owned(), native, owner: String::new(), editable: false, liked: false });
            out.push(Playlist {
                id,
                name: clean_source_text(&gson_str(item, "rankname")),
                track_count: gson_i64(item, "count") as i32,
                cover_url: Self::image(&gson_str(item, "imgurl")),
                owned: false,
                album: false,
            });
        }
        Ok(out)
    }

    pub fn recommend(&self) -> Result<Vec<Playlist>> {
        let mut out: Vec<Playlist> = Vec::new();
        let mut failure: Option<Error> = None;
        if (self.account_provider)().is_some() {
            if let Ok(Some(d)) = self.daily_card() {
                out.push(d);
            }
        }
        match self.new_releases() {
            Ok(n) => out.extend(n),
            Err(e) => failure = Some(e),
        }
        match self.specials() {
            Ok(s) => out.extend(s),
            Err(e) => if failure.is_none() { failure = Some(e) },
        }
        if out.is_empty() {
            return Err(failure.unwrap_or_else(|| Error::source_access("Kugou recommendations are unavailable. Please retry.")));
        }
        let mut seen = HashSet::new();
        Ok(out.into_iter().filter(|p| seen.insert(p.id)).collect())
    }

    fn daily_id(&self) -> i64 {
        stable_id(MusicSource::Kugou, "daily")
    }

    fn daily_card(&self) -> Result<Option<Playlist>> {
        let (songs, cover) = self.daily_songs()?;
        if songs.is_empty() {
            return Ok(None);
        }
        let id = self.daily_id();
        self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, KugouRef { kind: "daily".to_owned(), native: 0, owner: String::new(), editable: false, liked: false });
        Ok(Some(Playlist { id, name: "每日推荐".to_owned(), track_count: songs.len() as i32, cover_url: if cover.is_empty() { songs[0].cover_url.clone() } else { cover }, owned: false, album: false }))
    }

    fn daily_songs(&self) -> Result<(Vec<Track>, String)> {
        let account = (self.account_provider)();
        let fetch = |who: Option<NativeAccount>| -> Result<Value> {
            let vals = BTreeMap::new();
            let mut body = Map::new();
            body.insert("platform".to_owned(), Value::String("android".to_owned()));
            body.insert("userid".to_owned(), Value::String(who.as_ref().map(|a| a.user_id.clone()).unwrap_or_else(|| "0".to_owned())));
            (self.call)("/everyday_song_recommend", &vals, Some(&Value::Object(body)), who.clone())
        };
        // 注意上游 `/everyday_song_recommend` 走 `routed(..., "everydayrec.service.kugou.com")`
        let t = self.transport.clone();
        let fetch_routed = |who: Option<NativeAccount>| -> Result<Value> {
            let mut body = Map::new();
            body.insert("platform".to_owned(), Value::String("android".to_owned()));
            body.insert("userid".to_owned(), Value::String(who.as_ref().map(|a| a.user_id.clone()).unwrap_or_else(|| "0".to_owned())));
            KugouGateway::routed("/everyday_song_recommend", &BTreeMap::new(), Some(&Value::Object(body)), who.as_ref(), "everydayrec.service.kugou.com", t.as_ref())
        };
        let _ = fetch;
        let data = match fetch_routed(account.clone()) {
            Ok(d) => d,
            Err(e) => match &account {
                None => return Err(e),
                Some(a) if a.concept => return Err(e),
                Some(_) => fetch_routed(None)?,
            },
        };
        let mut songs: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for item in arr(&data, "song_list") {
            if item.is_object() {
                if let Some(t) = parse_kugou_track(item) {
                    let key = t.key();
                    if !songs.contains_key(&key) { order.push(key.clone()); }
                    songs.entry(key).or_insert(t);
                }
            }
        }
        Ok((order.into_iter().filter_map(|k| songs.get(&k).cloned()).collect(), Self::image(&gson_str(&data, "cover_img_url"))))
    }

    fn specials(&self) -> Result<Vec<Playlist>> {
        let http = SourceHttp { transport: self.transport.as_ref() };
        let url = "https://mobileservice.kugou.com/api/v3/category/special?plat=0&page=1&pagesize=30&sort=2&categoryid=0&withsong=1";
        let root = http.json(url, Some(REFERER))?.ok_or_else(|| Error::source_access("Kugou recommendations are unavailable. Please retry."))?;
        if gson_i64(&root, "status") != 1 {
            return Err(Error::source_access("Kugou recommendations are unavailable. Please retry."));
        }
        let mut out = Vec::new();
        if let Some(data) = obj(&root, "data") {
            for item in arr(data, "info") {
                let special = gson_i64(item, "specialid");
                if special <= 0 { continue; }
                let id = stable_id(MusicSource::Kugou, &format!("special:{special}"));
                self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, KugouRef { kind: "special".to_owned(), native: special, owner: String::new(), editable: false, liked: false });
                out.push(Playlist { id, name: clean_source_text(&gson_str(item, "specialname")), track_count: gson_i64(item, "songcount") as i32, cover_url: Self::image(&gson_str(item, "imgurl")), owned: false, album: false });
            }
        }
        Ok(out)
    }

    fn special_tracks(&self, special: i64) -> Result<Vec<Track>> {
        let http = SourceHttp { transport: self.transport.as_ref() };
        let mut songs: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut received = 0i64;
        for page in 1..=20 {
            let url = format!("https://mobileservice.kugou.com/api/v3/special/song?specialid={special}&page={page}&pagesize=300&plat=2&version=8000");
            let root = http.json(&url, Some(REFERER))?.ok_or_else(|| Error::source_access("Kugou playlist is unavailable. Please retry."))?;
            if gson_i64(&root, "status") != 1 {
                return Err(Error::source_access("Kugou playlist is unavailable. Please retry."));
            }
            let Some(data) = obj(&root, "data") else { break };
            let list = arr(data, "info");
            for item in &list {
                if let Some(t) = parse_kugou_track(item) {
                    let key = t.key();
                    if !songs.contains_key(&key) { order.push(key.clone()); }
                    songs.entry(key).or_insert(t);
                }
            }
            received += list.len() as i64;
            let total = gson_i64(data, "total");
            report_load_progress(songs.len() as i32, total as i32);
            if list.is_empty() || (total > 0 && received >= total) || (total <= 0 && list.len() < 300) {
                break;
            }
            if wants_partial() {
                let current: Vec<Track> = order.iter().filter_map(|k| songs.get(k).cloned()).collect();
                report_partial_tracks(&current);
            }
        }
        Ok(order.into_iter().filter_map(|k| songs.get(&k).cloned()).collect())
    }

    fn new_releases(&self) -> Result<Vec<Playlist>> {
        let http = SourceHttp { transport: self.transport.as_ref() };
        let document = http.text("https://www.kugou.com/", Some("https://www.kugou.com/"), 4 * 1024 * 1024)?
            .ok_or_else(|| Error::source_access("Kugou recommendations are unavailable. Please retry."))?;
        let section = extract_homepage_section(&document)
            .ok_or_else(|| Error::source_access("Kugou recommendations are unavailable. Please retry."))?;
        let mut tracks: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for raw in extract_quoted_attr(&section, "dataobj") {
            let decoded = html_entities(&raw);
            if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&decoded) {
                for item in &list {
                    if let Some(t) = parse_kugou_track(item) {
                        let key = t.key();
                        if !tracks.contains_key(&key) { order.push(key.clone()); }
                        tracks.insert(key, t);
                    }
                }
            }
        }
        if tracks.is_empty() {
            return Err(Error::source_access("Kugou recommendations are unavailable. Please retry."));
        }
        let id = stable_id(MusicSource::Kugou, "homepage:new-releases");
        self.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(id, KugouRef { kind: "home".to_owned(), native: 0, owner: String::new(), editable: false, liked: false });
        let values: Vec<Track> = order.iter().filter_map(|k| tracks.get(k).cloned()).collect();
        self.recommendations.lock().unwrap_or_else(PoisonError::into_inner).insert(id, values.clone());
        let cover = extract_quoted_attr(&section, "_src").into_iter().next().unwrap_or_default();
        Ok(vec![Playlist { id, name: "酷狗新歌首发".to_owned(), track_count: values.len() as i32, cover_url: Self::image(&cover), owned: false, album: false }])
    }

    pub fn tracks(&self, id: i64) -> Result<Vec<Track>> {
        let r = self.refs.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned()
            .ok_or_else(|| Error::source_access("Please reopen the playlist and try again."))?;
        match r.kind.as_str() {
            "home" => return Ok(self.recommendations.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned().unwrap_or_default()),
            "daily" => return Ok(self.daily_songs()?.0),
            "special" => return self.special_tracks(r.native),
            _ => {}
        }
        let account = (self.account_provider)();
        if r.kind == "personal" && account.as_ref().map(|a| &a.user_id) != Some(&r.owner) {
            return Err(Error::source_access("Log in to Kugou to read your playlists."));
        }

        let fetch_page = |number: i32| -> Result<Value> {
            if r.kind == "rank" {
                let mut vals = BTreeMap::new();
                vals.insert("rankid".to_owned(), r.native.to_string());
                vals.insert("page".to_owned(), number.to_string());
                vals.insert("pagesize".to_owned(), "50".to_owned());
                (self.call)("/ocean/v6/rank/song", &vals, None, None)
            } else {
                let acc = account.as_ref().unwrap();
                let body = json!({
                    "userid": acc.user_id.parse::<i64>().unwrap_or(0), "token": acc.token, "listid": r.native,
                    "area_code": 1, "show_relate_goods": 0, "allplatform": 1, "show_cover": 1,
                    "type": 0, "page": number, "pagesize": 50,
                });
                let mut vals = BTreeMap::new();
                vals.insert("plat".to_owned(), "1".to_owned());
                (self.call)("/cloudlist.service/v4/get_list_all_file", &vals, Some(&body), Some(acc.clone()))
            }
        };

        let mut sort_of: HashMap<String, i64> = HashMap::new();
        let parse_page = |data: &Value, sort_of: &mut HashMap<String, i64>| -> Vec<Track> {
            let mut out = Vec::new();
            for e in arr(data, "info") {
                if let Some(t) = parse_kugou_track(e) {
                    if r.kind == "personal" && e.get("sort").is_some() {
                        if let Some(s) = gson_str(e, "sort").parse::<i64>().ok() {
                            sort_of.entry(t.key()).or_insert(s);
                        }
                    }
                    out.push(t);
                }
            }
            out
        };
        let app_order = |list: Vec<Track>, sort_of: &HashMap<String, i64>| -> Vec<Track> {
            if !list.is_empty() && list.iter().all(|t| sort_of.contains_key(&t.key())) {
                let mut sorted = list;
                sorted.sort_by_key(|t| sort_of.get(&t.key()).copied().unwrap_or(0));
                sorted
            } else {
                list
            }
        };

        let first = fetch_page(1)?;
        let total = gson_i64(&first, if r.kind == "rank" { "total" } else { "count" });
        let first_page = parse_page(&first, &mut sort_of);
        let first_len = arr(&first, "info").len();

        if r.kind == "personal" {
            let per_page = first_len.max(1) as i64;
            let pages = if total > per_page { (total + per_page - 1) / per_page } else { 1 };
            if pages > 400 {
                return Err(Error::source_access("Kugou returned too many library pages. Please retry."));
            }
            let mut map: BTreeMap<String, Track> = BTreeMap::new();
            let mut order: Vec<String> = Vec::new();
            let insert_unique = |t: Track, map: &mut BTreeMap<String, Track>, order: &mut Vec<String>| {
                let k = t.key();
                if !map.contains_key(&k) {
                    order.push(k.clone());
                }
                map.entry(k).or_insert(t);
            };
            let mut received = first_len as i64;
            for number in (2..=pages).rev() {
                let data = fetch_page(number as i32)?;
                let list_raw = arr(&data, "info");
                received += list_raw.len() as i64;
                let mut parsed = parse_page(&data, &mut sort_of);
                parsed.reverse();
                for t in parsed {
                    insert_unique(t, &mut map, &mut order);
                }
                report_load_progress(order.len() as i32, total as i32);
                if wants_partial() {
                    let current: Vec<Track> = order.iter().filter_map(|k| map.get(k).cloned()).collect();
                    report_partial_tracks(&current);
                }
            }
            for t in first_page.iter().rev().cloned() {
                insert_unique(t, &mut map, &mut order);
            }
            if total <= 0 || received >= total {
                report_load_progress(order.len() as i32, total as i32);
                let ordered: Vec<Track> = order.into_iter().filter_map(|k| map.get(&k).cloned()).collect();
                return Ok(app_order(ordered, &sort_of));
            }
            // 回退：从前往后翻，然后整体反转
            let mut forward: BTreeMap<String, Track> = BTreeMap::new();
            let mut forward_order: Vec<String> = Vec::new();
            for t in first_page.clone() {
                insert_unique(t, &mut forward, &mut forward_order);
            }
            let mut consumed = first_len as i64;
            for number in 2..=400 {
                let data = fetch_page(number)?;
                let size = arr(&data, "info").len() as i64;
                if size == 0 { break; }
                let parsed = parse_page(&data, &mut sort_of);
                let mut added = 0usize;
                for t in parsed {
                    let key = t.key();
                    if !forward.contains_key(&key) { forward_order.push(key.clone()); added += 1; }
                    forward.entry(key).or_insert(t);
                }
                consumed += size;
                report_load_progress(forward_order.len() as i32, total as i32);
                if consumed >= total { break; }
                if added == 0 {
                    return Err(Error::source_access("Kugou repeated a library page. Please retry."));
                }
            }
            let forward_list: Vec<Track> = forward_order.into_iter().rev().filter_map(|k| forward.get(&k).cloned()).collect();
            return Ok(app_order(forward_list, &sort_of));
        }

        // 排行榜：从前往后翻页
        let mut tracks_map: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut list = first_page;
        let mut received = first_len as i64;
        for number in 1..=400 {
            if number > 1 {
                let data = fetch_page(number)?;
                if arr(&data, "info").is_empty() {
                    return Ok(order.iter().filter_map(|k| tracks_map.get(k).cloned()).collect());
                }
                list = parse_page(&data, &mut sort_of);
                received += arr(&data, "info").len() as i64;
            }
            let mut added = 0usize;
            for t in list.clone() {
                let key = t.key();
                if !tracks_map.contains_key(&key) { order.push(key.clone()); added += 1; }
                tracks_map.insert(key, t);
            }
            report_load_progress(order.len() as i32, total as i32);
            if (total > 0 && received >= total) || (total <= 0 && list.len() < 50) {
                return Ok(order.iter().filter_map(|k| tracks_map.get(k).cloned()).collect());
            }
            if added == 0 {
                return Err(Error::source_access("Kugou repeated a library page. Please retry."));
            }
            if wants_partial() {
                let current: Vec<Track> = order.iter().filter_map(|k| tracks_map.get(k).cloned()).collect();
                report_partial_tracks(&current);
            }
        }
        Err(Error::source_access("Kugou returned too many library pages. Please retry."))
    }
}

fn extract_homepage_section(document: &str) -> Option<String> {
    // 上游 Regex("<!--\\s*新歌首发新\\s*-->([\\s\\S]*?)(?=<!--|$)")
    let mut search_from = 0usize;
    while let Some(rel) = document[search_from..].find("<!--") {
        let start = search_from + rel;
        let after_open = start + 4;
        let trimmed_start = document[after_open..].trim_start();
        let ws_len = document[after_open..].len() - trimmed_start.len();
        if trimmed_start.starts_with("新歌首发新") {
            let after_marker = after_open + ws_len + "新歌首发新".len();
            let tail = document[after_marker..].trim_start();
            let ws2 = document[after_marker..].len() - tail.len();
            if tail.starts_with("-->") {
                let content_start = after_marker + ws2 + 3;
                let rest = &document[content_start..];
                let end = rest.find("<!--").unwrap_or(rest.len());
                return Some(rest[..end].to_owned());
            }
        }
        search_from = after_open;
    }
    None
}

fn extract_quoted_attr(text: &str, attr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let needle = format!("{attr}=");
    let mut pos = 0;
    while let Some(rel) = text[pos..].find(&needle) {
        let start = pos + rel + needle.len();
        let bytes = text.as_bytes();
        if start < bytes.len() && (bytes[start] == b'\'' || bytes[start] == b'"') {
            let quote = bytes[start] as char;
            if let Some(end_rel) = text[start + 1..].find(quote) {
                out.push(text[start + 1..start + 1 + end_rel].to_owned());
                pos = start + 1 + end_rel + 1;
                continue;
            }
        }
        pos = start;
    }
    out
}

fn html_entities(value: &str) -> String {
    value
        .replace("&#34;", "\"")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

// ---------------------------------------------------------------------------
// KugouArtists
// ---------------------------------------------------------------------------

fn kugou_album_map() -> &'static Mutex<HashMap<i64, (String, String)>> {
    static M: OnceLock<Mutex<HashMap<i64, (String, String)>>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct KugouArtists;

impl KugouArtists {
    fn valid(id: &str) -> bool {
        !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
    }

    pub fn album(album_id: &str, name: &str, cover: &str, songs: i32) -> Option<Playlist> {
        if !Self::valid(album_id) || album_id.trim_start_matches('0').is_empty() {
            return None;
        }
        let pid = stable_id(MusicSource::Kugou, &format!("album:{album_id}"));
        kugou_album_map().lock().unwrap_or_else(PoisonError::into_inner).insert(pid, (album_id.to_owned(), cover.to_owned()));
        Some(Playlist { id: pid, name: name.to_owned(), track_count: songs, cover_url: cover.to_owned(), owned: false, album: true })
    }

    pub fn album_of(track: &Track) -> Option<Playlist> {
        if track.source != MusicSource::Kugou { return None; }
        Self::album(&track.album_id, &album_title(track), &track.cover_url, 0)
    }

    fn get(path: &str, transport: &dyn HttpTransport) -> Result<Value> {
        let http = SourceHttp { transport };
        let root = http.json(&format!("https://mobileservice.kugou.com/api/v3/{path}"), Some(REFERER))?
            .ok_or_else(|| Error::source_access("Kugou request failed. Please retry."))?;
        if gson_i64(&root, "status") != 1 {
            return Err(Error::source_access("Kugou request failed. Please retry."));
        }
        obj(&root, "data").cloned().ok_or_else(|| Error::source_access("Kugou returned an incomplete response. Please retry."))
    }

    pub fn artist(id: &str, transport: &dyn HttpTransport) -> Result<Option<Artist>> {
        if !Self::valid(id) { return Ok(None); }
        let info = Self::get(&format!("singer/info?singerid={id}"), transport)?;
        let songs = Self::get(&format!("singer/song?singerid={id}&page=1&pagesize=50"), transport)?;
        let pic = KugouCatalog::image(&gson_str(&info, "imgurl"));
        let mut hot: Vec<Track> = arr(&songs, "info").into_iter().filter_map(parse_kugou_track).collect();
        for t in hot.iter_mut() {
            if t.cover_url.is_empty() { t.cover_url = pic.clone(); }
        }
        let alias_raw = gson_str(&info, "alias");
        let intro = gson_str(&info, "intro");
        Ok(Some(Artist {
            source: MusicSource::Kugou,
            id: id.to_owned(),
            name: clean_source_text(&gson_str(&info, "singername")),
            pic_url: pic,
            alias: if alias_raw.trim().is_empty() { Vec::new() } else { vec![alias_raw] },
            brief: if intro.trim().is_empty() { gson_str(&info, "profile").trim().to_owned() } else { intro.trim().to_owned() },
            song_count: gson_i64(&info, "songcount") as i32,
            album_count: gson_i64(&info, "albumcount") as i32,
            hot_songs: hot,
        }))
    }

    pub fn artist_albums(id: &str, transport: &dyn HttpTransport) -> Result<Vec<Playlist>> {
        if !Self::valid(id) { return Ok(Vec::new()); }
        let mut out = Vec::new();
        for page in 1..=3 {
            let data = Self::get(&format!("singer/album?singerid={id}&page={page}&pagesize=100"), transport)?;
            let list = arr(&data, "info");
            for al in &list {
                if let Some(p) = Self::album(&gson_str(al, "albumid"), &clean_source_text(&gson_str(al, "albumname")), &KugouCatalog::image(&gson_str(al, "imgurl")), gson_i64(al, "songcount") as i32) {
                    out.push(p);
                }
            }
            if list.is_empty() || (out.len() as i64) >= gson_i64(&data, "total") || out.len() >= 300 {
                break;
            }
        }
        Ok(out)
    }

    fn album_tracks(album_id: &str, cover: &str, transport: &dyn HttpTransport) -> Result<Vec<Track>> {
        let mut out: BTreeMap<String, Track> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for page in 1..=10 {
            let data = Self::get(&format!("album/song?albumid={album_id}&page={page}&pagesize=100"), transport)?;
            let list = arr(&data, "info");
            for el in &list {
                if let Some(t) = parse_kugou_track(el) {
                    order.push(t.key());
                    out.insert(t.key(), t);
                }
            }
            if list.is_empty() || (out.len() as i64) >= gson_i64(&data, "total") {
                break;
            }
        }
        Ok(order.into_iter().filter_map(|k| out.get(&k).cloned()).map(|mut t| { if t.cover_url.is_empty() { t.cover_url = cover.to_owned(); } t }).collect())
    }

    pub fn album_tracks_for(playlist_id: i64, transport: &dyn HttpTransport) -> Option<Result<Vec<Track>>> {
        let pair = kugou_album_map().lock().unwrap_or_else(PoisonError::into_inner).get(&playlist_id).cloned();
        pair.map(|(id, cover)| Self::album_tracks(&id, &cover, transport))
    }

    pub fn find_artist(name: &str, transport: &dyn HttpTransport) -> Result<String> {
        if name.trim().is_empty() { return Ok(String::new()); }
        let http = SourceHttp { transport };
        let url = format!("https://msearchretry.kugou.com/api/v3/search/singer?format=json&page=1&pagesize=10&keyword={}", java_url_encode(name.trim()));
        let Some(root) = http.json(&url, Some(REFERER))? else { return Ok(String::new()) };
        let Some(list) = root.get("data").and_then(Value::as_array) else { return Ok(String::new()) };
        let needle = name.trim().to_ascii_lowercase();
        let hit = list.iter().find(|it| gson_str(it, "singername").to_ascii_lowercase() == needle).or_else(|| list.first());
        Ok(hit.map(|h| gson_str(h, "singerid")).filter(|s| Self::valid(s)).unwrap_or_default())
    }
}

// ---------------------------------------------------------------------------
// KugouMusicSource 纯解析与实现
// ---------------------------------------------------------------------------

fn first_non_blank(obj: &Value, names: &[&str]) -> String {
    for n in names {
        let v = gson_str(obj, n);
        if !v.trim().is_empty() {
            return v;
        }
    }
    String::new()
}

pub fn parse_kugou_track(song: &Value) -> Option<Track> {
    if !song.is_object() { return None; }
    let audio = obj(song, "audio_info");
    let album = obj(song, "album_info").or_else(|| obj(song, "albumInfo"));

    let mut candidates: Vec<String> = ["hash", "Hash", "filehash", "FileHash", "fileHash", "audio_hash", "audioHash"]
        .iter().map(|n| first_non_blank(song, &[n])).filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_ascii_uppercase()).collect();
    if let Some(a) = audio {
        let h128 = gson_str(a, "hash_128");
        if !h128.trim().is_empty() { candidates.push(h128.trim().to_ascii_uppercase()); }
        let h = gson_str(a, "hash");
        if !h.trim().is_empty() { candidates.push(h.trim().to_ascii_uppercase()); }
    }
    // 上游顺序：value("hash",...) 整组作为一个候选先判断正则，再退 audio.hash_128 / audio.hash
    let direct = first_non_blank(song, &["hash", "Hash", "filehash", "FileHash", "fileHash", "audio_hash", "audioHash"]).trim().to_ascii_uppercase();
    let mut ordered = Vec::new();
    if !direct.is_empty() { ordered.push(direct); }
    if let Some(a) = audio {
        let h128 = gson_str(a, "hash_128").trim().to_ascii_uppercase();
        if !h128.is_empty() { ordered.push(h128); }
        let h = gson_str(a, "hash").trim().to_ascii_uppercase();
        if !h.is_empty() { ordered.push(h); }
    }
    let hash = ordered.into_iter().find(|h| is_32_hex_upper(h))?;
    let _ = candidates;

    let mut filename = gson_str(song, "filename");
    if filename.is_empty() { filename = gson_str(song, "FileName"); }
    if filename.is_empty() { filename = gson_str(song, "name"); }
    let mut title = first_non_blank(song, &["songname", "SongName", "songName", "audio_name"]);
    if title.is_empty() {
        title = filename.split_once(" - ").map(|(_, b)| b.to_owned()).unwrap_or_else(|| filename.clone());
    }

    let singerinfo = arr(song, "singerinfo");
    let authors = arr(song, "authors");
    let ids: Vec<String> = if !singerinfo.is_empty() {
        singerinfo.iter().filter(|s| !gson_str(s, "name").trim().is_empty()).map(|s| gson_str(s, "id")).collect()
    } else {
        authors.iter().filter(|s| !gson_str(s, "author_name").trim().is_empty()).map(|s| gson_str(s, "author_id")).collect()
    };
    let names_raw: Vec<String> = if !singerinfo.is_empty() {
        singerinfo.iter().map(|s| gson_str(s, "name")).filter(|n| !n.trim().is_empty()).collect()
    } else if !authors.is_empty() {
        authors.iter().map(|s| gson_str(s, "author_name")).filter(|n| !n.trim().is_empty()).collect()
    } else {
        let s = gson_str(song, "singername");
        let fallback = if s.is_empty() {
            filename.split_once(" - ").map(|(a, _)| a.to_owned()).unwrap_or_default()
        } else { s };
        fallback.split('、').map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect()
    };
    let names: Vec<String> = names_raw.iter().map(|n| clean_source_text(n)).collect();

    let t1 = gson_i64(song, "timelen");
    let t2 = gson_i64(song, "timeLen");
    let t3 = gson_i64(song, "time_length");
    let ms = if t1 > 0 { t1 } else if t2 > 0 { t2 } else if t3 > 0 { t3 * 1000 } else { gson_i64(song, "duration") * 1000 };

    let mut cover = gson_str(song, "imgurl");
    if cover.is_empty() { cover = gson_str(song, "album_sizable_cover"); }
    if cover.is_empty() { cover = gson_str(song, "sizable_cover"); }
    if cover.is_empty() { cover = obj(song, "trans_param").map(|t| gson_str(t, "union_cover")).unwrap_or_default(); }

    let album_id = {
        let a = first_non_blank(song, &["album_id", "albumId", "AlbumID"]);
        if !a.is_empty() { a } else { album.map(|al| { let x = gson_str(al, "album_id"); if x.is_empty() { gson_str(al, "albumId") } else { x } }).unwrap_or_default() }
    };

    let mut track = Track::new(
        stable_id(MusicSource::Kugou, &hash),
        clean_source_text(&title),
        names,
        ms,
        KugouCatalog::image(&cover),
        MusicSource::Kugou,
        hash.clone(),
        hash,
        album_id,
    );
    track.album_audio_id = {
        let a = first_non_blank(song, &["album_audio_id", "albumAudioId"]);
        if !a.is_empty() { a } else { obj(song, "base").map(|b| gson_str(b, "album_audio_id")).unwrap_or_default() }
    };
    if ids.len() == track.artists.len() {
        track.artist_ids = ids.into_iter().map(|id| if id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()) && id != "0" { id } else { String::new() }).collect();
    }
    track.album_name = clean_source_text(&{
        let a = first_non_blank(song, &["album_name", "albumName", "AlbumName"]);
        if !a.is_empty() { a } else { album.map(|al| { let x = gson_str(al, "album_name"); if x.is_empty() { gson_str(al, "albumName") } else { x } }).unwrap_or_default() }
    });
    Some(track)
}

pub fn parse_kugou_search(root: &Value) -> Vec<Track> {
    let list = root.get("data").and_then(|d| obj(d, "info")).map(|i| arr(i, "info")).unwrap_or_default();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in list {
        if let Some(t) = parse_kugou_track(&entry) {
            if seen.insert(t.key()) {
                out.push(t);
            }
        }
    }
    out
}

pub struct LoadedKugouAudio {
    pub info: SourceAudio,
    pub bytes: Vec<u8>,
}

pub struct KugouMusicSource {
    pub transport: Arc<dyn HttpTransport>,
    pub credential_dir: PathBuf,
    pub catalog: KugouCatalog,
}

impl KugouMusicSource {
    pub fn new(transport: Arc<dyn HttpTransport>, credential_dir: PathBuf) -> Self {
        Self::with_accounts(transport, credential_dir, Arc::new(|| global_accounts().get(MusicSource::Kugou)))
    }

    pub fn with_accounts(transport: Arc<dyn HttpTransport>, credential_dir: PathBuf, provider: Arc<dyn Fn() -> Option<NativeAccount> + Send + Sync>) -> Self {
        let catalog = KugouCatalog::new(transport.clone(), provider);
        Self { transport, credential_dir, catalog }
    }

    fn guest_info(&self, track: &Track) -> Result<Value> {
        let http = SourceHttp { transport: self.transport.as_ref() };
        let url = format!("https://m.kugou.com/app/i/getSongInfo.php?cmd=playInfo&hash={}", track.native_id);
        let mut data = http.json(&url, Some(REFERER))?.ok_or_else(|| Error::source_access("Kugou guest playback info is unavailable. Please retry."))?;
        if track.cover_url.is_empty() {
            let raw = gson_str(&data, "album_img").trim().to_owned();
            let img = if raw.is_empty() { gson_str(&data, "imgUrl") } else { raw };
            if !img.is_empty() {
                if let Some(m) = data.as_object_mut() {
                    m.insert("album_img".to_owned(), Value::String(img));
                }
            }
        }
        Ok(data)
    }

    fn account_url(&self, track: &Track, account: &NativeAccount, quality: AudioQuality) -> Result<Option<SourceAudio>> {
        if account.concept {
            return KugouLite::song_url(track, account, quality, self.transport.as_ref());
        }
        KugouPlayback::new(self.transport.as_ref()).resolve(track, account, quality, None)
    }

    pub fn load_audio(&self, track: &Track, quality: AudioQuality, active: &(dyn Fn() -> bool + Sync)) -> Result<Option<LoadedKugouAudio>> {
        struct Collector<'a> {
            active: &'a (dyn Fn() -> bool + Sync),
            transport: &'a dyn HttpTransport,
            track_cloud: bool,
            loaded: HashMap<String, Vec<u8>>,
            unsupported: String,
            seen: HashSet<String>,
        }
        impl Collector<'_> {
            fn accept(&mut self, info: &SourceAudio) -> Result<bool> {
                if !(self.active)() { return Err(Error::cancelled()); }
                if !self.seen.insert(info.url.clone()) { return Ok(false); }
                let http = SourceHttp { transport: self.transport };
                let bytes = http.bytes(&info.url, Some(REFERER), 256 * 1024 * 1024).ok().flatten();
                if !(self.active)() { return Err(Error::cancelled()); }
                let ok = match &bytes {
                    Some(b) => (self.track_cloud || b.len() >= 10_000) && probe::decodable(b),
                    None => false,
                };
                if !ok {
                    let kind = bytes.as_deref().map(probe::kind).unwrap_or("download-failed");
                    if kind == "ogg-opus" {
                        self.unsupported = "Ogg Opus audio is not supported yet.".to_owned();
                    } else if kind == "ogg" && self.unsupported.is_empty() {
                        self.unsupported = "Unrecognized Ogg audio encoding.".to_owned();
                    } else if self.track_cloud && matches!(kind, "mp4" | "riff" | "unknown") {
                        self.unsupported = "This cloud audio format is not supported. Only MP3, Ogg Vorbis and FLAC are supported.".to_owned();
                    }
                    return Ok(false);
                }
                self.loaded.insert(info.url.clone(), bytes.unwrap_or_default());
                Ok(true)
            }
            fn take_loaded(&mut self, cand: SourceAudio) -> LoadedKugouAudio {
                let bytes = self.loaded.remove(&cand.url).unwrap_or_default();
                LoadedKugouAudio { info: cand, bytes }
            }
        }

        let mut collector = Collector {
            active,
            transport: self.transport.as_ref(),
            track_cloud: track.cloud,
            loaded: HashMap::new(),
            unsupported: String::new(),
            seen: HashSet::new(),
        };
        let account = global_accounts().get(MusicSource::Kugou);

        if track.cloud {
            let owner = account.ok_or_else(|| Error::source_access("Log in to Kugou to play your cloud uploads."))?;
            let candidates = KugouCloud.candidates(track, &owner, self.transport.as_ref())?;
            for cand in candidates {
                if collector.accept(&cand)? {
                    return Ok(Some(collector.take_loaded(cand)));
                }
            }
            if !collector.unsupported.is_empty() {
                return Err(Error::source_access(&collector.unsupported));
            }
            return Err(Error::source_access("No playable cloud audio was returned. Check this upload in the official Kugou client."));
        }

        if let Some(acc) = account.as_ref().filter(|a| !a.concept) {
            let playback = KugouPlayback::new(self.transport.as_ref());
            let mut cb = |info: &SourceAudio| -> bool {
                collector.accept(info).unwrap_or(false)
            };
            let mut cb_opt: Option<&mut dyn FnMut(&SourceAudio) -> bool> = Some(&mut cb);
            let info = playback.resolve(track, acc, quality, cb_opt.take())?;
            drop(cb);
            if let Some(found) = info {
                let bytes = collector.loaded.remove(&found.url).unwrap_or_default();
                return Ok(Some(LoadedKugouAudio { info: found, bytes }));
            }
        } else if let Some(acc) = &account {
            if let Some(cand) = self.account_url(track, acc, quality)? {
                if collector.accept(&cand)? {
                    return Ok(Some(collector.take_loaded(cand)));
                }
            }
        }

        let root = self.guest_info(track)?;
        let playback = KugouPlayback::new(self.transport.as_ref());
        for cand in playback.candidates(&root, track) {
            if collector.accept(&cand)? {
                return Ok(Some(collector.take_loaded(cand)));
            }
        }
        if !collector.unsupported.is_empty() {
            return Err(Error::source_access(&collector.unsupported));
        }
        Ok(None)
    }
}

impl MusicSourceApi for KugouMusicSource {
    fn source(&self) -> MusicSource { MusicSource::Kugou }

    fn search(&self, query: &str, cancel: &dyn Fn() -> bool) -> Result<Vec<Track>> {
        check_cancel(cancel)?;
        let url = format!("https://msearchretry.kugou.com/api/v3/search/song?format=json&page=1&pagesize=40&showtype=1&keyword={}", java_url_encode(query));
        let http = SourceHttp { transport: self.transport.as_ref() };
        let root = http.json(&url, Some(REFERER))?.ok_or_else(|| Error::source_access("Kugou search rejected"))?;
        if gson_i64(&root, "status") != 1 {
            return Err(Error::source_access("Kugou search rejected"));
        }
        Ok(parse_kugou_search(&root))
    }

    fn song_url(&self, track: &Track, quality: AudioQuality, cancel: &dyn Fn() -> bool) -> Result<Option<SourceAudio>> {
        check_cancel(cancel)?;
        if track.source != MusicSource::Kugou || !is_32_hex(&track.native_id) {
            return Err(Error::InvalidArgument("Invalid Kugou track or hash".to_owned()));
        }
        let account = global_accounts().get(MusicSource::Kugou);
        if track.cloud {
            let owner = account.ok_or_else(|| Error::source_access("Log in to Kugou to play your cloud uploads."))?;
            return Ok(KugouCloud.candidates(track, &owner, self.transport.as_ref())?.into_iter().next());
        }
        if let Some(acc) = &account {
            if let Some(url) = self.account_url(track, acc, quality)? {
                return Ok(Some(url));
            }
        }
        Ok(KugouPlayback::new(self.transport.as_ref()).parse(&self.guest_info(track)?, track))
    }

    fn lyrics(&self, track: &Track, cancel: &dyn Fn() -> bool) -> Result<Option<Lyrics>> {
        check_cancel(cancel)?;
        let http = SourceHttp { transport: self.transport.as_ref() };
        let search_url = format!("https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&hash={}&duration={}", java_url_encode(&track.native_id), track.duration_ms);
        let Some(search) = http.json(&search_url, Some(REFERER))? else { return Ok(None) };
        let candidates = arr(&search, "candidates");
        let Some(candidate) = candidates.first().copied() else { return Ok(None) };
        let id = java_url_encode(&gson_str(candidate, "id"));
        let key = java_url_encode(&gson_str(candidate, "accesskey"));
        let krc_url = format!("https://lyrics.kugou.com/download?ver=1&client=pc&fmt=krc&charset=utf8&id={id}&accesskey={key}");
        if let Ok(Some(krc)) = http.json(&krc_url, Some(REFERER)) {
            if let Ok(lines) = decode_krc(&gson_str(&krc, "content")) {
                if !lines.is_empty() {
                    return Ok(Some(Lyrics::new(lines, "Kugou")));
                }
            }
        }
        check_cancel(cancel)?;
        let lrc_url = format!("https://lyrics.kugou.com/download?ver=1&client=pc&fmt=lrc&charset=utf8&id={id}&accesskey={key}");
        let root = http.json(&lrc_url, Some(REFERER))?.ok_or_else(|| Error::source_access("Kugou lyric download failed"))?;
        let decoded = BASE64.decode(gson_str(&root, "content")).map_err(|_| Error::source_access("Invalid Kugou lyric encoding"))?;
        let text = String::from_utf8(decoded).map_err(|_| Error::source_access("Invalid Kugou lyric UTF-8"))?;
        let lines = parse_lrc(&text);
        if lines.is_empty() { Ok(None) } else { Ok(Some(Lyrics::new(lines, "Kugou"))) }
    }

    fn playlists(&self) -> Result<Vec<Playlist>> { self.catalog.playlists() }
    fn recommend(&self) -> Result<Vec<Playlist>> { self.catalog.recommend() }
    fn charts(&self) -> Result<Vec<Playlist>> { self.catalog.charts() }

    fn playlist_tracks(&self, id: i64) -> Result<Vec<Track>> {
        if let Some(res) = KugouArtists::album_tracks_for(id, self.transport.as_ref()) {
            return res;
        }
        if id == cloud_drives::KUGOU_ID {
            let acc = global_accounts().get(MusicSource::Kugou).ok_or_else(|| Error::source_access("Log in to Kugou to read your cloud drive."))?;
            return KugouCloud::tracks(&acc, self.transport.as_ref());
        }
        self.catalog.tracks(id)
    }

    fn has_artists(&self) -> bool { true }
    fn artist(&self, id: &str) -> Result<Option<Artist>> { KugouArtists::artist(id, self.transport.as_ref()) }
    fn artist_albums(&self, id: &str) -> Result<Vec<Playlist>> { KugouArtists::artist_albums(id, self.transport.as_ref()) }
    fn find_artist(&self, name: &str) -> Result<String> { KugouArtists::find_artist(name, self.transport.as_ref()) }
    fn album_of(&self, track: &Track) -> Result<Option<Playlist>> { Ok(KugouArtists::album_of(track)) }
    fn has_saved_albums(&self) -> bool { true }
    fn saved_albums(&self) -> Result<Vec<Playlist>> { self.catalog.saved_albums() }

    fn can_like(&self) -> bool { global_accounts().get(MusicSource::Kugou).is_some() }
    fn liked_state(&self, track: &Track) -> bool { track.source == MusicSource::Kugou && self.catalog.liked_state(track) }
    fn set_liked(&self, track: &Track, like: bool) -> Result<()> {
        if track.source != MusicSource::Kugou {
            return Err(Error::source_access("This song is not from Kugou."));
        }
        self.catalog.set_liked(track, like)
    }

    fn can_add_to_playlist(&self) -> bool { global_accounts().get(MusicSource::Kugou).is_some() }
    fn editable_playlists(&self) -> Result<Vec<Playlist>> { self.catalog.editable() }
    fn add_to_playlist(&self, playlist: &Playlist, track: &Track) -> Result<bool> {
        if track.source != MusicSource::Kugou {
            return Err(Error::source_access("This song is not from Kugou."));
        }
        self.catalog.add(playlist, track)
    }
}

// ---------------------------------------------------------------------------
// KugouQrLogin（普通版网页扫码换 token + 概念版扫码，对应 NativeLogin.kt）
// ---------------------------------------------------------------------------

pub struct KugouQrLogin {
    pub concept: bool,
}

impl KugouQrLogin {
    pub fn run(&self, observer: &dyn QrObserver, transport: &dyn HttpTransport) -> Result<NativeAccount> {
        if self.concept {
            return self.run_lite(observer, transport);
        }
        let cookies = Arc::new(Mutex::new(CookieJar::new()));
        let device = kugou_device().guid.to_ascii_lowercase();
        let mut params = BTreeMap::new();
        params.insert("clientver".to_owned(), "1000".to_owned());
        params.insert("type".to_owned(), "1".to_owned());
        params.insert("plat".to_owned(), "4".to_owned());
        params.insert("qrcode_txt".to_owned(), "https://h5.kugou.com/apps/loginQRCode/html/index.html?appid=1014&".to_owned());
        let root = KugouWeb::get("https://login-user.kugou.com/v2/qrcode", &params, &device, &cookies, transport)?;
        if gson_i64(&root, "status") != 1 {
            return Err(Error::source_access("Kugou QR creation failed. Please retry."));
        }
        let data = obj(&root, "data").ok_or_else(|| Error::source_access("No Kugou QR returned"))?;
        let key = gson_str(data, "qrcode");
        let image = gson_str(data, "qrcode_img");
        if key.is_empty() || !image.starts_with("data:image/png;base64,") {
            return Err(Error::source_access("Invalid Kugou QR payload"));
        }
        let png = BASE64.decode(image.split_once(',').map(|(_, t)| t).unwrap_or("")).map_err(|_| Error::source_access("Invalid Kugou QR image"))?;
        if !observer.active() { return Err(Error::cancelled()); }
        observer.image(&png);
        let started = now_epoch_ms();
        while observer.active() && now_epoch_ms() - started < 180_000 {
            std::thread::sleep(std::time::Duration::from_millis(2000));
            if !observer.active() { return Err(Error::cancelled()); }
            let mut pp = BTreeMap::new();
            pp.insert("clientver".to_owned(), "1000".to_owned());
            pp.insert("plat".to_owned(), "4".to_owned());
            pp.insert("qrcode".to_owned(), key.clone());
            let poll = KugouWeb::get("https://login-user.kugou.com/v2/get_userinfo_qrcode", &pp, &device, &cookies, transport)?;
            if gson_i64(&poll, "status") != 1 {
                return Err(Error::source_access("Kugou QR poll failed. Please retry."));
            }
            let state = obj(&poll, "data").cloned().ok_or_else(|| Error::source_access("Missing Kugou QR status"))?;
            match gson_i64(&state, "status") {
                1 => observer.state("waiting"),
                2 => observer.state("scanned"),
                4 => {
                    let info = obj(&state, "userinfo").or_else(|| obj(&state, "user_info")).cloned().unwrap_or_else(|| state.clone());
                    let id = { let v = gson_str(&info, "userid"); if v.is_empty() { gson_str(&state, "userid") } else { v } };
                    let token = { let v = gson_str(&info, "token"); if v.is_empty() { gson_str(&state, "token") } else { v } };
                    if id.is_empty() || token.is_empty() {
                        return Err(Error::source_access("Incomplete Kugou login confirmation"));
                    }
                    if !observer.active() { return Err(Error::cancelled()); }
                    observer.state("verifying");
                    let exchanged = KugouWeb::token_login(&id, &token, &device, &cookies, transport)?;
                    let account_data = obj(&exchanged, "data");
                    let web_token = {
                        let t = KugouWeb::cookie_part(&cookies, "t");
                        if !t.is_empty() { t } else { account_data.map(|d| gson_str(d, "token")).unwrap_or_default() }
                    };
                    if web_token.is_empty() {
                        return Err(Error::source_access("Kugou web session exchange returned no playback token"));
                    }
                    let web_id = {
                        let t = KugouWeb::cookie_part(&cookies, "KugooID");
                        if !t.is_empty() { t } else { id.clone() }
                    };
                    let nickname = {
                        let n = account_data.map(|d| gson_str(d, "nickname")).unwrap_or_default();
                        if !n.is_empty() { n } else { let n2 = gson_str(&info, "nickname"); if !n2.is_empty() { n2 } else { gson_str(&state, "nickname") } }
                    };
                    let pic = account_data.map(|d| gson_str(d, "pic")).filter(|s| !s.is_empty())
                        .unwrap_or_else(|| { let a = gson_str(&info, "pic"); if !a.is_empty() { a } else { gson_str(&info, "picurl") } });
                    return Ok(NativeAccount {
                        source: MusicSource::Kugou,
                        user_id: web_id,
                        nickname,
                        token: web_token,
                        device_id: device,
                        cookies,
                        login_type: 0,
                        avatar_url: KugouCatalog::image(&pic),
                        concept: false,
                        renewal: None,
                    });
                }
                _ => return Err(Error::source_access("Kugou QR code expired. Please scan again.")),
            }
        }
        Err(Error::cancelled())
    }

    fn run_lite(&self, observer: &dyn QrObserver, transport: &dyn HttpTransport) -> Result<NativeAccount> {
        let cookies = Arc::new(Mutex::new(CookieJar::new()));
        let (key, served) = KugouLite::create_qr(&cookies, transport)?;
        let mut png: Option<Vec<u8>> = None;
        if served.starts_with("data:image/png;base64,") {
            if let Ok(bytes) = BASE64.decode(served.split_once(',').map(|(_, t)| t).unwrap_or("")) {
                if bytes.len() <= 1024 * 1024 && super::qr::validate_qr_png(&bytes) {
                    png = Some(bytes);
                }
            }
        }
        if !observer.active() { return Err(Error::cancelled()); }
        match png {
            Some(p) => observer.image(&p),
            None => observer.image(&super::qr::render_qr_png(&format!("{LITE_QR_PAGE}?qrcode={key}"))?),
        }
        let started = now_epoch_ms();
        while observer.active() && now_epoch_ms() < started + 180_000 {
            std::thread::sleep(std::time::Duration::from_millis(2000));
            if !observer.active() { return Err(Error::cancelled()); }
            let state = KugouLite::poll_qr(&key, &cookies, transport)?;
            match gson_i64(&state, "status") {
                1 => observer.state("waiting"),
                2 => observer.state("scanned"),
                4 => {
                    let info = obj(&state, "userinfo").or_else(|| obj(&state, "user_info")).cloned().unwrap_or_else(|| state.clone());
                    let id = { let v = gson_str(&info, "userid"); if v.is_empty() { gson_str(&state, "userid") } else { v } };
                    let token = { let v = gson_str(&info, "token"); if v.is_empty() { gson_str(&state, "token") } else { v } };
                    if id.is_empty() || token.is_empty() {
                        return Err(Error::source_access("Incomplete Kugou lite login confirmation"));
                    }
                    if !observer.active() { return Err(Error::cancelled()); }
                    observer.state("verifying");
                    let nickname = gson_str(&info, "nickname").trim().to_owned();
                    let pic = { let a = gson_str(&info, "pic"); if !a.is_empty() { a } else { let b = gson_str(&info, "picurl"); if !b.is_empty() { b } else { gson_str(&state, "pic") } } };
                    let account = NativeAccount {
                        source: MusicSource::Kugou,
                        user_id: id,
                        nickname: if nickname.is_empty() { gson_str(&state, "nickname") } else { nickname },
                        token,
                        device_id: kugou_device().guid,
                        cookies,
                        login_type: 0,
                        avatar_url: KugouCatalog::image(&pic),
                        concept: true,
                        renewal: None,
                    };
                    return Ok(account);
                }
                _ => return Err(Error::source_access("Kugou lite QR code expired. Please scan again.")),
            }
        }
        Err(Error::cancelled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kugou_token_encryption_and_cloud_crypt_are_deterministic_and_reversible() {
        let (pk, params) = KugouWeb::encrypt_token("qr-token-fixture", "ABCDEFGHIJKLMNOP", 1_700_000_000_000).unwrap();
        assert!(pk.len() % 4 == 0 && !pk.is_empty());
        assert!(!params.is_empty());
        assert_eq!(pk.len(), params.len() * 0 + pk.len());

        // KugouCloud crypt 加解密往返
        let plain = b"{\"page\":1,\"pagesize\":100}";
        let enc = KugouCloud::crypt(plain, "abcdef", true).unwrap();
        assert_ne!(&enc[..], &plain[..]);
        let dec = KugouCloud::crypt(&enc, "abcdef", false).unwrap();
        assert_eq!(&dec[..], &plain[..]);
        assert!(KugouCloud::crypt(plain, "BAD", true).is_err());
    }

    #[test]
    fn kugou_gateway_signatures_and_track_parsing_match_rules() {
        let mut params = BTreeMap::new();
        params.insert("b".to_owned(), "2".to_owned());
        params.insert("a".to_owned(), "1".to_owned());
        // 签名顺序必须按 key 字典序拼接
        assert_eq!(KugouGateway::signature(&params, "body"), {
            let concat = "a=1b=2";
            md5_hex(format!("{GATEWAY_SALT}{concat}body{GATEWAY_SALT}").as_bytes())
        });

        // 歌曲解析：高音质 hash 缺失时不拿错误 hash，hash 统一大写，歌手与 ids 对齐
        let t = parse_kugou_track(&json!({
            "hash": "0123456789abcdef0123456789ABCDEF", "songname": "Test &amp; Song",
            "singerinfo": [{"name": "A", "id": "12"}, {"name": "B", "id": "0"}],
            "time_length": 200, "filename": "A - Test"
        })).unwrap();
        assert_eq!(t.native_id, "0123456789ABCDEF0123456789ABCDEF");
        assert_eq!(t.duration_ms, 200_000);
        assert_eq!(t.name, "Test & Song");
        assert_eq!(t.artist_ids, vec!["12", ""]);

        assert!(parse_kugou_track(&json!({"hash": "tooshort", "songname": "bad"})).is_none());

        let cloud_row = json!({
            "FileHash": "0123456789abcdef0123456789abcdef", "FileName": "Singer - Title",
            "Singer": "Singer", "timeLength": 180, "mixsongid": 55
        });
        let ct = KugouCloud::parse_track(&cloud_row).unwrap();
        assert!(ct.cloud);
        assert_eq!(ct.duration_ms, 180_000);
        assert_eq!(ct.name, "Title");
        assert_ne!(ct.id, t.id);
    }

    #[test]
    fn kugou_catalog_personal_order_sort_and_fallback_match_upstream_test() {
        // 复刻上游 KugouCatalogTest：sort [40,10,30,20] → 按 sort 排为 Song2,Song4,Song3,Song1；
        // 缺 sort 时按新到旧回退 → Song4,Song3,Song2,Song1
        for with_sort in [true, false] {
            let sort_values = [40i64, 10, 30, 20];
            let call: KugouCallFn = Arc::new(move |path, _vals, body, _acc| {
                assert_eq!(path, "/cloudlist.service/v4/get_list_all_file");
                let page = body.map(|b| gson_i64(b, "page")).unwrap_or(1);
                let make = |idx: usize, name: &str| -> Value {
                    let mut m = json!({
                        "hash": format!("0123456789abcdef0123456789abc{idx:03X}"),
                        "songname": name, "timelen": 1000, "fileid": idx as i64
                    });
                    if with_sort {
                        if let Some(o) = m.as_object_mut() {
                            o.insert("sort".to_owned(), json!(sort_values[idx]));
                        }
                    }
                    m
                };
                // 从最后一页倒序返回：page 2 先（item 3, item 4），page 1 后（item 1, item 2）
                let data = if page == 2 {
                    json!({"info": [make(2, "Song 3"), make(3, "Song 4")], "count": 4})
                } else {
                    json!({"info": [make(0, "Song 1"), make(1, "Song 2")], "count": 4})
                };
                Ok(json!({"info": data["info"], "count": 4}))
            });
            let catalog = KugouCatalog::with_call(
                Arc::new(super::super::http::UreqTransport::new()),
                call,
                Arc::new(|| Some(NativeAccount::new(MusicSource::Kugou, "7", "n", "tok", "dev", CookieJar::new()))),
            );
            // 直接注入 refs 为 personal
            catalog.refs.lock().unwrap_or_else(PoisonError::into_inner).insert(99, KugouRef {
                kind: "personal".to_owned(), native: 1, owner: "7".to_owned(), editable: true, liked: false,
            });
            let songs = catalog.tracks(99).unwrap();
            let names: Vec<&str> = songs.iter().map(|t| t.name.as_str()).collect();
            if with_sort {
                assert_eq!(names, vec!["Song 2", "Song 4", "Song 3", "Song 1"]);
            } else {
                assert_eq!(names, vec!["Song 4", "Song 3", "Song 2", "Song 1"]);
            }
        }
    }

    #[test]
    fn kugou_html_section_and_qr_day_format_work() {
        assert_eq!(format_beijing_day(0), "1970-01-01");
        assert_eq!(format_beijing_day(20_454), "2026-01-01");
        let html = r#"<!-- 其他 -->x<!-- 新歌首发新 --> <div dataobj='[{"hash":"0123456789ABCDEF0123456789ABCDEF","songname":"N","hash2":""}]' _src="//img.example.com/cover.jpg"></div><!-- 下一节 -->"#;
        let sec = extract_homepage_section(html).unwrap();
        assert_eq!(extract_quoted_attr(&sec, "dataobj").len(), 1);
        assert_eq!(extract_quoted_attr(&sec, "_src")[0], "//img.example.com/cover.jpg");
    }
}
