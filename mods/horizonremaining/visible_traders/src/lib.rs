//! Visible Traders: preview a villager's future trade levels, locked, inside
//! the normal trading screen (a faithful port of the Fabric "Visible Traders").
//!
//! The pure, testable logic lives in [`preview`] (the `vt-preview` local crate);
//! everything that touches game types lives in the injected support module
//! `trading::vt_state` (`src/mixins/state.rs`), reached through the mixins.
//!
//! In singleplayer (`--in-frame`) the client and server share one `Game`, so
//! the preview never leaves the process. In Horizon's default `server-thread`
//! mode the client window is a guest of the hub connected to its own integrated
//! server thread (`Game::remote.is_some()`), so the server sends the preview
//! over a clientbound typed payload (`visible_traders:merchant_previews`) and
//! the client keeps it in a crate-local store keyed by the window id.

pub use vt_preview as preview;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{
    Hooks, PayloadCodec, PayloadId, PlayerRef, Registrar, RegistrationContext, ServerHost,
    ToClient,
};

/// The clientbound payload channel id.
const PREVIEWS_ID: &str = "visible_traders:merchant_previews";

/// The clientbound payload: one merchant window's locked future offers.
///
/// `previews` is [`preview::encode`] of the game-type-free data model, so the
/// payload itself round-trips through the pure crate and can be unit tested.
#[derive(Clone, Debug, PartialEq, PayloadCodec)]
pub struct MerchantPreviews {
    /// The trading window (`MerchantOffers.container`) the previews belong to.
    pub container: i32,
    /// The serialized preview data model.
    pub previews: Vec<u8>,
}

/// The server's send token, registered once in [`Hooks::register`].
static PREVIEWS_TOKEN: OnceLock<ToClient<MerchantPreviews>> = OnceLock::new();

/// The client's received previews, keyed by window id.
static CLIENT_PREVIEWS: LazyLock<Mutex<HashMap<i32, Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Send the preview payload to one player (server side). `true` when the send
/// was queued; the caller logs it (`[visible_traders]`).
pub fn send_merchant_previews(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    container: i32,
    previews: Vec<u8>,
) -> bool {
    let Some(token) = PREVIEWS_TOKEN.get() else {
        return false;
    };
    token
        .send(host, player, &MerchantPreviews { container, previews })
        .is_ok()
}

/// The client's stored preview bytes for `container`.
pub fn client_previews(container: i32) -> Option<Vec<u8>> {
    CLIENT_PREVIEWS.lock().unwrap().get(&container).cloned()
}

/// Forget one client preview.
pub fn clear_client_preview(container: i32) {
    CLIENT_PREVIEWS.lock().unwrap().remove(&container);
}

/// Forget every client preview (on close / disconnect / menu change).
pub fn clear_client_previews() {
    CLIENT_PREVIEWS.lock().unwrap().clear();
}

#[derive(Default)]
struct VisibleTraders;

#[mod_api::horizon_mod]
impl Hooks for VisibleTraders {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar("1");
        let token = view.play_to_client_typed::<MerchantPreviews>(
            PayloadId(PREVIEWS_ID.into()),
            |value: MerchantPreviews, _: &mut dyn mod_api::IPayloadContext| {
                let container = value.container;
                CLIENT_PREVIEWS
                    .lock()
                    .unwrap()
                    .insert(container, value.previews);
                Ok(())
            },
        );
        let _ = PREVIEWS_TOKEN.set(token);
    }
}
