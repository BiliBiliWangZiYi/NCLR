//! Shared immediate-mode controls (track rows, playlist cards, sliders, scrollbars, inputs).

use crate::music::model::{Playlist, Track};
use crate::music::model::MusicSource;
use crate::lyric::Lyrics;
use crate::app_event::WorkerEvent;
use crate::workers::WorkerPool;

use super::action::{Action, DragState, FieldId};
use super::canvas::{caret_visible, fmt_time, Ui};
use super::cover::CoverCache;
use super::geom::Rect;
use super::icons::{draw_icon, IconKind};
use super::theme::{self, ColorF};

pub fn track_cover_tex(covers: &mut CoverCache, pool: &WorkerPool<WorkerEvent>, t: &Track) -> Option<String> {
    if t.cover_url.is_empty() {
        None
    } else {
        covers.texture_for(&t.cover_url, pool)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn track_row(
    ui: &mut Ui<'_>,
    covers: &mut CoverCache,
    pool: &WorkerPool<WorkerEvent>,
    t: &Track,
    r: Rect,
    index: usize,
    playing: bool,
    current: bool,
    liked: bool,
    show_like: bool,
    dur_text: String,
    main_action: Action,
    menu_action: Action,
) {
    let hov = ui.hover(r);
    if current {
        ui.card(r, ColorF::new(ui.accent.r, ui.accent.g, ui.accent.b, 0.14), 8.0);
    } else if hov {
        ui.card(r, theme::CARD_HOVER, 8.0);
    }
    let (dy, a) = ui.item_shift(index);
    ui.push_translate(0.0, dy);
    ui.push_opacity(a);
    let cx = r.x + 10.0;
    let cy = r.center_y();
    let num_col = if playing { ui.accent } else { theme::TEXT_TERTIARY };
    if playing {
        // Equalizer bars over track number
        for i in 0..3 {
            let bh = 5.0 + 7.0 * (0.5 + 0.5 * (((ui.now_ms as f32) * 0.006 + i as f32 * 1.7).sin()));
            ui.card(Rect::new(cx - 5.0 + i as f32 * 5.0, cy - bh * 0.5, 2.5, bh), ui.accent, 1.0);
        }
    } else {
        ui.text_center(&format!("{}", index + 1), cx, cy - 5.0, 11.0, num_col);
    }
    let cover_r = Rect::new(r.x + 30.0, r.y + 5.0, r.h - 10.0, r.h - 10.0);
    let tex = track_cover_tex(covers, pool, t);
    ui.draw_cover(tex.as_deref(), cover_r, 5.0);
    if hov {
        ui.card(cover_r, ColorF::new(0.0, 0.0, 0.0, 0.35), 5.0);
        draw_icon(ui, if current && playing { IconKind::Pause } else { IconKind::Play }, cover_r.center_x(), cover_r.center_y(), 15.0, theme::TEXT_PRIMARY);
    }

    let right_reserved = 96.0 + if show_like { 26.0 } else { 0.0 };
    let text_x = cover_r.right() + 12.0;
    let text_w = (r.right() - right_reserved - text_x).max(40.0);
    let title_col = if playing || current { ui.accent } else { theme::TEXT_PRIMARY };
    let name = ui.trim(&t.name, text_w - if t.cloud { 48.0 } else { 0.0 }, 13.0);
    let ty = r.y + (r.h - 32.0) * 0.5;
    ui.text(&name, text_x, ty, 13.0, title_col);
    if t.cloud {
        let nw = ui.width(&name, 13.0);
        let badge = Rect::new(text_x + nw + 6.0, ty + 1.0, 42.0, 16.0);
        ui.stroke_card(badge, 4.0, 1.0, theme::ACCENT_BLUE.scale_alpha(0.7));
        ui.text_center("Cloud", badge.center_x(), badge.y + 4.0, 9.5, theme::ACCENT_BLUE);
    }
    let artists = t.artists.join(" / ");
    let sub = if t.album_name.is_empty() {
        ui.trim(&artists, text_w, 11.0)
    } else {
        ui.trim(&format!("{artists} · {}", t.album_name), text_w, 11.0)
    };
    ui.text(&sub, text_x, ty + 18.0, 11.0, theme::TEXT_SECONDARY);

    ui.text_right(&dur_text, r.right() - 38.0, r.center_y() - 5.0, 11.0, theme::TEXT_TERTIARY);

    let more_b = Rect::new(r.right() - 28.0, r.center_y() - 12.0, 24.0, 24.0);
    draw_icon(ui, IconKind::More, more_b.center_x(), more_b.center_y(), 16.0, if ui.hover(more_b) { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY });
    ui.hit(more_b, menu_action.clone());

    if show_like {
        let hb = Rect::new(r.right() - 58.0, r.center_y() - 12.0, 24.0, 24.0);
        let liked_col = if liked { theme::RED_DEFAULT } else if ui.hover(hb) { theme::TEXT_PRIMARY } else { theme::TEXT_TERTIARY };
        draw_icon(ui, if liked { IconKind::Heart } else { IconKind::HeartOutline }, hb.center_x(), hb.center_y(), 14.0, liked_col);
        ui.hit(hb, Action::ToggleLike(t.clone()));
    }

    // Row body click (covers number and text region, excluding buttons added later).
    ui.hit(Rect::new(r.x, r.y, r.w - 90.0, r.h), main_action);
    ui.pop_opacity();
    ui.pop_transform();
}

pub fn playlist_card(
    ui: &mut Ui<'_>,
    covers: &mut CoverCache,
    pool: &WorkerPool<WorkerEvent>,
    p: &Playlist,
    r: Rect,
    index: usize,
    action: Action,
) {
    let (dy, a) = ui.item_shift(index);
    ui.push_translate(0.0, dy);
    ui.push_opacity(a);
    let side = (r.w - 8.0).min(r.h - 46.0).max(40.0);
    let cover_r = Rect::new(r.x + 4.0, r.y + 4.0, side, side);
    let hov = ui.hover(Rect::new(r.x, r.y, side + 8.0, side + 42.0));
    if hov {
        ui.card(Rect::new(r.x, r.y, side + 10.0, side + 46.0), theme::CARD_HOVER, 12.0);
    }
    let tex = if p.cover_url.is_empty() { None } else { covers.texture_for(&p.cover_url, pool) };
    ui.draw_cover(tex.as_deref(), cover_r, 10.0);
    if hov {
        let pb = Rect::new(cover_r.right() - 34.0, cover_r.bottom() - 34.0, 30.0, 30.0);
        ui.circle(pb.center_x(), pb.center_y(), 15.0, theme::ColorF::new(0.96, 0.96, 0.98, 0.95));
        draw_icon(ui, IconKind::Play, pb.center_x() + 1.0, pb.center_y(), 14.0, ColorF::new(0.08, 0.08, 0.1, 1.0));
    }
    let ty = cover_r.bottom() + 8.0;
    let title = ui.trim(&p.name, side, 12.0);
    ui.text(&title, r.x + 4.0, ty, 12.0, theme::TEXT_PRIMARY);
    let sub = if p.album { "Album".to_owned() } else { format!("{} tracks", p.track_count.max(0)) };
    ui.text(&sub, r.x + 4.0, ty + 17.0, 10.5, theme::TEXT_TERTIARY);
    ui.hit(Rect::new(r.x, r.y, side + 8.0, side + 44.0), action);
    ui.pop_opacity();
    ui.pop_transform();
}

pub fn slider_bar(ui: &mut Ui<'_>, r: Rect, frac: f32, drag: DragState) {
    ui.card(r, theme::TRACK, r.h * 0.5);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.01 {
        ui.card(Rect::new(r.x, r.y, (r.w * f).max(r.h), r.h), ui.accent, r.h * 0.5);
    }
    let kx = r.x + r.w * f;
    ui.circle(kx, r.center_y(), r.h * 0.8, ColorF::new(1.0, 1.0, 1.0, 1.0));
    ui.register_slider(r.expand(0.0, 7.0), drag);
}

pub fn labeled_slider(ui: &mut Ui<'_>, r: Rect, label: &str, value_text: &str, frac: f32, drag: DragState) {
    ui.text(label, r.x, r.y + 2.0, 12.5, theme::TEXT_PRIMARY);
    ui.text_right(&value_text, r.right(), r.y + 2.0, 12.0, theme::TEXT_SECONDARY);
    let track_r = Rect::new(r.x, r.bottom() - 14.0, r.w, 6.0);
    slider_bar(ui, track_r, frac, drag);
}

pub fn scrollbar(ui: &mut Ui<'_>, key: &str, track: Rect, scroll: f32, content_h: f32, view_h: f32) {
    if content_h <= view_h + 1.0 || view_h <= 0.0 {
        return;
    }
    let thumb_h = (track.h * view_h / content_h).clamp(24.0, track.h);
    let max_scroll = (content_h - view_h).max(1.0);
    let t = (scroll / max_scroll).clamp(0.0, 1.0);
    let ty = track.y + (track.h - thumb_h) * t;
    let tr = Rect::new(track.right() - 4.0, ty, 3.5, thumb_h);
    ui.card(tr, ColorF::new(1.0, 1.0, 1.0, 0.22), 2.0);
    ui.register_slider(Rect::new(track.right() - 12.0, track.y, 12.0, track.h), DragState::Scroll {
        key: key.to_owned(),
        track,
        view_h,
        content_h,
    });
}

pub fn text_box(ui: &mut Ui<'_>, r: Rect, text: &str, focused: bool, placeholder: &str, action: Action) {
    let bg = if focused { ColorF::new(1.0, 1.0, 1.0, 0.12) } else { ColorF::new(1.0, 1.0, 1.0, 0.07) };
    ui.card(r, bg, r.h * 0.5);
    if focused {
        ui.stroke_card(r, r.h * 0.5, 1.0, ui.accent.scale_alpha(0.65));
    } else {
        ui.stroke_card(r, r.h * 0.5, 1.0, theme::PANEL_BORDER);
    }
    let pad = 12.0;
    let max_w = r.w - pad * 2.0 - 18.0;
    let shown = ui.trim(text, max_w.max(10.0), 12.0);
    let ty = r.center_y() - 5.5;
    if text.is_empty() && !focused {
        ui.text(placeholder, r.x + pad, ty, 12.0, theme::TEXT_TERTIARY);
    } else {
        ui.text(&shown, r.x + pad, ty, 12.0, theme::TEXT_PRIMARY);
        if focused && caret_visible(ui.now_ms) {
            let cx = r.x + pad + ui.width(&shown, 12.0) + 1.5;
            ui.line(cx, ty - 1.0, cx, ty + 13.0, 1.4, ui.accent);
        }
    }
    ui.hit(r, action);
}

pub fn pill_tabs(ui: &mut Ui<'_>, rect: Rect, labels: &[String], selected: usize, make_action: &dyn Fn(usize) -> Action) {
    ui.card(rect, ColorF::new(1.0, 1.0, 1.0, 0.06), rect.h * 0.5);
    let tab_w = rect.w / labels.len().max(1) as f32;
    for (i, label) in labels.iter().enumerate() {
        let b = Rect::new(rect.x + i as f32 * tab_w, rect.y, tab_w, rect.h);
        if i == selected {
            ui.card(Rect::new(b.x + 2.0, b.y + 2.0, b.w - 4.0, b.h - 4.0), theme::PANEL_SELECTION, (rect.h - 4.0) * 0.5);
        }
        let color = if i == selected { theme::TEXT_PRIMARY } else if ui.hover(b) { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY };
        let shown = ui.trim(label, b.w - 8.0, 11.5);
        ui.text_center(&shown, b.center_x(), b.center_y() - 5.0, 11.5, color);
        ui.hit(b, make_action(i));
    }
}

pub fn text_of_color_hex(hex: &str, fallback: ColorF) -> ColorF {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let Ok(v) = u32::from_str_radix(clean, 16) {
            return ColorF::hex(v).with_alpha(fallback.a);
        }
    }
    fallback
}

pub fn color_to_hex(c: ColorF) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    format!("{r:02X}{g:02X}{b:02X}")
}

pub fn lyric_line_text(line: &crate::lyric::LyricLine, _pos_ms: i64) -> String {
    line.text.trim().to_owned()
}

pub fn lyrics_summary(l: &Option<Lyrics>, source: MusicSource) -> String {
    if l.as_ref().map(|v| !v.is_empty(false)).unwrap_or(false) {
        format!("Lyrics ready ({})", source.label())
    } else {
        "No lyrics available".to_owned()
    }
}
