//! The full-screen world map screen: view transform, markers, buttons, context menu and input.

mod input;
mod layout;
mod popups;
mod side_panel;

pub use input::{
    char_typed, key_pressed, mouse_dragged, mouse_pressed, mouse_released, mouse_scrolled,
};

use mod_api::{ClientHost, DrawContext};

use crate::i18n::biome_name;
use crate::identity;
use crate::model::coords;
use crate::model::selection::{FULL_CAVE_LAYER, SURFACE_LAYER};
use crate::model::waypoint::Waypoint;
use crate::render::compose::{self, world_to_view};
use crate::state::AtlasState;
use crate::ui::{
    draw_button, draw_hud_pill, hit, icon_button, key_short_name, marker, nav_arrow, translate,
};

use layout::{MapBtn, button_count, button_layout_at, compass_rect};

fn draw_text_pill_centered(draw: &mut dyn DrawContext, text: &str, cx: f32, y: f32) -> [f32; 4] {
    let w = draw.text_width(text);
    let rect = [cx - w / 2.0 - 4.0, y - 2.0, w + 8.0, 12.0];
    draw_hud_pill(draw, rect);
    draw.text(text, [cx - w / 2.0, y], 0xFFFF_FFFF, true);
    rect
}

fn hover_height(host: &dyn ClientHost, st: &AtlasState, bx: i32, bz: i32) -> Option<i32> {
    let layer = st.active_map_layer(host);
    let (key, slot, _) = coords::block_in_region(coords::cave_layer_key(layer), bx, bz);
    let region = st.active_map_store().region(&key)?;
    let tile = region.tile(slot)?;
    let cell = tile.get(bx.rem_euclid(16) as usize, bz.rem_euclid(16) as usize);
    (!cell.unknown()).then_some(cell.height as i32)
}

fn hover_biome<'a>(host: &dyn ClientHost, st: &'a AtlasState, bx: i32, bz: i32) -> Option<&'a str> {
    let layer = st.active_map_layer(host);
    let (key, slot, _) = coords::block_in_region(coords::cave_layer_key(layer), bx, bz);
    let region = st.active_map_store().region(&key)?;
    let tile = region.tile(slot)?;
    let cell = tile.get(bx.rem_euclid(16) as usize, bz.rem_euclid(16) as usize);
    if cell.unknown() {
        return None;
    }
    region
        .biome_palette()
        .get(cell.biome as usize)
        .map(String::as_str)
        .filter(|b| !b.is_empty())
}

