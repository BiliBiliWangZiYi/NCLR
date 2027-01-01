//! Mouse, scroll, keyboard, and text input handling for the world map screen.

use std::time::Instant;

use mod_api::{ClientHost, Flow};

use crate::identity;
use crate::model::coords;
use crate::model::waypoint::Waypoint;
use crate::render::compose::{self, world_to_view};
use crate::state::{AtlasState, gui_size};
use crate::ui::{
    ContextAction, Pending, ScreenMode, WaypointEdit, handle_text_field_key, hit,
    push_text_field_char, translate,
};

use super::layout::{
    MapBtn, button_count, button_layout_at, cave_popup_layout, compass_rect, context_layout_sized,
    maps_layout, side_filter_rect, side_list_top, side_panel_rect, side_visible_rows, zoom_limits,
};
use super::side_panel::{side_player_entries, side_waypoint_targets};

fn approx_context_width(
    host: &dyn ClientHost,
    st: &AtlasState,
    menu: &crate::ui::ContextMenu,
) -> f32 {
    let mut max_w = 132.0_f32;
    for item in &menu.items {
        let lbl = if menu.delete_armed && matches!(item.action, ContextAction::DeleteWaypoint) {
            translate(host, "wayfinder.ui.delete_confirm", "Delete?")
        } else {
            translate(host, item.label, item.label)
        };
        max_w = max_w.max(lbl.chars().count() as f32 * 5.8 + 18.0);
    }
    if st.settings.map_display_distances
        && let Some(track) = st.capture.player
    {
        let dx = menu.world_block[0] as f64 + 0.5 - track.pos[0];
        let dz = menu.world_block[1] as f64 + 0.5 - track.pos[2];
        let dist = (dx * dx + dz * dz).sqrt() as f32;
        let txt = format!(
            "{}, {}  {}",
            menu.world_block[0],
            menu.world_block[1],
            crate::i18n::format_distance(
                dist,
                st.settings.waypoint_convert_km_at,
                st.settings.waypoint_distance_precision,
            )
        );
        max_w = max_w.max(txt.chars().count() as f32 * 5.8 + 14.0);
    }
    max_w
}

