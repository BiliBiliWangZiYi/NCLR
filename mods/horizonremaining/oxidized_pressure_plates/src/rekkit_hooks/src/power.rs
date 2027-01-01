use crate::Game;
use mod_api::{Capability, CapabilityKey, ServerHost};
use rekkit_core::side::Direction;

#[derive(Clone, Copy, Debug, Default, PartialEq, mod_api::Wire)]
pub struct MjStore {
    pub stored: f64,
    pub capacity: f64,

    pub min_in: f64,

    pub max_in: f64,
}

pub trait MjReceiver: Send + Sync {
    fn store(&self, host: &mut dyn ServerHost) -> MjStore;

    fn receive(&self, host: &mut dyn ServerHost, mj: f64);
}

pub const MJ: CapabilityKey<dyn MjReceiver> = CapabilityKey::new("buildrust:mj");

pub fn receiver(
    game: &mut Game,
    pos: [i32; 3],
    side: Direction,
) -> Option<Capability<dyn MjReceiver>> {
    let [x, y, z] = side.offset();
    let at = [pos[0] + x, pos[1] + y, pos[2] + z];
    let side = crate::game::face(side.opposite());
    game.level.capability(game.host, &MJ, at, Some(side))
}

pub trait MjConduit: Send + Sync {

    fn asked(&self, host: &mut dyn ServerHost) -> f64;

    fn receive(&self, host: &mut dyn ServerHost, mj: f64);

    fn request(&self, host: &mut dyn ServerHost, mj: i32);
}

pub const MJ_CONDUIT: CapabilityKey<dyn MjConduit> = CapabilityKey::new("rekkit:mj_conduit");

pub fn conduit(
    game: &mut Game,
    pos: [i32; 3],
    side: Direction,
) -> Option<Capability<dyn MjConduit>> {
    let [x, y, z] = side.offset();
    let at = [pos[0] + x, pos[1] + y, pos[2] + z];
    let side = crate::game::face(side.opposite());
    game.level
        .capability(game.host, &MJ_CONDUIT, at, Some(side))
}
