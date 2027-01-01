//! Layout calculations and geometry helpers for the world map screen.

use crate::settings::Settings;

/// Zoom limits in blocks per pixel: 50 px/block to 1/16 px/block by default; the unlimited
/// options widen them to 1,000,000 px/block and 1/512 px/block.
pub(super) fn zoom_limits(settings: &Settings) -> (f64, f64) {
    let min_bpp = if settings.unlimited_zoom_in {
        1.0 / 1_000_000.0
    } else {
        1.0 / 50.0
    };
    let max_bpp = if settings.unlimited_zoom_out {
        1.0 / 0.001_953_125
    } else {
        1.0 / 0.0625
    };
    (min_bpp, max_bpp)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MapBtn {
    Waypoints,
    RenderWaypoints,
    Players,
    Radar,
    Grid,
    Slime,
    Light,
    Cave,
    Dimension,
    Settings,
    Controls,
    Maps,
    Export,
    ZoomIn,
    ZoomOut,
}

pub(super) struct BtnLayout {
    pub btn: MapBtn,
    pub rect: [f32; 4],
    pub icon: [f32; 4],
    pub key: &'static str,
    pub fallback: &'static str,
}

pub(super) fn button_count(zoom_buttons: bool) -> usize {
    if zoom_buttons { 15 } else { 13 }
}

pub(super) fn button_layout_at(index: usize, sw: f32, sh: f32, zoom_buttons: bool) -> BtnLayout {
    let item = |btn, rect, icon, key, fallback| BtnLayout {
        btn,
        rect,
        icon,
        key,
        fallback,
    };
    match index {
        0 => item(
            MapBtn::Settings,
            [0.0, 0.0, 30.0, 30.0],
            crate::embedded_sheets::ICON_SETTINGS,
            "wayfinder.ui.settings",
            "Settings",
        ),
        1 => item(
            MapBtn::Maps,
            [0.0, sh - 20.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_MAPS,
            "wayfinder.ui.maps",
            "World maps",
        ),
        2 => item(
            MapBtn::Cave,
            [0.0, sh - 40.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_CAVE,
            "wayfinder.ui.cave",
            "Cave mode",
        ),
        3 => item(
            MapBtn::Dimension,
            [0.0, sh - 60.0, 20.0, 20.0],
            [0.0, 0.0, 0.0, 0.0],
            "wayfinder.ui.dimension",
            "Switch dimension",
        ),
        4 => item(
            MapBtn::Waypoints,
            [sw - 20.0, sh - 20.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_WAYPOINTS,
            "wayfinder.ui.waypoints",
            "Waypoints",
        ),
        5 => item(
            MapBtn::RenderWaypoints,
            [sw - 20.0, sh - 40.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_EYE_ON,
            "wayfinder.ui.render_waypoints",
            "Render waypoints",
        ),
        6 => item(
            MapBtn::Players,
            [sw - 20.0, sh - 60.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_PLAYERS,
            "wayfinder.ui.players",
            "Players",
        ),
        7 => item(
            MapBtn::Radar,
            [sw - 20.0, sh - 80.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_RADAR_ON,
            "wayfinder.ui.radar",
            "Radar",
        ),
        8 => item(
            MapBtn::Grid,
            [sw - 20.0, sh - 100.0, 20.0, 20.0],
            [0.0, 0.0, 0.0, 0.0],
            "wayfinder.ui.grid",
            "Chunk grid",
        ),
        9 => item(
            MapBtn::Slime,
            [sw - 20.0, sh - 120.0, 20.0, 20.0],
            [0.0, 0.0, 0.0, 0.0],
            "wayfinder.ui.slime",
            "Slime chunks",
        ),
        10 => item(
            MapBtn::Light,
            [sw - 20.0, sh - 140.0, 20.0, 20.0],
            [0.0, 0.0, 0.0, 0.0],
            "wayfinder.ui.light_overlay",
            "Light overlay",
        ),
        11 => item(
            MapBtn::Export,
            [sw - 20.0, sh - 160.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_EXPORT,
            "wayfinder.ui.export",
            "Export PNG",
        ),
        12 => item(
            MapBtn::Controls,
            [sw - 20.0, sh - 180.0, 20.0, 20.0],
            crate::embedded_sheets::ICON_CONTROLS,
            "wayfinder.ui.controls",
            "Controls",
        ),
        13 if zoom_buttons => item(
            MapBtn::ZoomOut,
            if sh <= 255.0 {
                [sw - 40.0, sh - 20.0, 20.0, 20.0]
            } else {
                [sw - 20.0, sh - 200.0, 20.0, 20.0]
            },
            crate::embedded_sheets::ICON_ZOOM_OUT,
            "wayfinder.ui.zoom_out",
            "Zoom out",
        ),
        14 if zoom_buttons => item(
            MapBtn::ZoomIn,
            if sh <= 255.0 {
                [sw - 60.0, sh - 20.0, 20.0, 20.0]
            } else {
                [sw - 20.0, sh - 220.0, 20.0, 20.0]
            },
            crate::embedded_sheets::ICON_ZOOM_IN,
            "wayfinder.ui.zoom_in",
            "Zoom in",
        ),
        _ => item(
            MapBtn::Settings,
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            "wayfinder.ui.settings",
            "Settings",
        ),
    }
}

pub(super) fn compass_rect(sw: f32) -> [f32; 4] {
    [sw - 38.0, 6.0, 32.0, 32.0]
}

pub(super) fn side_panel_rect(sh: f32, cave_open: bool) -> [f32; 4] {
    let max_h = if cave_open {
        (sh - 146.0).max(60.0)
    } else {
        (sh - 104.0).clamp(64.0, 268.0)
    };
    [4.0, 34.0, 172.0, max_h.min(268.0)]
}

pub(super) fn side_filter_rect(panel: [f32; 4]) -> [f32; 4] {
    [panel[0] + 6.0, panel[1] + 24.0, panel[2] - 12.0, 16.0]
}

pub(super) fn side_list_rect(panel: [f32; 4]) -> [f32; 4] {
    let top = panel[1] + 44.0;
    [
        panel[0] + 6.0,
        top,
        panel[2] - 12.0,
        (panel[1] + panel[3] - top - 6.0).max(18.0),
    ]
}

pub(super) fn side_list_top(panel: [f32; 4]) -> f32 {
    side_list_rect(panel)[1] + 1.0
}

pub(super) fn side_visible_rows(panel: [f32; 4], row_h: f32) -> usize {
    (((side_list_rect(panel)[3] - 2.0) / row_h).floor().max(1.0)) as usize
}

pub(super) fn context_layout_sized(
    menu: &crate::ui::ContextMenu,
    has_distance_header: bool,
    width: f32,
    sw: f32,
    sh: f32,
) -> ([f32; 4], Option<[f32; 4]>, Vec<[f32; 4]>) {
    let w = width.clamp(128.0, (sw - 12.0).max(128.0));
    let item_h = 16.0;
    let extra = if has_distance_header { 14.0 } else { 0.0 };
    let total_h = extra + menu.items.len() as f32 * item_h + 6.0;
    let x = menu.screen_pos[0].min(sw - w - 4.0).max(4.0);
    let y = menu.screen_pos[1].min(sh - total_h - 4.0).max(4.0);
    let header = has_distance_header.then_some([x, y, w, 13.0]);
    let panel = [
        x,
        y + extra - if has_distance_header { 2.0 } else { 0.0 },
        w,
        menu.items.len() as f32 * item_h + 6.0,
    ];
    let items = (0..menu.items.len())
        .map(|i| {
            [
                x + 3.0,
                panel[1] + 3.0 + i as f32 * item_h,
                w - 6.0,
                item_h - 1.0,
            ]
        })
        .collect();
    (panel, header, items)
}

#[cfg(test)]
pub(super) fn context_layout(
    menu: &crate::ui::ContextMenu,
    has_distance_header: bool,
    sw: f32,
    sh: f32,
) -> ([f32; 4], Option<[f32; 4]>, Vec<[f32; 4]>) {
    context_layout_sized(menu, has_distance_header, 132.0, sw, sh)
}

pub(super) struct CavePopupLayout {
    pub panel: [f32; 4],
    pub mode_btn: [f32; 4],
    pub auto_btn: [f32; 4],
    pub m16_btn: [f32; 4],
    pub m1_btn: [f32; 4],
    pub p1_btn: [f32; 4],
    pub p16_btn: [f32; 4],
}

pub(super) fn cave_popup_layout(sh: f32) -> CavePopupLayout {
    let panel = [24.0, (sh - 108.0).max(4.0), 192.0, 76.0];
    let mode_btn = [panel[0] + 6.0, panel[1] + 6.0, panel[2] - 12.0, 18.0];
    let row_y = panel[1] + 49.0;
    CavePopupLayout {
        panel,
        mode_btn,
        auto_btn: [panel[0] + 6.0, row_y, 42.0, 18.0],
        m16_btn: [panel[0] + 52.0, row_y, 31.0, 18.0],
        m1_btn: [panel[0] + 87.0, row_y, 26.0, 18.0],
        p1_btn: [panel[0] + 117.0, row_y, 26.0, 18.0],
        p16_btn: [panel[0] + 147.0, row_y, 39.0, 18.0],
    }
}

pub(super) struct MapsLayout {
    pub panel: [f32; 4],
    pub header_h: f32,
    pub dim_btn: [f32; 4],
    pub mode_btn: [f32; 4],
    pub slime_btn: [f32; 4],
    pub tp_btn: [f32; 4],
    pub list_well: [f32; 4],
    pub rows: Vec<[f32; 4]>,
    pub new_btn: [f32; 4],
    pub rename_btn: [f32; 4],
    pub delete_btn: [f32; 4],
    pub export_btn: [f32; 4],
    pub close_btn: [f32; 4],
}

pub(super) fn maps_layout(sw: f32, sh: f32, count: usize) -> MapsLayout {
    let w = 420.0_f32.min(sw - 20.0).max(260.0);
    let header_h = 22.0;
    let row_h = 18.0;
    let max_rows = ((sh - 178.0) / row_h).floor().max(1.0) as usize;
    let rows = count.clamp(1, 8).min(max_rows);
    let well_h = rows as f32 * row_h + 4.0;
    let h = (156.0 + well_h).min((sh - 8.0).max(156.0));
    let x = ((sw - w) * 0.5).floor().max(0.0);
    let y = ((sh - h) * 0.5).floor().max(4.0);
    let panel = [x, y, w, h];
    let inner_x = x + 10.0;
    let inner_w = w - 20.0;
    let dim_btn = [inner_x, y + header_h + 6.0, inner_w, 18.0];
    let mode_btn = [inner_x, y + header_h + 28.0, inner_w, 18.0];
    let slime_btn = [inner_x, y + header_h + 50.0, inner_w, 18.0];
    let tp_btn = [inner_x, y + header_h + 72.0, inner_w, 18.0];
    let list_y = y + header_h + 96.0;
    let list_well = [inner_x, list_y, inner_w, well_h];
    let has_scrollbar = count > rows;
    let row_w = inner_w - 4.0 - if has_scrollbar { 6.0 } else { 0.0 };
    let row_rects = (0..rows)
        .map(|i| {
            [
                inner_x + 2.0,
                list_y + 2.0 + i as f32 * row_h,
                row_w,
                row_h - 1.0,
            ]
        })
        .collect();
    let btn_y = (list_y + well_h + 6.0).min(y + h - 24.0);
    let gap = 4.0;
    let avail = (inner_w - gap * 4.0).max(120.0);
    // Weighted widths so Polish "Zmień nazwę" fits comfortably.
    let weights = [0.85_f32, 1.45, 0.90, 0.95, 0.90];
    let sum: f32 = weights.iter().sum();
    let mut bx = inner_x;
    let mut btns = [[0.0f32; 4]; 5];
    for (i, weight) in weights.iter().enumerate() {
        let bw = (avail * (*weight / sum)).floor();
        let final_w = if i == 4 {
            (inner_x + inner_w - bx).max(bw)
        } else {
            bw
        };
        btns[i] = [bx, btn_y, final_w, 18.0];
        bx += final_w + gap;
    }
    MapsLayout {
        panel,
        header_h,
        dim_btn,
        mode_btn,
        slime_btn,
        tp_btn,
        list_well,
        rows: row_rects,
        new_btn: btns[0],
        rename_btn: btns[1],
        delete_btn: btns[2],
        export_btn: btns[3],
        close_btn: btns[4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ContextAction;

    #[test]
    fn context_layout_shifts_items_with_distance_header() {
        let menu = crate::ui::ContextMenu {
            screen_pos: [100.0, 100.0],
            world_block: [10, 20],
            waypoint_target: None,
            items: vec![
                crate::ui::ContextItem {
                    label: "a",
                    action: ContextAction::CreateWaypoint,
                },
                crate::ui::ContextItem {
                    label: "b",
                    action: ContextAction::CopyCoords,
                },
            ],
            delete_armed: false,
        };
        let (_, header_no, items_no) = context_layout(&menu, false, 640.0, 360.0);
        let (panel_yes, header_yes, items_yes) = context_layout(&menu, true, 640.0, 360.0);
        assert!(header_no.is_none());
        assert!(header_yes.is_some());
        assert!((items_yes[0][1] - items_no[0][1] - 12.0).abs() < 1e-4);
        assert!(items_yes[0][1] >= panel_yes[1]);

        let clamped_menu = crate::ui::ContextMenu {
            screen_pos: [630.0, 355.0],
            ..menu
        };
        let (panel_c, _, items_c) = context_layout(&clamped_menu, true, 640.0, 360.0);
        assert!(panel_c[1] + panel_c[3] <= 360.0);
        assert!(items_c.last().unwrap()[1] + items_c.last().unwrap()[3] <= 360.0);
    }
}
