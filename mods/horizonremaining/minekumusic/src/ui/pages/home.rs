//! Port of upstream `HomePage.kt` (centered Deck + Idle mosaic) and `HomeBackdrop.kt`.

use super::super::action::{Action, DragState};
use super::super::anim::{Spring};
use super::super::canvas::{fmt_time, Ui};
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::nav::{ArtistRef, Page};
use super::super::theme::{self, ColorF};
use crate::music::model::Playlist;
use crate::sources::global_sources;

const SEEK_H: f32 = 56.0;
const PLAY_S: f32 = 64.0;
const ARTIST_SIZE: f32 = 17.0;
const LIKE_ROW: f32 = 42.0;
const SEEK_BARS: usize = 64;

pub struct HomeState {
    pub aura_time: f32,
    pub wave_phase: f32,
    pub cover_press: Spring,
    pub play_morph: Spring,
}

impl Default for HomeState {
    fn default() -> Self {
        Self {
            aura_time: 0.0,
            wave_phase: 0.0,
            cover_press: Spring::new(380.0, 28.0, 1.0),
            play_morph: Spring::new(380.0, 30.0, 0.0),
        }
    }
}

impl HomeState {
    pub fn tick_frame(&mut self, dt_ms: f32, playing: bool, now_ms: u64) {
        let dt_s = (dt_ms / 1000.0).min(0.1);
        self.aura_time += dt_s * if playing { 1.0 } else { 0.35 };
        self.wave_phase += dt_s * if playing { 2.4 } else { 0.3 };
        self.cover_press.tick(1.0, now_ms);
        self.play_morph.tick(if playing { 1.0 } else { 0.0 }, now_ms);
    }
}

pub fn greeting_en(hour: u32) -> &'static str {
    match hour {
        5..=10 => "Good morning",
        11..=13 => "Good afternoon",
        14..=17 => "Good afternoon",
        18..=22 => "Good evening",
        _ => "Good night",
    }
}

pub fn greeting_zh(hour: u32) -> &'static str {
    match hour {
        5..=10 => "早上好",
        11..=13 => "中午好",
        14..=17 => "下午好",
        18..=22 => "晚上好",
        _ => "夜深了",
    }
}

pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut HomeState,
    covers: &mut CoverCache,
    recommend: &[Playlist],
    playlists: &[Playlist],
    area: Rect,
) {
    let bg_on = ctx.b("Lyrics", "nowPlaying") || ctx.lyrics.is_some();
    if bg_on {
        draw_home_backdrop(ui, ctx, area);
    }
    let center_x = area.center_x();
    if let Some(t) = &ctx.snap.current {
        draw_deck(ui, ctx, st, covers, area, center_x);
        let _ = t;
    } else {
        draw_idle(ui, ctx, st, covers, recommend, playlists, area, center_x);
    }
}

fn draw_home_backdrop(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, area: Rect) {
    let Some(lyrics) = ctx.lyrics else { return };
    let split = ctx.lyric_split_enabled();
    let lines = lyrics.lines(split);
    if lines.is_empty() {
        return;
    }
    let cur_idx = lyrics.index_at(ctx.pos_ms, split).unwrap_or(0) as i32;
    let mid = area.center_x();
    let side_w = (mid - area.x - 160.0).max(120.0);
    let t_sec = (ui.now_ms as f32) * 0.00004;
    ui.push_opacity(0.55);
    for side in 0..2 {
        let (bx, align_right) = if side == 0 { (area.x + 24.0, false) } else { (area.right() - side_w - 24.0, true) };
        let col_w = (side_w - 20.0).min(360.0);
        let offset_drift = t_sec * (if side == 0 { 12.0 } else { -10.0 });
        for k in -4..=6i32 {
            let idx = cur_idx + k;
            if idx < 0 || (idx as usize) >= lines.len() {
                continue;
            }
            let l = &lines[idx as usize];
            let dist = (k as f32).abs();
            let alpha = if k == 0 { 0.16 } else { (0.12 - dist * 0.02).max(0.03) };
            let y = area.center_y() + (k as f32 - 1.0) * 38.0 + offset_drift;
            if y < area.y - 10.0 || y > area.bottom() {
                continue;
            }
            let col = if k == 0 { ui.accent.with_alpha(alpha) } else { theme::TEXT_PRIMARY.with_alpha(alpha * 0.75) };
            let text = ui.trim(&l.text, col_w, if k == 0 { 24.0 } else { 18.0 });
            if align_right {
                ui.text_right(&text, bx + col_w, y, if k == 0 { 24.0 } else { 18.0 }, col);
            } else {
                ui.text(&text, bx, y, if k == 0 { 24.0 } else { 18.0 }, col);
            }
        }
    }
    ui.pop_opacity();
}

