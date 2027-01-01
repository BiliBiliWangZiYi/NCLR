//! Port of upstream `Library.kt` data cache plus the data-fetch half of `MusicScreen` navigation.
//!
//! Every `MusicSourceApi` call runs on the shared `WorkerPool`; results arrive through an
//! in-process `Arc<Mutex<Vec<LibraryEvent>>>` inbox and are applied on the main thread in `poll`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use crate::app_event::WorkerEvent;
use crate::music::model::{Artist, Playlist, Track};
use crate::music::model::MusicSource;
use crate::sources::{global_sources, MusicSourceApi};
use crate::workers::WorkerPool;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn album_cache_key(source: MusicSource, native_or_id: &str) -> String {
    format!("{}:{native_or_id}", source.key())
}

pub fn artist_name_key(source: MusicSource, name: &str) -> String {
    format!("{}:name:{name}", source.key())
}

pub fn artist_id_key(source: MusicSource, id: &str) -> String {
    format!("{}:id:{id}", source.key())
}

#[derive(Debug, Clone)]
pub struct AddRow {
    pub playlist: Playlist,
    pub state: u8, // 0 = idle, 1 = adding, 2 = done
}

enum LibraryEvent {
    Playlists(MusicSource, Vec<Playlist>),
    Recommend(MusicSource, Vec<Playlist>),
    Charts(MusicSource, Vec<Playlist>),
    SavedAlbums(MusicSource, Vec<Playlist>),
    Tracks { source: MusicSource, id: i64, list_key: String, serial: u64, tracks: Vec<Track> },
    Search { generation: u64, query: String, tracks: Vec<Track> },
    Artist { key: String, artist: Option<Artist>, albums: Vec<Playlist>, failed: bool },
    ArtistResolved { name_key: String, id: String, pending_open: Option<(MusicSource, String)> },
    AlbumOf { request_serial: u64, album: Option<Playlist> },
    AddTargets { source: MusicSource, items: Vec<Playlist> },
    LikeResult { track: Track, desired: bool, ok: bool, message: String },
    AddResult { playlist_id: i64, ok: bool },
}

#[derive(Default)]
struct LibraryShared {
    inbox: Vec<LibraryEvent>,
}

pub struct LibraryData {
    pub source: MusicSource,
    pub playlists: Vec<Playlist>,
    pub recommend: Vec<Playlist>,
    pub charts: Vec<Playlist>,
    pub albums: Vec<Playlist>,
    pub albums_loaded: bool,
    pub albums_loading: bool,
    pub tracks_by_id: HashMap<i64, Vec<Track>>,
    pub loading_tracks: HashSet<i64>,
    pub loading_percent: HashMap<i64, f32>,
    pub tracks: Vec<Track>,
    pub tracks_list_key: String,
    pub loading_playlist_id: Option<i64>,
    pub artists: Vec<Artist>,
    pub artist_info: Option<Artist>,
    pub artist_albums: Vec<Playlist>,
    pub artist_loading: bool,
    pub artist_failed: bool,
    pub artist_key_loaded: String,
    pub artist_ids: HashMap<String, String>,
    artist_resolving: HashSet<String>,
    artist_failed_ids: HashSet<String>,
    pub add_targets: Vec<Playlist>,
    pub add_rows: Vec<AddRow>,
    pub add_targets_source: Option<MusicSource>,
    add_targets_loading: bool,
    pub search_results: Vec<Track>,
    pub searching: bool,
    search_query: String,
    search_gen: u64,
    track_serial: u64,
    pub status: String,
    status_until_ms: u64,
    liked_overrides: HashMap<String, bool>,
    liked_check_at: HashMap<String, u64>,
    pub liking: bool,
    track_serial_album: u64,
    nav: super::nav::ScreenState,
    inbox: Arc<Mutex<Vec<LibraryEvent>>>,
    dirty_lists: HashSet<String>,
    dirty_reset_scroll: bool,
    dirty_reset_grid_scroll: bool,
}

