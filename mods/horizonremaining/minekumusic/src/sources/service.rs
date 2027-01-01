//! M2 在线音源编排服务：将搜索、歌单、歌词、播放地址解析、点赞与三平台扫码登录投递到 WorkerPool 后台线程，
//! 主线程仅维护内存缓存与取消令牌，绝不执行网络/文件 I/O。
//! 通过 request_id / session_id 单调递增过滤过期响应，避免慢请求覆盖新请求结果。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;


use crate::app_event::{PlaylistTab, QrLoginKind, QrUiPhase, SourceWorkerEvent, WorkerEvent};
use crate::bus::{CancelToken, InboxSender};
use crate::error::Error;
use crate::lyric::Lyrics;
use crate::music::model::{AudioQuality, MusicSource, Playlist, Track};
use crate::sources::accounts::{global_accounts, NativeAccount};
use crate::sources::cookie::CookieJar;
use crate::sources::http::{HttpTransport, UreqTransport};
use crate::sources::qq_channel::QrObserver;
use crate::sources::{global_sources, SourceAudio};
use crate::workers::WorkerPool;

pub fn track_cache_key(track: &Track) -> String {
    format!("{:?}|{}|{}|{}", track.source, track.id, track.native_id, track.album_id)
}

#[derive(Default)]
pub struct SearchSlot {
    pub request_id: u64,
    pub loading: bool,
    pub query: String,
    pub tracks: Vec<Track>,
    pub error: Option<String>,
    cancel: Option<CancelToken>,
}

#[derive(Default)]
pub struct LibrarySlot {
    pub request_id: u64,
    pub loading: bool,
    pub items: Vec<Playlist>,
    pub error: Option<String>,
    cancel: Option<CancelToken>,
}

#[derive(Debug, Clone)]
pub struct QrViewState {
    pub session_id: u64,
    pub kind: Option<QrLoginKind>,
    pub phase: QrUiPhase,
    pub message: String,
    pub png: Option<Vec<u8>>,
}

impl Default for QrViewState {
    fn default() -> Self {
        Self { session_id: 0, kind: None, phase: QrUiPhase::Idle, message: String::new(), png: None }
    }
}

pub struct SourceService {
    next_request_id: u64,
    revision: u64,
    selected_source: MusicSource,
    searches: HashMap<MusicSource, SearchSlot>,
    libraries: HashMap<(MusicSource, PlaylistTab), LibrarySlot>,
    playlist_tracks: HashMap<(MusicSource, i64), Vec<Track>>,
    playlist_loading: HashSet<(MusicSource, i64)>,
    playlist_errors: HashMap<(MusicSource, i64), String>,
    latest_playlist_req: HashMap<(MusicSource, i64), u64>,
    playlist_cancel: Option<CancelToken>,
    url_results: HashMap<String, std::result::Result<Option<SourceAudio>, String>>,
    latest_url_req: HashMap<String, u64>,
    lyric_results: HashMap<String, std::result::Result<Option<Lyrics>, String>>,
    latest_lyric_req: HashMap<String, u64>,
    liked_overrides: HashMap<String, bool>,
    account_flags: HashMap<MusicSource, bool>,
    account_names: HashMap<MusicSource, String>,
    pub qr: QrViewState,
    qr_cancel: Option<CancelToken>,
    warmed: bool,
}

