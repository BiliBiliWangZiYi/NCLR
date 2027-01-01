// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Custom Better Clouds 1.15.2 settings screen rendered over `Screen::Mod`.
//!
//! Layout matches upstream `ConfigScreen.java` and `CustomScrollableNavigationBar.java`:
//! - Top bar (`y = 0..24`): scrollable row of the 7 category tabs.
//! - Left two thirds: clipped scrollable list with collapsible group headers and per-option reset.
//! - Right third: darkened description panel (`0x6b000000`) and Hide GUI / Reset / Done buttons.
//! - Floating HSV + `#RRGGBB` hex color picker popup for `topColor` and `bottomColor`.
//! - Floating preset dropdown, inline text/integer editors, noise octave builder, and dimensions list.
//! - No background blur or full-screen dim: live clouds stay visible while editing.

pub mod color_picker;
pub mod format;
pub mod presets;
pub mod schema;

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Instant;

use mod_api::{
    ClientHost, DrawContext, Flow, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, Text,
};

use crate::bridge;
use crate::config_io;
use crate::core::settings::CloudConfig;
use crate::ui::color_picker::{ColorPickerState, PickerDrag, format_rgb_hex, rgb_f32_to_argb};
use crate::ui::format::{
    draw_formatted_centered, draw_formatted_text, formatted_width, strip_formatting,
    wrap_formatted_text,
};
use crate::ui::presets::{
    FocusedField, PresetDropdown, PresetKind, apply_noise_rows, duplicate_noise_preset,
    duplicate_shader_preset, format_preset_label, is_valid_dimension_id, prune_deleted_presets,
    read_noise_rows, sync_dimension_rows,
};
use crate::ui::schema::{
    ControlSpec, DEFAULT_CLOUD_DISTANCE, OptionId, TabId, cycle_time_source, format_slider_value,
    get_bool, get_color, get_int_field, is_modified, is_option_editable, option_def, reset_option,
    set_color, set_int_field, set_slider_fraction, slider_fraction, tab_groups, time_source_label,
    toggle_bool,
};

const TOP_BAR_H: f32 = 24.0;
const GROUP_H: f32 = 22.0;
const ROW_H: f32 = 24.0;
const ROW_GAP: f32 = 2.0;
const GROUP_GAP: f32 = 6.0;
const PAD_X: f32 = 10.0;
const RESET_BTN_W: f32 = 18.0;
const RIGHT_BG_ARGB: u32 = 0x6B00_0000;

/// Hover target used to drive the right-hand description panel.
#[derive(Clone, Debug, PartialEq, Eq)]
enum HoverTarget {
    None,
    Option(OptionId),
    Group(&'static str),
    Custom {
        title_key: &'static str,
        title_fallback: &'static str,
        desc_key: Option<&'static str>,
        desc_fallback: &'static str,
        locked_preset: Option<PresetKind>,
    },
    PresetDescription(PresetKind),
    ResetAll,
    HideGui,
    Done,
}

/// Interactive hitboxes recorded during layout/render for precise mouse handling.
#[derive(Clone, Debug)]
enum HitAction {
    SelectTab(TabId),
    ScrollTabsLeft,
    ScrollTabsRight,
    ToggleGroup(&'static str),
    ToggleBool(OptionId),
    CycleTimeSource,
    OpenColorPicker {
        id: OptionId,
        anchor: [f32; 2],
    },
    FocusIntField(OptionId),
    Slider {
        id: OptionId,
        track_x: f32,
        track_w: f32,
    },
    ResetOption(OptionId),
    OpenDropdown {
        kind: PresetKind,
        anchor: [f32; 4],
    },
    FocusField(FocusedField),
    DuplicatePreset(PresetKind),
    ToggleDeletePreset(PresetKind),
    RemoveNoiseRow(usize),
    AddNoiseRow,
    RemoveDimensionRow(usize),
    AddDimensionRow,
    HideGui,
    ShowGui,
    ResetAll,
    Done,
}

#[derive(Clone, Debug)]
struct HitRect {
    rect: [f32; 4],
    action: HitAction,
    clipped_left: bool,
}

struct UiState {
    initialized_for_open: bool,
    in_title: bool,
    active_tab: TabId,
    tab_scroll_x: f32,
    target_tab_scroll_x: f32,
    max_tab_scroll_x: f32,
    scroll_y: f32,
    target_scroll_y: f32,
    max_scroll_y: f32,
    last_frame: Option<Instant>,
    collapsed_groups: HashSet<&'static str>,
    hidden: bool,
    hover: HoverTarget,
    active_slider: Option<(OptionId, f32, f32)>,
    color_picker: Option<ColorPickerState>,
    dropdown: Option<PresetDropdown>,
    focused: Option<FocusedField>,
    deleted_shader_presets: HashSet<usize>,
    deleted_noise_presets: HashSet<usize>,
    noise_rows: Vec<String>,
    noise_error: Option<String>,
    dimension_rows: Vec<String>,
    cloud_distance: i32,
    cloud_distance_dirty: bool,
    hits: Vec<HitRect>,
    last_size: [f32; 2],
    last_left_w: f32,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            initialized_for_open: false,
            in_title: false,
            active_tab: TabId::Common,
            tab_scroll_x: 0.0,
            target_tab_scroll_x: 0.0,
            max_tab_scroll_x: 0.0,
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            max_scroll_y: 0.0,
            last_frame: None,
            collapsed_groups: HashSet::new(),
            hidden: false,
            hover: HoverTarget::None,
            active_slider: None,
            color_picker: None,
            dropdown: None,
            focused: None,
            deleted_shader_presets: HashSet::new(),
            deleted_noise_presets: HashSet::new(),
            noise_rows: vec!["-1, 0, 1, 2".into()],
            noise_error: None,
            dimension_rows: vec!["minecraft:overworld".into()],
            cloud_distance: DEFAULT_CLOUD_DISTANCE,
            cloud_distance_dirty: false,
            hits: Vec::new(),
            last_size: [640.0, 400.0],
            last_left_w: 426.0,
        }
    }
}

static UI: LazyLock<Mutex<UiState>> = LazyLock::new(|| Mutex::new(UiState::default()));

fn ui_lock() -> std::sync::MutexGuard<'static, UiState> {
    UI.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tr(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    host.translate(key).unwrap_or_else(|| fallback.to_owned())
}

fn shift_held(host: &dyn ClientHost, modifiers: u32) -> bool {
    (modifiers & 1) != 0
        || host.is_key_down("key.keyboard.left.shift")
        || host.is_key_down("key.keyboard.right.shift")
}

fn point_in_rect(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[0] <= r[0] + r[2] && p[1] >= r[1] && p[1] <= r[1] + r[3]
}

fn sync_buffers_from_config(ui: &mut UiState, cfg: &CloudConfig) {
    ui.noise_rows = read_noise_rows(cfg);
    ui.noise_error = None;
    ui.dimension_rows = if cfg.enabled_dimensions.is_empty() {
        Vec::new()
    } else {
        cfg.enabled_dimensions.clone()
    };
}

fn commit_focused_int_field(ui: &mut UiState) {
    if let Some(FocusedField::IntOption { id, buffer }) = ui.focused.take() {
        if let Ok(v) = buffer.trim().parse::<i32>() {
            let mut cfg = bridge::config();
            if set_int_field(id, v, &mut cfg) {
                bridge::set_config(cfg);
            }
        }
    }
}

fn save_config_and_options(host: &dyn ClientHost, ui: &mut UiState) {
    commit_focused_int_field(ui);
    let mut cfg = bridge::config();
    prune_deleted_presets(
        &mut cfg,
        &mut ui.deleted_shader_presets,
        &mut ui.deleted_noise_presets,
    );
    bridge::set_config(cfg.clone());
    config_io::save_to_host(host, &cfg);
    if ui.cloud_distance_dirty {
        bridge::request_save_options();
        ui.cloud_distance_dirty = false;
    }
}

/// Resets per-session UI state when the screen is closed.
pub fn on_screen_closing(host: &dyn ClientHost) {
    let mut ui = ui_lock();
    if ui.initialized_for_open {
        save_config_and_options(host, &mut ui);
    }
    ui.initialized_for_open = false;
    ui.hidden = false;
    ui.active_slider = None;
    ui.color_picker = None;
    ui.dropdown = None;
    ui.focused = None;
    ui.hover = HoverTarget::None;
}

fn damp_scroll(current: &mut f32, target: f32, retain: f32) {
    let diff = *current - target;
    if diff.abs() < 0.15 {
        *current = target;
    } else {
        *current = target + diff * retain;
    }
}

/// Renders the Better Clouds settings screen inside `Hooks::screen_render_post`.
pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>, in_title: bool) {
    let mut ui = ui_lock();
    let cfg = bridge::config();
    let now = Instant::now();
    if !ui.initialized_for_open || ui.in_title != in_title {
        ui.initialized_for_open = true;
        ui.in_title = in_title;
        ui.hidden = false;
        ui.active_slider = None;
        ui.color_picker = None;
        ui.dropdown = None;
        ui.focused = None;
        ui.scroll_y = ui.target_scroll_y;
        ui.tab_scroll_x = ui.target_tab_scroll_x;
        ui.last_frame = Some(now);
        ui.deleted_shader_presets.clear();
        ui.deleted_noise_presets.clear();
        ui.cloud_distance = bridge::current_cloud_range();
        ui.cloud_distance_dirty = false;
        sync_buffers_from_config(&mut ui, &cfg);
    } else {
        let dt = ui
            .last_frame
            .replace(now)
            .map_or(0.0, |prev| now.saturating_duration_since(prev).as_secs_f32())
            .min(0.1);
        if dt > 0.0 {
            // Frame-rate-independent exponential smoothing matching Smooth Scrolling's 50% curve.
            let retain = 0.5_f32.powf(dt * 20.0);
            let target_y = ui.target_scroll_y.clamp(0.0, ui.max_scroll_y);
            ui.target_scroll_y = target_y;
            damp_scroll(&mut ui.scroll_y, target_y, retain);
            let target_x = ui.target_tab_scroll_x.clamp(0.0, ui.max_tab_scroll_x);
            ui.target_tab_scroll_x = target_x;
            damp_scroll(&mut ui.tab_scroll_x, target_x, retain);
            if let Some(dd) = ui.dropdown.as_mut() {
                dd.target_scroll = dd.target_scroll.clamp(0.0, dd.max_scroll);
                damp_scroll(&mut dd.scroll, dd.target_scroll, retain);
            }
        }
    }

    let [w, h] = event.draw.size();
    let mouse = event.screen.mouse;
    let left_w = (w * 2.0 / 3.0).floor();
    ui.last_size = [w, h];
    ui.last_left_w = left_w;
    ui.hits.clear();

    if ui.hidden && !in_title {
        render_hidden_button(host, event.draw, &mut ui, w, h, mouse);
        return;
    }

    let bps_unit = tr(host, "betterclouds.config.unit.blocks_per_second", "%s bps");
    let off_label = tr(host, "options.off", "OFF");

    // 0. On the Title Screen, dim the panorama behind the settings screen (`ConfigScreen.java:64-67`).
    if in_title {
        event.draw.fill([0.0, 0.0, w, h], 0x7800_0000);
    }

    // 1. Right third darkened description & actions panel (`0x6b000000`, ConfigScreen.java:79).
    let right_x = left_w + 1.0;
    let right_w = (w - right_x).max(0.0);
    event.draw.fill(
        [right_x, TOP_BAR_H, right_w, (h - TOP_BAR_H).max(0.0)],
        RIGHT_BG_ARGB,
    );
    event
        .draw
        .fill([left_w, TOP_BAR_H, 1.0, (h - TOP_BAR_H).max(0.0)], 0x9955_5555);

    // 2. Top scrollable navigation bar (`y = 0..24`).
    render_tab_bar(host, event.draw, &mut ui, w, mouse);

    // 3. Left two-thirds clipped scrollable option list.
    render_left_pane(
        host,
        event.draw,
        &mut ui,
        &cfg,
        &bps_unit,
        &off_label,
        left_w,
        h,
        mouse,
    );

    // 4. Right panel action buttons (Hide GUI, Reset, Done) and description text.
    render_right_pane(host, event.draw, &mut ui, &cfg, right_x, right_w, h, mouse);

    // 5. Floating popups on top of everything.
    if let Some(picker) = ui.color_picker.as_mut() {
        picker.render(event.draw, [w, h], mouse);
    }
    if ui.dropdown.is_some() {
        let items = build_dropdown_items(host, &ui, &cfg);
        if let Some(dd) = ui.dropdown.as_mut() {
            dd.render(event.draw, [w, h], mouse, &items);
        }
    }
}

