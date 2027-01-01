//! `mixin.ChatScreenMixin`.
use std::sync::Mutex;

use crate::chat_animation::current_time_millis;
use crate::config::mod_config::ModConfig;

struct State {
    /// `@Unique wasOpenedLastFrame`.
    was_opened_last_frame: bool,
    /// `@Unique lastOpenTime`.
    last_open_time: i64,
    /// This frame's `calculateDisplacement()`, for the wrapped calls.
    displacement: f32,
}

static STATE: Mutex<State> =
    Mutex::new(State { was_opened_last_frame: false, last_open_time: 0, displacement: 0.0 });

/// What `Minecraft.getInstance()` gives `calculateDisplacement`.
pub struct Client {
    /// `client.player != null`.
    pub has_player: bool,
    /// `client.player.isSleeping()`.
    pub player_sleeping: bool,
    /// `client.getWindow().getHeight()`.
    pub window_height: u32,
}

/// `calculateDisplacement()`.
pub fn calculate_displacement(client: &Client) -> f32 {
    let config = ModConfig::get();
    if !config.enable_text_field_animation {
        return 0.0;
    }
    let mut state = STATE.lock().unwrap();

    if client.has_player && !state.was_opened_last_frame && !client.player_sleeping {
        state.was_opened_last_frame = true;
        state.last_open_time = current_time_millis();
    }

    let fade_time = config.fade_time_text_field as f32;
    let fade_offset = 8.0f32;
    let screen_factor = client.window_height as f32 / 1080.0;
    let time_since_open = ((current_time_millis() - state.last_open_time) as f32).min(fade_time);
    let alpha = 1.0 - (time_since_open / fade_time);

    let c1 = 1.70158f32;
    let c3 = c1 + 1.0;
    let modified_alpha = c3 * alpha * alpha * alpha - c1 * alpha * alpha;

    modified_alpha * fade_offset * screen_factor
}

/// The frame's `extractRenderState` starts: both wrapped calls use this displacement.
pub fn begin_frame(client: &Client) {
    let displacement = calculate_displacement(client);
    STATE.lock().unwrap().displacement = displacement;
}

/// This frame's displacement for `wrapBackgroundFill` / `wrapScreenRender`.
pub fn displacement() -> f32 {
    STATE.lock().unwrap().displacement
}

/// `onClosed` (`removed` HEAD).
pub fn on_closed() {
    STATE.lock().unwrap().was_opened_last_frame = false;
}
