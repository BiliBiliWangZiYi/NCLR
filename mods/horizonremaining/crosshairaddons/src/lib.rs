//! Crosshair Addons for Horizon: a translation of Walksy's Crosshair Addons 2.2.3 for 26.3 (MIT,
//! github.com/Walksy/Crosshair-Addons).
//!
//! Each Java class is the module of the same name (`CrosshairCenter.java` is `crosshair_center.rs`,
//! `manager/AddonStateManager.java` is `manager/addon_state_manager.rs`, …). `CrosshairAddons.java`
//! is this file: its WalksyLib events are Horizon hooks.
//!
//! The three mixins have no Horizon function to patch, so they are done with Horizon's layer hooks:
//! `CrosshairMixin` (centre the crosshair) and `GuiGraphicsExtractorMixin` (move the vanilla attack
//! indicator below an icon) cancel the `minecraft:crosshair` layer and draw it again, moved; the
//! icons are drawn after the layer. `FireworkRocketEntityMixin` reads the rocket's `life` and its
//! item: no mod call gives a client either, so a patch reads them from the game's rockets.
//!
//! The settings screen is WalksyLib's, vendored in `walksylib/` and built from `menu.rs`.

pub mod addon_hud;
pub mod config {
    pub mod crosshair_addons_config;
    pub mod default_icons;
    pub mod state;
}
pub mod crosshair_center;
pub mod manager {
    pub mod addon_state_manager;
}
pub mod menu;
pub mod shield_state;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use mod_api::client::hud_layout::{Blend, PoseOp};
use mod_api::{
    self, ArmPose, CameraType, ClientAttackTargetEvent, ClientHost, ClientPacketBodyEvent, ClientTickPostEvent, Flow,
    GameMode, GetArmPoseEvent, GuiDraw, GuiLayerPostEvent, GuiLayerPreEvent, Hooks, Registrar, RegistrationContext,
    RenderFramePostEvent, ScreenCharTypedPreEvent, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, SettingSpec,
};
use walksylib::pixel_grid::PixelGridAnimation;

pub use menu::{MOD_SCREEN, opened_from_mods_page, take_opened_from_mods_page};

use addon_hud::Placement;
use config::crosshair_addons_config as cfg;
use config::state::State;
use manager::addon_state_manager::{self, AddonStateManager};

/// `ClientboundGameEventPacket.PLAY_ARROW_HIT_SOUND`.
const ARROW_HIT_EVENT: u8 = 6;
/// `EntityEvent.SHIELD_DISABLED`.
const SHIELD_DISABLED_EVENT: u8 = 30;
const CROSSHAIR_SPRITE: &str = "hud/crosshair";

#[derive(Default)]
struct CrosshairAddons;

/// The game drew its crosshair layer this frame.
static CROSSHAIR_DRAWN: AtomicBool = AtomicBool::new(false);

static STATE_MANAGER: LazyLock<Mutex<AddonStateManager>> = LazyLock::new(|| Mutex::new(AddonStateManager::new()));

fn state_manager() -> MutexGuard<'static, AddonStateManager> {
    STATE_MANAGER.lock().unwrap_or_else(|e| e.into_inner())
}

/// The visibility of an icon's HUD element.
fn icon_visible(host: &dyn ClientHost, state: State) -> bool {
    addons_visible(host) && state_manager().get(host, state)
}

fn rocket_progress() -> f32 {
    state_manager().get_rocket_progress()
}

/// The animation of a state's icon, with its HUD element's id.
fn icon_of<'a>(c: &'a cfg::CrosshairAddonsConfig, state: State) -> (&'static str, &'a PixelGridAnimation) {
    match state {
        State::Indicator => (menu::HUD_INDICATOR, &c.entity_indicator_addon),
        State::Elytra => (menu::HUD_ELYTRA, &c.elytra_addon),
        State::Rocket => (menu::HUD_ROCKET, &c.rocket_addon),
        State::Hitmarker => (menu::HUD_HITMARKER, &c.hitmarker_addon),
        State::ShieldIndicator => (menu::HUD_SHIELD_INDICATOR, &c.shield_indicator_addon),
        State::ShieldBreak => (menu::HUD_SHIELD_BREAK, &c.shield_break_addon),
    }
}

