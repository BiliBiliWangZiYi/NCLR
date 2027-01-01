use crate::Game;
use mod_api::{Capability, CapabilityKey, ItemCapabilityKey, ServerHost};
use rekkit_core::side::Direction;

pub trait EuTile: Send + Sync {

    fn takes(&self, host: &mut dyn ServerHost) -> bool;

    fn demand(&self, host: &mut dyn ServerHost) -> i32;

    fn inject(&self, host: &mut dyn ServerHost, packet: i32) -> i32;
}

pub const EU: CapabilityKey<dyn EuTile> = CapabilityKey::new("inrustrialcraft_2:eu");

pub fn tile(game: &mut Game, pos: [i32; 3], side: Direction) -> Option<Capability<dyn EuTile>> {
    let side = crate::game::face(side);
    game.level.capability(game.host, &EU, pos, Some(side))
}

pub trait EuItem: Send + Sync {

    fn charge(&self, host: &mut dyn ServerHost, energy: i32, tier: i32, simulate: bool) -> i32;

    fn discharge(&self, host: &mut dyn ServerHost, room: i32, tier: i32, simulate: bool) -> i32;
}

pub const EU_ITEM: ItemCapabilityKey<dyn EuItem> =
    ItemCapabilityKey::new("inrustrialcraft_2:eu_item");
