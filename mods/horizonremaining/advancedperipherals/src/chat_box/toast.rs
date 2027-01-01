//! Toasts: the server says what one shows, and the player's game puts it up.

use std::sync::OnceLock;

use mod_api::{ClientHost, ModToast, PayloadCodec, PayloadId, PlayerRef, Registrar, ServerHost, Text, ToClient};

#[derive(PayloadCodec, Clone, Debug, PartialEq)]
struct Toast {
    title: String,
    /// What's before the message, with the game's colour codes.
    before: String,
    message: String,
    /// Whether the title and the message are JSON, or have colour codes too.
    json: bool,
}

static TOAST: OnceLock<ToClient<Toast>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let toast = payloads.registrar("1").play_to_client_typed::<Toast>(PayloadId("advancedperipherals:toast".into()), |toast, cx| {
        let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
        show(host, &toast).ok_or("a toast that isn't text")?;
        Ok(())
    });
    let _ = TOAST.set(toast);
}

pub fn send(host: &mut dyn ServerHost, player: PlayerRef, title: String, before: String, message: String, json: bool) {
    if let Some(token) = TOAST.get() {
        let _ = token.send(host, player, &Toast { title, before, message, json });
    }
}

fn show(host: &dyn ClientHost, toast: &Toast) -> Option<()> {
    let text = |text: &str| if toast.json { host.text_from_json(text).ok()? } else { host.text_from_legacy(text).ok() };
    let message = Text::literal("").append(host.text_from_legacy(&toast.before).ok()?).append(text(&toast.message)?);
    host.add_toast(ModToast::new(text(&toast.title)?).description(message)).ok()
}
