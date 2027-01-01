//! The messages of the desktop between server and players.

use std::sync::OnceLock;

use mod_api::{ClientHost, PayloadId, Registrar, ServerHost, ToClient, ToServer, VarInt};

use crate::desk::{Act, Acts, Update};
use crate::ground::Tiles;
use crate::{client, session, wall};

static UPDATE: OnceLock<ToClient<Update>> = OnceLock::new();
static TILES: OnceLock<ToClient<Tiles>> = OnceLock::new();
static WALLS: OnceLock<ToClient<wall::Shown>> = OnceLock::new();
static TOUCH: OnceLock<ToClient<wall::Touch>> = OnceLock::new();
static ACTS: OnceLock<ToServer<Acts>> = OnceLock::new();

/// Send `message` to a player, if they're still here.
fn send<T: mod_api::PayloadCodec>(token: &OnceLock<ToClient<T>>, host: &mut dyn ServerHost, player: u128, message: &T) {
    if let (Some(token), Some(player)) = (token.get(), host.player(player)) {
        let _ = token.send(host, player, message);
    }
}

pub fn update(host: &mut dyn ServerHost, player: u128, update: &Update) {
    send(&UPDATE, host, player, update);
}

pub fn tiles(host: &mut dyn ServerHost, player: u128, tiles: &Tiles) {
    send(&TILES, host, player, tiles);
}

pub fn walls(host: &mut dyn ServerHost, player: u128, shown: &wall::Shown) {
    send(&WALLS, host, player, shown);
}

pub fn touch(host: &mut dyn ServerHost, player: u128, touch: &wall::Touch) {
    send(&TOUCH, host, player, touch);
}

/// Client: what the player did on `computer`'s desktop.
pub fn acts(host: &mut dyn ClientHost, computer: u32, acts: Vec<Act>) {
    if let Some(token) = ACTS.get() {
        let _ = token.send(host, &Acts { computer: VarInt(computer as i32), acts });
    }
}

/// Every message, and what is done with it where it arrives.
pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let update = view.play_to_client_typed::<Update>(PayloadId("mainframe:update".into()), |update, _| {
        client::receive(update);
        Ok(())
    });
    let tiles = view.play_to_client_typed::<Tiles>(PayloadId("mainframe:tiles".into()), |tiles, _| {
        client::receive_tiles(tiles);
        Ok(())
    });
    let walls = view.play_to_client_typed::<wall::Shown>(PayloadId("mainframe:walls".into()), |shown, _| {
        wall::shown(shown);
        Ok(())
    });
    let touch = view.play_to_client_typed::<wall::Touch>(PayloadId("mainframe:touch".into()), |touch, _| {
        wall::touched(&touch);
        Ok(())
    });
    let done = view.play_to_server_typed::<Acts>(PayloadId("mainframe:acts".into()), |batch, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?.uuid();
        let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
        session::acts(host, player, &batch);
        Ok(())
    });
    let _ = UPDATE.set(update);
    let _ = TILES.set(tiles);
    let _ = WALLS.set(walls);
    let _ = TOUCH.set(touch);
    let _ = ACTS.set(done);

}
