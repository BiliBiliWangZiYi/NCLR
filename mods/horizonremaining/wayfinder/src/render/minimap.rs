//! Minimap HUD composition helpers and drawing (texture, frame, markers, info lines).

use mod_api::{ClientHost, DrawContext, GuiVertex, LightLayer};

use crate::model::waypoint::Waypoint;
use crate::settings::Settings;
use crate::state::{AtlasState, effective_minimap_size, gui_size};
use crate::ui::{marker, nav_arrow};

/// Preset minimap arrow colour choices.
const MINIMAP_ARROW_COLORS: [[u8; 3]; 8] = [
    [204, 26, 26],
    [23, 145, 0],
    [0, 140, 255],
    [255, 237, 0],
    [186, 84, 212],
    [255, 255, 255],
    [0, 0, 0],
    [117, 0, 0],
];

/// The RGB of an arrow colour index (`minimap_arrow_color`).
pub fn arrow_color(index: u8) -> [u8; 3] {
    MINIMAP_ARROW_COLORS[index.min(7) as usize]
}

pub fn apply_circle_mask(rgba: &mut [u8], size: u32) {
    let Some(pixels) = (size as usize).checked_mul(size as usize) else {
        return;
    };
    let Some(bytes) = pixels.checked_mul(4) else {
        return;
    };
    if size == 0 || rgba.len() < bytes {
        return;
    }
    thread_local! {
        static CACHE: std::cell::RefCell<(u32, Vec<u8>)> = const { std::cell::RefCell::new((0, Vec::new())) };
    }
    CACHE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.0 != size {
            let s = size as f32;
            let r = s * 0.5;
            let mut mask = vec![0u8; (size as usize) * (size as usize)];
            for py in 0..size {
                let dy = py as f32 + 0.5 - r;
                let row = (py as usize) * (size as usize);
                for px in 0..size {
                    let dx = px as f32 + 0.5 - r;
                    let dist = (dx * dx + dy * dy).sqrt();
                    mask[row + px as usize] = if dist > r {
                        0
                    } else if dist > r - 1.0 {
                        ((r - dist).clamp(0.0, 1.0) * 255.0).round() as u8
                    } else {
                        255
                    };
                }
            }
            guard.0 = size;
            guard.1 = mask;
        }
        for (i, &m) in guard.1.iter().enumerate() {
            let a_idx = i * 4 + 3;
            if m == 0 {
                rgba[a_idx] = 0;
            } else if m < 255 {
                rgba[a_idx] = ((rgba[a_idx] as u16 * m as u16 + 127) / 255) as u8;
            }
        }
    });
}

/// Whether every corner of `rect` lies inside the minimap circle.
fn rect_fits_circle(rect: [f32; 4], center: [f32; 2], radius: f32) -> bool {
    let limit = (radius - 1.0).max(0.0);
    let limit2 = limit * limit;
    [
        [rect[0], rect[1]],
        [rect[0] + rect[2], rect[1]],
        [rect[0], rect[1] + rect[3]],
        [rect[0] + rect[2], rect[1] + rect[3]],
    ]
    .into_iter()
    .all(|corner| {
        let dx = corner[0] - center[0];
        let dy = corner[1] - center[1];
        dx * dx + dy * dy <= limit2
    })
}

/// Clamp a screen-space waypoint marker onto the minimap's square or circular perimeter.
/// Returns `(clamped_pos, was_clamped)`.
pub fn clamp_to_minimap_scaled(
    pt: [f32; 2],
    center: [f32; 2],
    radius: f32,
    circle: bool,
    scale: f32,
) -> ([f32; 2], bool) {
    let limit = (radius - 4.5 * scale.max(0.5)).max(1.0);
    let dx = pt[0] - center[0];
    let dy = pt[1] - center[1];
    if circle {
        let dist = dx.hypot(dy);
        if dist <= limit {
            (pt, false)
        } else {
            let s = limit / dist;
            ([center[0] + dx * s, center[1] + dy * s], true)
        }
    } else {
        let max = dx.abs().max(dy.abs());
        if max <= limit {
            (pt, false)
        } else {
            let s = limit / max;
            ([center[0] + dx * s, center[1] + dy * s], true)
        }
    }
}

