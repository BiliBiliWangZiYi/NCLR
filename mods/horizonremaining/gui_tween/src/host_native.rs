// SPDX-License-Identifier: MIT
// Compiled into the options module by the pinned Horizon SDK.
use super::{Game, Screen};
use gui_tween_core::{
    ease::{Ease, punch},
    settings::{self, Settings, StylePreset},
    window::{Frame, WindowState},
};
use horizon_client::hud::{Blend, HudBatch, HudVertex};
use std::{cell::RefCell, time::Instant};
use winit::keyboard::KeyCode;

const MOD_ID: &str = "gui_tween";
/// Solid red in Horizon's `0xAABBGGRR` vertex format (upstream debug overlay `0xFFFF0000` ARGB).
const DEBUG_RED: u32 = 0xff00_00ff;
/// Inventory Dynamics `flight::tuning::TOTAL` (0.14 s) in 20 Hz game ticks.
const INVENTORY_DYNAMICS_FLIGHT_TICKS: f32 = 2.8;

fn inventory_dynamics_loaded() -> bool {
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        mod_api::__private::loaded_mods()
            .iter()
            .any(|m| m.id() == "inventory_dynamics")
    })
}

fn smooth_scrolling_loaded() -> bool {
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        mod_api::__private::loaded_mods()
            .iter()
            .any(|m| m.id() == "smooth_scrolling")
    })
}

/// Live feature switches read from installed peer mods so GUI Tween yields only the specific
/// animations that are actually active in those mods.
#[derive(Clone, Copy, Default)]
struct PeerState {
    id_flight: bool,
    id_tilt: bool,
    ss_hotbar: bool,
    ss_chat_arrival: bool,
    ss_checked_at: Option<Instant>,
    ss_mtime: Option<std::time::SystemTime>,
    ss_initialized: bool,
}

thread_local! { static PEERS: RefCell<PeerState> = RefCell::new(PeerState::default()); }

fn read_smooth_scrolling_flags(game: &Game<'_>) -> (bool, bool) {
    let mut hotbar = game
        .stored_setting("smooth_scrolling", "hotbar_smoothness_percent")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(20.0);
    let mut chat_open = game
        .stored_setting("smooth_scrolling", "chat_opening_smoothness_percent")
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(50.0);
    let path = Game::game_dir().join("config/smoothscroll.json");
    if let Ok(source) = std::fs::read_to_string(&path)
        && let Ok(root) = serde_json::from_str::<serde_json::Value>(source.trim_start_matches('\u{feff}'))
    {
        if let Some(v) = root["Hotbar"]["Smoothness"].as_f64() {
            hotbar = v as f32;
        }
        if let Some(v) = root["Chat"]["Opening Smoothness"]
            .as_f64()
            .or_else(|| root["Chat"]["Opening Speed"].as_f64())
        {
            chat_open = v as f32;
        }
    }
    (hotbar > 0.0, chat_open > 0.0)
}

fn refresh_peers(game: &Game<'_>, force_ss: bool) {
    let id_loaded = inventory_dynamics_loaded();
    let ss_loaded = smooth_scrolling_loaded();
    if !id_loaded && !ss_loaded {
        return;
    }
    PEERS.with_borrow_mut(|p| {
        if id_loaded && (force_ss || matches!(game.screen, Screen::Inventory | Screen::Creative)) {
            let flag = |key: &str| {
                game.stored_setting("inventory_dynamics", key)
                    .map_or(true, |v| v == "true")
            };
            let enabled = flag("enabled");
            p.id_flight = enabled && flag("flight");
            p.id_tilt = enabled && flag("swing");
        }
        if ss_loaded {
            let now = Instant::now();
            let poll = force_ss
                || !p.ss_initialized
                || p.ss_checked_at
                    .is_none_or(|t| now.saturating_duration_since(t).as_secs_f32() >= 0.5);
            if poll {
                p.ss_checked_at = Some(now);
                let path = Game::game_dir().join("config/smoothscroll.json");
                let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                if force_ss || !p.ss_initialized || mtime != p.ss_mtime {
                    let (hotbar, chat_open) = read_smooth_scrolling_flags(game);
                    p.ss_hotbar = hotbar;
                    p.ss_chat_arrival = chat_open;
                    p.ss_mtime = mtime;
                    p.ss_initialized = true;
                }
            }
        }
    });
}

fn peer_id_flight() -> bool {
    PEERS.with_borrow(|p| p.id_flight)
}

fn peer_id_tilt() -> bool {
    PEERS.with_borrow(|p| p.id_tilt)
}

pub fn smooth_scrolling_hotbar() -> bool {
    PEERS.with_borrow(|p| p.ss_hotbar)
}

pub fn smooth_scrolling_chat_arrival() -> bool {
    PEERS.with_borrow(|p| p.ss_chat_arrival)
}

#[derive(Default)]
struct Host {
    window: WindowState,
    frame: Option<(Frame, usize)>,
    key: Option<u8>,
    animated: bool,
    epoch: Option<Instant>,
    loaded: bool,
    cache: Option<Frame>,
    shift: (f32, f32),
    desired: (f32, f32),
    /// Where this frame's screen drawing began, when it is recorded for a close animation.
    snap_start: Option<usize>,
    ghost: Ghost,
    /// Clock reading this frame's poses were computed with.
    frame_t: f64,
}

/// The last drawn frame of an animated screen, untransformed. After Escape / the inventory key the real
/// screen closes at once (input goes straight back to the game, as upstream's `MouseHandlerMixin` and
/// `KeyMapping.setAll` arrange) and this copy plays the close animation.
#[derive(Default)]
struct Ghost {
    vertices: Vec<HudVertex>,
    blends: Vec<(std::ops::Range<u32>, Blend)>,
    pictures: Vec<std::sync::Arc<horizon_client::hud::pictures::Picture>>,
    items: Vec<(usize, usize)>,
    size: [f32; 2],
}

thread_local! { static HOST: RefCell<Host> = RefCell::new(Host::default()); }

/// Upstream animates `AbstractContainerScreen`s; in Horizon those are the inventory and creative screens
/// (every chest, furnace, crafting table, anvil, merchant... opens as `Inventory`).
fn is_animated(screen: Screen) -> bool {
    let s = settings::current();
    match screen {
        Screen::Inventory => s.screen_inventory,
        Screen::Creative => s.screen_creative,
        _ => false,
    }
}