impl LibraryData {
    pub fn new(initial_source: MusicSource) -> Self {
        Self {
            source: initial_source,
            playlists: Vec::new(),
            recommend: Vec::new(),
            charts: Vec::new(),
            albums: Vec::new(),
            albums_loaded: false,
            albums_loading: false,
            tracks_by_id: HashMap::new(),
            loading_tracks: HashSet::new(),
            loading_percent: HashMap::new(),
            tracks: Vec::new(),
            tracks_list_key: String::new(),
            loading_playlist_id: None,
            artists: Vec::new(),
            artist_info: None,
            artist_albums: Vec::new(),
            artist_loading: false,
            artist_failed: false,
            artist_key_loaded: String::new(),
            artist_ids: HashMap::new(),
            artist_resolving: HashSet::new(),
            artist_failed_ids: HashSet::new(),
            add_targets: Vec::new(),
            add_rows: Vec::new(),
            add_targets_source: None,
            add_targets_loading: false,
            search_results: Vec::new(),
            searching: false,
            search_query: String::new(),
            search_gen: 0,
            track_serial: 0,
            status: String::new(),
            status_until_ms: 0,
            liked_overrides: HashMap::new(),
            liked_check_at: HashMap::new(),
            liking: false,
            track_serial_album: 0,
            nav: super::nav::ScreenState::default(),
            inbox: Arc::new(Mutex::new(Vec::new())),
            dirty_lists: HashSet::new(),
            dirty_reset_scroll: false,
            dirty_reset_grid_scroll: false,
        }
    }

    pub fn nav(&self) -> &super::nav::ScreenState { &self.nav }
    pub fn nav_mut(&mut self) -> &mut super::nav::ScreenState { &mut self.nav }

    pub fn take_dirty_scroll_flags(&mut self) -> (HashSet<String>, bool, bool) {
        (
            std::mem::take(&mut self.dirty_lists),
            std::mem::replace(&mut self.dirty_reset_scroll, false),
            std::mem::replace(&mut self.dirty_reset_grid_scroll, false),
        )
    }

    pub fn clear_filter(&mut self) {
        self.dirty_lists.insert("__filter__".to_owned());
    }

    pub fn notify(&mut self, msg: impl Into<String>, now_ms: u64) {
        self.status = msg.into();
        self.status_until_ms = now_ms.saturating_add(3200);
    }

    fn submit<F>(&self, pool: &WorkerPool<WorkerEvent>, inbox: &Arc<Mutex<Vec<LibraryEvent>>>, f: F)
    where
        F: FnOnce(&Arc<Mutex<Vec<LibraryEvent>>>) + Send + 'static,
    {
        let shared_inbox = Arc::clone(inbox);
        let push_handle = Arc::clone(&inbox);
        let res = pool.submit(move |_job| {
            f(&push_handle);
            Ok(())
        });
        if res.is_err() {
            // Pool saturated: push a lightweight warning rather than dropping silently.
            lock(&shared_inbox).push(LibraryEvent::AddResult { playlist_id: -1, ok: false });
        }
    }

    pub fn sync_source(&mut self, source: MusicSource) {
        if self.source != source {
            self.source = source;
            self.artist_ids.clear();
            self.artist_failed_ids.clear();
            self.albums.clear();
            self.albums_loaded = false;
            self.tracks_by_id.clear();
            self.add_targets.clear();
            self.add_targets_source = None;
            self.add_rows.clear();
        }
    }

    pub fn refresh_all(&mut self, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        self.sync_source(source);
        let api = global_sources().api(source);
        let warn = api.library_warning();
        if !warn.is_empty() {
            self.status = warn;
        }
        self.fetch_playlists(source, pool);
        self.fetch_recommend(source, pool);
        self.fetch_charts(source, pool);
        self.load_albums(source, true, pool);
    }

    pub fn fetch_playlists(&self, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        let api = global_sources().api(source);
        let inbox = self.inbox.clone();
        self.submit(pool, &self.inbox, move |tx| {
            let list = api.playlists().unwrap_or_default();
            lock(tx).push(LibraryEvent::Playlists(source, list));
        });
        let _ = inbox;
    }

    pub fn fetch_recommend(&mut self, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        let api = global_sources().api(source);
        self.submit(pool, &self.inbox, move |tx| {
            let list = api.recommend().unwrap_or_default();
            lock(tx).push(LibraryEvent::Recommend(source, list));
        });
    }

    pub fn fetch_charts(&mut self, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        let api = global_sources().api(source);
        self.submit(pool, &self.inbox, move |tx| {
            let list = api.charts().unwrap_or_default();
            lock(tx).push(LibraryEvent::Charts(source, list));
        });
    }