#[cfg(test)]
pub fn clamp_to_minimap(
    pt: [f32; 2],
    center: [f32; 2],
    radius: f32,
    circle: bool,
) -> ([f32; 2], bool) {
    clamp_to_minimap_scaled(pt, center, radius, circle, 1.0)
}

/// Map `minimap_corner` setting (0..=3) to the game's `Corner` enum.
pub fn minimap_corner_enum(corner: u8) -> mod_api::Corner {
    match corner {
        0 => mod_api::Corner::TopLeft,
        1 => mod_api::Corner::TopRight,
        2 => mod_api::Corner::BottomLeft,
        _ => mod_api::Corner::BottomRight,
    }
}

/// Whether F3 debug screen should hide the minimap for the current corner/size.
pub fn hidden_by_f3(host: &dyn ClientHost, settings: &Settings, enlarged: bool) -> bool {
    settings.minimap_hide_under_f3
        && host.debug_overlay_visible()
        && (enlarged || !host.native_corner_shown(minimap_corner_enum(settings.minimap_corner)))
}

/// Single source of truth for whether the corner minimap should be synced and drawn.
pub fn hud_visible(host: &dyn ClientHost, st: &AtlasState) -> bool {
    let settings = &st.settings;
    settings.minimap_enabled
        && host.playing()
        && st.source.is_some()
        && host.hud_mode() == mod_api::HudMode::AllVisible
        && st.has_minimap_item(host)
        && host.mod_screen().is_none()
        && (!settings.minimap_hide_under_screen || host.current_screen().is_none())
        && !hidden_by_f3(host, settings, st.minimap_enlarged)
}