fn load(game: &Game<'_>) {
    let mut s = Settings::default();
    let read = |key: &str| game.stored_setting(MOD_ID, key);
    let flag = |key: &str, slot: &mut bool| {
        if let Some(v) = read(key) {
            *slot = v == "true";
        }
    };
    let num = |key: &str, slot: &mut f32| {
        if let Some(v) = read(key).and_then(|v| v.parse::<f32>().ok()) {
            *slot = v;
        }
    };
    let ease = |key: &str, slot: &mut Ease| {
        if let Some(v) = read(key) {
            let trimmed = v.trim();
            if let Some(e) = trimmed
                .parse::<usize>()
                .ok()
                .and_then(Ease::from_index)
                .or_else(|| Ease::from_name(trimmed))
            {
                *slot = e;
            }
        }
    };
    flag("enable", &mut s.enable);
    flag("debug_window", &mut s.debug_window);
    flag("window_open", &mut s.window_open);
    num("window_move_x", &mut s.window_move_x);
    num("window_move_y", &mut s.window_move_y);
    num("window_duration", &mut s.window_move_duration);
    ease("window_move_ease", &mut s.window_move_ease);
    num("window_gradient_duration", &mut s.window_gradient_duration);
    ease("window_gradient_ease", &mut s.window_gradient_ease);
    flag("window_close", &mut s.window_close);
    num("close_move_x", &mut s.close_move_x);
    num("close_move_y", &mut s.close_move_y);
    num("close_move_duration", &mut s.close_move_duration);
    ease("close_move_ease", &mut s.close_move_ease);
    num("close_gradient_duration", &mut s.close_gradient_duration);
    ease("close_gradient_ease", &mut s.close_gradient_ease);
    flag("tooltip", &mut s.tooltip);
    num("tooltip_duration", &mut s.tooltip_duration);
    ease("tooltip_ease", &mut s.tooltip_ease);
    flag("hover", &mut s.hover);
    num("hover_duration", &mut s.hover_duration);
    ease("hover_ease", &mut s.hover_ease);
    num("hover_scale", &mut s.hover_scale);
    flag("click", &mut s.click);
    num("click_scale", &mut s.click_scale);
    num("click_strength", &mut s.click_strength);
    num("click_duration", &mut s.click_duration);
    flag("drag", &mut s.drag);
    num("drag_max_angle", &mut s.drag_params.max_angle);
    num("drag_sensitivity", &mut s.drag_params.sensitivity);
    num("drag_stiffness", &mut s.drag_params.stiffness);
    num("drag_damping", &mut s.drag_params.damping);
    flag("output", &mut s.output);
    num("output_duration", &mut s.output_duration);
    ease("output_ease", &mut s.output_ease);
    flag("item_same", &mut s.items.same_item);
    num("item_same_delay", &mut s.items.same_item_delay);
    num("item_same_duration", &mut s.items.same_item_shake_duration);
    num("item_same_wait", &mut s.items.same_item_shake_wait);
    num("item_same_strength", &mut s.items.same_item_shake_strength);
    num("item_same_frequency", &mut s.items.same_item_shake_frequency);
    flag("item_quick", &mut s.items.quick);
    num("item_quick_duration", &mut s.items.quick_duration);
    flag("item_move", &mut s.items.move_item);
    num("item_move_duration", &mut s.items.move_duration);
    ease("item_move_ease", &mut s.items.move_ease);
    flag("item_finish", &mut s.items.finish);
    num("item_finish_strength", &mut s.items.finish_strength);
    num("item_finish_duration", &mut s.items.finish_duration);
    flag("item_pickup", &mut s.items.pickup);
    num("item_pickup_duration", &mut s.items.pickup_duration);
    ease("item_pickup_ease", &mut s.items.pickup_ease);
    flag("screen_inventory", &mut s.screen_inventory);
    flag("screen_creative", &mut s.screen_creative);
    flag("hud_zoom", &mut s.hud_zoom);
    flag("hud_zoom_rewind", &mut s.hud_zoom_rewind);
    num("hud_zoom_in_duration", &mut s.hud.zoom_in_duration);
    ease("hud_zoom_in_ease", &mut s.hud.zoom_in_ease);
    num("hud_zoom_scale", &mut s.hud.zoom_scale);
    num("hud_zoom_out_duration", &mut s.hud.zoom_out_duration);
    ease("hud_zoom_out_ease", &mut s.hud.zoom_out_ease);
    flag("hud_name", &mut s.hud_name);
    num("hud_name_move_duration", &mut s.hud.name_move_duration);
    num("hud_name_move_y", &mut s.hud.name_move_y);
    ease("hud_name_move_ease", &mut s.hud.name_move_ease);
    num("hud_name_alpha_duration", &mut s.hud.name_alpha_duration);
    ease("hud_name_alpha_ease", &mut s.hud.name_alpha_ease);
    flag("hud_attack", &mut s.hud_attack);
    num("hud_attack_angle", &mut s.hud.attack_max_angle);
    flag("hud_use", &mut s.hud_use);
    num("hud_use_strength", &mut s.hud.use_strength);
    flag("hud_selector", &mut s.hud_selector);
    num("hud_selector_speed", &mut s.hud.selector_speed);
    flag("hud_lack", &mut s.hud_lack);
    num("hud_lack_duration", &mut s.hud.lack_duration);
    num("hud_lack_strength", &mut s.hud.lack_shake_strength);
    flag("hud_experience", &mut s.hud_experience);
    num("hud_exp_duration", &mut s.hud.exp_duration);
    ease("hud_exp_ease", &mut s.hud.exp_ease);
    num("hud_exp_scale", &mut s.hud.exp_scale);
    flag("hud_armor", &mut s.hud_armor);
    num("hud_armor_duration", &mut s.hud.armor_duration);
    num("hud_armor_up_scale", &mut s.hud.armor_up_scale);
    ease("hud_armor_up_ease", &mut s.hud.armor_up_ease);
    num("hud_armor_down_strength", &mut s.hud.armor_down_strength);
    flag("chat_open", &mut s.overlay.chat_open);
    flag("chat_close", &mut s.overlay.chat_close);
    flag("chat_message", &mut s.overlay.chat_message);
    num("chat_move", &mut s.overlay.chat_move);
    ease("chat_move_ease", &mut s.overlay.chat_move_ease);
    num("chat_fade", &mut s.overlay.chat_fade);
    ease("chat_fade_ease", &mut s.overlay.chat_fade_ease);
    num("chat_close_speed", &mut s.overlay.chat_close_speed);
    num("message_move", &mut s.overlay.message_move);
    ease("message_move_ease", &mut s.overlay.message_move_ease);
    num("message_fade", &mut s.overlay.message_fade);
    ease("message_fade_ease", &mut s.overlay.message_fade_ease);
    flag("boss_show", &mut s.overlay.boss_show);
    flag("boss_hide", &mut s.overlay.boss_hide);
    flag("boss_shake", &mut s.overlay.boss_shake);
    num("boss_show_move", &mut s.overlay.boss_show_move);
    ease("boss_show_ease", &mut s.overlay.boss_show_ease);
    num("boss_show_fade", &mut s.overlay.boss_show_fade);
    ease("boss_show_fade_ease", &mut s.overlay.boss_show_fade_ease);
    num("boss_hide_move", &mut s.overlay.boss_hide_move);
    ease("boss_hide_ease", &mut s.overlay.boss_hide_ease);
    num("boss_hide_fade", &mut s.overlay.boss_hide_fade);
    ease("boss_hide_fade_ease", &mut s.overlay.boss_hide_fade_ease);
    num("boss_shake_duration", &mut s.overlay.boss_shake_duration);
    num("boss_shake_strength", &mut s.overlay.boss_shake_strength);
    // Development knob: slow every animation down (used for frame-by-frame inspection).
    if let Some(k) = std::env::var("GUI_TWEEN_TIME_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|k| *k > 0.0)
    {
        for d in [
            &mut s.window_move_duration,
            &mut s.window_gradient_duration,
            &mut s.close_move_duration,
            &mut s.close_gradient_duration,
            &mut s.tooltip_duration,
            &mut s.hover_duration,
        ] {
            *d *= k;
        }
    }
    settings::publish(s);
}

fn parse_style(raw: Option<String>) -> StylePreset {
    let Some(v) = raw else {
        return StylePreset::Default;
    };
    let trimmed = v.trim();
    trimmed
        .parse::<usize>()
        .ok()
        .and_then(StylePreset::from_index)
        .or_else(|| StylePreset::from_name(trimmed))
        .unwrap_or(StylePreset::Default)
}

fn store_all_settings(game: &Game<'_>, s: &Settings, style: StylePreset) {
    let put_flag = |k: &str, v: bool| {
        game.store_setting(MOD_ID, k, if v { "true" } else { "false" });
    };
    let put_num = |k: &str, v: f32| {
        game.store_setting(MOD_ID, k, &f64::from(v).to_string());
    };
    let put_ease = |k: &str, v: Ease| {
        game.store_setting(MOD_ID, k, &(v as usize).to_string());
    };
    put_flag("enable", s.enable);
    game.store_setting(MOD_ID, "style", &(style as usize).to_string());
    put_flag("reset_defaults", false);
    put_flag("debug_window", s.debug_window);
    put_flag("window_open", s.window_open);
    put_num("window_move_x", s.window_move_x);
    put_num("window_move_y", s.window_move_y);
    put_num("window_duration", s.window_move_duration);
    put_ease("window_move_ease", s.window_move_ease);
    put_num("window_gradient_duration", s.window_gradient_duration);
    put_ease("window_gradient_ease", s.window_gradient_ease);
    put_flag("window_close", s.window_close);
    put_num("close_move_x", s.close_move_x);
    put_num("close_move_y", s.close_move_y);
    put_num("close_move_duration", s.close_move_duration);
    put_ease("close_move_ease", s.close_move_ease);
    put_num("close_gradient_duration", s.close_gradient_duration);
    put_ease("close_gradient_ease", s.close_gradient_ease);
    put_flag("screen_inventory", s.screen_inventory);
    put_flag("screen_creative", s.screen_creative);
    put_flag("tooltip", s.tooltip);
    put_num("tooltip_duration", s.tooltip_duration);
    put_ease("tooltip_ease", s.tooltip_ease);
    put_flag("hover", s.hover);
    put_num("hover_duration", s.hover_duration);
    put_ease("hover_ease", s.hover_ease);
    put_num("hover_scale", s.hover_scale);
    put_flag("click", s.click);
    put_num("click_scale", s.click_scale);
    put_num("click_strength", s.click_strength);
    put_num("click_duration", s.click_duration);
    put_flag("drag", s.drag);
    put_num("drag_max_angle", s.drag_params.max_angle);
    put_num("drag_sensitivity", s.drag_params.sensitivity);
    put_num("drag_stiffness", s.drag_params.stiffness);
    put_num("drag_damping", s.drag_params.damping);
    put_flag("output", s.output);
    put_num("output_duration", s.output_duration);
    put_ease("output_ease", s.output_ease);
    put_flag("item_same", s.items.same_item);
    put_num("item_same_delay", s.items.same_item_delay);
    put_num("item_same_duration", s.items.same_item_shake_duration);
    put_num("item_same_wait", s.items.same_item_shake_wait);
    put_num("item_same_strength", s.items.same_item_shake_strength);
    put_num("item_same_frequency", s.items.same_item_shake_frequency);
    put_flag("item_quick", s.items.quick);
    put_num("item_quick_duration", s.items.quick_duration);
    put_flag("item_move", s.items.move_item);
    put_num("item_move_duration", s.items.move_duration);
    put_ease("item_move_ease", s.items.move_ease);
    put_flag("item_finish", s.items.finish);
    put_num("item_finish_strength", s.items.finish_strength);
    put_num("item_finish_duration", s.items.finish_duration);
    put_flag("item_pickup", s.items.pickup);
    put_num("item_pickup_duration", s.items.pickup_duration);
    put_ease("item_pickup_ease", s.items.pickup_ease);
    put_flag("hud_zoom", s.hud_zoom);
    put_flag("hud_zoom_rewind", s.hud_zoom_rewind);
    put_num("hud_zoom_in_duration", s.hud.zoom_in_duration);
    put_ease("hud_zoom_in_ease", s.hud.zoom_in_ease);
    put_num("hud_zoom_scale", s.hud.zoom_scale);
    put_num("hud_zoom_out_duration", s.hud.zoom_out_duration);
    put_ease("hud_zoom_out_ease", s.hud.zoom_out_ease);
    put_flag("hud_name", s.hud_name);
    put_num("hud_name_move_duration", s.hud.name_move_duration);
    put_num("hud_name_move_y", s.hud.name_move_y);
    put_ease("hud_name_move_ease", s.hud.name_move_ease);
    put_num("hud_name_alpha_duration", s.hud.name_alpha_duration);
    put_ease("hud_name_alpha_ease", s.hud.name_alpha_ease);
    put_flag("hud_attack", s.hud_attack);
    put_num("hud_attack_angle", s.hud.attack_max_angle);
    put_flag("hud_use", s.hud_use);
    put_num("hud_use_strength", s.hud.use_strength);
    put_flag("hud_selector", s.hud_selector);
    put_num("hud_selector_speed", s.hud.selector_speed);
    put_flag("hud_lack", s.hud_lack);
    put_num("hud_lack_duration", s.hud.lack_duration);
    put_num("hud_lack_strength", s.hud.lack_shake_strength);
    put_flag("hud_experience", s.hud_experience);
    put_num("hud_exp_duration", s.hud.exp_duration);
    put_ease("hud_exp_ease", s.hud.exp_ease);
    put_num("hud_exp_scale", s.hud.exp_scale);
    put_flag("hud_armor", s.hud_armor);
    put_num("hud_armor_duration", s.hud.armor_duration);
    put_num("hud_armor_up_scale", s.hud.armor_up_scale);
    put_ease("hud_armor_up_ease", s.hud.armor_up_ease);
    put_num("hud_armor_down_strength", s.hud.armor_down_strength);
    put_flag("chat_open", s.overlay.chat_open);
    put_flag("chat_close", s.overlay.chat_close);
    put_flag("chat_message", s.overlay.chat_message);
    put_num("chat_move", s.overlay.chat_move);
    put_ease("chat_move_ease", s.overlay.chat_move_ease);
    put_num("chat_fade", s.overlay.chat_fade);
    put_ease("chat_fade_ease", s.overlay.chat_fade_ease);
    put_num("chat_close_speed", s.overlay.chat_close_speed);
    put_num("message_move", s.overlay.message_move);
    put_ease("message_move_ease", s.overlay.message_move_ease);
    put_num("message_fade", s.overlay.message_fade);
    put_ease("message_fade_ease", s.overlay.message_fade_ease);
    put_flag("boss_show", s.overlay.boss_show);
    put_flag("boss_hide", s.overlay.boss_hide);
    put_flag("boss_shake", s.overlay.boss_shake);
    put_num("boss_show_move", s.overlay.boss_show_move);
    put_ease("boss_show_ease", s.overlay.boss_show_ease);
    put_num("boss_show_fade", s.overlay.boss_show_fade);
    put_ease("boss_show_fade_ease", s.overlay.boss_show_fade_ease);
    put_num("boss_hide_move", s.overlay.boss_hide_move);
    put_ease("boss_hide_ease", s.overlay.boss_hide_ease);
    put_num("boss_hide_fade", s.overlay.boss_hide_fade);
    put_ease("boss_hide_fade_ease", s.overlay.boss_hide_fade_ease);
    put_num("boss_shake_duration", s.overlay.boss_shake_duration);
    put_num("boss_shake_strength", s.overlay.boss_shake_strength);
}

fn refresh_settings_ui(game: &mut Game<'_>) {
    if let Some(idx) = game
        .settings
        .mods
        .installed
        .iter()
        .position(|m| m.id == MOD_ID)
    {
        game.native_settings_refresh(idx);
    }
}

pub fn reload_settings(game: &Game<'_>) {
    load(game);
}

pub fn settings_changed(game: &mut Game<'_>, owner: &str, key: &str) {
    if owner == "smooth_scrolling" || owner == "inventory_dynamics" {
        refresh_peers(game, true);
        return;
    }
    if owner != MOD_ID {
        return;
    }
    if key == "style" {
        let style = parse_style(game.stored_setting(MOD_ID, "style"));
        let enable = game
            .stored_setting(MOD_ID, "enable")
            .map_or(true, |v| v == "true");
        let preset = Settings::for_style(style, enable);
        store_all_settings(game, &preset, style);
        refresh_settings_ui(game);
    } else if key == "reset_defaults"
        && game
            .stored_setting(MOD_ID, "reset_defaults")
            .is_some_and(|v| v == "true")
    {
        let defaults = Settings::default();
        store_all_settings(game, &defaults, StylePreset::Default);
        refresh_settings_ui(game);
    }
    load(game);
}

/// Attaches the packaged `icon.png` bytes to `gui_tween`'s entry in Horizon's Mods screen.
pub fn attach_icon(game: &mut Game<'_>) {
    if let Some(info) = game.settings.mods.info.get_mut(MOD_ID)
        && info.icon.is_none()
    {
        info.icon = Some(std::sync::Arc::from(gui_tween_core::ICON_PNG));
    }
}

fn now(h: &mut Host) -> f64 {
    h.epoch
        .get_or_insert_with(Instant::now)
        .elapsed()
        .as_secs_f64()
}

pub fn hud_ticks() -> f32 {
    (HOST.with_borrow_mut(now) * f64::from(TICKS_PER_SECOND)) as f32
}

fn animate_key(h: &mut Host, game: &Game<'_>) -> Option<u8> {
    let key = game.screen as u8;
    let animated = is_animated(game.screen);
    h.key = Some(key);
    h.animated = animated;
    animated.then_some(key)
}

pub fn window_begin(game: &Game<'_>, batch: &HudBatch) {
    let fade_items = HOST.with_borrow_mut(|h| {
        let animated = animate_key(h, game).is_some();
        let s = settings::current();
        h.frame = h.cache.map(|f| (f, batch.vertices.len()));
        h.snap_start = (animated && s.enable && s.window_close).then_some(batch.vertices.len());
        h.snap_start.is_some() || h.cache.is_some_and(|frame| frame.alpha != 1.0)
    });
    let creative_catalog_rect = if game.screen == Screen::Creative && !game.creative_inventory_open() {
        let (ox, oy) = game.inventory_origin(batch);
        Some([ox + 8.0, oy + 17.0, 9.0 * 18.0, 5.0 * 18.0])
    } else {
        None
    };
    ITEMS.with_borrow_mut(|i| {
        i.capture_ranges = fade_items;
        i.drawing_carried = false;
        i.active_slot = None;
        i.slot_fx = None;
        i.hover_seen_cursor = false;
        i.creative_catalog_rect = creative_catalog_rect;
        i.flights_drawn = false;
        i.slot_dirty = false;
        i.slot_seen = 0;
        i.slot_now.clear();
        i.debug_slots.clear();
        i.item_ranges.clear();
    });
}

pub fn window_end(game: &Game<'_>, batch: &mut HudBatch) {
    draw_flights(game, batch);
    flush_pending(batch);
    tooltip_end(batch);
    ITEMS.with_borrow_mut(|i| {
        i.capture_ranges = false;
        i.drawing_carried = false;
        i.active_slot = None;
        // Cursor moved off all slots onto background: rewind any lingering hover tween.
        if !i.hover_seen_cursor
            && let Some(old) = i.hovered.take()
            && let Some(tw) = i.hover.get_mut(&old)
        {
            tw.set_rewind(true);
        }
    });
    if let Some(start) = HOST.with_borrow_mut(|h| h.snap_start.take()) {
        record_ghost(batch, start);
    }
    draw_debug_window(game, batch);
    let frame = HOST.with_borrow_mut(|h| h.frame.take());
    if let Some((frame, start)) = frame.or_else(|| draw_ghost(game, batch)) {
        transform_window(batch, frame, start);
    }
    draw_probe(game, batch);
}

/// Upstream `enableDebugWindow`: draws the current container identifier in red above the panel
/// (`leftPos + 12, topPos - 10`; `- 30` for creative) and each slot's index in red at `(x + 1, y + 1)`.
fn draw_debug_window(game: &Game<'_>, batch: &mut HudBatch) {
    let s = settings::current();
    if !s.enable || !s.debug_window {
        return;
    }
    if !matches!(game.screen, Screen::Inventory | Screen::Creative) {
        return;
    }
    let (left_pos, top_pos) = game.inventory_origin(batch);
    let x = left_pos + 12.0;
    let y = top_pos - if game.screen == Screen::Creative { 40.0 } else { 10.0 };
    let label = match game.remote_menu_type().filter(|m| !m.is_empty()) {
        Some(menu) => format!("{} ({menu})", game.screen.id()),
        None => game.screen.id().to_owned(),
    };
    batch.text(&game.gui.atlas, &label, x, y, DEBUG_RED, false);
    let slots = ITEMS.with_borrow_mut(|i| std::mem::take(&mut i.debug_slots));
    for (slot, sx, sy) in slots {
        batch.text(
            &game.gui.atlas,
            &slot.to_string(),
            sx + 1.0,
            sy + 1.0,
            DEBUG_RED,
            true,
        );
    }
}

/// Draws active flying item copies (`QUICK_MOVE`, `SWAP`, `PICKUP_ALL`) once per frame, scaled by
/// `click_scale` when hover is enabled (mirroring upstream `renderMoveItem` -> `extractFloatingItem`).
/// When Inventory Dynamics handles slot-to-slot flights, `i.motion` only holds cursor-bound `PICKUP_ALL`
/// flights so both mods compose without duplicating flights or losing double-click gather.
fn draw_flights(game: &Game<'_>, batch: &mut HudBatch) {
    let s = settings::current();
    let animated = HOST.with_borrow_mut(|h| animate_key(h, game).is_some());
    if !animated || !s.enable || !s.items.move_item {
        return;
    }
    let flights = ITEMS.with_borrow_mut(|i| {
        if i.flights_drawn || !i.motion.has_flights() {
            return Vec::new();
        }
        i.flights_drawn = true;
        let cursor_y_off = if game.carried.is_some() { 16.0 } else { 8.0 };
        let cursor_target = (game.cursor.0 - 8.0, game.cursor.1 - cursor_y_off);
        let pos = &i.slot_pos;
        i.motion
            .flying_items(&s.items, |n| pos.get(&n).copied(), cursor_target)
    });
    if flights.is_empty() {
        return;
    }
    flush_pending(batch);
    ITEMS.with_borrow_mut(|i| i.drawing_flight = true);
    for ((fx, fy), (kind, count)) in flights {
        let stack = ItemStack { count, ..kind };
        game.draw_item(batch, &stack, fx, fy);
    }
    flush_pending(batch);
    ITEMS.with_borrow_mut(|i| i.drawing_flight = false);
}

/// Development aid: `GUI_TWEEN_PROBE=1` paints a 4x4 GUI px square at the top left whose colour carries the
/// window animation clock (red = ticks since open x 20, green = ticks since close x 20, blue = 200), so a
/// screenshot can be matched to the animation tick it shows.
fn draw_probe(game: &Game<'_>, batch: &mut HudBatch) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("GUI_TWEEN_PROBE").is_some()) {
        return;
    }
    let (open, close) = HOST.with_borrow(|h| h.window.probe(h.frame_t));
    let channel = |v: Option<f32>| (v.unwrap_or(0.0) * 20.0).clamp(0.0, 255.0) as u32;
    // HUD colours are 0xAABBGGRR.
    let color = 0xff00_0000 | (200 << 16) | (channel(close) << 8) | channel(open);
    batch.fill(&game.gui.atlas, 0.0, 0.0, 4.0, 4.0, color);
}

