//! Port of upstream `NowPlaying.kt`: full-window expanded lyrics + vinyl cover + mirrored spectrum + karaoke highlight.

use super::super::action::{Action, DragState};
use super::super::anim::{approach, Spring};
use super::super::canvas::{fmt_time, Ui};
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::lyric_karaoke::karaoke_clip_width;
use super::super::theme::{self, ColorF};

const SIZE: f32 = 18.0;
const SIZE_ON: f32 = 23.0;
const LINE_H: f32 = 31.0;

pub struct NowPlayingState {
    pub disc_mode: bool,
    pub disc_angle: f32,
    pub manual_offset: f32,
    pub last_manual_ms: u64,
    pub smooth_y: f32,
    pub last_line_idx: Option<usize>,
    pub play_morph: Spring,
}

impl Default for NowPlayingState {
    fn default() -> Self {
        Self {
            disc_mode: false,
            disc_angle: 0.0,
            manual_offset: 0.0,
            last_manual_ms: 0,
            smooth_y: 0.0,
            last_line_idx: None,
            play_morph: Spring::new(380.0, 30.0, 0.0),
        }
    }
}

impl NowPlayingState {
    pub fn on_scroll(&mut self, dy_lines: f32, now_ms: u64) {
        self.manual_offset = (self.manual_offset + dy_lines * LINE_H).clamp(-LINE_H * 12.0, LINE_H * 12.0);
        self.last_manual_ms = now_ms;
    }

    pub fn tick(&mut self, dt_ms: f32, playing: bool, now_ms: u64) {
        if playing {
            self.disc_angle = (self.disc_angle + (dt_ms / 1000.0) * 24.0) % 360.0;
        }
        if now_ms.saturating_sub(self.last_manual_ms) > 2600 {
            self.manual_offset = approach(self.manual_offset, 0.0, 550.0, dt_ms);
        }
        self.play_morph.tick(if playing { 1.0 } else { 0.0 }, now_ms);
    }
}

