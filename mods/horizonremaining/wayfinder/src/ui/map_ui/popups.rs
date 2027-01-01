//! Popups and overlay menus for the world map screen: cave mode, maps menu, controls, context menu.

use mod_api::{ClientHost, DrawContext};

use crate::identity;
use crate::model::selection::{FULL_CAVE_LAYER, SURFACE_LAYER, SelectionMode};
use crate::state::AtlasState;
use crate::ui::{
    ContextAction, draw_button, draw_mc_header, draw_mc_panel, draw_mc_well, draw_scrollbar,
    draw_text_input, key_short_name, text_centered, translate,
};

use super::layout::{cave_popup_layout, context_layout_sized, maps_layout};

fn cave_label(host: &dyn ClientHost, st: &AtlasState) -> String {
    let mode = if !st.settings.cave_mode_allowed {
        0
    } else {
        st.dim_config.cave_mode_type
    };
    match mode {
        0 => translate(host, "wayfinder.ui.cave_off", "Cave: Off"),
        1 => translate(host, "wayfinder.ui.cave_on", "Cave: On"),
        _ => translate(host, "wayfinder.ui.cave_full", "Cave: Full"),
    }
}

pub(super) fn draw_cave_popup(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    mouse: [f32; 2],
    sh: f32,
) {
    let l = cave_popup_layout(sh);
    draw_mc_panel(draw, l.panel, None);
    draw_button(
        draw,
        l.mode_btn,
        &cave_label(host, st),
        Some(mouse),
        true,
        st.dim_config.cave_mode_type != 0,
    );
    let top_text = match st.dim_config.cave_mode_start {
        Some(y) => crate::i18n::tr_args(
            host,
            "wayfinder.ui.cave_top_y",
            "Top Y: {0}",
            &[&y.to_string()],
        ),
        None if st.layer != SURFACE_LAYER && st.layer != FULL_CAVE_LAYER => format!(
            "{}: {} (Y={})",
            translate(host, "wayfinder.ui.top_y", "Top Y"),
            translate(host, "wayfinder.option.size.auto", "Auto"),
            st.layer
        ),
        None => format!(
            "{}: {}",
            translate(host, "wayfinder.ui.top_y", "Top Y"),
            translate(host, "wayfinder.option.size.auto", "Auto")
        ),
    };
    text_centered(
        draw,
        &top_text,
        l.panel[0] + l.panel[2] / 2.0,
        l.panel[1] + 32.0,
        0xFFFF_D060,
        true,
    );
    draw_button(
        draw,
        l.auto_btn,
        &translate(host, "wayfinder.option.size.auto", "Auto"),
        Some(mouse),
        true,
        st.dim_config.cave_mode_start.is_none(),
    );
    draw_button(draw, l.m16_btn, "-16", Some(mouse), true, false);
    draw_button(draw, l.m1_btn, "-1", Some(mouse), true, false);
    draw_button(draw, l.p1_btn, "+1", Some(mouse), true, false);
    draw_button(draw, l.p16_btn, "+16", Some(mouse), true, false);
}

fn selection_mode_label(host: &dyn ClientHost, mode: SelectionMode) -> String {
    match mode {
        SelectionMode::Single => translate(host, "wayfinder.option.selection.single", "Single"),
        SelectionMode::Manual => translate(host, "wayfinder.option.selection.manual", "Manual"),
        SelectionMode::WorldSpawn => translate(
            host,
            "wayfinder.option.selection.world_spawn",
            "World spawn",
        ),
    }
}