/// Copies the screen's untransformed geometry (it is replaced every frame, reusing the buffers).
fn record_ghost(batch: &HudBatch, start: usize) {
    let end = batch.vertices.len();
    HOST.with_borrow_mut(|h| {
        let g = &mut h.ghost;
        g.vertices.clear();
        g.vertices.extend_from_slice(&batch.vertices[start..end]);
        g.blends.clear();
        g.blends
            .extend(batch.blends.iter().filter_map(|(range, blend)| {
                let left = range.start.max(start as u32);
                let right = range.end.min(end as u32);
                (left < right).then(|| (left - start as u32..right - start as u32, *blend))
            }));
        // Keep decoded on-demand GUI pictures alive while the close animation plays.
        g.pictures.clear();
        if g.blends.iter().any(|(_, b)| matches!(b, Blend::Picture(_))) {
            g.pictures.extend(batch.pictures.iter().cloned());
        }
        g.size = [batch.width, batch.height];
        g.items.clear();
        ITEMS.with_borrow(|i| {
            g.items.extend(
                i.item_ranges
                    .iter()
                    .filter(|&&(s, _)| s >= start)
                    .map(|&(s, e)| (s - start, e - start)),
            );
        });
    });
}

/// After the real close, appends the snapshot in its close pose. Returns the pose and where it starts.
/// Only renders over `Screen::Playing` so opening another screen (Pause, Options, Chat, or a mod
/// screen such as Better Clouds / Inventory Dynamics) immediately clears the ghost.
fn draw_ghost(game: &Game<'_>, batch: &mut HudBatch) -> Option<(Frame, usize)> {
    if game.screen != Screen::Playing {
        if !matches!(game.screen, Screen::Inventory | Screen::Creative) {
            HOST.with_borrow_mut(|h| {
                h.window.clear_close();
                h.ghost.pictures.clear();
            });
        }
        return None;
    }
    HOST.with_borrow_mut(|h| {
        if !h.window.is_closing() {
            return None;
        }
        let s = settings::current();
        let Some(frame) = h.window.ghost_frame(h.frame_t, &s) else {
            h.ghost.pictures.clear();
            return None;
        };
        let g = &h.ghost;
        if g.vertices.is_empty() || g.size != [batch.width, batch.height] {
            h.window.clear_close();
            h.ghost.pictures.clear();
            return None;
        }
        let start = batch.vertices.len();
        batch.vertices.extend_from_slice(&g.vertices);
        let base = start as u32;
        batch.blends.extend(
            g.blends
                .iter()
                .map(|(r, b)| (r.start + base..r.end + base, *b)),
        );
        if !g.pictures.is_empty() {
            batch.pictures.extend(g.pictures.iter().cloned());
        }
        ITEMS.with_borrow_mut(|i| {
            i.item_ranges.clear();
            i.item_ranges
                .extend(g.items.iter().map(|&(s, e)| (s + start, e + start)));
        });
        Some((frame, start))
    })
}

