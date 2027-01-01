//! BuildEdit: a world editor for Horizon. Right shift opens the editor.
//!
//! | Part | Place |
//! |---|---|
//! | what the parts agree on (tools, windows, the game) | `api.rs` |
//! | selections, edits, undo; no game types | `world/` |
//! | the editor's screen: windows, camera, input, painting | `editor/` |
//! | tools, windows and menu operations, a file each | `tools/`, `panels/`, `ops/` |
//! | builder tools and switches in normal play | `ingame/` |
//! | display entities, markers, interaction entities | `entities/` |
//! | blueprints, schematics, presets on disk | `files/` |
//! | code compiled inside the game | `native/` |
pub mod api;
pub mod bench;
pub mod editor;
pub mod entities;
pub mod files;
pub mod gizmo;
pub mod ingame;
pub mod logger;
pub mod masks;
pub mod mix;
pub mod noise;
pub mod ops;
pub mod panels;
pub mod placement;
pub mod repeat;
mod script;
pub mod tools;
pub mod tuning;
pub mod world;

use mod_api::{ClientHost, Command, Flow, Hooks, KeyRegistration};

pub const ID: &str = "buildedit";
pub const EDITOR_KEY: &str = "key.buildedit.editor";

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        logger::install();
        r.register_key_mapping(KeyRegistration::new(EDITOR_KEY, "key.keyboard.right.shift").label("Toggle editor").category("BuildEdit"));
        ingame::register(r);
        // Holds chunks of a dimension nobody is in, so that it ticks and an undo there can run.
        let _ = world::history::TICKETS.set(mod_api::TicketsRegistrar::register_ticket_controller(r, "undo", false));
    }
    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut mod_api::RegisterClientCommandsEvent<'_>) {
        event.commands.push(Command::new("buildedit"));
    }
    fn command(&self, _: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> Flow {
        let Some(rest) = event.command.trim().trim_start_matches('/').strip_prefix("buildedit") else { return Flow::Continue };
        editor::command(rest.trim());
        Flow::Cancel
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut mod_api::ClientTickPostEvent) {
        ingame::tick(host);
        tools::build::fetch::tick(host);
    }
    fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut mod_api::ClientPlayerLoggingOutEvent) {
        editor::left();
    }
    fn server_stopped(&self, _: &mut dyn mod_api::ServerHost, _: &mut mod_api::ServerStoppedEvent) {
        world::journal::server_stopped();
    }
    // The editor's wishes to the world's server, and its switches (package A).
    fn server_tick(&self, host: &mut dyn mod_api::ServerHost, _: &mut mod_api::ServerTickEvent) {
        editor::server::tick(host);
        world::history::server_tick(host);
        world::journal::server_tick(host);
        ingame::server_tick(host);
    }
    fn farmland_trample(&self, _: &dyn mod_api::LoopContext, _: &mut mod_api::FarmlandTrampleEvent) -> Flow {
        editor::server::trample()
    }
    fn entity_invulnerability_check(&self, _: mod_api::LevelSide, e: &mut mod_api::EntityInvulnerabilityCheckEvent<'_>) {
        e.invulnerable |= e.kind == "minecraft:player" && editor::server::INVULNERABLE.load(std::sync::atomic::Ordering::Acquire);
    }
    fn gui_render_post(&self, host: &dyn ClientHost, e: &mut mod_api::GuiRenderPostEvent<'_>) {
        if !editor::is_open() {
            if host.current_screen().is_none() {
                panels::image::in_game(e);
            }
            ingame::draw(host, e);
        }
    }
    fn screen_render_post(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenRenderPostEvent<'_>) {
        if !editor::is_open() {
            ingame::creative::draw(host, e);
        }
    }
    fn screen_exclusion_areas(&self, _: &dyn ClientHost, e: &mut mod_api::ScreenExclusionAreasEvent<'_>) {
        ingame::creative::areas(e);
    }
    fn render_tooltip_pre(&self, host: &dyn ClientHost, _: &mut mod_api::RenderTooltipPreEvent<'_>) -> Flow {
        ingame::creative::tooltip(host)
    }
    // Normal play (package E); each lets everything through unless its switch is on.
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, e: &mut mod_api::MouseScrollingEvent) -> Flow {
        if entities::play::scrolled(host, e) == Flow::Cancel { Flow::Cancel } else { ingame::scrolled(host, e) }
    }
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, e: &mut mod_api::MouseButtonPreEvent) -> Flow {
        if entities::play::mouse(host, e) == Flow::Cancel { Flow::Cancel } else { ingame::mouse(host, e) }
    }
    fn key_mapping_pre(&self, host: &mut dyn ClientHost, e: &mut mod_api::KeyMappingPreEvent<'_>) -> Flow {
        ingame::mapping(host, e)
    }
    fn input_key(&self, host: &mut dyn ClientHost, e: &mut mod_api::InputKeyEvent<'_>) {
        if !entities::play::key(host, e) {
            ingame::key(host, e);
        }
    }
    /// No block, water or fire over the view while the editor flies through them.
    fn extract_block_screen_effect(&self, _: &dyn ClientHost, _: &mut mod_api::ExtractBlockScreenEffectEvent) -> Flow {
        hide()
    }
    fn render_hand(&self, _: &dyn ClientHost, _: &mut mod_api::RenderHandEvent<'_, '_>) -> Flow {
        hide()
    }
    fn block_highlight(&self, _: &dyn ClientHost, _: &mut mod_api::BlockHighlightEvent) -> Flow {
        hide()
    }
    /// The whole HUD goes as F1 hides it, with what other mods draw at its layers.
    fn render_gui_pre(&self, _: &dyn ClientHost, _: &mut mod_api::RenderGuiPreEvent) -> Flow {
        hide()
    }
    fn gui_layer_pre(&self, _: &dyn ClientHost, _: &mut mod_api::GuiLayerPreEvent<'_>) -> Flow {
        hide()
    }
    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        ours(ingame::creative::mouse(host, e.screen, e.button, true), || editor::input(host, |i, s| i.mouse(e.screen.mouse.map(|v| v * s), e.button.into(), true, e.modifiers.into())))
    }
    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        ours(ingame::creative::mouse(host, e.screen, e.button, false), || editor::input(host, |i, s| i.mouse(e.screen.mouse.map(|v| v * s), e.button.into(), false, e.modifiers.into())))
    }
    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        ours(ingame::creative::dragged(e.screen), || editor::input(host, |i, s| i.moved(e.screen.mouse.map(|v| v * s))))
    }
    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        ours(ingame::creative::scrolled(e.screen, e.scroll[1]), || editor::input(host, |i, _| i.scroll(e.scroll.map(|v| v as f32))))
    }
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        ours(ingame::creative::key(host, e.screen, e.key), || editor::key_pressed(host, e.key, e.modifiers.into()))
    }
    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> Flow {
        editor::input(host, |i, _| i.key(e.key, false, e.modifiers.into(), || None))
    }
    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        ours(ingame::creative::typed(e.screen, e.c), || editor::input(host, |i, _| i.text(e.c)))
    }
    fn screen_closing(&self, _: &dyn ClientHost, _: &mut mod_api::ScreenClosingEvent<'_>) {
        ingame::creative::closed();
        editor::taken();
    }
}

/// Our creative tabs first, then the editor.
fn ours(flow: Flow, then: impl FnOnce() -> Flow) -> Flow {
    if flow == Flow::Cancel { flow } else { then() }
}
fn hide() -> Flow {
    if editor::is_open() { Flow::Cancel } else { Flow::Continue }
}
