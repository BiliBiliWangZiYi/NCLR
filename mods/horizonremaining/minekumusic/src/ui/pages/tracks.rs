//! Port of upstream `TracksPage.kt`: Playlist / Search / Queue list + Coverflow view, filter, header actions.

use super::super::action::{Action, FieldId};
use super::super::anim::approach;
use super::super::canvas::{caret_visible, fmt_time, Ui};
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::library::LibraryData;
use super::super::nav::Page;
use super::super::textfield::TextField;
use super::super::theme::{self, ColorF};
use super::super::widgets::{self, scrollbar};
use crate::music::model::Track;

pub struct TracksState {
    pub filter: TextField,
    pub coverflow_target: f32,
    pub coverflow_pos: f32,
    pub filtered_tracks: Vec<Track>,
    pub cache_key: String,
}

impl Default for TracksState {
    fn default() -> Self {
        Self { filter: TextField::new(60), coverflow_target: 0.0, coverflow_pos: 0.0, filtered_tracks: Vec::new(), cache_key: String::new() }
    }
}

/// Pure filter used by TracksPage (`filterText` matches name, artist or album case-insensitively).
pub fn filter_track_indices(tracks: &[Track], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..tracks.len()).collect();
    }
    tracks.iter().enumerate().filter(|(_, t)| {
        t.name.to_lowercase().contains(&q)
            || t.artists.iter().any(|a| a.to_lowercase().contains(&q))
            || t.album_name.to_lowercase().contains(&q)
    }).map(|(i, _)| i).collect()
}

/// Coverflow card geometry for signed distance `d` from the focused card.
/// Returns `(offset_x_from_center, card_edge, alpha)` — side cards compress horizontally for perspective feel.
pub fn coverflow_card_transform(d: f32, view_w: f32) -> (f32, f32, f32) {
    let ad = d.abs().min(6.0);
    let spacing = (view_w * 0.19).clamp(90.0, 190.0);
    let ox = (d.signum() * ad.powf(0.86)) * spacing;
    let edge = (view_w * 0.30).clamp(130.0, 240.0) / (1.0 + ad * 0.24);
    let alpha = (1.0 / (1.0 + ad * 0.42)).max(0.12);
    (ox, edge, alpha)
}

pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut TracksState,
    covers: &mut CoverCache,
    lib: &LibraryData,
    area: Rect,
    scroll: f32,
) -> (f32, f32) {
    let page = lib.nav().page;
    let cover_view = lib.nav().cover_view;
    let cur_track_key = ctx.snap.current.as_ref().map(|t| t.key()).unwrap_or_default();

    // Base tracks & title for current page
    let (title, base_tracks): (String, Vec<Track>) = match page {
        Page::Search => (format!("\"{}\"", lib.nav().last_query), lib.search_results.clone()),
        Page::Queue => (ctx.t("Now Playing"), ctx.snap.queue.as_ref().clone()),
        Page::Playlist => {
            let pl_title = if lib.nav().library_mode {
                lib.nav().opened.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| ctx.t("Playlists"))
            } else {
                lib.nav().opened.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| ctx.t("Playlists"))
            };
            (pl_title, lib.tracks.clone())
        }
        _ => (String::new(), Vec::new()),
    };

    // Header
    let (hdy, ha) = ui.header_shift();
    ui.push_translate(hdy, 0.0);
    ui.push_opacity(ha);
    let mut hx = area.x + 22.0;
    if page == Page::Playlist && !lib.nav().library_mode && lib.nav().back_page.is_some() || page == Page::Search && lib.nav().back_page.is_some() {
        let bb = Rect::new(hx, area.y + 12.0, 30.0, 30.0);
        draw_icon(ui, IconKind::Back, bb.center_x(), bb.center_y(), 18.0, theme::TEXT_PRIMARY);
        ui.hit(bb, Action::GoBack);
        hx += 36.0;
    }

    let head_right = area.right() - 20.0;
    // Right side buttons laid out right-to-left: Covers/List toggle, Locate (list only), Cover view icon etc.
    let tv = Rect::new(head_right - 118.0, area.y + 16.0, 118.0, 30.0);
    let half = tv.w * 0.5;
    ui.card(tv, ColorF::new(1.0, 1.0, 1.0, 0.07), tv.h * 0.5);
    for (i, (lbl, on)) in [(ctx.t("List"), !cover_view), (ctx.t("Covers"), cover_view)].iter().enumerate() {
        let b = Rect::new(tv.x + i as f32 * half, tv.y, half, tv.h);
        if *on {
            ui.card(b.expand(-2.0, -2.0), theme::PANEL_SELECTION, 7.0);
        }
        ui.text_center(lbl, b.center_x(), b.center_y() - 5.0, 11.5, if *on { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    }
    ui.hit(Rect::new(tv.x, tv.y, half, tv.h), Action::ToggleCoverView);
    ui.hit(Rect::new(tv.x + half, tv.y, half, tv.h), Action::ToggleCoverView);

    let locate_b = Rect::new(tv.x - 78.0, area.y + 16.0, 70.0, 30.0);
    if ui.hover(locate_b) {
        ui.card(locate_b, theme::CARD_HOVER, locate_b.h * 0.5);
    }
    ui.text_center(&ctx.t("Locate"), locate_b.center_x(), locate_b.center_y() - 5.0, 11.5, theme::TEXT_SECONDARY);
    ui.hit(locate_b, Action::LocateCurrent);

    let ck = format!("{:?}|{}|{}|{}|{}|{}", page, lib.nav().last_query, st.filter.text, lib.tracks.len(), ctx.snap.queue.len(), ctx.snap.revision);
    let cache_ok = st.cache_key == ck && st.filtered_tracks.len() <= base_tracks.len();
    if !cache_ok {
        st.cache_key = ck;
        let idx = filter_track_indices(&base_tracks, &st.filter.text);
        st.filtered_tracks = idx.into_iter().map(|i| base_tracks[i].clone()).collect();
        st.coverflow_target = 0.0;
        st.coverflow_pos = 0.0;
    }

    let play_all_b = Rect::new(tv.x - 78.0 - 96.0, area.y + 15.0, 90.0, 32.0);
    if !st.filtered_tracks.is_empty() {
        ui.card(play_all_b, ColorF::new(1.0, 1.0, 1.0, if ui.hover(play_all_b) { 0.95 } else { 0.88 }), play_all_b.h * 0.5);
        draw_icon(ui, IconKind::Play, play_all_b.x + 19.0, play_all_b.center_y(), 14.0, ColorF::new(0.08, 0.08, 0.1, 1.0));
        ui.text(&ctx.t("Play all"), play_all_b.x + 33.0, play_all_b.center_y() - 5.5, 11.5, ColorF::new(0.1, 0.1, 0.12, 1.0));
        let play_tracks = st.filtered_tracks.clone();
        ui.hit(play_all_b, Action::PlayTracks { tracks: play_tracks, index: 0 });
    }

    // Title & subtitle
    let title_w = (play_all_b.x - hx - 24.0).max(80.0);
    ui.text(&ui.trim(&title, title_w, 21.0), hx, area.y + 11.0, 21.0, theme::TEXT_PRIMARY);
    let shown_count = st.filtered_tracks.len();
    let mut subtitle = format!("{} {}", shown_count, ctx.t2("songs", "首歌曲"));
    if !st.filter.text.trim().is_empty() {
        subtitle = format!("{}/{} {}", shown_count, base_tracks.len(), ctx.t2("filtered", "筛选后"));
    }
    ui.text(&subtitle, hx, area.y + 38.0, 11.0, theme::TEXT_TERTIARY);
    ui.pop_opacity();
    ui.pop_transform();

    // Filter box (below header)
    let show_filter = base_tracks.len() >= 8 || !st.filter.text.is_empty() || st.filter.focused;
    let f_top = area.y + 64.0;
    let mut content_top = f_top;
    if page != Page::Queue && show_filter {
        let fr = Rect::new(area.x + 22.0, f_top, 260.0, 30.0);
        let focused = st.filter.focused;
        ui.card(fr, if focused { ColorF::new(1.0, 1.0, 1.0, 0.11) } else { theme::CARD }, fr.h * 0.5);
        ui.stroke_card(fr, fr.h * 0.5, 1.0, if focused { ui.accent.scale_alpha(0.6) } else { theme::PANEL_BORDER });
        let t_show = ui.trim(&st.filter.text, fr.w - 46.0, 11.5);
        if st.filter.text.is_empty() && !focused {
            ui.text(&ctx.t("Filter this list..."), fr.x + 12.0, fr.center_y() - 5.5, 11.5, theme::TEXT_TERTIARY);
        } else {
            ui.text(&t_show, fr.x + 12.0, fr.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
            if focused && caret_visible(ui.now_ms) {
                let cx = fr.x + 13.0 + ui.width(&t_show, 11.5);
                ui.line(cx, fr.center_y() - 6.0, cx, fr.center_y() + 6.0, 1.2, ui.accent);
            }
        }
        if !st.filter.text.is_empty() {
            let clr = Rect::new(fr.right() - 28.0, fr.y + 5.0, 22.0, 20.0);
            draw_icon(ui, IconKind::Close, clr.center_x(), clr.center_y(), 11.0, theme::TEXT_TERTIARY);
            ui.hit(clr, Action::ClearTracksFilter);
        }
        ui.hit(Rect::new(fr.x, fr.y, fr.w - 30.0, fr.h), Action::FocusField(FieldId::TracksFilter));
        content_top = fr.bottom() + 10.0;
    }

    let list_r = Rect::new(area.x + 16.0, content_top, area.w - 32.0, (area.bottom() - content_top - 8.0).max(40.0));
    if base_tracks.is_empty() {
        let msg = if page == Page::Search && lib.searching {
            ctx.t("Searching...")
        } else if page == Page::Search {
            if lib.nav().last_query.is_empty() { ctx.t("Search by song or artist") } else { ctx.t("No results") }
        } else if page == Page::Queue {
            ctx.t("Nothing in the queue yet")
        } else if lib.loading_playlist_id.is_some() {
            ctx.t("Loading...")
        } else {
            ctx.t("No songs to display")
        };
        // Equalizer bars motif
        let heights = [4.0f32, 9.0, 19.0, 10.0, 26.0, 42.0, 22.0, 32.0, 52.0, 34.0, 16.0, 28.0, 12.0, 19.0, 10.0, 6.0, 4.0];
        let cx = list_r.center_x();
        for (i, h) in heights.iter().enumerate() {
            let col = ColorF::new(1.0, 1.0, 1.0, 0.22).mix(ui.accent, (h / 42.0).min(1.0));
            ui.card(Rect::new(cx + (i as f32 - 8.0) * 7.0 - 2.0, list_r.center_y() - 44.0 - h * 0.5, 4.0, *h), col, 2.0);
        }
        ui.text_center(&msg, cx, list_r.center_y() - 22.0, 14.0, theme::TEXT_SECONDARY);
        if lib.loading_playlist_id.is_some() {
            ui.progress_bar(Rect::new(cx - 90.0, list_r.center_y() + 4.0, 180.0, 4.0), None);
        }
        return (0.0, list_r.h);
    }

    if cover_view {
        let cf_tracks = st.filtered_tracks.clone();
        render_coverflow(ui, ctx, covers, st, &cf_tracks, list_r, &cur_track_key);
        return (0.0, list_r.h);
    }

    // Column headers
    ui.text(&ctx.t("TITLE"), list_r.x + 66.0, list_r.y + 2.0, 10.0, theme::TEXT_TERTIARY);
    ui.text_right(&ctx.t("TIME"), list_r.right() - 36.0, list_r.y + 2.0, 10.0, theme::TEXT_TERTIARY);
    let rows_top = list_r.y + 20.0;
    let rows_r = Rect::new(list_r.x, rows_top, list_r.w, (list_r.bottom() - rows_top).max(20.0));
    let row_h = 48.0f32;
    let content_h = st.filtered_tracks.len() as f32 * row_h + 8.0;
    let max_s = (content_h - rows_r.h).max(0.0);
    let sc = scroll.clamp(0.0, max_s);

    let first = ((sc / row_h).floor() as usize).saturating_sub(1);
    let last = (((sc + rows_r.h) / row_h).ceil() as usize + 1).min(st.filtered_tracks.len());
    if ui.begin_clip(rows_r) {
        for vis_i in first..last {
            let t = &st.filtered_tracks[vis_i];
            let rr = Rect::new(rows_r.x + 2.0, rows_r.y + vis_i as f32 * row_h - sc, rows_r.w - 14.0, row_h - 3.0);
            let is_cur = !cur_track_key.is_empty() && t.key() == cur_track_key;
            let main_act = if page == Page::Queue { Action::PlayIndex(vis_i) } else { Action::PlayFilteredIndex(vis_i) };
            let menu_act = Action::OpenTrackMenu { track: t.clone(), in_queue: page == Page::Queue, can_album: true };
            let show_like = t.source != crate::music::model::MusicSource::Kugou && global_sources_can_like(t);
            widgets::track_row(ui, covers, ctx.pool, t, rr, vis_i, ctx.is_playing() && is_cur, is_cur, lib_liked_of(ctx, t), show_like, fmt_time(t.duration_ms), main_act, menu_act);
        }
        ui.end_clip();
    }
    let sb = Rect::new(rows_r.right() - 6.0, rows_r.y, 6.0, rows_r.h);
    scrollbar(ui, "tracks_list", sb, sc, content_h, rows_r.h);
    (sc, content_h)
}

fn global_sources_can_like(t: &Track) -> bool {
    crate::sources::global_sources().api(t.source).can_like()
}

fn lib_liked_of(ctx: &RenderCtx<'_>, t: &Track) -> bool {
    ctx.sources.is_liked(t.source, t)
}

#[allow(clippy::too_many_arguments)]
fn render_coverflow(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    covers: &mut CoverCache,
    st: &mut TracksState,
    list: &[Track],
    r: Rect,
    cur_key: &str,
) {
    if list.is_empty() {
        return;
    }
    let n = list.len() as f32;
    st.coverflow_target = st.coverflow_target.clamp(0.0, (n - 1.0).max(0.0));
    st.coverflow_pos = approach(st.coverflow_pos, st.coverflow_target, 120.0, ui.frame_dt_ms);

    // Auto-locate current track once if it exists in filtered list
    // (triggered externally by Locate action setting `coverflow_target`).

    let cx = r.center_x();
    let cy = r.center_y() - 18.0;

    // Draw side cards back-to-front, center last
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|a, b| {
        let da = (*a as f32 - st.coverflow_pos).abs();
        let db = (*b as f32 - st.coverflow_pos).abs();
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in order {
        let d = i as f32 - st.coverflow_pos;
        if d.abs() > 5.2 {
            continue;
        }
        let (ox, edge, alpha) = coverflow_card_transform(d, r.w);
        // Fake perspective tilt: compress width more as distance grows, keep height from edge with slight skew
        let persp_w = edge * (1.0 - (d.abs() * 0.07).min(0.32));
        let cr = Rect::new(cx + ox - persp_w * 0.5, cy - edge * 0.5, persp_w, edge);
        let t = &list[i];
        let tex = if t.cover_url.is_empty() { None } else { covers.texture_for(&t.cover_url, ctx.pool) };
        ui.push_opacity(alpha);
        ui.shadow(cr, 12.0, (1.2 - d.abs() * 0.15).max(0.2));
        ui.draw_cover(tex.as_deref(), cr, 12.0);
        ui.pop_opacity();
        // Click side card to focus, center card to play
        let act = if d.abs() < 0.5 { Action::PlayFilteredIndex(i) } else { Action::CoverflowFocus(i as i32) };
        ui.hit(cr, act);
    }

    let focus_i = (st.coverflow_pos.round() as usize).min(list.len() - 1);
    let ft = &list[focus_i];
    ui.text_center(&ui.trim(&ft.name, r.w * 0.7, 16.0), cx, cy + (r.w * 0.30).clamp(130.0, 240.0) * 0.5 + 18.0, 16.0, theme::TEXT_PRIMARY);
    ui.text_center(&ui.trim(&ft.artists.join(" / "), r.w * 0.6, 12.0), cx, cy + (r.w * 0.30).clamp(130.0, 240.0) * 0.5 + 40.0, 12.0, theme::TEXT_SECONDARY);

    // Prev / Next arrows
    let lb = Rect::new(r.x + 18.0, cy - 22.0, 44.0, 44.0);
    let rb = Rect::new(r.right() - 62.0, cy - 22.0, 44.0, 44.0);
    ui.circle(lb.center_x(), lb.center_y(), 22.0, ColorF::new(1.0, 1.0, 1.0, if ui.hover(lb) { 0.16 } else { 0.08 }));
    ui.circle(rb.center_x(), rb.center_y(), 22.0, ColorF::new(1.0, 1.0, 1.0, if ui.hover(rb) { 0.16 } else { 0.08 }));
    draw_icon(ui, IconKind::ChevronLeft, lb.center_x(), lb.center_y(), 20.0, theme::TEXT_PRIMARY);
    draw_icon(ui, IconKind::ChevronRight, rb.center_x(), rb.center_y(), 20.0, theme::TEXT_PRIMARY);
    ui.hit(lb, Action::CoverflowFocus((st.coverflow_target as i32 - 1).max(0)));
    ui.hit(rb, Action::CoverflowFocus(((st.coverflow_target as i32 + 1) as usize).min(list.len().saturating_sub(1)) as i32));

    // Focus current button
    let loc = Rect::new(cx - 56.0, r.bottom() - 26.0, 112.0, 22.0);
    ui.card(loc, theme::CARD, 11.0);
    ui.text_center(&ctx.t("Locate"), loc.center_x(), loc.center_y() - 4.5, 10.5, theme::TEXT_SECONDARY);
    if !cur_key.is_empty() {
        if let Some(pos_in) = list.iter().position(|bi| bi.key() == cur_key) {
            ui.hit(loc, Action::CoverflowFocus(pos_in as i32));
        }
    }
}

#[cfg(test)]
mod coverflow_tests {
    use super::coverflow_card_transform;

    #[test]
    fn coverflow_card_transform_decays_offset_alpha_and_stays_bounded() {
        let (x0, edge0, a0) = coverflow_card_transform(0.0, 900.0);
        assert_eq!(x0, 0.0);
        assert!(edge0 > 0.0 && (a0 - 1.0).abs() < 1e-6);
        let (x1, _, a1) = coverflow_card_transform(1.0, 900.0);
        let (x2, edge2, a2) = coverflow_card_transform(2.0, 900.0);
        assert!(x2 > x1 && x1 > 0.0);
        assert!(a0 > a1 && a1 > a2);
        assert!(edge2 > 0.0);
        let (_, _, far_a) = coverflow_card_transform(50.0, 900.0);
        assert!(far_a >= 0.12);
    }
}