/// `CrosshairAddons.addonsVisible`.
fn addons_visible(host: &dyn ClientHost) -> bool {
    let c = cfg::get();
    c.mod_enabled && (host.camera_type() == CameraType::FirstPerson || c.show_in_third_person)
}

/// The shift of the crosshair and the icons when "Center Crosshair" is on.
fn center_offset(host: &dyn ClientHost, gui: [f32; 2]) -> [f32; 2] {
    let Some(scale) = host.gui_scale() else {
        return [0.0, 0.0];
    };
    let scale = scale as f64;
    let w = (gui[0] as f64 * scale).round() as i32;
    let h = (gui[1] as f64 * scale).round() as i32;
    [
        crosshair_center::offset(w.max(0) as u32, gui[0] as i32, scale),
        crosshair_center::offset(h.max(0) as u32, gui[1] as i32, scale),
    ]
}

impl CrosshairAddons {
    /// The icons shown this frame, in the order their HUD spaces were registered: the state and
    /// the rocket crop.
    fn visible_icons(&self, host: &dyn ClientHost) -> Vec<(State, Option<f32>)> {
        let manager = state_manager();
        let mut out = Vec::new();
        for state in [
            State::Indicator,
            State::Elytra,
            State::Rocket,
            State::Hitmarker,
            State::ShieldIndicator,
            State::ShieldBreak,
        ] {
            if manager.get(host, state) {
                let crop = (state == State::Rocket).then(|| manager.get_rocket_progress());
                out.push((state, crop));
            }
        }
        out
    }

    /// Where vanilla's crosshair attack indicator goes, below any icon that overlaps it
    /// (`GuiGraphicsExtractorMixin.crosshairaddons$attackIndicatorY`); `None` leaves it where it is.
    fn attack_indicator_y(&self, host: &dyn ClientHost, gui: [f32; 2], shift: [f32; 2]) -> Option<i32> {
        let (w, h) = (gui[0] as i32, gui[1] as i32);
        let ix = w / 2 - 8;
        let default_iy = h / 2 - 7 + 16;
        let mut iy = default_iy;
        let icons = self.visible_icons(host);
        let c = cfg::get();
        for (state, _) in icons {
            let (id, animation) = icon_of(&c, state);
            let Placement { x, y, width, height, .. } = addon_hud::place(id, animation, gui, shift);
            let (a_l, a_r, a_t, a_b) = (x as i32, (x + width) as i32, y as i32, (y + height) as i32);
            if a_l < ix + 16 && a_r > ix && a_t < iy + 16 && a_b > iy {
                let candidate = a_b + c.attack_indicator_gap;
                if candidate > iy {
                    iy = candidate;
                }
            }
        }
        (iy != default_iy).then_some(iy)
    }
}

