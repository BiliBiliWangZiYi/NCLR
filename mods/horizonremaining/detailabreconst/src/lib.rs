//! Detail Armor Bar Reconstructed for Horizon: a translation of coredex-source's Detail Armor Bar
//! Reconstructed 5.3.2 (MIT; github.com/coredex-source/DetailArmorBarReconstructed), itself a
//! continuation of RedLime's Detail Armor Bar.
//!
//! Each Java class is the module of the same name (`render/ArmorBarRenderer.java` is
//! `render/armor_bar_renderer.rs`, …). This file is the loader entry point
//! (`loaders/fabric/DetailArmorBarFabric` with the Fabric events `Platform` registers on), as
//! Horizon hooks.

pub mod api {
    pub mod armor_bar_builder;
    pub mod detail_armor_bar_api;
    pub mod item_bar_builder;
    pub mod render {
        pub mod armor_bar_render_manager;
        pub mod bar_render_manager;
        pub mod custom_armor_bar;
        pub mod item_bar_render_manager;
        pub mod texture_offset;
    }
}
pub mod compat {
    pub mod mod_compatibility;
}
pub mod config {
    pub mod config_enum_type;
    pub mod detail_armor_bar_config;
}
pub mod data {
    pub mod armor_bar_codecs;
    pub mod armor_bar_loader;
}
pub mod detail_armor_bar;
pub mod events {
    pub mod damage_event_handler;
    pub mod durability_notification_handler;
}
pub mod java_awt_color;
pub mod loaders {
    pub mod platform;
}
pub mod mc;
pub mod screen {
    pub mod options_screen;
}
pub mod mixins {
    pub mod armor_bar_mixin;
    pub mod entity_attribute_instance_invoker;
    pub mod item_stack_render_mixin;
}
pub mod render {
    pub mod armor_bar_renderer;
    pub mod armor_bar_utils;
    pub mod armor_effect_utils;
    pub mod armor_trim_handler;
    pub mod in_game_drawer;
    pub mod inventory_armor_overlay_renderer;
}

use mod_api::{
    self, AddClientReloadListenersEvent, ClientHost, ClientTickPostEvent, FileToIdConverter, Flow, GuiDraw, GuiLayerPostEvent,
    HealthHudEvent, Hooks, Identifier, KeyRegistration, Registrar, RegistrationContext, SettingSpec,
};

use loaders::platform;
pub use screen::options_screen::{MOD_SCREEN, opened_from_mods_page, take_opened_from_mods_page};
use screen::options_screen;
use mc::Player;
use render::armor_bar_renderer;

#[derive(Default)]
struct DetailArmorBarFabric;

#[mod_api::horizon_mod]
impl Hooks for DetailArmorBarFabric {
    /// `onInitializeClient` → `DetailArmorBar.initializeClient()`.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        detail_armor_bar::initialize_client();
        r.item_part_tag("minecraft:enchantable/armor", mixins::item_stack_render_mixin::ItemStackRenderMixin);
        r.register_key_mapping(
            KeyRegistration::new("open_config", "key.keyboard.unknown")
                .label("key.detailab.open_config")
                .category("key.category.detailab.keybinds"),
        );
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "options.title", true)) {
            eprintln!("[DetailArmorBar] could not register the config button: {e:?}");
        }
    }

    /// Fabric's `ResourceManagerHelper.registerReloadListener` for the listeners `Platform` kept.
    fn add_client_reload_listeners(&self, _host: &dyn ClientHost, event: &mut AddClientReloadListenersEvent<'_>) {
        for listener in platform::reload_listeners() {
            let (Ok(id), Ok(converter)) = (
                Identifier::parse(&format!("{}:armor", detail_armor_bar::MOD_ID)),
                FileToIdConverter::json("armor_bar"),
            ) else {
                continue;
            };
            if let Err(e) = event.listeners.add_listener(id, converter, listener) {
                eprintln!("[DetailArmorBar] could not register the armor bar loader: {e:?}");
            }
        }
    }

    /// `ClientTickEvents.END_CLIENT_TICK`.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        detail_armor_bar::set_millis(host.millis() as i64);
        detail_armor_bar::load_config(&*host);
        platform::run_client_tick(&*host);
        // `while (openConfigKey.consumeClick())`, only with no screen open.
        while host.consume_click(options_screen::MOD_SCREEN, "open_config") {
            if host.mod_screen().is_none() {
                host.mod_screen_open(options_screen::MOD_SCREEN);
            }
        }
        options_screen::with_screen(&*host, |s| s.tick());
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        options_screen::close_if_done(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        let mouse = event.screen.mouse;
        options_screen::with_screen(host, |s| {
            let delta = event.draw.game_time_delta_ticks();
            s.render(host, event.draw, mouse, delta);
        });
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        options_screen::input(host, |s| s.mouse_clicked(host, e.screen.mouse, e.button))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        options_screen::input(host, |s| s.mouse_released(e.button))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        options_screen::input(host, |s| s.mouse_dragged(host, e.screen.mouse))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        options_screen::input(host, |s| s.mouse_scrolled(e.screen.mouse, e.scroll[1]))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        options_screen::input(host, |s| s.key_pressed(e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        options_screen::input(host, |s| s.char_typed(e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        options_screen::closed();
    }

    /// The frame's armor bar, made with the host before Horizon lays out the status rows; the
    /// `extract_armor` mixin puts it where `Hud.extractArmor` returns (see `armor_bar_mixin`).
    /// The rows themselves are vanilla's: this answers none.
    fn health_hud(&self, host: &mut dyn ClientHost, event: &mut HealthHudEvent<'_>) -> Option<Vec<GuiDraw>> {
        let i = event.inputs;
        // One clock for the hit time and the frame: `i.millis` is the HUD's own, offset from the host's.
        detail_armor_bar::set_millis(host.millis() as i64);
        detail_armor_bar::load_config(&*host);
        mixins::armor_bar_mixin::prepare_frame(&*host, i, event.wi, event.hi);
        None
    }

    /// `renderDurabilityHUD`, reached from `ArmorBarRenderer.render` this frame, drawn in the same
    /// layer right after the rows (its `context.item` draws any stack; see `armor_bar_renderer`).
    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if event.layer != "minecraft:player_health" {
            return;
        }
        let renderer = armor_bar_renderer::INSTANCE.lock().unwrap();
        if !renderer.durability_hud_requested {
            return;
        }
        if let Some(player) = Player::local(host) {
            renderer.render_durability_hud(host, &mut *event.draw, &player);
        }
    }
}
