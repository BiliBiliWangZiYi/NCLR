//! Waypoint markers drawn over the 3D world HUD: projected icons with names and distances, and
//! edge arrows for waypoints outside the view.

use mod_api::ClientHost;

use crate::model::waypoint::Waypoint;
use crate::settings::Settings;
use crate::state::AtlasState;
use crate::ui::{arrow, marker};

pub fn draw_world_waypoints(
    host: &dyn ClientHost,
    draw: &mut dyn mod_api::DrawContext,
    st: &AtlasState,
) {
    let settings = &st.settings;
    if !settings.waypoints_enabled || !settings.world_waypoints || !host.playing() {
        return;
    }
    if host.hud_mode() != mod_api::HudMode::AllVisible {
        return;
    }
    if host.mod_screen() == Some(crate::ui::MOD_SCREEN_ID) || host.current_screen().is_some() {
        return;
    }
    if super::minimap::hidden_by_f3(host, settings, st.minimap_enlarged) {
        return;
    }
    let Some((track, _partial)) = st.capture.interpolated_player(host) else {
        return;
    };
    let [sw, sh] = draw.size();
    let camera = host.camera();
    let fov = camera
        .as_ref()
        .map(|c| c.fov_degrees.clamp(20.0, 140.0))
        .unwrap_or(70.0);
    let edge_view = camera
        .as_ref()
        .map(|c| EdgeView {
            yaw: c.yaw,
            pitch: c.pitch,
            eye: [
                c.position[0],
                c.position[1] + c.eye_height as f64,
                c.position[2],
            ],
        })
        .unwrap_or(EdgeView {
            yaw: track.yaw,
            pitch: track.pitch,
            eye: [track.pos[0], track.pos[1] + 1.62, track.pos[2]],
        });

    let v_tan = (fov * 0.5).to_radians().tan().max(0.01);
    let aspect = (sw / sh.max(1.0)).max(0.1);
    let look_tan = if settings.waypoint_look_at_angle <= 0.0 {
        f32::INFINITY
    } else {
        settings.waypoint_look_at_angle.to_radians().tan().max(0.01)
    };
    let look_x = look_tan / (v_tan * aspect);
    let look_y = look_tan / v_tan;

    if st.scaled_waypoints_iter().next().is_none() {
        return;
    }

    type MarkerEntry<'a> = (f64, f64, &'a Waypoint, Option<&'static str>, f64, f64);
    let mut entries: Vec<MarkerEntry<'_>> = Vec::new();
    for (wx, wz, wp, cross_tag) in st.scaled_waypoints_iter() {
        let wy = if wp.y_included {
            wp.y as f64 + 0.5
        } else {
            edge_view.eye[1]
        };
        let dx = wx - track.pos[0];
        let dy = if wp.y_included {
            wy - track.pos[1]
        } else {
            0.0
        };
        let dz = wz - track.pos[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if !dist.is_finite() {
            continue;
        }
        entries.push((wx, wz, wp, cross_tag, wy, dist));
    }
    // Draw far-to-near so closer waypoints cleanly overlap distant ones.
    entries.sort_by(|a, b| b.5.total_cmp(&a.5));

    thread_local! {
        static OCCUPIED_WP_LABELS: std::cell::RefCell<Vec<[f32; 4]>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    OCCUPIED_WP_LABELS.with(|cell| {
        let mut occupied_wp_labels = cell.borrow_mut();
        occupied_wp_labels.clear();
        for (wx, wz, wp, cross_tag, wy, dist) in entries {
            // Perspective depth scaling: clamp effective depth when `waypoint_world_clamp_depth` is on
            // so distant waypoints remain readable without blowing up up close.
            let eff_dist = if settings.waypoint_world_clamp_depth {
                dist.clamp(6.0, 96.0)
            } else {
                dist.max(1.0)
            };
            let scale = (settings.waypoint_world_scale as f64 * (12.0 / (eff_dist + 9.0)))
                .clamp(0.45, 2.2) as f32;
            let disabled_fade = if wp.disabled { 0.45 } else { 1.0 };
            let alpha = (settings.waypoint_opacity_in_world.clamp(0.0, 1.0) * disabled_fade * 255.0)
                .round() as u32;
            let projected = host.project([wx, wy, wz]);
            match projected {
                Some(ndc)
                    if ndc[0].is_finite()
                        && ndc[1].is_finite()
                        && (-1.0..=1.0).contains(&ndc[0])
                        && (-1.0..=1.0).contains(&ndc[1]) =>
                {
                    let px = (ndc[0] + 1.0) * 0.5 * sw;
                    let py = (1.0 - ndc[1]) * 0.5 * sh;
                    if !(px.is_finite() && py.is_finite()) {
                        continue;
                    }
                    let looking_at = ndc[0].abs() <= look_x && ndc[1].abs() <= look_y;
                    let show_label = looking_at || dist <= 20.0 || wp.kind.is_death();
                    marker(
                        draw,
                        [px, py],
                        crate::ui::MarkerStyle {
                            color: (alpha << 24) | (wp.color & 0x00FF_FFFF),
                            initials: &wp.initials,
                            scale,
                            death: wp.kind.is_death(),
                            label: None,
                            label_background: false,
                        },
                    );
                    if show_label && let Some(label) = build_label(wp, dist, settings, cross_tag) {
                        let lscale = scale * 0.8;
                        let lw = draw.text_width(&label) * lscale;
                        let lh = 10.0 * lscale + 1.0;
                        let lx = px - lw / 2.0;
                        let ly = py + 8.0 * scale;
                        let label_rect = [lx - 2.0, ly - 1.0, lw + 4.0, lh];
                        let collides = occupied_wp_labels.iter().any(|r| {
                            r[0] < label_rect[0] + label_rect[2]
                                && label_rect[0] < r[0] + r[2]
                                && r[1] < label_rect[1] + label_rect[3]
                                && label_rect[1] < r[1] + r[3]
                        });
                        if !collides {
                            draw_label(draw, &label, [px, py + 8.0 * scale], scale * 0.8, alpha);
                            occupied_wp_labels.push(label_rect);
                        }
                    }
                }
                _ => {
                    if settings.waypoint_world_edge_arrows {
                        let label = build_label(wp, dist, settings, cross_tag);
                        draw_edge_marker(
                            draw,
                            [wx, wy, wz],
                            &edge_view,
                            [sw, sh],
                            EdgeMarkerStyle {
                                wp,
                                scale,
                                label: label.as_deref(),
                                alpha,
                            },
                        );
                    }
                }
            }
        }
    });
}

fn build_label(
    wp: &Waypoint,
    dist: f64,
    settings: &Settings,
    cross_tag: Option<&str>,
) -> Option<String> {
    let base_name = if settings.waypoint_name_label && !wp.name.is_empty() {
        wp.name.as_str()
    } else {
        ""
    };
    let name = match (cross_tag, base_name.is_empty()) {
        (Some(tag), false) => format!("{tag} {base_name}"),
        (Some(tag), true) => tag.to_owned(),
        (None, false) => base_name.to_owned(),
        (None, true) => String::new(),
    };
    let distance = if settings.waypoint_distance_label {
        crate::i18n::format_distance(
            dist as f32,
            settings.waypoint_convert_km_at,
            settings.waypoint_distance_precision,
        )
    } else {
        String::new()
    };
    match (name.is_empty(), distance.is_empty()) {
        (true, true) => None,
        (false, true) => Some(name),
        (true, false) => Some(distance),
        (false, false) => Some(format!("{name} {distance}")),
    }
}

struct EdgeView {
    yaw: f32,
    pitch: f32,
    eye: [f64; 3],
}

fn draw_label(
    draw: &mut dyn mod_api::DrawContext,
    label: &str,
    at: [f32; 2],
    scale: f32,
    alpha: u32,
) {
    let width = draw.text_width(label) * scale;
    let x = at[0] - width / 2.0;
    let bg_alpha = (alpha * 0x88 / 255) << 24;
    let text_color = (alpha << 24) | 0x00FF_FFFF;
    draw.fill(
        [x - 2.0, at[1] - 1.0, width + 4.0, 10.0 * scale + 1.0],
        bg_alpha,
    );
    draw.text_scaled(label, [x, at[1]], text_color, true, scale);
}

/// Clamp a world-space target's camera-space direction to the screen-edge rectangle.
/// Returns `(edge_pos, unit_screen_dir)`.
fn edge_marker_pos(
    target: [f64; 3],
    view: &EdgeView,
    screen: [f32; 2],
    margin: f32,
) -> ([f32; 2], [f32; 2]) {
    let d = [
        target[0] - view.eye[0],
        target[1] - view.eye[1],
        target[2] - view.eye[2],
    ];
    let yaw = (view.yaw as f64).to_radians();
    let pitch = (view.pitch as f64).to_radians();
    let (syaw, cyaw) = (yaw.sin(), yaw.cos());
    let (spitch, cpitch) = (pitch.sin(), pitch.cos());
    // Minecraft: yaw 0 faces +Z, yaw 90 faces -X; positive pitch looks down.
    let forward = [-syaw * cpitch, -spitch, cyaw * cpitch];
    let right = [-cyaw, 0.0, -syaw];
    let up = [
        right[1] * forward[2] - right[2] * forward[1],
        right[2] * forward[0] - right[0] * forward[2],
        right[0] * forward[1] - right[1] * forward[0],
    ];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut vx = dot(d, right) as f32;
    let mut vy = -dot(d, up) as f32;
    let len = vx.hypot(vy);
    if len < 1e-4 {
        // Directly ahead or behind on the camera axis: default to bottom/top edge.
        vx = 0.0;
        vy = if dot(d, forward) < 0.0 { 1.0 } else { -1.0 };
    } else {
        vx /= len;
        vy /= len;
    }
    let center = [screen[0] * 0.5, screen[1] * 0.5];
    let half_w = (center[0] - margin).max(1.0);
    let half_h = (center[1] - margin).max(1.0);
    let tx = if vx.abs() > 1e-4 {
        half_w / vx.abs()
    } else {
        f32::INFINITY
    };
    let ty = if vy.abs() > 1e-4 {
        half_h / vy.abs()
    } else {
        f32::INFINITY
    };
    let t = tx.min(ty);
    ([center[0] + vx * t, center[1] + vy * t], [vx, vy])
}

const EDGE_MARGIN: f32 = 22.0;

struct EdgeMarkerStyle<'a> {
    wp: &'a Waypoint,
    scale: f32,
    label: Option<&'a str>,
    alpha: u32,
}

fn draw_edge_marker(
    draw: &mut dyn mod_api::DrawContext,
    target: [f64; 3],
    view: &EdgeView,
    screen: [f32; 2],
    style: EdgeMarkerStyle<'_>,
) {
    let EdgeMarkerStyle {
        wp,
        scale,
        label,
        alpha,
    } = style;
    let ([px, py], dir) = edge_marker_pos(target, view, screen, EDGE_MARGIN);
    let mscale = scale * 0.85;
    let half = 4.5 * mscale;
    let arrow_pos = [px + dir[0] * (half + 3.5), py + dir[1] * (half + 3.5)];
    let color = (alpha << 24) | (wp.color & 0x00FF_FFFF);
    let outline = alpha << 24;
    arrow(draw, arrow_pos, dir, 7.0, outline);
    arrow(draw, arrow_pos, dir, 5.5, color);
    marker(
        draw,
        [px, py],
        crate::ui::MarkerStyle {
            color,
            initials: &wp.initials,
            scale: mscale,
            death: wp.kind.is_death(),
            label: None,
            label_background: false,
        },
    );
    if let Some(label) = label {
        let lscale = scale * 0.75;
        let lw = draw.text_width(label) * lscale;
        let lh = 10.0 * lscale + 1.0;
        let lx = px.clamp(
            4.0 + lw * 0.5,
            (screen[0] - 4.0 - lw * 0.5).max(4.0 + lw * 0.5),
        );
        let mut ly = py + half + 4.0;
        if ly + lh > screen[1] - 4.0 {
            ly = (py - half - lh - 2.0).max(4.0);
        }
        draw_label(draw, label, [lx, ly], lscale, alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_yaw_matches_minecraft_convention() {
        let yaw_for = |dx: f64, dz: f64| (-dx).atan2(dz).to_degrees() as f32;
        // North is -z: yaw ±180. East is +x: yaw -90. South +z: yaw 0.
        assert!((yaw_for(0.0, -1.0).abs() - 180.0).abs() < 1e-3);
        assert!((yaw_for(1.0, 0.0) + 90.0).abs() < 1e-3);
        assert!(yaw_for(0.0, 1.0).abs() < 1e-3);
    }

    #[test]
    fn edge_marker_places_east_on_right_when_facing_north() {
        let view = EdgeView {
            yaw: 180.0,
            pitch: 0.0,
            eye: [0.0, 64.0, 0.0],
        };
        let screen = [400.0, 200.0];
        let (east, dir_east) = edge_marker_pos([50.0, 64.0, 0.0], &view, screen, 20.0);
        assert!(
            east[0] > 350.0,
            "east should be on the right edge, got {east:?}"
        );
        assert!(
            dir_east[0] > 0.9,
            "east direction should point right, got {dir_east:?}"
        );
        let (west, _) = edge_marker_pos([-50.0, 64.0, 0.0], &view, screen, 20.0);
        assert!(
            west[0] < 50.0,
            "west should be on the left edge, got {west:?}"
        );
        // On a 16:9 screen, a diagonal target reaches the wide horizontal edge instead of a circle.
        let (diag, _) = edge_marker_pos([50.0, 64.0, -50.0], &view, screen, 20.0);
        assert!(
            (diag[0] - (400.0 - 20.0)).abs() < 1.0 || (diag[0] - 20.0).abs() < 1.0,
            "diagonal marker should clamp to a vertical screen edge, got {diag:?}"
        );
    }

    #[test]
    fn edge_marker_uses_pitch_for_vertical_placement() {
        let view = EdgeView {
            yaw: 180.0,
            pitch: 0.0,
            eye: [0.0, 64.0, 0.0],
        };
        let screen = [400.0, 200.0];
        let (above, dir) = edge_marker_pos([0.0, 90.0, 0.1], &view, screen, 20.0);
        assert!(
            above[1] < 20.0 + 1.0,
            "high target should clamp to the top edge, got {above:?}"
        );
        assert!(dir[1] < -0.9, "high target should point up, got {dir:?}");
        let (below, dir_b) = edge_marker_pos([0.0, 40.0, 0.1], &view, screen, 20.0);
        assert!(
            below[1] > screen[1] - 21.0,
            "low target should clamp to the bottom edge, got {below:?}"
        );
        assert!(
            dir_b[1] > 0.9,
            "low target should point down, got {dir_b:?}"
        );
    }
}
