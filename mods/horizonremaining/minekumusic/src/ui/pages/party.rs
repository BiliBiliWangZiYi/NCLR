//! Port of upstream `PartyPage.kt`: ChannelPlayer + Queue / Request / History / Accounts + confirmation modals.

use super::super::action::{Action, DragState, FieldId, ServerTab};
use super::super::canvas::{caret_visible, fmt_time, Ui};
use super::super::context::RenderCtx;
use super::super::cover::{CoverCache};
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::textfield::TextField;
use super::super::theme::{self, ColorF};
use super::super::widgets::{scrollbar};
use crate::music::model::MusicSource;
use crate::network::protocol::{HistoryItem, MessageEntry, MessageTrack};

pub struct PartyState {
    pub tab: ServerTab,
    pub search: TextField,
}

impl Default for PartyState {
    fn default() -> Self {
        Self { tab: ServerTab::Queue, search: TextField::new(80) }
    }
}

pub fn render(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut PartyState, covers: &mut CoverCache, area: Rect, scroll: f32) -> f32 {
    let s = ctx.server;
    let top_pad = 14.0;
    let ch_h = 112.0f32;
    let ch_r = Rect::new(area.x + 20.0, area.y + top_pad, area.w - 40.0, ch_h);
    ui.card(ch_r, ColorF::new(1.0, 1.0, 1.0, 0.065), 14.0);
    ui.stroke_card(ch_r, 14.0, 1.0, theme::PANEL_BORDER);

    // Channel header
    let title = if s.channel_name.is_empty() { ctx.t("Server Music") } else { s.channel_name.clone() };
    ui.text(&ui.trim(&title, ch_r.w - 340.0, 16.0), ch_r.x + 16.0, ch_r.y + 12.0, 16.0, theme::TEXT_PRIMARY);
    let sub = format!("{} {}  ·  {}", s.listeners.max(0), ctx.t2("listening", "人在收听"), ctx.tm(&s.status));
    ui.text(&ui.trim(&sub, ch_r.w - 320.0, 10.5), ch_r.x + 16.0, ch_r.y + 32.0, 10.5, theme::TEXT_TERTIARY);

    // Now playing in channel
    if let Some(entry) = &s.current {
        let mt = &entry.track;
        let tex = covers.texture_for(&mt.cover_url, ctx.pool);
        ui.draw_cover(tex.as_deref(), Rect::new(ch_r.x + 16.0, ch_r.y + 54.0, 44.0, 44.0), 8.0);
        ui.text(&ui.trim(&mt.name, ch_r.w - 360.0, 13.5), ch_r.x + 68.0, ch_r.y + 56.0, 13.5, ui.accent);
        ui.text(&ui.trim(&mt.artists.join(" / "), ch_r.w - 360.0, 11.0), ch_r.x + 68.0, ch_r.y + 75.0, 11.0, theme::TEXT_SECONDARY);
        ui.text(&ui.trim(&format!("{} {}", ctx.t("Requested by"), entry.requester_name), ch_r.w - 360.0, 10.0), ch_r.x + 68.0, ch_r.y + 91.0, 10.0, theme::TEXT_TERTIARY);
        // Votes bar bottom right of text
        if s.votes_required > 0 {
            let vr = Rect::new(ch_r.right() - 380.0, ch_r.y + 60.0, 110.0, 5.0);
            ui.card(vr, theme::TRACK, 2.5);
            let f = (s.votes as f32 / s.votes_required as f32).clamp(0.0, 1.0);
            ui.card(Rect::new(vr.x, vr.y, (vr.w * f).max(2.0), vr.h), ui.accent, 2.5);
            ui.text_center(&format!("{} / {}", s.votes, s.votes_required), vr.center_x(), vr.y + 9.0, 9.5, theme::TEXT_TERTIARY);
        }
    } else {
        ui.text(&ctx.t2("Nothing playing in the channel yet", "频道内暂无正在播放的歌曲"), ch_r.x + 16.0, ch_r.y + 64.0, 12.5, theme::TEXT_SECONDARY);
        ui.text(&ctx.t("Join the channel to request songs and listen together."), ch_r.x + 16.0, ch_r.y + 84.0, 11.0, theme::TEXT_TERTIARY);
    }

    // Right channel buttons
    let bx0 = ch_r.right() - 232.0;
    if s.joined {
        button(ui, Rect::new(bx0, ch_r.y + 12.0, 106.0, 30.0), &ctx.t("Leave channel"), false, true, Action::ServerLeave);
    } else {
        button(ui, Rect::new(bx0, ch_r.y + 12.0, 106.0, 30.0), &ctx.t("Join channel"), true, true, Action::ServerJoin);
    }
    button(ui, Rect::new(bx0 + 114.0, ch_r.y + 12.0, 104.0, 30.0), &ctx.t(if s.channel_paused() { "Resume" } else { "Pause" }), false, true, Action::ServerTogglePause);
    let vr_btn = Rect::new(bx0, ch_r.y + 50.0, 218.0, 48.0);
    ui.card(vr_btn, if s.can_vote { ui.accent.scale_alpha(0.24) } else { theme::CARD }, 10.0);
    ui.stroke_card(vr_btn, 10.0, 1.0, if s.can_vote { ui.accent.scale_alpha(0.5) } else { theme::PANEL_BORDER });
    ui.text_center(&ctx.t("Vote to skip"), vr_btn.center_x(), vr_btn.y + 8.0, 11.5, if s.can_vote { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY });
    ui.text_center(&format!("{}/{} votes", s.votes, s.votes_required.max(1)), vr_btn.center_x(), vr_btn.y + 26.0, 10.0, theme::TEXT_TERTIARY);
    if s.can_vote {
        ui.hit(vr_btn, Action::ServerVote);
    }

    // Tabs
    let tabs_r = Rect::new(area.x + 20.0, ch_r.bottom() + 12.0, area.w - 40.0, 36.0);
    let tabs = [(ServerTab::Queue, ctx.t("Queue")), (ServerTab::Request, ctx.t("Request a song")), (ServerTab::History, ctx.t("History")), (ServerTab::Accounts, ctx.t("Shared accounts"))];
    let tw = tabs_r.w / 4.0;
    for (i, (t, lbl)) in tabs.iter().enumerate() {
        let b = Rect::new(tabs_r.x + i as f32 * tw, tabs_r.y, tw, tabs_r.h);
        let sel = st.tab == *t;
        ui.text_center(&lbl, b.center_x(), b.center_y() - 6.0, 12.5, if sel { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
        if sel {
            ui.card(Rect::new(b.center_x() - 28.0, b.bottom() - 2.0, 56.0, 3.0), ui.accent, 1.5);
        }
        ui.hit(b, Action::ServerTab(*t));
    }

    let body_top = tabs_r.bottom() + 8.0;
    let body = Rect::new(area.x + 20.0, body_top, area.w - 40.0, (area.bottom() - body_top - 8.0).max(60.0));
    match st.tab {
        ServerTab::Queue => render_queue_tab(ui, ctx, body, covers),
        ServerTab::Request => render_request_tab(ui, ctx, st, body, covers, scroll),
        ServerTab::History => render_history_tab(ui, ctx, s.history.as_slice(), body, covers, scroll),
        ServerTab::Accounts => render_accounts_tab(ui, ctx, body),
    }
}

fn button(ui: &mut Ui<'_>, r: Rect, label: &str, accent_fill: bool, enabled: bool, act: Action) {
    let hov = enabled && ui.hover(r);
    let bg = if accent_fill {
        ui.accent.with_alpha(if hov { 0.92 } else { 0.8 })
    } else if enabled {
        ColorF::new(1.0, 1.0, 1.0, if hov { 0.14 } else { 0.08 })
    } else {
        ColorF::new(1.0, 1.0, 1.0, 0.04)
    };
    ui.card(r, bg, r.h * 0.5);
    let col = if accent_fill { theme::TEXT_PRIMARY } else if enabled { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY };
    ui.text_center(&ui.trim(label, r.w - 12.0, 11.5), r.center_x(), r.center_y() - 5.5, 11.5, col);
    if enabled {
        ui.hit(r, act);
    }
}

fn render_queue_tab(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, body: Rect, _covers: &mut CoverCache) -> f32 {
    let s = ctx.server;
    let hdr_h = 32.0f32;
    ui.text(&ctx.t("Channel queue"), body.x + 4.0, body.y + 8.0, 13.0, theme::TEXT_PRIMARY);
    let np = Rect::new(body.right() - 64.0, body.y + 2.0, 58.0, 28.0);
    let pp = Rect::new(body.right() - 128.0, body.y + 2.0, 58.0, 28.0);
    let rf = Rect::new(body.right() - 192.0, body.y + 2.0, 58.0, 28.0);
    button(ui, rf, &ctx.t("Refresh"), false, true, Action::ServerQueuePage(s.queue_page));
    button(ui, pp, "‹", false, s.queue_page > 0, Action::ServerQueuePage((s.queue_page - 1).max(0)));
    button(ui, np, "›", false, s.queue_has_next, Action::ServerQueuePage(s.queue_page + 1));
    ui.text_right(&format!("Page {}", s.queue_page + 1), np.x - 10.0, body.y + 10.0, 10.5, theme::TEXT_TERTIARY);

    let list_r = Rect::new(body.x, body.y + hdr_h, body.w, (body.h - hdr_h).max(40.0));
    if s.queue.is_empty() {
        ui.text_center(&ctx.t2("Queue is empty", "播放队列为空"), list_r.center_x(), list_r.center_y() - 6.0, 13.0, theme::TEXT_TERTIARY);
        return 0.0;
    }
    if ui.begin_clip(list_r) {
        for (i, entry) in s.queue.iter().enumerate() {
            render_message_row(ui, ctx, entry, Rect::new(list_r.x + 4.0, list_r.y + i as f32 * 48.0 + 2.0, list_r.w - 16.0, 44.0), i, true);
        }
        ui.end_clip();
    }
    (s.queue.len() as f32 * 48.0 - list_r.h).max(0.0)
}

fn render_message_row(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, e: &MessageEntry, r: Rect, idx: usize, show_withdraw: bool) {
    if ui.hover(r) {
        ui.card(r, ColorF::new(1.0, 1.0, 1.0, 0.05), 8.0);
    }
    ui.text(&format!("{}", idx + 1), r.x + 8.0, r.center_y() - 6.0, 11.5, theme::TEXT_TERTIARY);
    let right_reserve = if show_withdraw { 170.0 } else { 60.0 };
    let tx = r.x + 34.0;
    let tw = (r.right() - tx - right_reserve).max(80.0);
    ui.text(&ui.trim(&e.track.name, tw, 12.5), tx, r.y + 5.0, 12.5, theme::TEXT_PRIMARY);
    let sub = format!("{} · {}", e.track.artists.join(" / "), e.requester_name);
    ui.text(&ui.trim(&sub, tw, 10.5), tx, r.y + 23.0, 10.5, theme::TEXT_TERTIARY);
    ui.text_right(&fmt_time(e.track.duration_ms), r.right() - 130.0, r.center_y() - 5.0, 11.0, theme::TEXT_TERTIARY);
    if show_withdraw {
        let wb = Rect::new(r.right() - 92.0, r.center_y() - 12.0, 78.0, 24.0);
        button(ui, wb, &ctx.t("Withdraw"), false, ctx.server.joined, Action::ServerWithdraw(e.entry_id.clone()));
    }
}

fn render_request_tab(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut PartyState, body: Rect, covers: &mut CoverCache, _scroll: f32) -> f32 {
    let s = ctx.server;
    // Search bar
    let sb = Rect::new(body.x + 4.0, body.y + 4.0, (body.w * 0.62).max(200.0), 36.0);
    let f_hov = ui.hover(sb);
    ui.card(sb, if st.search.focused { theme::CARD_HOVER } else { theme::CARD }, sb.h * 0.5);
    ui.stroke_card(sb, sb.h * 0.5, 1.0, if st.search.focused { ui.accent.scale_alpha(0.7) } else { theme::PANEL_BORDER });
    let ft = ui.trim(&st.search.text, sb.w - 24.0, 12.5);
    if st.search.text.is_empty() && !st.search.focused {
        ui.text(&ctx.t("Search songs to request..."), sb.x + 14.0, sb.center_y() - 6.0, 12.0, theme::TEXT_TERTIARY);
    } else {
        ui.text(&ft, sb.x + 14.0, sb.center_y() - 6.0, 12.5, theme::TEXT_PRIMARY);
        if st.search.focused && caret_visible(ui.now_ms) {
            let cx = sb.x + 15.0 + ui.width(&ft, 12.5);
            ui.line(cx, sb.center_y() - 7.0, cx, sb.center_y() + 7.0, 1.2, ui.accent);
        }
    }
    ui.hit(sb, Action::FocusField(FieldId::ServerSearch));

    let search_btn = Rect::new(sb.right() + 10.0, sb.y + 2.0, 84.0, 32.0);
    button(ui, search_btn, &ctx.t(if s.searching { "..." } else { "Search" }), true, !s.searching, Action::SubmitServerSearch);

    // Search source chips
    let mut sx = search_btn.right() + 12.0;
    let sources = if s.sources.is_empty() { MusicSource::ALL.to_vec() } else { s.sources.clone() };
    for src in sources {
        if sx + 66.0 > body.right() {
            break;
        }
        let cb = Rect::new(sx, sb.y + 5.0, 64.0, 26.0);
        let sel = s.search_source == src;
        ui.card(cb, if sel { ui.accent.scale_alpha(0.26) } else { theme::CARD }, cb.h * 0.5);
        ui.text_center(&ctx.t(src.label()), cb.center_x(), cb.center_y() - 5.0, 10.0, if sel { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
        ui.hit(cb, Action::ServerSelectSearchSource(src));
        sx += 70.0;
    }

    let list_top = sb.bottom() + 12.0;
    if !s.request_feedback.is_empty() {
        let fb = Rect::new(body.x + 4.0, list_top, body.w - 8.0, 28.0);
        ui.card(fb, ui.accent.scale_alpha(0.16), fb.h * 0.5);
        ui.text(&ui.trim(&ctx.tm(&s.request_feedback), fb.w - 20.0, 11.0), fb.x + 10.0, fb.center_y() - 5.0, 11.0, theme::TEXT_PRIMARY);
    }
    let rows_top = if s.request_feedback.is_empty() { list_top } else { list_top + 34.0 };
    let rows_h = (body.bottom() - rows_top - 38.0).max(40.0);
    let rows_r = Rect::new(body.x, rows_top, body.w, rows_h);

    if s.search_results.is_empty() {
        let msg = if s.searching { ctx.t("Searching...") } else { ctx.t2("Type a song name and press Enter to request it", "输入歌名后按回车即可点歌") };
        ui.text_center(&msg, rows_r.center_x(), rows_r.center_y() - 6.0, 12.5, theme::TEXT_TERTIARY);
    } else {
        if ui.begin_clip(rows_r) {
            for (i, mt) in s.search_results.iter().enumerate() {
                let r = Rect::new(rows_r.x + 4.0, rows_r.y + i as f32 * 46.0, rows_r.w - 12.0, 42.0);
                if r.bottom() < rows_r.y || r.y > rows_r.bottom() {
                    continue;
                }
                let hov = ui.hover(r);
                if hov {
                    ui.card(r, theme::CARD_HOVER, 8.0);
                }
                let tex = if mt.cover_url.is_empty() { None } else { covers.texture_for(&mt.cover_url, ctx.pool) };
                ui.draw_cover(tex.as_deref(), Rect::new(r.x + 5.0, r.y + 5.0, 32.0, 32.0), 6.0);
                let tx = r.x + 46.0;
                let tw = (r.right() - tx - 136.0).max(80.0);
                ui.text(&ui.trim(&mt.name, tw, 12.5), tx, r.y + 5.0, 12.5, theme::TEXT_PRIMARY);
                ui.text(&ui.trim(&mt.artists.join(" / "), tw, 10.5), tx, r.y + 23.0, 10.5, theme::TEXT_SECONDARY);
                ui.text_right(&fmt_time(mt.duration_ms), r.right() - 98.0, r.center_y() - 5.0, 10.5, theme::TEXT_TERTIARY);
                let qb = Rect::new(r.right() - 88.0, r.center_y() - 13.0, 78.0, 26.0);
                button(ui, qb, &ctx.t("Request"), true, s.can_request && !s.requesting_song, Action::ServerRequestTrack(mt.clone()));
                if s.can_request && !s.requesting_song {
                    ui.hit(Rect::new(r.x, r.y, r.w - 96.0, r.h), Action::ServerRequestTrack(mt.clone()));
                }
            }
            ui.end_clip();
        }
    }

    // Pagination bottom bar
    let py = body.bottom() - 32.0;
    let pp = Rect::new(body.x + 4.0, py, 72.0, 28.0);
    let np = Rect::new(body.x + 82.0, py, 72.0, 28.0);
    let can_prev = s.search_page > 0;
    button(ui, pp, &format!("‹ {}", ctx.t("Prev")), false, can_prev, Action::ServerSearchPage((s.search_page - 1).max(0)));
    button(ui, np, &format!("{} ›", ctx.t("Next")), false, s.search_has_next, Action::ServerSearchPage(s.search_page + 1));
    ui.text(&format!("{} {}", ctx.t("Page"), s.search_page), np.right() + 14.0, py + 8.0, 11.0, theme::TEXT_SECONDARY);
    let _ = can_prev;
    let _ = DragState::None;
    0.0
}

fn render_history_tab(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, items: &[HistoryItem], body: Rect, covers: &mut CoverCache, _scroll: f32) -> f32 {
    let s = ctx.server;
    button(ui, Rect::new(body.right() - 104.0, body.y + 2.0, 100.0, 28.0), &ctx.t("Refresh"), false, true, Action::ServerHistoryRefresh);
    ui.text(&ctx.t("Recently played on the channel"), body.x + 4.0, body.y + 9.0, 13.0, theme::TEXT_PRIMARY);
    let top = body.y + 36.0;
    let rows_h = (body.bottom() - top - 38.0).max(40.0);
    if items.is_empty() {
        ui.text_center(&ctx.t(if s.history_available { "No history yet" } else { "History unavailable" }), body.center_x(), body.center_y() - 6.0, 12.5, theme::TEXT_TERTIARY);
    } else if ui.begin_clip(Rect::new(body.x, top, body.w, rows_h)) {
        for (i, it) in items.iter().enumerate() {
            let r = Rect::new(body.x + 4.0, top + i as f32 * 46.0, body.w - 12.0, 42.0);
            if r.bottom() < top || r.y > top + rows_h {
                continue;
            }
            if ui.hover(r) {
                ui.card(r, theme::CARD_HOVER, 8.0);
            }
            let tex = if it.track.cover_url.is_empty() { None } else { covers.texture_for(&it.track.cover_url, ctx.pool) };
            ui.draw_cover(tex.as_deref(), Rect::new(r.x + 5.0, r.y + 5.0, 32.0, 32.0), 6.0);
            let tx = r.x + 46.0;
            let tw = (r.right() - tx - 150.0).max(80.0);
            ui.text(&ui.trim(&it.track.name, tw, 12.5), tx, r.y + 5.0, 12.5, theme::TEXT_PRIMARY);
            let sub = format!("{} · {} · {}", it.track.artists.join(" / "), it.requester_name, ctx.t(if it.automatic { "Auto" } else { "Requested" }));
            ui.text(&ui.trim(&sub, tw, 10.5), tx, r.y + 23.0, 10.5, theme::TEXT_TERTIARY);
            button(ui, Rect::new(r.right() - 104.0, r.center_y() - 12.0, 94.0, 24.0), &ctx.t2("Play again", "再次点歌"), false, s.can_request, Action::ServerRequestTrack(it.track.clone()));
        }
        ui.end_clip();
    }
    let py = body.bottom() - 32.0;
    button(ui, Rect::new(body.x + 4.0, py, 72.0, 28.0), &format!("‹ {}", ctx.t("Prev")), false, s.history_page > 0, Action::ServerHistoryPage((s.history_page - 1).max(0)));
    button(ui, Rect::new(body.x + 82.0, py, 72.0, 28.0), &format!("{} ›", ctx.t("Next")), false, true, Action::ServerHistoryPage(s.history_page + 1));
    0.0
}

fn render_accounts_tab(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, body: Rect) -> f32 {
    let s = ctx.server;
    ui.text(&ctx.t2("Shared source accounts", "共享音源账号"), body.x + 4.0, body.y + 8.0, 13.0, theme::TEXT_PRIMARY);
    ui.text(&ctx.t2("Contribute a VIP session so everyone can request lossless tracks.", "共享你的会员登录态，帮助大家点播会员歌曲。"), body.x + 4.0, body.y + 27.0, 10.5, theme::TEXT_TERTIARY);
    if s.accounts.is_empty() {
        ui.text_center(&ctx.t2("No shared accounts on this server yet", "服务器暂未配置共享账号"), body.center_x(), body.center_y() - 6.0, 12.5, theme::TEXT_TERTIARY);
        return 0.0;
    }
    let top = body.y + 48.0;
    for (i, acc) in s.accounts.iter().enumerate() {
        let r = Rect::new(body.x + 4.0, top + i as f32 * 54.0, body.w - 8.0, 48.0);
        if r.bottom() > body.bottom() {
            break;
        }
        ui.card(r, ColorF::new(1.0, 1.0, 1.0, 0.06), 10.0);
        let src_label = MusicSource::from_key(&acc.source).map(|m| ctx.t(m.label())).unwrap_or_else(|| acc.source.clone());
        ui.text(&src_label, r.x + 12.0, r.y + 7.0, 12.5, theme::TEXT_PRIMARY);
        let state_txt = if acc.busy { ctx.t2("In use", "占用中") } else if acc.free { ctx.t2("Free", "空闲") } else { acc.state.clone() };
        ui.text(&format!("{} · {}", acc.contributor, state_txt), r.x + 12.0, r.y + 25.0, 10.5, if acc.free { theme::GREEN } else { theme::TEXT_TERTIARY });
        if acc.can_remove {
            button(ui, Rect::new(r.right() - 88.0, r.center_y() - 13.0, 78.0, 26.0), &ctx.t("Remove"), false, !acc.busy, Action::ServerWithdrawAccount(acc.clone()));
        }
        if acc.can_share {
            let x = if acc.can_remove { r.right() - 176.0 } else { r.right() - 88.0 };
            button(ui, Rect::new(x, r.center_y() - 13.0, 78.0, 26.0), &ctx.t2("Share", "共享"), true, !acc.busy, Action::ServerShareAccount(acc.clone()));
        }
    }
    0.0
}

/// Server-side modal overlays (payment confirmation, personal playback confirmation, channel QR login).
pub fn render_server_modals(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, covers: &mut CoverCache, win: Rect) {
    let s = ctx.server;
    if let Some(pr) = &s.pending_request {
        let w = 390.0f32;
        let h = 220.0f32;
        let r = Rect::new(win.center_x() - w * 0.5, win.center_y() - h * 0.5, w, h);
        block_input_under_modal(ui, win);
        ui.occluder = Some(r);
        ui.popup = Some(r);
        ui.shadow(r, 16.0, 1.5);
        ui.card(r, theme::PANEL_RAISED, 16.0);
        ui.stroke_card(r, 16.0, 1.0, ui.accent.scale_alpha(0.45));
        ui.text(&ctx.t("Confirm song request"), r.x + 20.0, r.y + 16.0, 15.0, theme::TEXT_PRIMARY);
        for (li, line) in ui.wrap2(&pr.song_name, r.w - 40.0, 13.5).iter().enumerate() { ui.text(line, r.x + 20.0, r.y + 44.0 + li as f32 * 19.0, 13.5, theme::TEXT_SECONDARY); }
        ui.text(&format!("{} {}", pr.amount, pr.currency), r.x + 20.0, r.y + 94.0, 24.0, ui.accent);
        let secs_left = pr.expires_at_ms.saturating_sub(ui.now_ms) / 1000;
        ui.text(&format!("{} {}s", ctx.t2("Expires in", "剩余支付时间"), secs_left), r.x + 20.0, r.y + 128.0, 11.0, theme::TEXT_TERTIARY);
        let cb = Rect::new(r.right() - 194.0, r.bottom() - 52.0, 82.0, 34.0);
        let okb = Rect::new(r.right() - 104.0, r.bottom() - 52.0, 84.0, 34.0);
        button(ui, cb, &ctx.t("Cancel"), false, true, Action::ServerCancelRequest);
        button(ui, okb, &ctx.t("Confirm"), true, true, Action::ServerConfirmRequest);
    } else if let Some(pp) = &s.pending_personal {
        let w = 400.0f32;
        let h = 190.0f32;
        let r = Rect::new(win.center_x() - w * 0.5, win.center_y() - h * 0.5, w, h);
        block_input_under_modal(ui, win);
        ui.occluder = Some(r);
        ui.popup = Some(r);
        ui.shadow(r, 16.0, 1.5);
        ui.card(r, theme::PANEL_RAISED, 16.0);
        ui.stroke_card(r, 16.0, 1.0, theme::PANEL_BORDER);
        ui.text(&ctx.t2("Play personal queue?", "切换为个人播放？"), r.x + 20.0, r.y + 16.0, 15.0, theme::TEXT_PRIMARY);
        let desc = format!("{} {}. {}", ctx.t2("This will pause channel sync and play", "这将暂停频道同步并在本地播放"), pp.tracks.len(), ctx.t("songs"));
        for (li, line) in ui.wrap2(&desc, r.w - 40.0, 12.5).iter().enumerate() { ui.text(line, r.x + 20.0, r.y + 46.0 + li as f32 * 19.0, 12.5, theme::TEXT_SECONDARY); }
        let cb = Rect::new(r.right() - 194.0, r.bottom() - 52.0, 82.0, 34.0);
        let okb = Rect::new(r.right() - 104.0, r.bottom() - 52.0, 84.0, 34.0);
        button(ui, cb, &ctx.t("Cancel"), false, true, Action::ServerCancelPersonal);
        button(ui, okb, &ctx.t("Confirm"), true, true, Action::ServerConfirmPersonal);
    } else if let Some(sl) = &s.server_login {
        let w = 340.0f32;
        let h = 424.0f32;
        let r = Rect::new(win.center_x() - w * 0.5, win.center_y() - h * 0.5, w, h);
        block_input_under_modal(ui, win);
        ui.occluder = Some(r);
        ui.popup = Some(r);
        ui.shadow(r, 18.0, 1.5);
        ui.card(r, theme::PANEL_RAISED, 18.0);
        ui.stroke_card(r, 18.0, 1.0, theme::PANEL_BORDER);
        ui.text_center(&ctx.t2("Scan to share account", "扫码登录共享账号"), r.center_x(), r.y + 18.0, 15.0, theme::TEXT_PRIMARY);
        let b64 = sl.image.split_once(',').map(|(_, b)| b).unwrap_or(sl.image.as_str());
        use base64::Engine as _;
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
            covers.update_qr_png(hash_str(&sl.session_id), Some(&bytes));
        }
        let qr_card = Rect::new(r.center_x() - 110.0, r.y + 52.0, 220.0, 220.0);
        ui.card(qr_card, ColorF::new(1.0, 1.0, 1.0, 1.0), 12.0);
        if covers.has_qr_texture() {
            ui.draw_qr(covers.qr_texture_name(), covers.qr_size().0, covers.qr_size().1, qr_card.expand(-14.0, -14.0));
        }
        ui.text_center(&sl.source.to_uppercase(), r.center_x(), qr_card.bottom() + 14.0, 12.0, ui.accent);
        ui.text_center(&ctx.t2(&sl.state, &sl.state), r.center_x(), qr_card.bottom() + 38.0, 11.5, theme::TEXT_SECONDARY);
        button(ui, Rect::new(r.center_x() - 65.0, r.bottom() - 52.0, 130.0, 34.0), &ctx.t("Close"), false, true, Action::ServerCloseLogin);
    }
}

fn block_input_under_modal(ui: &mut Ui<'_>, win: Rect) {
    ui.occluder = Some(win);
}

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