pub fn draw(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &mut AtlasState,
    mouse: [f32; 2],
) {
    let [sw, sh] = draw.size();
    draw.fill([0.0, 0.0, sw, sh], 0xFF07_0707);
    if st.settings.map_item_only && !st.has_map_item(host) {
        crate::ui::text_centered(
            draw,
            &translate(
                host,
                "wayfinder.ui.map_item_required",
                "A map item is required",
            ),
            sw / 2.0,
            sh / 2.0 - 4.0,
            0xFFFF_FFFF,
            true,
        );
        return;
    }

    let opts = st.map_options(sw as u32, sh as u32);
    draw_map_layers(draw, st, &opts, sw, sh);

    let live_view = st.is_viewing_live_dimension();
    let in_view =
        |pt: [f32; 2]| pt[0] >= -12.0 && pt[1] >= -12.0 && pt[0] <= sw + 12.0 && pt[1] <= sh + 12.0;

    // Recent path: 5×5 red round dots (live dimension only).
    if live_view && st.settings.footsteps {
        for point in &st.capture.footprints {
            let pt = world_to_view(&opts, point[0], point[1]);
            if in_view(pt) {
                draw.sprite(
                    crate::render::texture::UI_ICONS_TEXTURE_ID,
                    crate::embedded_sheets::ICON_FOOTPRINT,
                    [pt[0] - 2.5, pt[1] - 2.5, 5.0, 5.0],
                    Some(0xFFFF_1A1A),
                );
            }
        }
    }

    // Minimap radar entities drawn on the world map (live dimension only).
    if live_view && st.settings.map_display_minimap_radar {
        let partial = host
            .camera()
            .map(|c| c.partial_tick.clamp(0.0, 1.0))
            .unwrap_or(1.0);
        let origin_pos = st.capture.player.map(|p| p.pos).unwrap_or([0.0; 3]);
        let is_cave = st.layer != crate::model::selection::SURFACE_LAYER;
        let params = crate::render::radar::RadarDrawParams::world_map(
            origin_pos,
            partial,
            is_cave,
            st.settings.map_tracked_players,
            opts.bpp,
            st.settings.radar_names && opts.bpp <= 4.0,
        );
        crate::render::radar::draw_radar(
            host,
            draw,
            crate::render::radar::RadarInput {
                dots: &st.capture.radar,
                settings: &st.settings,
                params: &params,
            },
            |wx, wz| world_to_view(&opts, wx, wz),
            in_view,
            |_| true,
        );
    }

    let modal_open = st.map_view.map_menu_open
        || st.map_view.context_menu.is_some()
        || st.map_view.controls_open;
    let over_edge_btn = (0..button_count(st.settings.zoom_buttons)).any(|i| {
        hit(
            button_layout_at(i, sw, sh, st.settings.zoom_buttons).rect,
            mouse,
        )
    });
    let c_rect = compass_rect(sw);
    let over_compass = !modal_open && hit(c_rect, mouse);
    let over_coords_pill = st
        .map_view
        .coords_pill_rect
        .is_some_and(|r| !modal_open && hit(r, mouse));
    let in_overlay = (st.map_view.side_panel != 0
        && hit(
            layout::side_panel_rect(sh, st.map_view.cave_menu_open),
            mouse,
        ))
        || (st.map_view.cave_menu_open && hit(layout::cave_popup_layout(sh).panel, mouse))
        || (!st.pending_chat_waypoints.is_empty()
            && hit(
                crate::ui::chat_prompt_layout(sw, sh, st.screen_mode).0,
                mouse,
            ))
        || hit([32.0, 4.0, 54.0, 18.0], mouse)
        || over_edge_btn
        || over_compass
        || over_coords_pill;

    let hovered_wp = draw_waypoints(draw, st, &opts, mouse, live_view, modal_open || in_overlay);
    draw_player_arrow(host, draw, st, &opts, [sw, sh], live_view, in_view);

    let world_under = compose::view_to_world(&opts, mouse[0], mouse[1]);
    let bx = world_under[0].floor() as i32;
    let bz = world_under[1].floor() as i32;
    if !modal_open && !in_overlay && !st.map_view.cave_menu_open && opts.bpp <= 2.0 {
        draw_hover_chunk(draw, &opts, bx, bz);
    }
    draw_compass_rose(host, draw, sw, st.map_view.rotation, over_compass, mouse);
    let top_offset = draw_hud(host, draw, st, [bx, bz], [sw, sh], live_view);
    let btn_tooltip = draw_edge_buttons(host, draw, st, mouse, sw, sh, live_view, modal_open);

    if !modal_open
        && !in_overlay
        && !btn_tooltip
        && let Some((ref set_name, idx)) = hovered_wp
        && let Some(wp) = st
            .waypoint_file
            .get_set(set_name)
            .and_then(|s| s.waypoints.get(idx))
    {
        let mut lines = vec![mod_api::Text::literal(wp.label().to_owned())];
        let ys = if wp.y_included {
            wp.y.to_string()
        } else {
            "~".to_owned()
        };
        lines.push(mod_api::Text::literal(format!("{} {ys} {}", wp.x, wp.z)));
        if let Some(track) = st.capture.player {
            let dx = wp.x as f64 + 0.5 - track.pos[0];
            let dz = wp.z as f64 + 0.5 - track.pos[2];
            let dist = (dx * dx + dz * dz).sqrt() as f32;
            lines.push(mod_api::Text::literal(crate::i18n::format_distance(
                dist,
                st.settings.waypoint_convert_km_at,
                st.settings.waypoint_distance_precision,
            )));
        }
        let _ = draw.gui_tooltip(&lines, mouse);
    }

    if st.map_view.controls_open {
        popups::draw_controls_panel(host, draw, sw);
    }
    if st.map_view.cave_menu_open {
        popups::draw_cave_popup(host, draw, st, mouse, sh);
    }
    let side_interactive = side_panel::draw_side_panel(host, draw, st, mouse, sh, modal_open);
    if st.map_view.map_menu_open {
        popups::draw_maps_menu(host, draw, st, mouse, sw, sh);
    }
    if let Some(menu) = &st.map_view.context_menu {
        popups::draw_context_menu(host, draw, st, menu, mouse, sw, sh);
    }

    // Transient status/error pills positioned cleanly below the HUD banner.
    if let Some(msg) = st.waypoint_ui.visible_message() {
        let msg_y = top_offset.max(30.0) + 4.0;
        let tw = draw.text_width(msg) + 10.0;
        draw.fill([(sw - tw) * 0.5, msg_y - 2.0, tw, 12.0], 0xCC12_2B18);
        crate::ui::text_centered(draw, msg, sw / 2.0, msg_y, 0xFF90_FF9A, true);
    }
    if let Some(err) = st.active_error() {
        let ey = sh - 42.0;
        let tw = draw.text_width(err) + 10.0;
        draw.fill([(sw - tw) * 0.5, ey - 2.0, tw, 12.0], 0xCC3A_1212);
        crate::ui::text_centered(draw, err, sw / 2.0, ey, 0xFFFF_9090, true);
    }
    crate::ui::draw_chat_prompt(host, draw, st, mouse);

    let over_side_filter = st.map_view.side_panel != 0
        && hit(
            layout::side_filter_rect(layout::side_panel_rect(sh, st.map_view.cave_menu_open)),
            mouse,
        );
    let over_cave_popup =
        st.map_view.cave_menu_open && hit(layout::cave_popup_layout(sh).panel, mouse);
    let over_maps_menu = st.map_view.map_menu_open
        && hit(
            layout::maps_layout(
                sw,
                sh,
                if live_view {
                    st.dim_config.maps.len()
                } else {
                    st.viewed_dim_config.maps.len()
                },
            )
            .panel,
            mouse,
        );
    let over_chat_prompt = !st.pending_chat_waypoints.is_empty()
        && hit(
            crate::ui::chat_prompt_layout(sw, sh, st.screen_mode).0,
            mouse,
        );
    let cursor = if st.map_view.dragging.is_some() {
        mod_api::CursorShape::ResizeAll
    } else if st.map_view.slime_seed_editing
        || st.map_view.tp_cmd_editing
        || st.map_view.map_rename_editing
        || (!modal_open && over_side_filter)
    {
        mod_api::CursorShape::Ibeam
    } else if btn_tooltip
        || hovered_wp.is_some()
        || st.map_view.context_menu.is_some()
        || side_interactive
        || over_compass
        || over_coords_pill
        || over_cave_popup
        || over_maps_menu
        || over_chat_prompt
    {
        mod_api::CursorShape::PointingHand
    } else {
        mod_api::CursorShape::Arrow
    };
    draw.request_cursor(cursor);
}

