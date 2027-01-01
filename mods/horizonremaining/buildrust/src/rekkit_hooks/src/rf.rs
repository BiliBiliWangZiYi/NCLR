//! Redstone Flux (RF) between mods (Thermal Expansion, EnderIO, Big Reactors, Power Converters).
//! Intentionally separate from EU (`crate::eu::EU`) and MJ (`crate::power::MJ`), while sharing the
//! same `mod_api` capability pattern so Power Converters can bridge all three cleanly.

use crate::Game;
use mod_api::{Capability, CapabilityKey, ServerHost};
use rekkit_core::side::Direction;

/// Snapshot of an RF block's buffer and transfer limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, mod_api::Wire)]
pub struct RfStore {
    pub stored: u64,
    pub capacity: u64,
    pub max_receive: u64,
    pub max_extract: u64,
}

/// A block that accepts or provides Redstone Flux (RF) on a face.
pub trait RfReceiver: Send + Sync {
    fn store(&self, host: &mut dyn ServerHost) -> RfStore;
    /// Insert up to `rf` (when `simulate == true`, returns accepted amount without mutating).
    fn receive_rf(&self, host: &mut dyn ServerHost, rf: u64, simulate: bool) -> u64;
    /// Extract up to `rf` (when `simulate == true`, returns extracted amount without mutating).
    fn extract_rf(&self, host: &mut dyn ServerHost, rf: u64, simulate: bool) -> u64;
}

pub const RF: CapabilityKey<dyn RfReceiver> = CapabilityKey::new("rekkit:rf");

/// Look up an RF neighbor adjacent to `pos` in direction `side` (querying its opposite face).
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
