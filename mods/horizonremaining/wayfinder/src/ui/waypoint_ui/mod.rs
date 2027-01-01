//! The waypoint browser/editor screen: pixel-art overlay card over blurred world, cached list
//! filtering/sorting, 2×8 color swatch picker, live marker preview, and details pane.

mod input;
mod layout;

pub use input::{
    char_typed, key_pressed, mouse_dragged, mouse_pressed, mouse_released, mouse_scrolled,
};

use mod_api::{ClientHost, DrawContext};

use crate::identity;
use crate::model::waypoint::{COLOR_VALUES, WaypointVisibility};
use crate::state::{AtlasState, FilteredWpKey};
use crate::ui::{
    MarkerStyle, draw_button, draw_mc_divider_v, draw_mc_header, draw_mc_panel, draw_mc_well,
    draw_scrollbar, draw_text_input, hit, marker, text_centered, translate,
};

use layout::{ROW_H, details_action_rects, edit_action_rects, layout, model_edit_rects};

pub(super) fn filtered_indices(st: &mut AtlasState) -> Vec<usize> {
    let player_block = if st.waypoint_ui.sort_mode == 1 {
        st.capture
            .player
            .map(|p| [p.pos[0].floor() as i32, p.pos[2].floor() as i32])
    } else {
        None
    };
    let key = FilteredWpKey {
        filter: st.waypoint_ui.filter.trim().to_lowercase(),
        sort_mode: st.waypoint_ui.sort_mode,
        current_set: st.waypoint_file.current_set.clone(),
        waypoints_rev: st.waypoints_rev,
        player_block,
    };
    if let Some((cached_key, cached_vals)) = &st.filtered_wp_cache
        && *cached_key == key
    {
        return cached_vals.clone();
    }
    let Some(set) = st.waypoint_file.get_set(&key.current_set) else {
        return Vec::new();
    };
    let needle = key.filter.as_str();
    let mut out: Vec<usize> = set
        .waypoints
        .iter()
        .enumerate()
        .filter(|(_, wp)| {
            needle.is_empty()
                || wp.name.to_lowercase().contains(needle)
                || wp.initials.to_lowercase().contains(needle)
        })
        .map(|(i, _)| i)
        .collect();
    match key.sort_mode {
        1 => {
            let p = st.capture.player.map(|t| t.pos).unwrap_or([0.0, 64.0, 0.0]);
            out.sort_by(|&a, &b| {
                let da = (set.waypoints[a].x as f64 - p[0]).powi(2)
                    + (set.waypoints[a].z as f64 - p[2]).powi(2);
                let db = (set.waypoints[b].x as f64 - p[0]).powi(2)
                    + (set.waypoints[b].z as f64 - p[2]).powi(2);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        2 => out.sort_by(|&a, &b| {
            set.waypoints[a]
                .name
                .to_lowercase()
                .cmp(&set.waypoints[b].name.to_lowercase())
        }),
        3 => out.sort_by_key(|&i| set.waypoints[i].color & 0x00FF_FFFF),
        _ => {}
    }
    st.filtered_wp_cache = Some((key, out.clone()));
    out
}

fn sort_label_key(mode: u8) -> (&'static str, &'static str) {
    match mode {
        1 => ("wayfinder.sort.dist", "Dist"),
        2 => ("wayfinder.sort.az", "A-Z"),
        3 => ("wayfinder.sort.color", "Color"),
        _ => ("wayfinder.sort.order", "Order"),
    }
}

fn error_label(host: &dyn ClientHost, key: &str) -> String {
    match key {
        "wayfinder.error.invalid_x" => translate(host, key, "Invalid X"),
        "wayfinder.error.invalid_y" => translate(host, key, "Invalid Y"),
        "wayfinder.error.invalid_z" => translate(host, key, "Invalid Z"),
        "wayfinder.error.invalid_yaw" => translate(host, key, "Invalid yaw"),
        _ => key.to_owned(),
    }
}

pub(super) fn cycle_set(host: &dyn ClientHost, st: &mut AtlasState, delta: i32) {
    let count = st.waypoint_file.sets.len();
    if count == 0 {
        return;
    }
    let idx = st.waypoint_file.current_set_index() as i32;
    let next = (idx + delta).rem_euclid(count as i32) as usize;
    st.waypoint_file.current_set = st.waypoint_file.sets[next].name.clone();
    st.waypoint_ui.selected = None;
    st.waypoint_ui.editing = None;
    st.waypoint_ui.delete_armed = None;
    st.waypoint_ui.scroll = 0.0;
    st.waypoint_ui.select_all = false;
    st.waypoint_ui.cursor = 0;
    st.mark_waypoints_dirty();
    let name = st.waypoint_file.current_set.clone();
    let msg = crate::i18n::tr_args(host, "wayfinder.msg.set_switched", "Set: {0}", &[&name]);
    st.waypoint_ui.set_message(msg);
}

pub fn draw(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &mut AtlasState,
    mouse: [f32; 2],
) {
    let [sw, sh] = draw.size();
    // Blurred live 3D world behind a dark translucent veil for an authentic overlay feel.
    draw.blur_behind();
    draw.fill([0.0, 0.0, sw, sh], 0x6600_0000);
    let l = layout(sw, sh);
    let compact = l.card[3] < 280.0;
    let pad = if compact { 6.0 } else { 8.0 };

    draw_mc_panel(draw, l.card, None);
    draw_mc_header(draw, l.card, l.header_h);
    draw_mc_divider_v(draw, l.divider_x, l.left[1], l.left[3]);

    // Unified header bar: pin icon, title, dimension/map badge, close button.
    let icon_sz = if compact { 12.0 } else { 14.0 };
    let icon_y = l.card[1] + ((l.header_h - icon_sz) * 0.5).floor().max(2.0);
    draw.sprite(
        crate::render::texture::UI_ICONS_TEXTURE_ID,
        crate::embedded_sheets::ICON_WAYPOINTS,
        [l.card[0] + 6.0, icon_y, icon_sz, icon_sz],
        Some(0xFFFF_D060),
    );
    let title = translate(host, "wayfinder.ui.waypoints", "Waypoints");
    let title_x = l.card[0] + 8.0 + icon_sz;
    let title_y = l.card[1] + ((l.header_h - 8.0) * 0.5).floor().max(3.0);
    draw.text(&title, [title_x, title_y], 0xFFFF_FFFF, true);
    let title_w = draw.text_width(&title);
    if !st.dimension.is_empty() {
        let dim_label = identity::dimension_label_tr(host, &st.dimension);
        let badge = if !st.dim_config.map_name().is_empty() {
            format!("{dim_label} · {}", st.dim_config.map_name())
        } else {
            dim_label
        };
        let bw = draw.text_width(&badge) + 8.0;
        let bx = title_x + title_w + 8.0;
        if bx + bw + 8.0 < l.close_btn[0] {
            let bh = (l.header_h - 6.0).max(11.0);
            let by = l.card[1] + ((l.header_h - bh) * 0.5).floor().max(2.0);
            draw.fill([bx, by, bw, bh], 0x8810_1218);
            draw.fill([bx, by, bw, 1.0], 0xFF3E_4452);
            draw.fill([bx, by + bh - 1.0, bw, 1.0], 0xFF3E_4452);
            draw.text(
                &badge,
                [bx + 4.0, by + ((bh - 8.0) * 0.5).max(1.0)],
                0xFF9E_B0D6,
                false,
            );
        }
    }
    let close_hov = draw_button(draw, l.close_btn, "×", Some(mouse), true, false);

    // --- Left panel: set bar, filter, list well, action buttons ---
    draw_button(draw, l.prev_set, "<", Some(mouse), true, false);
    let new_set_hov = draw_button(draw, l.new_set, "+", Some(mouse), true, false);
    let rename_hov = draw_button(
        draw,
        l.rename_set,
        "R",
        Some(mouse),
        true,
        st.waypoint_ui.set_rename_editing,
    );
    let del_set_hov = draw_button(
        draw,
        l.delete_set,
        "-",
        Some(mouse),
        st.waypoint_file.sets.len() > 1,
        st.waypoint_ui.set_delete_armed,
    );
    draw_button(draw, l.next_set, ">", Some(mouse), true, false);

    let set_field_rect = layout::set_rename_field_rect(&l);
    if st.waypoint_ui.set_rename_editing {
        draw_text_input(
            draw,
            set_field_rect,
            "",
            &st.waypoint_ui.set_rename_text,
            "",
            true,
            st.waypoint_ui.select_all,
            st.waypoint_ui.cursor,
            st.waypoint_ui.cursor_blink_at,
            0.0,
        );
    } else {
        draw.fill(set_field_rect, 0x8810_1218);
        let set_clip = draw.push_clip(set_field_rect).is_ok();
        let center_x = set_field_rect[0] + set_field_rect[2] * 0.5;
        let ty = set_field_rect[1] + ((set_field_rect[3] - 8.0) * 0.5).max(1.0);
        text_centered(
            draw,
            &st.waypoint_file.current_set,
            center_x,
            ty,
            0xFFFF_D060,
            true,
        );
        if set_clip {
            let _ = draw.pop_clip();
        }
    }

    let has_filter = !st.waypoint_ui.filter.is_empty();
    let clear_reserve = if has_filter {
        l.filter_clear_btn[2] + 3.0
    } else {
        0.0
    };
    draw_text_input(
        draw,
        l.filter,
        "",
        &st.waypoint_ui.filter,
        &translate(host, "wayfinder.ui.search", "Search..."),
        st.waypoint_ui.filter_focus && !st.waypoint_ui.set_rename_editing,
        st.waypoint_ui.select_all,
        st.waypoint_ui.cursor,
        st.waypoint_ui.cursor_blink_at,
        clear_reserve,
    );
    if has_filter {
        let chov = hit(l.filter_clear_btn, mouse);
        draw.fill(
            l.filter_clear_btn,
            if chov { 0xCC4A_2226 } else { 0x9928_2C36 },
        );
        text_centered(
            draw,
            "×",
            l.filter_clear_btn[0] + l.filter_clear_btn[2] * 0.5,
            l.filter_clear_btn[1] + ((l.filter_clear_btn[3] - 8.0) * 0.5).max(1.0),
            if chov { 0xFFFF_B0B0 } else { 0xFFC0_C6D4 },
            false,
        );
    }
    let (sort_key, sort_fallback) = sort_label_key(st.waypoint_ui.sort_mode);
    draw_button(
        draw,
        l.sort_btn,
        &translate(host, sort_key, sort_fallback),
        Some(mouse),
        true,
        st.waypoint_ui.sort_mode != 0,
    );

    let indices = filtered_indices(st);
    draw_mc_well(draw, l.list);
    let inner_list = [
        l.list[0] + 1.0,
        l.list[1] + 1.0,
        (l.list[2] - 2.0).max(10.0),
        (l.list[3] - 2.0).max(10.0),
    ];
    let rows_visible = (inner_list[3] / ROW_H).floor().max(1.0) as usize;
    let total_rows = indices.len();
    let has_scrollbar = total_rows > rows_visible;
    let row_right_pad = if has_scrollbar { 6.0 } else { 0.0 };
    let max_scroll = total_rows.saturating_sub(rows_visible) as f32;
    st.waypoint_ui.scroll = st.waypoint_ui.scroll.clamp(0.0, max_scroll);

    let clipped = draw.push_clip(inner_list).is_ok();
    let start = st.waypoint_ui.scroll.floor() as usize;
    let offset = (st.waypoint_ui.scroll - start as f32) * ROW_H;
    let set = st.waypoint_file.get_set(&st.waypoint_file.current_set);
    for (row, &actual) in indices.iter().enumerate().skip(start) {
        let y = inner_list[1] + (row - start) as f32 * ROW_H - offset;
        if y > inner_list[1] + inner_list[3] {
            break;
        }
        if y + ROW_H < inner_list[1] {
            continue;
        }
        let Some(wp) = set.and_then(|s| s.waypoints.get(actual)) else {
            continue;
        };
        let row_rect = [
            inner_list[0],
            y,
            (inner_list[2] - row_right_pad).max(16.0),
            ROW_H - 1.0,
        ];
        let selected = st.waypoint_ui.selected == Some(actual);
        let hovered = hit(inner_list, mouse) && hit(row_rect, mouse);
        let fill = if selected {
            0xEE22_3852
        } else if hovered {
            0xEE25_2A36
        } else if row.is_multiple_of(2) {
            0x8816_1922
        } else {
            0x8812_151C
        };
        draw.fill(row_rect, fill);
        let wp_rgb = wp.color & 0x00FF_FFFF;
        if selected {
            draw.fill([row_rect[0], y, 2.0, ROW_H - 1.0], 0xFF7B_A4FF);
        }
        // Mini 9×9 marker preview icon showing initials or skull.
        marker(
            draw,
            [row_rect[0] + 9.0, y + (ROW_H - 1.0) * 0.5],
            MarkerStyle {
                color: if wp.disabled {
                    0x7300_0000 | wp_rgb
                } else {
                    0xFF00_0000 | wp_rgb
                },
                initials: &wp.initials,
                scale: 1.0,
                death: wp.kind.is_death(),
                label: None,
                label_background: false,
            },
        );
        let name_color = if wp.disabled {
            0xFF88_8F9E
        } else {
            0xFFFF_FFFF
        };
        let mut label = wp.name.clone();
        if wp.kind.is_death() {
            label.push_str(&translate(host, "wayfinder.ui.death_tag", " [death]"));
        } else if wp.visibility == WaypointVisibility::Global {
            label.push_str(&translate(host, "wayfinder.ui.global_tag", " [G]"));
        }
        let right_text = if row_rect[2] < 165.0 {
            st.capture
                .player
                .map(|track| {
                    let dx = wp.x as f64 + 0.5 - track.pos[0];
                    let dz = wp.z as f64 + 0.5 - track.pos[2];
                    let dist = (dx * dx + dz * dz).sqrt() as f32;
                    crate::i18n::format_distance(
                        dist,
                        st.settings.waypoint_convert_km_at,
                        st.settings.waypoint_distance_precision,
                    )
                })
                .unwrap_or_default()
        } else {
            let mut parts = String::new();
            if let Some(track) = st.capture.player {
                let dx = wp.x as f64 + 0.5 - track.pos[0];
                let dz = wp.z as f64 + 0.5 - track.pos[2];
                let dist = (dx * dx + dz * dz).sqrt() as f32;
                parts.push_str(&crate::i18n::format_distance(
                    dist,
                    st.settings.waypoint_convert_km_at,
                    st.settings.waypoint_distance_precision,
                ));
            }
            if st.settings.waypoint_coords {
                if !parts.is_empty() {
                    parts.push(' ');
                }
                let ys = if wp.y_included {
                    wp.y.to_string()
                } else {
                    "~".to_owned()
                };
                parts.push_str(&format!("({} {ys} {})", wp.x, wp.z));
            }
            parts
        };
        let cw = if right_text.is_empty() {
            0.0
        } else {
            draw.text_width(&right_text) + 6.0
        };
        let name_x = row_rect[0] + 17.0;
        let name_max_w = (row_rect[2] - 20.0 - cw).max(16.0);
        let name_clip = draw.push_clip([name_x, y, name_max_w, ROW_H - 1.0]).is_ok();
        draw.text(&label, [name_x, y + 5.0], name_color, true);
        if name_clip {
            let _ = draw.pop_clip();
        }
        if !right_text.is_empty() {
            draw.text(
                &right_text,
                [row_rect[0] + row_rect[2] - cw + 3.0, y + 5.0],
                if wp.disabled {
                    0xFF66_6D7A
                } else {
                    0xFF9E_A6B8
                },
                true,
            );
        }
    }
    if clipped {
        let _ = draw.pop_clip();
    }
    if has_scrollbar {
        let track = [
            inner_list[0] + inner_list[2] - 5.0,
            inner_list[1],
            5.0,
            inner_list[3],
        ];
        draw_scrollbar(
            draw,
            track,
            st.waypoint_ui.scroll,
            rows_visible as f32,
            total_rows as f32,
        );
    }
    if indices.is_empty() {
        text_centered(
            draw,
            &translate(host, "wayfinder.ui.no_waypoints", "No waypoints"),
            inner_list[0] + inner_list[2] * 0.5,
            inner_list[1] + 12.0,
            0xFF8C_94A6,
            true,
        );
    }

    let left_del_armed = st.waypoint_ui.delete_armed.is_some();
    let del_label = if left_del_armed {
        translate(host, "wayfinder.ui.delete_confirm", "Delete?")
    } else {
        translate(host, "wayfinder.ui.delete", "Delete")
    };
    let back_label = if st.waypoint_ui.return_to_map {
        translate(host, "wayfinder.ui.back", "Back")
    } else {
        translate(host, "wayfinder.ui.close", "Close")
    };
    draw_button(
        draw,
        l.btn_new,
        &translate(host, "wayfinder.ui.new", "New"),
        Some(mouse),
        true,
        st.waypoint_ui
            .editing
            .as_ref()
            .is_some_and(|e| e.index.is_none()),
    );
    draw_button(
        draw,
        l.btn_delete,
        &del_label,
        Some(mouse),
        st.waypoint_ui.selected.is_some() || st.waypoint_ui.editing.is_some(),
        left_del_armed,
    );
    draw_button(
        draw,
        l.btn_teleport,
        &translate(host, "wayfinder.ui.teleport", "Teleport"),
        Some(mouse),
        st.waypoint_ui.selected.is_some() || st.waypoint_ui.editing.is_some(),
        false,
    );
    draw_button(
        draw,
        l.btn_settings,
        &translate(host, "wayfinder.ui.settings", "Settings"),
        Some(mouse),
        true,
        false,
    );
    draw_button(draw, l.btn_back, &back_label, Some(mouse), true, false);
    draw_button(
        draw,
        l.btn_share,
        &translate(host, "wayfinder.ui.share", "Share"),
        Some(mouse),
        st.waypoint_ui.selected.is_some() || st.waypoint_ui.editing.is_some(),
        false,
    );

    // --- Right panel: editor / details ---
    let rx = l.right[0] + pad;
    let ry = l.right[1] + pad;
    let mut tilde_hover = false;
    let mut swatch_hover = false;
    let mut edit_ctrl_hover = false;

    if let Some(edit) = &st.waypoint_ui.editing {
        draw.text(
            &translate(host, "wayfinder.ui.edit_waypoint", "Waypoint editor"),
            [rx, ry],
            0xFFFF_D060,
            true,
        );
        // Live marker preview badge in top-right of the editor pane.
        let prev_cx = l.right[0] + l.right[2] - pad - 10.0;
        let prev_cy = ry + 4.0;
        draw.fill([prev_cx - 8.0, prev_cy - 8.0, 16.0, 16.0], 0xAA0D_0F14);
        marker(
            draw,
            [prev_cx, prev_cy],
            MarkerStyle {
                color: 0xFF00_0000 | (edit.wp.color & 0x00FF_FFFF),
                initials: &edit.wp.initials,
                scale: 1.15,
                death: edit.wp.kind.is_death(),
                label: None,
                label_background: false,
            },
        );

        let rects = model_edit_rects(&l);
        let text_focus = !st.waypoint_ui.filter_focus && !st.waypoint_ui.set_rename_editing;
        let f = edit.field;
        let lbl_pad = ((rects.field_h - 8.0) * 0.5).max(1.0);
        let field_labels = [
            translate(host, "wayfinder.ui.name", "Name"),
            translate(host, "wayfinder.ui.initials", "Initials"),
            translate(host, "wayfinder.ui.x", "X"),
            translate(host, "wayfinder.ui.y", "Y"),
            translate(host, "wayfinder.ui.z", "Z"),
            translate(host, "wayfinder.ui.yaw", "Yaw"),
        ];
        for (i, (row_rect, _)) in rects.fields.iter().enumerate() {
            draw.text(
                &field_labels[i],
                [rx, row_rect[1] + lbl_pad],
                0xFFD0_D6E2,
                true,
            );
            let target_rect = if i == 3 { rects.y_field } else { *row_rect };
            let focused = text_focus && f == i;
            draw_text_input(
                draw,
                target_rect,
                "",
                edit.field_text(i),
                "",
                focused,
                focused && st.waypoint_ui.select_all,
                st.waypoint_ui.cursor,
                st.waypoint_ui.cursor_blink_at,
                0.0,
            );
            if i == 3 {
                tilde_hover = draw_button(
                    draw,
                    rects.tilde_btn,
                    "~",
                    Some(mouse),
                    true,
                    edit.y_text.trim() == "~",
                );
            }
        }

        // 2×8 pixel-art color swatch grid.
        draw.text(
            &translate(host, "wayfinder.ui.color", "Color"),
            [rx, rects.color_label_y + 2.0],
            0xFFD0_D6E2,
            true,
        );
        let active_rgb = edit.wp.color & 0x00FF_FFFF;
        for (idx, &sw_rect) in rects.color_swatches.iter().enumerate() {
            let rgb = COLOR_VALUES[idx];
            let selected = active_rgb == rgb;
            let hov = hit(sw_rect, mouse);
            if hov {
                swatch_hover = true;
            }
            let border = if selected {
                0xFFFF_FFFF
            } else if hov {
                0xFFC8_D0E0
            } else {
                0xFF0A_0B0E
            };
            draw.fill(sw_rect, border);
            let inset = if selected { 2.0 } else { 1.0 };
            draw.fill(
                [
                    sw_rect[0] + inset,
                    sw_rect[1] + inset,
                    (sw_rect[2] - inset * 2.0).max(2.0),
                    (sw_rect[3] - inset * 2.0).max(2.0),
                ],
                0xFF00_0000 | rgb,
            );
        }

        // Visibility, state, and rotate-on-teleport buttons.
        let ctrl_pad = ((rects.ctrl_h - 8.0) * 0.5).max(1.0);
        draw.text(
            &translate(host, "wayfinder.ui.visibility", "Visibility"),
            [rx, rects.visibility[1] + ctrl_pad],
            0xFFD0_D6E2,
            true,
        );
        let v_label = match edit.wp.visibility {
            WaypointVisibility::Local => translate(host, "wayfinder.ui.local", "Local"),
            WaypointVisibility::Global => translate(host, "wayfinder.ui.global", "Global"),
        };
        edit_ctrl_hover |= draw_button(
            draw,
            rects.visibility,
            &v_label,
            Some(mouse),
            !edit.wp.kind.is_death(),
            edit.wp.visibility == WaypointVisibility::Global,
        );
        let dis_label = if edit.wp.disabled {
            translate(host, "wayfinder.ui.disabled", "Disabled")
        } else {
            translate(host, "wayfinder.ui.enabled", "Enabled")
        };
        edit_ctrl_hover |= draw_button(
            draw,
            rects.disabled,
            &dis_label,
            Some(mouse),
            true,
            edit.wp.disabled,
        );

        let rot_label = if edit.wp.rotate_on_tp {
            translate(host, "wayfinder.ui.rotate_tp_on", "Rotate on teleport: on")
        } else {
            translate(
                host,
                "wayfinder.ui.rotate_tp_off",
                "Rotate on teleport: off",
            )
        };
        edit_ctrl_hover |= draw_button(
            draw,
            rects.rotate,
            &rot_label,
            Some(mouse),
            true,
            edit.wp.rotate_on_tp,
        );

        if let Some(err) = &edit.error {
            let err_msg = error_label(host, err);
            let ew = (draw.text_width(&err_msg) + 8.0).min(l.right[2] - pad * 2.0);
            draw.fill([rx, rects.error_y, ew, 11.0], 0xCC3A_1212);
            draw.fill([rx, rects.error_y, ew, 1.0], 0xFFFF_5C5C);
            draw.text(&err_msg, [rx + 4.0, rects.error_y + 2.0], 0xFFFF_9090, true);
        }

        let (save_btn, cancel_btn, delete_btn) = edit_action_rects(&l, edit.error.is_some());
        edit_ctrl_hover |= draw_button(
            draw,
            save_btn,
            &translate(host, "wayfinder.ui.save", "Save"),
            Some(mouse),
            true,
            false,
        );
        edit_ctrl_hover |= draw_button(
            draw,
            cancel_btn,
            &translate(host, "wayfinder.ui.cancel", "Cancel"),
            Some(mouse),
            true,
            false,
        );
        let del_armed = edit
            .index
            .is_some_and(|i| st.waypoint_ui.delete_armed.as_ref() == Some(&(edit.set.clone(), i)));
        let r_del_lbl = if del_armed {
            translate(host, "wayfinder.ui.delete_confirm", "Delete?")
        } else {
            translate(host, "wayfinder.ui.delete", "Delete")
        };
        edit_ctrl_hover |= draw_button(
            draw,
            delete_btn,
            &r_del_lbl,
            Some(mouse),
            edit.index.is_some(),
            del_armed,
        );
    } else if let Some(selected) = st.waypoint_ui.selected {
        let wp_opt = st
            .waypoint_file
            .get_set(&st.waypoint_file.current_set)
            .and_then(|s| s.waypoints.get(selected))
            .cloned();
        if let Some(wp) = wp_opt {
            draw.text(
                &translate(host, "wayfinder.ui.edit_waypoint", "Waypoint editor"),
                [rx, ry],
                0xFFFF_D060,
                true,
            );
            let card_y = ry + if compact { 14.0 } else { 18.0 };
            let box_sz = 24.0;
            draw.fill([rx, card_y, box_sz, box_sz], 0xCC0D_0F14);
            draw.fill([rx, card_y, box_sz, 1.0], 0xFF3E_4452);
            draw.fill([rx, card_y + box_sz - 1.0, box_sz, 1.0], 0xFF3E_4452);
            marker(
                draw,
                [rx + box_sz * 0.5, card_y + box_sz * 0.5],
                MarkerStyle {
                    color: 0xFF00_0000 | (wp.color & 0x00FF_FFFF),
                    initials: &wp.initials,
                    scale: 1.8,
                    death: wp.kind.is_death(),
                    label: None,
                    label_background: false,
                },
            );
            draw.text(
                wp.label(),
                [rx + box_sz + 8.0, card_y + 2.0],
                0xFFFF_FFFF,
                true,
            );
            let y_str = if wp.y_included {
                wp.y.to_string()
            } else {
                "~".to_owned()
            };
            let dist_str = st
                .capture
                .player
                .map(|track| {
                    let dx = wp.x as f64 + 0.5 - track.pos[0];
                    let dz = wp.z as f64 + 0.5 - track.pos[2];
                    let dist = (dx * dx + dz * dz).sqrt() as f32;
                    format!(
                        "  ·  {}",
                        crate::i18n::format_distance(
                            dist,
                            st.settings.waypoint_convert_km_at,
                            st.settings.waypoint_distance_precision,
                        )
                    )
                })
                .unwrap_or_default();
            draw.text(
                &format!("X: {}  Y: {y_str}  Z: {}{dist_str}", wp.x, wp.z),
                [rx + box_sz + 8.0, card_y + 13.0],
                0xFFB8_C0D0,
                true,
            );
            let badges_y = card_y + box_sz + if compact { 6.0 } else { 10.0 };
            let v_badge = match wp.visibility {
                WaypointVisibility::Local => translate(host, "wayfinder.ui.local", "Local"),
                WaypointVisibility::Global => translate(host, "wayfinder.ui.global", "Global"),
            };
            let s_badge = if wp.disabled {
                translate(host, "wayfinder.ui.disabled", "Disabled")
            } else {
                translate(host, "wayfinder.ui.enabled", "Enabled")
            };
            let mut bx = rx;
            for (txt, fg, bg) in [
                (v_badge, 0xFFB0_D4FF, 0x991A_2A40),
                (
                    s_badge,
                    if wp.disabled {
                        0xFFFF_A0A0
                    } else {
                        0xFF9E_F09E
                    },
                    if wp.disabled {
                        0x9938_1818
                    } else {
                        0x9918_3818
                    },
                ),
            ] {
                let bw = draw.text_width(&txt) + 8.0;
                draw.fill([bx, badges_y, bw, 12.0], bg);
                draw.text(&txt, [bx + 4.0, badges_y + 2.0], fg, false);
                bx += bw + 4.0;
            }
            let (d_edit, d_tp, d_share) = details_action_rects(&l, compact);
            edit_ctrl_hover |= draw_button(
                draw,
                d_edit,
                &translate(host, "wayfinder.ui.edit", "Edit"),
                Some(mouse),
                true,
                false,
            );
            edit_ctrl_hover |= draw_button(
                draw,
                d_tp,
                &translate(host, "wayfinder.ui.teleport", "Teleport"),
                Some(mouse),
                true,
                false,
            );
            edit_ctrl_hover |= draw_button(
                draw,
                d_share,
                &translate(host, "wayfinder.ui.share", "Share"),
                Some(mouse),
                true,
                false,
            );
        }
    } else {
        draw.text(
            &translate(host, "wayfinder.ui.edit_waypoint", "Waypoint editor"),
            [rx, ry],
            0xFFFF_D060,
            true,
        );
        draw.text(
            &translate(
                host,
                "wayfinder.ui.select_waypoint",
                "Select a waypoint or create a new one.",
            ),
            [rx, ry + 18.0],
            0xFF9E_A6B8,
            true,
        );
    }

    // Status message and error pill positioned cleanly just below the card (or near bottom edge).
    let status_y = (l.card[1] + l.card[3] + 4.0).min((sh - 13.0).max(4.0));
    if let Some(err) = st.active_error() {
        let tw = draw.text_width(err) + 10.0;
        let sx = (sw - tw) * 0.5;
        draw.fill([sx, status_y - 1.0, tw, 11.0], 0xCC3A_1212);
        text_centered(draw, err, sw * 0.5, status_y + 1.0, 0xFFFF_9090, true);
    } else if let Some(msg) = st.waypoint_ui.visible_message() {
        let tw = draw.text_width(msg) + 10.0;
        let sx = (sw - tw) * 0.5;
        draw.fill([sx, status_y - 1.0, tw, 11.0], 0xCC12_2B18);
        text_centered(draw, msg, sw * 0.5, status_y + 1.0, 0xFF90_FF9A, true);
    }

    if new_set_hov {
        let tip = translate(host, "wayfinder.tooltip.new_set", "New waypoint set");
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    } else if rename_hov {
        let tip = translate(host, "wayfinder.tooltip.rename_set", "Rename waypoint set");
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    } else if del_set_hov {
        let tip = translate(host, "wayfinder.tooltip.delete_set", "Delete waypoint set");
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    } else if tilde_hover {
        let tip = translate(
            host,
            "wayfinder.tooltip.y_tilde",
            "Ignore Y and use the player's height",
        );
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    }

    let edit_rects = st
        .waypoint_ui
        .editing
        .is_some()
        .then(|| model_edit_rects(&l));
    let over_text = hit(l.filter, mouse)
        || (st.waypoint_ui.set_rename_editing && hit(set_field_rect, mouse))
        || edit_rects.as_ref().is_some_and(|rects| {
            rects.fields.iter().any(|(r, idx)| {
                let target = if *idx == 3 { rects.y_field } else { *r };
                hit(target, mouse)
            })
        });
    let over_chat_prompt = !st.pending_chat_waypoints.is_empty()
        && hit(
            crate::ui::chat_prompt_layout(sw, sh, st.screen_mode).0,
            mouse,
        );
    let cursor = if over_text && !(has_filter && hit(l.filter_clear_btn, mouse)) {
        mod_api::CursorShape::Ibeam
    } else if close_hov
        || swatch_hover
        || edit_ctrl_hover
        || tilde_hover
        || over_chat_prompt
        || (has_filter && hit(l.filter_clear_btn, mouse))
        || hit(l.list, mouse)
        || hit(l.prev_set, mouse)
        || hit(l.new_set, mouse)
        || hit(l.rename_set, mouse)
        || hit(l.delete_set, mouse)
        || hit(l.next_set, mouse)
        || hit(l.sort_btn, mouse)
        || hit(l.btn_new, mouse)
        || hit(l.btn_delete, mouse)
        || hit(l.btn_teleport, mouse)
        || hit(l.btn_settings, mouse)
        || hit(l.btn_back, mouse)
        || hit(l.btn_share, mouse)
    {
        mod_api::CursorShape::PointingHand
    } else {
        mod_api::CursorShape::Arrow
    };
    crate::ui::draw_chat_prompt(host, draw, st, mouse);
    draw.request_cursor(cursor);
}