    pub fn load_albums(&mut self, source: MusicSource, force: bool, pool: &WorkerPool<WorkerEvent>) {
        if self.albums_loading || (self.albums_loaded && !force) {
            return;
        }
        let api = global_sources().api(source);
        if !api.has_saved_albums() {
            self.albums_loaded = true;
            return;
        }
        self.albums_loading = true;
        self.submit(pool, &self.inbox, move |tx| {
            let list = api.saved_albums().unwrap_or_default();
            lock(tx).push(LibraryEvent::SavedAlbums(source, list));
        });
    }

    pub fn load_tracks(&mut self, source: MusicSource, id: i64, refresh: bool, list_key: String, pool: &WorkerPool<WorkerEvent>) {
        if self.tracks_list_key != list_key {
            self.tracks.clear();
            self.tracks_list_key = list_key.clone();
        }
        if let Some(cached) = self.tracks_by_id.get(&id).cloned() {
            self.tracks = cached;
        }
        let cached_exists = self.tracks_by_id.get(&id).map(|t| !t.is_empty()).unwrap_or(false);
        if !refresh && cached_exists {
            self.loading_playlist_id = None;
            return;
        }
        if self.loading_tracks.contains(&id) && !refresh {
            return;
        }
        self.track_serial = self.track_serial.wrapping_add(1);
        let serial = self.track_serial;
        self.loading_tracks.insert(id);
        self.loading_playlist_id = Some(id);
        self.loading_percent.insert(id, 0.15);
        let api = global_sources().api(source);
        self.submit(pool, &self.inbox, move |tx| {
            let tracks = api.playlist_tracks(id).unwrap_or_default();
            lock(tx).push(LibraryEvent::Tracks { source, id, list_key, serial, tracks });
        });
    }

    pub fn invalidate_tracks(&mut self, ids: impl IntoIterator<Item = i64>, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        for id in ids {
            let had = self.tracks_by_id.remove(&id).is_some();
            self.dirty_lists.insert(format!("pl:{id}"));
            if had && self.tracks_list_key == format!("pl:{id}") {
                self.tracks.clear();
            }
        }
        if self.nav.library_mode {
            if let Some(opened) = self.nav.opened.clone() {
                self.load_tracks(source, opened.id, true, format!("pl:{}", opened.id), pool);
            }
        }
    }

    pub fn start_search(&mut self, query: &str, pool: &WorkerPool<WorkerEvent>) {
        let q = query.trim().to_owned();
        if q.is_empty() {
            self.search_results.clear();
            self.searching = false;
            return;
        }
        self.search_gen = self.search_gen.wrapping_add(1);
        let generation = self.search_gen;
        self.searching = true;
        self.search_query = q.clone();
        let api = global_sources().api(self.source);
        self.submit(pool, &self.inbox, move |tx| {
            let res = api.search(&q, &|| false).unwrap_or_default();
            lock(tx).push(LibraryEvent::Search { generation: generation, query: q, tracks: res });
        });
    }

    /// Port of `Library.artistIdFor` / `MusicScreen` artist resolution. If id is unknown and
    /// `open_when_resolved` is set, opens the artist page when the lookup succeeds.
    pub fn artist_id_for(&mut self, source: MusicSource, name: &str, open_when_resolved: bool, pool: &WorkerPool<WorkerEvent>) -> Option<String> {
        if !global_sources().api(source).has_artists() || name.trim().is_empty() {
            return None;
        }
        let nkey = artist_name_key(source, name);
        if let Some(id) = self.artist_ids.get(&nkey) {
            return if id.is_empty() { None } else { Some(id.clone()) };
        }
        if self.artist_resolving.insert(nkey.clone()) {
            let api = global_sources().api(source);
            let name_owned = name.to_owned();
            let inbox = self.inbox.clone();
            self.submit(pool, &self.inbox, move |tx| {
                let id = api.find_artist(&name_owned).unwrap_or_default();
                lock(tx).push(LibraryEvent::ArtistResolved {
                    name_key: nkey,
                    id,
                    pending_open: open_when_resolved.then_some((source, name_owned)),
                });
            });
        }
        None
    }