fn draw_map_layers(
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    opts: &compose::ComposeOptions,
    sw: f32,
    sh: f32,
) {
    let gpu_cache = if st.is_viewing_live_dimension() {
        &st.region_gpu
    } else {
        &st.viewed_region_gpu
    };
    let layer = opts.layer;
    let draw_bpp = opts.bpp.max(1e-9);
    if st.is_viewing_live_dimension()
        && st.settings.map_far_terrain
        && st.layer == SURFACE_LAYER
        && st.far_map_ready
        && st.far_map_tex.width > 0
        && st.far_map_tex.height > 0
    {
        draw.sprite(
            crate::render::texture::FAR_MAP_TEXTURE_ID,
            [
                0.0,
                0.0,
                st.far_map_tex.width as f32,
                st.far_map_tex.height as f32,
            ],
            [0.0, 0.0, sw, sh],
            None,
        );
    }
    gpu_cache.draw_view_transformed(
        draw,
        crate::render::region_gpu::RegionDrawView {
            layer,
            center: st.map_view.center,
            bpp: draw_bpp,
            rotation_deg: st.map_view.rotation,
            view_rect: [0.0, 0.0, sw, sh],
            circle: false,
            opacity: 1.0,
        },
    );
    if st.settings.map_chunk_grid {
        crate::render::region_gpu::draw_chunk_grid_transformed(
            draw,
            st.map_view.center,
            draw_bpp,
            st.map_view.rotation,
            [0.0, 0.0, sw, sh],
            false,
        );
    }
}

