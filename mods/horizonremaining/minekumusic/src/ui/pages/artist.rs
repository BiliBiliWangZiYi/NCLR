//! Port of upstream `ArtistPage.kt` (header portrait + info, hot songs, album grid).

use super::super::action::Action;
use super::super::canvas::{fmt_time, Ui};
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::library::LibraryData;
use super::super::nav::ArtistRef;
use super::super::theme::{self, ColorF};
use super::super::widgets::{self, scrollbar};

/// Returns new smooth scroll position for the unified page content.
pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    covers: &mut CoverCache,
    lib: &LibraryData,
    area: Rect,
    scroll: f32,
) -> (f32, f32) {
    let (back_dy, back_a) = ui.header_shift();
    ui.push_translate(back_dy, 0.0);
    ui.push_opacity(back_a);
    let bb = Rect::new(area.x + 20.0, area.y + 12.0, 32.0, 32.0);
    if ui.hover(bb) {
        ui.circle(bb.center_x(), bb.center_y(), 16.0, theme::CARD_HOVER);
    }
    draw_icon(ui, IconKind::Back, bb.center_x(), bb.center_y(), 18.0, theme::TEXT_PRIMARY);
    ui.hit(bb, Action::GoBack);
    ui.pop_opacity();
    ui.pop_transform();

    let top = area.y + 50.0;
    let view = Rect::new(area.x + 20.0, top, area.w - 40.0, (area.bottom() - top - 8.0).max(60.0));

    let Some(artist) = lib.artist_detail().cloned() else {
        let msg = if lib.artist_loading {
            ctx.t("Loading...")
        } else if lib.artist_failed {
            ctx.t("Load failed. Tap to retry.")
        } else {
            ctx.t("Artist")
        };
        ui.text_center(&msg, view.center_x(), view.center_y() - 20.0, 15.0, theme::TEXT_SECONDARY);
        if lib.artist_failed {
            let rb = Rect::new(view.center_x() - 60.0, view.center_y() + 10.0, 120.0, 32.0);
            ui.card(rb, ui.accent, rb.h * 0.5);
            ui.text_center(&ctx.t("Retry"), rb.center_x(), rb.center_y() - 6.0, 12.5, ColorF::new(1.0, 1.0, 1.0, 1.0));
            ui.hit(rb, Action::RetryArtist);
        } else if lib.artist_loading {
            ui.progress_bar(Rect::new(view.center_x() - 90.0, view.center_y() + 10.0, 180.0, 4.0), None);
        }
        return (0.0, view.h);
    };

    // Virtual layout inside `view`
    let head_h = 156.0f32;
    let hot_h = 34.0f32 + artist.hot_songs.len() as f32 * 48.0;
    let cols = ((view.w - 12.0) / 168.0).floor().clamp(2.0, 6.0) as usize;
    let gap = 12.0;
    let card_w = (view.w - 12.0 - gap * (cols as f32 - 1.0)) / cols as f32;
    let card_h = card_w + 44.0;
    let alb_rows = (lib.artist_albums.len() + cols - 1) / cols.max(1);
    let alb_h = if lib.artist_albums.is_empty() { 40.0 } else { 36.0 + alb_rows as f32 * (card_h + gap) };
    let content_h = head_h + 28.0 + hot_h + 28.0 + alb_h + 20.0;
    let max_s = (content_h - view.h).max(0.0);
    let sc = scroll.clamp(0.0, max_s);

    if ui.begin_clip(view) {
        // ---- Header ----
        let hy = view.y - sc;
        let portrait_r = Rect::new(view.x + 6.0, hy + 8.0, 136.0, 136.0);
        let tex = if artist.pic_url.is_empty() { None } else { covers.texture_for(&artist.pic_url, ctx.pool) };
        ui.draw_cover(tex.as_deref(), portrait_r, 18.0);
        ui.stroke_card(portrait_r, 18.0, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.12));

        let tx = portrait_r.right() + 22.0;
        let tw = (view.right() - tx - 10.0).max(100.0);
        ui.text(&ui.trim(&artist.name, tw, 26.0), tx, hy + 10.0, 26.0, theme::TEXT_PRIMARY);
        let alias = if artist.alias.is_empty() { String::new() } else { artist.alias.join(" / ") };
        if !alias.is_empty() {
            ui.text(&ui.trim(&alias, tw, 12.5), tx, hy + 43.0, 12.5, theme::TEXT_TERTIARY);
        }
        let counts = format!("{} {}   ·   {} {}", artist.song_count, ctx.t("Songs"), artist.album_count, ctx.t("Albums"));
        ui.text(&counts, tx, hy + 64.0, 12.0, theme::TEXT_SECONDARY);
        for (li, line) in ui.wrap2(&artist.brief, tw.min(520.0), 11.5).iter().enumerate() { ui.text(line, tx, hy + 86.0 + li as f32 * 15.0, 11.5, theme::TEXT_TERTIARY); }

        // Action buttons in header
        let py = hy + 120.0;
        if !artist.hot_songs.is_empty() {
            let pb = Rect::new(tx, py, 104.0, 30.0);
            ui.card(pb, ColorF::new(1.0, 1.0, 1.0, if ui.hover(pb) { 0.95 } else { 0.86 }), pb.h * 0.5);
            draw_icon(ui, IconKind::Play, pb.x + 18.0, pb.center_y(), 13.0, ColorF::new(0.1, 0.1, 0.12, 1.0));
            ui.text(&ctx.t("Play all"), pb.x + 32.0, pb.center_y() - 5.5, 11.5, ColorF::new(0.1, 0.1, 0.12, 1.0));
            ui.hit(pb, Action::PlayTracks { tracks: artist.hot_songs.clone(), index: 0 });

            let sb = Rect::new(tx + 112.0, py, 92.0, 30.0);
            ui.card(sb, theme::CARD_HOVER, sb.h * 0.5);
            draw_icon(ui, IconKind::Shuffle, sb.x + 18.0, sb.center_y(), 13.0, ui.accent);
            ui.text(&ctx.t("Shuffle"), sb.x + 32.0, sb.center_y() - 5.5, 11.5, theme::TEXT_PRIMARY);
            ui.hit(sb, Action::ShuffleTracks { tracks: artist.hot_songs.clone() });
        }

        // ---- Hot songs ----
        let mut y = hy + head_h + 24.0 - 10.0;
        ui.text(&format!("{} · Hot songs", ctx.t("Songs")), view.x + 6.0, y, 15.0, theme::TEXT_PRIMARY);
        y += 32.0;
        let cur_key = ctx.snap.current.as_ref().map(|t| t.key()).unwrap_or_default();
        for (i, t) in artist.hot_songs.iter().enumerate() {
            let rr = Rect::new(view.x + 2.0, y + i as f32 * 48.0, view.w - 12.0, 45.0);
            if rr.bottom() < view.y || rr.y > view.bottom() {
                continue;
            }
            let is_cur = t.key() == cur_key;
            let menu_act = Action::OpenTrackMenu { track: t.clone(), in_queue: false, can_album: true };
            let show_like = t.source != crate::music::model::MusicSource::Kugou;
            widgets::track_row(ui, covers, ctx.pool, t, rr, i.min(14), ctx.is_playing() && is_cur, is_cur, ctx.sources.is_liked(t.source, t), show_like, fmt_time(t.duration_ms), Action::PlayTracks { tracks: artist.hot_songs.clone(), index: i }, menu_act);
        }

        // ---- Albums ----
        let ay = y + artist.hot_songs.len() as f32 * 48.0 + 22.0;
        if ay < view.bottom() + 60.0 {
            ui.text(&ctx.t("Albums"), view.x + 6.0, ay, 15.0, theme::TEXT_PRIMARY);
            if lib.artist_loading && lib.artist_albums.is_empty() {
                ui.progress_bar(Rect::new(view.x + 90.0, ay + 8.0, 120.0, 4.0), None);
            } else if lib.artist_albums.is_empty() {
                ui.text(&ctx.t("No albums"), view.x + 90.0, ay, 11.0, theme::TEXT_TERTIARY);
            }
            for (i, p) in lib.artist_albums.iter().enumerate() {
                let col = (i % cols) as f32;
                let row = (i / cols) as f32;
                let rr = Rect::new(view.x + col * (card_w + gap), ay + 28.0 + row * (card_h + gap), card_w, card_h);
                if rr.bottom() < view.y || rr.y > view.bottom() {
                    continue;
                }
                widgets::playlist_card(ui, covers, ctx.pool, p, rr, i.min(14), Action::OpenAlbumFromArtist { playlist: p.clone(), artist: ArtistRef { source: artist.source, id: artist.id.clone(), name: artist.name.clone() } });
            }
        }
        ui.end_clip();
    }
    let sb = Rect::new(area.right() - 10.0, view.y, 6.0, view.h);
    scrollbar(ui, "artist_scroll", sb, sc, content_h, view.h);
    (sc, content_h)
}