    pub fn load_artist_by_name_or_id(&mut self, source: MusicSource, name: &str, id: &str, pool: &WorkerPool<WorkerEvent>) {
        let resolved_id = if id.is_empty() { self.artist_id_for(source, name, false, pool) } else { Some(id.to_owned()) };
        let key = match &resolved_id {
            Some(rid) if !rid.is_empty() => artist_id_key(source, rid),
            _ => artist_name_key(source, name),
        };
        if self.artist_key_loaded != key {
            self.artists.clear();
            self.artist_albums.clear();
            self.artist_info = None;
            self.artist_failed = false;
            self.artist_loading = true;
            self.artist_key_loaded = key.clone();
        }
        if self.artist_failed {
            return;
        }
        let Some(rid) = resolved_id.filter(|s| !s.is_empty()) else {
            self.artist_loading = false;
            if self.artist_resolving.contains(&artist_name_key(source, name)) {
                self.artist_loading = true;
            }
            return;
        };
        let idkey = artist_id_key(source, &rid);
        if self.artist_failed_ids.contains(&idkey) {
            self.artist_failed = true;
            self.artist_loading = false;
            return;
        }
        if self.artist_key_loaded != idkey {
            self.artist_key_loaded = idkey.clone();
            self.artists.clear();
            self.artist_albums.clear();
        }
        self.artist_loading = true;
        let api = global_sources().api(source);
        self.submit(pool, &self.inbox, move |tx| {
            let artist = api.artist(&rid).ok().flatten();
            let albums = api.artist_albums(&rid).unwrap_or_default();
            let failed = artist.is_none();
            lock(tx).push(LibraryEvent::Artist { key: idkey, artist, albums, failed });
        });
    }

    pub fn retry_artist(&mut self, pool: &WorkerPool<WorkerEvent>) {
        self.artist_failed = false;
        self.artist_failed_ids.clear();
        self.artist_key_loaded.clear();
        if let Some(ar) = self.nav.artist.clone() {
            self.load_artist_by_name_or_id(ar.source, &ar.name, &ar.id, pool);
        }
    }

    pub fn request_album_of(&mut self, track: &Track, pool: &WorkerPool<WorkerEvent>) -> Option<Playlist> {
        self.track_serial_album = self.track_serial_album.wrapping_add(1);
        let serial = self.track_serial_album;
        // Synchronous cache check on common album_name is insufficient without album id; run async.
        let api = global_sources().api(track.source);
        let t = track.clone();
        self.submit(pool, &self.inbox, move |tx| {
            let album = api.album_of(&t).ok().flatten();
            lock(tx).push(LibraryEvent::AlbumOf { request_serial: serial, album });
        });
        None
    }

    pub fn load_add_targets(&mut self, source: MusicSource, force: bool, pool: &WorkerPool<WorkerEvent>) {
        if self.add_targets_loading || (self.add_targets_source == Some(source) && !force) {
            self.rebuild_add_rows();
            return;
        }
        let api = global_sources().api(source);
        if !api.can_add_to_playlist() {
            self.add_targets.clear();
            self.add_targets_source = Some(source);
            self.rebuild_add_rows();
            return;
        }
        self.add_targets_loading = true;
        self.submit(pool, &self.inbox, move |tx| {
            let list = api.editable_playlists().unwrap_or_default();
            lock(tx).push(LibraryEvent::AddTargets { source, items: list });
        });
    }

    fn rebuild_add_rows(&mut self) {
        self.add_rows = self.add_targets.iter().map(|p| AddRow { playlist: p.clone(), state: 0 }).collect();
    }

    pub fn is_liked(&self, track: &Track) -> bool {
        let k = track.key();
        self.liked_overrides.get(&k).copied().unwrap_or(false)
    }

    pub fn check_liked(&mut self, track: &Track, now_ms: u64, pool: &WorkerPool<WorkerEvent>) {
        let k = track.key();
        let last = self.liked_check_at.get(&k).copied().unwrap_or(0);
        if now_ms.saturating_sub(last) < 30_000 {
            return;
        }
        let api = global_sources().api(track.source);
        if !api.can_like() {
            return;
        }
        self.liked_check_at.insert(k, now_ms);
        let t = track.clone();
        self.submit(pool, &self.inbox, move |tx| {
            let liked = api.liked_state(&t);
            lock(tx).push(LibraryEvent::LikeResult { track: t, desired: liked, ok: true, message: String::new() });
        });
    }

