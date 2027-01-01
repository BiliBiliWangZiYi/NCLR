//! 原生音源会话账号存储（对应上游 `NativeAccount` 与 `NativeAccounts`）：
//! - 持久化到凭证目录 `<userDir>/<source.key>_session.json`（与上游文件名与字段完全一致）；
//! - 读取严格校验 `source` 匹配、`userId` 纯数字（1..=20 位且非全 0）、QQ 含未过期 `qqmusic_key`、网易云/酷狗 token 非空、
//!   Cookie 域名归属对应音源主域且 `origin` 为允许 HTTPS 主机；
//! - 写盘走 `.tmp` + `rename` 原子替换；
//! - `refresh_profile` / `renew` 通过专用单后台线程串行执行（绝不阻塞游戏主线程，线程池 Drop 不 join 主线程）。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value, json};
use url::Url;

use crate::error::Result;
use crate::music::model::MusicSource;

use super::cookie::{CookieJar, now_epoch_ms};
use super::http::{AuthHttp, HttpTransport};

pub type RenewalFn = dyn Fn(&NativeAccount) -> Option<NativeAccount> + Send + Sync;

#[derive(Debug, Clone)]
pub struct NativeAccount {
    pub source: MusicSource,
    pub user_id: String,
    pub nickname: String,
    pub token: String,
    pub device_id: String,
    pub cookies: Arc<Mutex<CookieJar>>,
    pub login_type: i32,
    pub avatar_url: String,
    pub concept: bool,
    pub renewal: Option<Map<String, Value>>,
}

impl NativeAccount {
    pub fn new(source: MusicSource, user_id: &str, nickname: &str, token: &str, device_id: &str, cookies: CookieJar) -> Self {
        Self {
            source,
            user_id: user_id.to_owned(),
            nickname: nickname.to_owned(),
            token: token.to_owned(),
            device_id: device_id.to_owned(),
            cookies: Arc::new(Mutex::new(cookies)),
            login_type: 0,
            avatar_url: String::new(),
            concept: false,
            renewal: None,
        }
    }

    pub fn cookie(&self, name: &str) -> Option<String> {
        self.cookies.lock().unwrap_or_else(PoisonError::into_inner).get(name, now_epoch_ms())
    }

    pub fn to_json(&self) -> Value {
        let origin = match self.source {
            MusicSource::Netease => "https://music.163.com/",
            MusicSource::Qq => "https://y.qq.com/",
            MusicSource::Kugou => "https://www.kugou.com/",
        };
        let cookies = self.cookies.lock().unwrap_or_else(PoisonError::into_inner).to_persisted_array(origin);
        json!({
            "source": self.source.key(),
            "userId": self.user_id,
            "nickname": self.nickname,
            "token": self.token,
            "deviceId": self.device_id,
            "loginType": self.login_type,
            "avatarUrl": self.avatar_url,
            "concept": self.concept,
            "renewal": self.renewal.clone().map(Value::Object).unwrap_or(Value::Null),
            "cookies": cookies,
        })
    }

