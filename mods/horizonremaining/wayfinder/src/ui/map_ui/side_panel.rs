//! Slide-out `WP` / `PL` side drawer for filtering and jumping to waypoints or players.

use mod_api::{ClientHost, DrawContext};

use crate::state::{AtlasState, SideWpKey};
use crate::ui::{
    MarkerStyle, draw_button, draw_mc_header, draw_mc_panel, draw_mc_well, draw_scrollbar,
    draw_text_input, hit, marker, translate,
};

use super::layout::{
    side_filter_rect, side_list_rect, side_list_top, side_panel_rect, side_visible_rows,
};

pub(super) fn side_waypoint_entries(
    st: &mut AtlasState,
    filter: &str,
) -> Vec<(String, u32, String, bool, f64, f64)> {
    // Cache basic `(label, color, wx, wz)` entries on `AtlasState`, matching `SideWpKey`.
    let key = SideWpKey {
        filter: filter.trim().to_lowercase(),
        viewed_dim: st.viewed_dimension.clone(),
        waypoints_rev: st.waypoints_rev,
        all_sets: st.settings.waypoints_all_sets,
        show_disabled: st.settings.show_disabled_waypoints,
    };
    let needle = key.filter.as_str();
    // Collect initials/death alongside cached label/color/pos for mini icon preview.
    let raw: Vec<(String, u32, String, bool, f64, f64)> = st
        .side_panel_waypoints()
        .into_iter()
        .map(|(wx, wz, wp, tag)| {
            let base = wp.label();
            let label = match tag {
                Some(t) => format!("{t} {base}"),
                None => base.to_owned(),
            };
            (
                label,
                wp.color,
                wp.initials.clone(),
                wp.kind.is_death(),
                wx,
                wz,
            )
        })
        .filter(|(label, _, _, _, _, _)| needle.is_empty() || label.to_lowercase().contains(needle))
        .collect();
    let cache_vals: Vec<(String, u32, f64, f64)> = raw
        .iter()
        .map(|(l, c, _, _, wx, wz)| (l.clone(), *c, *wx, *wz))
        .collect();
    st.side_wp_cache = Some((key, cache_vals));
    raw
}

pub(super) fn side_waypoint_targets(
    st: &mut AtlasState,
    filter: &str,
) -> Vec<(String, u32, f64, f64)> {
    let key = SideWpKey {
        filter: filter.trim().to_lowercase(),
        viewed_dim: st.viewed_dimension.clone(),
        waypoints_rev: st.waypoints_rev,
        all_sets: st.settings.waypoints_all_sets,
        show_disabled: st.settings.show_disabled_waypoints,
    };
    if let Some((cached_key, cached_vals)) = &st.side_wp_cache
        && *cached_key == key
    {
        return cached_vals.clone();
    }
    let needle = key.filter.as_str();
    let out: Vec<(String, u32, f64, f64)> = st
        .side_panel_waypoints()
        .into_iter()
        .map(|(wx, wz, wp, tag)| {
            let base = wp.label();
            let label = match tag {
                Some(t) => format!("{t} {base}"),
                None => base.to_owned(),
            };
            (label, wp.color, wx, wz)
        })
        .filter(|(label, _, _, _)| needle.is_empty() || label.to_lowercase().contains(needle))
        .collect();
    st.side_wp_cache = Some((key, out.clone()));
    out
}

pub(super) fn side_player_entries(
    host: &dyn ClientHost,
    st: &AtlasState,
    filter: &str,
) -> Vec<(String, f64, f64)> {
    let needle = filter.trim().to_lowercase();
    let mut entries: Vec<(String, f64, f64)> = Vec::new();
    if let Some(p) = st.capture.player {
        entries.push((
            translate(host, "wayfinder.ui.you", "You"),
            p.pos[0],
            p.pos[2],
        ));
    }
    let fallback = translate(host, "wayfinder.ui.player", "Player");
    for dot in &st.capture.radar {
        if matches!(dot.category, crate::capture::RadarCategory::Player) {
            let name = dot.name.clone().unwrap_or_else(|| fallback.clone());
            entries.push((name, dot.pos[0], dot.pos[2]));
        }
    }
    if needle.is_empty() {
        entries
    } else {
        entries
            .into_iter()
            .filter(|(name, _x, _z)| name.to_lowercase().contains(&needle))
            .collect()
    }
}

