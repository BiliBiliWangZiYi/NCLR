//! Port of upstream `PlayerBar.kt` plus `TunePanel`, `EqPanel`, `QualityPanel` and `AddPanel`.


use super::super::action::{Action, DragState, PopupKind};
use super::super::anim::Spring;
use super::super::canvas::{fmt_time, Ui};
use super::super::context::RenderCtx;
use super::super::cover::CoverCache;
use super::super::geom::Rect;
use super::super::icons::{draw_icon, IconKind};
use super::super::theme::{self, ColorF};
use super::super::widgets::{self, scrollbar};
use crate::audio::eq::{BANDS, LABELS, MAX_GAIN};
use crate::audio::tuning::{SoundTuning, MAX_SEMITONES, MAX_SPEED, MIN_SPEED};
use crate::music::model::AudioQuality;
use crate::sources::global_sources;

pub struct PlayerBarState {
    pub play_morph: Spring,
    pub add_scroll: f32,
    pub last_nonzero_volume: f32,
    pub add_for_track_key: String,
}

impl Default for PlayerBarState {
    fn default() -> Self {
        Self {
            play_morph: Spring::new(380.0, 30.0, 0.0),
            add_scroll: 0.0,
            last_nonzero_volume: 0.2,
            add_for_track_key: String::new(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    st: &mut PlayerBarState,
    covers: &mut CoverCache,
    bar: Rect,
    active_popup: Option<PopupKind>,
) {
    ui.shadow(bar, bar.h * 0.5, 1.0);
    ui.card(bar, theme::PANEL_RAISED, bar.h * 0.5);
    ui.stroke_card(bar, bar.h * 0.5, 1.0, theme::PANEL_BORDER);

    if ctx.server.joined {
        let b = Rect::new(bar.center_x() - 72.0, bar.y - 11.0, 144.0, 22.0);
        ui.card(b, ui.accent.scale_alpha(0.9), b.h * 0.5);
        ui.text_center(&ctx.t2("Server Music · Channel", "全服音乐 · 频道播放中"), b.center_x(), b.y + 6.0, 10.0, theme::TEXT_PRIMARY);
    }

    // Left: cover + title/artist + heart
    let left_w = 246.0f32;
    if let Some(t) = &ctx.snap.current {
        let cov_r = Rect::new(bar.x + 13.0, bar.center_y() - 23.0, 44.0, 44.0);
        render_cover_tile(ui, ctx, covers, t, cov_r);
        let info_x = cov_r.right() + 10.0;
        let info_w = (bar.x + left_w - 34.0 - info_x).max(30.0);
        ui.text(&ui.trim(&t.name, info_w, 12.5), info_x, bar.center_y() - 12.0, 12.5, theme::TEXT_PRIMARY);
        ui.text(&ui.trim(&t.artists.join(" / "), info_w, 10.5), info_x, bar.center_y() + 5.0, 10.5, theme::TEXT_SECONDARY);
        ui.tooltip_for(info_r_full(bar), &ctx.t("Now Playing"));
        ui.hit(info_r_full(bar), Action::ToggleNowPlaying);

        let hb = Rect::new(bar.x + left_w - 28.0, bar.center_y() - 23.0, 26.0, 26.0);
        let liked = ui_liked_hint(ctx, t);
        draw_icon(ui, if liked { IconKind::Heart } else { IconKind::HeartOutline }, hb.center_x(), hb.center_y(), 14.0, if liked { theme::RED_DEFAULT } else { theme::TEXT_TERTIARY });
        ui.hit(hb, Action::ToggleLike(t.clone()));
    } else {
        let msg = if ctx.snap.message.is_empty() { ctx.t("Not playing") } else { ui.trim(&ctx.tm(&ctx.snap.message), left_w - 24.0, 11.5) };
        ui.text(&msg, bar.x + 18.0, bar.center_y() - 5.5, 11.5, theme::TEXT_TERTIARY);
        ui.hit(Rect::new(bar.x + 12.0, bar.y + 8.0, left_w, bar.h - 22.0), Action::GoPage(super::super::nav::Page::Queue));
    }

    // Center transport
    let cx = bar.center_x();
    let transport_y = bar.y + 9.0;
    let pshape = st.play_morph.tick(if ctx.is_playing() { 1.0 } else { 0.0 }, ui.now_ms).clamp(0.0, 1.0);

    let sh_b = Rect::new(cx - 122.0, transport_y, 28.0, 28.0);
    let sh_col = if ctx.snap.shuffle && !ctx.server.joined { ui.accent } else if ui.hover(sh_b) { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY };
    draw_icon(ui, IconKind::Shuffle, sh_b.center_x(), sh_b.center_y(), 16.0, sh_col);
    ui.tooltip_for(sh_b, &ctx.t("Shuffle"));
    if !ctx.server.joined {
        ui.hit(sh_b, Action::ToggleShuffle);
    }

    let prev_b = Rect::new(cx - 88.0, transport_y - 2.0, 32.0, 32.0);
    draw_icon(ui, IconKind::Prev, prev_b.center_x(), prev_b.center_y(), 20.0, if ctx.server.joined { theme::TEXT_TERTIARY } else if ui.hover(prev_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    if !ctx.server.joined {
        ui.hit(prev_b, Action::PrevTrack);
    }

    let pb = Rect::new(cx - 22.0, transport_y - 7.0, 44.0, 44.0);
    ui.circle(pb.center_x(), pb.center_y(), pb.w * 0.5, ColorF::new(1.0, 1.0, 1.0, if ui.hover(pb) { 1.0 } else { 0.94 }));
    let dark = ColorF::new(0.08, 0.08, 0.10, 1.0);
    if pshape > 0.03 {
        ui.push_opacity(pshape);
        draw_icon(ui, IconKind::Pause, pb.center_x(), pb.center_y(), 18.0, dark);
        ui.pop_opacity();
    }
    if pshape < 0.97 {
        ui.push_opacity(1.0 - pshape);
        draw_icon(ui, IconKind::Play, pb.center_x() + 1.5, pb.center_y(), 18.0, dark);
        ui.pop_opacity();
    }
    ui.tooltip_for(pb, &ctx.t(if ctx.is_playing() { "Pause" } else { "Play" }));
    ui.hit(pb, Action::TogglePause);

    let next_b = Rect::new(cx + 56.0, transport_y - 2.0, 32.0, 32.0);
    draw_icon(ui, IconKind::Next, next_b.center_x(), next_b.center_y(), 20.0, if ctx.server.joined { theme::TEXT_PRIMARY } else if ui.hover(next_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(next_b, &ctx.t(if ctx.server.joined { "Vote skip" } else { "Next" }));
    ui.hit(next_b, if ctx.server.joined { Action::ServerNext } else { Action::NextTrack });

    let rp_b = Rect::new(cx + 92.0, transport_y, 28.0, 28.0);
    let rp_col = if ctx.snap.repeat_one && !ctx.server.joined { ui.accent } else if ui.hover(rp_b) { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY };
    draw_icon(ui, IconKind::RepeatOne, rp_b.center_x(), rp_b.center_y(), 16.0, rp_col);
    ui.tooltip_for(rp_b, &ctx.t("Repeat one"));
    if !ctx.server.joined {
        ui.hit(rp_b, Action::ToggleRepeatOne);
    }

    // Progress row
    let py = bar.y + bar.h - 13.0;
    let pos = ctx.pos_ms.clamp(0, ctx.dur_ms.max(0));
    let dur = ctx.dur_ms.max(0);
    ui.text(&fmt_time(pos), bar.x + 24.0, py - 5.0, 10.0, theme::TEXT_TERTIARY);
    ui.text_right(&fmt_time(dur), bar.right() - 24.0, py - 5.0, 10.0, theme::TEXT_TERTIARY);
    let ptrack = Rect::new(bar.x + 62.0, py - 2.0, bar.w - 124.0, 4.0);
    let frac = if dur > 0 { (pos as f32 / dur as f32).clamp(0.0, 1.0) } else { 0.0 };
    ui.card(ptrack, theme::TRACK, 2.0);
    if frac > 0.005 {
        ui.card(Rect::new(ptrack.x, ptrack.y, (ptrack.w * frac).max(4.0), ptrack.h), ui.accent, 2.0);
        if !ctx.server.joined {
            ui.circle(ptrack.x + ptrack.w * frac, ptrack.center_y(), 4.2, ColorF::new(1.0, 1.0, 1.0, 1.0));
        }
    }
    if dur > 0 && !ctx.server.joined {
        ui.register_slider(ptrack.expand(0.0, 8.0), DragState::Seek { player_bar: true, track: ptrack });
    }

    // Right controls
    let mut rx = bar.right() - 14.0;
    let expand_b = Rect::new(rx - 28.0, bar.center_y() - 14.0, 28.0, 28.0);
    draw_icon(ui, if ctx.has_track() { IconKind::ChevronUp } else { IconKind::Queue }, expand_b.center_x(), expand_b.center_y(), 16.0, if ui.hover(expand_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(expand_b, &ctx.t("Now Playing"));
    ui.hit(expand_b, if ctx.has_track() { Action::ToggleNowPlaying } else { Action::GoPage(super::super::nav::Page::Queue) });
    rx -= 34.0;

    let vt = Rect::new(rx - 68.0, bar.center_y() - 2.0, 64.0, 4.0);
    ui.card(vt, theme::TRACK, 2.0);
    let vfrac = ctx.snap.volume.clamp(0.0, 1.0);
    ui.card(Rect::new(vt.x, vt.y, (vt.w * vfrac).max(2.0), vt.h), ColorF::new(1.0, 1.0, 1.0, 0.85), 2.0);
    ui.circle(vt.x + vt.w * vfrac, vt.center_y(), 4.0, ColorF::new(1.0, 1.0, 1.0, 1.0));
    ui.register_slider(vt.expand(4.0, 9.0), DragState::Volume { track: vt });
    rx -= 70.0;

    let spk = Rect::new(rx - 26.0, bar.center_y() - 13.0, 26.0, 26.0);
    draw_icon(ui, if vfrac <= 0.005 { IconKind::Muted } else { IconKind::Speaker }, spk.center_x(), spk.center_y(), 17.0, if ui.hover(spk) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(spk, &ctx.t("Mute"));
    ui.hit(spk, Action::ToggleMute);
    rx -= 30.0;

    let tune_b = Rect::new(rx - 28.0, bar.center_y() - 14.0, 28.0, 28.0);
    draw_icon(ui, IconKind::Tune, tune_b.center_x(), tune_b.center_y(), 17.0, if active_popup == Some(PopupKind::Tune) { ui.accent } else if ui.hover(tune_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(tune_b, &ctx.t("Speed & pitch"));
    ui.hit(tune_b, Action::TogglePopup(PopupKind::Tune));
    rx -= 32.0;

    let eq_b = Rect::new(rx - 28.0, bar.center_y() - 14.0, 28.0, 28.0);
    draw_icon(ui, IconKind::Eq, eq_b.center_x(), eq_b.center_y(), 17.0, if active_popup == Some(PopupKind::Eq) { ui.accent } else if ui.hover(eq_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
    ui.tooltip_for(eq_b, &ctx.t("Equalizer"));
    ui.hit(eq_b, Action::TogglePopup(PopupKind::Eq));
    rx -= 34.0;

    if let Some(t) = cur_ref(&ctx.snap) {
        if global_sources().api(t.source).can_add_to_playlist() {
            let add_b = Rect::new(rx - 26.0, bar.center_y() - 13.0, 26.0, 26.0);
            draw_icon(ui, IconKind::Plus, add_b.center_x(), add_b.center_y(), 16.0, if active_popup == Some(PopupKind::Add) { ui.accent } else if ui.hover(add_b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY });
            ui.tooltip_for(add_b, &ctx.t("Add to playlist"));
            ui.hit(add_b, Action::TogglePopup(PopupKind::Add));
            rx -= 30.0;
        }
    }

    if cur_ref(&ctx.snap).is_some() {
        let q = ctx.selected_quality();
        let qw = 50.0f32;
        let qb = Rect::new(rx - qw, bar.center_y() - 11.0, qw, 22.0);
        let qsel = active_popup == Some(PopupKind::Quality);
        ui.card(qb, if qsel { ui.accent.scale_alpha(0.25) } else { theme::CARD_HOVER }, 6.0);
        ui.stroke_card(qb, 6.0, 1.0, if qsel { ui.accent } else { theme::PANEL_BORDER });
        ui.text_center(q.label(), qb.center_x(), qb.center_y() - 4.5, 10.0, theme::TEXT_PRIMARY);
        ui.tooltip_for(qb, &ctx.t("Audio quality"));
        ui.hit(qb, Action::TogglePopup(PopupKind::Quality));
    }
}

fn cur_ref(snap: &crate::audio::PlayerSnapshot) -> Option<&crate::music::model::Track> { snap.current.as_ref() }

fn info_r_full(bar: Rect) -> Rect { Rect::new(bar.x + 12.0, bar.y + 8.0, 230.0, bar.h - 26.0) }

fn ui_liked_hint(ctx: &RenderCtx<'_>, t: &crate::music::model::Track) -> bool {
    ctx.sources.is_liked(t.source, t)
}

fn render_cover_tile(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, covers: &mut CoverCache, t: &crate::music::model::Track, r: Rect) {
    let tex = covers.texture_for(&t.cover_url, ctx.pool);
    ui.draw_cover(tex.as_deref(), r, 7.0);
}

/// Floating panels above the bottom bar. Called after page content so popups overlay everything.
pub fn render_popups(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    covers: &mut CoverCache,
    st: &mut PlayerBarState,
    lib: &mut super::super::library::LibraryData,
    bar: Rect,
    win: Rect,
    active: PopupKind,
) {
    match active {
        PopupKind::Tune => render_tune_panel(ui, ctx, st, bar, win),
        PopupKind::Eq => render_eq_panel(ui, ctx, st, bar, win),
        PopupKind::Quality => render_quality_panel(ui, ctx, bar, win),
        PopupKind::Add => render_add_panel(ui, ctx, covers, st, lib, bar, win),
    }
}

fn anchored(win: Rect, bar: Rect, w: f32, h: f32, right_offset: f32) -> Rect {
    let x = (bar.right() - right_offset - w).clamp(win.x + 8.0, win.right() - w - 8.0);
    let y = (bar.y - h - 10.0).max(win.y + 56.0);
    Rect::new(x, y, w, h)
}

fn panel_bg(ui: &mut Ui<'_>, r: Rect) {
    ui.popup = Some(r);
    ui.occluder = Some(r);
    ui.shadow(r, 14.0, 1.3);
    ui.card(r, theme::PANEL_RAISED, 14.0);
    ui.stroke_card(r, 14.0, 1.0, theme::PANEL_BORDER);
}

fn render_tune_panel(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, _st: &PlayerBarState, bar: Rect, win: Rect) {
    let r = anchored(win, bar, 292.0, 244.0, 168.0);
    panel_bg(ui, r);
    ui.text(&ctx.t("Speed & pitch"), r.x + 16.0, r.y + 14.0, 13.0, theme::TEXT_PRIMARY);
    let key = ctx.snap.current.as_ref().map(|t| t.key());
    let ts = SoundTuning::global().get(key.as_deref());
    let y0 = r.y + 42.0;
    let slider_w = r.w - 32.0;
    let sp_frac = ((ts.speed - MIN_SPEED) / (MAX_SPEED - MIN_SPEED)).clamp(0.0, 1.0);
    widgets::labeled_slider(ui, Rect::new(r.x + 16.0, y0, slider_w, 34.0), &ctx.t("Speed"), &format!("{:.2}x", ts.speed), sp_frac, DragState::TuneSpeed { track: Rect::new(r.x + 16.0, y0 + 20.0, slider_w, 6.0) });

    let y1 = y0 + 44.0;
    let semi_frac = ((ts.semitones + MAX_SEMITONES) / (2.0 * MAX_SEMITONES)).clamp(0.0, 1.0);
    widgets::labeled_slider(ui, Rect::new(r.x + 16.0, y1, slider_w, 34.0), &ctx.t("Pitch"), &format!("{:+.0} st", ts.semitones), semi_frac, DragState::TuneSemitones { track: Rect::new(r.x + 16.0, y1 + 20.0, slider_w, 6.0) });

    let link_b = Rect::new(r.x + 16.0, y1 + 42.0, slider_w, 32.0);
    let sw = Rect::new(link_b.right() - 42.0, link_b.center_y() - 11.0, 38.0, 22.0);
    let pc = if ts.linked { 1.0 } else { 0.0 };
    ui.card(sw, if ts.linked { ui.accent } else { theme::TRACK }, sw.h * 0.5);
    let kw = sw.h - 4.0;
    ui.circle(sw.x + 2.0 + kw * 0.5 + (sw.w - 4.0 - kw) * pc, sw.center_y(), kw * 0.5, ColorF::new(1.0, 1.0, 1.0, 1.0));
    ui.text(&ctx.t2("Link speed & pitch", "速度音高联动"), link_b.x, link_b.center_y() - 6.0, 12.0, theme::TEXT_PRIMARY);
    ui.hit(link_b, Action::ToggleLinkedSpeed);

    let reset_b = Rect::new(r.x + 16.0, r.bottom() - 38.0, slider_w, 28.0);
    if ui.hover(reset_b) {
        ui.card(reset_b, theme::CARD_HOVER, 7.0);
    }
    ui.text_center(&ctx.t("Reset"), reset_b.center_x(), reset_b.center_y() - 5.0, 11.5, theme::TEXT_SECONDARY);
    ui.hit(reset_b, Action::ResetTuning);

    if ctx.server.joined {
        ui.text_center(&ctx.t("Fixed at 1x in Server Music"), r.center_x(), r.y - 2.0 - 8.0, 10.0, theme::TEXT_TERTIARY);
    }
}

fn render_eq_panel(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, _st: &PlayerBarState, bar: Rect, win: Rect) {
    let w = 380.0f32;
    let h = 286.0f32;
    let r = anchored(win, bar, w, h, 132.0);
    panel_bg(ui, r);
    let key = ctx.snap.current.as_ref().map(|t| t.key());
    let ts = SoundTuning::global().get(key.as_deref());
    ui.text(&ctx.t("Equalizer"), r.x + 16.0, r.y + 13.0, 13.0, theme::TEXT_PRIMARY);

    // Master switch top-right
    let sw_rect = Rect::new(r.right() - 54.0, r.y + 11.0, 38.0, 22.0);
    ui.card(sw_rect, if ts.eq_on { ui.accent } else { theme::TRACK }, sw_rect.h * 0.5);
    let kw = sw_rect.h - 4.0;
    ui.circle(sw_rect.x + 2.0 + kw * 0.5 + (sw_rect.w - 4.0 - kw) * if ts.eq_on { 1.0 } else { 0.0 }, sw_rect.center_y(), kw * 0.5, ColorF::new(1.0, 1.0, 1.0, 1.0));
    ui.hit(sw_rect.expand(4.0, 4.0), Action::ToggleEq);

    // 10 vertical faders
    let faders_top = r.y + 44.0;
    let faders_h = 124.0f32;
    let col_w = (r.w - 32.0) / BANDS as f32;
    for i in 0..BANDS {
        let cx = r.x + 16.0 + col_w * (i as f32 + 0.5);
        let g = ts.eq.get(i).copied().unwrap_or(0.0).clamp(-MAX_GAIN, MAX_GAIN);
        let frac = (g + MAX_GAIN) / (2.0 * MAX_GAIN);
        let track_r = Rect::new(cx - 2.0, faders_top, 4.0, faders_h);
        ui.card(track_r, theme::TRACK, 2.0);
        let zero_y = faders_top + faders_h * 0.5;
        let cur_y = faders_top + faders_h * (1.0 - frac);
        let (top, bh) = if cur_y < zero_y { (cur_y, zero_y - cur_y) } else { (zero_y, cur_y - zero_y) };
        ui.card(Rect::new(track_r.x, top, 4.0, bh.max(2.0)), ui.accent, 2.0);
        ui.circle(cx, cur_y, 5.5, if ts.eq_on { ColorF::new(1.0, 1.0, 1.0, 1.0) } else { theme::TEXT_TERTIARY });
        ui.text_center(LABELS[i], cx, faders_top + faders_h + 6.0, 9.0, theme::TEXT_TERTIARY);
        ui.text_center(&format!("{:+.0}", g), cx, faders_top - 16.0, 8.5, theme::TEXT_TERTIARY);
        ui.register_slider(Rect::new(cx - col_w * 0.5, faders_top - 10.0, col_w, faders_h + 20.0), DragState::EqBand { band: i, track: Rect::new(cx - col_w * 0.5, faders_top, col_w, faders_h) });
    }

    // Preset chips (11 presets wrapped into 4 columns, compact rows)
    let py0 = faders_top + faders_h + 30.0;
    ui.text(&ctx.t2("Presets", "预设"), r.x + 16.0, py0 - 4.0, 10.5, theme::TEXT_TERTIARY);
    let cols = 4usize;
    let chip_w = (r.w - 32.0 - (cols as f32 - 1.0) * 6.0) / cols as f32;
    for (idx, p) in crate::audio::eq::EQ_PRESETS.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cb = Rect::new(r.x + 16.0 + col as f32 * (chip_w + 6.0), py0 + 14.0 + row as f32 * 26.0, chip_w, 22.0);
        let matches = ts.eq_on && ts.eq.iter().zip(p.gains.iter()).all(|(a, b)| (*a - *b).abs() < 0.05);
        ui.card(cb, if matches { ui.accent.scale_alpha(0.28) } else if ui.hover(cb) { theme::CARD_HOVER } else { theme::CARD }, 6.0);
        ui.stroke_card(cb, 6.0, 1.0, if matches { ui.accent } else { theme::PANEL_BORDER });
        let label = ui.trim(&ctx.t2(p.name, p.name), chip_w - 8.0, 9.5);
        ui.text_center(&label, cb.center_x(), cb.center_y() - 4.5, 9.5, theme::TEXT_PRIMARY);
        ui.hit(cb, Action::ApplyEqPreset(idx));
    }
}

fn render_quality_panel(ui: &mut Ui<'_>, ctx: &RenderCtx<'_>, bar: Rect, win: Rect) {
    let r = anchored(win, bar, 218.0, 156.0, 16.0);
    panel_bg(ui, r);
    ui.text(&ctx.t("Audio quality"), r.x + 14.0, r.y + 12.0, 12.5, theme::TEXT_PRIMARY);
    let cur_q = ctx.selected_quality();
    let labels = [("Standard", "标准音质"), ("High", "高品质"), ("Lossless", "无损音质")];
    for (i, (en, zh)) in labels.iter().enumerate() {
        let q = AudioQuality::from_ordinal(i as i32);
        let rb = Rect::new(r.x + 8.0, r.y + 36.0 + i as f32 * 36.0, r.w - 16.0, 32.0);
        let sel = q == cur_q;
        if sel || ui.hover(rb) {
            ui.card(rb, if sel { theme::PANEL_SELECTION } else { theme::CARD_HOVER }, 8.0);
        }
        ui.text(&ctx.t2(en, zh), rb.x + 12.0, rb.center_y() - 6.0, 12.5, if sel { ui.accent } else { theme::TEXT_PRIMARY });
        if sel {
            draw_icon(ui, IconKind::Check, rb.right() - 16.0, rb.center_y(), 14.0, ui.accent);
        }
        ui.hit(rb, Action::SelectQuality(q));
    }
}

fn render_add_panel(
    ui: &mut Ui<'_>,
    ctx: &RenderCtx<'_>,
    covers: &mut CoverCache,
    st: &mut PlayerBarState,
    lib: &mut super::super::library::LibraryData,
    bar: Rect,
    win: Rect,
) {
    let cur_track_key = ctx.snap.current.as_ref().map(|t| t.key()).unwrap_or_default();
    if st.add_for_track_key != cur_track_key {
        st.add_for_track_key = cur_track_key;
        st.add_scroll = 0.0;
        lib.add_rows.clear();
    }
    let h = 330.0f32.min((bar.y - win.y - 20.0).max(180.0));
    let r = anchored(win, bar, 288.0, h, 52.0);
    panel_bg(ui, r);
    ui.text(&ctx.t("Add to playlist"), r.x + 14.0, r.y + 12.0, 12.5, theme::TEXT_PRIMARY);
    if ctx.source() != crate::music::model::MusicSource::Netease {
        // Add targets use selected source of the track; show hint if current track source differs.
    }
    let cur_track = ctx.snap.current.clone();
    let list_r = Rect::new(r.x + 8.0, r.y + 38.0, r.w - 16.0, h - 74.0);
    if lib.add_rows.is_empty() {
        ui.text_center(&ctx.t2("No editable playlists (log in first)", "暂无可编辑歌单（请先登录）"), list_r.center_x(), list_r.center_y() - 6.0, 11.0, theme::TEXT_TERTIARY);
    } else {
        let row_h = 38.0;
        let content_h = lib.add_rows.len() as f32 * row_h;
        let max_scroll = (content_h - list_r.h).max(0.0);
        let scroll = st.add_scroll.clamp(0.0, max_scroll);
        if ui.begin_clip(list_r) {
            for (i, row) in lib.add_rows.iter().enumerate() {
                let rr = Rect::new(list_r.x, list_r.y + i as f32 * row_h - scroll, list_r.w, row_h - 4.0);
                if rr.bottom() < list_r.y || rr.y > list_r.bottom() {
                    continue;
                }
                let hov = ui.hover(rr);
                if hov {
                    ui.card(rr, theme::CARD_HOVER, 8.0);
                }
                if !row.playlist.cover_url.is_empty() {
                    let tex = covers.texture_for(&row.playlist.cover_url, ctx.pool);
                    ui.draw_cover(tex.as_deref(), Rect::new(rr.x + 4.0, rr.y + 4.0, 26.0, 26.0), 5.0);
                }
                ui.text(&ui.trim(&row.playlist.name, list_r.w - 80.0, 11.5), rr.x + 38.0, rr.center_y() - 6.0, 11.5, theme::TEXT_PRIMARY);
                let state_lbl = match row.state {
                    1 => ctx.t2("Adding...", "添加中..."),
                    2 => "✓".to_owned(),
                    _ => "+".to_owned(),
                };
                ui.text_right(&state_lbl, rr.right() - 12.0, rr.center_y() - 6.0, 12.0, ui.accent);
                if row.state == 0 {
                    if let Some(ct) = &cur_track {
                        ui.hit(rr, Action::AddTrackToPlaylist { track: ct.clone(), playlist: row.playlist.clone() });
                    }
                }
            }
            ui.end_clip();
        }
        scrollbar(ui, "add_panel", Rect::new(list_r.right() - 4.0, list_r.y, 4.0, list_r.h), scroll, content_h, list_r.h);
    }

    // Footer buttons
    let fb = Rect::new(r.x + 12.0, r.bottom() - 32.0, (r.w - 30.0) * 0.5, 26.0);
    if ui.hover(fb) {
        ui.card(fb, theme::CARD_HOVER, 6.0);
    }
    ui.text_center(&ctx.t("Refresh"), fb.center_x(), fb.center_y() - 5.0, 10.5, theme::TEXT_SECONDARY);
    ui.hit(fb, Action::RefreshAddTargets);
}