fn transform_window(batch: &mut HudBatch, frame: Frame, start: usize) {
    let (w, hgt) = (batch.width, batch.height);
    let viewport = [batch.width * batch.scale, batch.height * batch.scale];
    if frame.dx != 0.0 || frame.dy != 0.0 {
        let first = batch
            .blends
            .partition_point(|(range, _)| (range.start as usize) < start);
        for (_, blend) in &mut batch.blends[first..] {
            if let Blend::Depth(scissor) | Blend::DepthGlint(scissor) = blend {
                *scissor = map_scissor(
                    *scissor,
                    viewport,
                    [0.0; 2],
                    1.0,
                    [frame.dx * batch.scale, frame.dy * batch.scale],
                );
            }
        }
    }
    let Some(vertices) = batch.vertices.get_mut(start..) else {
        return;
    };
    ITEMS.with_borrow(|i| animate_window_vertices(vertices, frame, start, w, hgt, &i.item_ranges));
}

fn animate_window_vertices(
    vertices: &mut [horizon_client::hud::HudVertex],
    frame: Frame,
    start: usize,
    w: f32,
    hgt: f32,
    item_ranges: &[(usize, usize)],
) {
    if frame.dx == 0.0 && frame.dy == 0.0 && frame.alpha == 1.0 && frame.dim == 1.0 {
        return;
    }
    let mut items = item_ranges.iter().copied().peekable();
    for (qi, quad) in vertices.chunks_mut(6).enumerate() {
        let first = start + qi * 6;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for v in quad.iter() {
            min_x = min_x.min(v.pos[0]);
            max_x = max_x.max(v.pos[0]);
            min_y = min_y.min(v.pos[1]);
            max_y = max_y.max(v.pos[1]);
        }
        // The dimmed backdrop covers the whole screen: it fades but does not slide.
        let backdrop = min_x <= 0.0 && min_y <= 0.0 && max_x >= w && max_y >= hgt;
        let (dx, dy, k) = if backdrop {
            (0.0, 0.0, frame.dim)
        } else {
            (frame.dx, frame.dy, frame.alpha)
        };
        // Upstream fades items and text only (`pushAlpha`); panel sprites and fills stay opaque.
        while items.peek().is_some_and(|&(_, end)| end <= first) {
            items.next();
        }
        let fades = backdrop || items.peek().is_some_and(|&(begin, _)| begin <= first);
        for v in quad.iter_mut() {
            v.pos[0] += dx;
            v.pos[1] += dy;
            if !fades && v.text != 1 {
                continue;
            }
            let a = ((v.color >> 24) & 0xff) as f32 * k;
            v.color = (v.color & 0x00ff_ffff) | ((a as u32) << 24);
        }
    }
}

