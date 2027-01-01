//! `sp.SPMod`.
use mod_api::{
    KeyRegistration,
    ClientHost, ClientSetupEvent, ClientTickPostEvent, Flow, Hooks, Registrar, RegistrationContext,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenRenderPostEvent,
};

use crate::sp_config::SPConfig;
use crate::sp_config_screen;

pub const MOD_ID: &str = "smart_particles";

#[derive(Default)]
pub struct SPMod;

#[mod_api::horizon_mod]
impl Hooks for SPMod {
    /// The key binding that stands for Mod Menu's "configure" button.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let mut key = KeyRegistration::new(sp_config_screen::OPEN_KEY, "key.keyboard.unknown");
        key.label = "key.smart_particles.open_config".to_string();
        key.category = "key.categories.smart_particles".to_string();
        r.register_key_mapping(key);
    }

    /// `onInitializeClient`.
    fn client_setup(&self, _host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        SPConfig::load();
        eprintln!("[smart_particles/INFO]: Smart Particles initialized for Minecraft 26.3");
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        sp_config_screen::close_if_requested(host);
        // The key binding: Mod Menu's "configure" button.
        if host.consume_click(MOD_ID, sp_config_screen::OPEN_KEY) {
            sp_config_screen::open(host);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        sp_config_screen::draw(host, &mut *event.draw, event.screen);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        handled(sp_config_screen::mouse_pressed(host, event.screen.mouse, event.button, event.modifiers))
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        handled(sp_config_screen::mouse_released(host, event.button))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        handled(sp_config_screen::mouse_dragged(host, event.screen.mouse, event.button))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        handled(sp_config_screen::key_pressed(host, event.key, event.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        handled(sp_config_screen::char_typed(host, event.c))
    }
}

fn handled(took: bool) -> Flow {
    if took { Flow::Cancel } else { Flow::Continue }
}
