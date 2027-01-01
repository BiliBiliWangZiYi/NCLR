//! Root music screen (`MusicScreen.kt` counterpart): window chrome, page routing, player bar,
//! popups, track menu, login QR dialog, color picker, keyboard/pointer dispatch and action execution.

pub mod action;
pub mod anim;
pub mod canvas;
pub mod context;
pub mod cover;
pub mod geom;
pub mod icons;
pub mod library;
pub mod lyric_karaoke;
pub mod nav;
pub mod pages;
pub mod textfield;
pub mod theme;
pub mod widgets;

use std::collections::HashMap;

use mod_api::DrawContext;

use crate::app_event::QrLoginKind;
use crate::audio::eq::EQ_PRESETS;
use crate::audio::tuning::{SoundTuning, TuningSetting};
use crate::audio::PlayState;
use crate::i18n;
use crate::keys;
use crate::music::model::{AudioQuality, MusicSource, Track};
use crate::sources::global_sources;
use crate::ui::action::{Action, DragState, FieldId, PopupKind, ServerTab, TrackMenuOp, EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP};
use crate::ui::anim::{approach, ease_out};
use crate::ui::canvas::{HitRegion, Ui};
use crate::ui::context::{ActionEnv, RenderCtx, UiDeps};
use crate::ui::cover::CoverCache;
use crate::ui::geom::Rect;
use crate::ui::library::LibraryData;
use crate::ui::nav::{Page};
use crate::ui::pages::dialogs::{track_link, TrackMenuState};
use crate::ui::pages::now_playing::NowPlayingState;
use crate::ui::pages::party::PartyState;
use crate::ui::pages::player_bar::PlayerBarState;
use crate::ui::pages::playlist_rail::RailState;
use crate::ui::pages::settings::{hex_to_rgb8, ColorDialogState, SettingsState};
use crate::ui::pages::top_bar::TopBarState;
use crate::ui::pages::tracks::TracksState;
use crate::ui::pages::{artist, dialogs, grid, home, now_playing, party, player_bar, playlist_rail, settings, top_bar, tracks};
use crate::ui::textfield::{FieldOutcome, TextField};
use crate::ui::theme::{Accent, ColorF};

pub const MIN_WIN_W: f32 = 860.0;
pub const MIN_WIN_H: f32 = 470.0;
pub const TOP_BAR_H: f32 = 44.0;
pub const BAR_H: f32 = 64.0;
pub const EDGE_GRAB: f32 = 6.0;

/// Computes logical window rectangle from persisted normalized `windowX/Y/W/H` values.
pub fn window_rect_from_norm(lw: f32, lh: f32, wx: f32, wy: f32, ww: f32, wh: f32) -> Rect {
    let lw = lw.max(320.0);
    let lh = lh.max(240.0);
    let (w, h) = if ww <= 0.02 || wh <= 0.02 {
        ((lw * 0.92).min(960.0), (lh * 0.90).min(640.0))
    } else {
        (ww * lw, wh * lh)
    };
    let max_w = (lw - 8.0).max(240.0);
    let max_h = (lh - 8.0).max(200.0);
    let w = w.clamp(240.0, max_w);
    let h = h.clamp(200.0, max_h);
    let x = if ww <= 0.02 || wx <= 0.0 { (lw - w) * 0.5 } else { (wx * lw).clamp(0.0, (lw - w).max(0.0)) };
    let y = if wh <= 0.02 || wy <= 0.0 { (lh - h) * 0.5 } else { (wy * lh).clamp(0.0, (lh - h).max(0.0)) };
    Rect::new(x.max(0.0), y.max(0.0), w, h)
}

pub fn norm_from_window(r: Rect, lw: f32, lh: f32) -> (f32, f32, f32, f32) {
    let lw = lw.max(1.0);
    let lh = lh.max(1.0);
    (
        (r.x / lw).clamp(0.0, 1.0),
        (r.y / lh).clamp(0.0, 1.0),
        (r.w / lw).clamp(0.1, 1.0),
        (r.h / lh).clamp(0.1, 1.0),
    )
}

pub struct MusicUi {
    pub library: LibraryData,
    pub covers: CoverCache,
    pub accent: Accent,
    pub top: TopBarState,
    pub bar: PlayerBarState,
    pub home: home::HomeState,
    pub tracks: TracksState,
    pub rail: RailState,
    pub party: PartyState,
    pub settings_view: SettingsState,
    pub np: NowPlayingState,
    pub track_menu: TrackMenuState,
    pub login_visible: bool,
    pub login_source_tab: MusicSource,
    pub source_menu_open: bool,
    pub active_popup: Option<PopupKind>,
    pub window: Rect,
    pub window_initialized: bool,
    pub last_lw: f32,
    pub last_lh: f32,
    pub font_scale: f32,
    pub lang: i32,
    pub lang_override: Option<i32>,
    pub scrolls: HashMap<String, f32>,
    pub scroll_targets: HashMap<String, f32>,
    pub track_menu_add_scroll: f32,
    pub track_menu_add_target: f32,
    pub binding: Option<&'static str>,
    pub color_dialog: Option<ColorDialogState>,
    pub color_hex: TextField,
    pub color_sv_rect: Rect,
    pub color_hue_rect: Rect,
    pub last_hits: Vec<HitRegion>,
    pub last_sliders: Vec<(Rect, DragState)>,
    pub modal_hit_start: usize,
    pub drag: DragState,
    pub last_mouse: (f32, f32),
    pub lyric_req_at: HashMap<String, u64>,
    pub last_page_sig: String,
    pub page_at_ms: u64,
    pub open_started_ms: u64,
    pub closing_since_ms: Option<u64>,
    pub pending_close: bool,
    pub update_status: String,
    pub last_party_fetch_ms: u64,
    pub last_party_tab: ServerTab,
    pub last_qr_session: u64,
    pub version: String,
    pub tuning_dirty_at: Option<u64>,
    pub last_seek_applied_ms: u64,
    pub last_frame_ms: u64,
}

impl MusicUi {
    pub fn new(initial_source: MusicSource, lang: i32, menu_font_size: i32) -> Self {
        Self {
            library: LibraryData::new(initial_source),
            covers: CoverCache::new(),
            accent: Accent::default(),
            top: TopBarState::default(),
            bar: PlayerBarState::default(),
            home: home::HomeState::default(),
            tracks: TracksState::default(),
            rail: RailState::default(),
            party: PartyState::default(),
            settings_view: SettingsState::default(),
            np: NowPlayingState::default(),
            track_menu: TrackMenuState::default(),
            login_visible: false,
            login_source_tab: initial_source,
            source_menu_open: false,
            active_popup: None,
            window: Rect::new(20.0, 20.0, 950.0, 630.0),
            window_initialized: false,
            last_lw: 1280.0,
            last_lh: 800.0,
            font_scale: (menu_font_size as f32 / 100.0).clamp(0.8, 1.2),
            lang,
            lang_override: None,
            scrolls: HashMap::new(),
            scroll_targets: HashMap::new(),
            track_menu_add_scroll: 0.0,
            track_menu_add_target: 0.0,
            binding: None,
            color_dialog: None,
            color_hex: TextField::new(9),
            color_sv_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            color_hue_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            last_hits: Vec::new(),
            last_sliders: Vec::new(),
            modal_hit_start: 0,
            drag: DragState::None,
            last_mouse: (0.0, 0.0),
            lyric_req_at: HashMap::new(),
            last_page_sig: String::new(),
            page_at_ms: crate::network::protocol::monotonic_ms(),
            open_started_ms: crate::network::protocol::monotonic_ms(),
            closing_since_ms: None,
            pending_close: false,
            update_status: String::new(),
            last_party_fetch_ms: 0,
            last_party_tab: ServerTab::Queue,
            last_qr_session: u64::MAX,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            tuning_dirty_at: None,
            last_seek_applied_ms: 0,
            last_frame_ms: 0,
        }
    }

    pub fn on_open(&mut self, now_ms: u64, deps: &UiDeps<'_>) {
        self.open_started_ms = now_ms;
        self.page_at_ms = now_ms;
        self.last_frame_ms = now_ms;
        self.closing_since_ms = None;
        self.pending_close = false;
        self.window_initialized = false;
        self.library.refresh_all(self.library.source, deps.pool);
    }

    pub fn request_close(&mut self, now_ms: u64) {
        if self.closing_since_ms.is_none() {
            self.closing_since_ms = Some(now_ms);
        }
    }

