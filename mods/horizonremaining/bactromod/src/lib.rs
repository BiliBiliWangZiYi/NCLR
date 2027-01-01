//! BactroMod 4.2 (Bactrosaurus, LGPL-3.0) for Horizon, translated from its Minecraft 26.3 source.
//! The mixins of the Java mod are the files under `mixins/`; what they ask is answered here.

mod config;
pub mod gui;
mod screens;

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{OnceLock, RwLock};

use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, Hooks, RegistrationContext, Registrar, RenderFramePostEvent, ScreenCharTypedPreEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, SettingSpec, Text,
};

pub const MOD_ID: &str = "bactromod";

/// Where the config screen was opened from, which is where closing it goes back to.
pub const FROM_NOWHERE: u8 = 0;
pub const FROM_MODS_PAGE: u8 = 1;
pub const FROM_CREDITS: u8 = 2;

static OPENED_FROM: AtomicU8 = AtomicU8::new(FROM_NOWHERE);
static ON_CREDITS_PAGE: AtomicBool = AtomicBool::new(false);

pub fn opened_from(from: u8) {
    OPENED_FROM.store(from, Ordering::Relaxed);
}

pub fn take_opened_from() -> u8 {
    OPENED_FROM.swap(FROM_NOWHERE, Ordering::Relaxed)
}

/// Whether the Credits & Attribution page is the screen about to get mod widgets.
pub fn set_credits_page(on: bool) {
    ON_CREDITS_PAGE.store(on, Ordering::Relaxed);
}

/// The settings button's click sound, which the screen plays on its first frame.
static CLICK: AtomicBool = AtomicBool::new(false);

pub fn button_sound() {
    CLICK.store(true, Ordering::Relaxed);
}

pub(crate) fn take_button_sound() -> bool {
    CLICK.swap(false, Ordering::Relaxed)
}

/// Whether the pointer is on the settings button of a screen of `size`.
pub fn over_credits_button(size: [f32; 2], mouse: [f32; 2]) -> bool {
    let [x, y, w, h] = credits_button(size);
    mouse[0] >= x && mouse[1] >= y && mouse[0] < x + w && mouse[1] < y + h
}

/// `MixinLightmapRenderStateExtractor`: how far the ambient light moves to white.
pub fn brightness() -> f32 {
    strength(config::read(|c| c.gamma_multiplier))
}

fn strength(gamma: i32) -> f32 {
    let s = (gamma.clamp(1, 15) - 1) as f32 / 14.0;
    s * s * s
}

/// `MixinGameRenderer`: whether Night Vision's brightening is left out.
pub fn night_vision_hidden() -> bool {
    !config::read(|c| c.night_vision)
}

/// `MixinHud`: whether a worn carved pumpkin gives no overlay.
pub fn pumpkin_overlay_hidden() -> bool {
    !config::read(|c| c.pumpkin_blur)
}

/// `MixinScreenEffectRenderer`: the fire overlay's move along y.
pub fn fire_offset() -> f32 {
    config::read(|c| c.fire_offset) as f32 / 100.0
}

/// `MixinFirstPersonHandsAndItems`.
pub fn map_stays_in_boat() -> bool {
    config::read(|c| c.show_map_while_in_boat)
}

thread_local! {
    static HANDS: std::cell::RefCell<Option<Box<dyn std::any::Any>>> = const { std::cell::RefCell::new(None) };
}

/// Holds what the hands showed before the tick, whose type is the game's own.
pub fn keep_hands<T: 'static>(hands: T) {
    HANDS.set(Some(Box::new(hands)));
}

pub fn take_hands<T: 'static>() -> Option<T> {
    HANDS.take()?.downcast().ok().map(|hands| *hands)
}

/// `MixinKeyboardHandler` and `MixinGameModeSwitcherScreen`: the permission check passes.
pub fn gamemode_switcher_allowed() -> bool {
    config::read(|c| c.ignore_op_gamemode_switcher)
}

/// `riptidetridentshield`: whether a shield in the left arm ends the spin attack's item pose.
pub fn shield_keeps_its_place() -> bool {
    config::read(|c| c.fix_shield_riptide_trident)
}

/// What `MixinFogRenderer` turns off. The index is the fog environment's place in
/// `FOG_ENVIRONMENTS`: lava, powder snow, blindness, darkness, water, atmospheric.
pub fn fog_hidden(environment: usize) -> bool {
    !config::read(|c| {
        [c.lava_fog, c.powder_snow_fog, c.blindness_fog, c.darkness_fog, c.water_fog, c.atmospheric_fog][environment]
    })
}

thread_local! {
    /// The item `FirstPersonHandsAndItemsRenderer` is submitting: its scale and y offset.
    static HELD: Cell<(f32, f32)> = const { Cell::new((1.0, 0.0)) };
}

/// Every item's registry id and description id, in registry order.
pub(crate) struct Items {
    pub all: Vec<(String, String)>,
    by_id: HashMap<String, String>,
}