    pub fn toggle_like(&mut self, track: &Track, now_ms: u64, pool: &WorkerPool<WorkerEvent>) {
        if self.liking {
            return;
        }
        let api = global_sources().api(track.source);
        if !api.can_like() {
            self.notify("This source does not support liking songs.", now_ms);
            return;
        }
        let like = !self.is_liked(track);
        self.liked_overrides.insert(track.key(), like);
        self.liked_check_at.insert(track.key(), now_ms);
        self.liking = true;
        let t = track.clone();
        self.submit(pool, &self.inbox, move |tx| {
            let r = api.set_liked(&t, like);
            let (ok, msg) = match r {
                Ok(()) => (true, String::new()),
                Err(e) => (false, e.to_string()),
            };
            lock(tx).push(LibraryEvent::LikeResult { track: t, desired: like, ok, message: msg });
        });
    }

    pub fn add_to_playlist(&mut self, row_idx: usize, track: &Track, source: MusicSource, now_ms: u64, pool: &WorkerPool<WorkerEvent>) {
        if row_idx >= self.add_rows.len() || self.add_rows[row_idx].state == 1 {
            return;
        }
        let pl = self.add_rows[row_idx].playlist.clone();
        self.add_rows[row_idx].state = 1;
        let api = global_sources().api(source);
        let t = track.clone();
        let pl_id = pl.id;
        let now = now_ms;
        self.submit(pool, &self.inbox, move |tx| {
            let r = api.add_to_playlist(&pl, &t);
            lock(tx).push(LibraryEvent::AddResult { playlist_id: pl_id, ok: r.unwrap_or(false) });
        });
        let _ = now;
    }

    // ------------------------------------------------------------ navigation (MusicScreen.kt)

    pub fn go(&mut self, page: super::nav::Page) {
        if page != super::nav::Page::Settings && page != self.nav.page {
            self.dirty_reset_grid_scroll = true;
        }
        self.nav.page = page;
        if page == super::nav::Page::Playlist && self.nav.library_mode {
            self.nav.trail.clear();
        }
    }

    pub fn go_back(&mut self) {
        use super::nav::Page;
        if self.nav.page == Page::Settings {
            self.nav.page = self.nav.settings_back;
            return;
        }
        if let Some(b) = self.nav.back_page.take() {
            self.nav.page = b;
            return;
        }
        let snap = self.nav.trail.pop();
        if let Some(s) = snap {
            if self.nav.opened.as_ref().map(|o| o.id) != s.opened.as_ref().map(|o| o.id) {
                self.clear_filter();
            }
            self.nav.apply_snapshot(&s);
            self.dirty_reset_scroll = true;
            self.dirty_reset_grid_scroll = true;
        } else if self.nav.page == Page::Artist {
            self.go(Page::Home);
        }
    }

    pub fn go_back_or_home(&mut self) {
        if self.nav.back_page.is_some() {
            self.go_back();
        } else {
            self.go(super::nav::Page::Home);
        }
    }

    pub fn open_artist(&mut self, ref_: super::nav::ArtistRef, source_selected: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        let api = global_sources().api(ref_.source);
        if ref_.source != source_selected || !api.has_artists() {
            return;
        }
        if self.nav.page == super::nav::Page::Artist {
            if let Some(cur) = &self.nav.artist {
                if cur.source == ref_.source && ((!ref_.id.is_empty() && cur.id == ref_.id) || (ref_.id.is_empty() && cur.name == ref_.name)) {
                    return;
                }
            }
        }
        if self.nav.page == super::nav::Page::Settings {
            self.nav.page = self.nav.settings_back;
        }
        self.nav.push_trail();
        self.clear_filter();
        self.nav.page = super::nav::Page::Artist;
        self.nav.artist = Some(ref_.clone());
        self.nav.back_page = None;
        self.dirty_reset_scroll = true;
        self.dirty_reset_grid_scroll = true;
        self.load_artist_by_name_or_id(ref_.source, &ref_.name, &ref_.id, pool);
    }

    fn sync_library_tab(&mut self, p: &Playlist) {
        let tab = if p.album { 2 } else if p.owned { 0 } else { 1 };
        if tab != self.nav.library_tab {
            self.nav.library_tab = tab;
            self.dirty_lists.insert(format!("reveal:{}", p.id));
        }
    }

