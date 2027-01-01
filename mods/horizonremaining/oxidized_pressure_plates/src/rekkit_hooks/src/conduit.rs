use crate::Game;
use mod_api::{Capability, CapabilityKey, ItemStack, ServerHost};
use rekkit_core::side::{ConnectionMask, Direction};

pub trait ItemConduit: Send + Sync {

    fn connects_items(&self, host: &mut dyn ServerHost) -> bool;

    fn insert_item(&self, host: &mut dyn ServerHost, stack: ItemStack) -> bool;
}

pub trait FluidConduit: Send + Sync {

    fn connects_fluids(&self, host: &mut dyn ServerHost) -> bool;

    fn fill_fluid(&self, host: &mut dyn ServerHost, fluid_id: &str, amount_mb: u32) -> u32;
}

pub const ITEM_CONDUIT: CapabilityKey<dyn ItemConduit> =
    CapabilityKey::new("rekkit:item_conduit");
pub const FLUID_CONDUIT: CapabilityKey<dyn FluidConduit> =
    CapabilityKey::new("rekkit:fluid_conduit");

pub fn item_neighbor(
    game: &mut Game,
    pos: [i32; 3],
    side: Direction,
) -> Option<Capability<dyn ItemConduit>> {
    let [x, y, z] = side.offset();
    let at = [pos[0] + x, pos[1] + y, pos[2] + z];
    let face = crate::game::face(side.opposite());
    game.level
        .capability(game.host, &ITEM_CONDUIT, at, Some(face))
}

pub fn item_joins(game: &mut Game, pos: [i32; 3], side: Direction) -> bool {
    item_neighbor(game, pos, side).is_some_and(|c| c.connects_items(game.host))
}

pub fn item_pass(game: &mut Game, pos: [i32; 3], side: Direction, stack: &crate::Stack) -> bool {
    let Some(engine) = game.engine(stack) else {
        return false;
    };
    item_neighbor(game, pos, side).is_some_and(|c| c.insert_item(game.host, engine))
}

pub fn fluid_neighbor(
    game: &mut Game,
    pos: [i32; 3],
    side: Direction,
) -> Option<Capability<dyn FluidConduit>> {
    let [x, y, z] = side.offset();
    let at = [pos[0] + x, pos[1] + y, pos[2] + z];
    let face = crate::game::face(side.opposite());
    game.level
        .capability(game.host, &FLUID_CONDUIT, at, Some(face))
}

pub fn neighbor_mask<F>(pos: [i32; 3], mut connects: F) -> ConnectionMask
where
    F: FnMut(Direction, [i32; 3]) -> bool,
{
    let mut mask = ConnectionMask::NONE;
    for dir in Direction::ALL {
        let [dx, dy, dz] = dir.offset();
        if connects(dir, [pos[0] + dx, pos[1] + dy, pos[2] + dz]) {
            mask.set(dir, true);
        }
    }
    mask
}