#[mod_api::horizon_mod]
impl Hooks for CrosshairAddons {
    /// `onInitialize`: the config loads, and the hooks below stand for the WalksyLib events.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "options.title", true)) {
            eprintln!("[crosshairaddons] could not register the config button: {e:?}");
        }
        let c = cfg::get();
        eprintln!(
            "[crosshairaddons] config loaded: mod enabled {}, center crosshair {}, attack indicator gap {}, \
             environment blend {}, third person {}, indicator entities {:?}",
            c.mod_enabled,
            c.center_crosshair,
            c.attack_indicator_gap,
            c.environment_blend,
            c.show_in_third_person,
            c.entity_indicator_entity_list
        );
    }

    /// `START_CLIENT_TICK` (`tick()`) and `END_CLIENT_TICK` (`checkTarget()`); the rocket is the
    /// part of `FireworkRocketEntityMixin` this Horizon allows (see README).
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let host: &dyn ClientHost = &*host;
        // WalksyLib ticks every animation of a registered config, the mod on or off.
        {
            let mut c = cfg::get();
            let c = &mut *c;
            for animation in [
                &mut c.entity_indicator_addon,
                &mut c.elytra_addon,
                &mut c.rocket_addon,
                &mut c.hitmarker_addon,
                &mut c.shield_break_addon,
                &mut c.shield_indicator_addon,
            ] {
                animation.tick();
            }
        }
        if shield_state::tick(host) && cfg::get().mod_enabled {
            state_manager().on_shield_break();
        }
        if !cfg::get().mod_enabled {
            return;
        }
        let mut manager = state_manager();
        manager.tick(host);
        track_boosting_rocket(host, &mut manager);
        drop(manager);
        if addons_visible(host) && !menu::editing_hud() {
            let mut manager = state_manager();
            if manager.get(host, State::Indicator) {
                manager.check_target(host);
            }
        }
    }

    fn client_packet_body(&self, host: &mut dyn ClientHost, event: &mut ClientPacketBodyEvent<'_>) {
        let host: &dyn ClientHost = &*host;
        match event.packet.id.path() {
            "game_event" => {
                if cfg::get().mod_enabled && event.body.first() == Some(&ARROW_HIT_EVENT) {
                    state_manager().on_arrow_hit();
                }
            }
            "entity_event" => {
                if event.body.len() >= 5 && event.body[4] == SHIELD_DISABLED_EVENT {
                    let id = i32::from_be_bytes([event.body[0], event.body[1], event.body[2], event.body[3]]);
                    shield_state::on_disable_status(host, id as u32);
                }
            }
            "sound" => {
                let id = shield_state::break_sound_id(host);
                if let Some(at) = shield_state::shield_break_position(event.body, id) {
                    shield_state::on_break_sound(host, at);
                }
            }
            _ => {}
        }
    }

    fn client_attack_target(&self, host: &mut dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>) -> Flow {
        let host: &dyn ClientHost = &*host;
        for &entity in event.targets.iter() {
            if addon_state_manager::is_player(host, entity) {
                shield_state::on_attack(host, entity);
                if cfg::get().mod_enabled {
                    state_manager().on_attack_entity();
                }
                break;
            }
        }
        Flow::Continue
    }

    /// What the game draws a humanoid's arms from: how the library's shield tracking sees
    /// another player use a shield. Answers nothing.
    fn get_arm_pose(&self, host: &dyn ClientHost, event: &mut GetArmPoseEvent<'_>) -> Option<ArmPose> {
        let h = event.humanoid;
        shield_state::seen(event.entity_id, h.use_hand, h.use_animation, h.ticks_using_item, host.millis());
        None
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        menu::close_if_done(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mouse = event.screen.mouse;
        menu::render(host, event.draw, mouse);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        menu::input(host, |s| s.mouse_pressed(host, e.screen.mouse, e.button))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        menu::input(host, |s| s.mouse_released(host, e.button))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        menu::input(host, |s| s.mouse_dragged(host, e.screen.mouse))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        menu::input(host, |s| s.mouse_scrolled(host, e.screen.mouse, e.scroll[1]))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        menu::input(host, |s| s.key_pressed(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        menu::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        menu::closed();
    }

    /// `CrosshairMixin` and `GuiGraphicsExtractorMixin`: the crosshair is drawn again as vanilla draws
    /// it, moved to the true centre and with its attack indicator below any icon over it, on the
    /// frames where either applies.
    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if event.layer == "minecraft:crosshair" {
            CROSSHAIR_DRAWN.store(true, Ordering::Relaxed);
        }
        if event.layer != "minecraft:crosshair" || !addons_visible(host) {
            return Flow::Continue;
        }
        if host.camera_type() != CameraType::FirstPerson || host.debug_overlay_visible() {
            return Flow::Continue;
        }
        let Some(player) = host.local_player() else {
            return Flow::Continue;
        };
        if player.game_mode(host) == Some(GameMode::Spectator) {
            return Flow::Continue;
        }
        let gui = event.draw.size();
        let whole = crosshair_center::enabled();
        let shift = if whole || crosshair_center::icons_shifted() { center_offset(host, gui) } else { [0.0, 0.0] };
        let indicator_mode = host.gui_options().attack_indicator == 1;
        let moved_y = if indicator_mode { self.attack_indicator_y(host, gui, [0.0, 0.0]) } else { None };
        if !whole && moved_y.is_none() {
            return Flow::Continue;
        }
        let (w, h) = (gui[0] as i32, gui[1] as i32);
        let ix = w / 2 - 8;
        let mut ops = Vec::new();
        if whole {
            ops.push(GuiDraw::Push(vec![PoseOp::Translate(shift[0], shift[1])]));
        }
        ops.push(sprite(CROSSHAIR_SPRITE, (w - 15) / 2, (h - 15) / 2, 15, 15, None));
        if indicator_mode {
            let iy = moved_y.unwrap_or(h / 2 - 7 + 16);
            let strength = host.local_attack_strength_scale(0.0).unwrap_or(1.0);
            let full = host.crosshair_living()
                && strength >= 1.0
                && host.local_attack_strength_delay().unwrap_or(0.0) > 5.0;
            if full {
                ops.push(sprite("hud/crosshair_attack_indicator_full", ix, iy, 16, 16, None));
            } else if strength < 1.0 {
                let progress = (strength * 17.0) as i32;
                ops.push(sprite("hud/crosshair_attack_indicator_background", ix, iy, 16, 4, None));
                ops.push(sprite("hud/crosshair_attack_indicator_progress", ix, iy, progress, 4, Some([16, 4, 0, 0])));
            }
        }
        if whole {
            ops.push(GuiDraw::Pop);
        }
        let _ = event.draw.gui_paint(&ops);
        Flow::Cancel
    }

    /// The icons: `HudElements.pixelGrid` for each addon, drawn with the crosshair.
    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        // WalksyLib draws with the crosshair, or at the end of the HUD when the game draws none
        // (third person, F1). The sleep overlay is a later layer the game always runs.
        let due = match event.layer {
            "minecraft:crosshair" => true,
            "minecraft:sleep_overlay" => !CROSSHAIR_DRAWN.swap(false, Ordering::Relaxed),
            _ => false,
        };
        if !due
            || !addons_visible(host)
            || host.local_player().is_none()
            || menu::editing_hud()
        {
            return;
        }
        // In first person the only thing left that hides the crosshair is F1 (or the F3 and
        // spectator crosshairs), and Horizon draws no inverting sprites with the HUD hidden.
        let hud_hidden = event.layer != "minecraft:crosshair"
            && host.camera_type() == CameraType::FirstPerson
            && !host.debug_overlay_visible()
            && host.local_player().and_then(|p| p.game_mode(host)) != Some(GameMode::Spectator);
        let gui = event.draw.size();
        let shift = if crosshair_center::icons_shifted() { center_offset(host, gui) } else { [0.0, 0.0] };
        let icons = self.visible_icons(host);
        let c = cfg::get();
        let mut ops = Vec::new();
        for (state, crop) in icons {
            let (id, animation) = icon_of(&c, state);
            addon_hud::draw_icon(id, animation, crop, c.environment_blend && !hud_hidden, gui, shift, &mut ops);
        }
        drop(c);
        if !ops.is_empty() {
            let _ = event.draw.gui_paint(&ops);
        }
    }
}

fn sprite(name: &'static str, x: i32, y: i32, w: i32, h: i32, region: Option<[i32; 4]>) -> GuiDraw {
    GuiDraw::Sprite {
        sprite: std::borrow::Cow::Borrowed(name),
        x,
        y,
        w,
        h,
        region,
        color: 0xFFFF_FFFF,
        blend: Blend::Crosshair,
    }
}

/// The rockets boosting the local player as of this tick: `life` and flight duration (see the
/// `boost_rockets` patch).
static BOOSTING: Mutex<Vec<(i32, u8)>> = Mutex::new(Vec::new());

pub fn boost_rockets(rockets: Vec<(i32, u8)>) {
    *BOOSTING.lock().unwrap_or_else(|e| e.into_inner()) = rockets;
}

/// `FireworkRocketEntityMixin.trackBoost`.
fn track_boosting_rocket(host: &dyn ClientHost, manager: &mut AddonStateManager) {
    let hide = cfg::get().rocket_hide_without_elytra;
    if hide && !addon_state_manager::wears_elytra(host) {
        return;
    }
    for &(life, duration) in BOOSTING.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        manager.on_boosting_rocket_tick(life, duration);
    }
}