    pub fn tick_main(&mut self, host: &mut dyn mod_api::ClientHost, deps: &mut UiDeps<'_>) {
        let now_ms = deps.now_ms;
        let dt_ms = if self.last_frame_ms == 0 { 50.0 } else { (now_ms.saturating_sub(self.last_frame_ms)) as f32 }.clamp(1.0, 120.0);
        self.last_frame_ms = now_ms;

        self.library.poll(now_ms, deps.pool);
        let snap = deps.player.snapshot();
        let playing = snap.state == PlayState::Playing;
        self.home.tick_frame(dt_ms, playing, now_ms);
        self.np.tick(dt_ms, playing, now_ms);
        self.font_scale = (deps.config.tree().get_int("NeteaseMusic", "menuFontSize").unwrap_or(100) as f32 / 100.0).clamp(0.8, 1.2);

        let keys_list: Vec<String> = self.scroll_targets.keys().cloned().collect();
        for k in keys_list {
            let t = self.scroll_targets.get(&k).copied().unwrap_or(0.0).max(0.0);
            let c = self.scrolls.get(&k).copied().unwrap_or(0.0);
            let next = approach(c, t, 95.0, dt_ms);
            self.scrolls.insert(k, if (next - t).abs() < 0.35 { t } else { next });
        }
        self.track_menu_add_scroll = approach(self.track_menu_add_scroll, self.track_menu_add_target.max(0.0), 95.0, dt_ms);

        if let Some(t) = snap.current.as_ref() {
            let col = if t.cover_url.is_empty() { None } else { self.covers.accent_colors(&t.cover_url) };
            self.accent.tick(dt_ms, Some(&t.key()), col, now_ms);
        } else {
            self.accent.tick(dt_ms, None, None, now_ms);
        }

        self.covers.service_gpu_main_thread(host);

        if self.login_visible && self.last_qr_session != deps.sources.qr.session_id {
            self.last_qr_session = deps.sources.qr.session_id;
            self.covers.update_qr_png(deps.sources.qr.session_id, deps.sources.qr.png.as_deref());
        }

        if let Some(dirty_at) = self.tuning_dirty_at {
            if now_ms.saturating_sub(dirty_at) >= 500 {
                self.tuning_dirty_at = None;
                let _ = deps.pool.submit(move |_ctx| { let _ = SoundTuning::global().save_now(); Ok(()) });
            }
        }

        if self.library.nav().page == Page::Party && deps.server.available {
            let tab = self.party.tab;
            let tab_changed = tab != self.last_party_tab;
            self.last_party_tab = tab;
            if tab_changed || now_ms.saturating_sub(self.last_party_fetch_ms) >= 3000 {
                self.last_party_fetch_ms = now_ms;
                match tab {
                    ServerTab::Queue => deps.server.request_queue(deps.server.queue_page, now_ms),
                    ServerTab::History => deps.server.request_history(deps.server.history_page, now_ms),
                    _ => {}
                }
            }
        }

        if self.library.nav().page == Page::Playlist {
            if let Some(p) = self.library.nav().opened.clone() {
                let key = format!("pl_{}_{}", p.id, p.album);
                if self.library.tracks_list_key != key && self.library.loading_playlist_id != Some(p.id) {
                    self.library.load_tracks(self.library.source, p.id, false, key, deps.pool);
                }
            }
        }

        if let Some(t) = snap.current.as_ref() {
            let k = t.key();
            let need_req = match deps.sources.cached_lyrics(t) {
                Some(Ok(Some(_))) => false,
                _ => self.lyric_req_at.get(&k).map(|last| now_ms.saturating_sub(*last) >= 15_000).unwrap_or(true),
            };
            if need_req {
                self.lyric_req_at.insert(k, now_ms);
                deps.sources.request_lyrics(t, deps.pool, deps.inbox_tx);
            }
        }

        // Background home/recommend initial load when Home is open and empty
        if self.library.nav().page == Page::Home && self.library.recommend.is_empty() {
            self.library.fetch_recommend(self.library.source, deps.pool);
        }

        if let Some(start) = self.closing_since_ms {
            if now_ms.saturating_sub(start) >= 190 {
                self.pending_close = true;
            }
        }
    }

    fn content_rect(&self) -> Rect {
        let w = self.window;
        Rect::new(w.x, w.y + TOP_BAR_H, w.w, (w.h - TOP_BAR_H - BAR_H - 16.0).max(60.0))
    }

