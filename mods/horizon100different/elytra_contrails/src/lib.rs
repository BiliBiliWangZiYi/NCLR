// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).
// The trail mechanics, presets, trail textures and twirls are dbrighthd's, under the Mozilla
// Public License 2.0; this Rust code is a port of them under the same license.

//! Elytra Contrails: trails from a gliding player's wingtips, and twirls in flight.
//!
//! `client` follows the gliding players, samples their wingtips (`geom`), keeps the trails
//! (`trail`) and draws them with the mod's own render pipelines. `server` passes each player's
//! trail settings (`config`) and twirls (`twirl`) on to everyone else, as the original's server
//! half does. `settings` is the mod's page on Options > Mods.
mod client;
mod config;
mod geom;
mod presets;
mod server;
mod settings;
mod trail;
mod twirl;

use mod_api::*;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// A client to the server: my trail settings (`PlayerConfigC2SPayload`).
#[derive(PayloadCodec)]
pub(crate) struct ConfigUp {
    config: String,
}

/// The server to every client: one player's trail settings (`PlayerConfigS2CPayload`).
#[derive(PayloadCodec)]
pub(crate) struct ConfigDown {
    entity: VarInt,
    config: String,
}

/// A client asks for every player's settings (`GetAllRequestC2SPayload`).
#[derive(PayloadCodec)]
pub(crate) struct GetAll {
    unused: bool,
}

/// A player's settings are gone (`RemoveFromStoreS2CPayload`).
#[derive(PayloadCodec)]
pub(crate) struct Forget {
    entity: VarInt,
}

/// Whether the server shows other players' trails (`ServerTrailsStatusS2CPayload`).
#[derive(PayloadCodec)]
pub(crate) struct TrailsStatus {
    enabled: bool,
}

/// One twirl, as the original's `NetworkTwirl`.
#[derive(PayloadCodec, Clone)]
pub(crate) struct NetTwirl {
    ease: u8,
    direction: i8,
    time_ms: VarLong,
    mode: u8,
    axis: u8,
    offset: f64,
}

/// A client's twirl, to the server (`NetworkTwirlC2SPayload`).
#[derive(PayloadCodec)]
pub(crate) struct TwirlUp {
    twirl: NetTwirl,
}

/// One player's twirl, to every client (`NetworkTwirlS2CPayload`).
#[derive(PayloadCodec)]
pub(crate) struct TwirlDown {
    entity: VarInt,
    twirl: NetTwirl,
}

impl NetTwirl {
    pub fn from_twirl(t: &twirl::Twirl) -> Self {
        Self {
            ease: t.ease.index(),
            direction: t.direction,
            time_ms: VarLong(t.time_ms),
            mode: t.mode.index(),
            axis: t.axis,
            offset: t.offset,
        }
    }

    pub fn to_twirl(&self) -> twirl::Twirl {
        twirl::Twirl {
            ease: twirl::Ease::from_index(self.ease),
            direction: self.direction.signum(),
            time_ms: self.time_ms.0.clamp(0, 600_000),
            mode: twirl::Mode::from_index(self.mode),
            axis: self.axis.min(2),
            offset: if self.offset.is_finite() { self.offset.clamp(0.0, 1.0) } else { 0.0 },
        }
    }
}

/// The ways to the other side.
#[derive(Default)]
pub(crate) struct Net {
    config_up: OnceLock<ToServer<ConfigUp>>,
    get_all: OnceLock<ToServer<GetAll>>,
    twirl_up: OnceLock<ToServer<TwirlUp>>,
    config_down: OnceLock<ToClient<ConfigDown>>,
    forget: OnceLock<ToClient<Forget>>,
    status: OnceLock<ToClient<TrailsStatus>>,
    twirl_down: OnceLock<ToClient<TwirlDown>>,
}

