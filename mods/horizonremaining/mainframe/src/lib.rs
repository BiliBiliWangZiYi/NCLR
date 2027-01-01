//! Mainframe: programmable computers and turtles with a graphical desktop and multitasking.
//!
//! `computers` is the machines, blocks and turtles, from wasmCraft. The rest reaches them only through `computers::addon`.
//!
//! The desktop runs on the computer, in Lua (`lua/mainframe`). `desk` holds what it shows on the server and
//! sends each viewer the changes; `client` draws it and sends back what the player does. `net` is which computers
//! can manage which. `session` runs all of that each tick, and `wire` carries it.
//!
//! This file only passes the game's hooks on.

mod client;
mod code;
pub mod computers;
mod desk;
mod desktop;
mod ghosts;
mod ground;
mod map;
mod net;
mod rom;
mod session;
mod sprites;
mod survey;
mod wall;
mod wire;

use std::sync::Arc;

use mod_api::{ClientHost, ClientTickPreEvent, Flow, Hooks, Registrar, RegistrationContext, ScreenMouseMovedPreEvent, ServerHost, ServerStoppingEvent, ServerTickEvent};

use computers::Computers;

#[derive(Default)]
struct Mainframe;

#[mod_api::horizon_mod]
impl Hooks for Mainframe {
    fn register(&self, r: &mut dyn Registrar, context: &RegistrationContext) {
        Computers.register(r, context);
        computers::addon::register(Arc::new(desktop::Desktop));
        wire::register(r);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        Computers.server_tick(host, event);
        if matches!(event.phase, mod_api::ServerTickPhase::ServerTickEnd { .. }) {
            session::tick(host);
        }
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut mod_api::EntityPlaceEvent) -> Flow {
        let ours = host.block_state_string(event.state).is_some_and(|s| s.starts_with(computers::COMPUTER) || s.starts_with(computers::TURTLE));
        if ours && let Some(player) = event.placer.and_then(|p| p.uuid(host)) {
            let (dimension, pos) = (host.dimension(), event.pos);
            net::with(|n| n.place(dimension, [pos.x, pos.y, pos.z], player));
        }
        Flow::Continue
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, event: &mut ServerStoppingEvent) {
        Computers.server_stopping(host, event);
        session::stop(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, event: &mut ClientTickPreEvent) {
        Computers.client_tick_pre(host, event);
        client::prepare(host);
        wall::prepare(host);
        if client::leaves() {
            host.close_screen();
        }
        ghosts::tick(&*host);
        let screen = client::take_acts(host);
        for (computer, acts) in screen.into_iter().chain(wall::take_acts()) {
            wire::acts(host, computer, acts);
        }
    }

    fn submit_custom_geometry(&self, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        ghosts::draw(&mut *event.draw, event.view.game_time as f64 + f64::from(event.view.partial_tick));
    }

    fn screen_mouse_moved_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseMovedPreEvent<'_>) -> Flow {
        client::moved(event.screen.mouse);
        client::copy(host);
        Flow::Continue
    }

    // What only the computers need.

    fn items(&self, context: &mod_api::RegistrationContext, event: &mut mod_api::ItemsEvent<'_>) {
        Computers.items(context, event);
    }

    fn blocks(&self, context: &mod_api::RegistrationContext, event: &mut mod_api::BlocksEvent<'_>) {
        Computers.blocks(context, event);
    }

    fn block_drops(&self, host: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        Computers.block_drops(host, event)
    }

    fn use_item_on_block(&self, host: mod_api::HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        Computers.use_item_on_block(host, event)
    }

    fn player_logged_in(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
        Computers.player_logged_in(host, event);
    }

    fn validate_tickets(&self, host: &mut dyn mod_api::ServerHost, event: &mut mod_api::ValidateTicketsEvent<'_>) {
        Computers.validate_tickets(host, event);
    }

    fn client_resources_reloaded(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::ClientResourcesReloadedEvent) {
        Computers.client_resources_reloaded(host, event);
    }

    fn render_frame_pre(&self, host: &mut dyn mod_api::ClientHost, event: &mut mod_api::RenderFramePreEvent) {
        Computers.render_frame_pre(host, event);
    }

    fn screen_render_post(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        Computers.screen_render_post(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        Computers.screen_mouse_button_pressed_pre(host, event)
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        Computers.screen_mouse_button_released_pre(host, event)
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        Computers.screen_mouse_dragged_pre(host, event)
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        Computers.screen_mouse_scrolled_pre(host, event)
    }

    fn screen_key_pressed_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        Computers.screen_key_pressed_pre(host, event)
    }

    fn screen_key_released_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> Flow {
        Computers.screen_key_released_pre(host, event)
    }

    fn screen_char_typed_pre(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        Computers.screen_char_typed_pre(host, event)
    }

    fn screen_closing(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenClosingEvent<'_>) {
        Computers.screen_closing(host, event);
    }
}