fn draw_waypoints(
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    opts: &compose::ComposeOptions,
    mouse: [f32; 2],
    live_view: bool,
    suppress_hover: bool,
) -> Option<(String, usize)> {
    let hovered_wp = if live_view && !suppress_hover {
        input::waypoint_at(st, opts, mouse)
    } else {
        None
    };
    if st.settings.waypoints_enabled && st.settings.map_render_waypoints {
        let scale = st.settings.waypoint_scale;
        let zoom = 1.0 / opts.bpp.max(1e-9);
        let local_allowed = zoom >= st.settings.map_minimum_local_waypoint_zoom as f64;
        if live_view {
            for (wx, wz, wp, cross_tag) in st.scaled_waypoints_for_map_iter() {
                if (!wp.disabled || st.settings.show_disabled_waypoints)
                    && (local_allowed
                        || wp.visibility != crate::model::waypoint::WaypointVisibility::Local)
                {
                    let hot = hovered_wp.as_ref().is_some_and(|(s, idx)| {
                        cross_tag.is_none()
                            && st
                                .waypoint_file
                                .get_set(s)
                                .and_then(|set| set.waypoints.get(*idx))
                                .is_some_and(|target| std::ptr::eq(target, wp))
                    });
                    let pt = world_to_view(opts, wx, wz);
                    if pt[0] >= -16.0
                        && pt[1] >= -16.0
                        && pt[0] <= opts.width as f32 + 16.0
                        && pt[1] <= opts.height as f32 + 16.0
                    {
                        let base = wp.label();
                        let label = match (cross_tag, base.is_empty()) {
                            (Some(tag), false) => Some(format!("{tag} {base}")),
                            (Some(tag), true) => Some(tag.to_owned()),
                            (None, false) => Some(base.to_owned()),
                            (None, true) => None,
                        };
                        let col = if wp.disabled {
                            0x7300_0000 | (wp.color & 0x00FF_FFFF)
                        } else {
                            wp.color
                        };
                        marker(
                            draw,
                            pt,
                            crate::ui::MarkerStyle {
                                color: col,
                                initials: &wp.initials,
                                scale: scale * if hot { 1.3 } else { 1.0 },
                                death: wp.kind.is_death(),
                                label: label.as_deref(),
                                label_background: st.settings.waypoint_background,
                            },
                        );
                    }
                }
            }
        } else {
            let wp_file = st.active_map_waypoints();
            for set in &wp_file.sets {
                if !st.settings.waypoints_all_sets && set.name != wp_file.current_set {
                    continue;
                }
                for wp in &set.waypoints {
                    if (!wp.disabled || st.settings.show_disabled_waypoints)
                        && (local_allowed
                            || wp.visibility != crate::model::waypoint::WaypointVisibility::Local)
                    {
                        draw_waypoint(
                            draw,
                            opts,
                            wp,
                            scale,
                            false,
                            st.settings.waypoint_background,
                        );
                    }
                }
            }
        }
    }
    hovered_wp
}