pub(super) fn draw_maps_menu(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    mouse: [f32; 2],
    sw: f32,
    sh: f32,
) {
    let live_view = st.is_viewing_live_dimension();
    let cfg = if live_view {
        &st.dim_config
    } else {
        &st.viewed_dim_config
    };
    draw.fill([0.0, 0.0, sw, sh], 0x8800_0000);
    let l = maps_layout(sw, sh, cfg.maps.len());
    draw_mc_panel(draw, l.panel, None);
    draw_mc_header(draw, l.panel, l.header_h);
    text_centered(
        draw,
        &translate(host, "wayfinder.ui.select_map", "World maps"),
        l.panel[0] + l.panel[2] / 2.0,
        l.panel[1] + ((l.header_h - 8.0) * 0.5).floor().max(4.0),
        0xFFFF_D060,
        true,
    );
    let dim_label = format!(
        "{}: {}",
        translate(host, "wayfinder.ui.dimension", "Dimension"),
        identity::dimension_label_tr(host, &st.viewed_dimension)
    );
    draw_button(draw, l.dim_btn, &dim_label, Some(mouse), true, false);
    let mode_label = format!(
        "{}: {}",
        translate(host, "wayfinder.ui.selection_mode", "Selection mode"),
        selection_mode_label(host, cfg.mode)
    );
    draw_button(draw, l.mode_btn, &mode_label, Some(mouse), live_view, false);
    if st.map_view.slime_seed_editing {
        let prefix = format!(
            "{}: ",
            translate(host, "wayfinder.ui.slime_seed", "Slime seed")
        );
        draw_text_input(
            draw,
            l.slime_btn,
            &prefix,
            &st.map_view.slime_seed_text,
            "",
            true,
            st.map_view.select_all,
            st.map_view.cursor,
            st.map_view.cursor_blink_at,
            0.0,
        );
    } else {
        let slime_label = format!(
            "{}: {}",
            translate(host, "wayfinder.ui.slime_seed", "Slime seed"),
            st.config
                .slime_seed
                .map(|v| v.to_string())
                .unwrap_or_else(|| translate(host, "wayfinder.ui.none", "none"))
        );
        draw_button(draw, l.slime_btn, &slime_label, Some(mouse), true, false);
    }
    if st.map_view.tp_cmd_editing {
        let prefix = format!("{}: ", translate(host, "wayfinder.ui.tp_edit", "TP"));
        draw_text_input(
            draw,
            l.tp_btn,
            &prefix,
            &st.map_view.tp_cmd_text,
            "",
            true,
            st.map_view.select_all,
            st.map_view.cursor,
            st.map_view.cursor_blink_at,
            0.0,
        );
    } else {
        let tp_label = format!(
            "{}: {}",
            translate(host, "wayfinder.ui.tp_command", "TP command"),
            st.config.tp_command
        );
        draw_button(draw, l.tp_btn, &tp_label, Some(mouse), true, false);
    }
    draw_mc_well(draw, l.list_well);
    let max_scroll = cfg.maps.len().saturating_sub(l.rows.len());
    let scroll = st.map_view.map_menu_scroll.min(max_scroll);
    for (i, rect) in l.rows.iter().enumerate() {
        let Some(meta) = cfg.maps.get(scroll + i) else {
            continue;
        };
        let selected = meta.id == cfg.map_id();
        if live_view && selected && st.map_view.map_rename_editing {
            draw_text_input(
                draw,
                *rect,
                "",
                &st.map_view.map_rename_text,
                "",
                true,
                st.map_view.select_all,
                st.map_view.cursor,
                st.map_view.cursor_blink_at,
                0.0,
            );
        } else {
            let label = format!("{} ({})", meta.name, meta.id);
            draw_button(draw, *rect, &label, Some(mouse), live_view, selected);
        }
    }
    if cfg.maps.len() > l.rows.len() {
        let track = [
            l.list_well[0] + l.list_well[2] - 6.0,
            l.list_well[1] + 2.0,
            5.0,
            (l.list_well[3] - 4.0).max(8.0),
        ];
        draw_scrollbar(
            draw,
            track,
            scroll as f32,
            l.rows.len() as f32,
            cfg.maps.len() as f32,
        );
    }
    draw_button(
        draw,
        l.new_btn,
        &translate(host, "wayfinder.ui.new", "New"),
        Some(mouse),
        live_view,
        false,
    );
    draw_button(
        draw,
        l.rename_btn,
        &translate(host, "wayfinder.ui.rename", "Rename"),
        Some(mouse),
        live_view,
        live_view && st.map_view.map_rename_editing,
    );
    let delete_label = if st.map_view.map_delete_armed {
        translate(host, "wayfinder.ui.delete_confirm", "Delete?")
    } else {
        translate(host, "wayfinder.ui.delete", "Delete")
    };
    draw_button(
        draw,
        l.delete_btn,
        &delete_label,
        Some(mouse),
        live_view && cfg.maps.len() > 1,
        st.map_view.map_delete_armed,
    );
    draw_button(
        draw,
        l.export_btn,
        &translate(host, "wayfinder.ui.export_short", "Export"),
        Some(mouse),
        true,
        false,
    );
    draw_button(
        draw,
        l.close_btn,
        &translate(host, "wayfinder.ui.close", "Close"),
        Some(mouse),
        true,
        false,
    );
}