pub(super) fn draw_side_panel(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &mut AtlasState,
    mouse: [f32; 2],
    sh: f32,
    modal_open: bool,
) -> bool {
    let hover_mouse = (!modal_open).then_some(mouse);
    let wp_tab = [32.0, 4.0, 26.0, 18.0];
    let pl_tab = [60.0, 4.0, 26.0, 18.0];
    let wp_hover = draw_button(
        draw,
        wp_tab,
        "WP",
        hover_mouse,
        true,
        st.map_view.side_panel == 1,
    );
    let pl_hover = draw_button(
        draw,
        pl_tab,
        "PL",
        hover_mouse,
        true,
        st.map_view.side_panel == 2,
    );
    if wp_hover {
        let tip = translate(host, "wayfinder.tooltip.waypoints_drawer", "Waypoints list");
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    } else if pl_hover {
        let tip = translate(host, "wayfinder.tooltip.players_drawer", "Players list");
        let _ = draw.gui_tooltip(&[mod_api::Text::literal(tip)], mouse);
    }
    if st.map_view.side_panel == 0 {
        return wp_hover || pl_hover;
    }
    let panel = side_panel_rect(sh, st.map_view.cave_menu_open);
    draw_mc_panel(draw, panel, None);
    draw_mc_header(draw, panel, 18.0);
    let title = if st.map_view.side_panel == 1 {
        translate(host, "wayfinder.ui.waypoints", "Waypoints")
    } else {
        translate(host, "wayfinder.ui.players", "Players")
    };
    draw.text(&title, [panel[0] + 6.0, panel[1] + 5.0], 0xFFFF_D060, true);

    let filter_rect = side_filter_rect(panel);
    draw_text_input(
        draw,
        filter_rect,
        "",
        &st.map_view.side_filter,
        &translate(host, "wayfinder.ui.search", "Search..."),
        st.map_view.side_filter_focus,
        st.map_view.select_all,
        st.map_view.cursor,
        st.map_view.cursor_blink_at,
        0.0,
    );

    let well = side_list_rect(panel);
    draw_mc_well(draw, well);
    let row_h = 16.0;
    let list_y = side_list_top(panel);
    let visible_rows = side_visible_rows(panel, row_h);
    let filter_str = st.map_view.side_filter.clone();
    let player_pos = st.capture.player.map(|p| p.pos);
    let mut row_hover = false;

    if st.map_view.side_panel == 1 {
        let entries = side_waypoint_entries(st, &filter_str);
        let max_scroll = entries.len().saturating_sub(visible_rows);
        let scroll = st.map_view.side_panel_scroll.min(max_scroll);
        st.map_view.side_panel_scroll = scroll;
        let has_sb = entries.len() > visible_rows;
        let row_w = well[2] - 2.0 - if has_sb { 6.0 } else { 0.0 };
        if entries.is_empty() {
            draw.text(
                &translate(host, "wayfinder.ui.no_waypoints", "No waypoints"),
                [well[0] + 6.0, list_y + 5.0],
                0xFF8C_94A6,
                true,
            );
        } else {
            let clip_ok = draw
                .push_clip([well[0] + 1.0, well[1] + 1.0, well[2] - 2.0, well[3] - 2.0])
                .is_ok();
            for (i, (label, color, initials, is_death, wx, wz)) in
                entries.iter().skip(scroll).take(visible_rows).enumerate()
            {
                let r = [well[0] + 1.0, list_y + i as f32 * row_h, row_w, row_h - 1.0];
                let hov = hover_mouse.is_some_and(|m| hit(r, m));
                row_hover |= hov;
                draw.fill(
                    r,
                    if hov {
                        0xEE2B_3242
                    } else if i.is_multiple_of(2) {
                        0x8816_1922
                    } else {
                        0x8812_151C
                    },
                );
                marker(
                    draw,
                    [r[0] + 8.0, r[1] + (row_h - 1.0) * 0.5],
                    MarkerStyle {
                        color: 0xFF00_0000 | (color & 0x00FF_FFFF),
                        initials,
                        scale: 0.9,
                        death: *is_death,
                        label: None,
                        label_background: false,
                    },
                );
                let dist_str = player_pos
                    .map(|p| {
                        let dx = *wx - p[0];
                        let dz = *wz - p[2];
                        let d = (dx * dx + dz * dz).sqrt() as f32;
                        crate::i18n::format_distance(
                            d,
                            st.settings.waypoint_convert_km_at,
                            st.settings.waypoint_distance_precision,
                        )
                    })
                    .unwrap_or_default();
                let dw = if dist_str.is_empty() {
                    0.0
                } else {
                    draw.text_width(&dist_str) + 6.0
                };
                let label_x = r[0] + 15.0;
                let max_lw = (r[2] - 18.0 - dw).max(16.0);
                let lclip = draw.push_clip([label_x, r[1], max_lw, r[3]]).is_ok();
                draw.text(label, [label_x, r[1] + 4.0], 0xFFE8_ECF5, true);
                if lclip {
                    let _ = draw.pop_clip();
                }
                if !dist_str.is_empty() {
                    draw.text(
                        &dist_str,
                        [r[0] + r[2] - dw + 3.0, r[1] + 4.0],
                        0xFF9E_A6B8,
                        true,
                    );
                }
            }
            if clip_ok {
                let _ = draw.pop_clip();
            }
            if has_sb {
                draw_scrollbar(
                    draw,
                    [well[0] + well[2] - 6.0, well[1] + 1.0, 5.0, well[3] - 2.0],
                    scroll as f32,
                    visible_rows as f32,
                    entries.len() as f32,
                );
            }
        }
    } else {
        let entries = side_player_entries(host, st, &filter_str);
        let max_scroll = entries.len().saturating_sub(visible_rows);
        let scroll = st.map_view.side_panel_scroll.min(max_scroll);
        st.map_view.side_panel_scroll = scroll;
        let has_sb = entries.len() > visible_rows;
        let row_w = well[2] - 2.0 - if has_sb { 6.0 } else { 0.0 };
        if entries.is_empty() {
            draw.text(
                &translate(host, "wayfinder.ui.no_players", "No players"),
                [well[0] + 6.0, list_y + 5.0],
                0xFF8C_94A6,
                true,
            );
        } else {
            let clip_ok = draw
                .push_clip([well[0] + 1.0, well[1] + 1.0, well[2] - 2.0, well[3] - 2.0])
                .is_ok();
            for (i, (name, _wx, _wz)) in entries.iter().skip(scroll).take(visible_rows).enumerate()
            {
                let r = [well[0] + 1.0, list_y + i as f32 * row_h, row_w, row_h - 1.0];
                let hov = hover_mouse.is_some_and(|m| hit(r, m));
                row_hover |= hov;
                draw.fill(
                    r,
                    if hov {
                        0xEE2B_3242
                    } else if i.is_multiple_of(2) {
                        0x8816_1922
                    } else {
                        0x8812_151C
                    },
                );
                let lclip = draw
                    .push_clip([r[0] + 5.0, r[1], (r[2] - 8.0).max(16.0), r[3]])
                    .is_ok();
                draw.text(name, [r[0] + 5.0, r[1] + 4.0], 0xFFE8_ECF5, true);
                if lclip {
                    let _ = draw.pop_clip();
                }
            }
            if clip_ok {
                let _ = draw.pop_clip();
            }
            if has_sb {
                draw_scrollbar(
                    draw,
                    [well[0] + well[2] - 6.0, well[1] + 1.0, 5.0, well[3] - 2.0],
                    scroll as f32,
                    visible_rows as f32,
                    entries.len() as f32,
                );
            }
        }
    }
    wp_hover || pl_hover || row_hover
}