    pub fn open_playlist(&mut self, p: &Playlist, from: Option<super::nav::Page>, library: bool, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        let from_artist = !library && from == Some(super::nav::Page::Artist);
        if from_artist {
            self.nav.push_trail();
        }
        if self.nav.opened.as_ref().map(|o| o.id) != Some(p.id) {
            self.clear_filter();
        }
        if library {
            self.nav.trail.clear();
            self.nav.artist = None;
            self.nav.last_library = Some(p.clone());
            self.sync_library_tab(p);
        }
        self.nav.library_mode = library;
        self.nav.opened = Some(p.clone());
        self.nav.page = super::nav::Page::Playlist;
        self.nav.back_page = if from_artist || library { None } else { from };
        self.dirty_reset_scroll = true;
        self.dirty_lists.insert("reset_coverflow".to_owned());
        let refresh = p.owned && self.tracks_by_id.contains_key(&p.id);
        self.load_tracks(source, p.id, refresh, format!("pl:{}", p.id), pool);
    }

    pub fn open_album_result(&mut self, album: &Playlist, pool: &WorkerPool<WorkerEvent>) {
        if self.nav.page == super::nav::Page::Playlist && self.nav.opened.as_ref().map(|o| o.id) == Some(album.id) {
            return;
        }
        if self.nav.page == super::nav::Page::Settings {
            self.nav.page = self.nav.settings_back;
        }
        self.nav.push_trail();
        self.open_playlist(album, None, false, album_source(album), pool);
    }

    pub fn open_library(&mut self, source: MusicSource, pool: &WorkerPool<WorkerEvent>) {
        if self.nav.page == super::nav::Page::Playlist && self.nav.library_mode {
            return;
        }
        let last = self.nav.last_library.clone().or_else(|| self.playlists.iter().find(|p| !p.album).cloned()).or_else(|| self.albums.first().cloned());
        if let Some(p) = last {
            self.open_playlist(&p, None, true, source, pool);
            return;
        }
        self.clear_filter();
        self.nav.page = super::nav::Page::Playlist;
        self.nav.library_mode = true;
        self.nav.opened = None;
        self.nav.back_page = None;
        self.nav.trail.clear();
        self.nav.artist = None;
    }

    pub fn do_search(&mut self, query: &str, pool: &WorkerPool<WorkerEvent>) {
        let q = query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        self.clear_filter();
        if self.nav.page != super::nav::Page::Search {
            self.nav.back_page = Some(self.nav.page);
        }
        self.nav.page = super::nav::Page::Search;
        self.dirty_reset_scroll = true;
        self.dirty_lists.insert("reset_coverflow".to_owned());
        self.nav.last_query = q.clone();
        self.start_search(&q, pool);
    }

    pub fn toggle_settings(&mut self) {
        if self.nav.page == super::nav::Page::Settings {
            self.nav.page = self.nav.settings_back;
        } else {
            self.nav.settings_back = self.nav.page;
            self.nav.page = super::nav::Page::Settings;
            self.dirty_reset_scroll = true;
        }
    }

    pub fn toggle_cover_view(&mut self) {
        self.nav.cover_view = !self.nav.cover_view;
        self.dirty_lists.insert("cover_view_changed".to_owned());
    }

    // ------------------------------------------------------------ main-thread event drain