/// Draw the corner minimap and its overlays, plus the optional info lines underneath.
pub fn draw_minimap(host: &dyn ClientHost, draw: &mut dyn DrawContext, st: &AtlasState) {
    if !hud_visible(host, st) {
        return;
    }
    let settings = &st.settings;
    let Some((track, partial)) = st.capture.interpolated_player(host) else {
        return;
    };
    let [gw, gh] = gui_size(host);
    let size_px = effective_minimap_size(settings.minimap_size, st.minimap_enlarged, gw, gh);
    let size = size_px as f32;
    let [sw, sh] = draw.size();

    let margin = 5.0f32;
    let mut x = match settings.minimap_corner {
        0 | 2 => margin,
        _ => sw - margin - size,
    };
    let mut y = match settings.minimap_corner {
        0 | 1 => margin,
        _ => sh - margin - size,
    };
    if st.minimap_enlarged && settings.minimap_enlarge_centered {
        x = (sw - size) / 2.0;
        y = (sh - size) / 2.0;
    } else {
        x += settings.minimap_offset[0];
        y += settings.minimap_offset[1];
    }
    x = x.clamp((-size).min(sw), sw.max(-size));
    y = y.clamp((-size).min(sh), sh.max(-size));

    // Frame around the minimap from the procedural frame sheet: 4px beveled default, thick or
    // thin translucent coloured, or off. Circular maps get concentric rings in the same style.
    let frame_style = settings.minimap_frame_style.min(3) as u32;
    if frame_style != 3 {
        if !settings.minimap_circle {
            draw_square_frame(draw, x, y, size, frame_style, settings.minimap_frame_color);
        } else {
            draw_circle_frame(
                draw,
                x + size / 2.0,
                y + size / 2.0,
                size / 2.0,
                frame_style,
                settings.minimap_frame_color,
            );
        }
    }

    let circle = settings.minimap_circle;
    let center = [x + size / 2.0, y + size / 2.0];
    let radius = size / 2.0;
    let zoom = st.minimap_zoom_cur.max(0.05);
    let bpp = 1.0 / zoom.clamp(0.05, 16.0) as f64;
    let undisc_alpha =
        (settings.minimap_undiscovered_opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
    if undisc_alpha > 0 {
        if circle {
            fill_circle(draw, center[0], center[1], radius, undisc_alpha << 24);
        } else {
            draw.fill([x, y, size, size], undisc_alpha << 24);
        }
    }
    let layer = crate::model::coords::cave_layer_key(st.layer);
    let rot_deg = if settings.minimap_north_locked {
        0.0
    } else {
        track.yaw + 180.0
    };
    if settings.minimap_far_terrain
        && st.layer == crate::model::selection::SURFACE_LAYER
        && st.far_minimap_ready
    {
        draw.sprite(
            crate::render::texture::FAR_MINIMAP_TEXTURE_ID,
            [0.0, 0.0, 128.0, 128.0],
            [x, y, size, size],
            None,
        );
    }
    st.active_minimap_gpu().draw_view_transformed(
        draw,
        crate::render::region_gpu::RegionDrawView {
            layer,
            center: [track.pos[0], track.pos[2]],
            bpp,
            rotation_deg: rot_deg,
            view_rect: [x, y, size, size],
            circle,
            opacity: settings.minimap_opacity,
        },
    );
    let theta = if settings.minimap_north_locked {
        0.0f64
    } else {
        track.yaw as f64 + 180.0
    }
    .to_radians();
    let (cos, sin) = (theta.cos(), theta.sin());
    let to_screen = |wx: f64, wz: f64| -> [f32; 2] {
        let dx = wx - track.pos[0];
        let dz = wz - track.pos[2];
        let sx = (dx * cos + dz * sin) / bpp;
        let sy = (-dx * sin + dz * cos) / bpp;
        [center[0] + sx as f32, center[1] + sy as f32]
    };
    let marker_half = if settings.radar_mob_icons == 2 || settings.radar_player_icons == 2 {
        (9.0 * settings.radar_icon_scale.clamp(0.5, 2.0)).max(6.0) * 0.5
    } else {
        (4.5 * settings.radar_icon_scale.clamp(0.5, 2.0)).max(3.0) * 0.5
    };
    let inside = |pt: [f32; 2]| -> bool {
        let dx = pt[0] - center[0];
        let dy = pt[1] - center[1];
        if circle {
            dx * dx + dy * dy <= (radius - marker_half).max(1.0).powi(2)
        } else {
            dx.abs() <= radius && dy.abs() <= radius
        }
    };

    let clipped = draw.push_clip([x, y, size, size]).is_ok();
    if settings.minimap_grid {
        crate::render::region_gpu::draw_chunk_grid_transformed(
            draw,
            [track.pos[0], track.pos[2]],
            bpp,
            rot_deg,
            [x, y, size, size],
            circle,
        );
    }
    let compass_on_edge = settings.minimap_compass_location == 2;
    if !settings.minimap_compass_over_everything && !compass_on_edge {
        draw_compass(draw, center, radius, circle, theta, settings);
    }

    // Recent path footprints.
    if settings.footsteps && !st.capture.footprints.is_empty() {
        for point in &st.capture.footprints {
            let pt = to_screen(point[0], point[1]);
            if inside(pt) {
                draw.fill([pt[0] - 1.0, pt[1] - 1.0, 2.0, 2.0], 0xAAFF_FFFF);
            }
        }
    }

    // Entity radar: rendered head models/icons (optional), item icons (optional), or dots in
    // modern/legacy styles with configurable per-category colours.
    if settings.minimap_radar {
        let is_cave = st.layer != crate::model::selection::SURFACE_LAYER;
        let params = crate::render::radar::RadarDrawParams::minimap(
            track.pos,
            partial,
            is_cave,
            settings.radar_names,
        );
        crate::render::radar::draw_radar(
            host,
            draw,
            crate::render::radar::RadarInput {
                dots: &st.capture.radar,
                settings,
                params: &params,
            },
            to_screen,
            inside,
            |label_rect| !circle || rect_fits_circle(label_rect, center, radius),
        );
    }

    thread_local! {
        static OCCUPIED_WP_LABELS: std::cell::RefCell<Vec<[f32; 4]>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    // Waypoints (clamped to the minimap perimeter when outside view; includes 8:1
    // paired cross-dimension waypoints when enabled).
    if settings.waypoints_enabled && settings.minimap_waypoints {
        OCCUPIED_WP_LABELS.with(|cell| {
            let mut occupied_wp_labels = cell.borrow_mut();
            occupied_wp_labels.clear();
            for (wx, wz, wp, cross_tag) in st.scaled_waypoints_iter() {
                let raw_pt = to_screen(wx, wz);
                let base_scale = settings.waypoint_minimap_scale;
                let (pt, clamped) =
                    clamp_to_minimap_scaled(raw_pt, center, radius, circle, base_scale);
                let label_owned = if !clamped && settings.waypoint_name_label {
                    match (cross_tag, wp.name.is_empty()) {
                        (Some(tag), false) => Some(format!("{tag} {}", wp.name)),
                        (Some(tag), true) => Some(tag.to_owned()),
                        (None, false) => Some(wp.name.clone()),
                        (None, true) => None,
                    }
                } else {
                    None
                };
                let scale = base_scale * if clamped { 0.85 } else { 1.0 };
                let label_ok = match &label_owned {
                    Some(label) if circle => {
                        let tw = draw.text_width(label) * 0.75;
                        let label_rect = [
                            pt[0] - tw / 2.0 - 2.0,
                            pt[1] - 4.5 * scale - 13.0,
                            tw + 4.0,
                            10.0,
                        ];
                        let collides = occupied_wp_labels.iter().any(|r| {
                            r[0] < label_rect[0] + label_rect[2]
                                && label_rect[0] < r[0] + r[2]
                                && r[1] < label_rect[1] + label_rect[3]
                                && label_rect[1] < r[1] + r[3]
                        });
                        let ok = rect_fits_circle(label_rect, center, radius) && !collides;
                        if ok {
                            occupied_wp_labels.push(label_rect);
                        }
                        ok
                    }
                    _ => true,
                };
                let label = if label_ok {
                    label_owned.as_deref()
                } else {
                    None
                };
                let clamp_fade = if clamped { 0.72 } else { 1.0 };
                let disabled_fade = if wp.disabled { 0.45 } else { 1.0 };
                let a = (settings.waypoint_minimap_opacity * clamp_fade * disabled_fade * 255.0)
                    .round() as u32;
                marker(
                    draw,
                    pt,
                    crate::ui::MarkerStyle {
                        color: (a << 24) | (wp.color & 0x00FF_FFFF),
                        initials: &wp.initials,
                        scale,
                        death: wp.kind.is_death(),
                        label,
                        label_background: true,
                    },
                );
            }
        });
    }

    // The camera entity at the centre: arrow, dot or crosshair.
    let main_as = settings.radar_main_entity.min(2);
    let player_color = settings.radar_players_color & 0x00FF_FFFF;
    let yaw_rad = track.yaw.to_radians();
    let dir = if settings.minimap_north_locked {
        [-yaw_rad.sin(), yaw_rad.cos()]
    } else {
        [0.0, -1.0]
    };
    let show_crosshair = main_as == 0 && !settings.minimap_north_locked;
    let show_dot = main_as == 1 && !settings.minimap_north_locked;
    let show_arrow = settings.minimap_north_locked || main_as == 2;
    if show_crosshair {
        let arms = [
            [center[0] + 1.0, center[1] - 1.0, 2.0, 2.0],
            [center[0] - 3.0, center[1] - 1.0, 2.0, 2.0],
            [center[0] - 1.0, center[1] - 3.0, 2.0, 2.0],
            [center[0] - 1.0, center[1] + 1.0, 2.0, 2.0],
        ];
        for arm in arms {
            draw.fill(
                [arm[0] - 0.5, arm[1] - 0.5, arm[2] + 1.0, arm[3] + 1.0],
                0xCC00_0000,
            );
        }
        for arm in arms {
            draw.fill(arm, 0xFF00_0000 | player_color);
        }
    }
    if show_dot {
        let size = settings.radar_main_dot_size.clamp(1, 4);
        let (src, px) = match size {
            1 => (crate::embedded_sheets::MARKER_DOT_9, 3.4f32),
            2 => (crate::embedded_sheets::MARKER_DOT_11, 4.2f32),
            3 => (crate::embedded_sheets::MARKER_DOT_15, 5.6f32),
            _ => (crate::embedded_sheets::MARKER_DOT_21, 7.2f32),
        };
        draw.sprite(
            crate::render::texture::MARKERS_TEXTURE_ID,
            src,
            [center[0] - px / 2.0, center[1] - px / 2.0, px, px],
            Some(0xFF00_0000 | player_color),
        );
    }
    if show_arrow {
        let arrow_scale = settings.minimap_arrow_scale.clamp(0.25, 4.0);
        let arrow_rgb = arrow_color(settings.minimap_arrow_color);
        let arrow_opacity = settings.minimap_arrow_opacity.clamp(0.1, 1.0);
        let shadow_scale = 1.0 - arrow_opacity;
        let shadow_rgb = [
            (arrow_rgb[0] as f32 * shadow_scale).round() as u32,
            (arrow_rgb[1] as f32 * shadow_scale).round() as u32,
            (arrow_rgb[2] as f32 * shadow_scale).round() as u32,
        ];
        let shadow_color = |a: f32| -> u32 {
            (((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24)
                | (shadow_rgb[0] << 16)
                | (shadow_rgb[1] << 8)
                | shadow_rgb[2]
        };
        let arrow_color = (((arrow_opacity * 255.0).round() as u32) << 24)
            | ((arrow_rgb[0] as u32) << 16)
            | ((arrow_rgb[1] as u32) << 8)
            | arrow_rgb[2] as u32;
        let arrow_size = arrow_scale * 0.5;
        let o2 = arrow_opacity * arrow_opacity;
        nav_arrow(
            draw,
            [center[0], center[1] - 1.0],
            dir,
            arrow_size,
            shadow_color(o2 * 0.3),
        );
        nav_arrow(
            draw,
            [center[0], center[1] + 1.0],
            dir,
            arrow_size,
            shadow_color(o2 * 0.5),
        );
        nav_arrow(draw, center, dir, arrow_size, arrow_color);
    }

    // Compass letters inside the minimap when configured to render over everything.
    if settings.minimap_compass_over_everything && !compass_on_edge {
        draw_compass(draw, center, radius, circle, theta, settings);
    }

    if clipped {
        let _ = draw.pop_clip();
    }

    // Edge compass letters (`location == 2`) must be drawn outside the clip rect so they aren't cut off.
    if compass_on_edge {
        draw_compass(draw, center, radius, circle, theta, settings);
    }

    // Info lines: below in the top half, above (bottom-up so the first line stays anchored
    // closest to the minimap) in the bottom half.
    let lines = &st.minimap_info_lines;
    if !lines.is_empty() {
        let line_height = 10.0;
        let under = y + size / 2.0 < sh / 2.0;
        let frame_pad = if frame_style == 3 {
            2.0
        } else if frame_style == 2 {
            3.0
        } else {
            6.0
        };
        let compass_pad = if compass_on_edge {
            5.0 * settings.minimap_compass_scale.clamp(0.5, 2.0)
        } else {
            0.0
        };
        let bg_alpha = (settings.minimap_info_bg_opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        let bg = (bg_alpha << 24) | (settings.minimap_info_bg_color & 0x00FF_FFFF);
        let draw_line = |draw: &mut dyn DrawContext, line: &str, ty: f32| {
            let width = draw.text_width(line);
            let raw_lx = match settings.minimap_info_alignment {
                1 => x + 6.0,
                2 => x + size - 6.0 - width,
                _ => x + (size - width) / 2.0,
            };
            let lx = raw_lx.clamp(1.0, (sw - width - 1.0).max(1.0));
            if ty >= 0.0 && ty + 9.0 <= sh {
                if bg_alpha > 0 {
                    draw.fill([lx - 1.0, ty - 1.0, width + 2.0, 10.0], bg);
                }
                draw.text(line, [lx, ty], 0xFFFF_FFFF, true);
            }
        };
        let split_wide_coords =
            |draw: &mut dyn DrawContext, line: &str| -> Option<(String, String)> {
                if draw.text_width(line) <= size - 4.0 {
                    return None;
                }
                let parts: Vec<&str> = line.split(", ").collect();
                if parts.len() == 3 {
                    Some((format!("{}, {}", parts[0], parts[2]), parts[1].to_owned()))
                } else {
                    None
                }
            };
        if under {
            let mut ty = y + size + frame_pad + compass_pad;
            for (idx, line) in lines.iter().enumerate() {
                if idx == 0
                    && settings.minimap_coords
                    && let Some((a, b)) = split_wide_coords(draw, line)
                {
                    draw_line(draw, &a, ty);
                    ty += line_height;
                    draw_line(draw, &b, ty);
                } else {
                    draw_line(draw, line, ty);
                }
                ty += line_height;
            }
        } else {
            let mut ty = y - frame_pad - compass_pad - 9.0;
            for (idx, line) in lines.iter().enumerate() {
                if idx == 0
                    && settings.minimap_coords
                    && let Some((a, b)) = split_wide_coords(draw, line)
                {
                    draw_line(draw, &b, ty);
                    ty -= line_height;
                    draw_line(draw, &a, ty);
                } else {
                    draw_line(draw, line, ty);
                }
                ty -= line_height;
            }
        }
    }
}

/// Draw a rectangular border outside `[x, y, size, size]` expanded by `pad` with line thickness `thick`.
fn draw_border(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    size: f32,
    pad: f32,
    thick: f32,
    argb: u32,
) {
    let outer = size + pad * 2.0;
    let inner_h = (outer - thick * 2.0).max(0.0);
    draw.fill([x - pad, y - pad, outer, thick], argb);
    draw.fill([x - pad, y + size + pad - thick, outer, thick], argb);
    draw.fill([x - pad, y - pad + thick, thick, inner_h], argb);
    draw.fill(
        [x + size + pad - thick, y - pad + thick, thick, inner_h],
        argb,
    );
}

/// Square minimap frame drawn directly with filled borders.
fn draw_square_frame(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    size: f32,
    style: u32,
    color: u32,
) {
    match style {
        0 => {
            draw_border(draw, x, y, size, 4.0, 1.0, 0xFF08_0808);
            draw_border(draw, x, y, size, 3.0, 1.0, 0xFF9A_9EA6);
            draw_border(draw, x, y, size, 2.0, 1.0, 0xFF5B_6069);
            draw_border(draw, x, y, size, 1.0, 1.0, 0xFF14_161A);
        }
        1 => {
            let c = 0xB900_0000 | (color & 0x00FF_FFFF);
            draw_border(draw, x, y, size, 4.0, 4.0, c);
        }
        _ => {
            let c = 0xA000_0000 | (color & 0x00FF_FFFF);
            draw_border(draw, x, y, size, 1.0, 1.0, c);
        }
    }
}

#[allow(clippy::needless_update)]
fn fill_circle(draw: &mut dyn DrawContext, cx: f32, cy: f32, radius: f32, argb: u32) {
    const SEGMENTS: usize = 64;
    let center = GuiVertex {
        pos: [cx, cy],
        argb,
        ..Default::default()
    };
    let mut tris = [[GuiVertex::default(); 3]; SEGMENTS];
    for (i, tri) in tris.iter_mut().enumerate() {
        let a0 = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        *tri = [
            center,
            GuiVertex {
                pos: [cx + a0.cos() * radius, cy + a0.sin() * radius],
                argb,
                ..Default::default()
            },
            GuiVertex {
                pos: [cx + a1.cos() * radius, cy + a1.sin() * radius],
                argb,
                ..Default::default()
            },
        ];
    }
    draw.triangles(&tris);
}

#[allow(clippy::needless_update)]
fn ring(draw: &mut dyn DrawContext, cx: f32, cy: f32, r0: f32, r1: f32, argb: u32) {
    let segments = ((r1 * 1.15).ceil() as usize).clamp(48, 128);
    thread_local! {
        static RING_TRIS: std::cell::RefCell<Vec<[GuiVertex; 3]>> =
            std::cell::RefCell::new(Vec::with_capacity(256));
    }
    RING_TRIS.with(|cell| {
        let mut tris = cell.borrow_mut();
        tris.clear();
        for i in 0..segments {
            let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU;
            let (s0, c0) = (a0.sin(), a0.cos());
            let (s1, c1) = (a1.sin(), a1.cos());
            let p = |r: f32, s: f32, c: f32| GuiVertex {
                pos: [cx + s * r, cy + c * r],
                argb,
                ..Default::default()
            };
            tris.push([p(r0, s0, c0), p(r1, s0, c0), p(r1, s1, c1)]);
            tris.push([p(r0, s0, c0), p(r1, s1, c1), p(r0, s1, c1)]);
        }
        draw.triangles(&tris);
    });
}

fn draw_circle_frame(
    draw: &mut dyn DrawContext,
    cx: f32,
    cy: f32,
    radius: f32,
    style: u32,
    color: u32,
) {
    match style {
        0 => {
            // Beveled default frame: inner dark, mid grey, light grey, outer black.
            ring(draw, cx, cy, radius, radius + 1.0, 0xFF10_1010);
            ring(draw, cx, cy, radius + 1.0, radius + 2.0, 0xFF5D_5D5D);
            ring(draw, cx, cy, radius + 2.0, radius + 3.0, 0xFF93_9393);
            ring(draw, cx, cy, radius + 3.0, radius + 4.0, 0xFF00_0000);
        }
        1 => {
            let c = 0xB3_000000 | (color & 0x00FF_FFFF);
            ring(draw, cx, cy, radius, radius + 4.0, c);
        }
        _ => {
            let c = 0x80_000000 | (color & 0x00FF_FFFF);
            ring(draw, cx, cy, radius, radius + 1.0, c);
        }
    }
}

fn draw_compass(
    draw: &mut dyn DrawContext,
    center: [f32; 2],
    radius: f32,
    circle: bool,
    theta: f64,
    settings: &Settings,
) {
    let location = settings.minimap_compass_location.min(2);
    if location == 0 {
        return;
    }
    let (cos, sin) = (theta.cos() as f32, theta.sin() as f32);
    let dirs = [
        ("N", -sin, -cos),
        ("E", cos, -sin),
        ("S", sin, cos),
        ("W", -cos, sin),
    ];
    let scale = settings.minimap_compass_scale.clamp(0.5, 2.0);
    let inset = if location == 1 {
        7.0 * scale
    } else {
        -2.0 * scale
    };
    let edge_r = (radius - inset).max(0.0);
    let shadow_default = settings.minimap_compass_shadow_color & 0x00FF_FFFF;
    let shadow_north = settings.minimap_compass_north_shadow_color & 0x00FF_FFFF;
    for (letter, vx, vy) in dirs {
        let pos = if circle {
            [center[0] + vx * edge_r, center[1] + vy * edge_r]
        } else {
            let max = vx.abs().max(vy.abs()).max(0.001);
            let t = edge_r / max;
            [center[0] + vx * t, center[1] + vy * t]
        };
        let rgb = if letter == "N" {
            shadow_north
        } else {
            shadow_default
        };
        if location == 1 {
            let box_size = 9.0 * scale;
            draw.fill(
                [
                    pos[0] - box_size / 2.0,
                    pos[1] - box_size / 2.0,
                    box_size,
                    box_size,
                ],
                0x9000_0000 | rgb,
            );
        }
        let w = draw.text_width(letter) * scale;
        let lx = pos[0] - w / 2.0;
        let ly = pos[1] - 4.0 * scale;
        draw.text_scaled(
            letter,
            [lx + scale, ly + scale],
            0xFF00_0000 | rgb,
            false,
            scale,
        );
        draw.text_scaled(letter, [lx, ly], 0xFFFF_FFFF, false, scale);
    }
}

pub fn build_info_lines(
    host: &dyn ClientHost,
    settings: &Settings,
    track: crate::capture::PlayerTrack,
    st: &AtlasState,
) -> Vec<String> {
    let mut lines = Vec::new();
    let bx = track.pos[0].floor() as i32;
    let by = track.pos[1].floor() as i32;
    let bz = track.pos[2].floor() as i32;
    if settings.minimap_coords {
        lines.push(format!("{bx}, {by}, {bz}"));
    }
    let level = host.level(host.dimension());
    if settings.minimap_biome
        && let Some(level) = level
        && let Some(biome) = level.client_biome(host, [bx, by, bz])
    {
        lines.push(crate::i18n::biome_name(host, &biome));
    }
    if settings.minimap_light_level
        && let Some(level) = level
    {
        let block = level
            .brightness(host, LightLayer::Block, [bx, by, bz])
            .unwrap_or(0);
        let sky = level
            .brightness(host, LightLayer::Sky, [bx, by, bz])
            .unwrap_or(0);
        lines.push(format!("BL: {block} SL: {sky}"));
    }
    if settings.minimap_clock
        && let Some(clock) = host.clock()
    {
        let day = clock.day_time.rem_euclid(24000) as f64;
        let hours = (day / 1000.0 + 6.0).rem_euclid(24.0);
        let h = hours.floor() as i32;
        let m = ((hours - hours.floor()) * 60.0).floor() as i32;
        lines.push(format!("{h:02}:{m:02}"));
    }
    if st.layer != crate::model::selection::SURFACE_LAYER {
        if st.layer == crate::model::selection::FULL_CAVE_LAYER {
            lines.push(crate::i18n::tr(
                host,
                "wayfinder.ui.cave_full",
                "Cave: Full",
            ));
        } else {
            let cave = crate::i18n::tr(host, "wayfinder.ui.cave", "Cave");
            lines.push(format!("{cave}: Y={}", st.layer));
        }
    }
    if settings.minimap_angles {
        let wrap = |a: f32| -> f32 {
            let mut v = a % 360.0;
            if v >= 180.0 {
                v -= 360.0;
            } else if v < -180.0 {
                v += 360.0;
            }
            v
        };
        lines.push(format!("{:.1} / {:.1}", wrap(track.yaw), wrap(track.pitch)));
    }
    if st.settings.minimap_enabled
        && settings.waypoints_enabled
        && settings.minimap_waypoints
        && settings.waypoint_distance_label
        && let Some((wp, distance)) = nearest_waypoint(st, track.pos[0], track.pos[2])
    {
        lines.push(format!(
            "{} {}",
            wp.label(),
            crate::i18n::format_distance(
                distance,
                settings.waypoint_convert_km_at,
                settings.waypoint_distance_precision,
            )
        ));
    }
    lines
}

fn nearest_waypoint(st: &AtlasState, x: f64, z: f64) -> Option<(&Waypoint, f32)> {
    let mut best: Option<(&Waypoint, f32)> = None;
    for wp in st.waypoints_for_render_iter() {
        if wp.disabled || wp.visibility != crate::model::waypoint::WaypointVisibility::Global {
            continue;
        }
        let dx = (wp.x as f64 + 0.5) - x;
        let dz = (wp.z as f64 + 0.5) - z;
        let dist = (dx * dx + dz * dz).sqrt() as f32;
        if best.as_ref().map(|b| dist < b.1).unwrap_or(true) {
            best = Some((wp, dist));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_mask_clears_corners_keeps_centre() {
        let size = 32u32;
        let mut rgba = vec![255u8; (size * size * 4) as usize];
        // Set alpha to 255 everywhere first.
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        apply_circle_mask(&mut rgba, size);
        let alpha_at = |x: u32, y: u32| rgba[((y * size + x) * 4 + 3) as usize];
        assert_eq!(alpha_at(0, 0), 0);
        assert_eq!(alpha_at(31, 31), 0);
        assert_eq!(alpha_at(16, 16), 255);
        assert!(alpha_at(1, 16) > 0);
    }

    #[test]
    fn circle_mask_empty_buffer_does_not_panic() {
        let mut empty = Vec::new();
        apply_circle_mask(&mut empty, 16);
    }

    #[test]
    fn clamp_to_minimap_keeps_inside_and_projects_edge() {
        let center = [50.0, 50.0];
        let radius = 40.0;
        let (pt, clamped) = clamp_to_minimap([60.0, 40.0], center, radius, false);
        assert!(!clamped);
        assert_eq!(pt, [60.0, 40.0]);

        let (sq, sq_clamped) = clamp_to_minimap([150.0, 50.0], center, radius, false);
        assert!(sq_clamped);
        assert!((sq[0] - 85.5).abs() < 1e-3 && (sq[1] - 50.0).abs() < 1e-3);

        let (ci, ci_clamped) = clamp_to_minimap([150.0, 150.0], center, radius, true);
        assert!(ci_clamped);
        let dist = (ci[0] - center[0]).hypot(ci[1] - center[1]);
        assert!((dist - 35.5).abs() < 1e-3, "dist={dist}");
    }

    #[test]
    fn nearest_waypoint_keeps_global_and_uses_block_center() {
        let mut st = AtlasState::new();
        let mut wp = Waypoint::new("Far", 1000, 64, 0, 0x00FF_0000);
        wp.visibility = crate::model::waypoint::WaypointVisibility::Global;
        st.waypoint_file.current_set().waypoints.push(wp);
        let (found, dist) = nearest_waypoint(&st, 0.5, 0.5).expect("global wp must not be culled");
        assert_eq!(found.name, "Far");
        assert!((dist - 1000.0).abs() < 1e-3, "dist={dist}");
    }
}