impl Default for SourceService {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceService {
    pub fn new() -> Self {
        Self {
            next_request_id: 1,
            revision: 1,
            selected_source: MusicSource::Netease,
            searches: HashMap::new(),
            libraries: HashMap::new(),
            playlist_tracks: HashMap::new(),
            playlist_loading: HashSet::new(),
            playlist_errors: HashMap::new(),
            latest_playlist_req: HashMap::new(),
            playlist_cancel: None,
            url_results: HashMap::new(),
            latest_url_req: HashMap::new(),
            lyric_results: HashMap::new(),
            latest_lyric_req: HashMap::new(),
            liked_overrides: HashMap::new(),
            account_flags: HashMap::new(),
            account_names: HashMap::new(),
            qr: QrViewState::default(),
            qr_cancel: None,
            warmed: false,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn selected_source(&self) -> MusicSource {
        self.selected_source
    }

    pub fn set_selected_source(&mut self, source: MusicSource) {
        global_sources().set_selected(source);
        self.selected_source = source;
        self.revision = self.revision.saturating_add(1);
    }

    pub fn search_slot(&self, source: MusicSource) -> Option<&SearchSlot> {
        self.searches.get(&source)
    }

    pub fn library_items(&self, source: MusicSource, tab: PlaylistTab) -> &[Playlist] {
        self.libraries.get(&(source, tab)).map(|s| s.items.as_slice()).unwrap_or(&[])
    }

    pub fn tracks_of_playlist(&self, source: MusicSource, id: i64) -> Option<&[Track]> {
        self.playlist_tracks.get(&(source, id)).map(|v| v.as_slice())
    }

    pub fn resolved_url(&self, track: &Track) -> Option<&std::result::Result<Option<SourceAudio>, String>> {
        self.url_results.get(&track_cache_key(track))
    }

    pub fn cached_lyrics(&self, track: &Track) -> Option<&std::result::Result<Option<Lyrics>, String>> {
        self.lyric_results.get(&track_cache_key(track))
    }

    pub fn is_liked(&self, source: MusicSource, track: &Track) -> bool {
        self.liked_overrides
            .get(&track_cache_key(track))
            .copied()
            .or_else(|| Some(global_sources().api(source).liked_state(track)))
            .unwrap_or(false)
    }

    pub fn account_summary(&self, source: MusicSource) -> (bool, String) {
        (
            self.account_flags.get(&source).copied().unwrap_or(false),
            self.account_names.get(&source).cloned().unwrap_or_default(),
        )
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
        id
    }

    fn sync_account_view(&mut self, source: MusicSource) {
        let acct = global_accounts().cached(source);
        self.account_flags.insert(source, acct.is_some());
        self.account_names.insert(source, acct.map(|a| a.nickname).unwrap_or_default());
        self.revision = self.revision.saturating_add(1);
    }

    /// 后台预热账号缓存（把磁盘 JSON 读入 NativeAccounts 内存 cache），完成后主线程用 `cached` 无 I/O 读取。
    pub fn warm_account_cache(&mut self, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) {
        if self.warmed {
            return;
        }
        self.warmed = true;
        let out = out.clone();
        let _ = pool.submit(move |_| {
            for s in [MusicSource::Netease, MusicSource::Qq, MusicSource::Kugou] {
                let _ = global_accounts().get(s);
            }
            out.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::AccountsWarmed)));
            Ok(())
        });
    }

    // ---------------- 请求入口（主线程可安全调用，立即返回） ----------------