    pub fn poll(&mut self, now_ms: u64, pool: &WorkerPool<WorkerEvent>) {
        let events: Vec<LibraryEvent> = {
            let mut q = lock(&self.inbox);
            q.drain(..).collect()
        };
        for ev in events {
            match ev {
                LibraryEvent::Playlists(src, list) => {
                    if src == self.source {
                        self.playlists = list;
                        // If on Library tab with nothing opened yet, open the remembered/first playlist.
                        if self.nav.page == super::nav::Page::Playlist && self.nav.library_mode && self.nav.opened.is_none() {
                            if let Some(first) = self.playlists.iter().find(|p| p.album == (self.nav.library_tab == 2)).cloned() {
                                self.open_playlist(&first, None, true, src, pool);
                            }
                        }
                    }
                }
                LibraryEvent::Recommend(src, list) => {
                    if src == self.source { self.recommend = list; }
                }
                LibraryEvent::Charts(src, list) => {
                    if src == self.source { self.charts = list; }
                }
                LibraryEvent::SavedAlbums(src, list) => {
                    self.albums_loading = false;
                    if src == self.source {
                        self.albums = list;
                        self.albums_loaded = true;
                        if self.nav.page == super::nav::Page::Playlist && self.nav.library_mode && self.nav.library_tab == 2 {
                            if let Some(first) = self.albums.first().cloned() {
                                if self.nav.opened.is_none() {
                                    self.open_playlist(&first, None, true, src, pool);
                                }
                            }
                        }
                    }
                }
                LibraryEvent::Tracks { source: _, id, list_key, serial, tracks } => {
                    self.tracks_by_id.insert(id, tracks.clone());
                    self.loading_tracks.remove(&id);
                    self.loading_percent.remove(&id);
                    if self.loading_playlist_id == Some(id) {
                        self.loading_playlist_id = None;
                    }
                    if list_key == self.tracks_list_key {
                        self.tracks = tracks;
                    }
                    let _ = serial;
                }
                LibraryEvent::Search { generation, query: _, tracks } => {
                    if generation == self.search_gen {
                        self.search_results = tracks;
                        self.searching = false;
                    }
                }
                LibraryEvent::Artist { key, artist, albums, failed } => {
                    let matches = key == self.artist_key_loaded || self.nav.artist.as_ref().map(|a| artist_id_key(a.source, &a.id) == key).unwrap_or(false);
                    if matches {
                        self.artist_loading = false;
                        if failed {
                            self.artist_failed = true;
                            self.artist_failed_ids.insert(key);
                        } else {
                            self.artist_failed = false;
                            self.artist_albums = albums;
                            self.artist_info = artist.clone();
                            self.artists = artist.into_iter().collect();
                        }
                    }
                }
                LibraryEvent::ArtistResolved { name_key, id, pending_open } => {
                    self.artist_resolving.remove(&name_key);
                    self.artist_ids.insert(name_key, id.clone());
                    if let Some((src, name)) = pending_open {
                        if !id.is_empty() {
                            let ar = super::nav::ArtistRef { source: src, id: id.clone(), name };
                            self.open_artist(ar, self.source, pool);
                        } else {
                            self.notify("Artist page is unavailable for this artist.", now_ms);
                        }
                    }
                    // Refresh artist page if it was waiting on this name key.
                    if self.nav.page == super::nav::Page::Artist {
                        if let Some(ar) = self.nav.artist.clone() {
                            if ar.id.is_empty() {
                                self.load_artist_by_name_or_id(ar.source, &ar.name, &id, pool);
                            }
                        }
                    }
                }
                LibraryEvent::AlbumOf { request_serial, album } => {
                    if request_serial == self.track_serial_album {
                        if let Some(a) = album {
                            self.open_playlist(&a, None, false, self.source, pool);
                        } else {
                            self.notify("Could not find the album of this song.", now_ms);
                        }
                    }
                }
                LibraryEvent::AddTargets { source, items } => {
                    self.add_targets_loading = false;
                    self.add_targets_source = Some(source);
                    self.add_targets = items;
                    self.rebuild_add_rows();
                }
                LibraryEvent::LikeResult { track, desired, ok, message } => {
                    self.liking = false;
                    if !ok {
                        self.liked_overrides.insert(track.key(), !desired);
                        self.notify(if message.is_empty() {
                            if desired { "Could not add to Liked songs. Please retry.".to_owned() } else { "Could not remove from Liked songs. Please retry.".to_owned() }
                        } else { message }, now_ms);
                    } else {
                        let owned_ids: Vec<i64> = self.playlists.iter().filter(|p| p.owned).map(|p| p.id).collect();
                        for id in owned_ids {
                            self.dirty_lists.insert(format!("pl:{id}"));
                        }
                    }
                }
                LibraryEvent::AddResult { playlist_id, ok } => {
                    for row in &mut self.add_rows {
                        if row.playlist.id == playlist_id {
                            row.state = if ok { 2 } else { 0 };
                        }
                    }
                    if playlist_id == -1 {
                        self.notify("Background task queue is busy. Please try again.", now_ms);
                    } else if ok {
                        self.notify("Added to playlist.", now_ms);
                    } else {
                        self.notify("Could not add to playlist (it may already be there).", now_ms);
                    }
                }
            }
        }
        if !self.status.is_empty() && now_ms >= self.status_until_ms && self.status_until_ms != 0 {
            self.status.clear();
            self.status_until_ms = 0;
        }
    }

    /// Cache of `Artist` header details for the open artist page.
    pub fn artist_detail(&self) -> Option<&Artist> { self.artist_info.as_ref() }

    pub fn clear_liked_caches_for_test(&mut self) {
        self.liked_overrides.clear();
        self.liked_check_at.clear();
    }
}

fn album_source(p: &Playlist) -> MusicSource { let _ = p; global_sources().selected() }

pub fn _unused_vecdeque(_q: &VecDeque<u8>) -> bool { false }
