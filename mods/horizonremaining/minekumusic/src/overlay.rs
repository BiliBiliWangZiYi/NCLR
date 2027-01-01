//! B16 HUD overlays (Dynamic Island, SongCard, song-info pill, cockpit lyrics), world 3D lyrics and acoustic debug rays.


use mod_api;
use mod_api::{ClientHost, DrawContext, WorldDepth, WorldLine, WorldText};
use crate::config::tree::ConfigTree;
use crate::lyric::Lyrics;
use crate::module_state::ModuleRegistry;
use crate::music::model::Track;
use crate::ui::canvas::Ui;
use crate::ui::cover::CoverCache;
use crate::ui::theme::{self, ColorF};

pub struct HudState {
    pub last_track_key: String,
    pub notify_until_ms: u64,
    pub island_w: f32,
    pub cockpit_y: f32,
    pub karaoke_w: f32,
    pub notified_update_version: String,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            last_track_key: String::new(),
            notify_until_ms: 0,
            island_w: 0.0,
            cockpit_y: 0.0,
            karaoke_w: 0.0,
            notified_update_version: String::new(),
        }
    }
}

pub fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let f = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * f).round().clamp(0.0, 255.0) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * f).round().clamp(0.0, 255.0) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * f).round().clamp(0.0, 255.0) as u8,
    )
}

pub fn hsv_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    ((((r + m) * 255.0).round().clamp(0.0, 255.0)) as u8, (((g + m) * 255.0).round().clamp(0.0, 255.0)) as u8, (((b + m) * 255.0).round().clamp(0.0, 255.0)) as u8)
}

fn color_from_hex_argb(hex: Option<String>, fallback: ColorF) -> (u32, ColorF) {
    if let Some(h) = hex {
        let s = h.trim().trim_start_matches('#');
        if s.len() == 8 {
            if let Ok(v) = u32::from_str_radix(s, 16) {
                let cf = ColorF::new(((v >> 16) & 0xFF) as f32 / 255.0, ((v >> 8) & 0xFF) as f32 / 255.0, (v & 0xFF) as f32 / 255.0, ((v >> 24) & 0xFF) as f32 / 255.0);
                return (v, cf);
            }
        }
        if s.len() == 6 {
            if let Ok(v) = u32::from_str_radix(s, 16) {
                let cf = ColorF::new(((v >> 16) & 0xFF) as f32 / 255.0, ((v >> 8) & 0xFF) as f32 / 255.0, (v & 0xFF) as f32 / 255.0, 1.0);
                return (0xFF00_0000 | v, cf);
            }
        }
    }
    (fallback.to_argb(1.0), fallback)
}

/// Pure Dynamic Island capsule rectangle in GUI pixels (centered on `posX`, top offset by `posY`, boss-bar safe).
pub fn dynamic_island_rect(win_w: f32, win_h: f32, pos_x: f32, pos_y: f32, scale: f32, w_base: f32, h_base: f32, avoid_boss: bool, boss_visible_hint: bool) -> [f32; 4] {
    let w = (w_base * scale).min(win_w * 0.85).max(36.0);
    let h = (h_base * scale).max(16.0);
    let cx = (pos_x.clamp(0.0, 1.0) * win_w).clamp(w * 0.5 + 4.0, (win_w - w * 0.5 - 4.0).max(w * 0.5 + 4.0));
    let mut y = (pos_y.clamp(0.0, 1.0) * win_h).max(6.0);
    if avoid_boss && boss_visible_hint && y < 42.0 * scale {
        y = 42.0 * scale;
    }
    let _ = win_h;
    [cx - w * 0.5, y, w, h]
}

