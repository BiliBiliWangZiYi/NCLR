//! Handle types: PlutoLib's public surface speaks in these small wrappers
//! over the API's own handles (`LevelRef`, `BlockEntityRef`, `PlayerRef`,
//! `EntityRef` — Part 2 row A9a: handles replace the old id-based helpers).
//! They carry no game borrow; every operation takes the host per call,
//! exactly as the API's handles do.

use mod_api::{BlockEntityRef, LevelRef, PlayerRef, ServerHost};

/// A level a consumer works in.
#[derive(Clone, Copy)]
pub struct LevelHandle {
    /// The API's own level handle.
    pub level: LevelRef,
}

impl LevelHandle {
    /// Wrap an API level handle.
    pub fn new(level: LevelRef) -> Self {
        LevelHandle { level }
    }
}

/// One block entity, addressed by the level and position it stands at.
#[derive(Clone, Copy)]
pub struct BlockEntityHandle {
    /// The level it stands in.
    pub level: LevelRef,
    /// Its position.
    pub pos: [i32; 3],
}

impl BlockEntityHandle {
    /// The handle for the block entity at `pos` in `level`.
    pub fn new(level: LevelRef, pos: [i32; 3]) -> Self {
        BlockEntityHandle { level, pos }
    }

    /// The API's block entity handle, if one stands there now.
    pub fn entity(&self, host: &dyn ServerHost) -> Option<BlockEntityRef> {
        host.block_entity(self.level, self.pos)
    }
}

/// A player, by the API's player handle.
#[derive(Clone, Copy)]
pub struct PlayerHandle {
    /// The API's own player handle.
    pub player: PlayerRef,
}

impl PlayerHandle {
    /// Wrap an API player handle.
    pub fn new(player: PlayerRef) -> Self {
        PlayerHandle { player }
    }

    /// The level the player is in, if any.
    pub fn level(&self, host: &dyn ServerHost) -> Option<LevelRef> {
        self.player.level(host)
    }
}