    pub fn request_search(&mut self, source: MusicSource, query: &str, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) -> u64 {
        let q = query.trim().to_owned();
        if let Some(old) = self.searches.get_mut(&source) {
            if let Some(tok) = &old.cancel {
                tok.cancel();
            }
        }
        let req_id = self.alloc_id();
        if q.is_empty() {
            self.searches.insert(source, SearchSlot { request_id: req_id, loading: false, query: q, tracks: Vec::new(), error: None, cancel: None });
            self.revision = self.revision.saturating_add(1);
            return req_id;
        }
        let slot = SearchSlot { request_id: req_id, loading: true, query: q.clone(), tracks: self.searches.get(&source).map(|s| s.tracks.clone()).unwrap_or_default(), error: None, cancel: None };
        self.searches.insert(source, slot);
        let out_bg = out.clone();
        match pool.submit(move |ctx| {
            let tok = ctx.cancel_token();
            let is_cancelled = || tok.is_cancelled();
            let res = global_sources().api(source).search(&q, &is_cancelled).map_err(|e| e.to_string());
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::Search { request_id: req_id, source, result: res })));
            Ok(())
        }) {
            Ok(tok) => {
                if let Some(s) = self.searches.get_mut(&source) {
                    s.cancel = Some(tok);
                }
            }
            Err(e) => {
                if let Some(s) = self.searches.get_mut(&source) {
                    s.loading = false;
                    s.error = Some(e.to_string());
                }
            }
        }
        self.revision = self.revision.saturating_add(1);
        req_id
    }

    pub fn request_library(&mut self, source: MusicSource, tab: PlaylistTab, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) -> u64 {
        let key = (source, tab);
        if let Some(old) = self.libraries.get_mut(&key) {
            if let Some(tok) = &old.cancel {
                tok.cancel();
            }
        }
        let req_id = self.alloc_id();
        let prev_items = self.libraries.get(&key).map(|l| l.items.clone()).unwrap_or_default();
        self.libraries.insert(key, LibrarySlot { request_id: req_id, loading: true, items: prev_items, error: None, cancel: None });
        let out_bg = out.clone();
        match pool.submit(move |ctx| {
            let tok = ctx.cancel_token();
            let api = global_sources().api(source);
            let res = match tab {
                PlaylistTab::Library => api.playlists(),
                PlaylistTab::Recommend => api.recommend(),
                PlaylistTab::Charts => api.charts(),
            }.map_err(|e| e.to_string());
            let _ = tok;
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::Playlists { request_id: req_id, source, tab, result: res })));
            Ok(())
        }) {
            Ok(tok) => {
                if let Some(l) = self.libraries.get_mut(&key) {
                    l.cancel = Some(tok);
                }
            }
            Err(e) => {
                if let Some(l) = self.libraries.get_mut(&key) {
                    l.loading = false;
                    l.error = Some(e.to_string());
                }
            }
        }
        self.revision = self.revision.saturating_add(1);
        req_id
    }

    pub fn request_playlist_tracks(&mut self, source: MusicSource, playlist_id: i64, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) -> u64 {
        if let Some(tok) = self.playlist_cancel.take() {
            tok.cancel();
        }
        let req_id = self.alloc_id();
        self.latest_playlist_req.insert((source, playlist_id), req_id);
        self.playlist_loading.insert((source, playlist_id));
        self.playlist_errors.remove(&(source, playlist_id));
        let out_bg = out.clone();
        match pool.submit(move |ctx| {
            let tok = ctx.cancel_token();
            let res = global_sources().api(source).playlist_tracks(playlist_id).map_err(|e| e.to_string());
            if tok.is_cancelled() {
                return Ok(());
            }
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::PlaylistTracks { request_id: req_id, source, playlist_id, result: res })));
            Ok(())
        }) {
            Ok(tok) => self.playlist_cancel = Some(tok),
            Err(e) => {
                self.playlist_loading.remove(&(source, playlist_id));
                self.playlist_errors.insert((source, playlist_id), e.to_string());
            }
        }
        self.revision = self.revision.saturating_add(1);
        req_id
    }

    pub fn request_song_url(&mut self, track: &Track, quality: AudioQuality, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) -> u64 {
        let req_id = self.alloc_id();
        let key = track_cache_key(track);
        self.latest_url_req.insert(key.clone(), req_id);
        let track_bg = track.clone();
        let out_bg = out.clone();
        let post_out = out_bg.clone();
        let submit_res = pool.submit(move |ctx| {
            let tok = ctx.cancel_token();
            let is_cancelled = || tok.is_cancelled();
            let res = global_sources().api(track_bg.source).song_url(&track_bg, quality, &is_cancelled).map_err(|e| e.to_string());
            post_out.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::SongUrl { request_id: req_id, track_key: key.clone(), source: track_bg.source, result: res })));
            let _ = out_bg;
            Ok(())
        });
        if let Err(e) = submit_res {
            self.url_results.insert(track_cache_key(track), Err(e.to_string()));
            self.revision = self.revision.saturating_add(1);
        }
        req_id
    }

    pub fn request_lyrics(&mut self, track: &Track, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) -> u64 {
        let req_id = self.alloc_id();
        let key = track_cache_key(track);
        self.latest_lyric_req.insert(key.clone(), req_id);
        let track_bg = track.clone();
        let out_bg = out.clone();
        let res = pool.submit(move |ctx| {
            let tok = ctx.cancel_token();
            let is_cancelled = || tok.is_cancelled();
            let lyr = global_sources().api(track_bg.source).lyrics(&track_bg, &is_cancelled).map_err(|e| e.to_string());
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::Lyrics { request_id: req_id, track_key: key.clone(), source: track_bg.source, result: lyr })));
            Ok(())
        });
        if let Err(e) = res {
            self.lyric_results.insert(track_cache_key(track), Err(e.to_string()));
            self.revision = self.revision.saturating_add(1);
        }
        req_id
    }

    pub fn request_like(&mut self, track: &Track, like: bool, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) {
        let source = track.source;
        let track_key = track_cache_key(track);
        let id_str = track.native_id.clone();
        self.liked_overrides.insert(track_key, like);
        let track_bg = track.clone();
        let out_bg = out.clone();
        let _ = pool.submit(move |_| {
            let ok = global_sources().api(source).set_liked(&track_bg, like).is_ok();
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::Liked { source, track_id: id_str, liked: like, ok })));
            Ok(())
        });
        self.revision = self.revision.saturating_add(1);
    }

    pub fn request_add_to_playlist(&mut self, playlist: &Playlist, track: &Track, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) {
        let source = track.source;
        let pl = playlist.clone();
        let t = track.clone();
        let out_bg = out.clone();
        let _ = pool.submit(move |_| {
            let _ = global_sources().api(source).add_to_playlist(&pl, &t);
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::PlaylistsChanged { source })));
            Ok(())
        });
    }

    pub fn request_logout(&mut self, source: MusicSource, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) {
        self.account_flags.insert(source, false);
        self.account_names.insert(source, String::new());
        let out_bg = out.clone();
        let _ = pool.submit(move |_| {
            if source == MusicSource::Netease {
                let _ = global_sources().netease().logout();
            }
            let _ = global_accounts().logout(source);
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::AccountChanged { source, logged_in: false })));
            Ok(())
        });
        self.revision = self.revision.saturating_add(1);
    }

    pub fn start_qr_login(&mut self, kind: QrLoginKind, pool: &WorkerPool<WorkerEvent>, out: &InboxSender<WorkerEvent>) -> u64 {
        self.cancel_qr_login(false);
        let session_id = self.alloc_id();
        self.qr = QrViewState {
            session_id,
            kind: Some(kind),
            phase: QrUiPhase::Loading,
            message: "正在获取登录二维码…".to_owned(),
            png: None,
        };
        let out_bg = out.clone();
        let res = pool.submit(move |ctx| {
            let cancel = ctx.cancel_token();
            let transport: Arc<dyn HttpTransport> = Arc::new(UreqTransport::new());
            type R<T> = std::result::Result<T, Error>;
            let run_result: R<Option<NativeAccount>> = (|| -> R<Option<NativeAccount>> { match kind {
                QrLoginKind::Netease => {
                    let api = global_sources().netease();
                    let out_ev = out_bg.clone();
                    let c1 = cancel.clone();
                    let net_res = api.run_qr_login(
                        move |st| {
                            use crate::sources::netease::QrLoginState;
                            match st {
                                QrLoginState::Loading { .. } => { let _ = out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::Loading, message: "正在获取二维码".into() }))); },
                                QrLoginState::Waiting { qr_png } => {
                                    if let Some(png) = qr_png {
                                        out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPng { session_id, png })));
                                    }
                                    out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::WaitingScan, message: "请使用网易云音乐 App 扫码".into() })));
                                }
                                QrLoginState::Scanned => { let _ = out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::Scanned, message: "已扫码，请在手机上确认登录".into() }))); },
                                QrLoginState::Success => { let _ = out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::Success, message: "登录成功".into() }))); },
                                QrLoginState::Expired => { let _ = out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::Expired, message: "二维码已过期".into() }))); },
                                QrLoginState::Idle => { let _ = out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::Idle, message: "已取消登录".into() }))); },
                                QrLoginState::Error => { let _ = out_ev.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id, phase: QrUiPhase::Failed, message: "登录失败".into() }))); },
                            }
                            let _ = &c1;
                        },
                        &|| cancel.is_cancelled(),
                        Duration::from_secs(180),
                    )?;
                    if net_res.trim().is_empty() {
                        Ok(None)
                    } else {
                        // 在后台线程组装统一 NativeAccount 并落盘，绝不在主线程做磁盘 I/O。
                        let mut jar = CookieJar::new();
                        let origin = url::Url::parse("https://music.163.com/").map_err(|e| Error::network(e.to_string()))?;
                        let token = net_res.split(';').filter_map(|kv| kv.trim().split_once('=')).find(|(k, _)| *k == "MUSIC_U").map(|(_, v)| v.to_owned()).unwrap_or_default();
                        // 直接用 store_set_cookie 规范化写入每个 cookie 项
                        for kv in net_res.split(';') {
                            let kv = kv.trim();
                            if kv.split_once('=').is_some() {
                                let line = format!("{kv}; Domain=.music.163.com; Path=/");
                                jar.store_set_cookie(&origin, &line, crate::sources::cookie::now_epoch_ms());
                            }
                        }
                        let uid = global_sources().netease().resolve_user();
                        let uid_str = uid.to_string();
                        let nick = if uid > 0 { format!("User {uid}") } else { "NetEase User".to_owned() };
                        let acc = NativeAccount::new(MusicSource::Netease, &uid_str, &nick, &token, "", jar);
                        global_accounts().save(&acc)?;
                        Ok(Some(acc))
                    }
                }
                QrLoginKind::Qq => {
                    let obs = ChannelQrObserver { cancel: cancel.clone(), out: out_bg.clone(), session_id };
                    let acc = crate::sources::qq_channel::QqQrLogin::run_default(&obs)?;
                    global_accounts().save(&acc)?;
                    Ok(Some(acc))
                }
                QrLoginKind::KugouNormal | QrLoginKind::KugouConcept => {
                    let obs = ChannelQrObserver { cancel: cancel.clone(), out: out_bg.clone(), session_id };
                    let login = crate::sources::kugou::KugouQrLogin { concept: kind == QrLoginKind::KugouConcept };
                    let acc = login.run(&obs, transport.as_ref())?;
                    global_accounts().save(&acc)?;
                    Ok(Some(acc))
                }
            } })();
            let (ok, message, src_opt) = match &run_result {
                Ok(Some(acc)) => (true, format!("已登录：{}", acc.nickname), Some(acc.source)),
                Ok(None) => (false, "登录未完成或已过期".to_owned(), None),
                Err(e) if e.is_cancelled() => (false, "已取消扫码登录".to_owned(), None),
                Err(e) => (false, e.to_string(), None),
            };
            if let Some(src) = src_opt {
                out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::AccountChanged { source: src, logged_in: true })));
            }
            out_bg.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrFinished { session_id, ok, message })));
            Ok(())
        });
        match res {
            Ok(tok) => self.qr_cancel = Some(tok),
            Err(e) => {
                self.qr.phase = QrUiPhase::Failed;
                self.qr.message = e.to_string();
            }
        }
        self.revision = self.revision.saturating_add(1);
        session_id
    }

    pub fn cancel_qr_login(&mut self, emit_event: bool) {
        if let Some(tok) = self.qr_cancel.take() {
            tok.cancel();
        }
        if self.qr.phase != QrUiPhase::Success {
            self.qr.phase = QrUiPhase::Idle;
            self.qr.message = "已取消登录".to_owned();
            if emit_event {
                self.revision = self.revision.saturating_add(1);
            }
        }
        self.revision = self.revision.saturating_add(1);
    }

    pub fn shutdown(&mut self) {
        self.cancel_qr_login(false);
        for s in self.searches.values_mut() {
            if let Some(t) = s.cancel.take() {
                t.cancel();
            }
        }
        for l in self.libraries.values_mut() {
            if let Some(t) = l.cancel.take() {
                t.cancel();
            }
        }
        if let Some(t) = self.playlist_cancel.take() {
            t.cancel();
        }
    }

    // ---------------- 主 Tick 事件消费（纯内存更新） ----------------

    pub fn handle_event(&mut self, ev: SourceWorkerEvent) {
        match ev {
            SourceWorkerEvent::AccountsWarmed => {
                for s in [MusicSource::Netease, MusicSource::Qq, MusicSource::Kugou] {
                    self.sync_account_view(s);
                }
            }
            SourceWorkerEvent::AccountChanged { source, .. } => self.sync_account_view(source),
            SourceWorkerEvent::Search { request_id, source, result } => {
                if let Some(slot) = self.searches.get_mut(&source) {
                    if slot.request_id == request_id {
                        slot.loading = false;
                        match result {
                            Ok(tracks) => {
                                slot.tracks = tracks;
                                slot.error = None;
                            }
                            Err(msg) => {
                                if !msg.contains("cancelled") && !msg.contains("Cancelled") {
                                    slot.error = Some(msg);
                                }
                            }
                        }
                        self.revision = self.revision.saturating_add(1);
                    }
                }
            }
            SourceWorkerEvent::SongUrl { request_id, track_key, result, .. } => {
                if self.latest_url_req.get(&track_key).copied() == Some(request_id) {
                    self.url_results.insert(track_key, result);
                    self.revision = self.revision.saturating_add(1);
                }
            }
            SourceWorkerEvent::Lyrics { request_id, track_key, result, .. } => {
                if self.latest_lyric_req.get(&track_key).copied() == Some(request_id) {
                    self.lyric_results.insert(track_key, result);
                    self.revision = self.revision.saturating_add(1);
                }
            }
            SourceWorkerEvent::Playlists { request_id, source, tab, result } => {
                if let Some(slot) = self.libraries.get_mut(&(source, tab)) {
                    if slot.request_id == request_id {
                        slot.loading = false;
                        match result {
                            Ok(items) => {
                                slot.items = items;
                                slot.error = None;
                            }
                            Err(msg) => slot.error = Some(msg),
                        }
                        self.revision = self.revision.saturating_add(1);
                    }
                }
            }
            SourceWorkerEvent::PlaylistTracks { request_id, source, playlist_id, result } => {
                let key = (source, playlist_id);
                if self.latest_playlist_req.get(&key).copied() == Some(request_id) {
                    self.playlist_loading.remove(&key);
                    match result {
                        Ok(tracks) => {
                            self.playlist_tracks.insert(key, tracks);
                            self.playlist_errors.remove(&key);
                        }
                        Err(msg) => {
                            self.playlist_errors.insert(key, msg);
                        }
                    }
                    self.revision = self.revision.saturating_add(1);
                }
            }
            SourceWorkerEvent::Liked { track_id, liked, ok, .. } => {
                if ok {
                    for key in self.liked_overrides.keys().filter(|k| k.split('|').nth(1) == Some(track_id.as_str())).cloned().collect::<Vec<_>>() {
                        self.liked_overrides.insert(key, liked);
                    }
                }
            }
            SourceWorkerEvent::PlaylistsChanged { source } => {
                self.revision = self.revision.saturating_add(1);
                let _ = source;
            }
            SourceWorkerEvent::QrPng { session_id, png } => {
                if self.qr.session_id == session_id {
                    self.qr.png = Some(png);
                    self.revision = self.revision.saturating_add(1);
                }
            }
            SourceWorkerEvent::QrPhase { session_id, phase, message } => {
                if self.qr.session_id == session_id {
                    self.qr.phase = phase;
                    self.qr.message = message;
                    self.revision = self.revision.saturating_add(1);
                }
            }
            SourceWorkerEvent::QrFinished { session_id, ok, message } => {
                if self.qr.session_id == session_id {
                    self.qr.phase = if ok { QrUiPhase::Success } else if self.qr.phase == QrUiPhase::Idle { QrUiPhase::Idle } else { QrUiPhase::Failed };
                    self.qr.message = message;
                    self.qr_cancel = None;
                    self.revision = self.revision.saturating_add(1);
                }
            }
        }
    }
}

