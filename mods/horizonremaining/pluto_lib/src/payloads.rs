//! Typed custom payloads: the decomposition of rows 9
//! (`client-custom-data`) and 209 (`send-custom-data`).
//!
//! The old surfaces patched the game's network conversion points
//! (`remote::Game::to_network` HEAD, `lan::hub::Hub::stack` HEAD) to
//! carry PlutoLib's custom data. The new API replaces those patch
//! points with a declared, typed payload system (catalog verdict for
//! both rows: VERIFIED-D — "typed payload system (PayloadRegistrar,
//! ToServer/ToClient)"; gap draft G-H12 dissolved at the catalog
//! pass):
//!
//! - the value type is a `#[derive(PayloadCodec)]` struct — its schema
//!   fingerprint versions the channel;
//! - `Hooks::register` declares the channel on the payload registrar
//!   (`Registrar::payload_handlers`, horizon-mod-vocab
//!   src/payload/registrar.rs:198; the typed methods in
//!   src/payload/typed.rs, `typed_methods!`);
//! - receiving is a handler closure per direction, handed over at
//!   declaration time.
//!
//! One bidirectional declaration carries both rows: the ToServer half
//! is row 9's client→server data, the ToClient half is row 209's
//! server→client send.
//!
//! BEHAVIOR PHASE (2026-12-12): the channel is now wired. The pure
//! networking surface speaks in (channel, data) pairs, so the
//! envelope carries exactly those two fields — the skeleton's `kind`
//! discriminator is replaced by the pure channel name itself.
//! Receives route into `behavior::networking` (which opens the
//! host + player-ops scopes the pure handlers expect), on the main
//! thread directly when the context offers the host, and through
//! `enqueue_work` when it does not (a network-thread receive). The
//! send tokens are kept in [`TOKENS`] and are what the player ops
//! adapter sends through.

use std::sync::{Arc, OnceLock};

use mod_api::{
    ClientHost, IPayloadContext, PayloadCodec, PayloadId, PayloadWork, PlayerRef, Registrar,
    ServerHost, ToClient, ToServer,
};

/// PlutoLib's custom-data envelope: one pure networking message —
/// the consumer's channel name and its opaque bytes.
#[derive(Debug, PartialEq, PayloadCodec)]
pub struct PlutoCustomData {
    /// The pure networking channel (`networking_api_v1`'s channel).
    pub channel: String,
    /// The message bytes, as the sender's pure code wrote them.
    pub data: Vec<u8>,
}

/// The send tokens of the `pluto:custom_data` declaration, kept
/// from registration. Sends before registration (or after a refused
/// one) report the pure surface's ordinary failure.
static TOKENS: OnceLock<(ToServer<PlutoCustomData>, ToClient<PlutoCustomData>)> = OnceLock::new();

fn receive_on_server(
    value: PlutoCustomData,
    context: &mut dyn IPayloadContext,
) -> Result<(), String> {
    let player = context.player().map(|player| player.uuid()).map_err(|_| "no sending player".to_string())?;
    match context.server_host() {
        Ok(host) => {
            crate::behavior::networking::from_client(host, player, &value.channel, &value.data);
            Ok(())
        }
        Err(_) => context
            .enqueue_work(Arc::new(NetWork { to_server: true, player: Some(player), channel: value.channel, data: value.data }))
            .map(|_| ())
            .map_err(|_| "could not schedule the receive on the main thread".to_string()),
    }
}

fn receive_on_client(
    value: PlutoCustomData,
    context: &mut dyn IPayloadContext,
) -> Result<(), String> {
    match context.client_host() {
        Ok(host) => {
            crate::behavior::networking::from_server(host, &value.channel, &value.data);
            Ok(())
        }
        Err(_) => context
            .enqueue_work(Arc::new(NetWork { to_server: false, player: None, channel: value.channel, data: value.data }))
            .map(|_| ())
            .map_err(|_| "could not schedule the receive on the main thread".to_string()),
    }
}

/// A receive deferred to the main thread (the context could not
/// offer its host where the handler ran).
struct NetWork {
    to_server: bool,
    player: Option<u128>,
    channel: String,
    data: Vec<u8>,
}

impl PayloadWork for NetWork {
    fn run(&self, context: &mut dyn IPayloadContext) -> Result<(), String> {
        if self.to_server {
            let host = context.server_host().map_err(|_| "no server host on the main thread".to_string())?;
            crate::behavior::networking::from_client(host, self.player.unwrap_or(0), &self.channel, &self.data);
        } else {
            let host = context.client_host().map_err(|_| "no client host on the main thread".to_string())?;
            crate::behavior::networking::from_server(host, &self.channel, &self.data);
        }
        Ok(())
    }
}

/// Sends one pure networking message to the server (client side),
/// through the kept ToServer token.
pub fn send_to_server(host: &mut dyn ClientHost, channel: &str, data: &[u8]) -> Result<(), String> {
    let (to_server, _) = TOKENS.get().ok_or("the payload channel is not registered")?;
    to_server
        .send(host, &PlutoCustomData { channel: channel.to_string(), data: data.to_vec() })
        .map(|_| ())
        .map_err(|error| format!("payload send refused: {error:?}"))
}

/// Sends one pure networking message to one player (server side),
/// through the kept ToClient token.
pub fn send_to_player(host: &mut dyn ServerHost, player: PlayerRef, channel: &str, data: &[u8]) -> Result<(), String> {
    let (_, to_client) = TOKENS.get().ok_or("the payload channel is not registered")?;
    to_client
        .send(host, player, &PlutoCustomData { channel: channel.to_string(), data: data.to_vec() })
        .map(|_| ())
        .map_err(|error| format!("payload send refused: {error:?}"))
}

/// Declare the `pluto:custom_data` channel (rows 9 + 209) on the
/// registrar handed to `Hooks::register`, and keep the send tokens.
/// Version "1" is the channel's schema version, independent of the
/// codec fingerprint the typed registration appends to it.
pub fn register_custom_data(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let tokens = view.common_bidirectional_typed::<PlutoCustomData>(
        PayloadId("pluto:custom_data".into()),
        receive_on_server,
        receive_on_client,
    );
    let _ = TOKENS.set(tokens);
}