pub(super) fn draw_controls_panel(host: &dyn ClientHost, draw: &mut dyn DrawContext, sw: f32) {
    let key_wp = key_short_name(host, crate::keys::WAYPOINTS_MENU, "key.keyboard.u")
        .unwrap_or_else(|| "U".to_owned());
    let key_new_wp = key_short_name(host, crate::keys::NEW_WAYPOINT, "key.keyboard.b")
        .unwrap_or_else(|| "B".to_owned());
    let key_settings = key_short_name(host, crate::keys::SETTINGS, "key.keyboard.y")
        .unwrap_or_else(|| "Y".to_owned());
    let key_map = key_short_name(host, crate::keys::OPEN_MAP, "key.keyboard.m")
        .unwrap_or_else(|| "M".to_owned());
    let lines = [
        translate(host, "wayfinder.controls.drag", "Drag: pan map"),
        translate(host, "wayfinder.controls.wheel", "Wheel: zoom"),
        translate(
            host,
            "wayfinder.controls.snap_zoom",
            "Ctrl+Wheel: snap zoom",
        ),
        translate(host, "wayfinder.controls.rotate", "Q / E: rotate"),
        translate(host, "wayfinder.controls.reset_rot", "R: reset rotation"),
        translate(host, "wayfinder.controls.move", "WASD / arrows: move"),
        translate(host, "wayfinder.controls.center", "C: center on player"),
        crate::i18n::tr_args(
            host,
            "wayfinder.controls.waypoints_key",
            "{0}: waypoints menu",
            &[&key_wp],
        ),
        crate::i18n::tr_args(
            host,
            "wayfinder.controls.new_waypoint_key",
            "{0}: create waypoint",
            &[&key_new_wp],
        ),
        crate::i18n::tr_args(
            host,
            "wayfinder.controls.settings_key",
            "{0}: mod settings",
            &[&key_settings],
        ),
        translate(
            host,
            "wayfinder.controls.controls_toggle",
            "H: toggle controls",
        ),
        translate(
            host,
            "wayfinder.controls.right_click",
            "Right click: waypoint / teleport menu",
        ),
        crate::i18n::tr_args(
            host,
            "wayfinder.controls.close_key",
            "Esc / {0}: close map",
            &[&key_map],
        ),
    ];
    let max_line_w = lines
        .iter()
        .map(|l| draw.text_width(l))
        .fold(160.0_f32, f32::max);
    let w = (max_line_w + 16.0).min((sw - 28.0).max(160.0));
    let h = lines.len() as f32 * 11.0 + 12.0;
    let x = (sw - w - 24.0).max(6.0);
    let y = 44.0;
    draw_mc_panel(draw, [x, y, w, h], None);
    for (i, line) in lines.iter().enumerate() {
        draw.text(
            line,
            [x + 8.0, y + 6.0 + i as f32 * 11.0],
            0xFFE0_E5F0,
            true,
        );
    }
}

pub(super) fn context_menu_width(
    host: &dyn ClientHost,
    draw: &dyn DrawContext,
    st: &AtlasState,
    menu: &crate::ui::ContextMenu,
) -> f32 {
    let mut max_w = 112.0_f32;
    for item in &menu.items {
        let lbl = if menu.delete_armed && matches!(item.action, ContextAction::DeleteWaypoint) {
            translate(host, "wayfinder.ui.delete_confirm", "Delete?")
        } else {
            translate(host, item.label, item.label)
        };
        max_w = max_w.max(draw.text_width(&lbl) + 18.0);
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
        max_w = max_w.max(draw.text_width(&txt) + 14.0);
    }
    max_w
}

pub(super) fn draw_context_menu(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &AtlasState,
    menu: &crate::ui::ContextMenu,
    mouse: [f32; 2],
    sw: f32,
    sh: f32,
) {
    let has_dist = st.settings.map_display_distances && st.capture.player.is_some();
    let width = context_menu_width(host, draw, st, menu);
    let (panel, header, rects) = context_layout_sized(menu, has_dist, width, sw, sh);
    if let (Some(hrect), Some(track)) = (header, st.capture.player) {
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
        draw_mc_panel(draw, hrect, None);
        text_centered(
            draw,
            &txt,
            hrect[0] + hrect[2] / 2.0,
            hrect[1] + 3.0,
            0xFFFF_D060,
            true,
        );
    }
    draw_mc_panel(draw, panel, None);
    for (item, rect) in menu.items.iter().zip(rects) {
        let is_del = matches!(item.action, ContextAction::DeleteWaypoint);
        let armed = is_del && menu.delete_armed;
        let label = if armed {
            translate(host, "wayfinder.ui.delete_confirm", "Delete?")
        } else {
            translate(host, item.label, item.label)
        };
        draw_button(draw, rect, &label, Some(mouse), true, armed);
    }
}
