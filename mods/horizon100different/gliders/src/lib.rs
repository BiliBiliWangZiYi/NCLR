// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! Gliders: paragliders worn in the chest slot. Jump off something high, press jump again and the
//! paraglider opens; warm air over fire, magma and campfires carries it up.
//!
//! A player's client owns their movement, so `client` opens the paraglider and steers it. It tells
//! the server, and `server` checks the paraglider, wears it out, calls the lightning and tells
//! every client in the level who is gliding, which is what `render` draws. `flight` and `anim`
//! hold the rules and the animation with no game code in them.
mod anim;
mod armor;
mod client;
mod flight;
mod model;
mod render;
mod server;
mod stack;

use mod_api::*;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// A client to the server: my paraglider opened, or closed.
#[derive(PayloadCodec)]
pub(crate) struct GlideRequest {
    open: bool,
    /// Counts this client's requests, so a late answer to an older one is ignored.
    seq: VarInt,
}

/// The server to the clients of a level: how one player's paraglider is now.
#[derive(PayloadCodec)]
pub(crate) struct GlideNotice {
    entity: VarInt,
    open: bool,
    tier: VarInt,
    flags: VarInt,
    charged: bool,
    raining: bool,
    /// Invisible players' paragliders are hidden too.
    invisible: bool,
    /// The last request of that player's the server has heard.
    seq: VarInt,
}

/// Added to [`GlideNotice::flags`] for the X-Wing.
pub(crate) const SPACE_BIT: i32 = 64;

/// What the hooks, the payload handlers and the render layer share. In single player the window
/// and its server run in one process, so each half keeps its state behind its own lock, and no
/// call into the game is made while one is held.
#[derive(Default)]
pub(crate) struct Shared {
    client: Mutex<client::ClientState>,
    server: Mutex<server::ServerState>,
    to_client: OnceLock<ToClient<GlideNotice>>,
    to_server: OnceLock<ToServer<GlideRequest>>,
    particles: OnceLock<client::ParticleKeys>,
}

impl Shared {
    fn client(&self) -> MutexGuard<'_, client::ClientState> {
        self.client.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn server(&self) -> MutexGuard<'_, server::ServerState> {
        self.server.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[derive(Default)]
struct GlidersMod {
    shared: Arc<Shared>,
    /// The glider as the first-person view draws it.
    canopies: OnceLock<render::Canopies>,
}

#[mod_api::horizon_mod]
impl Hooks for GlidersMod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let _ = self.shared.particles.set(client::ParticleKeys::request(r));
        {
            let mut payloads = r.payload_handlers();
            let mut view = payloads.registrar("1");
            let shared = Arc::clone(&self.shared);
            let to_server = view.play_to_server_typed::<GlideRequest>(
                PayloadId("gliders:request".into()),
                move |request, cx| server::on_request(&shared, request, cx),
            );
            let shared = Arc::clone(&self.shared);
            let to_client = view.play_to_client_typed::<GlideNotice>(
                PayloadId("gliders:notice".into()),
                move |notice, _cx| {
                    client::on_notice(&shared, notice);
                    Ok(())
                },
            );
            let _ = self.shared.to_server.set(to_server);
            let _ = self.shared.to_client.set(to_client);
        }
        client::register_settings(r);
    }

    fn player_tick_pre(&self, side: HostSide, event: &mut PlayerTickPreEvent) {
        if let HostSide::Client(host) = side {
            client::pilot_tick(&self.shared, host, event.player);
        }
    }

    fn player_tick_post(&self, side: HostSide, event: &mut PlayerTickPostEvent) {
        if let HostSide::Server(host) = side {
            server::tick(&self.shared, host, event.player);
        }
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.shared.server().forget(event.player);
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        self.shared.server().clear();
    }

    fn living_fall(&self, _cx: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        let entity = event.entity;
        if self.shared.server().is_gliding_entity(entity)
            || self.shared.client().is_gliding_entity(entity)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn entity_struck_by_lightning(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityStruckByLightningEvent,
    ) -> Flow {
        server::struck(&self.shared, host, event.entity)
    }

    fn living_incoming_damage(
        &self,
        _host: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if server::shielded(&self.shared, event) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn key_mapping_pre(&self, _host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        client::key(&self.shared, event)
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, _event: &mut AttackEntityEvent<'_>) -> Flow {
        server::attack(&self.shared, host)
    }

    /// Both hands are on the paraglider: nothing is eaten, thrown or drawn while it is open.
    fn right_click_item(&self, side: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let gliding = match side {
            HostSide::Server(_) => self.shared.server().is_gliding(event.click.player),
            HostSide::Client(_) => self.shared.client().is_open(),
        };
        if !gliding {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Fail;
        Flow::Cancel
    }

    fn anvil_update(&self, side: HostSide, event: &mut AnvilUpdateEvent<'_>) -> Flow {
        match side {
            HostSide::Server(host) => stack::anvil(&*host, &mut *event.update),
            HostSide::Client(host) => stack::anvil(&*host, &mut *event.update),
        }
        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        client::tick(&self.shared, host);
    }

    fn client_player_logging_out(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        client::reset(&self.shared, &*host);
    }

    fn client_player_clone(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerCloneEvent) {
        client::reset(&self.shared, &*host);
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        stack::tooltip(host, event);
    }

    fn register_entity_layers(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterEntityLayersEvent<'_>,
    ) {
        let layer = Arc::new(render::PilotLayer::new(Arc::clone(&self.shared)));
        for model in [PlayerModel::Wide, PlayerModel::Slim] {
            let _ = event.layers.add(LayerTarget::Player(model), layer.clone());
        }
    }

    fn render_player_pre(&self, host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        client::before_player_draw(&self.shared, host, event);
        Flow::Continue
    }

    fn render_worn_equipment(
        &self,
        _host: &dyn ClientHost,
        event: &mut RenderWornEquipmentEvent<'_>,
    ) {
        client::held_items(&self.shared, event);
    }

    fn render_hand(&self, _host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        client::first_person(&self.shared, &self.canopies, event)
    }
}