    fn bar_rect(&self) -> Rect {
        let w = self.window;
        Rect::new(w.x + 12.0, w.bottom() - BAR_H - 8.0, w.w - 24.0, BAR_H)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_screen(
        &mut self,
        draw: &mut dyn DrawContext,
        mouse_gui: [f32; 2],
        now_ms: u64,
        tree: &crate::config::tree::ConfigTree,
        modules: &crate::module_state::ModuleRegistry,
        sources: &crate::sources::service::SourceService,
        server: &crate::network::server_music::ServerMusic,
        player: &crate::audio::MusicPlayerHandle,
        pool: &crate::workers::WorkerPool<crate::app_event::WorkerEvent>,
        player_name: String,
    ) {
        let sz = draw.size();
        let lw = sz[0].max(320.0);
        let lh = sz[1].max(240.0);
        self.last_lw = lw;
        self.last_lh = lh;
        if !self.window_initialized {
            self.window = window_rect_from_norm(
                lw,
                lh,
                tree.get_float("NeteaseMusic", "windowX").unwrap_or(0.0),
                tree.get_float("NeteaseMusic", "windowY").unwrap_or(0.0),
                tree.get_float("NeteaseMusic", "windowW").unwrap_or(0.0),
                tree.get_float("NeteaseMusic", "windowH").unwrap_or(0.0),
            );
            self.window_initialized = true;
        } else if self.window.w > lw - 8.0 || self.window.h > lh - 8.0 || self.window.right() > lw || self.window.bottom() > lh {
            self.window = window_rect_from_norm(lw, lh, 0.0, 0.0, 0.0, 0.0);
        }

        let mut alpha = ease_out(((now_ms.saturating_sub(self.open_started_ms)) as f32 / 160.0).clamp(0.0, 1.0));
        if let Some(start) = self.closing_since_ms {
            alpha *= (1.0 - (now_ms.saturating_sub(start) as f32 / 180.0)).clamp(0.0, 1.0);
        }

        let snap = player.snapshot();
        let pos_ms = player.position_ms();
        let dur_ms = player.duration_ms();
        let playing = snap.state == PlayState::Playing;
        let track_key = snap.current.as_ref().map(|t| t.key());
        let page = self.library.nav().page;
        let page_sig = format!("{:?}_{:?}_{:?}_{}", page, self.library.nav().opened.as_ref().map(|p| p.id), self.library.nav().artist.as_ref().map(|a| &a.name), self.library.nav().last_query);
        if page_sig != self.last_page_sig {
            self.last_page_sig = page_sig;
            self.page_at_ms = now_ms;
        }

        let cover_cols = snap.current.as_ref().filter(|t| !t.cover_url.is_empty()).and_then(|t| self.covers.accent_colors(&t.cover_url));
        self.accent.tick(16.0, track_key.as_deref(), cover_cols, now_ms);
        let lyrics = snap.current.as_ref().and_then(|t| sources.cached_lyrics(t)).and_then(|r| r.as_ref().ok().and_then(|o| o.as_ref()));
        let spectrum = if playing || snap.state == PlayState::Paused { player.spectrum_at(pos_ms) } else { None };
        let beat_pulse = if playing { player.beat_pulse(pos_ms) } else { 0.0 };
        let lang = self.lang_override.unwrap_or(self.lang);

        let rctx = RenderCtx {
            pool,
            tree,
            sources,
            server,
            snap: snap.clone(),
            pos_ms,
            dur_ms,
            spectrum,
            beat_pulse,
            lyrics,
            lang,
            player_name,
        };

        let mut ui = Ui::new(draw, 1.0, self.font_scale, mouse_gui, now_ms, 16.0, self.page_at_ms, alpha, self.accent.color, self.accent.second);
        ui.lw = lw;
        ui.lh = lh;

        let win = self.window;
        ui.panel(win, theme::WINDOW_RADIUS);
        ui.line(win.right() - 14.0, win.bottom() - 5.0, win.right() - 5.0, win.bottom() - 14.0, 1.4, theme::TEXT_TERTIARY);
        ui.line(win.right() - 10.0, win.bottom() - 5.0, win.right() - 5.0, win.bottom() - 10.0, 1.4, theme::TEXT_TERTIARY);

        let body = self.content_rect();
        let library_mode = self.library.nav().library_mode;
        let library_tab = self.library.nav().library_tab;
        let back_page = self.library.nav().back_page;
        let now_playing = self.library.nav().now_playing;
        let opened_id = self.library.nav().opened.as_ref().map(|p| p.id);

        top_bar::render(&mut ui, &rctx, &mut self.top, Rect::new(win.x, win.y, win.w, TOP_BAR_H), page, page == Page::Playlist && library_mode, back_page, self.source_menu_open);

        let max_body = Rect::new(body.x + 6.0, body.y, body.w - 12.0, body.h);
        match page {
            Page::Home => home::render(&mut ui, &rctx, &mut self.home, &mut self.covers, &self.library.recommend, &self.library.playlists, max_body),
            Page::Recommend | Page::Charts => {
                let k = if page == Page::Recommend { "grid_rec" } else { "grid_charts" };
                let sc = self.smoothed_scroll(k);
                let (_, content_h) = grid::render_grid(&mut ui, &rctx, &mut self.covers, &self.library, max_body, page == Page::Recommend, sc);
                let view_h = (body.h - 48.0).max(80.0);
                let max_s = (content_h - view_h).max(0.0);
                if self.scroll_target(k) > max_s { self.scroll_targets.insert(k.to_owned(), max_s); }
                self.scrolls.insert(k.to_owned(), sc.min(max_s));
            }
            Page::Playlist if library_mode => {
                let rail_r = Rect::new(max_body.x, max_body.y, 208.0, max_body.h);
                let rsc = self.smoothed_scroll("playlist_rail");
                let max_s = playlist_rail::render(&mut ui, &rctx, &mut self.rail, &mut self.covers, &self.library, rail_r, library_tab, opened_id, rsc);
                self.scrolls.insert("playlist_rail".to_owned(), rsc.min(max_s));
                if self.scroll_target("playlist_rail") > max_s { self.scroll_targets.insert("playlist_rail".to_owned(), max_s); }
                let tracks_r = Rect::new(rail_r.right() + 6.0, max_body.y, (max_body.right() - rail_r.right() - 6.0).max(120.0), max_body.h);
                let tsc = self.smoothed_scroll("tracks_list");
                let (sc, _) = tracks::render(&mut ui, &rctx, &mut self.tracks, &mut self.covers, &self.library, tracks_r, tsc);
                self.scrolls.insert("tracks_list".to_owned(), sc);
            }
            Page::Playlist | Page::Search | Page::Queue => {
                let tsc = self.smoothed_scroll("tracks_list");
                let (sc, _) = tracks::render(&mut ui, &rctx, &mut self.tracks, &mut self.covers, &self.library, max_body, tsc);
                self.scrolls.insert("tracks_list".to_owned(), sc);
            }
            Page::Artist => {
                let asc = self.smoothed_scroll("artist_scroll");
                let (sc, _) = artist::render(&mut ui, &rctx, &mut self.covers, &self.library, max_body, asc);
                self.scrolls.insert("artist_scroll".to_owned(), sc);
            }
            Page::Party => {
                let psc = self.smoothed_scroll("party_scroll");
                party::render(&mut ui, &rctx, &mut self.party, &mut self.covers, max_body, psc);
            }
            Page::Settings => {
                let ssc = self.smoothed_scroll("settings");
                let mh = settings::render(&mut ui, &rctx, &mut self.settings_view, modules, max_body, self.library.nav().settings_tab, self.binding, ssc, &self.version, &self.update_status);
                let max_s = (mh - (max_body.h - 54.0)).max(0.0);
                if self.scroll_target("settings") > max_s { self.scroll_targets.insert("settings".to_owned(), max_s); }
                self.scrolls.insert("settings".to_owned(), ssc.min(max_s));
            }
        }

        if !self.library.status.is_empty() {
            let msg = self.library.status.clone();
            let tw = ui.width(&msg, 11.5);
            let tr = Rect::new(win.center_x() - (tw + 28.0) * 0.5, body.bottom() - 34.0, tw + 28.0, 28.0);
            ui.card(tr, ColorF::new(0.12, 0.12, 0.16, 0.94), 14.0);
            ui.stroke_card(tr, 14.0, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.16));
            ui.text_center(&msg, tr.center_x(), tr.center_y() - 6.0, 11.5, theme::TEXT_PRIMARY);
        }

        if now_playing {
            let np_area = Rect::new(win.x + 6.0, win.y + TOP_BAR_H + 2.0, win.w - 12.0, win.h - TOP_BAR_H - BAR_H - 12.0);
            now_playing::render(&mut ui, &rctx, &mut self.np, &mut self.covers, np_area);
        }

        let br_now = self.bar_rect();
        player_bar::render(&mut ui, &rctx, &mut self.bar, &mut self.covers, br_now, self.active_popup);

        let mut modal_start = ui.hits.len();
        let mut has_modal_blocker = false;

        if self.source_menu_open {
            let top_r = Rect::new(win.x, win.y, win.w, TOP_BAR_H);
            modal_start = ui.hits.len();
            let r = top_bar::render_source_menu(&mut ui, &rctx, top_r);
            ui.popup = Some(r);
            ui.occluder = Some(r);
            has_modal_blocker = true;
        }

        if let Some(pop) = self.active_popup {
            modal_start = modal_start.min(ui.hits.len());
            let br_pop = self.bar_rect();
            player_bar::render_popups(&mut ui, &rctx, &mut self.covers, &mut self.bar, &mut self.library, br_pop, win, pop);
            if let Some(pr) = ui.popup { ui.occluder = Some(pr); }
            has_modal_blocker = true;
        }

        if self.track_menu.open {
            modal_start = ui.hits.len();
            dialogs::render_track_menu(&mut ui, &rctx, &mut self.track_menu, &mut self.covers, &self.library, win, self.track_menu_add_scroll);
            has_modal_blocker = true;
        }

        if self.login_visible {
            modal_start = ui.hits.len();
            dialogs::render_login_dialog(&mut ui, &rctx, &mut self.covers, &mut self.library, win);
            if let Some(pr) = ui.occluder { ui.popup = Some(pr); }
            has_modal_blocker = true;
        }

        if let Some(cd) = self.color_dialog.as_mut() {
            modal_start = ui.hits.len();
            let (presets, sv_rect, hue_r, _apply_b, _r) = settings::render_color_dialog(&mut ui, &rctx, cd, &mut self.color_hex, win);
            self.color_sv_rect = sv_rect;
            self.color_hue_rect = hue_r;
            if let Some(pr) = ui.occluder { ui.popup = Some(pr); }
            let _ = presets;
            has_modal_blocker = true;
        }

        let server_modal_open = server.pending_request.is_some() || server.pending_personal.is_some() || server.server_login.is_some();
        if server_modal_open {
            modal_start = ui.hits.len();
            party::render_server_modals(&mut ui, &rctx, &mut self.covers, win);
            if let Some(pr) = ui.occluder { ui.popup = Some(pr); }
            has_modal_blocker = true;
        }

        ui.unclip_all();
        ui.draw_tooltip();
        let hits = std::mem::take(&mut ui.hits);
        let sliders = std::mem::take(&mut ui.slider_hits);
        drop(ui);

        self.last_hits = hits;
        self.last_sliders = sliders;
        self.modal_hit_start = if has_modal_blocker { modal_start } else { self.last_hits.len() };
    }

    fn smoothed_scroll(&self, k: &str) -> f32 { self.scrolls.get(k).copied().unwrap_or(0.0) }
    fn scroll_target(&self, k: &str) -> f32 { self.scroll_targets.get(k).copied().unwrap_or(0.0) }

    fn focused_field(&self) -> Option<FieldId> {
        if self.color_dialog.is_some() && self.color_hex.focused { return Some(FieldId::ColorHexEdit); }
        if self.top.search.focused { return Some(FieldId::TopSearch); }
        if self.tracks.filter.focused { return Some(FieldId::TracksFilter); }
        if self.rail.filter.focused { return Some(FieldId::RailFilter); }
        if self.party.search.focused { return Some(FieldId::ServerSearch); }
        if self.settings_view.edit_field.focused { return Some(FieldId::SettingsEdit); }
        None
    }

    pub fn field_mut(&mut self, id: FieldId) -> &mut TextField {
        match id {
            FieldId::TopSearch => &mut self.top.search,
            FieldId::TracksFilter => &mut self.tracks.filter,
            FieldId::RailFilter => &mut self.rail.filter,
            FieldId::ServerSearch => &mut self.party.search,
            FieldId::SettingsEdit => &mut self.settings_view.edit_field,
            FieldId::ColorHexEdit => &mut self.color_hex,
        }
    }

    pub fn blur_all_fields(&mut self) {
        self.top.search.blur();
        self.tracks.filter.blur();
        self.rail.filter.blur();
        self.party.search.blur();
        self.settings_view.edit_field.blur();
        self.color_hex.blur();
    }

    fn commit_field(&mut self, id: FieldId, deps: &mut UiDeps<'_>) {
        match id {
            FieldId::TopSearch => {
                let q = self.top.search.text.trim().to_owned();
                if !q.is_empty() { self.library.do_search(&q, deps.pool); }
            }
            FieldId::ServerSearch => {
                let q = self.party.search.text.trim().to_owned();
                if !q.is_empty() { deps.server.search(&q, 0, deps.now_ms); }
            }
            FieldId::SettingsEdit => {
                if let Some((m, k)) = self.settings_view.edit_target {
                    deps.config.set_setting_value(m, k, &serde_json::Value::String(self.settings_view.edit_field.text.clone()), deps.tick);
                }
            }
            FieldId::ColorHexEdit => {
                if let (Some(cd), Some((r, g, b))) = (self.color_dialog.as_ref(), hex_to_rgb8(&self.color_hex.text)) {
                    let hex = format!("#{r:02X}{g:02X}{b:02X}");
                    deps.config.set_setting_value(cd.module, cd.key, &serde_json::Value::String(hex), deps.tick);
                }
            }
            _ => {}
        }
    }