    pub fn from_json(value: &Value, expected_source: MusicSource, now_ms: i64) -> Option<Self> {
        let obj = value.as_object()?;
        if obj.get("source")?.as_str()? != expected_source.key() {
            return None;
        }
        let user_id = obj.get("userId")?.as_str()?.to_owned();
        if user_id.is_empty()
            || user_id.len() > 20
            || !user_id.chars().all(|c| c.is_ascii_digit())
            || user_id.chars().all(|c| c == '0')
        {
            return None;
        }
        let token = obj.get("token")?.as_str()?.to_owned();
        if expected_source != MusicSource::Qq && token.is_empty() {
            return None;
        }

        let mut jar = CookieJar::new();
        let default_origin = match expected_source {
            MusicSource::Netease => "https://music.163.com/",
            MusicSource::Qq => "https://y.qq.com/",
            MusicSource::Kugou => "https://www.kugou.com/",
        };
        let domain_filter = match expected_source {
            MusicSource::Netease => "music.163.com",
            MusicSource::Qq => "qq.com",
            MusicSource::Kugou => "kugou.com",
        };
        if let Some(arr) = obj.get("cookies").and_then(Value::as_array) {
            for item in arr {
                let Some(c) = item.as_object() else { continue };
                let origin_str = c.get("origin").and_then(Value::as_str).unwrap_or(default_origin);
                let Ok(origin) = Url::parse(origin_str) else { continue };
                let Some(host) = origin.host_str() else { continue };
                if origin.scheme() != "https" || !AuthHttp::allowed(expected_source, host) {
                    continue;
                }
                let domain = c.get("domain").and_then(Value::as_str).unwrap_or("");
                let clean_dom = domain.trim_start_matches('.');
                if !clean_dom.ends_with(domain_filter) {
                    continue;
                }
                let name = c.get("name").and_then(Value::as_str).unwrap_or("");
                let val = c.get("value").and_then(Value::as_str).unwrap_or("");
                if name.is_empty() {
                    continue;
                }
                let path = c.get("path").and_then(Value::as_str).unwrap_or("/");
                let expires = c.get("expires").and_then(Value::as_i64).unwrap_or(0);
                jar.add_persisted(origin_str, name, val, domain, path, expires, now_ms);
            }
        }

        let account = Self {
            source: expected_source,
            user_id,
            nickname: obj.get("nickname").and_then(Value::as_str).unwrap_or("").to_owned(),
            token,
            device_id: obj.get("deviceId").and_then(Value::as_str).unwrap_or("").to_owned(),
            cookies: Arc::new(Mutex::new(jar)),
            login_type: obj.get("loginType").and_then(Value::as_i64).unwrap_or(0) as i32,
            avatar_url: obj.get("avatarUrl").and_then(Value::as_str).unwrap_or("").to_owned(),
            concept: obj.get("concept").and_then(Value::as_bool).unwrap_or(false),
            renewal: obj.get("renewal").and_then(Value::as_object).cloned(),
        };

        let has_key = account.cookie("qqmusic_key").map(|v| !v.is_empty()).unwrap_or(false);
        if expected_source == MusicSource::Qq && !has_key {
            return None;
        }
        if expected_source == MusicSource::Kugou && account.token.is_empty() {
            return None;
        }
        Some(account)
    }
}

pub struct NativeAccounts {
    dir: Mutex<PathBuf>,
    cache: Mutex<HashMap<MusicSource, NativeAccount>>,
    legacy_config_dir: Mutex<Option<PathBuf>>,
    renewal_fn: Mutex<Option<Arc<RenewalFn>>>,
    refresh_tx: SyncSender<MusicSource>,
    renew_tx: SyncSender<MusicSource>,
    stopped: AtomicBool,
}

struct WorkerChannels {
    refresh_tx: SyncSender<MusicSource>,
    renew_tx: SyncSender<MusicSource>,
}

impl NativeAccounts {
    pub fn new(initial_dir: PathBuf) -> Arc<Self> {
        let (refresh_tx, refresh_rx) = std::sync::mpsc::sync_channel(8);
        let (renew_tx, renew_rx) = std::sync::mpsc::sync_channel(8);
        let this = Arc::new(Self {
            dir: Mutex::new(initial_dir),
            cache: Mutex::new(HashMap::new()),
            legacy_config_dir: Mutex::new(None),
            renewal_fn: Mutex::new(None),
            refresh_tx: refresh_tx.clone(),
            renew_tx: renew_tx.clone(),
            stopped: AtomicBool::new(false),
        });
        spawn_account_workers(&this, refresh_rx, renew_rx);
        this
    }