pub fn render(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, st: &mut NowPlayingState, covers: &mut CoverCache, area: Rect) {
    let cx_left_w = (area.w * 0.40).clamp(230.0, 390.0);
    let lx = area.x + 22.0;
    // Close / collapse chevron top-right
    let cb = Rect::new(area.right() - 54.0, area.y + 12.0, 36.0, 36.0);
    ui.circle(cb.center_x(), cb.center_y(), 18.0, ColorF::new(1.0, 1.0, 1.0, if ui.hover(cb) { 0.16 } else { 0.08 }));
    draw_icon(ui, IconKind::ChevronDown, cb.center_x(), cb.center_y(), 20.0, theme::TEXT_PRIMARY);
    ui.hit(cb, Action::ToggleNowPlaying);

    let Some(t) = &ctx.snap.current else {
        ui.text_center(&ctx.t("Nothing playing"), area.center_x(), area.center_y() - 10.0, 16.0, theme::TEXT_SECONDARY);
        ui.text_center(&ctx.t("Pick a song from your library or recommendations"), area.center_x(), area.center_y() + 18.0, 12.0, theme::TEXT_TERTIARY);
        return;
    };

    // ---- Left cover / vinyl card ----
    let cover_s = (area.h * 0.46).clamp(140.0, 250.0).min(cx_left_w - 24.0);
    let cov_x = lx + (cx_left_w - 44.0 - cover_s) * 0.5 + 8.0;
    let cov_y = area.y + area.h * 0.14;
    let cov_r = Rect::new(cov_x, cov_y, cover_s, cover_s);
    let tex = if t.cover_url.is_empty() { None } else { covers.texture_for(&t.cover_url, ctx.pool) };
    if st.disc_mode {
        // Vinyl disc rotates behind cover cutout
        ui.draw_disc(cov_r.expand(4.0, 4.0));
        let inner_s = cover_s * 0.58;
        let ir = Rect::new(cov_r.center_x() - inner_s * 0.5, cov_r.center_y() - inner_s * 0.5, inner_s, inner_s);
        ui.draw_cover(tex.as_deref(), ir, 8.0);
        ui.circle(cov_r.center_x(), cov_r.center_y(), 4.5, theme::PANEL_WINDOW);
    } else {
        ui.shadow(cov_r, 16.0, 1.2);
        ui.draw_cover(tex.as_deref(), cov_r, 16.0);
    }
    ui.tooltip_for(cov_r, &ctx.t("Switch cover / vinyl"));
    ui.hit(cov_r, Action::ToggleDiscMode);

    let info_y = cov_r.bottom() + 18.0;
    let info_w = cx_left_w - 28.0;
    ui.text(&ui.trim(&t.name, info_w, 20.0), lx + 12.0, info_y, 20.0, theme::TEXT_PRIMARY);
    ui.text(&ui.trim(&t.artists.join(" / "), info_w - 40.0, 13.0), lx + 12.0, info_y + 28.0, 13.0, theme::TEXT_SECONDARY);
    if !ctx.snap.playing_quality.is_empty() {
        let q_w = ui.width(&ctx.snap.playing_quality, 10.0) + 16.0;
        let qb = Rect::new(lx + 12.0, info_y + 49.0, q_w, 20.0);
        ui.card(qb, ui.accent.scale_alpha(0.22), qb.h * 0.5);
        ui.text_center(&ctx.snap.playing_quality, qb.center_x(), qb.y + 5.0, 10.0, ui.accent);
    }

    let liked = ctx.sources.is_liked(t.source, t);
    let hb = Rect::new(lx + info_w - 26.0, info_y + 24.0, 30.0, 30.0);
    draw_icon(ui, if liked { IconKind::Heart } else { IconKind::HeartOutline }, hb.center_x(), hb.center_y(), 17.0, if liked { theme::RED_DEFAULT } else { theme::TEXT_SECONDARY });
    ui.hit(hb, Action::ToggleLike(t.clone()));

    // Mirrored 64-bar spectrum strip
    let sp_y = info_y + 84.0;
    let sp_w = info_w;
    let bars = 64usize;
    let step = sp_w / bars as f32;
    for i in 0..bars {
        let bin = if i < 32 { 31 - i } else { i - 32 };
        let v = ctx.spectrum.map(|s| s[bin.min(31)].clamp(0.0, 1.0)).unwrap_or(0.08);
        let bh = (4.0 + v * 34.0 * (0.4 + 0.6 * (1.0 - (i as f32 - 32.0).abs() / 32.0))).max(2.0);
        ui.card(Rect::new(lx + 12.0 + i as f32 * step, sp_y + (36.0 - bh) * 0.5, (step - 1.6).max(1.0), bh), ui.accent.mix(ui.accent_second, i as f32 / 64.0), 1.5);
    }

    // Compact transport row
    let tr_y = area.bottom() - 64.0;
    let tc_x = lx + cx_left_w * 0.5 - 12.0;
    let prev_b = Rect::new(tc_x - 66.0, tr_y, 32.0, 32.0);
    draw_icon(ui, IconKind::Prev, prev_b.center_x(), prev_b.center_y(), 22.0, theme::TEXT_PRIMARY);
    ui.hit(prev_b, Action::PrevTrack);
    let pb = Rect::new(tc_x - 20.0, tr_y - 4.0, 40.0, 40.0);
    ui.circle(pb.center_x(), pb.center_y(), 20.0, ColorF::new(1.0, 1.0, 1.0, 0.94));
    draw_icon(ui, if ctx.is_playing() { IconKind::Pause } else { IconKind::Play }, pb.center_x() + if ctx.is_playing() { 0.0 } else { 1.0 }, pb.center_y(), 18.0, ColorF::new(0.08, 0.08, 0.1, 1.0));
    ui.hit(pb, Action::TogglePause);
    let next_b = Rect::new(tc_x + 30.0, tr_y, 32.0, 32.0);
    draw_icon(ui, IconKind::Next, next_b.center_x(), next_b.center_y(), 22.0, theme::TEXT_PRIMARY);
    ui.hit(next_b, Action::NextTrack);

    // Mini seek bar bottom of left column
    let sk = Rect::new(lx + 12.0, tr_y + 44.0, sp_w, 4.0);
    let dur = ctx.dur_ms.max(0);
    let frac = if dur > 0 { (ctx.pos_ms as f32 / dur as f32).clamp(0.0, 1.0) } else { 0.0 };
    ui.card(sk, theme::TRACK, 2.0);
    ui.card(Rect::new(sk.x, sk.y, (sk.w * frac).max(2.0), sk.h), ui.accent, 2.0);
    if dur > 0 && !ctx.server.joined {
        ui.register_slider(sk.expand(0.0, 8.0), DragState::Seek { player_bar: false, track: sk });
    }

    // ---- Right lyrics list ----
    let rx = area.x + cx_left_w + 36.0;
    let rw = (area.right() - rx - 24.0).max(160.0);
    let lr = Rect::new(rx, area.y + 10.0, rw, area.h - 20.0);
    let show_tr = ctx.b("Lyrics", "translation");
    let mut active_karaoke_line = None;
    if let Some(lyrics) = ctx.lyrics {
        let split = ctx.lyric_split_enabled();
        let lines = lyrics.lines(split);
        if !lines.is_empty() {
            let cur = lyrics.index_at(ctx.pos_ms, split).unwrap_or(0);
            if st.last_line_idx != Some(cur) {
                st.last_line_idx = Some(cur);
            }
            let center_idx = cur as f32;
            let target_y = lr.center_y() - center_idx * LINE_H + st.manual_offset;
            st.smooth_y = approach(st.smooth_y, target_y, 180.0, ui.frame_dt_ms);
            let scroll_y = st.smooth_y;

            if ui.begin_clip(lr) {
                // Gentle radial vignette top & bottom via translucent cards over edges
                for (i, line) in lines.iter().enumerate() {
                    let y = scroll_y + i as f32 * LINE_H;
                    if y < lr.y - 40.0 || y > lr.bottom() + 10.0 {
                        continue;
                    }
                    let dist = (i as f32 - center_idx).abs();
                    let is_cur = i == cur;
                    let alpha = if is_cur { 1.0 } else { (0.72 / (1.0 + dist * 0.38)).max(0.16) };
                    let base_size = if is_cur { SIZE_ON } else { SIZE };
                    let eff_size = fit_size(ui, &line.text, rw - 16.0, base_size);
                    let text_w = ui.width(&line.text, eff_size);
                    let x = (lr.x + 6.0).max(lr.center_x() - text_w * 0.5 - 12.0);
                    let base_col = ColorF::new(1.0, 1.0, 1.0, alpha * 0.45);
                    ui.text(&line.text, x, y, eff_size, base_col);
                    if is_cur {
                        let next_ms = lines.get(i + 1).map(|l| l.time_ms).unwrap_or(line.time_ms + 4000);
                        let cw = karaoke_clip_width(line, next_ms, ctx.pos_ms, eff_size, &|s, sz| ui.width(s, sz));
                        if cw > 1.0 {
                            let cr = Rect::new(x - 2.0, y - 8.0, cw + 4.0, LINE_H + 12.0);
                            if ui.begin_clip(cr) {
                                ui.text(&line.text, x, y, eff_size, ui.accent);
                                ui.end_clip();
                            }
                        }
                        if show_tr {
                            if let Some(tr) = line.translation.as_ref().filter(|s| !s.trim().is_empty()) {
                                let tr_c = super::super::widgets::text_of_color_hex(&ctx.tree.get_color_hex("Lyrics", "translationColor").unwrap_or_else(|| "#CC803D66".to_owned()), theme::TEXT_SECONDARY);
                                ui.text(&ui.trim(tr, rw - 12.0, 12.5), x, y + eff_size + 3.0, 12.5, tr_c.with_alpha(0.85));
                            }
                        }
                        active_karaoke_line = Some(());
                    }
                    if !ctx.server.joined {
                        ui.hit(Rect::new(lr.x, y - 2.0, lr.w, LINE_H - 2.0), Action::SeekToMs(line.time_ms.max(0)));
                    }
                }
                ui.end_clip();
            }
        } else {
            draw_no_lyrics(ui, ctx, lr);
        }
    } else {
        draw_no_lyrics(ui, ctx, lr);
    }
    let _ = active_karaoke_line;
    let _ = fmt_time(0);
}

fn draw_no_lyrics(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, lr: Rect) {
    ui.text_center(&ctx.t("No lyrics available"), lr.center_x(), lr.center_y() - 10.0, 16.0, theme::TEXT_SECONDARY);
    ui.text_center(&ctx.t("Instrumental or lyrics not found for this song"), lr.center_x(), lr.center_y() + 16.0, 11.5, theme::TEXT_TERTIARY);
}

fn fit_size(ui: &Ui<'_>, text: &str, max_w: f32, desired: f32) -> f32 {
    let w = ui.width(text, desired);
    if w <= max_w || w <= 0.0 { desired } else { (desired * (max_w / w)).max(11.0) }
}
