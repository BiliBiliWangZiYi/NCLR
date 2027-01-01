//! Unofficial Horizon port of Zoomify 2.17.2 by isXander (LGPL-3.0-or-later),
//! https://github.com/isXander/Zoomify.
//!
//! | Java | here |
//! |---|---|
//! | `Zoomify.kt` | `state.rs` and the hooks below |
//! | `config/`, `zoom/`, `utils/TransitionType.kt` | `settings.rs`, `zoom.rs` |
//! | `mixins/**` | `hooks.rs` and `mixins/` |
//! | `config/SettingsGuiFactory.kt`, `config/demo/` | `gui.rs`, `screen.rs` |
//! | `integrations/ModMenuIntegration.java` | `mixins/open_config_screen.rs`, `close_config_screen.rs` |

mod gui;
pub mod hooks;
mod screen;
mod settings;
mod state;
mod zoom;

use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{
    ClientHost, ClientTickPostEvent, Command, Flow, Hooks, KeyRegistration, SettingSpec, SoundPlay, SoundSource,
};

pub use screen::{opened_from_mods_page, take_opened_from_mods_page};
pub use state::Facts;

pub const MODID: &str = "zoomify_port";

const ZOOM_KEY: &str = "zoomify.key.zoom";
const SECONDARY_KEY: &str = "zoomify.key.zoom.secondary";

/// `displayGui`: `/zoomify` opens the screen at the end of the tick.
static DISPLAY_GUI: AtomicBool = AtomicBool::new(false);

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> yacl::gfx::MouseEvent {
    yacl::gfx::MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

/// `Zoomify.tick`.
fn tick(host: &mut dyn ClientHost) {
    let held = host.is_down(MODID, ZOOM_KEY);
    let mut zoom_clicks = 0;
    while host.consume_click(MODID, ZOOM_KEY) {
        zoom_clicks += 1;
    }
    let mut secondary_clicks = 0;
    while host.consume_click(MODID, SECONDARY_KEY) {
        secondary_clicks += 1;
    }
    let in_world = host.local_player().is_some();
    let (sounds, at) = state::with(|s| {
        if !in_world {
            s.facts = Facts::default();
        }
        (s.tick(held, zoom_clicks, secondary_clicks), s.facts.position)
    });
    for sound in sounds {
        let id = match sound {
            state::Sound::Use => "minecraft:item.spyglass.use",
            state::Sound::Stop => "minecraft:item.spyglass.stop_using",
        };
        host.play_local_sound(&SoundPlay::at(id, SoundSource::Players, at), 0);
    }
    if DISPLAY_GUI.swap(false, Ordering::AcqRel) && !host.mod_screen_open(MODID) {
        eprintln!("[zoomify] the settings screen could not be opened here");
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        settings::load();
        const CATEGORY: &str = "key.category.zoomify.category";
        r.register_key_mapping(KeyRegistration::new(ZOOM_KEY, "key.keyboard.c").label(ZOOM_KEY).category(CATEGORY));
        r.register_key_mapping(KeyRegistration::new(SECONDARY_KEY, "key.keyboard.f6").label(SECONDARY_KEY).category(CATEGORY));
        // Gives the mod's entry in Options > Mods its Config button, which opens the screen
        // (`mixins/open_config_screen.rs`).
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "yacl3.config.zoomify.title", true)) {
            eprintln!("[zoomify] failed to register the config button: {e:?}");
        }
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut mod_api::RegisterClientCommandsEvent<'_>) {
        event.commands.push(Command::new("zoomify"));
    }

    fn command(&self, _host: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> Flow {
        if event.command.trim() != "zoomify" {
            return Flow::Continue;
        }
        DISPLAY_GUI.store(true, Ordering::Release);
        Flow::Cancel
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        tick(host);
        screen::tick(&*host);
        screen::quit_tick(host);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        screen::after_input(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screen::render(host, event.draw, event.screen.mouse);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let event = mouse(e.screen.mouse, e.button, e.modifiers);
        screen::click(host, e.screen.mouse, e.button == 0, |s| s.mouse_clicked(host, &event))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        screen::input(host, |s| s.mouse_released(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        screen::input(host, |s| s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [horizontal, vertical]) = (e.screen.mouse, e.scroll);
        screen::input(host, |s| s.mouse_scrolled(host, f64::from(x), f64::from(y), f64::from(horizontal), f64::from(vertical)))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        screen::key(host, e.key, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        screen::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        screen::closed();
    }
}