    pub fn mouse_pressed(&mut self, host: &dyn mod_api::ClientHost, button: i32, mouse_gui: [f32; 2], deps: &mut UiDeps<'_>) -> bool {
        let (mx, my) = (mouse_gui[0], mouse_gui[1]);
        self.last_mouse = (mx, my);
        let now_ms = deps.now_ms;

        if button == 0 && self.color_dialog.is_none() && !self.login_visible && !self.track_menu.open {
            let edges = self.window_resize_edges(mx, my);
            if edges != 0 {
                self.drag = DragState::WindowResize { edges, start_mx: mx, start_my: my, orig: self.window };
                return true;
            }
        }

        if button == 1 {
            self.close_all_popups();
            return true;
        }
        if button != 0 {
            return true;
        }

        if self.color_dialog.is_some() {
            if self.color_sv_rect.contains(mx, my) {
                self.drag = DragState::ColorChannel(0);
                self.apply_drag_at(mx, my, deps, true);
                return true;
            }
            if self.color_hue_rect.contains(mx, my) {
                self.drag = DragState::ColorChannel(1);
                self.apply_drag_at(mx, my, deps, true);
                return true;
            }
        }

        // Topmost overlay hits
        let start = self.modal_hit_start.min(self.last_hits.len());
        for i in (start..self.last_hits.len()).rev() {
            let h = &self.last_hits[i];
            if h.in_clip && h.rect.contains(mx, my) {
                let action = h.action.clone();
                self.handle_clicked_action(action, deps, host);
                return true;
            }
        }

        if self.track_menu.open {
            if !self.track_menu.last_rect.contains(mx, my) {
                self.track_menu.open = false;
                self.track_menu.stage = 0;
            }
            return true;
        }
        if self.color_dialog.is_some() || self.login_visible {
            return true;
        }
        if self.modal_hit_start < self.last_hits.len() || self.active_popup.is_some() || self.source_menu_open {
            self.close_all_popups();
            return true;
        }

        // Sliders (player bar / popups / settings rows register DragState)
        for (r, st) in self.last_sliders.iter().rev() {
            if r.expand(4.0, 6.0).contains(mx, my) {
                self.drag = st.clone();
                self.apply_drag_at(mx, my, deps, true);
                return true;
            }
        }

        for i in (0..self.modal_hit_start.min(self.last_hits.len())).rev() {
            let h = &self.last_hits[i];
            if h.in_clip && h.rect.contains(mx, my) {
                let action = h.action.clone();
                self.handle_clicked_action(action, deps, host);
                return true;
            }
        }

        let tb = Rect::new(self.window.x, self.window.y, self.window.w, TOP_BAR_H);
        if tb.contains(mx, my) {
            self.blur_all_fields();
            self.drag = DragState::WindowMove { start_mx: mx, start_my: my, orig: self.window };
            return true;
        }

        self.blur_all_fields();
        let _ = now_ms;
        true
    }

    fn window_resize_edges(&self, mx: f32, my: f32) -> u8 {
        let w = self.window;
        let mut e = 0u8;
        if mx >= w.x - 2.0 && mx <= w.x + EDGE_GRAB { e |= EDGE_LEFT; }
        else if mx >= w.right() - EDGE_GRAB && mx <= w.right() + 2.0 { e |= EDGE_RIGHT; }
        if my >= w.y - 2.0 && my <= w.y + EDGE_GRAB { e |= EDGE_TOP; }
        else if my >= w.bottom() - EDGE_GRAB && my <= w.bottom() + 2.0 { e |= EDGE_BOTTOM; }
        e
    }

    fn close_all_popups(&mut self) {
        self.active_popup = None;
        self.source_menu_open = false;
    }

    pub fn mouse_released(&mut self, button: i32, deps: &mut UiDeps<'_>) {
        if button == 0 {
            let was_win_drag = matches!(self.drag, DragState::WindowMove { .. } | DragState::WindowResize { .. });
            if matches!(self.drag, DragState::Seek { .. } | DragState::HomeSeek { .. }) {
                self.apply_drag_at(self.last_mouse.0, self.last_mouse.1, deps, true);
            }
            self.drag = DragState::None;
            if was_win_drag {
                self.persist_window(deps);
            }
        }
    }

    pub fn mouse_dragged(&mut self, mouse_gui: [f32; 2], deps: &mut UiDeps<'_>) -> bool {
        self.last_mouse = (mouse_gui[0], mouse_gui[1]);
        if !matches!(self.drag, DragState::None) {
            self.apply_drag_at(mouse_gui[0], mouse_gui[1], deps, false);
        }
        true
    }