fn draw_player_arrow(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    opts: &compose::ComposeOptions,
    [sw, sh]: [f32; 2],
    live_view: bool,
    in_view: impl Fn([f32; 2]) -> bool,
) {
    let Some((track, _)) = st.capture.interpolated_player(host) else {
        return;
    };
    let scale_ratio = if live_view {
        1.0
    } else {
        identity::dim_coord_scale(&st.dimension)
            / identity::dim_coord_scale(&st.viewed_dimension).max(1e-6)
    };
    let pt = world_to_view(opts, track.pos[0] * scale_ratio, track.pos[2] * scale_ratio);
    let yaw_rad = track.yaw.to_radians();
    let fx = -yaw_rad.sin();
    let fz = yaw_rad.cos();
    let theta = st.map_view.rotation.to_radians();
    let (cos, sin) = (theta.cos(), theta.sin());
    let dir = [fx * cos + fz * sin, -fx * sin + fz * cos];
    let arrow_idx = if st.settings.map_arrow_color == 0 {
        st.settings.minimap_arrow_color
    } else {
        st.settings.map_arrow_color - 1
    };
    let rgb = crate::render::minimap::arrow_color(arrow_idx);
    let alpha = if live_view { 0xFF00_0000 } else { 0x9900_0000 };
    let color = alpha | ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32;
    if in_view(pt) {
        nav_arrow(draw, [pt[0], pt[1] - 2.0], dir, 1.1, 0x6600_0000);
        nav_arrow(draw, [pt[0], pt[1] + 2.0], dir, 1.1, 0xE600_0000);
        nav_arrow(draw, pt, dir, 1.1, color);
    } else {
        let margin = 28.0f32;
        let cx = sw * 0.5;
        let cy = sh * 0.5;
        let vx = pt[0] - cx;
        let vy = pt[1] - cy;
        let max_x = (cx - margin).max(1.0);
        let max_y = (cy - margin).max(1.0);
        let sx = if vx.abs() > 1e-3 {
            max_x / vx.abs()
        } else {
            f32::INFINITY
        };
        let sy = if vy.abs() > 1e-3 {
            max_y / vy.abs()
        } else {
            f32::INFINITY
        };
        let s = sx.min(sy).min(1.0);
        let edge_pt = [cx + vx * s, cy + vy * s];
        let len = vx.hypot(vy).max(1e-3);
        let edge_dir = [vx / len, vy / len];
        nav_arrow(draw, edge_pt, edge_dir, 0.9, 0x8000_0000);
        nav_arrow(draw, edge_pt, edge_dir, 0.78, color);
    }
}

#[allow(clippy::needless_update)]
fn draw_hover_chunk(draw: &mut dyn DrawContext, opts: &compose::ComposeOptions, bx: i32, bz: i32) {
    let hcx = bx.div_euclid(16) * 16;
    let hcz = bz.div_euclid(16) * 16;
    let corners = [
        world_to_view(opts, hcx as f64, hcz as f64),
        world_to_view(opts, (hcx + 16) as f64, hcz as f64),
        world_to_view(opts, (hcx + 16) as f64, (hcz + 16) as f64),
        world_to_view(opts, hcx as f64, (hcz + 16) as f64),
    ];
    let border = 0x55FF_FFFF;
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        let lx = b[0] - a[0];
        let ly = b[1] - a[1];
        let len = lx.hypot(ly);
        if len > 0.5 {
            let nx = -ly / len * 0.5;
            let ny = lx / len * 0.5;
            let v = |x: f32, y: f32| mod_api::GuiVertex {
                pos: [x, y],
                argb: border,
                ..Default::default()
            };
            draw.triangles(&[
                [
                    v(a[0] - nx, a[1] - ny),
                    v(a[0] + nx, a[1] + ny),
                    v(b[0] + nx, b[1] + ny),
                ],
                [
                    v(a[0] - nx, a[1] - ny),
                    v(b[0] + nx, b[1] + ny),
                    v(b[0] - nx, b[1] - ny),
                ],
            ]);
        }
    }
}