fn build_dropdown_items(
    host: &dyn ClientHost,
    ui: &UiState,
    cfg: &CloudConfig,
) -> Vec<(String, bool, bool)> {
    let Some(dd) = &ui.dropdown else {
        return Vec::new();
    };
    match dd.kind {
        PresetKind::Shader => {
            let untitled = tr(host, "betterclouds.config.entry.shaderPreset.untitled", "untitled");
            cfg.presets
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let del = ui.deleted_shader_presets.contains(&i);
                    let label = format_preset_label(&p.title, p.editable, del, &untitled);
                    (label, i == cfg.selected_preset, del)
                })
                .collect()
        }
        PresetKind::Noise => {
            let untitled = tr(host, "betterclouds.config.entry.noisePreset.untitled", "untitled");
            cfg.noise_presets
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let del = ui.deleted_noise_presets.contains(&i);
                    let label = format_preset_label(&p.title, p.editable, del, &untitled);
                    (label, i == cfg.selected_noise_preset, del)
                })
                .collect()
        }
    }
}

fn render_hidden_button(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    w: f32,
    h: f32,
    mouse: [f32; 2],
) {
    let label = tr(host, "betterclouds.config.show", "Show GUI");
    let bw = (draw.text_width(&label) + 28.0).clamp(116.0, 220.0);
    let bh = 20.0;
    let rect = [(w - bw - 8.0).max(4.0), (h - bh - 8.0).max(4.0), bw, bh];
    let hovered = point_in_rect(mouse, rect);
    let _ = draw.widget_button(rect, &Text::literal(label), true, hovered);
    ui.hits.push(HitRect {
        rect,
        action: HitAction::ShowGui,
        clipped_left: false,
    });
}

