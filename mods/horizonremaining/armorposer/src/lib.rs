//! Armor Poser 16.0.2 (Mrbysco, MIT) for Horizon.

pub mod client;
mod config;
mod nbt;
mod net;
mod reference;
mod server;
mod snbt;

use std::cell::RefCell;

use cloth::gfx::MouseEvent;
use configscreen::{ConfigScreen, ModScreen};
use mod_api::{
    ClientHost, DebugEntry, DebugGroup, DebugRenderer, DebugRendererDrawEvent, Flow, HostSide, InteractionResult,
    RegisterDebugEntriesEvent, RegisterDebugRenderersEvent, RegistrationContext, Registrar, ServerHost, SettingSpec,
};

pub use config::MOD_ID as MODID;

thread_local! {
    static CONFIG_SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new("armorposer")) };
}

pub fn opened_from_mods_page() {
    configscreen::opened_from_mods_page(&CONFIG_SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    configscreen::take_opened_from_mods_page(&CONFIG_SCREEN)
}

fn make_config(host: &dyn ClientHost) -> ConfigScreen {
    let server = if host.local_player().is_some() {
        configscreen::Server::Editable
    } else {
        configscreen::Server::NotLoaded
    };
    ConfigScreen::new(&config::CONFIG, "Armor Poser", server)
}

/// `DebugHandler.SHOW_ARMOR_STANDS`: an entry with no lines that lights every stand up.
const SHOW_ARMOR_STANDS: &str = "armorposer:show_armor_stands";

#[derive(Default)]
struct ArmorPoser;

#[mod_api::horizon_mod]
impl mod_api::Hooks for ArmorPoser {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Gives the mod's page in Options > Mods its Config button.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "armorposer.config.config_screen", true)) {
            eprintln!("[armorposer] config button: {e}");
        }
        server::register_payloads(r);
    }

    fn register_debug_entries(&self, _context: &RegistrationContext, event: &mut RegisterDebugEntriesEvent) {
        event.entries.push(DebugEntry { id: SHOW_ARMOR_STANDS.into(), group: DebugGroup::Renderer });
    }

    fn register_debug_renderers(&self, _context: &RegistrationContext, event: &mut RegisterDebugRenderersEvent) {
        event.renderers.push(DebugRenderer { id: SHOW_ARMOR_STANDS.into() });
    }

    /// Draws nothing: being asked to is what says the entry is switched on.
    fn debug_renderer_draw(&self, host: &dyn ClientHost, event: &mut DebugRendererDrawEvent) {
        if event.id == SHOW_ARMOR_STANDS && !host.gui_options().reduced_debug_info {
            client::state::debug_entry_asked();
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut mod_api::ServerTickEvent) {
        server::server_tick(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPostEvent) {
        config::CONFIG.sync(host);
        client::receive(host);
    }

    fn entity_interact(&self, host: HostSide, event: &mut mod_api::EntityInteractEvent) -> Option<InteractionResult> {
        server::interact(host, event)
    }

    fn right_click_item(&self, _host: HostSide, event: &mut mod_api::RightClickItemEvent) -> Flow {
        if server::right_click_item(event) { Flow::Cancel } else { Flow::Continue }
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut mod_api::UseItemOnBlockEvent) -> Flow {
        server::use_item_on_block(host, event);
        Flow::Continue
    }

    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityJoinLevelEvent) -> Flow {
        let _ = host;
        server::entity_join_level(event);
        Flow::Continue
    }

    fn player_start_tracking(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerStartTrackingEvent) {
        server::start_tracking(host, event);
    }

    /// `ArmorStandRendererMixin.shouldShowName`.
    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut mod_api::RenderNameTagEvent) {
        if event.kind != "minecraft:armor_stand" || !event.visible {
            return;
        }
        if config::CONFIG.get_bool("Client.directNametagOnly") && crosshair_entity(host) != Some(event.entity_id) {
            event.visible = false;
            return;
        }
        let distance = config::CONFIG.get_int("Client.nametagRenderDistance");
        if i64::from(distance) * i64::from(distance) > 0 {
            // `distanceToCameraSq`: from the camera, not the player's feet.
            let near = client::state::stand(event.entity_id).zip(host.camera()).map(|(stand, camera)| {
                (0..3).map(|i| (stand.position[i] - camera.position[i]).powi(2)).sum::<f64>()
            });
            event.visible = near.is_none_or(|d| d < f64::from(distance) * f64::from(distance));
        }
    }

    /// `GlowHandler.isGlowing`: the lit stands get a white outline.
    fn entity_outline(&self, _host: &dyn ClientHost, event: &mut mod_api::EntityOutlineEvent) {
        if event.kind == "minecraft:armor_stand"
            && let Some(stand) = client::state::stand(event.entity_id)
            && client::state::is_glowing(stand.uuid)
        {
            *event.outline = Some(0xFF_FFFF);
        }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        client::frame(host);
        if !client::is_open(host) {
            configscreen::apply(&CONFIG_SCREEN, host);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        if client::is_open(host) {
            let mouse = event.screen.mouse;
            client::render(host, event.draw, mouse);
        } else {
            configscreen::render(&CONFIG_SCREEN, host, event, make_config);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let mouse = mouse_event(e.screen.mouse, e.button, e.modifiers);
        if client::is_open(host) {
            client::mouse_clicked(host, mouse)
        } else {
            configscreen::input(&CONFIG_SCREEN, host, make_config, |s| s.mouse_clicked(host, &mouse))
        }
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        let _ = e;
        if client::is_open(host) {
            client::mouse_released(host)
        } else {
            configscreen::input(&CONFIG_SCREEN, host, make_config, ConfigScreen::mouse_released)
        }
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let mouse = mouse_event(e.screen.mouse, e.button, e.modifiers);
        if client::is_open(host) {
            client::mouse_dragged(host, mouse, f64::from(e.delta[1]))
        } else {
            configscreen::input(&CONFIG_SCREEN, host, make_config, |s| s.mouse_dragged(host, &mouse))
        }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        let (x, y, vertical) = (f64::from(x), f64::from(y), f64::from(vertical));
        if client::is_open(host) {
            client::mouse_scrolled(host, x, y, vertical)
        } else {
            configscreen::input(&CONFIG_SCREEN, host, make_config, |s| s.mouse_scrolled(x, y, vertical))
        }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if client::is_open(host) {
            client::key_pressed(host, e.key, e.modifiers)
        } else {
            configscreen::input(&CONFIG_SCREEN, host, make_config, |s| s.key_pressed(host, e.key, e.modifiers))
        }
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if client::is_open(host) {
            client::char_typed(host, e.c)
        } else {
            configscreen::input(&CONFIG_SCREEN, host, make_config, |s| s.char_typed(host, e.c))
        }
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        client::closed();
        configscreen::closed(&CONFIG_SCREEN);
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientPlayerLoggingOutEvent) {
        client::closed();
        client::state::forget_world();
    }
}

fn crosshair_entity(host: &dyn ClientHost) -> Option<u32> {
    match host.crosshair_target()? {
        mod_api::CrosshairTarget::Entity { entity, .. } => Some(entity.id()),
        _ => None,
    }
}

fn mouse_event(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    cloth::host::mouse(at, button, modifiers)
}