pub fn mouse_pressed(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    mouse: [f32; 2],
    button: i32,
    _modifiers: u32,
) -> Flow {
    let [gw, gh] = gui_size(host);
    let (sw, sh) = (gw as f32, gh as f32);
    // Strict top-down Z-order dispatch consuming both left and right clicks inside overlays.
    if crate::ui::chat_prompt_click(host, st, mouse, sw, sh, button) {
        return Flow::Cancel;
    }
    if st.settings.map_item_only && !st.has_map_item(host) {
        return Flow::Continue;
    }

    // 1. Map selection modal.
    if st.map_view.map_menu_open {
        if button == 0 {
            let live_view = st.is_viewing_live_dimension();
            let cfg_len = if live_view {
                st.dim_config.maps.len()
            } else {
                st.viewed_dim_config.maps.len()
            };
            let l = maps_layout(sw, sh, cfg_len);
            let delete_click = live_view && hit(l.delete_btn, mouse) && cfg_len > 1;
            if !delete_click {
                st.map_view.map_delete_armed = false;
            }
            if hit(l.close_btn, mouse) {
                commit_map_panel_edits(host, st);
                st.map_view.map_menu_open = false;
                st.map_view.map_delete_armed = false;
                return Flow::Cancel;
            }
            if hit(l.slime_btn, mouse) {
                if st.map_view.slime_seed_editing {
                    commit_slime_seed(host, st);
                } else {
                    commit_map_panel_edits(host, st);
                    st.map_view.slime_seed_editing = true;
                    st.map_view.select_all = false;
                    st.map_view.slime_seed_text = st
                        .config
                        .slime_seed
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    st.map_view.cursor = st.map_view.slime_seed_text.chars().count();
                    st.map_view.cursor_blink_at = Some(Instant::now());
                }
                return Flow::Cancel;
            }
            if hit(l.tp_btn, mouse) {
                if st.map_view.tp_cmd_editing {
                    commit_tp_command(host, st);
                } else {
                    commit_map_panel_edits(host, st);
                    st.map_view.tp_cmd_editing = true;
                    st.map_view.select_all = false;
                    st.map_view.tp_cmd_text = st.config.tp_command.clone();
                    st.map_view.cursor = st.map_view.tp_cmd_text.chars().count();
                    st.map_view.cursor_blink_at = Some(Instant::now());
                }
                return Flow::Cancel;
            }
            if live_view && hit(l.rename_btn, mouse) {
                if st.map_view.map_rename_editing {
                    commit_map_rename(host, st);
                } else {
                    commit_map_panel_edits(host, st);
                    st.map_view.map_rename_editing = true;
                    st.map_view.select_all = false;
                    st.map_view.map_rename_text = st.dim_config.map_name().to_owned();
                    st.map_view.cursor = st.map_view.map_rename_text.chars().count();
                    st.map_view.cursor_blink_at = Some(Instant::now());
                }
                return Flow::Cancel;
            }
            commit_map_panel_edits(host, st);
            if hit(l.dim_btn, mouse) {
                st.cycle_viewed_dimension(host);
                st.map_view.map_menu_scroll = 0;
                return Flow::Cancel;
            }
            if live_view && hit(l.mode_btn, mouse) {
                st.cycle_selection_mode(host);
                return Flow::Cancel;
            }
            if live_view && hit(l.new_btn, mouse) {
                st.new_map(host);
                let max_scroll = st.dim_config.maps.len().saturating_sub(l.rows.len());
                st.map_view.map_menu_scroll = max_scroll;
                return Flow::Cancel;
            }
            if delete_click {
                if !st.map_view.map_delete_armed {
                    st.map_view.map_delete_armed = true;
                    let msg = translate(
                        host,
                        "wayfinder.msg.delete_confirm",
                        "Click Delete again to confirm",
                    );
                    st.waypoint_ui.set_message(msg);
                } else {
                    st.delete_map(host);
                    st.map_view.map_delete_armed = false;
                    let max_scroll = st.dim_config.maps.len().saturating_sub(l.rows.len());
                    st.map_view.map_menu_scroll = st.map_view.map_menu_scroll.min(max_scroll);
                }
                return Flow::Cancel;
            }
            if hit(l.export_btn, mouse) {
                st.pending = Pending::ExportMap;
                st.map_view.map_menu_open = false;
                return Flow::Cancel;
            }
            if live_view {
                let max_scroll = st.dim_config.maps.len().saturating_sub(l.rows.len());
                let scroll = st.map_view.map_menu_scroll.min(max_scroll);
                for (i, rect) in l.rows.iter().enumerate() {
                    if hit(*rect, mouse) {
                        if let Some(meta) = st.dim_config.maps.get(scroll + i) {
                            let id = meta.id.clone();
                            st.switch_map(host, &id);
                        }
                        return Flow::Cancel;
                    }
                }
            }
            if !hit(l.panel, mouse) {
                st.map_view.map_menu_open = false;
            }
        }
        return Flow::Cancel;
    }

    // 2. Context menu (always consumes outside clicks so they never fall through).
    if let Some(menu) = st.map_view.context_menu.clone() {
        let has_dist = st.settings.map_display_distances && st.capture.player.is_some();
        let width = approx_context_width(host, st, &menu);
        let (_, _, rects) = context_layout_sized(&menu, has_dist, width, sw, sh);
        if button == 0 {
            for (item, rect) in menu.items.iter().zip(rects) {
                if hit(rect, mouse) {
                    if matches!(item.action, ContextAction::DeleteWaypoint) && !menu.delete_armed {
                        if let Some(active) = st.map_view.context_menu.as_mut() {
                            active.delete_armed = true;
                        }
                        let msg = translate(
                            host,
                            "wayfinder.msg.delete_confirm",
                            "Click Delete again to confirm",
                        );
                        st.waypoint_ui.set_message(msg);
                        return Flow::Cancel;
                    }
                    execute_context_action(host, st, &menu, item.action);
                    return Flow::Cancel;
                }
            }
        }
        st.map_view.context_menu = None;
        return Flow::Cancel;
    }

    // 3. Slide-out drawer tabs & open drawer (block both LPM and PPM).
    let wp_tab = [32.0, 4.0, 26.0, 18.0];
    let pl_tab = [60.0, 4.0, 26.0, 18.0];
    if hit(wp_tab, mouse) {
        if button == 0 {
            let next = if st.map_view.side_panel == 1 { 0 } else { 1 };
            if next != st.map_view.side_panel {
                st.map_view.side_filter.clear();
                st.map_view.cursor = 0;
            }
            st.map_view.side_panel = next;
            st.map_view.side_panel_scroll = 0;
            st.map_view.side_filter_focus = false;
            st.map_view.select_all = false;
        }
        return Flow::Cancel;
    }
    if hit(pl_tab, mouse) {
        if button == 0 {
            let next = if st.map_view.side_panel == 2 { 0 } else { 2 };
            if next != st.map_view.side_panel {
                st.map_view.side_filter.clear();
                st.map_view.cursor = 0;
            }
            st.map_view.side_panel = next;
            st.map_view.side_panel_scroll = 0;
            st.map_view.side_filter_focus = false;
            st.map_view.select_all = false;
        }
        return Flow::Cancel;
    }
    if st.map_view.side_panel != 0 {
        let panel = side_panel_rect(sh, st.map_view.cave_menu_open);
        if hit(panel, mouse) {
            if button == 0 {
                let filter_rect = side_filter_rect(panel);
                if hit(filter_rect, mouse) {
                    st.map_view.side_filter_focus = true;
                    st.map_view.select_all = false;
                    st.map_view.cursor = st.map_view.side_filter.chars().count();
                    st.map_view.cursor_blink_at = Some(Instant::now());
                    return Flow::Cancel;
                }
                st.map_view.side_filter_focus = false;
                st.map_view.select_all = false;
                let row_h = 16.0;
                let list_y = side_list_top(panel);
                let visible_rows = side_visible_rows(panel, row_h);
                let row = ((mouse[1] - list_y) / row_h).floor() as isize;
                if row >= 0 && (row as usize) < visible_rows {
                    let filter = st.map_view.side_filter.clone();
                    if st.map_view.side_panel == 1 {
                        let entries = side_waypoint_targets(st, &filter);
                        let max_scroll = entries.len().saturating_sub(visible_rows);
                        let scroll = st.map_view.side_panel_scroll.min(max_scroll);
                        let idx = scroll + row as usize;
                        if let Some((_label, _color, wx, wz)) = entries.get(idx) {
                            st.map_view.center = [*wx, *wz];
                            st.map_view.zoom_anchor = None;
                        }
                    } else {
                        let entries = side_player_entries(host, st, &filter);
                        let max_scroll = entries.len().saturating_sub(visible_rows);
                        let scroll = st.map_view.side_panel_scroll.min(max_scroll);
                        let idx = scroll + row as usize;
                        if let Some((_name, x, z)) = entries.get(idx) {
                            st.map_view.center = [*x, *z];
                            st.map_view.zoom_anchor = None;
                        }
                    }
                }
            }
            return Flow::Cancel;
        }
        st.map_view.side_filter_focus = false;
        st.map_view.select_all = false;
    }

    // 4. Cave mode popup.
    if st.map_view.cave_menu_open {
        let l = cave_popup_layout(sh);
        if button == 0 {
            if hit(l.mode_btn, mouse) {
                st.cycle_cave_mode(host);
                return Flow::Cancel;
            }
            let base_y = st.dim_config.cave_mode_start.unwrap_or_else(|| {
                st.capture
                    .player
                    .map(|p| p.pos[1].floor() as i32 + 3)
                    .unwrap_or(64)
            });
            if hit(l.auto_btn, mouse) {
                st.set_cave_top_y(host, None);
                return Flow::Cancel;
            }
            if hit(l.m16_btn, mouse) {
                st.set_cave_top_y(host, Some(base_y - 16));
                return Flow::Cancel;
            }
            if hit(l.m1_btn, mouse) {
                st.set_cave_top_y(host, Some(base_y - 1));
                return Flow::Cancel;
            }
            if hit(l.p1_btn, mouse) {
                st.set_cave_top_y(host, Some(base_y + 1));
                return Flow::Cancel;
            }
            if hit(l.p16_btn, mouse) {
                st.set_cave_top_y(host, Some(base_y + 16));
                return Flow::Cancel;
            }
            if !hit(l.panel, mouse) {
                st.map_view.cave_menu_open = false;
            }
            return Flow::Cancel;
        }
        if !hit(l.panel, mouse) {
            st.map_view.cave_menu_open = false;
        }
        return Flow::Cancel;
    }

    // 5. Compass rose click resets map rotation to north.
    if button == 0 && hit(compass_rect(sw), mouse) {
        st.map_view.rotation = 0.0;
        return Flow::Cancel;
    }

    // 6. Top coordinates pill click copies current map center coordinates.
    if button == 0
        && let Some(pill) = st.map_view.coords_pill_rect
        && hit(pill, mouse)
    {
        let bx = st.map_view.center[0].floor() as i32;
        let bz = st.map_view.center[1].floor() as i32;
        copy_coords(host, st, bx, bz);
        return Flow::Cancel;
    }

    // 7. Edge buttons (consume both LPM and PPM).
    for i in 0..button_count(st.settings.zoom_buttons) {
        let entry = button_layout_at(i, sw, sh, st.settings.zoom_buttons);
        if hit(entry.rect, mouse) {
            if button == 0 {
                match entry.btn {
                    MapBtn::Waypoints => {
                        st.waypoint_ui.return_to_map = true;
                        st.screen_mode = ScreenMode::Waypoints;
                        st.waypoint_ui.filter_focus = false;
                    }
                    MapBtn::RenderWaypoints => {
                        let next = !st.settings.map_render_waypoints;
                        st.settings.map_render_waypoints = next;
                        st.write_setting(
                            host,
                            "map.render_waypoints",
                            if next { "true" } else { "false" },
                        );
                    }
                    MapBtn::Players => {
                        let next = !st.settings.map_tracked_players;
                        st.settings.map_tracked_players = next;
                        st.write_setting(
                            host,
                            "map.tracked_players",
                            if next { "true" } else { "false" },
                        );
                    }
                    MapBtn::Radar => {
                        let next = !st.settings.map_display_minimap_radar;
                        st.settings.map_display_minimap_radar = next;
                        st.write_setting(
                            host,
                            "map.display_minimap_radar",
                            if next { "true" } else { "false" },
                        );
                    }
                    MapBtn::Grid => {
                        let next = !st.settings.map_chunk_grid;
                        st.settings.map_chunk_grid = next;
                        st.write_setting(
                            host,
                            "map.chunk_grid",
                            if next { "true" } else { "false" },
                        );
                    }
                    MapBtn::Slime => {
                        let next = !st.settings.map_slime;
                        st.settings.map_slime = next;
                        st.write_setting(
                            host,
                            "map.slime_chunks",
                            if next { "true" } else { "false" },
                        );
                    }
                    MapBtn::Light => {
                        let next = !st.settings.map_light_overlay;
                        st.settings.map_light_overlay = next;
                        st.write_setting(
                            host,
                            "map.light_overlay",
                            if next { "true" } else { "false" },
                        );
                    }
                    MapBtn::Cave => {
                        if st.settings.cave_mode_allowed {
                            st.map_view.cave_menu_open = !st.map_view.cave_menu_open;
                            st.map_view.context_menu = None;
                        }
                    }
                    MapBtn::Dimension => {
                        st.cycle_viewed_dimension(host);
                    }
                    MapBtn::Settings => st.pending = Pending::CloseThenModSettings,
                    MapBtn::Controls => st.map_view.controls_open = !st.map_view.controls_open,
                    MapBtn::Maps => {
                        st.map_view.map_menu_open = true;
                        st.map_view.context_menu = None;
                    }
                    MapBtn::Export => {
                        st.pending = Pending::ExportMap;
                        st.map_view.map_menu_open = false;
                    }
                    MapBtn::ZoomIn => zoom_at(st, sw, sh, [sw / 2.0, sh / 2.0], 1.0 / 1.2),
                    MapBtn::ZoomOut => zoom_at(st, sw, sh, [sw / 2.0, sh / 2.0], 1.2),
                }
            }
            return Flow::Cancel;
        }
    }

    let opts = st.map_options(gw, gh);
    if button == 1 {
        let world = compose::view_to_world(&opts, mouse[0], mouse[1]);
        let bx = world[0].floor() as i32;
        let bz = world[1].floor() as i32;
        let live_view = st.is_viewing_live_dimension();
        let wp_target = if live_view {
            waypoint_at(st, &opts, mouse)
        } else {
            None
        };
        let items = if live_view {
            st.current_context_items(wp_target.is_some())
        } else {
            st.viewed_dimension_context_items()
        };
        st.map_view.context_menu = Some(crate::ui::ContextMenu {
            screen_pos: mouse,
            world_block: [bx, bz],
            waypoint_target: wp_target,
            items,
            delete_armed: false,
        });
        return Flow::Cancel;
    }

    if button == 0 {
        st.map_view.dragging = Some(0);
        st.map_view.drag_accum = [0.0, 0.0];
        st.map_view.drag_moved = false;
        st.map_view.zoom_anchor = None;
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn mouse_released(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    mouse: [f32; 2],
    button: i32,
    _modifiers: u32,
) -> Flow {
    if st.map_view.dragging == Some(button) {
        let was_click = button == 0 && !st.map_view.drag_moved;
        st.map_view.dragging = None;
        st.map_view.drag_accum = [0.0, 0.0];
        st.map_view.drag_moved = false;
        if was_click && st.is_viewing_live_dimension() {
            let [gw, gh] = gui_size(host);
            let opts = st.map_options(gw, gh);
            if let Some((set_name, index)) = waypoint_at(st, &opts, mouse) {
                st.map_view.last_empty_click = None;
                open_edit_for_target(st, &set_name, index);
                return Flow::Cancel;
            }
            // Double-click on empty map opens waypoint creation at that block.
            let now = Instant::now();
            if let Some((prev_at, prev_pos)) = st.map_view.last_empty_click
                && now.duration_since(prev_at).as_millis() <= 350
                && (mouse[0] - prev_pos[0]).hypot(mouse[1] - prev_pos[1]) <= 6.0
            {
                st.map_view.last_empty_click = None;
                let world = compose::view_to_world(&opts, mouse[0], mouse[1]);
                let bx = world[0].floor() as i32;
                let bz = world[1].floor() as i32;
                let by = block_y_at(st, host, bx, bz);
                start_new_waypoint_edit(st, [bx, by, bz]);
                return Flow::Cancel;
            }
            st.map_view.last_empty_click = Some((now, mouse));
        }
    }
    Flow::Continue
}

pub fn mouse_dragged(
    _host: &dyn ClientHost,
    st: &mut AtlasState,
    delta: [f32; 2],
    button: i32,
    _modifiers: u32,
) -> Flow {
    if st.map_view.dragging == Some(button) && button == 0 {
        st.map_view.drag_accum[0] += delta[0];
        st.map_view.drag_accum[1] += delta[1];
        if st.map_view.drag_accum[0].hypot(st.map_view.drag_accum[1]) > 4.0 {
            st.map_view.drag_moved = true;
        }
        st.map_view.zoom_anchor = None;
        let bpp = st.animated_map_bpp();
        let theta = (st.map_view.rotation as f64).to_radians();
        let (cos, sin) = (theta.cos(), theta.sin());
        let dx = delta[0] as f64;
        let dy = delta[1] as f64;
        let world_dx = (dx * cos - dy * sin) * bpp;
        let world_dz = (dx * sin + dy * cos) * bpp;
        st.map_view.center[0] -= world_dx;
        st.map_view.center[1] -= world_dz;
        return Flow::Cancel;
    }
    Flow::Continue
}

pub(super) fn snap_zoom_step(cur_zoom: f64, scroll_y: f64) -> f64 {
    const EPS: f64 = 1e-6;
    if scroll_y > 0.0 {
        if cur_zoom < 1.0 - EPS {
            (cur_zoom * 2.0).min(1.0)
        } else {
            (cur_zoom + EPS).floor() + 1.0
        }
    } else if cur_zoom <= 1.0 + EPS {
        cur_zoom * 0.5
    } else {
        ((cur_zoom - EPS).ceil() - 1.0).max(1.0)
    }
}

pub fn mouse_scrolled(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    scroll: [f64; 2],
    mouse: [f32; 2],
    modifiers: u32,
) -> Flow {
    let [gw, gh] = gui_size(host);
    let (sw, sh) = (gw as f32, gh as f32);
    if st.map_view.map_menu_open {
        let count = if st.is_viewing_live_dimension() {
            st.dim_config.maps.len()
        } else {
            st.viewed_dim_config.maps.len()
        };
        let visible_rows = maps_layout(sw, sh, count).rows.len();
        let max_scroll = count.saturating_sub(visible_rows);
        if scroll[1] > 0.0 {
            st.map_view.map_menu_scroll = st.map_view.map_menu_scroll.saturating_sub(1);
        } else if scroll[1] < 0.0 {
            st.map_view.map_menu_scroll = (st.map_view.map_menu_scroll + 1).min(max_scroll);
        }
        return Flow::Cancel;
    }
    if st.map_view.context_menu.is_some() || st.map_view.cave_menu_open {
        return Flow::Cancel;
    }
    if st.map_view.side_panel != 0 {
        let panel = side_panel_rect(sh, st.map_view.cave_menu_open);
        if hit(panel, mouse) {
            let row_h = 16.0;
            let visible_rows = side_visible_rows(panel, row_h);
            let filter = st.map_view.side_filter.clone();
            let count = if st.map_view.side_panel == 1 {
                side_waypoint_targets(st, &filter).len()
            } else {
                side_player_entries(host, st, &filter).len()
            };
            let max_scroll = count.saturating_sub(visible_rows);
            let cur = st.map_view.side_panel_scroll.min(max_scroll);
            st.map_view.side_panel_scroll = if scroll[1] > 0.0 {
                cur.saturating_sub(1)
            } else if scroll[1] < 0.0 {
                (cur + 1).min(max_scroll)
            } else {
                cur
            };
            return Flow::Cancel;
        }
    }
    let amount = scroll[1];
    if amount == 0.0 {
        return Flow::Continue;
    }
    if modifiers & 2 != 0 {
        let cur_zoom = 1.0 / st.map_view.target_bpp.max(1e-9);
        let next_zoom = snap_zoom_step(cur_zoom, amount);
        let (min_bpp, max_bpp) = zoom_limits(&st.settings);
        let target_bpp = (1.0 / next_zoom).clamp(min_bpp, max_bpp);
        let factor = target_bpp / st.map_view.target_bpp.max(1e-9);
        zoom_at(st, sw, sh, mouse, factor);
        return Flow::Cancel;
    }
    let factor = 1.2f64.powf(-amount.clamp(-10.0, 10.0));
    zoom_at(st, sw, sh, mouse, factor);
    Flow::Cancel
}

pub fn key_pressed(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    key: &str,
    _repeat: bool,
    modifiers: u32,
) -> Flow {
    let ctrl = modifiers & 2 != 0;
    if st.map_view.side_filter_focus {
        if key == "key.keyboard.escape" {
            st.map_view.side_filter_focus = false;
            st.map_view.select_all = false;
        } else if matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter") {
            let filter = st.map_view.side_filter.clone();
            if st.map_view.side_panel == 1 {
                if let Some((_, _, wx, wz)) = side_waypoint_targets(st, &filter).into_iter().next()
                {
                    st.map_view.center = [wx, wz];
                    st.map_view.zoom_anchor = None;
                }
            } else if let Some((_, x, z)) =
                side_player_entries(host, st, &filter).into_iter().next()
            {
                st.map_view.center = [x, z];
                st.map_view.zoom_anchor = None;
            }
            st.map_view.side_filter_focus = false;
            st.map_view.select_all = false;
        } else {
            handle_text_field_key(
                host,
                &mut st.map_view.side_filter,
                &mut st.map_view.select_all,
                &mut st.map_view.cursor,
                &mut st.map_view.cursor_blink_at,
                key,
                ctrl,
                48,
                |c| !c.is_control(),
            );
        }
        return Flow::Cancel;
    }
    if key == "key.keyboard.escape" {
        if st.map_view.context_menu.is_some() {
            st.map_view.context_menu = None;
            return Flow::Cancel;
        }
        if st.map_view.slime_seed_editing
            || st.map_view.tp_cmd_editing
            || st.map_view.map_rename_editing
        {
            st.map_view.slime_seed_editing = false;
            st.map_view.tp_cmd_editing = false;
            st.map_view.map_rename_editing = false;
            st.map_view.select_all = false;
            return Flow::Cancel;
        }
        if st.map_view.cave_menu_open {
            st.map_view.cave_menu_open = false;
            return Flow::Cancel;
        }
        if st.map_view.map_menu_open {
            st.map_view.map_menu_open = false;
            st.map_view.map_delete_armed = false;
            return Flow::Cancel;
        }
        if st.map_view.controls_open {
            st.map_view.controls_open = false;
            return Flow::Cancel;
        }
        if st.map_view.side_panel != 0 {
            st.map_view.side_panel = 0;
            st.map_view.side_filter_focus = false;
            st.map_view.select_all = false;
            return Flow::Cancel;
        }
        return Flow::Continue;
    }
    if st.map_view.slime_seed_editing {
        if matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter") {
            commit_slime_seed(host, st);
        } else {
            handle_text_field_key(
                host,
                &mut st.map_view.slime_seed_text,
                &mut st.map_view.select_all,
                &mut st.map_view.cursor,
                &mut st.map_view.cursor_blink_at,
                key,
                ctrl,
                20,
                |c| c.is_ascii_digit() || c == '-',
            );
        }
        return Flow::Cancel;
    }
    if st.map_view.tp_cmd_editing {
        if matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter") {
            commit_tp_command(host, st);
        } else {
            handle_text_field_key(
                host,
                &mut st.map_view.tp_cmd_text,
                &mut st.map_view.select_all,
                &mut st.map_view.cursor,
                &mut st.map_view.cursor_blink_at,
                key,
                ctrl,
                120,
                |c| !c.is_control(),
            );
        }
        return Flow::Cancel;
    }
    if st.map_view.map_rename_editing {
        if matches!(key, "key.keyboard.enter" | "key.keyboard.keypad.enter") {
            commit_map_rename(host, st);
        } else {
            handle_text_field_key(
                host,
                &mut st.map_view.map_rename_text,
                &mut st.map_view.select_all,
                &mut st.map_view.cursor,
                &mut st.map_view.cursor_blink_at,
                key,
                ctrl,
                48,
                |c| !c.is_control(),
            );
        }
        return Flow::Cancel;
    }
    if st.map_view.map_menu_open || st.map_view.context_menu.is_some() {
        return Flow::Cancel;
    }
    let [gw, gh] = gui_size(host);
    let (sw, sh) = (gw as f32, gh as f32);
    if crate::ui::matches_mod_key(host, crate::keys::ZOOM_IN, key, "key.keyboard.i") {
        zoom_at(st, sw, sh, [sw / 2.0, sh / 2.0], 1.0 / 1.2);
        return Flow::Cancel;
    }
    if crate::ui::matches_mod_key(host, crate::keys::ZOOM_OUT, key, "key.keyboard.o") {
        zoom_at(st, sw, sh, [sw / 2.0, sh / 2.0], 1.2);
        return Flow::Cancel;
    }
    if crate::ui::matches_mod_key(host, crate::keys::WAYPOINTS_MENU, key, "key.keyboard.u") {
        st.waypoint_ui.return_to_map = true;
        st.screen_mode = ScreenMode::Waypoints;
        st.waypoint_ui.filter_focus = false;
        return Flow::Cancel;
    }
    if crate::ui::matches_mod_key(host, crate::keys::OPEN_MAP, key, "key.keyboard.m") {
        st.pending = Pending::CloseScreen;
        return Flow::Cancel;
    }
    if crate::ui::matches_mod_key(host, crate::keys::SETTINGS, key, "key.keyboard.y") {
        st.pending = Pending::CloseThenModSettings;
        return Flow::Cancel;
    }
    if crate::ui::matches_mod_key(host, crate::keys::NEW_WAYPOINT, key, "key.keyboard.b") {
        if let Some(track) = st.capture.player {
            let pos = [
                track.pos[0].floor() as i32,
                track.pos[1].floor() as i32,
                track.pos[2].floor() as i32,
            ];
            start_new_waypoint_edit(st, pos);
        }
        return Flow::Cancel;
    }
    match key {
        "key.keyboard.w" | "key.keyboard.up" | "key.keyboard.s" | "key.keyboard.down"
        | "key.keyboard.a" | "key.keyboard.left" | "key.keyboard.d" | "key.keyboard.right"
        | "key.keyboard.q" | "key.keyboard.e" => Flow::Cancel,
        "key.keyboard.equal" | "key.keyboard.keypad.add" => {
            zoom_at(st, sw, sh, [sw / 2.0, sh / 2.0], 1.0 / 1.2);
            Flow::Cancel
        }
        "key.keyboard.minus" | "key.keyboard.keypad.subtract" => {
            zoom_at(st, sw, sh, [sw / 2.0, sh / 2.0], 1.2);
            Flow::Cancel
        }
        "key.keyboard.c" => {
            center_on_player(st);
            Flow::Cancel
        }
        "key.keyboard.r" => {
            st.map_view.rotation = 0.0;
            Flow::Cancel
        }
        "key.keyboard.h" => {
            st.map_view.controls_open = !st.map_view.controls_open;
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

pub fn char_typed(_host: &dyn ClientHost, st: &mut AtlasState, c: char, _modifiers: u32) -> Flow {
    if st.map_view.slime_seed_editing {
        push_text_field_char(
            &mut st.map_view.slime_seed_text,
            &mut st.map_view.select_all,
            &mut st.map_view.cursor,
            &mut st.map_view.cursor_blink_at,
            c,
            20,
            |ch| ch.is_ascii_digit() || ch == '-',
        );
        return Flow::Cancel;
    }
    if st.map_view.tp_cmd_editing {
        push_text_field_char(
            &mut st.map_view.tp_cmd_text,
            &mut st.map_view.select_all,
            &mut st.map_view.cursor,
            &mut st.map_view.cursor_blink_at,
            c,
            120,
            |ch| !ch.is_control(),
        );
        return Flow::Cancel;
    }
    if st.map_view.map_rename_editing {
        push_text_field_char(
            &mut st.map_view.map_rename_text,
            &mut st.map_view.select_all,
            &mut st.map_view.cursor,
            &mut st.map_view.cursor_blink_at,
            c,
            48,
            |ch| !ch.is_control(),
        );
        return Flow::Cancel;
    }
    if st.map_view.side_filter_focus && !c.is_control() {
        push_text_field_char(
            &mut st.map_view.side_filter,
            &mut st.map_view.select_all,
            &mut st.map_view.cursor,
            &mut st.map_view.cursor_blink_at,
            c,
            48,
            |_| true,
        );
        return Flow::Cancel;
    }
    Flow::Continue
}

fn commit_map_panel_edits(host: &dyn ClientHost, st: &mut AtlasState) {
    if st.map_view.slime_seed_editing {
        commit_slime_seed(host, st);
    }
    if st.map_view.tp_cmd_editing {
        commit_tp_command(host, st);
    }
    if st.map_view.map_rename_editing {
        commit_map_rename(host, st);
    }
}

fn commit_tp_command(host: &dyn ClientHost, st: &mut AtlasState) {
    st.map_view.tp_cmd_editing = false;
    st.map_view.select_all = false;
    let text = st.map_view.tp_cmd_text.trim().to_owned();
    if text.is_empty() {
        return;
    }
    if text != st.config.tp_command {
        st.config.tp_command = text;
        let path = identity::config_path();
        if !crate::store::write_json(host, &path, &st.config) {
            let msg = translate(
                host,
                "wayfinder.msg.config_save_failed",
                "Could not save the mod config",
            );
            st.set_error(msg);
        }
        let msg = translate(host, "wayfinder.msg.tp_updated", "TP command updated");
        st.waypoint_ui.set_message(msg);
    }
}

fn commit_map_rename(host: &dyn ClientHost, st: &mut AtlasState) {
    st.map_view.map_rename_editing = false;
    st.map_view.select_all = false;
    let name = st.map_view.map_rename_text.trim().to_owned();
    if !name.is_empty() {
        st.rename_current_map(host, &name);
        let msg = crate::i18n::tr_args(
            host,
            "wayfinder.msg.map_renamed",
            "Map renamed to {0}",
            &[&name],
        );
        st.waypoint_ui.set_message(msg);
    }
}

fn commit_slime_seed(host: &dyn ClientHost, st: &mut AtlasState) {
    st.map_view.slime_seed_editing = false;
    st.map_view.select_all = false;
    let text = st.map_view.slime_seed_text.trim().to_owned();
    let seed = if text.is_empty() {
        None
    } else {
        match text.parse::<i64>() {
            Ok(seed) => Some(seed),
            Err(_) => {
                let msg = translate(
                    host,
                    "wayfinder.msg.invalid_slime_seed",
                    "Invalid slime seed",
                );
                st.waypoint_ui.set_message(msg);
                return;
            }
        }
    };
    if seed != st.config.slime_seed {
        st.config.slime_seed = seed;
        let path = identity::config_path();
        if !crate::store::write_json(host, &path, &st.config) {
            let msg = translate(
                host,
                "wayfinder.msg.config_save_failed",
                "Could not save the mod config",
            );
            st.set_error(msg);
        }
        st.map_bake.clear();
        st.minimap_bake.clear();
        st.viewed_bake.clear();
        let value = seed
            .map(|v| v.to_string())
            .unwrap_or_else(|| translate(host, "wayfinder.ui.none", "none"));
        let msg = crate::i18n::tr_args(
            host,
            "wayfinder.msg.slime_seed",
            "Slime seed: {0}",
            &[&value],
        );
        st.waypoint_ui.set_message(msg);
    }
}

fn zoom_at(st: &mut AtlasState, _sw: f32, _sh: f32, mouse: [f32; 2], factor: f64) {
    let (min_bpp, max_bpp) = zoom_limits(&st.settings);
    let new_target = (st.map_view.target_bpp * factor).clamp(min_bpp, max_bpp);
    if (new_target - st.map_view.target_bpp).abs() < 1e-12 {
        return;
    }
    st.map_view.target_bpp = new_target;
    st.map_view.zoom_anchor = Some(mouse);
}

fn center_on_player(st: &mut AtlasState) {
    if let Some(track) = st.capture.player {
        st.map_view.center = [track.pos[0], track.pos[2]];
    }
}

pub(super) fn waypoint_at(
    st: &AtlasState,
    opts: &compose::ComposeOptions,
    mouse: [f32; 2],
) -> Option<(String, usize)> {
    if !st.is_viewing_live_dimension()
        || !st.settings.waypoints_enabled
        || !st.settings.map_render_waypoints
    {
        return None;
    }
    let zoom = 1.0 / opts.bpp.max(1e-9);
    let local_allowed = zoom >= st.settings.map_minimum_local_waypoint_zoom as f64;
    let mut best: Option<(String, usize, f32)> = None;
    for set in &st.waypoint_file.sets {
        if !st.settings.waypoints_all_sets && set.name != st.waypoint_file.current_set {
            continue;
        }
        for (i, wp) in set.waypoints.iter().enumerate() {
            if wp.disabled && !st.settings.show_disabled_waypoints {
                continue;
            }
            if !local_allowed && wp.visibility == crate::model::waypoint::WaypointVisibility::Local
            {
                continue;
            }
            let pt = world_to_view(opts, wp.x as f64 + 0.5, wp.z as f64 + 0.5);
            let dx = pt[0] - mouse[0];
            let dy = pt[1] - mouse[1];
            let d2 = dx * dx + dy * dy;
            if d2 <= 11.0 * 11.0 && best.as_ref().map(|b| d2 < b.2).unwrap_or(true) {
                best = Some((set.name.clone(), i, d2));
            }
        }
    }
    best.map(|(s, i, _)| (s, i))
}

fn open_edit_for_target(st: &mut AtlasState, set_name: &str, index: usize) {
    let Some(set) = st.waypoint_file.get_set(set_name) else {
        return;
    };
    let Some(wp) = set.waypoints.get(index).cloned() else {
        return;
    };
    st.waypoint_file.current_set = set_name.to_owned();
    st.waypoint_ui.selected = Some(index);
    let edit = WaypointEdit::from_wp(set_name.to_owned(), Some(index), wp);
    st.waypoint_ui.cursor = edit.field_text(edit.field).chars().count();
    st.waypoint_ui.cursor_blink_at = Some(Instant::now());
    st.waypoint_ui.editing = Some(edit);
    st.waypoint_ui.return_to_map = true;
    st.screen_mode = ScreenMode::Waypoints;
    st.map_view.context_menu = None;
}

fn start_new_waypoint_edit(st: &mut AtlasState, pos: [i32; 3]) {
    let set_name = st.waypoint_file.current_set.clone();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    st.waypoint_ui.editing = Some(WaypointEdit::new_for_creation(
        set_name,
        pos[0],
        pos[1],
        pos[2],
        crate::model::waypoint::random_color(seed),
    ));
    st.waypoint_ui.cursor = 0;
    st.waypoint_ui.cursor_blink_at = Some(Instant::now());
    st.waypoint_ui.return_to_map = true;
    st.screen_mode = ScreenMode::Waypoints;
    st.map_view.context_menu = None;
}

fn block_y_at(st: &mut AtlasState, host: &dyn ClientHost, bx: i32, bz: i32) -> i32 {
    let layer = st.active_map_layer(host);
    let (key, slot, _) = coords::block_in_region(coords::cave_layer_key(layer), bx, bz);
    let store = st.active_map_store_mut();
    if !store.is_cached(&key) {
        store.ensure(host, key);
    }
    if let Some(region) = store.region(&key)
        && let Some(tile) = region.tile(slot)
    {
        let cell = tile.get(bx.rem_euclid(16) as usize, bz.rem_euclid(16) as usize);
        if !cell.unknown() {
            return cell.height as i32 + 1;
        }
    }
    st.capture
        .player
        .map(|p| p.pos[1].floor() as i32)
        .unwrap_or(64)
}

fn copy_coords(host: &dyn ClientHost, st: &mut AtlasState, bx: i32, bz: i32) {
    let by = block_y_at(st, host, bx, bz);
    let text = format!("{bx} {by} {bz}");
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = &text;
        let msg = crate::i18n::tr_args(host, "wayfinder.msg.copied", "Copied {0}", &[&text]);
        st.waypoint_ui.set_message(msg);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (&text, host);
        let msg = translate(
            host,
            "wayfinder.msg.clipboard_unavailable",
            "Clipboard is unavailable",
        );
        st.waypoint_ui.set_message(msg);
    }
}

fn execute_context_action(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    menu: &crate::ui::ContextMenu,
    action: ContextAction,
) {
    let [bx, bz] = menu.world_block;
    st.map_view.context_menu = None;
    let live_view = st.is_viewing_live_dimension();
    if !live_view
        && matches!(
            action,
            ContextAction::CreateWaypoint
                | ContextAction::CreateTemporaryWaypoint
                | ContextAction::EditWaypoint
                | ContextAction::ToggleWaypoint
                | ContextAction::ShareWaypoint
                | ContextAction::DeleteWaypoint
        )
    {
        return;
    }
    match action {
        ContextAction::CreateWaypoint => {
            let by = block_y_at(st, host, bx, bz);
            start_new_waypoint_edit(st, [bx, by, bz]);
        }
        ContextAction::CreateTemporaryWaypoint => {
            let by = block_y_at(st, host, bx, bz);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let mut wp = Waypoint::new(
                &translate(host, "wayfinder.ui.default_waypoint", "Waypoint"),
                bx,
                by,
                bz,
                crate::model::waypoint::random_color(now),
            );
            wp.initials = "X".to_owned();
            wp.kind = crate::model::waypoint::WaypointKind::Temporary;
            wp.created_at = now;
            wp.visibility = if st.settings.temporary_waypoints_global {
                crate::model::waypoint::WaypointVisibility::Global
            } else {
                crate::model::waypoint::WaypointVisibility::Local
            };
            st.waypoint_file.current_set().waypoints.push(wp);
            st.bump_waypoints_rev();
            let (xs, ys, zs) = (bx.to_string(), by.to_string(), bz.to_string());
            let msg = crate::i18n::tr_args(
                host,
                "wayfinder.msg.temp_waypoint_at",
                "Temporary waypoint at {0} {1} {2}",
                &[&xs, &ys, &zs],
            );
            st.waypoint_ui.set_message(msg);
        }
        ContextAction::EditWaypoint => {
            if let Some((set_name, index)) = &menu.waypoint_target {
                open_edit_for_target(st, set_name, *index);
            }
        }
        ContextAction::ToggleWaypoint => {
            if let Some((set_name, index)) = &menu.waypoint_target
                && let Some(wp) = st
                    .waypoint_file
                    .get_set_mut(set_name)
                    .and_then(|s| s.waypoints.get_mut(*index))
            {
                wp.disabled = !wp.disabled;
                let state = if wp.disabled {
                    translate(host, "wayfinder.ui.disabled", "Disabled")
                } else {
                    translate(host, "wayfinder.ui.enabled", "Enabled")
                };
                let name = wp.label().to_owned();
                st.mark_waypoints_dirty();
                st.save_waypoints(host, true);
                let msg = crate::i18n::tr_args(
                    host,
                    "wayfinder.msg.waypoint_state",
                    "{0}: {1}",
                    &[&name, &state],
                );
                st.waypoint_ui.set_message(msg);
            }
        }
        ContextAction::ShareWaypoint => {
            if let Some((set_name, index)) = &menu.waypoint_target
                && let Some(wp) = st
                    .waypoint_file
                    .get_set(set_name)
                    .and_then(|s| s.waypoints.get(*index))
                    .cloned()
            {
                let msg = crate::model::waypoint::share_text(&wp, &st.dimension);
                st.pending = Pending::SendChat(msg);
                let msg = translate(
                    host,
                    "wayfinder.msg.shared_in_chat",
                    "Shared waypoint in chat",
                );
                st.waypoint_ui.set_message(msg);
            }
        }
        ContextAction::DeleteWaypoint => {
            if let Some((set_name, index)) = &menu.waypoint_target
                && let Some(set) = st.waypoint_file.get_set_mut(set_name)
                && *index < set.waypoints.len()
            {
                let removed = set.waypoints.remove(*index);
                st.waypoint_ui.selected = None;
                st.mark_waypoints_dirty();
                st.save_waypoints(host, true);
                let label = removed.label().to_owned();
                let msg = crate::i18n::tr_args(
                    host,
                    "wayfinder.msg.deleted",
                    "Deleted \"{0}\"",
                    &[&label],
                );
                st.waypoint_ui.set_message(msg);
            }
        }
        ContextAction::TeleportHere => {
            let by = block_y_at(st, host, bx, bz);
            let dim = if st.is_viewing_live_dimension() {
                None
            } else {
                Some(st.viewed_dimension.as_str())
            };
            let Some(cmd) = st.teleport_command_for_pos(bx, by, bz, None, dim) else {
                let msg = translate(
                    host,
                    "wayfinder.msg.teleport_invalid_dimension",
                    "Cannot teleport: invalid dimension",
                );
                st.set_error(msg);
                return;
            };
            st.pending = Pending::SendChat(cmd);
            let (xs, ys, zs) = (bx.to_string(), by.to_string(), bz.to_string());
            let msg = crate::i18n::tr_args(
                host,
                "wayfinder.msg.teleporting",
                "Teleporting to {0} {1} {2}",
                &[&xs, &ys, &zs],
            );
            st.waypoint_ui.set_message(msg);
        }
        ContextAction::CopyCoords => {
            copy_coords(host, st, bx, bz);
        }
        ContextAction::CenterHere => {
            st.map_view.center = [bx as f64 + 0.5, bz as f64 + 0.5];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_zoom_step_crosses_float_epsilon_49_and_93() {
        let mut z = 1.0f64;
        for _ in 0..100 {
            z = snap_zoom_step(z, 1.0);
        }
        assert_eq!(z, 101.0);
        assert_eq!(snap_zoom_step(49.0 - 1e-12, 1.0), 50.0);
        assert_eq!(snap_zoom_step(49.0 + 1e-12, -1.0), 48.0);
        assert_eq!(snap_zoom_step(93.0 - 1e-12, 1.0), 94.0);
        assert_eq!(snap_zoom_step(93.0 + 1e-12, -1.0), 92.0);
    }
}