static ITEMS: OnceLock<RwLock<Items>> = OnceLock::new();

/// `Item.getDescriptionId` of the item `id`, once the registry has been read.
fn description_id(id: &str) -> Option<String> {
    ITEMS.get()?.read().ok()?.by_id.get(id).cloned()
}

fn scale_of(factors: &std::collections::BTreeMap<String, i32>, description_id: &str) -> f32 {
    factors.get(description_id).copied().unwrap_or(100) as f32 / 100.0
}

/// The item about to be submitted by the hand renderer.
pub fn holding(id: &str) {
    let held = config::read(|c| {
        let scale = if c.item_scaling_factors.is_empty() {
            1.0
        } else {
            description_id(id).map_or(1.0, |d| scale_of(&c.item_scaling_factors, &d))
        };
        let lift = if id == "minecraft:shield" { c.shield_offset as f32 / 100.0 } else { 0.0 };
        (scale, lift)
    });
    HELD.set(held);
}

/// `itemscaling`'s scale and `lowshield`'s y offset for the item being submitted.
pub fn held_pose() -> (f32, f32) {
    HELD.get()
}

/// Reads the item registry once, for the description ids the config is keyed by.
pub(crate) fn read_items(host: &dyn ClientHost) {
    if ITEMS.get().is_some() {
        return;
    }
    let mut all = Vec::new();
    for id in host.item_ids() {
        let name = id.to_string();
        let description = host
            .item_key(&id)
            .and_then(|key| host.item_default_component(key, "minecraft:item_name"))
            .and_then(|tag| screens::translation_key(&tag));
        if let Some(description) = description {
            all.push((name, description));
        }
    }
    if all.is_empty() {
        return;
    }
    let by_id = all.iter().cloned().collect();
    let _ = ITEMS.set(RwLock::new(Items { all, by_id }));
}

pub(crate) fn with_items<R>(f: impl FnOnce(&Items) -> R) -> Option<R> {
    Some(f(&*ITEMS.get()?.read().ok()?))
}

/// The Credits & Attribution page's fourth button, under the other three.
fn credits_button(size: [f32; 2]) -> [f32; 4] {
    let [width, height] = size;
    let top = 63.0_f32.min(height - 33.0 - 104.0);
    [((width - 210.0) / 2.0).floor(), top + 84.0, 210.0, 20.0]
}

#[derive(Default)]
struct BactroMod;

#[mod_api::horizon_mod]
impl Hooks for BactroMod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        config::load();
        // `ModMenuIntegration`: Horizon offers the Mods page's Config button to a mod with a
        // setting; the screen opens instead of the page of settings.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "bactromod.options.title", true)) {
            eprintln!("[BactroMod] WARN config setting refused: {e:?}");
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        read_items(host);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        screens::frame(host);
    }

    #[cfg(any())] // ScreenWidget hooks are absent from the ABI 1 baseline.
    fn screen_widgets(&self, _host: &dyn ClientHost, event: &mut ScreenWidgetsEvent<'_>) {
        if !ON_CREDITS_PAGE.load(Ordering::Relaxed) || event.screen.id != "options" {
            return;
        }
        let size = [event.screen.rect[2], event.screen.rect[3]];
        event.widgets.push(ScreenWidget::button(
            "settings",
            Text::translate("bactromod.options.title", Vec::new()),
            credits_button(size),
        ));
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if mine(event.screen.id, host) {
            screens::render(host, event.draw, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !mine(event.screen.id, host) {
            return Flow::Continue;
        }
        screens::mouse_pressed(host, event.screen.mouse, event.button, event.modifiers);
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !mine(event.screen.id, host) {
            return Flow::Continue;
        }
        screens::mouse_released(host, event.button);
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if !mine(event.screen.id, host) {
            return Flow::Continue;
        }
        screens::mouse_dragged(host, event.screen.mouse, event.button, event.modifiers);
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !mine(event.screen.id, host) {
            return Flow::Continue;
        }
        screens::scrolled(event.scroll[1] as f32);
        Flow::Cancel
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !mine(event.screen.id, host) {
            return Flow::Continue;
        }
        screens::key_pressed(host, event.key, event.modifiers);
        Flow::Cancel
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !mine(event.screen.id, host) {
            return Flow::Continue;
        }
        screens::char_typed(host, event.c);
        Flow::Cancel
    }
}

fn mine(screen: &str, host: &dyn ClientHost) -> bool {
    screen == "mod" && host.mod_screen() == Some(MOD_ID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_follows_the_cubed_gamma() {
        assert_eq!(strength(1), 0.0);
        assert_eq!(strength(15), 1.0);
        assert_eq!(strength(99), 1.0);
        assert!((strength(8) - 0.125).abs() < 1e-6);
    }

    #[test]
    fn the_credits_button_sits_below_the_third() {
        assert_eq!(credits_button([640.0, 360.0]), [215.0, 147.0, 210.0, 20.0]);
    }
}
