use crate::Game;
use mod_api::{Capability, CapabilityKey, ServerHost};
use rekkit_core::side::Direction;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, mod_api::Wire)]
pub struct RfStore {
    pub stored: u64,
    pub capacity: u64,
    pub max_receive: u64,
    pub max_extract: u64,
}

pub trait RfReceiver: Send + Sync {
    fn store(&self, host: &mut dyn ServerHost) -> RfStore;

    fn receive_rf(&self, host: &mut dyn ServerHost, rf: u64, simulate: bool) -> u64;

    fn extract_rf(&self, host: &mut dyn ServerHost, rf: u64, simulate: bool) -> u64;
}

pub const RF: CapabilityKey<dyn RfReceiver> = CapabilityKey::new("rekkit:rf");

pub fn receiver(
    game: &mut Game,
    pos: [i32; 3],
    side: Direction,
) -> Option<Capability<dyn RfReceiver>> {
    let [x, y, z] = side.offset();
    let at = [pos[0] + x, pos[1] + y, pos[2] + z];
    let face = crate::game::face(side.opposite());
    game.level.capability(game.host, &RF, at, Some(face))
}