    pub fn set_dir(&self, dir: PathBuf) {
        *self.dir.lock().unwrap_or_else(PoisonError::into_inner) = dir;
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    pub fn set_legacy_config_dir(&self, dir: PathBuf) {
        *self.legacy_config_dir.lock().unwrap_or_else(PoisonError::into_inner) = Some(dir);
    }

    pub fn set_renewal_handler(&self, handler: Arc<RenewalFn>) {
        *self.renewal_fn.lock().unwrap_or_else(PoisonError::into_inner) = Some(handler);
    }

    fn file(&self, source: MusicSource) -> PathBuf {
        self.dir
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .join(format!("{}_session.json", source.key()))
    }

    fn legacy_files(&self, source: MusicSource) -> Vec<PathBuf> {
        let root = self.legacy_config_dir.lock().unwrap_or_else(PoisonError::into_inner).clone();
        match root {
            Some(dir) => vec![dir.join(format!("{}_session.json", source.key()))],
            None => Vec::new(),
        }
    }

    pub fn save(&self, account: &NativeAccount) -> Result<()> {
        let path = self.file(account.source);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(&account.to_json())?;
        fs::write(&tmp, text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, &path)?;
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).insert(account.source, account.clone());
        Ok(())
    }

    pub fn get(&self, source: MusicSource) -> Option<NativeAccount> {
        if let Some(found) = self.cache.lock().unwrap_or_else(PoisonError::into_inner).get(&source).cloned() {
            return Some(found);
        }
        let mut candidates = vec![self.file(source)];
        candidates.extend(self.legacy_files(source));
        for path in candidates {
            if let Ok(bytes) = fs::read(&path) {
                if bytes.len() > 256 * 1024 {
                    continue;
                }
                if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                    if let Some(account) = NativeAccount::from_json(&value, source, now_epoch_ms()) {
                        self.cache.lock().unwrap_or_else(PoisonError::into_inner).insert(source, account.clone());
                        return Some(account);
                    }
                }
            }
        }
        None
    }

    /// 仅读取内存缓存（绝不触发磁盘 I/O），供游戏主 Tick 线程安全读取。
    pub fn cached(&self, source: MusicSource) -> Option<NativeAccount> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).get(&source).cloned()
    }

    pub fn is_logged_in(&self, source: MusicSource) -> bool {
        self.get(source).is_some()
    }

    pub fn logout(&self, source: MusicSource) -> Result<()> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).remove(&source);
        let mut paths = vec![self.file(source)];
        paths.extend(self.legacy_files(source));
        for p in paths {
            if p.exists() {
                fs::remove_file(&p)?;
            }
        }
        Ok(())
    }

    /// 非阻塞触发后台资料刷新（mpsc try_send，队列满直接跳过）。
    pub fn request_profile_refresh(&self, source: MusicSource) {
        let _ = self.refresh_tx.try_send(source);
    }

    /// 非阻塞触发后台续期检查（仅 QQ 需要）。
    pub fn request_renewal_check(&self, source: MusicSource) {
        let _ = self.renew_tx.try_send(source);
    }

    fn do_renewal(&self, source: MusicSource) {
        let Some(current) = self.get(source) else { return };
        let due = crate::sources::qq::QqRenewal::due(&current, now_epoch_ms());
        if !due {
            return;
        }
        let handler = self.renewal_fn.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(renew_fn) = handler {
            if let Some(updated) = renew_fn(&current) {
                // 保存前再次确认仍是同一账号
                let still_current = self.get(source).map(|c| c.user_id == current.user_id).unwrap_or(false);
                if still_current {
                    let _ = self.save(&updated);
                }
            }
        }
    }

    fn do_profile_refresh(&self, source: MusicSource, transport: &dyn HttpTransport) {
        let Some(current) = self.get(source) else { return };
        match source {
            MusicSource::Qq => {
                let updated = crate::sources::qq::QqMusicSource::fetch_profile_snapshot(transport, &current);
                if let Some((nick, avatar)) = updated {
                    let still = self.get(source).map(|c| c.user_id == current.user_id).unwrap_or(false);
                    if still {
                        let mut next = current.clone();
                        if !nick.is_empty() { next.nickname = nick; }
                        next.avatar_url = avatar;
                        let _ = self.save(&next);
                    }
                }
            }
            _ => {}
        }
    }
}