pub fn camera_forward(yaw_deg: f32, pitch_deg: f32) -> [f64; 3] {
    let yaw = (yaw_deg as f64).to_radians();
    let pitch = (pitch_deg as f64).to_radians();
    [-(yaw.sin()) * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

#[allow(clippy::too_many_arguments)]
pub fn render_hud(
    hud: &mut HudState,
    draw: &mut dyn DrawContext,
    tree: &ConfigTree,
    modules: &ModuleRegistry,
    covers: &mut CoverCache,
    pool: &crate::workers::WorkerPool<crate::app_event::WorkerEvent>,
    track: Option<&Track>,
    playing: bool,
    pos_ms: i64,
    dur_ms: i64,
    spectrum: Option<[f32; 32]>,
    lyrics: Option<&Lyrics>,
    lang: i32,
    now_ms: u64,
) {
    let sz = draw.size();
    let win_w = sz[0].max(100.0);
    let win_h = sz[1].max(100.0);
    let mut ui = Ui::new(draw, 1.0, 1.0, [-10_000.0, -10_000.0], now_ms, 16.0, now_ms, 1.0, ColorF::hex(0xFF375F), ColorF::hex(0x8EC5FF));
    ui.lw = win_w;
    ui.lh = win_h;

    // Track-change notification for Dynamic Island
    let track_key = track.map(|t| t.key()).unwrap_or_default();
    if track_key != hud.last_track_key {
        hud.last_track_key = track_key;
        if modules.is_enabled("DynamicIsland") && tree.get_bool("DynamicIsland", "songNotify").unwrap_or(true) && track.is_some() {
            let secs = tree.get_float("DynamicIsland", "notifyTime").unwrap_or(3.5);
            hud.notify_until_ms = now_ms + (secs * 1000.0) as u64;
        }
    }

    // ---- Dynamic Island ----
    if modules.is_enabled("DynamicIsland") && tree.get_bool("DynamicIsland", "showMusic").unwrap_or(true) {
        if let Some(t) = track {
            let scale = tree.get_float("DynamicIsland", "scale").unwrap_or(1.0).clamp(0.6, 1.6);
            let pos_x = tree.get_float("DynamicIsland", "posX").unwrap_or(0.5);
            let pos_y = tree.get_float("DynamicIsland", "posY").unwrap_or(0.0);
            let notify = now_ms < hud.notify_until_ms;
            let w_base = if notify { 268.0 } else { 128.0 };
            let h_base = if notify { 48.0 } else { 26.0 };
            let r_arr = dynamic_island_rect(win_w, win_h, pos_x, pos_y, scale, w_base, h_base, tree.get_bool("DynamicIsland", "avoidBoss").unwrap_or(true), false);
            let r = crate::ui::geom::Rect::new(r_arr[0], r_arr[1], r_arr[2], r_arr[3]);
            let glass = tree.get_bool("DynamicIsland", "glass").unwrap_or(true);
            ui.card(r, if glass { ColorF::new(0.07, 0.07, 0.09, 0.86) } else { ColorF::new(0.0, 0.0, 0.0, 0.92) }, r.h * 0.5);
            ui.stroke_card(r, r.h * 0.5, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.14));
            let cov_s = r.h - 10.0;
            let tex = if t.cover_url.is_empty() { None } else { covers.texture_for(&t.cover_url, pool) };
            ui.draw_cover(tex.as_deref(), crate::ui::geom::Rect::new(r.x + 5.0, r.y + 5.0, cov_s, cov_s), (cov_s * 0.26).min(9.0));

            if notify {
                let tx = r.x + 14.0 + cov_s;
                let avail = r.w - cov_s - 54.0;
                ui.text(&ui.trim(&t.name, avail, 12.0 * scale), tx, r.y + 8.0 * scale, 12.0 * scale, theme::TEXT_PRIMARY);
                ui.text(&ui.trim(&t.artists.join(" / "), avail, 10.0 * scale), tx, r.y + 25.0 * scale, 10.0 * scale, theme::TEXT_SECONDARY);
                let acc = ui.accent;
                draw_mini_bars(&mut ui, r.right() - 36.0, r.center_y(), spectrum, playing, now_ms, acc);
            } else {
                let acc = ui.accent;
                draw_mini_bars(&mut ui, r.right() - 34.0, r.center_y(), spectrum, playing, now_ms, acc);
            }
        }
    }

    // ---- SongCard ----
    if modules.is_enabled("SongCard") && track.is_some() {
        let show_paused = tree.get_bool("SongCard", "showPaused").unwrap_or(false);
        if playing || show_paused {
            if let Some(t) = track {
                let sc = tree.get_float("SongCard", "scale").unwrap_or(1.0).clamp(0.6, 2.0);
                let px = tree.get_float("SongCard", "posX").unwrap_or(0.01).clamp(0.0, 1.0);
                let py = tree.get_float("SongCard", "posY").unwrap_or(0.05).clamp(0.0, 1.0);
                let w = 196.0 * sc;
                let h = 58.0 * sc;
                let x = (px * win_w).min(win_w - w - 6.0).max(4.0);
                let y = (py * win_h).min(win_h - h - 6.0).max(4.0);
                let r = crate::ui::geom::Rect::new(x, y, w, h);
                ui.card(r, ColorF::new(0.06, 0.06, 0.08, 0.78), 10.0 * sc);
                ui.stroke_card(r, 10.0 * sc, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.12));
                let cs = 44.0 * sc;
                let tex = if t.cover_url.is_empty() { None } else { covers.texture_for(&t.cover_url, pool) };
                ui.draw_cover(tex.as_deref(), crate::ui::geom::Rect::new(r.x + 7.0 * sc, r.y + 7.0 * sc, cs, cs), 7.0 * sc);
                let tx = r.x + 58.0 * sc;
                let tw = w - 66.0 * sc;
                ui.text(&ui.trim(&t.name, tw, 12.0 * sc), tx, r.y + 9.0 * sc, 12.0 * sc, theme::TEXT_PRIMARY);
                ui.text(&ui.trim(&t.artists.join(" / "), tw, 10.0 * sc), tx, r.y + 25.0 * sc, 10.0 * sc, theme::TEXT_SECONDARY);
                let frac = if dur_ms > 0 { (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0) } else { 0.0 };
                ui.card(crate::ui::geom::Rect::new(tx, r.y + 44.0 * sc, tw, 3.0 * sc), theme::TRACK, 1.5 * sc);
                ui.card(crate::ui::geom::Rect::new(tx, r.y + 44.0 * sc, (tw * frac).max(2.0), 3.0 * sc), ui.accent, 1.5 * sc);
            }
        }
    }

    // ---- Song info pill (Lyrics.nowPlaying) ----
    if modules.is_enabled("Lyrics") && tree.get_bool("Lyrics", "nowPlaying").unwrap_or(false) {
        if let Some(t) = track {
            if playing || tree.get_bool("Lyrics", "showPaused").unwrap_or(true) {
                let show_cov = tree.get_bool("Lyrics", "showCover").unwrap_or(true);
                let label = format!("{} — {}", t.name, t.artists.join(" / "));
                let tw = ui.width(&label, 11.0);
                let w = tw + 24.0 + if show_cov { 26.0 } else { 0.0 };
                let r = crate::ui::geom::Rect::new(12.0, win_h - 92.0, w, 32.0);
                ui.card(r, ColorF::new(0.05, 0.05, 0.07, 0.72), 16.0);
                let tx = if show_cov {
                    let tex = if t.cover_url.is_empty() { None } else { covers.texture_for(&t.cover_url, pool) };
                    ui.draw_cover(tex.as_deref(), crate::ui::geom::Rect::new(r.x + 4.0, r.y + 4.0, 24.0, 24.0), 5.0);
                    r.x + 34.0
                } else {
                    r.x + 12.0
                };
                ui.text(&label, tx, r.center_y() - 5.5, 11.0, theme::TEXT_PRIMARY);
            }
        }
    }

    // ---- Cockpit lyrics ----
    if modules.is_enabled("Lyrics") && tree.get_bool("Lyrics", "cockpit").unwrap_or(false) {
        if let Some(lyrics) = lyrics {
            let split = tree.get_bool("Lyrics", "splitLines").unwrap_or(true);
            let lines = lyrics.lines(split);
            if !lines.is_empty() {
                let cur = lyrics.index_at(pos_ms, split).unwrap_or(0);
                let left_side = tree.get_int("Lyrics", "cockpitSide").unwrap_or(1) == 0;
                let scheme = tree.get_int("Lyrics", "cockpitColors").unwrap_or(0);
                let glass = tree.get_bool("Lyrics", "cockpitGlass").unwrap_or(false);
                let tint = tree.get_float("Lyrics", "cockpitTint").unwrap_or(0.3).clamp(0.0, 1.0);
                let custom_hex = tree.get_color_hex("Lyrics", "cockpitColor");
                let (_, custom_col) = color_from_hex_argb(custom_hex, ColorF::new(0.55, 0.77, 1.0, 1.0));
                let panel_w = (win_w * 0.36).clamp(220.0, 420.0);
                let panel_h = (win_h * 0.62).min(360.0);
                let px = if left_side { 14.0 } else { win_w - panel_w - 14.0 };
                let py = (win_h - panel_h) * 0.5;
                if glass {
                    ui.card(crate::ui::geom::Rect::new(px - 8.0, py - 8.0, panel_w + 16.0, panel_h + 16.0), ColorF::new(0.05, 0.05, 0.08, 0.2 + 0.65 * tint), 14.0);
                }
                let target_y = py + panel_h * 0.5 - cur as f32 * 30.0;
                hud.cockpit_y = if tree.get_bool("Lyrics", "cockpitInertia").unwrap_or(true) {
                    hud.cockpit_y + (target_y - hud.cockpit_y) * 0.18
                } else { target_y };
                if hud.cockpit_y == 0.0 {
                    hud.cockpit_y = target_y;
                }
                let accent_c = ui.accent;
                let accent_s = ui.accent_second;
                let text_col = |idx: usize| -> ColorF {
                    match scheme {
                        1 => custom_col,
                        2 => accent_c.mix(accent_s, (idx % 7) as f32 / 6.0),
                        3 => { let (r, g, b) = hsv_rgb(now_ms as f32 * 0.00012 + idx as f32 * 0.05, 0.7, 1.0); ColorF::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0) }
                        _ => accent_c,
                    }
                };
                ui.begin_clip(crate::ui::geom::Rect::new(px, py, panel_w, panel_h));
                for (i, l) in lines.iter().enumerate() {
                    let y = hud.cockpit_y + i as f32 * 30.0;
                    if y < py - 20.0 || y > py + panel_h + 10.0 { continue; }
                    let d = (i as i64 - cur as i64).unsigned_abs() as f32;
                    let is_cur = i == cur;
                    let col = if is_cur { text_col(i) } else { ColorF::new(1.0, 1.0, 1.0, (0.55 / (1.0 + d * 0.3)).max(0.14)) };
                    let sz_px = if is_cur { 15.0 } else { 12.0 };
                    let s = ui.trim(&l.text, panel_w - 8.0, sz_px);
                    if left_side {
                        ui.text(&s, px + 8.0, y, sz_px, col);
                    } else {
                        ui.text_right(&s, px + panel_w - 8.0, y, sz_px, col);
                    }
                }
                ui.end_clip();
            }
        }
    }

    ui.unclip_all();
}

