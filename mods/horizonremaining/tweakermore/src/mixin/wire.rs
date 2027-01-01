//! `refreshInventory`'s packet: a click the server cannot agree with, so it sends everything again.
use super::*;
use horizon_core::nbt::Tag as Nbt;

pub(crate) fn desync(game: &mut Game<'_>) {
    let mut stone = ItemStack::new("minecraft:stone", 1);
    let nan = Nbt::compound([("force_sync", Nbt::Double(f64::NAN.to_bits()))]);
    (stone.damage, stone.extra) = horizon_client::item_data::decode_components(Some(&Nbt::compound([("minecraft:custom_data", nan)])));
    let container = game.remote.as_ref().and_then(|r| r.menu.as_ref()).map_or(0, |m| m.0);
    let state = game.remote.as_ref().map_or(0, |r| r.state_id_for(container));
    let carried = game.hashed_stack_body(&Some(stone));
    game.send(S::ContainerClick(play::ContainerClick { container, state, slot: -999, button: 2, input: 5, changed: Vec::new(), carried }));
}