fn spawn_account_workers(owner: &Arc<NativeAccounts>, refresh_rx: Receiver<MusicSource>, renew_rx: Receiver<MusicSource>) {
    let weak = Arc::downgrade(owner);
    let transport: Arc<dyn HttpTransport> = Arc::new(super::http::UreqTransport::new());
    // 刷新与续期共用一个后台守护循环，用 recv_timeout 轮询两个 receiver，避免额外线程与忙等。
    let builder = thread::Builder::new().name("minekumusic-account-bg".to_owned());
    let _ = builder.spawn(move || loop {
        let Some(owner_ref) = weak.upgrade() else { return };
        if owner_ref.stopped.load(Ordering::Acquire) {
            return;
        }
        drop(owner_ref);
        let mut did_work = false;
        loop {
            match renew_rx.recv_timeout(Duration::from_millis(500)) {
                Ok(source) => {
                    did_work = true;
                    if let Some(owner_ref) = weak.upgrade() {
                        owner_ref.do_renewal(source);
                    } else {
                        return;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        loop {
            match refresh_rx.try_recv() {
                Ok(source) => {
                    did_work = true;
                    if let Some(owner_ref) = weak.upgrade() {
                        owner_ref.do_profile_refresh(source, &*transport);
                    } else {
                        return;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
        if !did_work {
            thread::park_timeout(Duration::from_millis(200));
        }
    });
}

/// 跨模块共享的全局 `NativeAccounts` 访问点（纯 Rust OnceLock + 内部 Mutex，无 unsafe `static mut`）。
/// 由 Mod 在首次拿到实例目录后的后台线程中 `init_global`。
pub fn global_accounts() -> Arc<NativeAccounts> {
    static GLOBAL: OnceLock<Arc<NativeAccounts>> = OnceLock::new();
    GLOBAL
        .get_or_init(|| NativeAccounts::new(super::credential::CredentialStore::user_dir()))
        .clone()
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn account_session_persist_load_and_validation() {
        let dir = std::env::temp_dir().join(format!("mkm-acc-test-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&dir);
        let store = NativeAccounts::new(dir.clone());

        let mut jar = CookieJar::new();
        jar.store_set_cookie(
            &Url::parse("https://music.163.com/").unwrap(),
            "MUSIC_U=music-token-123; Domain=.music.163.com; Path=/; Max-Age=86400",
            now_epoch_ms(),
        );
        let acc = NativeAccount::new(MusicSource::Netease, "10001", "Tester", "music-token-123", "dev1", jar);
        store.save(&acc).unwrap();
        assert!(store.is_logged_in(MusicSource::Netease));

        // 清缓存后从磁盘重载
        store.cache.lock().unwrap().clear();
        let loaded = store.get(MusicSource::Netease).unwrap();
        assert_eq!(loaded.user_id, "10001");
        assert_eq!(loaded.cookie("MUSIC_U").as_deref(), Some("music-token-123"));

        // QQ 缺 qqmusic_key 拒绝加载；userId 全 0 拒绝加载
        let mut bad = acc.to_json();
        bad["source"] = Value::String("qq".to_owned());
        assert!(NativeAccount::from_json(&bad, MusicSource::Qq, now_epoch_ms()).is_none());
        let mut zero_id = acc.to_json();
        zero_id["userId"] = Value::String("000".to_owned());
        assert!(NativeAccount::from_json(&zero_id, MusicSource::Netease, now_epoch_ms()).is_none());

        store.logout(MusicSource::Netease).unwrap();
        assert!(!store.is_logged_in(MusicSource::Netease));

        // 后台 worker 在 owner drop 后自行退出（不阻塞主线程）
        store.request_profile_refresh(MusicSource::Qq);
        drop(store);
        thread::sleep(Duration::from_millis(100));
        let _ = fs::remove_dir_all(&dir);
    }
}
