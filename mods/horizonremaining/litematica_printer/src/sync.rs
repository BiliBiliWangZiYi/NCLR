//! `PacketSyncState`, `ClientPlayNetworkHandlerMixin` and `ClientPlayerInteractionManagerMixin`: with `disableSync` the
//! server's corrections of the inventory are left out while printing.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use litematica::printer::Told;
use litematica::tool::ToolMode;

use crate::opt::{Get, o};

static SYNCED: AtomicBool = AtomicBool::new(false);
pub fn reset() {
    SYNCED.store(false, Relaxed);
}
/// Whether a menu state from the server is older than the client's own, both counted to 32767.
fn older(own: i32, told: i32) -> bool {
    let apart = (own - told).abs();
    own != told && !(1025..32760).contains(&apart) && (apart > 32760) == (own < told)
}
/// `cancelIfRequired`.
fn printing() -> bool {
    !crate::cache::sleeping()
        && litematica::app::lock().mode != ToolMode::Rebuild
        && o::EASY_PLACE_MODE.on()
        && o::EASY_PLACE_HOLD_ENABLED.on()
        && litematica::options::hotkeys::EASY_PLACE_ACTIVATION.held()
        && o::DISABLE_SYNC.on()
}
pub fn keep(t: Told) -> bool {
    match t {
        Told::Opened | Told::Closed => reset(),
        Told::Content { known, state } => {
            if known && state >= 0 {
                SYNCED.store(true, Relaxed);
            }
        }
        Told::Slot { known, state, own, creative } => {
            if !SYNCED.load(Relaxed) && known && state >= 0 {
                SYNCED.store(true, Relaxed);
                return false;
            }
            if o::DEBUG_PACKET_SYNC.on() {
                return o::DISABLE_SYNC.on() && !creative && older(own, state);
            }
            return printing();
        }
        Told::Held => return printing(),
    }
    false
}
pub fn counts() -> bool {
    o::DISABLE_SYNC.on()
}