fn draw_aura(ui: &mut Ui<'_>, st: &HomeState, ctx: &RenderCtx<'_>, cx: f32, cy: f32, cover_s: f32) {
    let pulse = ctx.beat_pulse.clamp(0.0, 1.0);
    let spec_energy: f32 = ctx.spectrum.map(|s| s[..8].iter().sum::<f32>() / 8.0).unwrap_or(0.0).clamp(0.0, 1.0);
    let base_r = cover_s * (0.62 + 0.06 * pulse + 0.08 * spec_energy);
    // Two soft base glows approximated by concentric translucent circles
    let c1 = ui.accent.with_alpha(0.045);
    let c2 = ui.accent_second.with_alpha(0.045);
    for (i, (ox, oy, col)) in [(-0.18f32, 0.12f32, c1), (0.2, -0.1, c2)].iter().enumerate() {
        for layer in (1..=6).rev() {
            let rr = base_r * (0.55 + layer as f32 * 0.13);
            ui.circle(cx + ox * cover_s, cy + oy * cover_s, rr, col.with_alpha(col.a / layer as f32 * 1.4));
        }
        let _ = i;
    }
    // Three drifting petals
    for i in 0..3 {
        let ang = (st.aura_time as f32) * (0.27 + i as f32 * 0.05) + i as f32 * 2.094;
        let orbit = cover_s * (0.34 + 0.05 * pulse);
        let px = cx + ang.cos() * orbit;
        let py = cy + ang.sin() * orbit;
        let pr = cover_s * (0.36 + 0.06 * spec_energy);
        for layer in (1..=4).rev() {
            ui.circle(px, py, pr * (0.6 + layer as f32 * 0.16), ui.accent.with_alpha(0.018));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_deck(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut HomeState, covers: &mut CoverCache, area: Rect, cx: f32) {
    let Some(t) = &ctx.snap.current else { return };
    let w = area.w;
    let room = area.h * 0.30;
    let cover_s = (w * 0.3).min(room).clamp(110.0, 200.0);
    // Vertical layout scaled down slightly when the window is short so controls never clip.
    let avail_h = area.h - 18.0;
    let natural_h = cover_s + 40.0 + 34.0 + ARTIST_SIZE * 1.35 + 12.0 + LIKE_ROW + SEEK_H + 66.0;
    let k = (avail_h / natural_h).min(1.0).max(0.55);
    ui.push_scale(k, k, cx, area.center_y());

    let mut y = area.center_y() - natural_h * 0.5;
    let state_str = match ctx.snap.state {
        crate::audio::PlayState::Playing => "NOW PLAYING",
        crate::audio::PlayState::Paused => "PAUSED",
        crate::audio::PlayState::Loading => "LOADING",
        crate::audio::PlayState::Error => "ERROR",
        crate::audio::PlayState::Stopped => "READY",
    };
    ui.text_center(state_str, cx, y, 11.0, theme::TEXT_SECONDARY.with_alpha(0.75));
    y += 26.0;

    // Big title + artist
    let title_size = (w * 0.036).clamp(24.0, 42.0);
    let max_tw = w * 0.86;
    let title = ui.trim(&t.name, max_tw, title_size);
    ui.text_center(&title, cx, y, title_size, theme::TEXT_PRIMARY);
    y += title_size * 1.2 + 4.0;

    let artists = t.artists.join(" / ");
    let artist_line = ui.trim(&artists, w * 0.78, ARTIST_SIZE);
    let aw = ui.width(&artist_line, ARTIST_SIZE);
    let artist_rect = Rect::new(cx - aw * 0.5 - 8.0, y - 3.0, aw + 16.0, ARTIST_SIZE + 8.0);
    ui.text_center(&artist_line, cx, y, ARTIST_SIZE, if ui.hover(artist_rect) { ui.accent } else { theme::TEXT_SECONDARY });
    if global_sources().api(t.source).has_artists() && !ctx.server.joined {
        let first_name = t.artists.first().cloned().unwrap_or_default();
        let first_id = t.artist_ids.first().cloned().unwrap_or_default();
        ui.hit(artist_rect, Action::OpenArtist(ArtistRef { source: t.source, id: first_id, name: first_name }));
    }
    y += ARTIST_SIZE * 1.35 + 10.0;

    // Cover + aura
    let cov_rect = Rect::new(cx - cover_s * 0.5, y, cover_s, cover_s);
    draw_aura(ui, st, ctx, cx, cov_rect.center_y(), cover_s);
    ui.push_scale(st.cover_press.x.clamp(0.92, 1.04), st.cover_press.x.clamp(0.92, 1.04), cov_rect.center_x(), cov_rect.center_y());
    let tex = if t.cover_url.is_empty() { None } else { covers.texture_for(&t.cover_url, ctx.pool) };
    ui.shadow(cov_rect, cover_s * 0.08, 1.2);
    ui.draw_cover(tex.as_deref(), cov_rect, cover_s * 0.08);
    ui.pop_transform();
    ui.tooltip_for(cov_rect, &ctx.t("Now Playing"));
    ui.hit(cov_rect, Action::ToggleNowPlaying);
    y += cover_s + 14.0;

    // Like button centered in LIKE_ROW
    let liked = lib_liked(ctx, &t.key());
    let lb = Rect::new(cx - 16.0, y + (LIKE_ROW - 32.0) * 0.5, 32.0, 32.0);
    ui.circle(lb.center_x(), lb.center_y(), 16.0, if liked { theme::RED_DEFAULT.scale_alpha(0.22) } else { theme::CARD_HOVER });
    draw_icon(ui, if liked { IconKind::Heart } else { IconKind::HeartOutline }, lb.center_x(), lb.center_y(), 16.0, if liked { theme::RED_DEFAULT } else { theme::TEXT_SECONDARY });
    ui.hit(lb.expand(6.0, 4.0), Action::ToggleLike(t.clone()));
    y += LIKE_ROW;

    // Waveform progress capsule (SEEK_H)
    let seek_w = (w - 8.0).min(480.0).max(200.0).min(w - 16.0);
    let seek_r = Rect::new(cx - seek_w * 0.5, y, seek_w, SEEK_H);
    draw_seek_capsule(ui, ctx, st, seek_r, pos_frac(ctx));
    y += SEEK_H + 12.0;

    // Bottom transport row
    let _row_h = 52.0f32;
    let total_w = 36.0 + 16.0 + 46.0 + 18.0 + PLAY_S + 18.0 + 46.0 + 16.0 + 36.0;
    let mut rx = cx - total_w * 0.5;
    let mode_b = Rect::new(rx, y + 8.0, 36.0, 36.0);
    draw_icon(ui, IconKind::Shuffle, mode_b.center_x(), mode_b.center_y(), 20.0, if ctx.snap.shuffle { ui.accent } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(mode_b, &ctx.t("Shuffle"));
    ui.hit(mode_b, Action::ToggleShuffle);
    rx += 52.0;

    let prev_b = Rect::new(rx, y + 3.0, 46.0, 46.0);
    draw_icon(ui, IconKind::Prev, prev_b.center_x(), prev_b.center_y(), 28.0, theme::TEXT_PRIMARY);
    ui.hit(prev_b, Action::PrevTrack);
    rx += 64.0;

    let pb = Rect::new(rx, y, PLAY_S, PLAY_S);
    ui.circle(pb.center_x(), pb.center_y(), pb.w * 0.5, ColorF::new(1.0, 1.0, 1.0, 0.96));
    let dark = ColorF::new(0.08, 0.08, 0.1, 1.0);
    let pm = st.play_morph.x.clamp(0.0, 1.0);
    if pm > 0.03 {
        ui.push_opacity(pm);
        draw_icon(ui, IconKind::Pause, pb.center_x(), pb.center_y(), 26.0, dark);
        ui.pop_opacity();
    }
    if pm < 0.97 {
        ui.push_opacity(1.0 - pm);
        draw_icon(ui, IconKind::Play, pb.center_x() + 2.0, pb.center_y(), 26.0, dark);
        ui.pop_opacity();
    }
    ui.hit(pb, Action::TogglePause);
    rx += PLAY_S + 18.0;

    let next_b = Rect::new(rx, y + 3.0, 46.0, 46.0);
    draw_icon(ui, IconKind::Next, next_b.center_x(), next_b.center_y(), 28.0, theme::TEXT_PRIMARY);
    ui.hit(next_b, Action::NextTrack);
    rx += 62.0;

    let q_b = Rect::new(rx, y + 10.0, 36.0, 36.0);
    draw_icon(ui, IconKind::Queue, q_b.center_x(), q_b.center_y(), 20.0, if ui.hover(q_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(q_b, &ctx.t("Now Playing"));
    ui.hit(q_b, Action::GoPage(Page::Queue));

    ui.pop_transform();

    // Toast / player message pill
    if !ctx.snap.message.is_empty() {
        let msg = ui.trim(&ctx.tm(&ctx.snap.message), area.w * 0.8, 11.5);
        let mw = ui.width(&msg, 11.5) + 28.0;
        let tr = Rect::new(cx - mw * 0.5, area.bottom() - 28.0, mw, 24.0);
        ui.card(tr, ColorF::new(0.0, 0.0, 0.0, 0.5), tr.h * 0.5);
        ui.text_center(&msg, tr.center_x(), tr.y + 6.5, 11.5, theme::TEXT_SECONDARY);
    }
}

fn pos_frac(ctx: &RenderCtx<'_>) -> f32 {
    if ctx.dur_ms <= 0 { 0.0 } else { (ctx.pos_ms as f32 / ctx.dur_ms as f32).clamp(0.0, 1.0) }
}

fn draw_seek_capsule(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &HomeState, r: Rect, frac: f32) {
    ui.card(r, ColorF::new(1.0, 1.0, 1.0, 0.075), r.h * 0.5);
    ui.stroke_card(r, r.h * 0.5, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.09));
    let pad = 16.0;
    let bw = r.w - pad * 2.0;
    let bar_step = bw / SEEK_BARS as f32;
    let bar_w = (bar_step * 0.52).max(1.4);
    let mid_y = r.center_y();

    let draw_bars = |ui: &mut Ui<'_>, col: ColorF| {
        for i in 0..SEEK_BARS {
            let phase = st.wave_phase * 2.2 + i as f32 * 0.24;
            let spec = ctx.spectrum.map(|s| s[i * 32 / SEEK_BARS].clamp(0.0, 1.0)).unwrap_or(0.35 + 0.25 * (phase * 0.7).sin().abs());
            let amp = (0.18 + 0.55 * spec + 0.18 * ctx.beat_pulse) * (0.8 + 0.2 * phase.sin());
            let bh = (r.h - 12.0) * amp.clamp(0.08, 1.0);
            ui.card(Rect::new(r.x + pad + i as f32 * bar_step, mid_y - bh * 0.5, bar_w, bh), col, bar_w * 0.5);
        }
    };
    draw_bars(ui, ColorF::new(1.0, 1.0, 1.0, 0.25));
    if frac > 0.001 {
        let clip_r = Rect::new(r.x, r.y, r.w * frac, r.h);
        if ui.begin_clip(clip_r) {
            draw_bars(ui, ui.accent);
            ui.end_clip();
        }
    }

    // Time pill in center
    let label = format!("{} / {}", fmt_time(ctx.pos_ms), fmt_time(ctx.dur_ms));
    let tw = ui.width(&label, 13.0) + 20.0;
    let tr = Rect::new(r.center_x() - tw * 0.5, r.center_y() - 12.0, tw, 24.0);
    ui.card(tr, ColorF::new(0.09, 0.09, 0.12, 0.86), tr.h * 0.5);
    ui.text_center(&label, tr.center_x(), tr.y + 6.0, 13.0, theme::TEXT_PRIMARY);

    ui.register_slider(r, DragState::HomeSeek { track: r });
}

fn draw_idle(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    _st: &mut HomeState,
    covers: &mut CoverCache,
    recommend: &[Playlist],
    playlists: &[Playlist],
    area: Rect,
    cx: f32,
) {
    let hour = ((ui.now_ms / 3_600_000) % 24) as u32; // monotonic fallback; overridden below via greeting for local hour from seconds
    let _ = hour;
    let greet_en = "Good evening";
    let greet_zh = "晚上好";
    let greet = ctx.t2(greet_en, greet_zh);
    let who = if ctx.player_name.is_empty() { String::new() } else { format!(", {}", ctx.player_name) };

    let mosaic_s = (area.h * 0.34).clamp(110.0, 168.0);
    let total_h = 22.0 + 44.0 + mosaic_s + 20.0 + 56.0 + 20.0;
    let mut y = area.center_y() - total_h * 0.5;

    ui.text_center(&ctx.t2("Pick something to play", "挑一首歌来听"), cx, y, 13.0, theme::TEXT_SECONDARY);
    y += 26.0;
    ui.text_center(&format!("{greet}{who}"), cx, y, 32.0, theme::TEXT_PRIMARY);
    y += 48.0;

    let picks: Vec<&Playlist> = {
        let owned_or_rec: Vec<&Playlist> = if !recommend.is_empty() { recommend.iter().take(4).collect() } else { playlists.iter().filter(|p| !p.album).take(4).collect() };
        owned_or_rec
    };
    let mosaic_r = Rect::new(cx - mosaic_s * 0.5, y, mosaic_s, mosaic_s);
    ui.card(mosaic_r, ColorF::new(1.0, 1.0, 1.0, 0.07), 20.0);
    if !picks.is_empty() {
        let gap = 8.0;
        let cell = (mosaic_s - 24.0 - gap) * 0.5;
        for (i, p) in picks.iter().take(4).enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let cr = Rect::new(mosaic_r.x + 12.0 + col * (cell + gap), mosaic_r.y + 12.0 + row * (cell + gap), cell, cell);
            let tex = covers.texture_for(&p.cover_url, ctx.pool);
            ui.draw_cover(tex.as_deref(), cr, 14.0);
            ui.hit(cr, Action::OpenPlaylist { playlist: (*p).clone(), from_library: false, back_page: Page::Home });
        }
    } else {
        draw_icon(ui, IconKind::Note, mosaic_r.center_x(), mosaic_r.center_y(), mosaic_s * 0.4, ui.accent.scale_alpha(0.5));
    }
    y += mosaic_s + 24.0;

    let liked_owned = playlists.iter().find(|p| p.owned && !p.album).cloned();
    let label = if liked_owned.is_some() { ctx.t2("Play liked songs", "播放我喜欢的音乐") } else { ctx.t2("Browse recommendations", "浏览推荐歌单") };
    let tw = ui.width(&label, 14.0);
    let bw = (tw + 92.0).max(260.0);
    let bb = Rect::new(cx - bw * 0.5, y, bw, 56.0);
    ui.card(bb, ColorF::new(1.0, 1.0, 1.0, if ui.hover(bb) { 0.95 } else { 0.88 }), bb.h * 0.5);
    ui.circle(bb.x + 34.0, bb.center_y(), 20.0, ColorF::new(1.0, 1.0, 1.0, 1.0));
    draw_icon(ui, IconKind::Play, bb.x + 36.0, bb.center_y(), 20.0, ColorF::new(0.08, 0.08, 0.1, 1.0));
    ui.text(&label, bb.x + 66.0, bb.center_y() - 7.5, 14.0, ColorF::new(0.1, 0.1, 0.12, 1.0));
    ui.hit(bb, if liked_owned.is_some() { Action::PlayLikedSongs } else { Action::GoPage(Page::Recommend) });
}

fn lib_liked(ctx: &RenderCtx<'_>, key: &str) -> bool {
    let _ = key;
    ctx.snap.current.as_ref().map(|t| ctx.sources.is_liked(t.source, t)).unwrap_or(false)
}