fn draw_compass_rose(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    sw: f32,
    rotation_deg: f32,
    hovered: bool,
    mouse: [f32; 2],
) {
    let rect = compass_rect(sw);
    draw.fill(rect, if hovered { 0xDD1C_2230 } else { 0xB810_1218 });
    let border = if hovered { 0xFF7B_A4FF } else { 0xFF3E_4452 };
    draw.fill([rect[0], rect[1], rect[2], 1.0], border);
    draw.fill([rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0], border);
    draw.fill([rect[0], rect[1], 1.0, rect[3]], border);
    draw.fill([rect[0] + rect[2] - 1.0, rect[1], 1.0, rect[3]], border);
    let cx = rect[0] + rect[2] * 0.5;
    let cy = rect[1] + rect[3] * 0.5;
    let r = 10.5;
    let theta = rotation_deg.to_radians();
    let (cos, sin) = (theta.cos(), theta.sin());
    for (letter, vx, vy, is_n) in [
        ("N", -sin, -cos, true),
        ("E", cos, -sin, false),
        ("S", sin, cos, false),
        ("W", -cos, sin, false),
    ] {
        let px = cx + vx * r;
        let py = cy + vy * r;
        let w = draw.text_width(letter) * 0.72;
        let col = if is_n { 0xFFFF_5C5C } else { 0xFFD8_DEEB };
        draw.text_scaled(letter, [px - w * 0.5, py - 2.8], col, true, 0.72);
    }
    if hovered {
        let tip = translate(
            host,
            "wayfinder.tooltip.reset_rotation",
            "Reset rotation (R)",
        );
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    }
}

fn draw_hud(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &mut AtlasState,
    [bx, bz]: [i32; 2],
    [sw, sh]: [f32; 2],
    live_view: bool,
) -> f32 {
    st.map_view.coords_pill_rect = None;
    let mut cursor_line = String::new();
    if st.settings.map_coords {
        let mut coords = format!("X: {bx}");
        if let Some(y) = hover_height(host, st, bx, bz) {
            coords.push_str(&format!(" Y: {y}"));
        }
        coords.push_str(&format!(" Z: {bz}"));
        cursor_line = coords;
    }
    let mut top_offset = 4.0f32;
    if !live_view {
        let dim_banner = format!(
            "{}: {}",
            translate(host, "wayfinder.ui.dimension", "Dimension"),
            identity::dimension_label_tr(host, &st.viewed_dimension)
        );
        draw_text_pill_centered(draw, &dim_banner, sw / 2.0, top_offset);
        top_offset += 14.0;
    }
    if !cursor_line.is_empty() {
        let pill = draw_text_pill_centered(draw, &cursor_line, sw / 2.0, top_offset);
        st.map_view.coords_pill_rect = Some(pill);
        top_offset += 14.0;
    }
    if st.settings.biome_on_hover {
        let stored_biome = hover_biome(host, st, bx, bz).map(str::to_owned);
        let active_layer = st.active_map_layer(host);
        let biome = if stored_biome.is_some() {
            stored_biome
        } else if !live_view {
            None
        } else {
            let cache_key = (bx, bz, st.viewed_dim_folder.clone(), active_layer);
            if let Some((ck, cv)) = &st.hover_biome_cache
                && *ck == cache_key
            {
                cv.clone()
            } else {
                let fetched = host.level(host.dimension()).and_then(|level| {
                    let py = hover_height(host, st, bx, bz).unwrap_or_else(|| {
                        st.capture
                            .player
                            .map(|p| p.pos[1].floor() as i32)
                            .unwrap_or(64)
                    });
                    level.client_biome(host, [bx, py, bz])
                });
                st.hover_biome_cache = Some((cache_key, fetched.clone()));
                fetched
            }
        };
        if let Some(biome) = biome {
            let biome_line = biome_name(host, &biome);
            draw_text_pill_centered(draw, &biome_line, sw / 2.0, top_offset);
            top_offset += 14.0;
        }
    }
    let zoom = 1.0 / st.map_view.bpp.max(1e-9);
    let rounded = (zoom * 1000.0).round() / 1000.0;
    let zoom_text = if (rounded.fract()).abs() < 1e-9 {
        format!("{rounded:.1}x")
    } else {
        format!("{rounded}x")
    };
    let mut bottom_offset = 14.0f32;
    if st.settings.map_display_zoom {
        draw_text_pill_centered(draw, &zoom_text, sw / 2.0, sh - bottom_offset);
    }
    let active_layer = st.active_map_layer(host);
    if st.settings.map_display_cave_start
        && active_layer != SURFACE_LAYER
        && active_layer != FULL_CAVE_LAYER
    {
        bottom_offset += 14.0;
        let layer_arg = active_layer.to_string();
        let cave_text =
            crate::i18n::tr_args(host, "wayfinder.ui.cave_top_y", "Top Y: {0}", &[&layer_arg]);
        draw_text_pill_centered(draw, &cave_text, sw / 2.0, sh - bottom_offset);
    }
    if host.debug_overlay_visible() {
        let gpu_cache = if live_view {
            &st.region_gpu
        } else {
            &st.viewed_region_gpu
        };
        let diag = format!(
            "GPU: {} reg | up: {} | {:.2} ms",
            gpu_cache.live_count(),
            gpu_cache.last_uploads,
            st.last_compose_ms
        );
        draw_text_pill_centered(draw, &diag, sw / 2.0, sh - (bottom_offset + 14.0));
    }
    top_offset
}