/// What the hooks and the payload handlers share. In single player the window and its server run
/// in one process, so each half keeps its state behind its own lock, and no call into the game is
/// made while one is held.
#[derive(Default)]
pub(crate) struct Shared {
    client: Mutex<client::ClientState>,
    server: Mutex<server::ServerState>,
    net: Net,
    rules: OnceLock<(Option<BoolGameRuleKey>, Option<BoolGameRuleKey>)>,
    particles: OnceLock<Vec<ParticleKey>>,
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
struct ElytraTrails {
    shared: Arc<Shared>,
}

#[mod_api::horizon_mod]
impl Hooks for ElytraTrails {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let particles = settings::PARTICLES.iter().map(|p| r.particle_key(p)).collect();
        let _ = self.shared.particles.set(particles);
        let _ = r.game_rule_category("rules");
        let trails = r.game_rule_bool("enable_trails", "elytra_contrails:rules", true).ok();
        let twirls = r.game_rule_bool("enable_twirls", "elytra_contrails:rules", true).ok();
        let _ = self.shared.rules.set((trails, twirls));
        {
            let mut payloads = r.payload_handlers();
            let mut view = payloads.registrar("1");
            let net = &self.shared.net;

            let s = Arc::clone(&self.shared);
            let _ = net.config_up.set(view.play_to_server_typed::<ConfigUp>(
                PayloadId("elytra_contrails:config_up".into()),
                move |payload, cx| server::on_config(&s, payload, cx),
            ));
            let s = Arc::clone(&self.shared);
            let _ = net.get_all.set(view.play_to_server_typed::<GetAll>(
                PayloadId("elytra_contrails:get_all".into()),
                move |_payload, cx| server::on_get_all(&s, cx),
            ));
            let s = Arc::clone(&self.shared);
            let _ = net.twirl_up.set(view.play_to_server_typed::<TwirlUp>(
                PayloadId("elytra_contrails:twirl_up".into()),
                move |payload, cx| server::on_twirl(&s, payload, cx),
            ));

            let s = Arc::clone(&self.shared);
            let _ = net.config_down.set(view.play_to_client_typed::<ConfigDown>(
                PayloadId("elytra_contrails:config_down".into()),
                move |payload, _cx| {
                    s.client().on_config(payload.entity.0 as u32, &payload.config);
                    Ok(())
                },
            ));
            let s = Arc::clone(&self.shared);
            let _ = net.forget.set(view.play_to_client_typed::<Forget>(
                PayloadId("elytra_contrails:forget".into()),
                move |payload, _cx| {
                    s.client().on_forget(payload.entity.0 as u32);
                    Ok(())
                },
            ));
            let s = Arc::clone(&self.shared);
            let _ = net.status.set(view.play_to_client_typed::<TrailsStatus>(
                PayloadId("elytra_contrails:status".into()),
                move |payload, _cx| {
                    s.client().on_status(payload.enabled);
                    Ok(())
                },
            ));
            let s = Arc::clone(&self.shared);
            let _ = net.twirl_down.set(view.play_to_client_typed::<TwirlDown>(
                PayloadId("elytra_contrails:twirl_down".into()),
                move |payload, _cx| {
                    s.client().on_twirl(payload.entity.0 as u32, payload.twirl.to_twirl());
                    Ok(())
                },
            ));
        }
        client::register_keys(r);
        settings::register(r);
    }

    fn register_render_pipelines(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterRenderPipelinesEvent<'_>,
    ) {
        client::register_pipelines(event);
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        client::resolve_pipelines(&self.shared, &*host);
    }

    fn client_resources_reloaded(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientResourcesReloadedEvent,
    ) {
        client::resolve_pipelines(&self.shared, &*host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        client::tick(&self.shared, host);
    }

    fn client_player_logging_out(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        self.shared.client().disconnect();
    }

    fn render_player_pre(&self, _host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        self.shared.client().seen_player(event.player.id, f64::from(event.player.body_yaw));
        Flow::Continue
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        client::draw(&self.shared, host, event);
    }

    fn camera_roll(&self, host: &dyn ClientHost, event: &mut CameraRollEvent) {
        client::camera_roll(&self.shared, host, event);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server::logged_out(&self.shared, host, event.player);
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        self.shared.server().clear();
    }

    fn game_rule_changed(&self, host: &mut dyn ServerHost, event: &mut GameRuleChangedEvent<'_>) {
        server::rule_changed(&self.shared, host, event);
    }
}