struct ChannelQrObserver {
    cancel: CancelToken,
    out: InboxSender<WorkerEvent>,
    session_id: u64,
}

impl QrObserver for ChannelQrObserver {
    fn active(&self) -> bool {
        !self.cancel.is_cancelled()
    }

    fn image(&self, png: &[u8]) {
        self.out.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPng { session_id: self.session_id, png: png.to_vec() })));
    }

    fn state(&self, state: &str) {
        let (phase, msg) = match state {
            "scanned" => (QrUiPhase::Scanned, "已扫码，请在手机上确认登录"),
            "cookies" | "success" => (QrUiPhase::Success, "登录成功，正在同步会话"),
            "canceled" => (QrUiPhase::Idle, "已在手机上取消登录"),
            "timeout" => (QrUiPhase::Expired, "二维码已过期"),
            _ if state.starts_with("loginFailed") => (QrUiPhase::Failed, "登录被拒绝"),
            _ => (QrUiPhase::WaitingScan, "请使用对应音乐 App 扫码"),
        };
        self.out.try_post(WorkerEvent::Source(Box::new(SourceWorkerEvent::QrPhase { session_id: self.session_id, phase, message: msg.to_owned() })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_track(id: i64) -> Track {
        Track::new(id, format!("Song {id}"), vec!["Artist".to_owned()], 200_000, String::new(), MusicSource::Netease, id.to_string(), String::new(), String::new())
    }

    #[test]
    fn stale_search_response_cannot_overwrite_newer_query() {
        let mut svc = SourceService::new();
        let r1 = 11u64;
        let r2 = 12u64;
        svc.searches.insert(MusicSource::Netease, SearchSlot { request_id: r2, loading: true, query: "new".into(), tracks: Vec::new(), error: None, cancel: None });
        let rev0 = svc.revision();
        svc.handle_event(SourceWorkerEvent::Search { request_id: r1, source: MusicSource::Netease, result: Ok(vec![make_track(1)]) });
        assert_eq!(svc.search_slot(MusicSource::Netease).unwrap().tracks.len(), 0);
        assert!(svc.search_slot(MusicSource::Netease).unwrap().loading);
        assert_eq!(svc.revision(), rev0);

        svc.handle_event(SourceWorkerEvent::Search { request_id: r2, source: MusicSource::Netease, result: Ok(vec![make_track(2), make_track(3)]) });
        assert_eq!(svc.search_slot(MusicSource::Netease).unwrap().tracks.len(), 2);
        assert!(!svc.search_slot(MusicSource::Netease).unwrap().loading);
        assert!(svc.revision() > rev0);
    }

    #[test]
    fn qr_session_and_lyric_stale_filtering_work() {
        let mut svc = SourceService::new();
        svc.qr.session_id = 50;
        svc.handle_event(SourceWorkerEvent::QrPng { session_id: 49, png: vec![1, 2] });
        assert!(svc.qr.png.is_none());
        svc.handle_event(SourceWorkerEvent::QrPng { session_id: 50, png: vec![9, 8] });
        assert_eq!(svc.qr.png.as_deref(), Some(&[9u8, 8u8][..]));

        let t = make_track(88);
        let key = track_cache_key(&t);
        svc.latest_lyric_req.insert(key.clone(), 102);
        svc.handle_event(SourceWorkerEvent::Lyrics { request_id: 101, track_key: key.clone(), source: MusicSource::Netease, result: Ok(None) });
        assert!(svc.cached_lyrics(&t).is_none());
        svc.handle_event(SourceWorkerEvent::Lyrics { request_id: 102, track_key: key, source: MusicSource::Netease, result: Ok(None) });
        assert!(svc.cached_lyrics(&t).is_some());
    }
}