fn button_shortcut_hint(host: &dyn ClientHost, btn: MapBtn) -> Option<String> {
    match btn {
        MapBtn::Waypoints => key_short_name(host, crate::keys::WAYPOINTS_MENU, "key.keyboard.u"),
        MapBtn::Settings => key_short_name(host, crate::keys::SETTINGS, "key.keyboard.y"),
        MapBtn::Controls => Some("H".to_owned()),
        MapBtn::Export => key_short_name(host, crate::keys::EXPORT_MAP, "key.keyboard.unknown"),
        MapBtn::ZoomIn => key_short_name(host, crate::keys::ZOOM_IN, "key.keyboard.i"),
        MapBtn::ZoomOut => key_short_name(host, crate::keys::ZOOM_OUT, "key.keyboard.o"),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_edge_buttons(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    mouse: [f32; 2],
    sw: f32,
    sh: f32,
    live_view: bool,
    modal_open: bool,
) -> bool {
    let mut btn_tooltip = false;
    let tip_mouse = (!modal_open).then_some(mouse);
    for i in 0..button_count(st.settings.zoom_buttons) {
        let entry = button_layout_at(i, sw, sh, st.settings.zoom_buttons);
        let active = match entry.btn {
            MapBtn::Cave => st.settings.cave_mode_allowed,
            _ => true,
        };
        let selected = match entry.btn {
            MapBtn::Controls => st.map_view.controls_open,
            MapBtn::Cave => st.map_view.cave_menu_open || st.dim_config.cave_mode_type != 0,
            MapBtn::Dimension => !live_view,
            MapBtn::Maps => st.map_view.map_menu_open,
            MapBtn::Players => st.settings.map_tracked_players,
            MapBtn::Grid => st.settings.map_chunk_grid,
            MapBtn::Slime => st.settings.map_slime,
            MapBtn::Light => st.settings.map_light_overlay,
            _ => false,
        };
        let hovered = match entry.btn {
            MapBtn::Grid | MapBtn::Slime | MapBtn::Light | MapBtn::Dimension => {
                let hov = draw_button(draw, entry.rect, "", tip_mouse, active, selected);
                let cx = entry.rect[0] + entry.rect[2] * 0.5;
                let cy = entry.rect[1] + entry.rect[3] * 0.5 - if hov { 1.0 } else { 0.0 };
                match entry.btn {
                    MapBtn::Grid => {
                        let c = if selected { 0xFFFF_FFFF } else { 0xFFD0_D0D0 };
                        draw.fill([cx - 5.0, cy - 5.0, 10.0, 1.0], c);
                        draw.fill([cx - 5.0, cy + 4.0, 10.0, 1.0], c);
                        draw.fill([cx - 5.0, cy - 5.0, 1.0, 10.0], c);
                        draw.fill([cx + 4.0, cy - 5.0, 1.0, 10.0], c);
                        draw.fill([cx - 1.0, cy - 4.0, 1.0, 8.0], c);
                        draw.fill([cx - 4.0, cy - 1.0, 8.0, 1.0], c);
                    }
                    MapBtn::Slime => {
                        draw.fill([cx - 5.0, cy - 5.0, 10.0, 10.0], 0xFF14_2612);
                        draw.fill([cx - 4.0, cy - 4.0, 8.0, 8.0], 0xFF63_C74D);
                        draw.fill([cx - 3.0, cy - 2.0, 2.0, 2.0], 0xFF1E_3D16);
                        draw.fill([cx + 1.0, cy - 2.0, 2.0, 2.0], 0xFF1E_3D16);
                        draw.fill([cx - 1.0, cy + 1.0, 2.0, 1.0], 0xFF1E_3D16);
                    }
                    MapBtn::Light => {
                        draw.fill([cx - 2.0, cy - 4.0, 4.0, 4.0], 0xFF2B_1D0E);
                        draw.fill([cx - 1.0, cy - 3.0, 2.0, 2.0], 0xFFFF_E047);
                        draw.fill([cx - 1.0, cy, 2.0, 5.0], 0xFF7A_5230);
                        draw.fill([cx - 4.0, cy - 2.0, 2.0, 1.0], 0xAAFF_E047);
                        draw.fill([cx + 2.0, cy - 2.0, 2.0, 1.0], 0xAAFF_E047);
                    }
                    _ => match st.viewed_dimension.as_str() {
                        "minecraft:the_nether" => {
                            draw.fill([cx - 5.0, cy - 5.0, 10.0, 10.0], 0xFF24_0B0B);
                            draw.fill([cx - 4.0, cy - 4.0, 8.0, 8.0], 0xFF8C_2A2A);
                            draw.fill([cx - 3.0, cy + 1.0, 6.0, 2.0], 0xFFFF_6A14);
                        }
                        "minecraft:the_end" => {
                            draw.fill([cx - 5.0, cy - 5.0, 10.0, 10.0], 0xFF1A_1624);
                            draw.fill([cx - 4.0, cy - 4.0, 8.0, 8.0], 0xFFD9_D2A6);
                            draw.fill([cx - 2.0, cy - 2.0, 4.0, 4.0], 0xFF8B_38B8);
                        }
                        _ => {
                            draw.fill([cx - 5.0, cy - 5.0, 10.0, 10.0], 0xFF14_261A);
                            draw.fill([cx - 4.0, cy - 4.0, 8.0, 4.0], 0xFF4D_A343);
                            draw.fill([cx - 4.0, cy, 8.0, 4.0], 0xFF3E_72B8);
                        }
                    },
                }
                hov
            }
            _ => {
                let icon = match entry.btn {
                    MapBtn::Maps if st.map_view.map_menu_open => {
                        crate::embedded_sheets::ICON_MAPS_OPEN
                    }
                    MapBtn::RenderWaypoints if !st.settings.map_render_waypoints => {
                        crate::embedded_sheets::ICON_EYE_OFF
                    }
                    MapBtn::Radar if !st.settings.map_display_minimap_radar => {
                        crate::embedded_sheets::ICON_RADAR_OFF
                    }
                    _ => entry.icon,
                };
                icon_button(draw, entry.rect, icon, tip_mouse, active, selected)
            }
        };
        if hovered && !modal_open {
            btn_tooltip = true;
            let mut label = translate(host, entry.key, entry.fallback);
            if let Some(hint) = button_shortcut_hint(host, entry.btn) {
                label.push_str(&format!(" ({hint})"));
            }
            let _ = draw.gui_tooltip(&[mod_api::Text::literal(label)], mouse);
        }
    }
    btn_tooltip
}

fn draw_waypoint(
    draw: &mut dyn DrawContext,
    opts: &compose::ComposeOptions,
    wp: &Waypoint,
    scale: f32,
    selected: bool,
    label_background: bool,
) {
    let pt = world_to_view(opts, wp.x as f64 + 0.5, wp.z as f64 + 0.5);
    if pt[0] < -16.0
        || pt[1] < -16.0
        || pt[0] > opts.width as f32 + 16.0
        || pt[1] > opts.height as f32 + 16.0
    {
        return;
    }
    marker(
        draw,
        pt,
        crate::ui::MarkerStyle {
            color: if wp.disabled {
                0x7300_0000 | (wp.color & 0x00FF_FFFF)
            } else {
                wp.color
            },
            initials: &wp.initials,
            scale: scale * if selected { 1.3 } else { 1.0 },
            death: wp.kind.is_death(),
            label: Some(wp.label()).filter(|s| !s.is_empty()),
            label_background,
        },
    );
}
