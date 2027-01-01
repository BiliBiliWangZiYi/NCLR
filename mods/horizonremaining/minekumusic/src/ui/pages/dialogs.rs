//! TrackMenu (two-stage), LoginDialog (QR), and modal helpers.

use super::super::action::{Action, TrackMenuOp};
use super::super::anim::{approach, Spring};
use super::super::canvas::Ui;
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::library::LibraryData;
use super::super::theme::{self, ColorF};
use super::super::widgets::scrollbar;
use crate::app_event::{QrLoginKind, QrUiPhase};
use crate::music::model::{MusicSource, Track};
use crate::sources::global_sources;

pub struct TrackMenuState {
    pub open: bool,
    pub track: Option<Track>,
    pub in_queue: bool,
    pub can_album: bool,
    pub stage: usize,
    pub pos: [f32; 2],
    pub last_rect: Rect,
}

impl Default for TrackMenuState {
    fn default() -> Self {
        Self { open: false, track: None, in_queue: false, can_album: false, stage: 0, pos: [0.0, 0.0], last_rect: Rect::new(0.0, 0.0, 0.0, 0.0) }
    }
}

/// Pure link builder matching upstream `trackLink` semantics.
pub fn track_link(t: &Track) -> Option<String> {
    match t.source {
        MusicSource::Netease if t.id > 0 => Some(format!("https://music.163.com/song?id={}", t.id)),
        MusicSource::Qq => {
            let mid = if t.native_id.is_empty() { return None } else { &t.native_id };
            if mid.len() <= 64 && mid.chars().all(|c| c.is_ascii_alphanumeric()) {
                Some(format!("https://y.qq.com/n/ryqq/songDetail/{mid}"))
            } else {
                None
            }
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_track_menu(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut TrackMenuState,
    covers: &mut CoverCache,
    lib: &LibraryData,
    win: Rect,
    scroll: f32,
) {
    if !st.open {
        return;
    }
    let Some(track) = st.track.clone() else {
        st.open = false;
        return;
    };

    let row_h = 28.0f32;
    let w = if st.stage == 0 { 192.0 } else { 248.0 };
    let list_h = if st.stage == 0 {
        menu_stage0_items(ui, ctx, &track, st.in_queue, st.can_album, 0.0).len() as f32 * row_h + 20.0
    } else {
        (lib.add_rows.len().min(8).max(1) as f32) * 34.0 + 46.0
    };
    let h = list_h.min((win.h - 40.0).max(160.0));

    // Position beside click point, flipping to left/top near edges
    let mut x = st.pos[0];
    let mut y = st.pos[1];
    if x + w > win.right() - 8.0 {
        x -= w;
    }
    if y + h > win.bottom() - 8.0 {
        y -= h;
    }
    x = x.clamp(win.x + 6.0, (win.right() - w - 6.0).max(win.x + 6.0));
    y = y.clamp(win.y + 6.0, (win.bottom() - h - 6.0).max(win.y + 6.0));
    let r = Rect::new(x, y, w, h);
    st.last_rect = r;
    ui.popup = Some(r);
    ui.occluder = Some(r);

    ui.shadow(r, 12.0, 1.5);
    ui.card(r, theme::PANEL_RAISED, 12.0);
    ui.stroke_card(r, 12.0, 1.0, theme::PANEL_BORDER);

    if st.stage == 0 {
        let items = menu_stage0_items(ui, ctx, &track, st.in_queue, st.can_album, r.y + 8.0);
        let max_w = r.w - 16.0;
        let _ = max_w;
        for (i, (label, action, danger)) in items.into_iter().enumerate() {
            let iy = r.y + 8.0 + i as f32 * row_h;
            if iy + row_h > r.bottom() - 6.0 {
                break;
            }
            if label.is_empty() {
                ui.card(Rect::new(r.x + 12.0, iy + 13.0, r.w - 24.0, 1.0), theme::SEPARATOR, 0.0);
                continue;
            }
            let ir = Rect::new(r.x + 6.0, iy, r.w - 12.0, row_h - 2.0);
            if ui.hover(ir) {
                ui.card(ir, theme::CARD_HOVER, 7.0);
            }
            ui.text(&ui.trim(&label, r.w - 30.0, 11.5), ir.x + 10.0, ir.center_y() - 5.5, 11.5, if danger { theme::RED_DEFAULT } else { theme::TEXT_PRIMARY });
            ui.hit(ir, action);
        }
    } else {
        // Stage 1: playlists to add into
        let hdr = Rect::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, 28.0);
        draw_icon(ui, IconKind::Back, hdr.x + 14.0, hdr.center_y(), 14.0, theme::TEXT_PRIMARY);
        ui.text(&ctx.t("Add to playlist"), hdr.x + 30.0, hdr.center_y() - 6.0, 11.5, theme::TEXT_PRIMARY);
        ui.hit(hdr, Action::TrackMenuStage(0));

        let list_r = Rect::new(r.x + 6.0, hdr.bottom() + 4.0, r.w - 12.0, (r.bottom() - hdr.bottom() - 10.0).max(32.0));
        if lib.add_rows.is_empty() {
            ui.text_center(&ctx.t("Loading..."), list_r.center_x(), list_r.center_y() - 5.0, 11.0, theme::TEXT_TERTIARY);
        } else if ui.begin_clip(list_r) {
            for (i, row) in lib.add_rows.iter().enumerate() {
                let rr = Rect::new(list_r.x, list_r.y + i as f32 * 34.0 - scroll, list_r.w, 32.0);
                if rr.bottom() < list_r.y || rr.y > list_r.bottom() {
                    continue;
                }
                if ui.hover(rr) {
                    ui.card(rr, theme::CARD_HOVER, 7.0);
                }
                if !row.playlist.cover_url.is_empty() {
                    let tex = covers.texture_for(&row.playlist.cover_url, ctx.pool);
                    ui.draw_cover(tex.as_deref(), Rect::new(rr.x + 4.0, rr.y + 4.0, 24.0, 24.0), 5.0);
                }
                ui.text(&ui.trim(&row.playlist.name, rr.w - 86.0, 11.5), rr.x + 34.0, rr.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
                let icon = match row.state { 1 => "…", 2 => "✓", _ => "+" };
                ui.text_right(icon, rr.right() - 10.0, rr.center_y() - 6.0, 12.0, ui.accent);
                if row.state == 0 {
                    ui.hit(rr, Action::AddTrackToPlaylist { track: track.clone(), playlist: row.playlist.clone() });
                }
            }
            ui.end_clip();
            let max_s = (lib.add_rows.len() as f32 * 34.0 - list_r.h).max(0.0);
            let sb = Rect::new(r.right() - 9.0, list_r.y, 4.0, list_r.h);
            scrollbar(ui, "track_menu_add", sb, scroll.clamp(0.0, max_s), lib.add_rows.len() as f32 * 34.0, list_r.h);
        }
    }
}

type MenuRow = (String, Action, bool);

fn menu_stage0_items(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, track: &Track, in_queue: bool, can_album: bool, _base_y: f32) -> Vec<MenuRow> {
    let mut out: Vec<MenuRow> = Vec::new();
    let server_busy = ctx.server.joined;
    let local_editable = !ctx.snap.follow_mode && !server_busy;
    out.push((ctx.t("Play"), Action::TrackMenuOp(TrackMenuOp::Play), false));
    if local_editable {
        out.push((ctx.t("Play next"), Action::TrackMenuOp(TrackMenuOp::PlayNext), false));
        out.push((ctx.t("Add to play queue"), Action::TrackMenuOp(TrackMenuOp::AddToQueue), false));
    }
    if ctx.server.can_request {
        out.push((ctx.t("Request on server"), Action::ServerRequestNativeTrack(track.clone()), false));
    }
    out.push((String::new(), Action::None, false));
    if can_album {
        out.push((ctx.t("Go to album"), Action::TrackMenuOp(TrackMenuOp::GoToAlbum), false));
    }
    if global_sources().api(track.source).can_add_to_playlist() {
        out.push((ctx.t("Add to playlist"), Action::TrackMenuOp(TrackMenuOp::AddToPlaylistStage), false));
    }
    if track_link(track).is_some() {
        out.push((ctx.t("Copy link"), Action::TrackMenuOp(TrackMenuOp::CopyLink), false));
    }
    let _ = in_queue;
    let _ = ui;
    out
}

/// QR login modal (NetEase / QQ / Kugou normal / Kugou concept).
pub fn render_login_dialog(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    covers: &mut CoverCache,
    lib: &mut LibraryData,
    win: Rect,
) {
    let w = 364.0f32;
    let h = 468.0f32;
    let r = Rect::new(win.center_x() - w * 0.5, win.center_y() - h * 0.5, w, h);
    ui.occluder = Some(r);
    ui.popup = Some(r);
    ui.shadow(r, 18.0, 1.6);
    ui.card(r, theme::PANEL_RAISED, 18.0);
    ui.stroke_card(r, 18.0, 1.0, theme::PANEL_BORDER);

    ui.text(&ctx.t("Sign in"), r.x + 20.0, r.y + 16.0, 16.0, theme::TEXT_PRIMARY);
    let cb = Rect::new(r.right() - 42.0, r.y + 12.0, 28.0, 28.0);
    draw_icon(ui, IconKind::Close, cb.center_x(), cb.center_y(), 14.0, theme::TEXT_SECONDARY);
    ui.hit(cb, Action::CloseLogin);

    // 4 login kind tabs
    let kinds = [
        (QrLoginKind::Netease, "NetEase", "网易云"),
        (QrLoginKind::Qq, "QQ Music", "QQ音乐"),
        (QrLoginKind::KugouNormal, "Kugou", "酷狗"),
        (QrLoginKind::KugouConcept, "Kugou Concept", "酷狗概念版"),
    ];
    let active_kind = ctx.sources.qr.kind.or_else(|| {
        Some(match lib.source {
            MusicSource::Netease => QrLoginKind::Netease,
            MusicSource::Qq => QrLoginKind::Qq,
            MusicSource::Kugou => QrLoginKind::KugouNormal,
        })
    });
    let tw = (r.w - 32.0) / 4.0;
    for (i, (kind, en, zh)) in kinds.iter().enumerate() {
        let b = Rect::new(r.x + 16.0 + i as f32 * tw, r.y + 50.0, tw - 4.0, 28.0);
        let sel = Some(*kind) == active_kind;
        ui.card(b, if sel { ui.accent.scale_alpha(0.26) } else { theme::CARD }, b.h * 0.5);
        ui.text_center(&ui.trim(&ctx.t2(en, zh), b.w - 6.0, 10.0), b.center_x(), b.center_y() - 4.8, 10.0, if sel { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
        ui.hit(b, Action::StartQrLogin(*kind));
    }

    // Account status for selected source
    let cur_source = match active_kind {
        Some(QrLoginKind::Netease) => MusicSource::Netease,
        Some(QrLoginKind::Qq) => MusicSource::Qq,
        _ => MusicSource::Kugou,
    };
    let (logged_in, summary) = ctx.sources.account_summary(cur_source);
    if logged_in && ctx.sources.qr.phase != QrUiPhase::Loading && ctx.sources.qr.phase != QrUiPhase::WaitingScan {
        let card_r = Rect::new(r.center_x() - 130.0, r.y + 96.0, 260.0, 96.0);
        ui.card(card_r, theme::CARD, 14.0);
        ui.circle(card_r.center_x(), card_r.y + 32.0, 16.0, theme::GREEN);
        draw_icon(ui, IconKind::Check, card_r.center_x(), card_r.y + 32.0, 16.0, ColorF::new(0.05, 0.1, 0.05, 1.0));
        ui.text_center(&ctx.tm(&summary), card_r.center_x(), card_r.y + 58.0, 13.0, theme::TEXT_PRIMARY);
        let lo = Rect::new(r.center_x() - 70.0, card_r.bottom() + 22.0, 140.0, 32.0);
        ui.card(lo, theme::CARD_HOVER, lo.h * 0.5);
        ui.text_center(&ctx.t("Log out"), lo.center_x(), lo.center_y() - 5.5, 12.0, theme::RED_DEFAULT);
        ui.hit(lo, Action::LogoutSource(cur_source));

        ui.text_center(&ctx.t("You are signed in. Scan another account below or log out."), r.center_x(), lo.bottom() + 20.0, 10.5, theme::TEXT_TERTIARY);
    }

    let qr_top = if logged_in { r.y + 248.0 } else { r.y + 92.0 };
    let qr_side = if logged_in { 156.0 } else { 212.0 };
    let qr_card = Rect::new(r.center_x() - qr_side * 0.5, qr_top, qr_side, qr_side);
    ui.card(qr_card, ColorF::new(1.0, 1.0, 1.0, 1.0), 14.0);
    if covers.has_qr_texture() {
        let inner = qr_card.expand(-12.0, -12.0);
        ui.draw_qr(covers.qr_texture_name(), covers.qr_size().0, covers.qr_size().1, inner);
    }

    let phase = ctx.sources.qr.phase;
    let status_y = qr_card.bottom() + 12.0;
    if phase == QrUiPhase::Loading {
        ui.progress_bar(Rect::new(r.center_x() - 80.0, status_y + 6.0, 160.0, 4.0), None);
    } else {
        let msg = if ctx.sources.qr.message.is_empty() {
            match phase {
                QrUiPhase::WaitingScan => ctx.t("Scan the QR code with the mobile app"),
                QrUiPhase::Scanned => ctx.t("Scanned. Confirm login on your phone"),
                QrUiPhase::Success => ctx.t("Signed in successfully"),
                QrUiPhase::Expired => ctx.t("QR code expired. Tap Refresh"),
                QrUiPhase::Failed => ctx.t("Login failed. Try again"),
                QrUiPhase::Idle => ctx.t("Loading QR code..."),
                QrUiPhase::Loading => String::new(),
            }
        } else {
            ctx.tm(&ctx.sources.qr.message)
        };
        ui.text_center(&ui.trim(&msg, r.w - 32.0, 11.5), r.center_x(), status_y, 11.5, if phase == QrUiPhase::Success { theme::GREEN } else if phase == QrUiPhase::Expired || phase == QrUiPhase::Failed { theme::RED_DEFAULT } else { theme::TEXT_PRIMARY });
    }

    // Refresh button when expired/failed or idle
    if matches!(phase, QrUiPhase::Expired | QrUiPhase::Failed | QrUiPhase::Success | QrUiPhase::Idle) {
        let rb = Rect::new(r.center_x() - 70.0, r.bottom() - 48.0, 140.0, 32.0);
        ui.card(rb, ui.accent.scale_alpha(0.85), rb.h * 0.5);
        ui.text_center(&ctx.t("Refresh"), rb.center_x(), rb.center_y() - 5.5, 12.0, theme::TEXT_PRIMARY);
        if let Some(k) = active_kind {
            ui.hit(rb, Action::StartQrLogin(k));
        }
    }

    let _ = approach(0.0, 1.0, 100.0, 16.0);
    let _ = Spring::new(300.0, 28.0, 0.0);
}
