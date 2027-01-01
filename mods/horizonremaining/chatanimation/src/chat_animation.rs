//! `com.ezzenix.chatanimation.ChatAnimation`.
use std::time::{SystemTime, UNIX_EPOCH};

use mod_api::{
    ClientHost, ClientSetupEvent, ClientTickPostEvent, Flow, Hooks, Registrar, RegistrationContext, RenderFramePostEvent,
    ScreenClosingEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, SettingSpec,
};

use crate::config::mod_config::ModConfig;
use crate::config_screen::{with_screen, SCREEN};

pub const MOD_ID: &str = "chatanimation";
pub const MOD_NAME: &str = "ChatAnimation";

#[derive(Default)]
pub struct ChatAnimation;

#[mod_api::horizon_mod]
impl Hooks for ChatAnimation {
    /// The one setting that gives the Mods page entry its Config button, which opens the screen.
    fn register(&self, registrar: &mut dyn Registrar, _cx: &RegistrationContext) {
        if let Err(e) = registrar.register_setting(SettingSpec::toggle("config_screen", "chatanimation.config", true)) {
            eprintln!("[{MOD_NAME}/ERROR]: {e:?}");
        }
    }

    /// `onInitialize` → `initialize()`: `EmConfig.init(MOD_ID, ModConfig.class)`.
    fn client_setup(&self, _host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        ModConfig::init();
    }

    /// `ChatScreenMixin.onClosed` (`ChatScreen.removed` HEAD). The hook fires for every screen that
    /// closes; only the chat screen's flag is kept, and clearing it while no chat is open is a no-op.
    fn screen_closing(&self, host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        crate::mixin::chat_screen_mixin::on_closed();
        // The game closed the config screen: the next one starts anew.
        if host.mod_screen() == Some(MOD_ID) {
            SCREEN.with_borrow_mut(|s| {
                s.screen = None;
                s.from_mods_page = false;
            });
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        with_screen(host, |s| s.tick());
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mouse = event.screen.mouse;
        let in_world = host.local_player().is_some();
        with_screen(host, |s| {
            let ticks = event.draw.game_time_delta_ticks();
            s.render(host, event.draw, mouse, ticks, in_world);
        });
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let [x, y] = e.screen.mouse;
        flow(with_screen(host, |s| s.mouse_clicked(host, x.into(), y.into(), e.button)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        flow(with_screen(host, |s| s.mouse_released(host)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let [x, y] = e.screen.mouse;
        flow(with_screen(host, |s| s.mouse_dragged(x.into(), y.into(), e.button)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([_, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        flow(with_screen(host, |s| s.mouse_scrolled(y.into(), vertical.into())))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        flow(with_screen(host, |s| s.key_pressed(host, e.key, e.modifiers)))
    }

    /// A closed config screen (the file is saved already) goes back to where it was opened from.
    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        let closed = SCREEN.with_borrow_mut(|s| {
            let closed = s.screen.as_ref().is_some_and(|s| s.is_closed());
            if closed {
                s.screen = None;
            }
            closed
        });
        if closed {
            host.mod_screen_close(MOD_ID);
        }
    }
}

/// A screen input the config screen took is not the game's.
fn flow(taken: bool) -> Flow {
    if taken { Flow::Cancel } else { Flow::Continue }
}

/// Used by the two mixins that put the screen behind the Mods page's Config button.
pub fn opened_from_mods_page() {
    SCREEN.with_borrow_mut(|s| s.from_mods_page = true);
}

pub fn take_opened_from_mods_page() -> bool {
    SCREEN.with_borrow_mut(|s| std::mem::take(&mut s.from_mods_page))
}

/// `System.currentTimeMillis()`.
pub fn current_time_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// `wrap(graphics, displacement, runnable)`: `pose().translate(0, displacement)` around the call.
/// Horizon's GUI calls take the translation as an offset, so this gives the offset moved by it.
pub fn wrap(offset: [f32; 2], displacement: f32) -> [f32; 2] {
    if displacement != 0.0 { [offset[0], offset[1] + displacement] } else { offset }
}

/// `getOpacityFactor(age)`.
pub fn get_opacity_factor(age: f32) -> f64 {
    let config = ModConfig::get();
    if !config.enable_message_animation || !config.enable_opacity {
        return 1.0;
    }
    let fade_time = config.fade_time_message as f32;
    if fade_time <= 0.0 {
        return 1.0;
    }
    (age / fade_time).min(1.0) as f64
}