/// Returns true to cancel the key: an Escape / inventory key on an animated screen starts the close
/// animation, and pressing Drop (`Q`) with an empty main hand triggers the HUD lack shake.
pub fn close_key(game: &Game<'_>, key: KeyCode) -> bool {
    if key == KeyCode::KeyQ
        && game.screen == Screen::Playing
        && game.player.is_some()
        && !game.spectator()
    {
        if game.inventory.get(game.selected).and_then(|s| s.as_ref()).is_none() {
            super::gui_tween_hud::trigger_lack();
        }
        return false;
    }
    let closes = match key {
        KeyCode::Escape => true,
        KeyCode::KeyE => !(game.screen == Screen::Creative && game.creative_screen.tab().search),
        _ => false,
    };
    if !closes {
        return false;
    }
    HOST.with_borrow_mut(|h| {
        let Some(k) = animate_key(h, game) else {
            return false;
        };
        let t = now(h);
        let s = settings::current();
        // Never cancel the key: the screen closes now and its snapshot animates (see `Ghost`).
        h.window.begin_close(Some(k), t, &s);
        false
    })
}

/// Per-frame preparation at the start of the frame's layers. Called every frame with `&mut Game`.
pub fn close_tick(game: &mut Game<'_>) {
    HOST.with_borrow_mut(|h| {
        if !h.loaded {
            h.loaded = true;
            load(game);
        }
    });
    refresh_peers(game, false);
    if game.player.is_none() {
        super::gui_tween_hud::clear_world();
        super::gui_tween_overlay::clear_world();
    }
    let sig = container_sig(game);
    items_frame(sig, game.carried.as_ref(), game.cursor);
    frame_prepare(game);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ContainerSig {
    screen: u8,
    container: Option<(i32, i32, i32)>,
    station: Option<(u8, [i32; 3])>,
    creative_inventory: bool,
}

fn container_sig(game: &Game<'_>) -> Option<ContainerSig> {
    if !matches!(game.screen, Screen::Inventory | Screen::Creative) {
        return None;
    }
    Some(ContainerSig {
        screen: game.screen as u8,
        container: game.container,
        station: game.station.as_ref().map(|st| (st.kind as u8, st.pos)),
        creative_inventory: game.creative_inventory_open(),
    })
}

// ---- Item effects ------------------------------------------------------------

use gui_tween_core::{
    drag::{DragTween, click_pulse},
    ease::tween as lerp,
    slots::{Change, SlotFx, SlotMotion, classify},
    tween::{TICKS_PER_SECOND, Tween},
};
use horizon_client::items::ItemStack;
use std::collections::HashMap;

/// Geometry appended since `start` that still has to be transformed once the draw call is over
/// (`draw_item_decorations` and `draw_slot_item` cannot be given a RETURN hook).
struct Pending {
    start: usize,
    centre: (f32, f32),
    scale: f32,
    angle: f32,
    /// Only the count glyphs (decorations) instead of the whole range.
    text_only: bool,
    decoration: Option<(f32, f32)>,
    /// Translation after the scale/rotation (same-item shake).
    offset: (f32, f32),
}

#[derive(Clone, Copy)]
enum OutputAnim {
    Create(Tween),
    /// Upstream `outputSlotTween` "add" variant: punch(0.3, 1, p) when the same item gains count.
    Add { elapsed: f32, duration: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum HoverKey {
    Slot(usize),
    CreativeCatalog(usize, usize),
}

#[derive(Clone, Copy)]
struct SlotEffect {
    output_scale: Option<f32>,
    motion_scale: Option<f32>,
    offset: (f32, f32),
}

impl OutputAnim {
    fn advance(&mut self, dt: f32) {
        match self {
            Self::Create(tw) => tw.advance(dt),
            Self::Add { elapsed, duration } => {
                *elapsed = (*elapsed + dt).min(*duration);
            }
        }
    }

    fn finished(self) -> bool {
        match self {
            Self::Create(tw) => tw.finished(),
            Self::Add { elapsed, duration } => duration <= 0.0 || elapsed >= duration,
        }
    }

    fn scale(self) -> f32 {
        match self {
            Self::Create(tw) => tw.value(),
            Self::Add { elapsed, duration } => {
                if duration <= 0.0 || elapsed >= duration {
                    1.0
                } else {
                    punch(0.3, 1, elapsed / duration)
                }
            }
        }
    }
}

#[derive(Default)]
struct Items {
    last_t: Option<f64>,
    dt: f32,
    /// When the current continuous tooltip run began (only reset after a frame with no tooltip,
    /// matching upstream `lastHoverSlot == null || !lastHoverSlot.hasItem()`).
    tip_began: Option<f64>,
    tip_seen: bool,
    tip_start: Option<usize>,
    hover: HashMap<HoverKey, Tween>,
    hovered: Option<HoverKey>,
    hover_seen_cursor: bool,
    pending: Option<Pending>,
    cur: Option<Pending>,
    drag: DragTween,
    carried_seen: bool,
    drawing_carried: bool,
    click_start: Option<f64>,
    outputs: HashMap<usize, (ItemStack, OutputAnim, bool)>,
    /// Currently active `draw_slot_item` call: `(slot, x, y, drag_preview)`.
    active_slot: Option<(usize, f32, f32, bool)>,
    /// Per-slot effects computed in `slot_begin` for priority combination in `item_begin`.
    slot_fx: Option<(usize, SlotEffect)>,
    creative_catalog_rect: Option<[f32; 4]>,
    motion: SlotMotion<ItemStack>,
    slot_now: HashMap<usize, Option<(ItemStack, u32)>>,
    slot_prev: HashMap<usize, Option<(ItemStack, u32)>>,
    slot_pos: HashMap<usize, (f32, f32)>,
    slot_dirty: bool,
    slot_seen: usize,
    container_sig: Option<ContainerSig>,
    carried_prev: Option<(ItemStack, u32)>,
    /// Carried state at the last frame where `slot_prev` changed, for PICKUP_ALL diffing across frames.
    carried_at_slots: Option<(ItemStack, u32)>,
    /// When the carried stack last changed (seconds); slot updates may arrive a few frames later.
    carried_changed_at: Option<f64>,
    /// True while `draw_flights` is painting flying item copies.
    drawing_flight: bool,
    flights_drawn: bool,
    /// Slot positions recorded this frame for `debug_window` index overlays.
    debug_slots: Vec<(usize, f32, f32)>,
    /// Vertex ranges of item models drawn this frame: the window fade applies to items and text only (upstream `pushAlpha`).
    item_start: Option<usize>,
    capture_ranges: bool,
    item_ranges: Vec<(usize, usize)>,
}

thread_local! { static ITEMS: RefCell<Items> = RefCell::new(Items::default()); }

/// Per frame (called from `close_tick`, at the start of the frame's layers).
fn items_frame(sig: Option<ContainerSig>, carried: Option<&ItemStack>, cursor: (f32, f32)) {
    let t = HOST.with_borrow_mut(now);
    let yield_flights = peer_id_flight();
    ITEMS.with_borrow_mut(|i| {
        if !i.tip_seen {
            i.tip_began = None;
        }
        i.tip_seen = false;
        if !i.carried_seen {
            i.drag.stop();
        }
        i.carried_seen = false;
        i.dt = i.last_t.replace(t).map_or(0.0, |p| {
            ((t - p) as f32 * TICKS_PER_SECOND).clamp(0.0, 10.0)
        });
        let dt = i.dt;
        if !i.hover.is_empty() {
            for tw in i.hover.values_mut() {
                tw.advance(dt);
            }
            i.hover.retain(|_, tw| !(tw.is_rewinding() && tw.finished()));
        }
        if !i.outputs.is_empty() {
            i.outputs
                .retain(|_, (_, _, seen)| std::mem::replace(seen, false));
            for (_, anim, _) in i.outputs.values_mut() {
                anim.advance(dt);
            }
        }
        // Container item motion: classify what changed since the previous drawn frame (upstream reacts to its click packet).
        let s = settings::current();
        let carried = carried.map(kind_of);
        if carried != i.carried_prev {
            i.carried_changed_at = Some(t);
        }
        let recent = i.carried_changed_at.is_some_and(|at| t - at < 0.3);
        if yield_flights {
            i.motion.clear_slot_flights();
        }
        // Reset container motion/hover/click state immediately when closing or switching containers
        // (even when the new container has the exact same slot count, e.g. chest -> chest or anvil -> grindstone).
        if sig != i.container_sig {
            i.container_sig = sig;
            i.slot_prev.clear();
            i.slot_now.clear();
            i.slot_pos.clear();
            i.slot_dirty = false;
            i.slot_seen = 0;
            i.hover.clear();
            i.hovered = None;
            i.hover_seen_cursor = false;
            i.active_slot = None;
            i.slot_fx = None;
            i.creative_catalog_rect = None;
            i.click_start = None;
            i.drag.stop();
            i.outputs.clear();
            i.motion.clear();
            i.carried_at_slots = carried.clone();
        } else if i.slot_seen > 0 {
            if i.slot_dirty {
                if i.slot_prev.len() == i.slot_seen && i.slot_now.len() == i.slot_seen {
                    let changes = classify(
                        &i.slot_prev,
                        &i.slot_now,
                        &i.carried_at_slots,
                        &carried,
                        recent,
                    );
                    if !changes.is_empty() {
                        // Placing a stack with a single-frame move+click skips seeing the slot empty under the cursor;
                        // clear its hover tween so the placed stack shrinks to rest instead of hovering to 1.2x.
                        for c in &changes {
                            if let Change::Pickup(slot) = *c
                                && let Some(&(sx, sy)) = i.slot_pos.get(&slot)
                                && cursor.0 >= sx - 1.0
                                && cursor.0 < sx + 17.0
                                && cursor.1 >= sy - 1.0
                                && cursor.1 < sy + 17.0
                            {
                                let key = HoverKey::Slot(slot);
                                i.hover.remove(&key);
                                i.hovered = Some(key);
                            }
                        }
                        i.motion.start_with_mode(
                            &changes,
                            &s.items,
                            yield_flights,
                            INVENTORY_DYNAMICS_FLIGHT_TICKS,
                        );
                        i.carried_at_slots = carried.clone();
                    } else if !recent {
                        i.carried_at_slots = carried.clone();
                    }
                    i.slot_prev = std::mem::take(&mut i.slot_now);
                    i.motion.reconcile_live(&i.slot_prev);
                } else {
                    i.motion.clear();
                    i.carried_at_slots = carried.clone();
                    if i.slot_now.len() == i.slot_seen {
                        i.slot_prev = std::mem::take(&mut i.slot_now);
                    } else {
                        i.slot_prev.clear();
                        i.slot_now.clear();
                    }
                }
            } else if i.slot_seen != i.slot_prev.len() {
                i.slot_prev.clear();
                i.slot_pos.clear();
                i.motion.clear();
                i.carried_at_slots = carried.clone();
            } else if !recent {
                i.carried_at_slots = carried.clone();
            }
            i.slot_dirty = false;
            i.slot_seen = 0;
        } else if !i.slot_prev.is_empty() {
            i.slot_prev.clear();
            i.slot_pos.clear();
            i.motion.clear();
            i.carried_at_slots = carried.clone();
        }
        let changed = carried.as_ref().map(|c| &c.0) != i.carried_prev.as_ref().map(|c| &c.0);
        i.motion
            .advance_same_item(carried.is_some(), changed, dt, &s.items);
        i.motion.advance(dt, &s.items);
        i.carried_prev = carried;
    });
}

pub fn tooltip_begin(game: &Game<'_>, batch: &mut HudBatch, _stack: &ItemStack) {
    draw_flights(game, batch);
    flush_pending(batch);
    slot_end();
    let s = settings::current();
    let animated = HOST.with_borrow_mut(|h| animate_key(h, game).is_some());
    if !animated || !s.enable || !s.tooltip {
        return;
    }
    let t = HOST.with_borrow_mut(now);
    ITEMS.with_borrow_mut(|i| {
        i.tip_seen = true;
        if i.tip_began.is_none() {
            i.tip_began = Some(t);
        }
        i.tip_start = Some(batch.vertices.len());
    });
}

fn map_scissor(
    rect: [u32; 4],
    viewport: [f32; 2],
    pivot: [f32; 2],
    scale: f32,
    offset: [f32; 2],
) -> [u32; 4] {
    let map = |axis: usize, value: f32| (value - pivot[axis]) * scale + pivot[axis] + offset[axis];
    let left = map(0, rect[0] as f32).floor().clamp(0.0, viewport[0]);
    let top = map(1, rect[1] as f32).floor().clamp(0.0, viewport[1]);
    let right = map(0, rect[0] as f32 + rect[2] as f32)
        .ceil()
        .clamp(left, viewport[0]);
    let bottom = map(1, rect[1] as f32 + rect[3] as f32)
        .ceil()
        .clamp(top, viewport[1]);
    [
        left as u32,
        top as u32,
        (right - left) as u32,
        (bottom - top) as u32,
    ]
}

fn tooltip_end(batch: &mut HudBatch) {
    let Some((start, began)) =
        ITEMS.with_borrow_mut(|i| Some((i.tip_start.take()?, i.tip_began?)))
    else {
        return;
    };
    let t = HOST.with_borrow_mut(now);
    let s = settings::current();
    let tick = ((t - began) as f32 * TICKS_PER_SECOND).max(0.0);
    let p = if s.tooltip_duration <= 0.0 {
        1.0
    } else {
        tick / s.tooltip_duration
    };
    if p >= 1.0 {
        return;
    }
    let alpha = lerp(0.0, 1.0, p, s.tooltip_ease).clamp(0.0, 1.0);
    let Some(vertices) = batch.vertices.get_mut(start..) else {
        return;
    };
    // Upstream pushes a font and a sprite alpha, but in the rendered Java 26.3 frames only the text fades:
    // the tooltip background is drawn at full opacity from the first frame. Match what is rendered.
    for v in vertices.iter_mut().filter(|v| v.text == 1) {
        let a = ((v.color >> 24) & 0xff) as f32 * alpha;
        v.color = (v.color & 0x00ff_ffff) | ((a as u32) << 24);
    }
}

/// Scale and rotate the geometry in `range` about `centre`; the pixel scissor of 3D models follows.
fn transform_range(
    batch: &mut HudBatch,
    start: usize,
    centre: (f32, f32),
    scale: f32,
    angle_deg: f32,
    offset: (f32, f32),
    text_only: bool,
) {
    let (cx, cy) = centre;
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let px = batch.scale;
    let Some(vertices) = batch.vertices.get_mut(start..) else {
        return;
    };
    for v in vertices
        .iter_mut()
        .filter(|v| !text_only || (v.text == 1 && near(v.pos, centre)))
    {
        let (dx, dy) = ((v.pos[0] - cx) * scale, (v.pos[1] - cy) * scale);
        v.pos[0] = cx + dx * cos - dy * sin + offset.0;
        v.pos[1] = cy + dx * sin + dy * cos + offset.1;
    }
    if text_only {
        return;
    }
    // A rotated, scaled 16x16 box fits in a square of side 16 * scale * (|sin| + |cos|).
    let grow = (scale * (sin.abs() + cos.abs())).max(scale);
    let viewport = [batch.width * px, batch.height * px];
    let first = batch
        .blends
        .partition_point(|(range, _)| (range.start as usize) < start);
    for (_, blend) in &mut batch.blends[first..] {
        match blend {
            Blend::Depth(c) | Blend::DepthGlint(c) => {
                *c = map_scissor(
                    *c,
                    viewport,
                    [cx * px, cy * px],
                    grow,
                    [offset.0 * px, offset.1 * px],
                );
            }
            _ => {}
        }
    }
}

fn near(pos: [f32; 2], centre: (f32, f32)) -> bool {
    (pos[0] - centre.0).abs() <= 12.0 && (pos[1] - centre.1).abs() <= 12.0
}

/// Apply every deferred transform; the range ends where the next draw begins.
pub fn flush_pending(batch: &mut HudBatch) {
    if let Some(p) = ITEMS.with_borrow_mut(|i| i.pending.take()) {
        transform_range(
            batch,
            p.start,
            p.centre,
            p.scale,
            p.angle,
            p.offset,
            p.text_only,
        );
    }
}

// ---- Item hover / carried item / output slots -------------------------------

pub fn carried_begin() {
    ITEMS.with_borrow_mut(|i| {
        i.drawing_carried = true;
        i.active_slot = None;
        i.slot_fx = None;
    });
}

pub fn carried_end() {
    ITEMS.with_borrow_mut(|i| i.drawing_carried = false);
}

fn slot_end() {
    ITEMS.with_borrow_mut(|i| {
        i.active_slot = None;
        i.slot_fx = None;
    });
}

/// Upstream `extractSlotHighlightFront`: hides the front slot highlight when hover zoom is active.
pub fn slot_highlight_cancel(game: &Game<'_>, front: bool) -> bool {
    if !front {
        return false;
    }
    let s = settings::current();
    s.enable && s.hover && is_animated(game.screen)
}

fn creative_catalog_key(game: &Game<'_>, batch: &HudBatch, x: f32, y: f32) -> Option<HoverKey> {
    if game.screen != Screen::Creative || game.creative_inventory_open() {
        return None;
    }
    let (ox, oy) = game.inventory_origin(batch);
    let col = ((x - (ox + 9.0)) / 18.0).round() as isize;
    let row = ((y - (oy + 18.0)) / 18.0).round() as isize;
    if !(0..9).contains(&col) || !(0..5).contains(&row) {
        return None;
    }
    let gx = ox + 9.0 + col as f32 * 18.0;
    let gy = oy + 18.0 + row as f32 * 18.0;
    if (x - gx).abs() >= 1.0 || (y - gy).abs() >= 1.0 {
        return None;
    }
    let first = game.creative_screen.first_row(&game.pack.names);
    let idx = (first + row as usize) * 9 + col as usize;
    Some(HoverKey::CreativeCatalog(game.creative_screen.selected, idx))
}

pub fn item_begin(game: &Game<'_>, batch: &mut HudBatch, stack: &ItemStack, x: f32, y: f32) {
    flush_pending(batch);
    let model_start = batch.vertices.len();
    if let Some((zoom, scale, angle)) = super::gui_tween_hud::item(game, stack) {
        if zoom != 1.0 || scale != 1.0 || angle != 0.0 {
            ITEMS.with_borrow_mut(|i| {
                i.cur = Some(Pending {
                    start: model_start,
                    centre: (x + 8.0, y + 8.0),
                    scale: scale * zoom,
                    angle,
                    text_only: false,
                    decoration: Some((zoom, 0.0)),
                    offset: (0.0, 0.0),
                })
            });
        }
        return;
    }
    let (drawing_flight, drawing_carried, active_slot) = ITEMS.with_borrow_mut(|i| {
        if i.capture_ranges {
            i.item_start = Some(model_start);
        }
        (i.drawing_flight, i.drawing_carried, i.active_slot)
    });
    let s = settings::current();
    let animated = HOST.with_borrow_mut(|h| animate_key(h, game).is_some());
    if !animated || !s.enable {
        return;
    }
    let start = batch.vertices.len();
    let centre = (x + 8.0, y + 8.0);
    if drawing_flight {
        // Upstream `renderMoveItem` draws via `extractFloatingItem`, which scales by `clickItemScale` when hover is on.
        let scale = if s.hover { s.click_scale } else { 1.0 };
        if (scale - 1.0).abs() > 1e-4 {
            ITEMS.with_borrow_mut(|i| {
                i.cur = Some(Pending {
                    start,
                    centre,
                    scale,
                    angle: 0.0,
                    text_only: false,
                    decoration: None,
                    offset: (0.0, 0.0),
                });
            });
        }
        return;
    }
    if drawing_carried {
        // `renderFloatingItemBefore`: hover enable gates the 1.2x scale, a click pulses it,
        // dragging sways it unless Inventory Dynamics' pendulum swing is active.
        let yield_drag = peer_id_tilt();
        ITEMS.with_borrow_mut(|i| {
            i.carried_seen = true;
            let mut scale = if s.hover { s.click_scale } else { 1.0 };
            if s.click {
                if let Some(began) = i.click_start {
                    let t = HOST.with_borrow_mut(now);
                    let p = ((t - began) as f32 * TICKS_PER_SECOND) / s.click_duration.max(0.0001);
                    if p < 1.0 {
                        scale *= click_pulse(s.click_strength, p.max(0.0));
                    } else {
                        i.click_start = None;
                    }
                }
            }
            let mut angle = 0.0;
            if s.drag && !yield_drag {
                i.drag.set_pos(x);
                if i.drag.is_running() {
                    let dt = i.dt;
                    i.drag.update(dt, s.drag_params);
                    angle = i.drag.angle();
                }
            } else {
                i.drag.stop();
            }
            if (scale - 1.0).abs() > 1e-4 || angle != 0.0 {
                i.cur = Some(Pending {
                    start,
                    centre,
                    scale,
                    angle,
                    text_only: false,
                    decoration: None,
                    offset: (0.0, 0.0),
                });
            }
        });
        return;
    }
    // Determine whether this draw belongs to an active container slot or a Creative catalog cell.
    // Ignore unrelated draws (e.g. Creative tab icons, bundle tooltips, or Inventory Dynamics' flying item).
    let (key, drag_preview, slot_id) = if let Some((slot, sx, sy, preview)) = active_slot {
        if (x - sx).abs() >= 0.01 || (y - sy).abs() >= 0.01 {
            return;
        }
        (HoverKey::Slot(slot), preview, Some(slot))
    } else if let Some(k) = creative_catalog_key(game, batch, x, y) {
        (k, false, None)
    } else {
        return;
    };
    let (cx, cy) = game.cursor;
    let over = s.hover
        && cx >= x - 1.0
        && cx < x + 17.0
        && cy >= y - 1.0
        && cy < y + 17.0;
    ITEMS.with_borrow_mut(|i| {
        if over {
            i.hover_seen_cursor = true;
            if i.hovered != Some(key) {
                if let Some(old) = i.hovered.and_then(|k| i.hover.get_mut(&k)) {
                    old.set_rewind(true);
                }
                i.hovered = Some(key);
                let tw = i
                    .hover
                    .entry(key)
                    .or_insert_with(|| Tween::new(1.0, s.hover_scale, s.hover_duration, s.hover_ease));
                tw.sync_params(s.hover_scale, s.hover_duration, s.hover_ease);
                tw.set_rewind(false);
            }
        } else if i.hovered == Some(key) {
            if let Some(tw) = i.hover.get_mut(&key) {
                tw.set_rewind(true);
            }
            i.hovered = None;
        }
        let effect = slot_id
            .and_then(|sid| i.slot_fx.filter(|&(s, _)| s == sid).map(|(_, e)| e))
            .unwrap_or(SlotEffect {
                output_scale: None,
                motion_scale: None,
                offset: (0.0, 0.0),
            });
        // Upstream priority overwrite (`AbstractContainerScreenMixin`):
        // output -> hover -> quick / pickup / finish -> live quick-craft preview.
        let mut scale = 1.0;
        if let Some(out_s) = effect.output_scale {
            scale = out_s;
        }
        if s.hover
            && let Some(tw) = i.hover.get(&key)
        {
            scale = tw.value();
        }
        if let Some(m_s) = effect.motion_scale {
            scale = m_s;
        }
        if drag_preview && s.items.quick {
            scale = s.click_scale;
        }
        if (scale - 1.0).abs() > 1e-4 || effect.offset != (0.0, 0.0) {
            i.cur = Some(Pending {
                start,
                centre,
                scale,
                angle: 0.0,
                text_only: false,
                decoration: None,
                offset: effect.offset,
            });
        }
    });
}

/// Count glyphs are drawn after the model by a function that cannot be hooked, so the model's own transform
/// is repeated for them when the next draw begins.
pub fn item_end(batch: &mut HudBatch, _x: f32, _y: f32) {
    let end = batch.vertices.len();
    let p = ITEMS.with_borrow_mut(|i| {
        if let Some(s) = i.item_start.take() {
            i.item_ranges.push((s, end));
        }
        i.cur.take()
    });
    let Some(p) = p else {
        return;
    };
    transform_range(batch, p.start, p.centre, p.scale, p.angle, p.offset, false);
    let (scale, angle) = p.decoration.unwrap_or((p.scale, p.angle));
    if scale == 1.0 && angle == 0.0 && p.offset == (0.0, 0.0) {
        return;
    }
    ITEMS.with_borrow_mut(|i| {
        i.pending = Some(Pending {
            start: end,
            text_only: true,
            scale,
            angle,
            ..p
        })
    });
}

/// Returns `true` to cancel `draw_slot_item` when a destination fake item replaces the slot's real visual
/// contents until incoming flights arrive (never modifies the real inventory).
pub fn slot_begin(
    game: &Game<'_>,
    batch: &mut HudBatch,
    slot: usize,
    stack: &Option<ItemStack>,
    x: f32,
    y: f32,
    drag_preview: bool,
) -> bool {
    log_slot(slot, x, y);
    let s = settings::current();
    let animated = HOST.with_borrow_mut(|h| animate_key(h, game).is_some());
    let yield_flights = peer_id_flight();
    let fake_draw: Option<Option<ItemStack>> = ITEMS.with_borrow_mut(|i| {
        i.active_slot = None;
        i.slot_fx = None;
        if !animated || !s.enable {
            return None;
        }
        i.active_slot = Some((slot, x, y, drag_preview));
        i.slot_seen += 1;
        if !i.slot_dirty {
            let unchanged = i
                .slot_prev
                .get(&slot)
                .is_some_and(|prev| same_content(prev, stack));
            if !unchanged {
                i.slot_dirty = true;
                i.slot_now.clone_from(&i.slot_prev);
                i.slot_now.insert(slot, stack.as_ref().map(kind_of));
            }
        } else {
            i.slot_now.insert(slot, stack.as_ref().map(kind_of));
        }
        i.slot_pos.insert(slot, (x, y));
        if s.debug_window {
            i.debug_slots.push((slot, x, y));
        }
        if !yield_flights
            && let Some(fake) = i.motion.fake_item(slot)
        {
            let fake_stack = fake.as_ref().map(|(kind, count)| ItemStack {
                count: *count,
                ..kind.clone()
            });
            if let Some(fs) = &fake_stack {
                let same = i
                    .carried_prev
                    .as_ref()
                    .is_some_and(|(k, _)| same_kind(k, fs));
                let m = i.motion.fx(slot, same, s.click_scale, &s.items);
                let motion_scale = i.motion.has_scale_anim(slot).then_some(m.scale);
                if motion_scale.is_some() || m.offset != (0.0, 0.0) {
                    i.slot_fx = Some((
                        slot,
                        SlotEffect {
                            output_scale: None,
                            motion_scale,
                            offset: m.offset,
                        },
                    ));
                }
            }
            return Some(fake_stack);
        }
        if drag_preview {
            return None;
        }
        let Some(stack) = stack else {
            // Upstream keys the hover tween on the slot and drops it when the slot renders empty: a stack placed
            // under a still pointer is not enlarged until the pointer leaves the slot and comes back.
            let (cx, cy) = game.cursor;
            if s.hover
                && cx >= x - 1.0
                && cx < x + 17.0
                && cy >= y - 1.0
                && cy < y + 17.0
            {
                let key = HoverKey::Slot(slot);
                i.hover_seen_cursor = true;
                if i.hovered != Some(key) {
                    if let Some(old) = i.hovered.and_then(|k| i.hover.get_mut(&k)) {
                        old.set_rewind(true);
                    }
                }
                i.hover.remove(&key);
                i.hovered = Some(key);
            }
            return None;
        };
        let mut output_scale = None;
        if s.output && is_output_slot(game, slot) {
            use std::collections::hash_map::Entry;
            let create = || OutputAnim::Create(Tween::new(0.0, 1.0, s.output_duration, s.output_ease));
            let anim = match i.outputs.entry(slot) {
                Entry::Occupied(mut e) => {
                    if &e.get().0 != stack {
                        let next = if same_kind(&e.get().0, stack) && stack.count > e.get().0.count {
                            OutputAnim::Add {
                                elapsed: 0.0,
                                duration: s.output_duration,
                            }
                        } else {
                            create()
                        };
                        *e.get_mut() = (stack.clone(), next, true);
                    }
                    e.get_mut().2 = true;
                    e.get().1
                }
                Entry::Vacant(e) => e.insert((stack.clone(), create(), true)).1,
            };
            if !anim.finished() {
                output_scale = Some(anim.scale());
            }
        }
        let same = i
            .carried_prev
            .as_ref()
            .is_some_and(|(k, _)| same_kind(k, stack));
        let m = i.motion.fx(slot, same, s.click_scale, &s.items);
        let motion_scale = i.motion.has_scale_anim(slot).then_some(m.scale);
        if output_scale.is_some() || motion_scale.is_some() || m.offset != (0.0, 0.0) {
            i.slot_fx = Some((
                slot,
                SlotEffect {
                    output_scale,
                    motion_scale,
                    offset: m.offset,
                },
            ));
        }
        None
    });
    if let Some(fake_stack) = fake_draw {
        if let Some(fs) = fake_stack {
            game.draw_item(batch, &fs, x, y);
        }
        slot_end();
        return true;
    }
    false
}

/// A stack's kind (count zeroed, so equality means same item and components) and its count.
fn kind_of(stack: &ItemStack) -> (ItemStack, u32) {
    let mut kind = stack.clone();
    kind.count = 0;
    (kind, stack.count)
}

fn same_kind(kind: &ItemStack, stack: &ItemStack) -> bool {
    kind.item == stack.item && kind.damage == stack.damage && kind.extra == stack.extra
}

fn same_content(prev: &Option<(ItemStack, u32)>, stack: &Option<ItemStack>) -> bool {
    match (prev, stack) {
        (None, None) => true,
        (Some((kind, count)), Some(cur)) => *count == cur.count && same_kind(kind, cur),
        _ => false,
    }
}

/// Output slots matching upstream `window_slots` (and Horizon's slot numbering):
/// - `200`: 2x2 inventory and 3x3 crafting-table result
/// - `302`: furnace / blast furnace / smoker output ONLY (in chests, barrels, shulkers, hoppers,
///   dispensers and brewing stands slot `302` is a normal container slot!)
/// - `650`: station result (anvil, smithing, loom, stonecutter, grindstone, cartography, merchant)
fn is_output_slot(game: &Game<'_>, slot: usize) -> bool {
    match slot {
        200 | 650 => true,
        302 => matches!(
            game.container_kind(),
            Some(horizon_client::containers::BlockEntity::Furnace(_))
        ),
        _ => false,
    }
}

// ---- Cursor alignment ------------------------------------------------------
// The screen is drawn shifted by the animation offset while its layout (every hit area, hover highlight
// and tooltip) stays logical. `game.cursor` therefore carries the opposite shift, so that what the player
// sees under the pointer is what is hit. The shift is replaced at every frame and every non-move event;
// a `CursorMoved` event overwrites the cursor with the raw position, which resets it.

use winit::event::{ElementState, WindowEvent};

fn set_shift(game: &mut Game<'_>, new: (f32, f32)) {
    let old = HOST.with_borrow_mut(|h| std::mem::replace(&mut h.shift, new));
    game.cursor.0 += old.0 - new.0;
    game.cursor.1 += old.1 - new.1;
}

/// `hud_layers` HEAD: evaluate this frame's animation once and shift the cursor.
fn frame_prepare(game: &mut Game<'_>) {
    let off = HOST.with_borrow_mut(|h| {
        let key = animate_key(h, game);
        let t = now(h);
        h.frame_t = t;
        let s = settings::current();
        h.cache = h.window.frame(key, t, &s);
        h.desired = h.cache.map_or((0.0, 0.0), |f| (f.dx, f.dy));
        h.desired
    });
    set_shift(game, off);
}

pub fn event_begin(game: &mut Game<'_>, event: &WindowEvent) {
    if matches!(event, WindowEvent::CursorMoved { .. }) {
        HOST.with_borrow_mut(|h| h.shift = (0.0, 0.0));
        return;
    }
    let cur = HOST.with_borrow(|h| h.desired);
    set_shift(game, cur);
    if matches!(
        event,
        WindowEvent::MouseInput {
            state: ElementState::Pressed,
            ..
        }
    ) {
        let t = HOST.with_borrow_mut(now);
        let animated = HOST.with_borrow(|h| h.animated);
        if animated {
            let (cx, cy) = game.cursor;
            ITEMS.with_borrow_mut(|i| {
                let over_slot = i.slot_pos.values().any(|&(sx, sy)| {
                    cx >= sx - 1.0 && cx < sx + 17.0 && cy >= sy - 1.0 && cy < sy + 17.0
                }) || i.creative_catalog_rect.is_some_and(|[rx, ry, rw, rh]| {
                    cx >= rx && cx < rx + rw && cy >= ry && cy < ry + rh
                });
                if over_slot {
                    i.click_start = Some(t);
                    i.drag.stop(); // `restClickTime`: a click restarts the sway
                } else {
                    i.click_start = None;
                }
            });
        }
    }
}

/// Development aid: `GUI_TWEEN_LOG_SLOTS=<file>` records every (slot, x, y) once, to map station output slots.
fn log_slot(slot: usize, x: f32, y: f32) {
    static PATH: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    thread_local! { static SEEN: RefCell<std::collections::HashSet<(usize, i32, i32)>> = RefCell::new(Default::default()); }
    let Some(path) = PATH.get_or_init(|| std::env::var_os("GUI_TWEEN_LOG_SLOTS")) else {
        return;
    };
    if SEEN.with_borrow_mut(|s| s.insert((slot, x as i32, y as i32))) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{slot} {} {}", x as i32, y as i32);
        }
    }
}