fn draw_mini_bars(ui: &mut Ui<'_>, cx: f32, cy: f32, spectrum: Option<[f32; 32]>, playing: bool, now_ms: u64, col: ColorF) {
    for i in 0..4 {
        let v = if playing {
            spectrum.map(|s| s[i * 3 + 1].clamp(0.0, 1.0)).unwrap_or_else(|| ((now_ms as f32 * 0.004 + i as f32).sin() * 0.5 + 0.5) * 0.6 + 0.2)
        } else { 0.18 };
        let bh = (3.0 + v * 12.0).clamp(3.0, 15.0);
        ui.card(crate::ui::geom::Rect::new(cx + i as f32 * 4.2, cy - bh * 0.5, 2.6, bh), col, 1.2);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_world_lyrics(
    host: &dyn ClientHost,
    draw: &mut dyn mod_api::WorldDrawContext,
    tree: &ConfigTree,
    modules: &ModuleRegistry,
    track: Option<&Track>,
    playing: bool,
    pos_ms: i64,
    lyrics: Option<&Lyrics>,
    accent: (ColorF, ColorF),
    game_time: i64,
) {
    if !modules.is_enabled("Lyrics") || !tree.get_bool("Lyrics", "worldMode").unwrap_or(true) {
        return;
    }
    let Some(cam) = host.camera() else { return };
    let t_ms = pos_ms.max(0) as u64;

    // Lyrics floating in the world
    if let (Some(l), Some(t)) = (lyrics, track) {
        let split = tree.get_bool("Lyrics", "splitLines").unwrap_or(true);
        let lines = l.lines(split);
        if !lines.is_empty() {
            let cur = l.index_at(pos_ms, split).unwrap_or(0);
            let dist = tree.get_float("Lyrics", "distance").unwrap_or(10.0).clamp(3.0, 40.0) as f64;
            let base_scale = tree.get_float("Lyrics", "scale").unwrap_or(1.0).clamp(0.5, 3.0);
            let spread_deg = tree.get_float("Lyrics", "spread").unwrap_or(30.0).max(0.0) as f64;
            let base_yaw = (cam.yaw as f64).to_radians();
            let base_pitch = (cam.pitch as f64).to_radians();
            let pitch_c = base_pitch.clamp(-0.45, 0.45);
            let lyric_colors = tree.get_int("Lyrics", "lyricColors").unwrap_or(0);
            let rainbow_speed = tree.get_float("Lyrics", "rainbowSpeed").unwrap_or(0.25);
            let (_, text_col_f) = color_from_hex_argb(tree.get_color_hex("Lyrics", "textColor"), ColorF::hex(0xF7E1D7));
            let (_, tr_col_f) = color_from_hex_argb(tree.get_color_hex("Lyrics", "translationColor"), ColorF::new(0.8, 0.6, 0.7, 0.9));
            let (_, glow_col_f) = color_from_hex_argb(tree.get_color_hex("Lyrics", "glowColor"), accent.0);
            let custom_glow = tree.get_bool("Lyrics", "customGlow").unwrap_or(false);
            let glow_on = tree.get_bool("Lyrics", "glow").unwrap_or(true) && (!tree.get_bool("Lyrics", "glowNightOnly").unwrap_or(false) || ((game_time % 24_000) > 12_500 && (game_time % 24_000) < 23_500));
            let glow_str = tree.get_float("Lyrics", "glowStrength").unwrap_or(1.0).clamp(0.0, 3.0);
            let wiggle_on = tree.get_bool("Lyrics", "wiggle").unwrap_or(false);
            let wiggle_fps = tree.get_float("Lyrics", "wiggleFps").unwrap_or(8.0).clamp(4.0, 24.0) as f64;
            let wiggle_amt = tree.get_float("Lyrics", "wiggleAmount").unwrap_or(1.0);
            let word_pop = tree.get_bool("Lyrics", "wordPop").unwrap_or(false);
            let text_flash = tree.get_bool("Lyrics", "textFlash").unwrap_or(false);
            let flash_size = tree.get_float("Lyrics", "flashSize").unwrap_or(1.0);
            let show_tr = tree.get_bool("Lyrics", "translation").unwrap_or(false);
            let line_spacing = (0.52 + (spread_deg * 0.004)).max(0.3) * base_scale as f64;

            for off in -2i64..=2i64 {
                let idx = cur as i64 + off;
                if idx < 0 || (idx as usize) >= lines.len() { continue; }
                let li = idx as usize;
                let line = &lines[li];
                let is_cur = off == 0;
                let dist_alpha = if is_cur { 1.0 } else { (0.75 / (1.0 + off.abs() as f32 * 0.5)).max(0.2) };
                let ang_off = (off as f64) * (spread_deg as f64).to_radians() * 0.16;
                let yaw = base_yaw + ang_off;
                let fx = -(yaw.sin()) * pitch_c.cos();
                let fy = -pitch_c.sin();
                let fz = yaw.cos() * pitch_c.cos();
                let vertical_off = -(off as f64) * line_spacing;
                let mut px = cam.position[0] + fx * dist;
                let mut py = cam.position[1] + fy * dist + vertical_off + 0.6 * base_scale as f64;
                let mut pz = cam.position[2] + fz * dist;

                if wiggle_on {
                    let t_sec = (t_ms as f64 / 1000.0 * wiggle_fps).floor() / wiggle_fps;
                    let wx = (t_sec * 2.1 + off as f64).sin() * 0.035 * wiggle_amt as f64;
                    let wy = (t_sec * 3.3 + off as f64 * 1.7).cos() * 0.03 * wiggle_amt as f64;
                    px += wx;
                    py += wy;
                }
                // If the anchor went below ground blocks (eye Y far above ground is fine), keep reasonable offset
                let _ = host;
                let _ = t;

                let col_f = match lyric_colors {
                    1 => accent.0,
                    2 => { let (r, g, b) = hsv_rgb(t_ms as f32 * 0.0002 * rainbow_speed + off as f32 * 0.08, 0.65, 1.0); ColorF::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, dist_alpha) }
                    3 => accent.1,
                    _ => text_col_f,
                };
                let mut size_mult = base_scale * if is_cur { 1.12 } else { 0.78 };
                if is_cur && (word_pop || text_flash) {
                    let pulse = (t_ms as f32 * 0.008).sin().max(0.0);
                    size_mult *= 1.0 + 0.06 * flash_size * pulse;
                }
                if is_cur && !playing {
                    // Paused: slightly dimmer current line
                }
                let alpha = if is_cur && !playing { dist_alpha * 0.75 } else { dist_alpha };
                let argb = col_f.with_alpha(alpha).to_argb(1.0);

                if is_cur && glow_on && glow_str > 0.05 {
                    let gcol = (if custom_glow { glow_col_f } else { col_f }).with_alpha(0.14 * glow_str.min(2.0)).to_argb(1.0);
                    let halo = WorldText::new([px, py + 0.012, pz], &line.text, gcol, WorldDepth::ThroughWalls).scale(size_mult * 1.09);
                    let _ = draw.text(&halo);
                }
                let wt = WorldText::new([px, py, pz], &line.text, argb, WorldDepth::ThroughWalls).scale(size_mult);
                let _ = draw.text(&wt);

                if is_cur && show_tr {
                    if let Some(tr) = line.translation.as_ref().filter(|s| !s.trim().is_empty()) {
                        let tt = WorldText::new([px, py - 0.34 * base_scale as f64, pz], tr, tr_col_f.with_alpha(dist_alpha).to_argb(1.0), WorldDepth::ThroughWalls).scale(size_mult * 0.68);
                        let _ = draw.text(&tt);
                    }
                }
            }
        }
    }
}

pub fn render_acoustic_rays(tree: &ConfigTree, rays: &[[f32; 7]], draw: &mut dyn mod_api::WorldDrawContext) {
    if !tree.get_bool("NeteaseMusic", "envRays").unwrap_or(false) || rays.is_empty() {
        return;
    }
    let mut lines = Vec::with_capacity(rays.len().min(512));
    for r in rays.iter().take(512) {
        let end = [r[3] as f64, r[4] as f64, r[5] as f64];
        let start = [r[0] as f64, r[1] as f64, r[2] as f64];
        let alpha = ((1.0 - r[6].clamp(0.0, 1.0)) * 0.55 + 0.15).clamp(0.15, 0.8);
        lines.push(WorldLine::new(start, end, ColorF::new(0.35, 0.85, 1.0, alpha).to_argb(1.0), 1.2, WorldDepth::Tested));
    }
    let _ = draw.lines(&lines);
}


#[cfg(test)]
mod overlay_tests {
    use super::*;

    #[test]
    fn dynamic_island_rect_stays_on_screen_and_avoids_boss_bar() {
        let r = dynamic_island_rect(1920.0, 1080.0, 0.5, 0.0, 1.0, 220.0, 36.0, true, true);
        assert!(r[0] >= 0.0 && r[0] + r[2] <= 1920.0);
        assert!(r[1] >= 40.0, "boss avoidance must push island below 40px, got y={}", r[1]);
        let tiny = dynamic_island_rect(200.0, 100.0, 1.0, 1.0, 1.0, 500.0, 30.0, false, false);
        assert!(tiny[2] <= 200.0 && tiny[0] >= 0.0 && tiny[0] + tiny[2] <= 200.5);
    }

    #[test]
    fn camera_forward_points_south_at_yaw_zero_and_up_at_negative_pitch() {
        let f0 = camera_forward(0.0, 0.0);
        assert!((f0[0]).abs() < 1e-9 && (f0[2] - 1.0).abs() < 1e-9);
        let up = camera_forward(0.0, -90.0);
        assert!((up[1] - 1.0).abs() < 1e-9);
        let east = camera_forward(-90.0, 0.0);
        assert!((east[0] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn color_helpers_interpolate_and_wrap_hue() {
        assert_eq!(mix_rgb((0, 0, 0), (100, 200, 50), 0.5), (50, 100, 25));
        assert_eq!(mix_rgb((0, 0, 0), (255, 0, 0), -1.0), (0, 0, 0));
        assert_eq!(hsv_rgb(0.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_rgb(1.0, 1.0, 1.0), hsv_rgb(0.0, 1.0, 1.0));
        assert_eq!(hsv_rgb(0.0, 0.0, 0.5), (128, 128, 128));
    }
}
