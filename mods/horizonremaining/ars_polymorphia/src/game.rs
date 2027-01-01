//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules::{self, SyncPayload};
use mod_api::*;

/// Send a `SyncPayload` (`ars_polymorphia:recipes_sync`) to a connected player if possible.
pub fn send_sync(host: &mut dyn ServerHost, player: u128, payload: &SyncPayload) -> bool {
    let Ok(bytes) = payload.encode() else {
        return false;
    };
    let Some(p) = host.player(player) else {
        return false;
    };
    let id = PayloadId(rules::SYNC_CHANNEL.to_owned());
    host.send_payload_to_players(&[p], &id, PayloadBytes(bytes))
        .first()
        .is_some_and(Result::is_ok)
}

/// Queue a serverbound payload from a shared `&dyn ClientHost` screen hook.
pub fn queue_to_server(host: &dyn ClientHost, channel: &str, bytes: Vec<u8>) -> bool {
    let id = PayloadId(channel.to_owned());
    host.queue_payload_to_server(&id, PayloadBytes(bytes)).is_ok()
}

/// Draw a sprite at full native dimensions with a crisp solid-rect fallback if unbound.
///
/// Horizon stitches `assets/<ns>/textures/gui/sprites/<path>.png` as `<ns>:gui/sprites/<path>`,
/// while some callers/runtime registrations use `<ns>:<path>`. Try both before falling back.
pub fn draw_sprite_or_box(
    draw: &mut dyn DrawContext,
    sprite_id: &str,
    src_size: [f32; 2],
    dst: [f32; 4],
    fallback_fill: u32,
    fallback_border: u32,
) {
    let src = [0.0, 0.0, src_size[0], src_size[1]];
    let atlas_key = rules::sprite_atlas_key(sprite_id);
    if draw.sprite(&atlas_key, src, dst, None) {
        return;
    }
    if atlas_key != sprite_id && draw.sprite(sprite_id, src, dst, None) {
        return;
    }
    let [x, y, w, h] = dst;
    draw.fill(dst, fallback_border);
    if w > 2.0 && h > 2.0 {
        draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], fallback_fill);
    }
}
