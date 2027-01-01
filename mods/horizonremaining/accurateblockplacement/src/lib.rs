//! Unofficial Horizon port of Accurate Block Placement: Reborn 1.4.9 (MIT),
//! https://github.com/hschwar/AccurateBlockPlacement-Reborn
//!
//! | Java | here |
//! |---|---|
//! | `AccurateBlockPlacementMod` | this file |
//! | `mixin/MinecraftMixin` | `place.rs`; its game side `game.rs`, `mixins/*_pick_*.rs`, `*_start_use.rs` |
//! | `mixin/MultiPlayerGameModeMixin` | `mixins/accurateblockplacement_break_delay.rs` |
//! | `mixin/KeyMappingMixin` | `game.rs` reads Horizon's queued use clicks |
//! | `config/AccurateBlockPlacementConfig` | `config.rs` |
//! | `config/AccurateBlockPlacementConfigScreen`, `ModMenuPlugin` | `config_screen.rs`, `mixins/*_config_screen.rs` |

mod config;
mod config_screen;
pub mod place;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::*;

pub const MODID: &str = "accurateblockplacement";
const PLACE_KEY: &str = "net.clayborn.accurateblockplacement.togglevanillaplacement";
const BREAK_KEY: &str = "net.clayborn.accurateblockplacement.togglefastbreaking";
const CATEGORY: &str = "key.category.accurateblockplacement.category";

static LOADED: AtomicBool = AtomicBool::new(false);
/// `AccurateBlockPlacementMod.disableNormalItemUse`
static DISABLE_NORMAL_ITEM_USE: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<place::State> = Mutex::new(place::State::new());

pub fn normal_item_use_disabled() -> bool {
    DISABLE_NORMAL_ITEM_USE.load(Ordering::Relaxed)
}

pub fn fast_breaking() -> bool {
    config::get().fast_breaking
}

/// The RETURN of `Minecraft.pick`.
pub fn picked(client: &mut dyn place::Client) {
    // A pick from inside one of the uses below is left alone.
    let Ok(mut state) = STATE.try_lock() else { return };
    let v = config::get();
    let allowed = place::Allowed {
        tools: v.tools,
        bucket: v.bucket,
        armor_stand: v.armor_stand,
        item_frame: v.item_frame,
        spawn_eggs: v.spawn_eggs,
    };
    state.pick(client, v.placement, allowed, &|disabled| DISABLE_NORMAL_ITEM_USE.store(disabled, Ordering::Relaxed));
}

pub fn opened_from_mods_page() {
    cloth::host::opened_from_mods_page(&config_screen::SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    cloth::host::take_opened_from_mods_page(&config_screen::SCREEN)
}

/// `AccurateBlockPlacementConfig.load()`, at the first hook that can read files.
fn init(host: &mut dyn ClientHost) {
    if !LOADED.swap(true, Ordering::Relaxed) {
        config::load(host);
    }
}

/// The confirmation after a key toggled something.
fn confirm(host: &mut dyn ClientHost, key: &str) {
    let v = config::get();
    if host.local_player().is_none() || !v.confirmation {
        return;
    }
    let message = Text::translate(format!("net.clayborn.accurateblockplacement.{key}"), vec![]);
    let _ = if v.confirmation_type { host.show_action_bar(message) } else { host.chat_line(message) };
}

#[derive(Default)]
struct AccurateBlockPlacement;

#[mod_api::horizon_mod]
impl Hooks for AccurateBlockPlacement {
    /// onInitializeClient: the two keys, unbound.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for key in [PLACE_KEY, BREAK_KEY] {
            r.register_key_mapping(KeyRegistration::new(key, "key.keyboard.unknown").label(key).category(CATEGORY));
        }
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = SettingSpec::toggle("config_screen", "text.autoconfig.accurateblockplacement.title", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[{MODID}] config button refused: {e}");
        }
    }

    /// ClientTickEvents.END_CLIENT_TICK
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        init(host);
        while host.consume_click(MODID, PLACE_KEY) {
            config::set(|v| v.placement = !v.placement);
            config::save(host);
            let on = config::get().placement;
            confirm(host, if on { "modplacementmodemessage" } else { "vanillaplacementmodemessage" });
        }
        while host.consume_click(MODID, BREAK_KEY) {
            config::set(|v| v.fast_breaking = !v.fast_breaking);
            config::save(host);
            let on = config::get().fast_breaking;
            confirm(host, if on { "fastbreakingenabled" } else { "fastbreakingdisabled" });
        }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        init(host);
        // A Save pressed on the config screen: the save consumers, the saving runnable, the close.
        cloth::host::apply(&config_screen::SCREEN, host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        config_screen::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.mouse_released(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        config_screen::input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.key_released(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        cloth::host::closed(&config_screen::SCREEN);
    }
}
