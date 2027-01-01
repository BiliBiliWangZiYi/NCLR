//! The client's four messages (`platform/*PlatformHelper`).

use mod_api::Compound;
use mod_api::{ClientHost, PayloadBytes, PayloadId};

use crate::client::state::{self, ClientStand};
use crate::nbt;
use crate::net::{self, Out};

fn send(host: &dyn ClientHost, id: &str, bytes: Out) {
    let _ = host.queue_payload_to_server(&PayloadId(id.into()), PayloadBytes(bytes.0));
}

/// `updateEntity`: the stand's own data with `changes` over it.
pub fn sync(host: &dyn ClientHost, stand: &ClientStand, changes: &Compound) {
    let mut tag = stand.save();
    nbt::merge(&mut tag, changes);
    send(host, net::SYNC, Out(Vec::new()).uuid(stand.uuid).compound(&tag));
}

/// `SwapData.Action`: with the head, or between the hands.
pub const SWAP_WITH_HEAD: i32 = 0;
pub const SWAP_HANDS: i32 = 1;

pub fn swap(host: &dyn ClientHost, stand: &ClientStand, action: i32) {
    send(host, net::SWAP, Out(Vec::new()).uuid(stand.uuid).var_int(action));
}

pub fn rename(host: &dyn ClientHost, stand: &ClientStand, name: &str) {
    send(host, net::RENAME, Out(Vec::new()).uuid(stand.uuid).utf(name));
}

/// `updateEntityGroups`: the groups the stand is now in.
pub fn groups(host: &dyn ClientHost, stand: u128) {
    let groups = state::groups::of(stand);
    send(host, net::UPDATE_GROUP, Out(Vec::new()).uuid(stand).strings(&groups));
}