fn render_tab_bar(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    w: f32,
    mouse: [f32; 2],
) {
    let no_popup = ui.color_picker.is_none() && ui.dropdown.is_none();
    draw.fill([0.0, 0.0, w, TOP_BAR_H], 0x9600_0000);
    draw.fill([0.0, TOP_BAR_H - 1.0, w, 1.0], 0xFF55_5555);

    let tab_labels: Vec<(TabId, String, f32)> = TabId::ALL
        .iter()
        .map(|&tab| {
            let label = tr(host, tab.lang_key(), tab.fallback_label());
            let tw = (draw.text_width(&label) + 18.0).max(58.0);
            (tab, label, tw)
        })
        .collect();

    let total_w: f32 = tab_labels.iter().map(|(_, _, tw)| *tw + 2.0).sum();
    let needs_scroll = total_w > w - 8.0;
    let arrow_w = if needs_scroll { 20.0 } else { 0.0 };
    let strip_x = arrow_w;
    let strip_w = (w - arrow_w * 2.0).max(1.0);

    if needs_scroll {
        let max_tab_scroll = (total_w - strip_w).max(0.0);
        ui.max_tab_scroll_x = max_tab_scroll;
        ui.target_tab_scroll_x = ui.target_tab_scroll_x.clamp(0.0, max_tab_scroll);
        ui.tab_scroll_x = ui.tab_scroll_x.clamp(0.0, max_tab_scroll);

        let left_rect = [0.0, 0.0, arrow_w, TOP_BAR_H - 1.0];
        let right_rect = [w - arrow_w, 0.0, arrow_w, TOP_BAR_H - 1.0];
        let left_hov = no_popup && point_in_rect(mouse, left_rect);
        let right_hov = no_popup && point_in_rect(mouse, right_rect);

        draw.fill(left_rect, if left_hov { 0x66FF_FFFF } else { 0x4400_0000 });
        draw.fill(right_rect, if right_hov { 0x66FF_FFFF } else { 0x4400_0000 });
        let lc = if ui.tab_scroll_x > 0.5 { 0xFFFF_FFFF } else { 0xFF77_7777 };
        let rc = if ui.tab_scroll_x < max_tab_scroll - 0.5 {
            0xFFFF_FFFF
        } else {
            0xFF77_7777
        };
        draw_formatted_centered(draw, "<", left_rect[0], 7.0, arrow_w, lc, true);
        draw_formatted_centered(draw, ">", right_rect[0], 7.0, arrow_w, rc, true);

        ui.hits.push(HitRect {
            rect: left_rect,
            action: HitAction::ScrollTabsLeft,
            clipped_left: false,
        });
        ui.hits.push(HitRect {
            rect: right_rect,
            action: HitAction::ScrollTabsRight,
            clipped_left: false,
        });
    } else {
        ui.max_tab_scroll_x = 0.0;
        ui.target_tab_scroll_x = 0.0;
        ui.tab_scroll_x = 0.0;
    }

    let start_x = if needs_scroll {
        strip_x - ui.tab_scroll_x
    } else {
        ((w - total_w) * 0.5).floor()
    };

    let clipped = draw.push_clip([strip_x, 0.0, strip_w, TOP_BAR_H]).is_ok();
    let mut x = start_x;
    for (tab, label, tw) in tab_labels {
        let rect = [x, 1.0, tw, TOP_BAR_H - 2.0];
        let active = ui.active_tab == tab;
        let in_strip = no_popup && mouse[0] >= strip_x && mouse[0] <= strip_x + strip_w;
        let hovered = in_strip && point_in_rect(mouse, rect);

        if active {
            draw.fill(rect, 0x44FF_FFFF);
            draw.fill([rect[0], TOP_BAR_H - 3.0, rect[2], 2.0], 0xFFFF_FFFF);
        } else if hovered {
            draw.fill(rect, 0x26FF_FFFF);
        }
        let color = if active {
            0xFFFF_FFFF
        } else if hovered {
            0xFFE8_E8E8
        } else {
            0xFFB0_B0B0
        };
        draw_formatted_centered(draw, &label, rect[0], 7.0, rect[2], color, true);

        let vx0 = rect[0].max(strip_x);
        let vx1 = (rect[0] + rect[2]).min(strip_x + strip_w);
        if vx1 > vx0 {
            ui.hits.push(HitRect {
                rect: [vx0, rect[1], vx1 - vx0, rect[3]],
                action: HitAction::SelectTab(tab),
                clipped_left: false,
            });
        }
        x += tw + 2.0;
    }
    if clipped {
        let _ = draw.pop_clip();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_left_pane(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    cfg: &CloudConfig,
    bps_unit: &str,
    off_label: &str,
    left_w: f32,
    h: f32,
    mouse: [f32; 2],
) {
    let view_y = TOP_BAR_H;
    let view_h = (h - view_y).max(1.0);
    let scrollbar_reserve = 8.0;
    let content_w = (left_w - PAD_X * 2.0 - scrollbar_reserve).max(140.0);
    let no_popup = ui.color_picker.is_none() && ui.dropdown.is_none();

    let in_left_view = no_popup
        && mouse[0] >= 0.0
        && mouse[0] < left_w
        && mouse[1] >= view_y
        && mouse[1] <= h;
    let mut next_hover = if let Some(picker) = &ui.color_picker {
        HoverTarget::Option(picker.option)
    } else {
        HoverTarget::None
    };

    let clipped = draw.push_clip([0.0, view_y, left_w, view_h]).is_ok();
    let start_y = view_y + 8.0 - ui.scroll_y;
    let mut y = start_y;

    // Tab-specific custom sections before standard option groups:
    match ui.active_tab {
        TabId::Shaders => {
            render_preset_group(
                host,
                draw,
                ui,
                cfg,
                PresetKind::Shader,
                "shaders.presets",
                "betterclouds.config.group.shaders.presets",
                "Presets",
                content_w,
                view_y,
                h,
                in_left_view,
                mouse,
                &mut y,
                &mut next_hover,
            );
        }
        TabId::Noise => {
            render_preset_group(
                host,
                draw,
                ui,
                cfg,
                PresetKind::Noise,
                "noise.preset",
                "betterclouds.config.group.noise.preset",
                "Noise Presets",
                content_w,
                view_y,
                h,
                in_left_view,
                mouse,
                &mut y,
                &mut next_hover,
            );
            render_noise_builder_group(
                host,
                draw,
                ui,
                cfg,
                content_w,
                view_y,
                h,
                in_left_view,
                mouse,
                &mut y,
                &mut next_hover,
            );
            render_noise_issues_group(
                host,
                draw,
                ui,
                content_w,
                view_y,
                h,
                in_left_view,
                mouse,
                &mut y,
                &mut next_hover,
            );
        }
        TabId::Compat => {
            render_dimensions_group(
                host,
                draw,
                ui,
                content_w,
                view_y,
                h,
                in_left_view,
                mouse,
                &mut y,
                &mut next_hover,
            );
        }
        _ => {}
    }

    // Standard option groups for the active tab (Common, Generation, Appearance, Performance, Shaders).
    for group in tab_groups(ui.active_tab) {
        let collapsed = ui.collapsed_groups.contains(group.id);
        let group_rect = [PAD_X, y, content_w, GROUP_H];
        let g_hovered = in_left_view && point_in_rect(mouse, group_rect);
        if g_hovered {
            next_hover = HoverTarget::Group(group.id);
        }

        if y + GROUP_H >= view_y && y <= h {
            draw_group_header(
                draw,
                group_rect,
                &tr(host, group.label_key, group.label_fallback),
                collapsed,
                g_hovered,
            );
        }
        ui.hits.push(HitRect {
            rect: group_rect,
            action: HitAction::ToggleGroup(group.id),
            clipped_left: true,
        });
        y += GROUP_H + ROW_GAP;

        if !collapsed {
            for &opt_id in group.options {
                let row_rect = [PAD_X, y, content_w, ROW_H];
                let row_hovered = in_left_view && point_in_rect(mouse, row_rect);
                if row_hovered {
                    next_hover = HoverTarget::Option(opt_id);
                }

                if y + ROW_H >= view_y && y <= h {
                    render_option_row(
                        host,
                        draw,
                        ui,
                        cfg,
                        bps_unit,
                        off_label,
                        opt_id,
                        row_rect,
                        row_hovered,
                        in_left_view,
                        mouse,
                    );
                }
                y += ROW_H + ROW_GAP;
            }
        }
        y += GROUP_GAP;
    }

    if clipped {
        let _ = draw.pop_clip();
    }

    let total_h = (y - start_y + 12.0).max(0.0);
    ui.max_scroll_y = (total_h - view_h).max(0.0);
    ui.target_scroll_y = ui.target_scroll_y.clamp(0.0, ui.max_scroll_y);
    ui.scroll_y = ui.scroll_y.clamp(0.0, ui.max_scroll_y);

    if ui.max_scroll_y > 0.5 {
        let track_x = left_w - 6.0;
        let track_y = view_y + 4.0;
        let track_h = (view_h - 8.0).max(16.0);
        draw.fill([track_x, track_y, 4.0, track_h], 0x5500_0000);
        let thumb_h = ((view_h / total_h) * track_h).clamp(20.0, track_h);
        let frac = ui.scroll_y / ui.max_scroll_y;
        let thumb_y = track_y + frac * (track_h - thumb_h);
        draw.fill([track_x, thumb_y, 4.0, thumb_h], 0xBBCC_CCCC);
    }

    ui.hover = next_hover;
}

fn draw_group_header(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    title: &str,
    collapsed: bool,
    hovered: bool,
) {
    draw.fill(rect, if hovered { 0x8A24_2424 } else { 0x7600_0000 });
    draw.fill(
        [rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0],
        0xAA66_6666,
    );
    let arrow = if collapsed { ">" } else { "v" };
    draw.text(arrow, [rect[0] + 7.0, rect[1] + 7.0], 0xFFBB_BBBB, true);
    draw_formatted_centered(draw, title, rect[0], rect[1] + 7.0, rect[2], 0xFFFF_FFFF, true);
}

#[allow(clippy::too_many_arguments)]
fn render_preset_group(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    cfg: &CloudConfig,
    kind: PresetKind,
    group_id: &'static str,
    group_label_key: &'static str,
    group_label_fallback: &'static str,
    content_w: f32,
    view_y: f32,
    h: f32,
    in_left_view: bool,
    mouse: [f32; 2],
    y: &mut f32,
    next_hover: &mut HoverTarget,
) {
    let collapsed = ui.collapsed_groups.contains(group_id);
    let group_rect = [PAD_X, *y, content_w, GROUP_H];
    let g_hov = in_left_view && point_in_rect(mouse, group_rect);
    if g_hov {
        *next_hover = HoverTarget::Custom {
            title_key: group_label_key,
            title_fallback: group_label_fallback,
            desc_key: None,
            desc_fallback: "",
            locked_preset: None,
        };
    }
    if *y + GROUP_H >= view_y && *y <= h {
        draw_group_header(
            draw,
            group_rect,
            &tr(host, group_label_key, group_label_fallback),
            collapsed,
            g_hov,
        );
    }
    ui.hits.push(HitRect {
        rect: group_rect,
        action: HitAction::ToggleGroup(group_id),
        clipped_left: true,
    });
    *y += GROUP_H + ROW_GAP;
    if collapsed {
        *y += GROUP_GAP;
        return;
    }

    let (
        select_key,
        select_fb,
        select_desc_key,
        copy_key,
        remove_key,
        restore_key,
        untitled_key,
        cur_title,
        cur_desc,
        editable,
        marked_deleted,
        can_remove,
    ) = match kind {
        PresetKind::Shader => {
            let p = cfg.presets.get(cfg.selected_preset);
            let editable = p.map_or(false, |e| e.editable);
            let marked = ui.deleted_shader_presets.contains(&cfg.selected_preset);
            (
                "betterclouds.config.entry.shaderPreset",
                "Shader Preset",
                "betterclouds.config.entry.shaderPreset.description",
                "betterclouds.config.entry.shaderPreset.copy",
                "betterclouds.config.entry.shaderPreset.remove",
                "betterclouds.config.entry.shaderPreset.restore",
                "betterclouds.config.entry.shaderPreset.untitled",
                p.map_or("", |e| e.title.as_str()).to_owned(),
                p.map_or("", |e| e.description.as_str()).to_owned(),
                editable,
                marked,
                editable && cfg.presets.len() > 1,
            )
        }
        PresetKind::Noise => {
            let p = cfg.noise_presets.get(cfg.selected_noise_preset);
            let editable = p.map_or(false, |e| e.editable);
            let marked = ui.deleted_noise_presets.contains(&cfg.selected_noise_preset);
            (
                "betterclouds.config.entry.noisePreset",
                "Noise Preset",
                "betterclouds.config.entry.noisePreset.description",
                "betterclouds.config.entry.noisePreset.copy",
                "betterclouds.config.entry.noisePreset.remove",
                "betterclouds.config.entry.noisePreset.restore",
                "betterclouds.config.entry.noisePreset.untitled",
                p.map_or("", |e| e.title.as_str()).to_owned(),
                p.map_or("", |e| e.description.as_str()).to_owned(),
                editable,
                marked,
                editable && cfg.noise_presets.len() > 1,
            )
        }
    };

    let untitled = tr(host, untitled_key, "untitled");

    // Row 1: Preset dropdown selector
    let sel_row = [PAD_X, *y, content_w, ROW_H];
    let sel_hov = in_left_view && point_in_rect(mouse, sel_row);
    if sel_hov {
        *next_hover = HoverTarget::Custom {
            title_key: select_key,
            title_fallback: select_fb,
            desc_key: Some(select_desc_key),
            desc_fallback: "Quickly switch between presets",
            locked_preset: None,
        };
    }
    if *y + ROW_H >= view_y && *y <= h {
        let ctrl_rect = draw_labeled_row_frame(
            draw,
            sel_row,
            &tr(host, select_key, select_fb),
            true,
            sel_hov,
            false,
        );
        let ctrl_hov = in_left_view && point_in_rect(mouse, ctrl_rect);
        let dd_open = ui.dropdown.as_ref().is_some_and(|d| d.kind == kind);
        draw.fill(
            ctrl_rect,
            if ctrl_hov || dd_open { 0xCC2C_2C2C } else { 0xAA16_1616 },
        );
        draw_border(
            draw,
            ctrl_rect,
            if ctrl_hov || dd_open { 0xFFFF_FFFF } else { 0xFF77_7777 },
        );
        let display = format_preset_label(&cur_title, editable, marked_deleted, &untitled);
        let inner_clip = draw
            .push_clip([
                ctrl_rect[0] + 4.0,
                ctrl_rect[1],
                (ctrl_rect[2] - 18.0).max(8.0),
                ctrl_rect[3],
            ])
            .is_ok();
        draw_formatted_text(
            draw,
            &display,
            [ctrl_rect[0] + 6.0, ctrl_rect[1] + 5.0],
            0xFFFF_FFFF,
            true,
        );
        if inner_clip {
            let _ = draw.pop_clip();
        }
        draw.text(
            "v",
            [ctrl_rect[0] + ctrl_rect[2] - 11.0, ctrl_rect[1] + 5.0],
            0xFFBB_BBBB,
            true,
        );
        ui.hits.push(HitRect {
            rect: ctrl_rect,
            action: HitAction::OpenDropdown {
                kind,
                anchor: ctrl_rect,
            },
            clipped_left: true,
        });
    }
    *y += ROW_H + ROW_GAP;

    // Row 2: Preset Title text field
    let title_field = match kind {
        PresetKind::Shader => FocusedField::ShaderPresetTitle,
        PresetKind::Noise => FocusedField::NoisePresetTitle,
    };
    let title_row = [PAD_X, *y, content_w, ROW_H];
    let title_hov = in_left_view && point_in_rect(mouse, title_row);
    if title_hov {
        *next_hover = HoverTarget::Custom {
            title_key: "betterclouds.config.entry.presetTitle",
            title_fallback: "Title",
            desc_key: Some("betterclouds.config.entry.presetTitle.description"),
            desc_fallback: "Title of your preset",
            locked_preset: (!editable).then_some(kind),
        };
    }
    if *y + ROW_H >= view_y && *y <= h {
        let ctrl_rect = draw_labeled_row_frame(
            draw,
            title_row,
            &tr(host, "betterclouds.config.entry.presetTitle", "Title"),
            editable,
            title_hov,
            false,
        );
        let focused = ui.focused.as_ref() == Some(&title_field);
        draw_text_box(
            draw,
            ctrl_rect,
            &cur_title,
            editable,
            focused,
            true,
            in_left_view && point_in_rect(mouse, ctrl_rect),
        );
        if editable {
            ui.hits.push(HitRect {
                rect: ctrl_rect,
                action: HitAction::FocusField(title_field),
                clipped_left: true,
            });
        }
    }
    *y += ROW_H + ROW_GAP;

    // Row 3: Preset Description text field
    let desc_field = match kind {
        PresetKind::Shader => FocusedField::ShaderPresetDesc,
        PresetKind::Noise => FocusedField::NoisePresetDesc,
    };
    let desc_row = [PAD_X, *y, content_w, ROW_H];
    let desc_hov = in_left_view && point_in_rect(mouse, desc_row);
    if desc_hov {
        *next_hover = HoverTarget::PresetDescription(kind);
    }
    if *y + ROW_H >= view_y && *y <= h {
        let ctrl_rect = draw_labeled_row_frame(
            draw,
            desc_row,
            &tr(host, "betterclouds.config.entry.presetDescription", "Description"),
            editable,
            desc_hov,
            false,
        );
        let focused = ui.focused.as_ref() == Some(&desc_field);
        draw_text_box(
            draw,
            ctrl_rect,
            &cur_desc,
            editable,
            focused,
            true,
            in_left_view && point_in_rect(mouse, ctrl_rect),
        );
        if editable {
            ui.hits.push(HitRect {
                rect: ctrl_rect,
                action: HitAction::FocusField(desc_field),
                clipped_left: true,
            });
        }
    }
    *y += ROW_H + ROW_GAP;

    // Row 4: Duplicate Preset & Remove/Restore Preset buttons (side-by-side when both fit,
    // otherwise stacked full-width so long Russian labels never overflow).
    let copy_lbl = tr(host, copy_key, "Duplicate Preset");
    let rem_lbl = if marked_deleted {
        tr(host, restore_key, "Restore Preset")
    } else {
        tr(host, remove_key, "Remove Preset")
    };
    let half = ((content_w - 4.0) * 0.5).floor();
    let stack_preset_btns =
        draw.text_width(&copy_lbl).max(draw.text_width(&rem_lbl)) + 16.0 > half;

    if stack_preset_btns {
        let copy_rect = [PAD_X, *y + 2.0, content_w, ROW_H - 4.0];
        if *y + ROW_H >= view_y && *y <= h {
            let copy_hov = in_left_view && point_in_rect(mouse, copy_rect);
            let _ = draw.widget_button(copy_rect, &Text::literal(copy_lbl), true, copy_hov);
            ui.hits.push(HitRect {
                rect: copy_rect,
                action: HitAction::DuplicatePreset(kind),
                clipped_left: true,
            });
        }
        *y += ROW_H + ROW_GAP;

        let rem_rect = [PAD_X, *y + 2.0, content_w, ROW_H - 4.0];
        if *y + ROW_H >= view_y && *y <= h {
            let rem_hov = can_remove && in_left_view && point_in_rect(mouse, rem_rect);
            let _ = draw.widget_button(rem_rect, &Text::literal(rem_lbl), can_remove, rem_hov);
            if can_remove {
                ui.hits.push(HitRect {
                    rect: rem_rect,
                    action: HitAction::ToggleDeletePreset(kind),
                    clipped_left: true,
                });
            }
        }
        *y += ROW_H + ROW_GAP + GROUP_GAP;
    } else {
        let actions_row = [PAD_X, *y, content_w, ROW_H];
        if *y + ROW_H >= view_y && *y <= h {
            let copy_rect = [actions_row[0], actions_row[1] + 2.0, half, ROW_H - 4.0];
            let rem_rect = [
                actions_row[0] + half + 4.0,
                actions_row[1] + 2.0,
                content_w - half - 4.0,
                ROW_H - 4.0,
            ];
            let copy_hov = in_left_view && point_in_rect(mouse, copy_rect);
            let rem_hov = can_remove && in_left_view && point_in_rect(mouse, rem_rect);
            let _ = draw.widget_button(copy_rect, &Text::literal(copy_lbl), true, copy_hov);
            let _ = draw.widget_button(rem_rect, &Text::literal(rem_lbl), can_remove, rem_hov);

            ui.hits.push(HitRect {
                rect: copy_rect,
                action: HitAction::DuplicatePreset(kind),
                clipped_left: true,
            });
            if can_remove {
                ui.hits.push(HitRect {
                    rect: rem_rect,
                    action: HitAction::ToggleDeletePreset(kind),
                    clipped_left: true,
                });
            }
        }
        *y += ROW_H + ROW_GAP + GROUP_GAP;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_noise_builder_group(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    cfg: &CloudConfig,
    content_w: f32,
    view_y: f32,
    h: f32,
    in_left_view: bool,
    mouse: [f32; 2],
    y: &mut f32,
    next_hover: &mut HoverTarget,
) {
    let editable = cfg
        .noise_presets
        .get(cfg.selected_noise_preset)
        .map_or(false, |p| p.editable);
    let group_id = "noise.builder";
    let collapsed = ui.collapsed_groups.contains(group_id);
    let group_rect = [PAD_X, *y, content_w, GROUP_H];
    let g_hov = in_left_view && point_in_rect(mouse, group_rect);
    if g_hov {
        *next_hover = HoverTarget::Custom {
            title_key: "betterclouds.config.group.noise.builder",
            title_fallback: "Noise Builder",
            desc_key: Some("betterclouds.config.group.noise.builder.description"),
            desc_fallback: "Comma-separated integer octaves for Perlin Simplex Noise.",
            locked_preset: (!editable).then_some(PresetKind::Noise),
        };
    }
    if *y + GROUP_H >= view_y && *y <= h {
        draw_group_header(
            draw,
            group_rect,
            &tr(host, "betterclouds.config.group.noise.builder", "Noise Builder"),
            collapsed,
            g_hov,
        );
    }
    ui.hits.push(HitRect {
        rect: group_rect,
        action: HitAction::ToggleGroup(group_id),
        clipped_left: true,
    });
    *y += GROUP_H + ROW_GAP;
    if collapsed {
        *y += GROUP_GAP;
        return;
    }

    let row_count = ui.noise_rows.len();
    for i in 0..row_count {
        let row_rect = [PAD_X, *y, content_w, ROW_H];
        let row_hov = in_left_view && point_in_rect(mouse, row_rect);
        if row_hov {
            *next_hover = HoverTarget::Custom {
                title_key: "betterclouds.config.group.noise.builder",
                title_fallback: "Noise Builder",
                desc_key: Some("betterclouds.config.group.noise.builder.description"),
                desc_fallback: "Comma-separated integer octaves for Perlin Simplex Noise.",
                locked_preset: (!editable).then_some(PresetKind::Noise),
            };
        }
        if *y + ROW_H >= view_y && *y <= h {
            draw.fill(
                row_rect,
                if row_hov { 0x861A_1A1A } else { 0x6400_0000 },
            );
            draw_border(
                draw,
                row_rect,
                if row_hov { 0xAA88_8888 } else { 0x773A_3A3A },
            );

            let del_rect = [
                row_rect[0] + row_rect[2] - RESET_BTN_W - 4.0,
                row_rect[1] + 3.0,
                RESET_BTN_W,
                row_rect[3] - 6.0,
            ];
            let field_rect = [
                row_rect[0] + 6.0,
                row_rect[1] + 3.0,
                del_rect[0] - row_rect[0] - 10.0,
                row_rect[3] - 6.0,
            ];
            let field_id = FocusedField::NoiseOctaveRow(i);
            let focused = ui.focused.as_ref() == Some(&field_id);
            let row_text = ui.noise_rows[i].clone();
            let row_valid = crate::core::settings::parse_octave_rows(std::slice::from_ref(&row_text))
                .is_ok();
            draw_text_box(
                draw,
                field_rect,
                &row_text,
                editable,
                focused,
                row_valid,
                in_left_view && point_in_rect(mouse, field_rect),
            );
            if editable {
                ui.hits.push(HitRect {
                    rect: field_rect,
                    action: HitAction::FocusField(field_id),
                    clipped_left: true,
                });
            }

            let can_del = editable && row_count > 1;
            let del_hov = can_del && in_left_view && point_in_rect(mouse, del_rect);
            draw.fill(
                del_rect,
                if del_hov {
                    0xCC55_2222
                } else if can_del {
                    0xAA22_1414
                } else {
                    0x5512_1212
                },
            );
            draw_border(
                draw,
                del_rect,
                if del_hov {
                    0xFFFF_7777
                } else if can_del {
                    0xFF77_5555
                } else {
                    0x6644_4444
                },
            );
            draw_formatted_centered(
                draw,
                "-",
                del_rect[0],
                del_rect[1] + 5.0,
                del_rect[2],
                if can_del { 0xFFFF_FFFF } else { 0xFF55_5555 },
                true,
            );
            if can_del {
                ui.hits.push(HitRect {
                    rect: del_rect,
                    action: HitAction::RemoveNoiseRow(i),
                    clipped_left: true,
                });
            }
        }
        *y += ROW_H + ROW_GAP;
    }

    // "+ Add" button row (up to 10 octave rows)
    let can_add = editable && row_count < 10;
    let add_rect = [PAD_X, *y + 2.0, content_w, ROW_H - 4.0];
    if *y + ROW_H >= view_y && *y <= h {
        let add_hov = can_add && in_left_view && point_in_rect(mouse, add_rect);
        let _ = draw.widget_button(add_rect, &Text::literal("+"), can_add, add_hov);
        if can_add {
            ui.hits.push(HitRect {
                rect: add_rect,
                action: HitAction::AddNoiseRow,
                clipped_left: true,
            });
        }
    }
    *y += ROW_H + ROW_GAP + GROUP_GAP;
}

#[allow(clippy::too_many_arguments)]
fn render_noise_issues_group(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    content_w: f32,
    view_y: f32,
    h: f32,
    in_left_view: bool,
    mouse: [f32; 2],
    y: &mut f32,
    next_hover: &mut HoverTarget,
) {
    let group_id = "noise.issues";
    let collapsed = ui.collapsed_groups.contains(group_id);
    let group_rect = [PAD_X, *y, content_w, GROUP_H];
    let g_hov = in_left_view && point_in_rect(mouse, group_rect);
    if g_hov {
        *next_hover = HoverTarget::Custom {
            title_key: "betterclouds.config.group.noise.issues",
            title_fallback: "Issues",
            desc_key: None,
            desc_fallback: "",
            locked_preset: None,
        };
    }
    if *y + GROUP_H >= view_y && *y <= h {
        draw_group_header(
            draw,
            group_rect,
            &tr(host, "betterclouds.config.group.noise.issues", "Issues"),
            collapsed,
            g_hov,
        );
    }
    ui.hits.push(HitRect {
        rect: group_rect,
        action: HitAction::ToggleGroup(group_id),
        clipped_left: true,
    });
    *y += GROUP_H + ROW_GAP;
    if collapsed {
        *y += GROUP_GAP;
        return;
    }

    let status_text = match &ui.noise_error {
        None => tr(
            host,
            "betterclouds.config.noisePreset.presetValid",
            "§aPreset is valid, no issues :D",
        ),
        Some(err) => {
            let pat = tr(
                host,
                "betterclouds.config.noisePreset.presetInvalid",
                "§cError: %s",
            );
            if pat.contains("%s") {
                pat.replacen("%s", err, 1)
            } else {
                format!("§c{err}")
            }
        }
    };
    let box_rect = [PAD_X, *y, content_w, ROW_H];
    if *y + ROW_H >= view_y && *y <= h {
        draw.fill(box_rect, 0x6400_0000);
        draw_border(draw, box_rect, 0x773A_3A3A);
        draw_formatted_text(
            draw,
            &status_text,
            [box_rect[0] + 8.0, box_rect[1] + 8.0],
            0xFFFF_FFFF,
            true,
        );
    }
    *y += ROW_H + ROW_GAP + GROUP_GAP;
}

#[allow(clippy::too_many_arguments)]
fn render_dimensions_group(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    content_w: f32,
    view_y: f32,
    h: f32,
    in_left_view: bool,
    mouse: [f32; 2],
    y: &mut f32,
    next_hover: &mut HoverTarget,
) {
    let group_id = "compat.dimensions";
    let collapsed = ui.collapsed_groups.contains(group_id);
    let group_rect = [PAD_X, *y, content_w, GROUP_H];
    let g_hov = in_left_view && point_in_rect(mouse, group_rect);
    if g_hov {
        *next_hover = HoverTarget::Custom {
            title_key: "betterclouds.config.group.compat.dimensions",
            title_fallback: "Dimensions",
            desc_key: Some("betterclouds.config.group.compat.dimensions.description"),
            desc_fallback: "Identifiers of dimension types where Better Clouds is active.",
            locked_preset: None,
        };
    }
    if *y + GROUP_H >= view_y && *y <= h {
        draw_group_header(
            draw,
            group_rect,
            &tr(host, "betterclouds.config.group.compat.dimensions", "Dimensions"),
            collapsed,
            g_hov,
        );
    }
    ui.hits.push(HitRect {
        rect: group_rect,
        action: HitAction::ToggleGroup(group_id),
        clipped_left: true,
    });
    *y += GROUP_H + ROW_GAP;
    if collapsed {
        *y += GROUP_GAP;
        return;
    }

    let count = ui.dimension_rows.len();
    for i in 0..count {
        let row_rect = [PAD_X, *y, content_w, ROW_H];
        let row_hov = in_left_view && point_in_rect(mouse, row_rect);
        if row_hov {
            *next_hover = HoverTarget::Custom {
                title_key: "betterclouds.config.group.compat.dimensions",
                title_fallback: "Dimensions",
                desc_key: Some("betterclouds.config.group.compat.dimensions.description"),
                desc_fallback: "Identifiers of dimension types where Better Clouds is active.",
                locked_preset: None,
            };
        }
        if *y + ROW_H >= view_y && *y <= h {
            draw.fill(
                row_rect,
                if row_hov { 0x861A_1A1A } else { 0x6400_0000 },
            );
            draw_border(
                draw,
                row_rect,
                if row_hov { 0xAA88_8888 } else { 0x773A_3A3A },
            );

            let del_rect = [
                row_rect[0] + row_rect[2] - RESET_BTN_W - 4.0,
                row_rect[1] + 3.0,
                RESET_BTN_W,
                row_rect[3] - 6.0,
            ];
            let field_rect = [
                row_rect[0] + 6.0,
                row_rect[1] + 3.0,
                del_rect[0] - row_rect[0] - 10.0,
                row_rect[3] - 6.0,
            ];
            let field_id = FocusedField::DimensionRow(i);
            let focused = ui.focused.as_ref() == Some(&field_id);
            let dim_text = ui.dimension_rows[i].clone();
            let valid = is_valid_dimension_id(&dim_text);
            draw_text_box(
                draw,
                field_rect,
                &dim_text,
                true,
                focused,
                valid,
                in_left_view && point_in_rect(mouse, field_rect),
            );
            ui.hits.push(HitRect {
                rect: field_rect,
                action: HitAction::FocusField(field_id),
                clipped_left: true,
            });

            let del_hov = in_left_view && point_in_rect(mouse, del_rect);
            draw.fill(del_rect, if del_hov { 0xCC55_2222 } else { 0xAA22_1414 });
            draw_border(draw, del_rect, if del_hov { 0xFFFF_7777 } else { 0xFF77_5555 });
            draw_formatted_centered(
                draw,
                "-",
                del_rect[0],
                del_rect[1] + 5.0,
                del_rect[2],
                0xFFFF_FFFF,
                true,
            );
            ui.hits.push(HitRect {
                rect: del_rect,
                action: HitAction::RemoveDimensionRow(i),
                clipped_left: true,
            });
        }
        *y += ROW_H + ROW_GAP;
    }

    let add_rect = [PAD_X, *y + 2.0, content_w, ROW_H - 4.0];
    if *y + ROW_H >= view_y && *y <= h {
        let add_hov = in_left_view && point_in_rect(mouse, add_rect);
        let _ = draw.widget_button(add_rect, &Text::literal("+"), true, add_hov);
        ui.hits.push(HitRect {
            rect: add_rect,
            action: HitAction::AddDimensionRow,
            clipped_left: true,
        });
    }
    *y += ROW_H + ROW_GAP + GROUP_GAP;
}

/// Draws a standard row frame and left-aligned label, returning the right-side control rectangle.
fn draw_labeled_row_frame(
    draw: &mut dyn DrawContext,
    row_rect: [f32; 4],
    label: &str,
    editable: bool,
    row_hovered: bool,
    has_reset: bool,
) -> [f32; 4] {
    draw.fill(
        row_rect,
        if row_hovered { 0x861A_1A1A } else { 0x6400_0000 },
    );
    draw_border(
        draw,
        row_rect,
        if row_hovered { 0xAA88_8888 } else { 0x773A_3A3A },
    );

    let right_margin = if has_reset { RESET_BTN_W + 8.0 } else { 4.0 };
    let control_w = (row_rect[2] * 0.48).clamp(112.0, 210.0);
    let control_rect = [
        row_rect[0] + row_rect[2] - right_margin - control_w,
        row_rect[1] + 3.0,
        control_w,
        row_rect[3] - 6.0,
    ];
    let label_max_w = (control_rect[0] - row_rect[0] - 12.0).max(20.0);
    let clipped = draw
        .push_clip([row_rect[0] + 6.0, row_rect[1], label_max_w, row_rect[3]])
        .is_ok();
    draw_formatted_text(
        draw,
        label,
        [row_rect[0] + 8.0, row_rect[1] + 8.0],
        if editable { 0xFFFF_FFFF } else { 0xFF99_9999 },
        true,
    );
    if clipped {
        let _ = draw.pop_clip();
    }
    control_rect
}

fn draw_text_box(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    text: &str,
    editable: bool,
    focused: bool,
    valid: bool,
    hovered: bool,
) {
    draw.fill(rect, if editable { 0xDD0B_0B0B } else { 0x7710_1010 });
    let border = if !valid {
        0xFFFF_5555
    } else if focused {
        0xFFFF_FFFF
    } else if editable && hovered {
        0xFFBB_BBBB
    } else if editable {
        0xFF6E_6E6E
    } else {
        0xFF44_4444
    };
    draw_border(draw, rect, border);

    let shown = if focused {
        format!("{text}_")
    } else {
        text.to_owned()
    };
    let inner_w = (rect[2] - 8.0).max(8.0);
    let tw = draw.text_width(&shown);
    // Unfocused text fields always display from the beginning; focused fields follow the caret.
    let offset_x = if focused && tw > inner_w {
        inner_w - tw
    } else {
        0.0
    };

    let clipped = draw
        .push_clip([rect[0] + 4.0, rect[1], inner_w, rect[3]])
        .is_ok();
    draw.text(
        &shown,
        [rect[0] + 4.0 + offset_x, rect[1] + 5.0],
        if !valid {
            0xFFFF_8888
        } else if editable {
            0xFFFF_FFFF
        } else {
            0xFF88_8888
        },
        true,
    );
    if clipped {
        let _ = draw.pop_clip();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_option_row(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    cfg: &CloudConfig,
    bps_unit: &str,
    off_label: &str,
    opt_id: OptionId,
    row_rect: [f32; 4],
    row_hovered: bool,
    in_left_view: bool,
    mouse: [f32; 2],
) {
    let def = option_def(opt_id);
    let editable = is_option_editable(opt_id, cfg);
    let modified = is_modified(opt_id, cfg, ui.cloud_distance);

    draw.fill(
        row_rect,
        if row_hovered { 0x861A_1A1A } else { 0x6400_0000 },
    );
    draw_border(
        draw,
        row_rect,
        if row_hovered { 0xAA88_8888 } else { 0x773A_3A3A },
    );

    let reset_rect = [
        row_rect[0] + row_rect[2] - RESET_BTN_W - 4.0,
        row_rect[1] + 3.0,
        RESET_BTN_W,
        row_rect[3] - 6.0,
    ];
    let control_w = (row_rect[2] * 0.41).clamp(104.0, 174.0);
    let control_rect = [
        reset_rect[0] - control_w - 4.0,
        row_rect[1] + 3.0,
        control_w,
        row_rect[3] - 6.0,
    ];

    let label_max_w = (control_rect[0] - row_rect[0] - 12.0).max(20.0);
    let label = tr(host, def.label_key, def.label_fallback);
    let label_clipped = draw
        .push_clip([row_rect[0] + 6.0, row_rect[1], label_max_w, row_rect[3]])
        .is_ok();
    draw_formatted_text(
        draw,
        &label,
        [row_rect[0] + 8.0, row_rect[1] + 8.0],
        if editable { 0xFFFF_FFFF } else { 0xFF99_9999 },
        true,
    );
    if label_clipped {
        let _ = draw.pop_clip();
    }

    let ctrl_hovered = in_left_view && point_in_rect(mouse, control_rect);
    match def.control {
        ControlSpec::CustomToggle {
            on_key,
            on_fallback,
            off_key,
            off_fallback,
        } => {
            let on = get_bool(opt_id, cfg);
            let value_text = if on {
                tr(host, on_key, on_fallback)
            } else {
                tr(host, off_key, off_fallback)
            };
            draw.fill(
                control_rect,
                if ctrl_hovered { 0xCC2E_2E2E } else { 0xAA18_1818 },
            );
            draw_border(
                draw,
                control_rect,
                if ctrl_hovered { 0xFFFF_FFFF } else { 0xFF6E_6E6E },
            );
            draw_formatted_centered(
                draw,
                &value_text,
                control_rect[0],
                control_rect[1] + 5.0,
                control_rect[2],
                0xFFFF_FFFF,
                true,
            );
            ui.hits.push(HitRect {
                rect: control_rect,
                action: HitAction::ToggleBool(opt_id),
                clipped_left: true,
            });
        }
        ControlSpec::Checkbox => {
            let checked = get_bool(opt_id, cfg);
            let box_size = 14.0;
            let box_rect = [
                control_rect[0] + control_rect[2] - box_size - 2.0,
                control_rect[1] + ((control_rect[3] - box_size) * 0.5).floor(),
                box_size,
                box_size,
            ];
            draw.fill(
                box_rect,
                if ctrl_hovered { 0xCC2C_2C2C } else { 0xBB14_1414 },
            );
            draw_border(
                draw,
                box_rect,
                if ctrl_hovered {
                    0xFFFF_FFFF
                } else if checked {
                    0xFFAA_DDAA
                } else {
                    0xFF77_7777
                },
            );
            if checked {
                draw_checkmark(draw, box_rect[0] + 3.0, box_rect[1] + 3.0, 0xFF55_FF55);
            }
            ui.hits.push(HitRect {
                rect: control_rect,
                action: HitAction::ToggleBool(opt_id),
                clipped_left: true,
            });
        }
        ControlSpec::TimeSourceEnum => {
            let (k, fb) = time_source_label(cfg.time_source);
            let value_text = tr(host, k, fb);
            draw.fill(
                control_rect,
                if ctrl_hovered { 0xCC2E_2E2E } else { 0xAA18_1818 },
            );
            draw_border(
                draw,
                control_rect,
                if ctrl_hovered { 0xFFFF_FFFF } else { 0xFF6E_6E6E },
            );
            let inner_clip = draw
                .push_clip([
                    control_rect[0] + 2.0,
                    control_rect[1],
                    control_rect[2] - 4.0,
                    control_rect[3],
                ])
                .is_ok();
            draw_formatted_centered(
                draw,
                &value_text,
                control_rect[0],
                control_rect[1] + 5.0,
                control_rect[2],
                0xFFFF_FFFF,
                true,
            );
            if inner_clip {
                let _ = draw.pop_clip();
            }
            ui.hits.push(HitRect {
                rect: control_rect,
                action: HitAction::CycleTimeSource,
                clipped_left: true,
            });
        }
        ControlSpec::Color => {
            let rgb = get_color(opt_id, cfg);
            let hex = format_rgb_hex(rgb);
            let argb = rgb_f32_to_argb(rgb);
            let picker_open_here = ui.color_picker.as_ref().is_some_and(|p| p.option == opt_id);
            let active_hl = editable && (ctrl_hovered || picker_open_here);

            draw.fill(
                control_rect,
                if active_hl { 0xCC28_2828 } else { 0xAA14_1414 },
            );
            draw_border(
                draw,
                control_rect,
                if active_hl { 0xFFFF_FFFF } else { 0xFF6E_6E6E },
            );

            let swatch_w = 24.0;
            let swatch_rect = [
                control_rect[0] + control_rect[2] - swatch_w - 3.0,
                control_rect[1] + 2.0,
                swatch_w,
                control_rect[3] - 4.0,
            ];
            draw.fill(swatch_rect, argb);
            draw_border(draw, swatch_rect, 0xFFFF_FFFF);

            draw.text(
                &hex,
                [control_rect[0] + 8.0, control_rect[1] + 5.0],
                if editable { 0xFFFF_FFFF } else { 0xFF99_9999 },
                true,
            );

            if editable {
                ui.hits.push(HitRect {
                    rect: control_rect,
                    action: HitAction::OpenColorPicker {
                        id: opt_id,
                        anchor: [control_rect[0], control_rect[1] + control_rect[3] + 2.0],
                    },
                    clipped_left: true,
                });
            }
        }
        ControlSpec::IntField { min, max } => {
            let (text, focused, valid) = match &ui.focused {
                Some(FocusedField::IntOption { id, buffer }) if *id == opt_id => {
                    let ok = buffer
                        .trim()
                        .parse::<i32>()
                        .is_ok_and(|v| v >= min && v <= max);
                    (buffer.clone(), true, ok)
                }
                _ => (get_int_field(opt_id, cfg).to_string(), false, true),
            };
            draw_text_box(
                draw,
                control_rect,
                &text,
                editable,
                focused,
                valid,
                ctrl_hovered,
            );
            if editable {
                ui.hits.push(HitRect {
                    rect: control_rect,
                    action: HitAction::FocusIntField(opt_id),
                    clipped_left: true,
                });
            }
        }
        ControlSpec::FloatSlider { .. }
        | ControlSpec::IntSlider { .. }
        | ControlSpec::WorldCurvatureSlider => {
            let frac = slider_fraction(opt_id, cfg, ui.cloud_distance);
            let dragging = ui
                .active_slider
                .is_some_and(|(active_id, _, _)| active_id == opt_id);
            let active_hl = editable && (ctrl_hovered || dragging);

            draw.fill(control_rect, 0xBB10_1010);
            let inner_x = control_rect[0] + 1.0;
            let inner_y = control_rect[1] + 1.0;
            let inner_w = (control_rect[2] - 2.0).max(1.0);
            let inner_h = (control_rect[3] - 2.0).max(1.0);

            let fill_w = (inner_w * frac).round();
            if fill_w > 0.0 {
                let fill_col = if !editable {
                    0x7755_5555
                } else if active_hl {
                    0xCC5B_8FD4
                } else {
                    0xAA42_6CA4
                };
                draw.fill([inner_x, inner_y, fill_w, inner_h], fill_col);
            }

            let knob_w = 4.0;
            let knob_x = inner_x + frac * (inner_w - knob_w).max(0.0);
            draw.fill(
                [knob_x, inner_y, knob_w, inner_h],
                if active_hl { 0xFFFF_FFFF } else { 0xFFCC_CCCC },
            );

            draw_border(
                draw,
                control_rect,
                if active_hl { 0xFFFF_FFFF } else { 0xFF66_6666 },
            );

            let val_str = format_slider_value(opt_id, cfg, ui.cloud_distance, bps_unit, off_label);
            draw_formatted_centered(
                draw,
                &val_str,
                control_rect[0],
                control_rect[1] + 5.0,
                control_rect[2],
                if editable { 0xFFFF_FFFF } else { 0xFF99_9999 },
                true,
            );

            if editable {
                ui.hits.push(HitRect {
                    rect: control_rect,
                    action: HitAction::Slider {
                        id: opt_id,
                        track_x: inner_x,
                        track_w: inner_w,
                    },
                    clipped_left: true,
                });
            }
        }
    }

    // Per-option reset button.
    let reset_enabled = editable && modified;
    let reset_hov = reset_enabled && in_left_view && point_in_rect(mouse, reset_rect);
    draw.fill(
        reset_rect,
        if reset_hov {
            0xCC3A_3A3A
        } else if reset_enabled {
            0xAA1E_1E1E
        } else {
            0x5512_1212
        },
    );
    draw_border(
        draw,
        reset_rect,
        if reset_hov {
            0xFFFF_FFFF
        } else if reset_enabled {
            0xFF77_7777
        } else {
            0x6644_4444
        },
    );
    draw_reset_icon(
        draw,
        reset_rect[0] + 5.0,
        reset_rect[1] + 5.0,
        if reset_enabled { 0xFFFF_FFFF } else { 0xFF55_5555 },
    );
    if reset_enabled {
        ui.hits.push(HitRect {
            rect: reset_rect,
            action: HitAction::ResetOption(opt_id),
            clipped_left: true,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_right_pane(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    ui: &mut UiState,
    cfg: &CloudConfig,
    right_x: f32,
    right_w: f32,
    h: f32,
    mouse: [f32; 2],
) {
    let pad = 8.0;
    let btn_w = (right_w - pad * 2.0).max(40.0);
    let btn_h = 20.0;
    let gap = 4.0;

    // Stack full-width action buttons cleanly so long localized labels (e.g. "Скрыть интерфейс")
    // always fit with generous padding.
    let done_rect = [right_x + pad, h - pad - btn_h, btn_w, btn_h];
    let reset_rect = [right_x + pad, done_rect[1] - gap - btn_h, btn_w, btn_h];
    let hide_rect = [right_x + pad, reset_rect[1] - gap - btn_h, btn_w, btn_h];
    let hide_enabled = !ui.in_title;

    let no_popup = ui.color_picker.is_none() && ui.dropdown.is_none();
    let hide_hov = hide_enabled && no_popup && point_in_rect(mouse, hide_rect);
    let reset_hov = no_popup && point_in_rect(mouse, reset_rect);
    let done_hov = no_popup && point_in_rect(mouse, done_rect);

    if hide_hov {
        ui.hover = HoverTarget::HideGui;
    } else if reset_hov {
        ui.hover = HoverTarget::ResetAll;
    } else if done_hov {
        ui.hover = HoverTarget::Done;
    }

    let hide_label = tr(host, "betterclouds.config.hide", "Hide GUI");
    let reset_label = tr(host, "controls.reset", "Reset");
    let done_label = tr(host, "gui.done", "Done");

    let _ = draw.widget_button(hide_rect, &Text::literal(hide_label), hide_enabled, hide_hov);
    let _ = draw.widget_button(reset_rect, &Text::literal(reset_label), true, reset_hov);
    let _ = draw.widget_button(done_rect, &Text::literal(done_label), true, done_hov);

    if hide_enabled {
        ui.hits.push(HitRect {
            rect: hide_rect,
            action: HitAction::HideGui,
            clipped_left: false,
        });
    }
    ui.hits.push(HitRect {
        rect: reset_rect,
        action: HitAction::ResetAll,
        clipped_left: false,
    });
    ui.hits.push(HitRect {
        rect: done_rect,
        action: HitAction::Done,
        clipped_left: false,
    });

    let desc_x = right_x + pad;
    let desc_y = TOP_BAR_H + 8.0;
    let desc_w = (right_w - pad * 2.0).max(24.0);
    let desc_bottom = hide_rect[1] - 8.0;
    let desc_h = (desc_bottom - desc_y).max(0.0);

    let (title, body) = describe_hover(host, &ui.hover, cfg);
    if !title.is_empty() || !body.is_empty() {
        let clipped = draw.push_clip([desc_x, desc_y, desc_w, desc_h]).is_ok();
        let mut y = desc_y;
        if !title.is_empty() {
            for line in wrap_formatted_text(draw, &title, desc_w) {
                if y + 10.0 > desc_bottom {
                    break;
                }
                draw_formatted_text(draw, &line, [desc_x, y], 0xFFFF_FFFF, true);
                y += 11.0;
            }
        }
        if !body.is_empty() && y + 6.0 < desc_bottom {
            if !title.is_empty() {
                y += 3.0;
                draw.fill([desc_x, y, desc_w, 1.0], 0x66AA_AAAA);
                y += 6.0;
            }
            for line in wrap_formatted_text(draw, &body, desc_w) {
                if y + 10.0 > desc_bottom {
                    break;
                }
                if !line.is_empty() {
                    draw_formatted_text(draw, &line, [desc_x, y], 0xFFDD_DDDD, true);
                }
                y += 10.0;
            }
        }
        if clipped {
            let _ = draw.pop_clip();
        }
    }
}

fn describe_hover(host: &dyn ClientHost, hover: &HoverTarget, cfg: &CloudConfig) -> (String, String) {
    match hover {
        HoverTarget::Option(opt_id) => {
            let def = option_def(*opt_id);
            let title = tr(host, def.label_key, def.label_fallback);
            let mut body = match def.desc_key {
                Some(k) => tr(host, k, def.desc_fallback),
                None => def.desc_fallback.to_owned(),
            };
            if !is_option_editable(*opt_id, cfg) {
                body.push_str(&tr(
                    host,
                    "betterclouds.config.message.fieldControlledByShaderPreset",
                    "\n\nDuplicate the currently selected shader preset to edit this option!",
                ));
            }
            (title, body)
        }
        HoverTarget::Group(group_id) => {
            for &tab in TabId::ALL {
                for g in tab_groups(tab) {
                    if g.id == *group_id {
                        let title = tr(host, g.label_key, g.label_fallback);
                        let body = g.desc_key.map(|k| tr(host, k, "")).unwrap_or_default();
                        return (title, body);
                    }
                }
            }
            (
                tr(host, "betterclouds.config.title", "Better Clouds Config"),
                String::new(),
            )
        }
        HoverTarget::Custom {
            title_key,
            title_fallback,
            desc_key,
            desc_fallback,
            locked_preset,
        } => {
            let title = tr(host, title_key, title_fallback);
            let mut body = match desc_key {
                Some(k) => tr(host, k, desc_fallback),
                None => (*desc_fallback).to_owned(),
            };
            match locked_preset {
                Some(PresetKind::Shader) => body.push_str(&tr(
                    host,
                    "betterclouds.config.message.fieldControlledByShaderPreset",
                    "\n\nDuplicate the currently selected shader preset to edit this option!",
                )),
                Some(PresetKind::Noise) => body.push_str(&tr(
                    host,
                    "betterclouds.config.message.fieldControlledByNoisePreset",
                    "\n\nDuplicate the currently selected noise preset to edit this option!",
                )),
                None => {}
            }
            (title, body)
        }
        HoverTarget::PresetDescription(kind) => {
            let title = tr(host, "betterclouds.config.entry.presetDescription", "Description");
            let (raw, editable) = match kind {
                PresetKind::Shader => cfg
                    .presets
                    .get(cfg.selected_preset)
                    .map(|p| (p.description.as_str(), p.editable))
                    .unwrap_or(("", false)),
                PresetKind::Noise => cfg
                    .noise_presets
                    .get(cfg.selected_noise_preset)
                    .map(|p| (p.description.as_str(), p.editable))
                    .unwrap_or(("", false)),
            };
            let mut body = if raw.trim().is_empty() {
                "Description is empty".to_owned()
            } else {
                raw.to_owned()
            };
            if !editable {
                let key = match kind {
                    PresetKind::Shader => "betterclouds.config.message.fieldControlledByShaderPreset",
                    PresetKind::Noise => "betterclouds.config.message.fieldControlledByNoisePreset",
                };
                body.push_str(&tr(
                    host,
                    key,
                    "\n\nDuplicate the currently selected preset to edit this option!",
                ));
            }
            (title, body)
        }
        HoverTarget::ResetAll => {
            let title = tr(
                host,
                "betterclouds.config.reset.tooltip",
                "Resets all options to default",
            );
            let shift = shift_held(host, 0);
            let hint = tr(
                host,
                "betterclouds.config.reset.tooltip.holdShift",
                "Hold SHIFT and click to reset",
            );
            let colored = if shift {
                format!("§a{hint}§r")
            } else {
                format!("§e{hint}§r")
            };
            (title, colored)
        }
        HoverTarget::HideGui => (
            tr(host, "betterclouds.config.hide", "Hide GUI"),
            String::new(),
        ),
        HoverTarget::Done => (tr(host, "gui.done", "Done"), String::new()),
        // Match upstream YACL ConfigScreen: empty description pane when nothing is hovered.
        HoverTarget::None => {
            let _ = strip_formatting("");
            (String::new(), String::new())
        }
    }
}

fn draw_border(draw: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
    draw.fill([r[0], r[1], r[2], 1.0], argb);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], argb);
    draw.fill([r[0], r[1], 1.0, r[3]], argb);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], argb);
}

fn draw_reset_icon(draw: &mut dyn DrawContext, x: f32, y: f32, argb: u32) {
    draw.fill([x + 2.0, y + 1.0, 5.0, 1.0], argb);
    draw.fill([x + 6.0, y + 1.0, 1.0, 6.0], argb);
    draw.fill([x + 1.0, y + 6.0, 6.0, 1.0], argb);
    draw.fill([x + 1.0, y + 4.0, 1.0, 3.0], argb);
    draw.fill([x + 1.0, y + 1.0, 2.0, 1.0], argb);
    draw.fill([x + 2.0, y, 1.0, 3.0], argb);
}

fn draw_checkmark(draw: &mut dyn DrawContext, x: f32, y: f32, argb: u32) {
    draw.fill([x + 0.0, y + 4.0, 2.0, 2.0], argb);
    draw.fill([x + 1.0, y + 5.0, 2.0, 2.0], argb);
    draw.fill([x + 2.0, y + 6.0, 2.0, 2.0], argb);
    draw.fill([x + 3.0, y + 5.0, 2.0, 2.0], argb);
    draw.fill([x + 4.0, y + 4.0, 2.0, 2.0], argb);
    draw.fill([x + 5.0, y + 3.0, 2.0, 2.0], argb);
    draw.fill([x + 6.0, y + 2.0, 2.0, 2.0], argb);
    draw.fill([x + 7.0, y + 1.0, 1.0, 2.0], argb);
}

// ---------------------------------------------------------------------------
// Input hooks
// ---------------------------------------------------------------------------

pub fn mouse_pressed(
    host: &dyn ClientHost,
    event: &mut ScreenMouseButtonPressedPreEvent<'_>,
) -> Flow {
    let mouse = event.screen.mouse;
    let mut ui = ui_lock();

    // 1. Floating Preset Dropdown captures clicks while open.
    if let Some(dd) = ui.dropdown.clone() {
        let mut cfg = bridge::config();
        let count = match dd.kind {
            PresetKind::Shader => cfg.presets.len(),
            PresetKind::Noise => cfg.noise_presets.len(),
        };
        if event.button == 0 {
            if let Some(idx) = dd.hit_item(mouse, count) {
                match dd.kind {
                    PresetKind::Shader => {
                        cfg.selected_preset = idx;
                        cfg.sync_from_selected_presets();
                        bridge::set_config(cfg);
                    }
                    PresetKind::Noise => {
                        cfg.selected_noise_preset = idx;
                        cfg.sync_from_selected_presets();
                        ui.noise_rows = read_noise_rows(&cfg);
                        ui.noise_error = None;
                        bridge::set_config(cfg);
                    }
                }
                ui.focused = None;
            }
        }
        ui.dropdown = None;
        return Flow::Cancel;
    }

    // 2. Floating Color Picker popup captures clicks while open.
    if let Some(picker) = ui.color_picker.as_mut() {
        if event.button == 0 {
            if point_in_rect(mouse, picker.sv_rect) {
                picker.drag_mode = PickerDrag::Sv;
                let opt = picker.option;
                let rgb = picker.update_from_sv(mouse);
                apply_color_value(opt, rgb);
                return Flow::Cancel;
            }
            if point_in_rect(mouse, picker.hue_rect) {
                picker.drag_mode = PickerDrag::Hue;
                let opt = picker.option;
                let rgb = picker.update_from_hue(mouse);
                apply_color_value(opt, rgb);
                return Flow::Cancel;
            }
            if point_in_rect(mouse, picker.hex_rect) {
                picker.hex_focused = true;
                picker.drag_mode = PickerDrag::None;
                return Flow::Cancel;
            }
            if point_in_rect(mouse, picker.rect) {
                picker.hex_focused = false;
                picker.drag_mode = PickerDrag::None;
                return Flow::Cancel;
            }
        }
        ui.color_picker = None;
        return Flow::Cancel;
    }

    if event.button != 0 && event.button != 1 {
        return Flow::Cancel;
    }

    // Commit any previously focused integer field before acting on the new click.
    commit_focused_int_field(&mut ui);
    ui.focused = None;

    let in_left_view = mouse[0] >= 0.0
        && mouse[0] < ui.last_left_w
        && mouse[1] >= TOP_BAR_H
        && mouse[1] <= ui.last_size[1];

    let hit = ui
        .hits
        .iter()
        .rev()
        .find(|h| (!h.clipped_left || in_left_view) && point_in_rect(mouse, h.rect))
        .cloned();

    let Some(hit) = hit else {
        return Flow::Cancel;
    };

    if event.button == 1 {
        if matches!(hit.action, HitAction::CycleTimeSource) {
            let mut cfg = bridge::config();
            if cycle_time_source(&mut cfg, false) {
                bridge::set_config(cfg);
            }
        }
        return Flow::Cancel;
    }

    match hit.action {
        HitAction::SelectTab(tab) => {
            if ui.active_tab != tab {
                ui.active_tab = tab;
                ui.scroll_y = 0.0;
                ui.target_scroll_y = 0.0;
                ui.active_slider = None;
                ui.color_picker = None;
                ui.dropdown = None;
                ui.focused = None;
            }
        }
        HitAction::ScrollTabsLeft => {
            ui.target_tab_scroll_x = (ui.target_tab_scroll_x - 80.0).clamp(0.0, ui.max_tab_scroll_x);
        }
        HitAction::ScrollTabsRight => {
            ui.target_tab_scroll_x = (ui.target_tab_scroll_x + 80.0).clamp(0.0, ui.max_tab_scroll_x);
        }
        HitAction::ToggleGroup(group_id) => {
            if !ui.collapsed_groups.remove(group_id) {
                ui.collapsed_groups.insert(group_id);
            }
        }
        HitAction::ToggleBool(opt_id) => {
            let mut cfg = bridge::config();
            if toggle_bool(opt_id, &mut cfg) {
                bridge::set_config(cfg);
            }
        }
        HitAction::CycleTimeSource => {
            let mut cfg = bridge::config();
            if cycle_time_source(&mut cfg, true) {
                bridge::set_config(cfg);
            }
        }
        HitAction::OpenColorPicker { id, anchor } => {
            let cfg = bridge::config();
            if is_option_editable(id, &cfg) {
                let rgb = get_color(id, &cfg);
                ui.color_picker = Some(ColorPickerState::open(id, rgb, anchor));
            }
        }
        HitAction::FocusIntField(id) => {
            let cfg = bridge::config();
            if is_option_editable(id, &cfg) {
                let buffer = get_int_field(id, &cfg).to_string();
                ui.focused = Some(FocusedField::IntOption { id, buffer });
            }
        }
        HitAction::Slider {
            id,
            track_x,
            track_w,
        } => {
            ui.active_slider = Some((id, track_x, track_w));
            let frac = ((mouse[0] - track_x) / track_w.max(1.0)).clamp(0.0, 1.0);
            apply_slider_value(&mut ui, id, frac);
        }
        HitAction::ResetOption(opt_id) => {
            let mut cfg = bridge::config();
            let prev_dist = ui.cloud_distance;
            if reset_option(opt_id, &mut cfg, &mut ui.cloud_distance) {
                bridge::set_config(cfg);
                if ui.cloud_distance != prev_dist {
                    ui.cloud_distance_dirty = true;
                    bridge::request_cloud_range(ui.cloud_distance, false);
                }
            }
        }
        HitAction::OpenDropdown { kind, anchor } => {
            ui.dropdown = Some(PresetDropdown::open(kind, anchor));
        }
        HitAction::FocusField(field) => {
            ui.focused = Some(field);
        }
        HitAction::DuplicatePreset(kind) => {
            let mut cfg = bridge::config();
            match kind {
                PresetKind::Shader => {
                    let pat = tr(
                        host,
                        "betterclouds.config.entry.shaderPreset.copyOf",
                        "Copy of %s",
                    );
                    duplicate_shader_preset(&mut cfg, &pat, &mut ui.deleted_shader_presets);
                }
                PresetKind::Noise => {
                    let pat = tr(
                        host,
                        "betterclouds.config.entry.noisePreset.copyOf",
                        "Copy of %s",
                    );
                    duplicate_noise_preset(&mut cfg, &pat, &mut ui.deleted_noise_presets);
                    ui.noise_rows = read_noise_rows(&cfg);
                    ui.noise_error = None;
                }
            }
            bridge::set_config(cfg);
        }
        HitAction::ToggleDeletePreset(kind) => {
            let cfg = bridge::config();
            match kind {
                PresetKind::Shader => {
                    let idx = cfg.selected_preset;
                    if cfg.presets.len() > 1
                        && cfg.presets.get(idx).is_some_and(|p| p.editable)
                    {
                        if !ui.deleted_shader_presets.remove(&idx) {
                            ui.deleted_shader_presets.insert(idx);
                        }
                    }
                }
                PresetKind::Noise => {
                    let idx = cfg.selected_noise_preset;
                    if cfg.noise_presets.len() > 1
                        && cfg.noise_presets.get(idx).is_some_and(|p| p.editable)
                    {
                        if !ui.deleted_noise_presets.remove(&idx) {
                            ui.deleted_noise_presets.insert(idx);
                        }
                    }
                }
            }
        }
        HitAction::RemoveNoiseRow(row) => {
            if ui.noise_rows.len() > 1 && row < ui.noise_rows.len() {
                ui.noise_rows.remove(row);
                apply_noise_rows_live(&mut ui);
            }
        }
        HitAction::AddNoiseRow => {
            if ui.noise_rows.len() < 10 {
                let new_idx = ui.noise_rows.len();
                ui.noise_rows.push("0, 1, 2".into());
                ui.focused = Some(FocusedField::NoiseOctaveRow(new_idx));
                apply_noise_rows_live(&mut ui);
            }
        }
        HitAction::RemoveDimensionRow(row) => {
            if row < ui.dimension_rows.len() {
                ui.dimension_rows.remove(row);
                let mut cfg = bridge::config();
                sync_dimension_rows(&mut cfg, &ui.dimension_rows);
                bridge::set_config(cfg);
            }
        }
        HitAction::AddDimensionRow => {
            let new_idx = ui.dimension_rows.len();
            ui.dimension_rows.push("minecraft:overworld".into());
            ui.focused = Some(FocusedField::DimensionRow(new_idx));
            let mut cfg = bridge::config();
            sync_dimension_rows(&mut cfg, &ui.dimension_rows);
            bridge::set_config(cfg);
        }
        HitAction::HideGui => {
            ui.hidden = true;
            ui.active_slider = None;
            ui.color_picker = None;
            ui.dropdown = None;
            ui.focused = None;
        }
        HitAction::ShowGui => {
            ui.hidden = false;
        }
        HitAction::ResetAll => {
            if shift_held(host, event.modifiers) {
                ui.color_picker = None;
                ui.dropdown = None;
                ui.focused = None;
                ui.deleted_shader_presets.clear();
                ui.deleted_noise_presets.clear();
                let defaults = CloudConfig::default();
                sync_buffers_from_config(&mut ui, &defaults);
                bridge::set_config(defaults);
                if ui.cloud_distance != DEFAULT_CLOUD_DISTANCE {
                    ui.cloud_distance = DEFAULT_CLOUD_DISTANCE;
                    ui.cloud_distance_dirty = true;
                    bridge::request_cloud_range(DEFAULT_CLOUD_DISTANCE, false);
                }
            }
        }
        HitAction::Done => {
            save_config_and_options(host, &mut ui);
            ui.active_slider = None;
            ui.color_picker = None;
            ui.dropdown = None;
            ui.focused = None;
            if ui.in_title {
                ui.initialized_for_open = false;
                bridge::request_close_title_overlay();
            } else {
                bridge::request_close_screen();
            }
        }
    }

    let _ = formatted_width;
    Flow::Cancel
}

pub fn mouse_dragged(
    _host: &dyn ClientHost,
    event: &mut ScreenMouseDraggedPreEvent<'_>,
) -> Flow {
    if event.button != 0 {
        return Flow::Cancel;
    }
    let mut ui = ui_lock();
    if let Some(picker) = ui.color_picker.as_mut() {
        let opt = picker.option;
        match picker.drag_mode {
            PickerDrag::Sv => {
                let rgb = picker.update_from_sv(event.screen.mouse);
                apply_color_value(opt, rgb);
            }
            PickerDrag::Hue => {
                let rgb = picker.update_from_hue(event.screen.mouse);
                apply_color_value(opt, rgb);
            }
            PickerDrag::None => {}
        }
        return Flow::Cancel;
    }
    if ui.dropdown.is_some() {
        return Flow::Cancel;
    }
    if let Some((id, track_x, track_w)) = ui.active_slider {
        let frac = ((event.screen.mouse[0] - track_x) / track_w.max(1.0)).clamp(0.0, 1.0);
        apply_slider_value(&mut ui, id, frac);
    }
    Flow::Cancel
}

pub fn mouse_released(
    _host: &dyn ClientHost,
    _event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
) -> Flow {
    let mut ui = ui_lock();
    ui.active_slider = None;
    if let Some(picker) = ui.color_picker.as_mut() {
        picker.drag_mode = PickerDrag::None;
    }
    Flow::Cancel
}

pub fn mouse_scrolled(
    _host: &dyn ClientHost,
    event: &mut ScreenMouseScrolledPreEvent<'_>,
) -> Flow {
    let mut ui = ui_lock();
    if ui.hidden || ui.color_picker.is_some() {
        return Flow::Cancel;
    }
    if let Some(dd) = ui.dropdown.as_mut() {
        dd.target_scroll =
            (dd.target_scroll - event.scroll[1] as f32 * 22.0).clamp(0.0, dd.max_scroll);
        return Flow::Cancel;
    }
    let mouse = event.screen.mouse;
    if mouse[1] < TOP_BAR_H {
        ui.target_tab_scroll_x =
            (ui.target_tab_scroll_x - event.scroll[1] as f32 * 36.0).clamp(0.0, ui.max_tab_scroll_x);
    } else if mouse[0] < ui.last_left_w {
        ui.target_scroll_y =
            (ui.target_scroll_y - event.scroll[1] as f32 * 30.0).clamp(0.0, ui.max_scroll_y);
    }
    Flow::Cancel
}

pub fn key_pressed(host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
    let mut ui = ui_lock();
    if ui.dropdown.is_some() {
        if event.key == "key.keyboard.escape" {
            ui.dropdown = None;
        }
        return Flow::Cancel;
    }
    if let Some(picker) = ui.color_picker.as_mut() {
        if event.key == "key.keyboard.escape" {
            ui.color_picker = None;
            return Flow::Cancel;
        }
        let opt = picker.option;
        if let Some(rgb) = picker.on_key(event.key) {
            apply_color_value(opt, rgb);
        }
        return Flow::Cancel;
    }
    if ui.focused.is_some() {
        if event.key == "key.keyboard.escape"
            || event.key == "key.keyboard.enter"
            || event.key == "key.keyboard.keypad.enter"
        {
            commit_focused_int_field(&mut ui);
            ui.focused = None;
            return Flow::Cancel;
        }
        if event.key == "key.keyboard.backspace" {
            handle_focused_backspace(&mut ui);
            return Flow::Cancel;
        }
        return Flow::Cancel;
    }
    if event.key == "key.keyboard.escape" {
        if ui.hidden && !ui.in_title {
            return Flow::Cancel;
        }
        save_config_and_options(host, &mut ui);
        if ui.in_title {
            ui.initialized_for_open = false;
            bridge::request_close_title_overlay();
            return Flow::Cancel;
        }
        return Flow::Continue;
    }
    Flow::Cancel
}

pub fn char_typed(_host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
    let mut ui = ui_lock();
    if let Some(picker) = ui.color_picker.as_mut() {
        let opt = picker.option;
        if let Some(rgb) = picker.on_char_typed(event.c) {
            apply_color_value(opt, rgb);
        }
        return Flow::Cancel;
    }
    if !event.c.is_control() {
        handle_focused_char(&mut ui, event.c);
    }
    Flow::Cancel
}

fn handle_focused_backspace(ui: &mut UiState) {
    match ui.focused.as_mut() {
        Some(FocusedField::IntOption { id, buffer }) => {
            buffer.pop();
            let id = *id;
            if let Ok(v) = buffer.trim().parse::<i32>() {
                let mut cfg = bridge::config();
                if set_int_field(id, v, &mut cfg) {
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::ShaderPresetTitle) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.presets.get_mut(cfg.selected_preset) {
                if p.editable {
                    p.title.pop();
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::ShaderPresetDesc) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.presets.get_mut(cfg.selected_preset) {
                if p.editable {
                    p.description.pop();
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::NoisePresetTitle) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.noise_presets.get_mut(cfg.selected_noise_preset) {
                if p.editable {
                    p.title.pop();
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::NoisePresetDesc) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.noise_presets.get_mut(cfg.selected_noise_preset) {
                if p.editable {
                    p.description.pop();
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::NoiseOctaveRow(idx)) => {
            let idx = *idx;
            if let Some(row) = ui.noise_rows.get_mut(idx) {
                row.pop();
                apply_noise_rows_live(ui);
            }
        }
        Some(FocusedField::DimensionRow(idx)) => {
            let idx = *idx;
            if let Some(row) = ui.dimension_rows.get_mut(idx) {
                row.pop();
                let mut cfg = bridge::config();
                sync_dimension_rows(&mut cfg, &ui.dimension_rows);
                bridge::set_config(cfg);
            }
        }
        None => {}
    }
}

fn handle_focused_char(ui: &mut UiState, c: char) {
    match ui.focused.as_mut() {
        Some(FocusedField::IntOption { id, buffer }) => {
            let allowed = c.is_ascii_digit() || (c == '-' && buffer.is_empty());
            if allowed && buffer.len() < 7 {
                buffer.push(c);
                let id = *id;
                if let Ok(v) = buffer.trim().parse::<i32>() {
                    let mut cfg = bridge::config();
                    if set_int_field(id, v, &mut cfg) {
                        bridge::set_config(cfg);
                    }
                }
            }
        }
        Some(FocusedField::ShaderPresetTitle) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.presets.get_mut(cfg.selected_preset) {
                if p.editable && p.title.chars().count() < 64 {
                    p.title.push(c);
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::ShaderPresetDesc) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.presets.get_mut(cfg.selected_preset) {
                if p.editable && p.description.chars().count() < 200 {
                    p.description.push(c);
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::NoisePresetTitle) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.noise_presets.get_mut(cfg.selected_noise_preset) {
                if p.editable && p.title.chars().count() < 64 {
                    p.title.push(c);
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::NoisePresetDesc) => {
            let mut cfg = bridge::config();
            if let Some(p) = cfg.noise_presets.get_mut(cfg.selected_noise_preset) {
                if p.editable && p.description.chars().count() < 200 {
                    p.description.push(c);
                    bridge::set_config(cfg);
                }
            }
        }
        Some(FocusedField::NoiseOctaveRow(idx)) => {
            let idx = *idx;
            if matches!(c, '0'..='9' | '-' | ',' | ' ') {
                if let Some(row) = ui.noise_rows.get_mut(idx) {
                    if row.len() < 48 {
                        row.push(c);
                        apply_noise_rows_live(ui);
                    }
                }
            }
        }
        Some(FocusedField::DimensionRow(idx)) => {
            let idx = *idx;
            if matches!(c, 'a'..='z' | '0'..='9' | ':' | '_' | '-' | '.' | '/') {
                if let Some(row) = ui.dimension_rows.get_mut(idx) {
                    if row.len() < 96 {
                        row.push(c);
                        let mut cfg = bridge::config();
                        sync_dimension_rows(&mut cfg, &ui.dimension_rows);
                        bridge::set_config(cfg);
                    }
                }
            }
        }
        None => {}
    }
}

fn apply_noise_rows_live(ui: &mut UiState) {
    let mut cfg = bridge::config();
    match apply_noise_rows(&mut cfg, &ui.noise_rows) {
        Ok(()) => {
            ui.noise_error = None;
            bridge::set_config(cfg);
        }
        Err(err) => {
            ui.noise_error = Some(err);
        }
    }
}

fn apply_slider_value(ui: &mut UiState, id: OptionId, fraction: f32) {
    let mut cfg = bridge::config();
    let prev_dist = ui.cloud_distance;
    if set_slider_fraction(id, fraction, &mut cfg, &mut ui.cloud_distance) {
        bridge::set_config(cfg);
        if ui.cloud_distance != prev_dist {
            ui.cloud_distance_dirty = true;
            bridge::request_cloud_range(ui.cloud_distance, false);
        }
    }
}

fn apply_color_value(id: OptionId, rgb: [f32; 3]) {
    let mut cfg = bridge::config();
    if set_color(id, rgb, &mut cfg) {
        bridge::set_config(cfg);
    }
}
