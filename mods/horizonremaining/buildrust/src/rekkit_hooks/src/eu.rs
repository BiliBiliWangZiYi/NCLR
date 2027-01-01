//! Energy Units between mods: InrustrialCraft 2's `IEnergySink`. Each mod compiles its own copy of
//! this file; the engine matches the copies by the trait's shape.

use crate::Game;
use mod_api::{Capability, CapabilityKey, ItemCapabilityKey, ServerHost};
use rekkit_core::side::Direction;

/// A block that takes EU or gives it: cables join both. The side it is asked for is the one the
/// energy comes in by.
pub trait EuTile: Send + Sync {
    /// Whether it takes energy by this side (`acceptsEnergyFrom`).
    fn takes(&self, host: &mut dyn ServerHost) -> bool;
    /// How much more it wants (`demandsEnergy`).
    fn demand(&self, host: &mut dyn ServerHost) -> i32;
    /// Takes one packet and returns what it left (`injectEnergy`). A packet over what the block
    /// stands destroys it, and nothing is left.
    fn inject(&self, host: &mut dyn ServerHost, packet: i32) -> i32;
}

pub const EU: CapabilityKey<dyn EuTile> = CapabilityKey::new("inrustrialcraft_2:eu");

/// The machine at `pos`, as its own `side` sees it.
pub fn tile(game: &mut Game, pos: [i32; 3], side: Direction) -> Option<Capability<dyn EuTile>> {
    let side = crate::game::face(side);
    game.level.capability(game.host, &EU, pos, Some(side))
}

/// An item that takes or gives EU, as one stack place holds it (IC2's electric items). The handler is
/// asked per place: a place answers for the stack it holds.
pub trait EuItem: Send + Sync {
    /// Takes up to `energy` at `tier` into the stack and returns what it took (`charge`).
    fn charge(&self, host: &mut dyn ServerHost, energy: i32, tier: i32, simulate: bool) -> i32;
    /// Gives up to `room` at `tier` out of the stack and returns what it gave (`discharge`).
    fn discharge(&self, host: &mut dyn ServerHost, room: i32, tier: i32, simulate: bool) -> i32;
}

pub const EU_ITEM: ItemCapabilityKey<dyn EuItem> =
    ItemCapabilityKey::new("inrustrialcraft_2:eu_item");