    fn apply_drag_at(&mut self, mx: f32, my: f32, deps: &mut UiDeps<'_>, initial: bool) {
        self.last_mouse = (mx, my);
        let drag = self.drag.clone();
        match drag {
            DragState::None => {}
            DragState::WindowMove { start_mx, start_my, orig } => {
                let nx = (orig.x + mx - start_mx).clamp(0.0, (self.last_lw - orig.w).max(0.0));
                let ny = (orig.y + my - start_my).clamp(0.0, (self.last_lh - orig.h).max(0.0));
                self.window.x = nx;
                self.window.y = ny;
            }
            DragState::WindowResize { edges, start_mx, start_my, orig } => {
                let mut x = orig.x;
                let mut y = orig.y;
                let mut w = orig.w;
                let mut h = orig.h;
                if edges & EDGE_LEFT != 0 {
                    let right = orig.right();
                    x = (orig.x + mx - start_mx).min(right - 320.0).max(0.0);
                    w = right - x;
                }
                if edges & EDGE_RIGHT != 0 {
                    w = (orig.w + mx - start_mx).clamp(320.0, self.last_lw - orig.x);
                }
                if edges & EDGE_TOP != 0 {
                    let bottom = orig.bottom();
                    y = (orig.y + my - start_my).min(bottom - 200.0).max(0.0);
                    h = bottom - y;
                }
                if edges & EDGE_BOTTOM != 0 {
                    h = (orig.h + my - start_my).clamp(200.0, self.last_lh - orig.y);
                }
                self.window = Rect::new(x, y, w, h);
            }
            DragState::Seek { track, .. } | DragState::HomeSeek { track } => {
                let frac = ((mx - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                let dur = deps.player.duration_ms();
                if dur > 0 && !deps.server.joined && (initial || deps.now_ms.saturating_sub(self.last_seek_applied_ms) >= 100) {
                    self.last_seek_applied_ms = deps.now_ms;
                    deps.player.seek((frac as f64 * dur as f64).round() as i64);
                }
            }
            DragState::Volume { track } => {
                let v = ((mx - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                deps.player.set_volume(v);
                let mut clip = None;
                deps.env(&mut clip, self.lang).set_float("NeteaseMusic", "volume", v, 2);
                if v > 0.0 { self.bar.last_nonzero_volume = v; }
            }
            DragState::EqBand { band, track } => {
                let frac = if track.h >= track.w { 1.0 - (my - track.y) / track.h.max(1.0) } else { (mx - track.x) / track.w.max(1.0) };
                let gain = (frac.clamp(0.0, 1.0) * 24.0 - 12.0).round() / 10.0 * 10.0;
                let gain_db = gain.clamp(-12.0, 12.0);
                if band < 10 {
                    self.update_eq_band(band, gain_db, deps);
                }
            }
            DragState::TuneSpeed { track } => {
                let frac = ((mx - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                let speed = ((0.5 + frac * 1.5) * 20.0).round() / 20.0;
                self.update_tune(deps, |s| s.with_speed(speed));
            }
            DragState::TuneSemitones { track } => {
                let frac = ((mx - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                let semi = (((frac * 24.0) - 12.0) * 2.0).round() / 2.0;
                self.update_tune(deps, |s| s.with_semitones(semi));
            }
            DragState::SettingSlider { module, key, track } => {
                let frac = if track.h >= track.w { 1.0 - (my - track.y) / track.h.max(1.0) } else { (mx - track.x) / track.w.max(1.0) }.clamp(0.0, 1.0);
                let mut clip = None;
                let mut env = deps.env(&mut clip, self.lang);
                if let Some((kind, min, max, dec)) = env.setting_range(module, key) {
                    let val = min + frac as f32 * (max - min);
                    if dec == 0 {
                        let _ = kind;
                        env.set_int(module, key, val.round() as i32);
                    } else {
                        env.set_float(module, key, val, dec);
                    }
                    if key == "volume" {
                        env.player.set_volume(val.clamp(0.0, 1.0));
                    } else if key == "openKey" {
                        // openKey handled via hotkey row not slider
                    }
                }
            }
            DragState::ColorChannel(ch) => {
                if let Some(cd) = self.color_dialog.as_mut() {
                    if ch == 0 {
                        cd.s = ((mx - self.color_sv_rect.x) / self.color_sv_rect.w.max(1.0)).clamp(0.0, 1.0);
                        cd.v = (1.0 - (my - self.color_sv_rect.y) / self.color_sv_rect.h.max(1.0)).clamp(0.0, 1.0);
                    } else {
                        cd.h = ((mx - self.color_hue_rect.x) / self.color_hue_rect.w.max(1.0)).clamp(0.0, 1.0);
                    }
                    self.color_hex.set_text(&cd.hex());
                }
            }
            DragState::Scroll { key, track, view_h, content_h } => {
                let max_s = (content_h - view_h).max(0.0);
                if max_s > 0.0 {
                    let frac = ((my - track.y) / track.h.max(1.0)).clamp(0.0, 1.0);
                    let s = frac * max_s;
                    self.scrolls.insert(key.clone(), s);
                    self.scroll_targets.insert(key, s);
                }
            }
        }
    }

    fn update_eq_band(&mut self, band: usize, gain_db: f32, deps: &UiDeps<'_>) {
        let key = deps.player.snapshot().current.as_ref().map(|t| t.key());
        update_tune_for_key(key.as_deref(), |mut s| {
            if band < s.eq.len() {
                s.eq[band] = gain_db;
            }
            s.eq_on = true;
            s
        });
        self.tuning_dirty_at = Some(deps.now_ms);
    }

    fn update_tune<F: FnOnce(TuningSetting) -> TuningSetting>(&mut self, deps: &UiDeps<'_>, f: F) {
        let key = deps.player.snapshot().current.as_ref().map(|t| t.key());
        update_tune_for_key(key.as_deref(), f);
        self.tuning_dirty_at = Some(deps.now_ms);
    }

    pub fn mouse_scrolled(&mut self, dy: f32, mouse_gui: [f32; 2], deps: &mut UiDeps<'_>) -> bool {
        let (mx, my) = (mouse_gui[0], mouse_gui[1]);
        if self.library.nav().now_playing {
            self.np.on_scroll(dy * 3.0, deps.now_ms);
            return true;
        }
        if self.track_menu.open {
            if self.track_menu.stage == 1 {
                self.track_menu_add_target = (self.track_menu_add_target - dy * 42.0).max(0.0);
            }
            return true;
        }
        if self.active_popup.is_some() {
            if self.active_popup == Some(PopupKind::Add) {
                self.bar.add_scroll = (self.bar.add_scroll - dy * 42.0).max(0.0);
            }
            return true;
        }
        let body = self.content_rect();
        if body.contains(mx, my) {
            let page = self.library.nav().page;
            let library_mode = self.library.nav().library_mode;
            if page == Page::Playlist && library_mode && mx < body.x + 214.0 {
                let cur = self.scroll_target("playlist_rail");
                self.scroll_targets.insert("playlist_rail".to_owned(), (cur - dy * 48.0).max(0.0));
            } else {
                let key = match page {
                    Page::Recommend => "grid_rec",
                    Page::Charts => "grid_charts",
                    Page::Artist => "artist_scroll",
                    Page::Settings => "settings",
                    _ => "tracks_list",
                };
                let cur = self.scroll_target(key);
                self.scroll_targets.insert(key.to_owned(), (cur - dy * 48.0).max(0.0));
            }
        }
        true
    }

    pub fn key_pressed(&mut self, host: &dyn mod_api::ClientHost, event_key: &str, raw_code: u32, modifiers: u32, repeat: bool, deps: &mut UiDeps<'_>) -> bool {
        let mut code = keys::from_glfw(raw_code as i32);
        if code == 0 {
            code = keys::from_minecraft_key(event_key, raw_code);
        }
        let ctrl = (modifiers & 2) != 0;

        if let Some(bkey) = self.binding {
            if !repeat {
                if code == keys::ESCAPE {
                    self.binding = None;
                } else if code == keys::BACK {
                    deps.config.set_setting_value("NeteaseMusic", bkey, &serde_json::Value::from(0), deps.tick);
                    self.binding = None;
                } else if code > 0 || code == keys::MOUSE_LEFT || code < -100 {
                    if code > 0 {
                        deps.config.set_setting_value("NeteaseMusic", bkey, &serde_json::Value::from(code), deps.tick);
                    }
                    self.binding = None;
                }
            }
            return true;
        }

        if let Some(fid) = self.focused_field() {
            #[cfg(target_arch = "wasm32")]
            let clip_txt: Option<String> = {
                let _ = host;
                None
            };
            #[cfg(not(target_arch = "wasm32"))]
            let clip_txt = host.clipboard_text();
            let outcome = {
                let f = self.field_mut(fid);
                f.key_typed(code, ctrl, clip_txt.as_deref())
            };
            match outcome {
                FieldOutcome::Submit => {
                    self.commit_field(fid, deps);
                    self.field_mut(fid).blur();
                    if fid == FieldId::SettingsEdit { self.settings_view.edit_target = None; }
                }
                FieldOutcome::Blur => {
                    if fid == FieldId::SettingsEdit || fid == FieldId::ColorHexEdit {
                        self.commit_field(fid, deps);
                    }
                    self.field_mut(fid).blur();
                    if fid == FieldId::SettingsEdit { self.settings_view.edit_target = None; }
                }
                _ => {}
            }
            return true;
        }

        if code == keys::ESCAPE {
            if self.color_dialog.is_some() { self.color_dialog = None; return true; }
            if self.login_visible { self.close_login(deps); return true; }
            if self.track_menu.open { self.track_menu.open = false; return true; }
            if self.active_popup.is_some() || self.source_menu_open {
                self.active_popup = None;
                self.source_menu_open = false;
                return true;
            }
            if self.library.nav().now_playing {
                self.library.nav_mut().now_playing = false;
                return true;
            }
            self.request_close(deps.now_ms);
            return true;
        }

        let tree = deps.config.tree();
        if !repeat {
            let k = |name: &str| tree.get_int("NeteaseMusic", name).unwrap_or(0);
            if code != 0 && code == k("keyPause") {
                deps.server.toggle_pause(deps.player);
                return true;
            } else if code != 0 && code == k("keyPrev") {
                if !deps.server.joined { deps.player.prev(); }
                return true;
            } else if code != 0 && code == k("keyNext") {
                if !deps.server.next(deps.now_ms) { deps.player.next(); }
                return true;
            } else if code != 0 && code == k("keyVolUp") {
                let v = (tree.get_float("NeteaseMusic", "volume").unwrap_or(0.2) + 0.05).min(1.0);
                deps.player.set_volume(v);
                deps.config.set_setting_value("NeteaseMusic", "volume", &serde_json::json!(v), deps.tick);
                return true;
            } else if code != 0 && code == k("keyVolDown") {
                let v = (tree.get_float("NeteaseMusic", "volume").unwrap_or(0.2) - 0.05).max(0.0);
                deps.player.set_volume(v);
                deps.config.set_setting_value("NeteaseMusic", "volume", &serde_json::json!(v), deps.tick);
                return true;
            } else if code != 0 && code == k("keyLyrics") {
                let next = !tree.get_bool("Lyrics", "worldMode").unwrap_or(true);
                deps.config.set_setting_value("Lyrics", "worldMode", &serde_json::Value::Bool(next), deps.tick);
                return true;
            }
        }

        if self.library.nav().now_playing {
            match code {
                keys::SPACE => { deps.server.toggle_pause(deps.player); return true; }
                keys::LEFT if !deps.server.joined => { deps.player.seek((deps.player.position_ms() - 5000).max(0)); return true; }
                keys::RIGHT if !deps.server.joined => { deps.player.seek(deps.player.position_ms() + 5000); return true; }
                _ => {}
            }
        }

        match code {
            keys::SPACE if !repeat => {
                deps.server.toggle_pause(deps.player);
                true
            }
            keys::BACK if !ctrl && !repeat => {
                self.library.go_back();
                true
            }
            keys::LEFT if !repeat && !deps.server.joined => {
                deps.player.seek((deps.player.position_ms() - 5000).max(0));
                true
            }
            keys::RIGHT if !repeat && !deps.server.joined => {
                deps.player.seek(deps.player.position_ms() + 5000);
                true
            }
            _ if ctrl && (code == keys::F || keys::from_minecraft_key(event_key, raw_code) == keys::F) => {
                self.tracks.filter.focus();
                true
            }
            _ => false,
        }
    }

    pub fn char_typed(&mut self, c: char) -> bool {
        if let Some(fid) = self.focused_field() {
            if keys::is_allowed_char(c) {
                self.field_mut(fid).insert_char(c);
            }
            return true;
        }
        false
    }

    fn close_login(&mut self, deps: &mut UiDeps<'_>) {
        self.login_visible = false;
        deps.sources.cancel_qr_login(true);
    }

    fn persist_window(&self, deps: &mut UiDeps<'_>) {
        let (wx, wy, ww, wh) = norm_from_window(self.window, self.last_lw, self.last_lh);
        let mut clip = None;
        let mut env = deps.env(&mut clip, self.lang);
        env.set_float("NeteaseMusic", "windowW", ww, 4);
        env.set_float("NeteaseMusic", "windowH", wh, 4);
        env.set_float("NeteaseMusic", "windowX", wx, 4);
        env.set_float("NeteaseMusic", "windowY", wy, 4);
    }

    fn handle_clicked_action(&mut self, action: Action, deps: &mut UiDeps<'_>, host: &dyn mod_api::ClientHost) {
        let mut clip: Option<String> = None;
        {
            let mut env = deps.env(&mut clip, self.lang_override.unwrap_or(self.lang));
            self.execute_action(action, &mut env);
        }
        if let Some(text) = clip {
            let _ = &text;
        }
    }

    fn execute_action(&mut self, action: Action, env: &mut ActionEnv<'_>) {
        let now_ms = env.now_ms;
        match action {
            Action::None => {}
            Action::CloseScreen => self.request_close(now_ms),
            Action::GoPage(p) => {
                self.library.go(p);
                self.source_menu_open = false;
                if p == Page::Party {
                    env.server.request_queue(env.server.queue_page, now_ms);
                }
            }
            Action::GoBack => self.library.go_back(),
            Action::OpenSettings => {
                self.library.toggle_settings();
                self.source_menu_open = false;
            }
            Action::OpenLibrary => {
                let src = self.library.source;
                self.library.open_library(src, env.pool);
                self.source_menu_open = false;
            }
            Action::OpenSettingsTab(t) => {
                self.library.nav_mut().settings_tab = t;
                if self.library.nav().page != Page::Settings {
                    self.library.toggle_settings();
                }
                self.scroll_targets.insert("settings".to_owned(), 0.0);
            }
            Action::SetSource(src) => {
                env.sources.set_selected_source(src);
                self.library.sync_source(src);
                self.library.refresh_all(src, env.pool);
                self.source_menu_open = false;
            }
            Action::ToggleSourceMenu => {
                self.source_menu_open = !self.source_menu_open;
                self.active_popup = None;
            }
            Action::ToggleLoginSourceTab(src) => {
                self.login_source_tab = src;
                self.start_qr_for_source(src, env);
            }
            Action::StartQrLogin(kind) => {
                let qr_kind = kind;
                env.sources.start_qr_login(qr_kind, env.pool, env.inbox_tx);
            }
            Action::CancelQrLogin => env.sources.cancel_qr_login(true),
            Action::LogoutSource(src) => {
                env.sources.request_logout(src, env.pool, env.inbox_tx);
                self.library.refresh_all(src, env.pool);
            }
            Action::ClosePopups => {
                self.active_popup = None;
                self.source_menu_open = false;
            }
            Action::FocusField(fid) => {
                self.blur_all_fields();
                if fid == FieldId::SettingsEdit {
                    self.settings_view.edit_target = Some(("Lyrics", "lyricFont"));
                    self.settings_view.edit_field.set_text(env.config.tree().get_text("Lyrics", "lyricFont").as_deref().unwrap_or(""));
                }
                self.field_mut(fid).focus();
            }
            Action::BlurFields => self.blur_all_fields(),
            Action::SubmitSearch => {
                let q = self.top.search.text.trim().to_owned();
                if !q.is_empty() { self.library.do_search(&q, env.pool); }
            }
            Action::SubmitServerSearch => {
                let q = self.party.search.text.trim().to_owned();
                if !q.is_empty() { env.server.search(&q, 0, now_ms); }
            }
            Action::OpenLogin => {
                self.login_visible = true;
                self.login_source_tab = env.sources.selected_source();
                self.login_source_tab = match self.login_source_tab {
                    MusicSource::Netease => MusicSource::Netease,
                    MusicSource::Qq => MusicSource::Qq,
                    MusicSource::Kugou => MusicSource::Kugou,
                };
                self.start_qr_for_source(self.login_source_tab, env);
            }
            Action::CloseLogin => self.close_login_env(env),
            Action::OpenPlaylist { playlist, from_library, back_page } => {
                let src = self.library.source;
                self.library.open_playlist(&playlist, Some(back_page), from_library, src, env.pool);
                self.scroll_targets.insert("tracks_list".to_owned(), 0.0);
            }
            Action::OpenLibraryTab(t) => {
                self.library.nav_mut().library_tab = t;
            }
            Action::OpenArtist(r) => {
                if r.source != self.library.source {
                    env.sources.set_selected_source(r.source);
                    self.library.sync_source(r.source);
                }
                self.library.open_artist(r, self.library.source, env.pool);
            }
            Action::OpenAlbumFromArtist { playlist, artist } => {
                let src = playlist_source_hint(&playlist, self.library.source);
                let _ = artist;
                self.library.open_playlist(&playlist, Some(Page::Artist), false, src, env.pool);
            }
            Action::RetryArtist => self.library.retry_artist(env.pool),
            Action::ToggleCoverView => self.library.toggle_cover_view(),
            Action::PlayTracks { tracks, index } => {
                if !tracks.is_empty() {
                    let idx = index.min(tracks.len() - 1) as i64;
                    env.server.play_personal(tracks, idx, env.player);
                }
            }
            Action::PlayTracksFrom { tracks, index } => {
                if !tracks.is_empty() {
                    let idx = index.min(tracks.len() - 1) as i64;
                    env.server.play_personal(tracks, idx, env.player);
                }
            }
            Action::ShuffleTracks { mut tracks } => {
                if tracks.is_empty() { return; }
                // Fisher-Yates shuffle using monotonic clock-derived PRNG
                let mut state = now_ms.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                for i in (1..tracks.len()).rev() {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let j = ((state >> 32) as usize) % (i + 1);
                    tracks.swap(i, j);
                }
                env.server.play_personal(tracks, 0, env.player);
                if !env.player.snapshot().shuffle {
                    env.player.set_shuffle(true);
                    env.config.set_setting_value("NeteaseMusic", "shuffle", &serde_json::Value::Bool(true), env.tick);
                }
            }
            Action::PlayIndex(i) => {
                if (i as i64) < self.library_tracks_len_hint(env) as i64 {
                    if self.library.nav().page == Page::Queue {
                        env.player.play_index(i as i64);
                    } else if (i as usize) < self.tracks.filtered_tracks.len() {
                        let q = self.tracks.filtered_tracks.clone();
                        env.server.play_personal(q, i as i64, env.player);
                    } else {
                        env.player.play_index(i as i64);
                    }
                } else if (i as usize) < self.tracks.filtered_tracks.len() {
                    let q = self.tracks.filtered_tracks.clone();
                    env.server.play_personal(q, i as i64, env.player);
                }
            }
            Action::PlayFilteredIndex(i) => {
                let q = self.tracks.filtered_tracks.clone();
                if i < q.len() {
                    env.server.play_personal(q, i as i64, env.player);
                }
            }
            Action::TogglePause => env.server.toggle_pause(env.player),
            Action::NextTrack => {
                if !env.server.next(now_ms) { env.player.next(); }
            }
            Action::PrevTrack => {
                if !env.server.joined { env.player.prev(); }
            }
            Action::ToggleShuffle => {
                let next = !env.player.snapshot().shuffle;
                env.player.set_shuffle(next);
                env.config.set_setting_value("NeteaseMusic", "shuffle", &serde_json::Value::Bool(next), env.tick);
            }
            Action::ToggleRepeatOne => {
                let next = !env.player.snapshot().repeat_one;
                env.player.set_repeat_one(next);
                env.config.set_setting_value("NeteaseMusic", "repeatOne", &serde_json::Value::Bool(next), env.tick);
            }
            Action::ToggleNormalize => {
                let next = !env.player.snapshot().normalize;
                env.player.set_normalize(next);
                env.config.set_setting_value("NeteaseMusic", "normalize", &serde_json::Value::Bool(next), env.tick);
            }
            Action::ToggleMute => {
                let vol = env.player.snapshot().volume;
                if vol > 0.001 {
                    self.bar.last_nonzero_volume = vol;
                    env.player.set_volume(0.0);
                    env.set_float("NeteaseMusic", "volume", 0.0, 2);
                } else {
                    let restore = self.bar.last_nonzero_volume.clamp(0.05, 1.0);
                    env.player.set_volume(restore);
                    env.set_float("NeteaseMusic", "volume", restore, 2);
                }
            }
            Action::CycleQuality => {
                let cur = env.player_quality_now().ordinal();
                let next = AudioQuality::from_ordinal((cur + 1) % 3);
                env.player.set_default_quality(next);
                env.set_int("NeteaseMusic", "audioQuality", next.ordinal());
            }
            Action::SelectQuality(q) => {
                env.player.set_default_quality(q);
                env.set_int("NeteaseMusic", "audioQuality", q.ordinal());
                env.player.reload_with_quality(q);
                self.active_popup = None;
            }
            Action::CyclePlayMode => {
                // Sequential -> Shuffle -> Repeat One -> Sequential
                let s = env.player.snapshot();
                if !s.shuffle && !s.repeat_one {
                    env.player.set_shuffle(true);
                    env.set_bool("NeteaseMusic", "shuffle", true);
                    env.config.set_setting_value("NeteaseMusic", "shuffle", &serde_json::Value::Bool(true), env.tick);
                } else if s.shuffle {
                    env.player.set_shuffle(false);
                    env.player.set_repeat_one(true);
                    env.config.set_setting_value("NeteaseMusic", "shuffle", &serde_json::Value::Bool(false), env.tick);
                    env.config.set_setting_value("NeteaseMusic", "repeatOne", &serde_json::Value::Bool(true), env.tick);
                } else {
                    env.player.set_repeat_one(false);
                    env.config.set_setting_value("NeteaseMusic", "repeatOne", &serde_json::Value::Bool(false), env.tick);
                }
            }
            Action::ToggleNowPlaying => {
                let next = !self.library.nav().now_playing;
                self.library.nav_mut().now_playing = next;
            }
            Action::TogglePopup(p) => {
                if self.active_popup == Some(p) {
                    self.active_popup = None;
                } else {
                    self.active_popup = Some(p);
                    self.source_menu_open = false;
                    if p == PopupKind::Add {
                        if let Some(t) = env.player.snapshot().current.as_ref() {
                            let key = t.key();
                            if self.bar.add_for_track_key != key || self.library.add_targets_source != Some(t.source) {
                                self.bar.add_for_track_key = key;
                                self.library.load_add_targets(t.source, false, env.pool);
                            }
                        }
                    }
                }
            }
            Action::ToggleLike(t) => {
                let next = !env.sources.is_liked(t.source, &t);
                env.sources.request_like(&t, next, env.pool, env.inbox_tx);
            }
            Action::LocateCurrent => {
                let cur_key = env.player.snapshot().current.as_ref().map(|t| t.key()).unwrap_or_default();
                if self.library.nav().page == Page::Queue {
                    let pos = env.player.snapshot().queue.iter().position(|t| t.key() == cur_key).unwrap_or(0);
                    self.scroll_targets.insert("tracks_list".to_owned(), (pos as f32 * 48.0 - 160.0).max(0.0));
                } else {
                    let idx = self.tracks.filtered_tracks.iter().position(|t| t.key() == cur_key).unwrap_or(0);
                    self.scroll_targets.insert("tracks_list".to_owned(), (idx as f32 * 48.0 - 160.0).max(0.0));
                    self.tracks.coverflow_target = idx as f32;
                }
            }
            Action::ClearTracksFilter => {
                self.tracks.filter.set_text("");
                self.library.clear_filter();
            }
            Action::CoverflowFocus(i) => {
                self.tracks.coverflow_target = (i as f32).max(0.0);
            }
            Action::SelectSettingsFont(name) => {
                env.set_string("Lyrics", "lyricFont", &name);
            }
            Action::OpenTrackMenu { track, in_queue, can_album } => {
                self.track_menu.open = true;
                self.track_menu.track = Some(track.clone());
                self.track_menu.in_queue = in_queue;
                self.track_menu.can_album = can_album;
                self.track_menu.stage = 0;
                self.track_menu.pos = [self.last_mouse.0, self.last_mouse.1];
                self.track_menu_add_scroll = 0.0;
                self.track_menu_add_target = 0.0;
            }
            Action::TrackMenuStage(stage) => {
                self.track_menu.stage = stage;
                if stage == 1 {
                    if let Some(t) = self.track_menu.track.as_ref() {
                        self.library.load_add_targets(t.source, false, env.pool);
                    }
                }
            }
            Action::TrackMenuOp(op) => {
                if let Some(t) = self.track_menu.track.clone() {
                    match op {
                        TrackMenuOp::Play => {
                            env.server.play_personal(vec![t], 0, env.player);
                            self.track_menu.open = false;
                        }
                        TrackMenuOp::PlayNext => {
                            env.player.play_next_immediate(t);
                            self.track_menu.open = false;
                        }
                        TrackMenuOp::AddToQueue => {
                            env.player.enqueue(t);
                            self.track_menu.open = false;
                        }
                        TrackMenuOp::GoToAlbum => {
                            self.track_menu.open = false;
                            if let Some(p) = self.library.request_album_of(&t, env.pool) {
                                self.library.open_album_result(&p, env.pool);
                            } else {
                                self.library.notify("Album not available for this track", now_ms);
                            }
                        }
                        TrackMenuOp::AddToPlaylistStage => {
                            self.track_menu.stage = 1;
                            self.library.load_add_targets(t.source, false, env.pool);
                        }
                        TrackMenuOp::AddToPlaylist(p) => {
                            let row_idx = self.library.add_rows.iter().position(|r| r.playlist.id == p.id);
                            if let Some(ri) = row_idx {
                                self.library.add_to_playlist(ri, &t, t.source, now_ms, env.pool);
                                self.track_menu.open = false;
                            } else {
                                self.library.load_add_targets(t.source, true, env.pool);
                                self.library.notify("Playlist list is loading, try again shortly", now_ms);
                            }
                        }
                        TrackMenuOp::CopyLink => {
                            if let Some(url) = track_link(&t) {
                                env.clipboard_out.replace(url);
                                self.track_menu.open = false;
                            } else {
                                self.library.notify("This track has no public share link (cloud/local)", now_ms);
                            }
                        }
                    }
                }
            }
            Action::TrackMenuScroll(dy) => {
                self.track_menu_add_target = (self.track_menu_add_target + dy as f32 * 36.0).max(0.0);
            }
            Action::CloseTrackMenu => self.track_menu.open = false,
            Action::AddToQueueTrack(t) => {
                env.player.enqueue(t);
            }
            Action::AddTrackToPlaylist { track, playlist } => {
                if let Some(ri) = self.library.add_rows.iter().position(|r| r.playlist.id == playlist.id) {
                    self.library.add_to_playlist(ri, &track, track.source, now_ms, env.pool);
                    self.active_popup = None;
                } else {
                    self.library.add_to_playlist(0, &track, track.source, now_ms, env.pool);
                }
            }
            Action::RefreshAddTargets => {
                if let Some(t) = self.track_menu.track.clone() {
                    self.library.load_add_targets(t.source, true, env.pool);
                } else if let Some(t) = env.player.snapshot().current.clone() {
                    self.library.load_add_targets(t.source, true, env.pool);
                }
            }
            // Tuning / EQ
            Action::SetSpeed(v) => {
                let v = v.clamp(0.5, 2.0);
                let linked = SoundTuning::global().get(None).linked;
                let _ = linked;
                self.update_tune_env(env, |s| {
                    if s.linked { s.with_speed(v).with_semitones(crate::audio::tuning::linked_semitones(v)) } else { s.with_speed(v) }
                });
            }
            Action::SetSemitones(v) => {
                self.update_tune_env(env, |s| s.with_semitones(v.clamp(-12.0, 12.0)));
            }
            Action::ToggleLinkedSpeed => {
                self.update_tune_env(env, |s| {
                    let nl = !s.linked;
                    if nl { s.with_linked(true).with_semitones(crate::audio::tuning::linked_semitones(s.speed)) } else { s.with_linked(false) }
                });
            }
            Action::ResetTuning => {
                let key = env.player.snapshot().current.as_ref().map(|t| t.key());
                if let Some(k) = key.as_deref() {
                    SoundTuning::global().set_remembered(k, false);
                }
                self.update_tune_env(env, |_| TuningSetting::new(1.0, 0.0, true, false, &[0.0; 10]));
            }
            Action::ToggleEq => {
                self.update_tune_env(env, |s| s.with_eq(!s.eq_on, &s.eq.clone()));
            }
            Action::ApplyEqPreset(idx) => {
                if let Some(p) = EQ_PRESETS.get(idx) {
                    self.update_tune_env(env, |s| s.with_eq(true, &p.gains));
                }
            }
            Action::ResetEq => {
                self.update_tune_env(env, |s| s.with_eq(false, &[0.0; 10]));
            }
            // Server Music / Party
            Action::ServerJoin => {
                if !env.server.joined { env.server.join(now_ms); }
            }
            Action::ServerLeave => env.server.leave(now_ms, env.player),
            Action::ServerTab(tab) => {
                self.party.tab = tab;
            }
            Action::ServerQueuePage(p) => env.server.request_queue(p.max(0), now_ms),
            Action::ServerHistoryPage(p) => env.server.request_history(p.max(0), now_ms),
            Action::ServerSearchPage(p) => env.server.search_page(p.max(0), now_ms),
            Action::ServerSelectSearchSource(src) => {
                env.server.select_search_source(src);
                let q = self.party.search.text.trim().to_owned();
                if !q.is_empty() { env.server.search(&q, 0, now_ms); }
            }
            Action::ServerVote => env.server.vote(now_ms),
            Action::ServerTogglePause => env.server.toggle_pause(env.player),
            Action::ServerNext => {
                if !env.server.next(now_ms) { env.player.next(); }
            }
            Action::ServerWithdraw(id) => env.server.withdraw(&id, now_ms),
            Action::ServerRequestTrack(mt) => env.server.request_message_track(&mt, now_ms),
            Action::ServerRequestNativeTrack(t) => env.server.request_track(&t, now_ms),
            Action::ServerPlayPersonal { tracks, index } => {
                env.server.play_personal(tracks, index as i64, env.player);
            }
            Action::ServerConfirmRequest => env.server.confirm_song_request(now_ms),
            Action::ServerCancelRequest => env.server.cancel_song_request(now_ms),
            Action::ServerConfirmPersonal => env.server.confirm_personal(now_ms, env.player),
            Action::ServerCancelPersonal => env.server.cancel_personal(),
            Action::ServerCloseLogin => env.server.close_server_login(now_ms),
            Action::ServerShareAccount(acc) => env.server.share_account(&acc, now_ms),
            Action::ServerWithdrawAccount(acc) => env.server.withdraw_account(&acc, now_ms),
            // Settings rows
            Action::SettingToggle { module, key } => {
                let next = env.toggle_bool(module, key);
                if key == "shuffle" { env.player.set_shuffle(next); }
                else if key == "repeatOne" { env.player.set_repeat_one(next); }
                else if key == "normalize" { env.player.set_normalize(next); }
                else if key == "volume" {
                    let v = if next { 0.2 } else { 0.0 };
                    env.player.set_volume(v);
                }
            }
            Action::SettingChoice { module, key, value } => {
                env.set_int(module, key, value);
                if key == "musicSource" {
                    let src = MusicSource::from_ordinal(value);
                    env.sources.set_selected_source(src);
                    self.library.sync_source(src);
                    self.library.refresh_all(src, env.pool);
                } else if key == "audioQuality" {
                    let q = AudioQuality::from_ordinal(value);
                    env.player.set_default_quality(q);
                }
            }
            Action::SettingSliderStep { module, key, delta } => {
                if let Some((_kind, min, max, dec)) = env.setting_range(module, key) {
                    let cur = env.config.tree().get_float(module, key).unwrap_or(min);
                    let next = (cur + delta).clamp(min, max);
                    env.set_float(module, key, next, dec);
                    if key == "volume" { env.player.set_volume(next.clamp(0.0, 1.0)); }
                }
            }
            Action::OpenColorPicker { module, key } => {
                let hex = env.config.tree().get_color_hex(module, key).unwrap_or_else(|| "#8EC5FF".to_owned());
                self.color_dialog = Some(ColorDialogState::from_hex(module, key, &hex));
                self.color_hex.set_text(&hex);
                self.color_hex.blur();
            }
            Action::CloseColorPicker => self.color_dialog = None,
            Action::ApplyColorFromDialog => {
                if let Some(cd) = self.color_dialog.take() {
                    let (r, g, b) = cd.rgb();
                    let rgb = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
                    env.set_color_rgb(cd.module, cd.key, rgb);
                }
                self.color_hex.blur();
            }
            Action::PresetColorFromDialog(rgb) => {
                let r = ((rgb >> 16) & 0xFF) as u8;
                let g = ((rgb >> 8) & 0xFF) as u8;
                let b = (rgb & 0xFF) as u8;
                if let Some(cd) = self.color_dialog.as_mut() {
                    cd.set_rgb(r, g, b);
                    self.color_hex.set_text(&cd.hex());
                }
            }
            Action::ApplyColorPreset { module, key, rgb } => {
                env.set_color_rgb(module, key, rgb);
            }
            Action::StartKeyBind { module, key } => {
                if module == "NeteaseMusic" {
                    self.binding = Some(key);
                }
            }
            Action::ClearKeyBind { module, key } => {
                if module == "NeteaseMusic" {
                    env.set_int("NeteaseMusic", key, 0);
                    if self.binding == Some(key) { self.binding = None; }
                }
            }
            Action::ToggleModule { name } => {
                let next = !env.modules.is_enabled(name);
                env.config.set_module_enabled_state(name, next, env.modules, env.tick);
            }
            Action::RefreshLibrary => self.library.refresh_all(self.library.source, env.pool),
            Action::LoadPlaylistTracks(id) => {
                if let Some(p) = self.library.playlists.iter().chain(self.library.albums.iter()).find(|p| p.id == id).cloned() {
                    self.library.open_playlist(&p, None, false, self.library.source, env.pool);
                }
            }
            Action::LoadRecommend => self.library.fetch_recommend(self.library.source, env.pool),
            Action::LoadCharts => self.library.fetch_charts(self.library.source, env.pool),
            Action::LoadAlbums(force) => self.library.load_albums(self.library.source, force, env.pool),
            Action::SetLanguageZh(zh) => {
                self.lang_override = Some(if zh { i18n::CHINESE } else { i18n::ENGLISH });
            }
            Action::OpenPlaylistWallFromHome => {
                self.library.go(Page::Recommend);
            }
            Action::PlayLikedSongs => {
                // Liked songs playlist is first non-album owned playlist or fetch from user liked list
                if let Some(pl) = self.library.playlists.iter().find(|p| p.owned).cloned() {
                    self.library.open_playlist(&pl, Some(Page::Home), false, self.library.source, env.pool);
                    if !self.library.tracks.is_empty() {
                        env.server.play_personal(self.library.tracks.clone(), 0, env.player);
                    }
                } else if let Some(p) = self.library.playlists.first().cloned() {
                    self.library.open_playlist(&p, Some(Page::Home), false, self.library.source, env.pool);
                }
            }
            Action::ServerHistoryRefresh => env.server.refresh_history(now_ms),
            Action::SeekToMs(ms) => {
                if !env.server.joined { env.player.seek(ms.max(0)); }
            }
            Action::ToggleDiscMode => {
                self.np.disc_mode = !self.np.disc_mode;
            }
            Action::CheckUpdatesNow => {
                self.update_status = "Checking GitHub releases...".to_owned();
            }
            Action::CopyRepoLink => {
                env.clipboard_out.replace("https://github.com/tianyasura8/MineKUmusic-Horizon".to_owned());
            }
        }
    }

    fn close_login_env(&mut self, env: &mut ActionEnv<'_>) {
        self.login_visible = false;
        env.sources.cancel_qr_login(true);
    }

    pub fn start_qr_for_source(&mut self, src: MusicSource, env: &mut ActionEnv<'_>) {
        let kind = match src {
            MusicSource::Netease => QrLoginKind::Netease,
            MusicSource::Qq => QrLoginKind::Qq,
            MusicSource::Kugou => QrLoginKind::KugouNormal,
        };
        env.sources.start_qr_login(kind, env.pool, env.inbox_tx);
    }

    fn library_tracks_len_hint(&self, env: &ActionEnv<'_>) -> usize {
        if self.library.nav().page == Page::Queue { env.player.snapshot().queue.len() } else { self.library.tracks.len() }
    }

    fn update_tune_env<F: FnOnce(TuningSetting) -> TuningSetting>(&mut self, env: &mut ActionEnv<'_>, f: F) {
        let key = env.player.snapshot().current.as_ref().map(|t| t.key());
        update_tune_for_key(key.as_deref(), f);
        self.tuning_dirty_at = Some(env.now_ms);
    }
}

fn update_tune_for_key(key: Option<&str>, f: impl FnOnce(TuningSetting) -> TuningSetting) {
    let st = SoundTuning::global();
    let scope = match key {
        Some(k) if st.is_remembered(Some(k)) => Some(k),
        _ => None,
    };
    let cur = st.get(scope);
    st.update(scope, f(cur));
}

fn playlist_source_hint(_p: &crate::music::model::Playlist, fallback: MusicSource) -> MusicSource {
    let _ = global_sources().selected();
    fallback
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn default_window_is_centered_and_bounded() {
        let r = window_rect_from_norm(1600.0, 1000.0, 0.0, 0.0, 0.0, 0.0);
        assert!(r.w <= 1600.0 && r.h <= 1000.0);
        assert!((r.center_x() - 800.0).abs() < 1.0);
        assert!((r.center_y() - 500.0).abs() < 1.0);
    }

    #[test]
    fn normalized_window_clamps_inside_screen() {
        let r = window_rect_from_norm(1000.0, 600.0, 0.95, 0.95, 0.8, 0.8);
        assert!(r.right() <= 1000.0 + 0.01);
        assert!(r.bottom() <= 600.0 + 0.01);
        let (nx, ny, nw, nh) = norm_from_window(r, 1000.0, 600.0);
        assert!(nx >= 0.0 && ny >= 0.0 && nw > 0.0 && nh > 0.0);
    }

    #[test]
    fn filter_helper_finds_tracks_case_insensitively() {
        let t = Track::new(1, "Hello World".to_owned(), vec!["DJ".to_owned()], 1000, String::new(), MusicSource::Netease, "1".to_owned(), String::new(), String::new());
        let found = tracks::filter_track_indices(&[t], "hello");
        assert_eq!(found, vec![0]);
    }

    #[test]
    fn track_share_links_follow_platform_rules() {
        let mut t = Track::new(123, "Song".to_owned(), vec![], 1000, String::new(), MusicSource::Netease, "123".to_owned(), String::new(), String::new());
        assert_eq!(track_link(&t).as_deref(), Some("https://music.163.com/song?id=123"));
        t.source = MusicSource::Qq;
        t.native_id = "001aAbc".to_owned();
        assert_eq!(track_link(&t).as_deref(), Some("https://y.qq.com/n/ryqq/songDetail/001aAbc"));
        t.source = MusicSource::Kugou;
        assert!(track_link(&t).is_none());
    }
}
