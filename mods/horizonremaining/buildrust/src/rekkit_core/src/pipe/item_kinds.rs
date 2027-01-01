//! The pipes that point somewhere: iron at its one exit (`PipeLogicIron`), wood and emerald at what
//! they pull from (`PipeLogicWood`).

use super::connect::{Family, Material, Neighbour, Pipe};
use crate::side::Direction;

/// The sides after `current` in turn, `current` itself last.
fn after(current: Option<Direction>) -> impl Iterator<Item = Direction> {
    let start = current.map_or(0, |side| side as usize + 1);
    Direction::ALL.into_iter().cycle().skip(start).take(6)
}

/// `PipeLogicIron.switchPosition`, for a wrench and each change of redstone: the next side with
/// something to send into. None leaves the pipe as it is.
pub fn next_exit(
    current: Option<Direction>,
    beside: impl Fn(Direction) -> Neighbour,
) -> Option<Direction> {
    after(current).find(|&side| match beside(side) {
        Neighbour::Pipe(pipe) => {
            pipe.family != Family::Structure
                && !matches!(pipe.material, Material::Wood | Material::Emerald)
        }
        Neighbour::Conduit(_) | Neighbour::Inventory | Neighbour::Tank => true,
        Neighbour::Machine { solids, liquids } => solids || liquids,
        Neighbour::PowerReceiver | Neighbour::Other => false,
    })
}

/// `PipeLogicWood.switchSource`, for a wrench: the next side to pull from, or none.
pub fn next_source(
    current: Option<Direction>,
    gives: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    // With no source the original counts on from side 6, so it starts at the second side.
    after(current.or(Some(Direction::Down))).find(|&side| gives(side))
}

/// `switchSourceIfNeeded`, as it is placed and when a neighbour changes: keeps a source that still gives.
pub fn keep_source(
    current: Option<Direction>,
    gives: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    match current {
        Some(side) if gives(side) => current,
        _ => next_source(current, gives),
    }
}

/// `Pipe.outputOpen`: whether what is in the pipe may leave by `side`.
pub fn open(pipe: Pipe, facing: Option<Direction>, side: Direction) -> bool {
    match (pipe.family, pipe.material) {
        (Family::Items | Family::Liquids, Material::Iron) => facing == Some(side),
        (Family::Liquids, Material::Wood | Material::Emerald) => facing != Some(side),
        _ => true,
    }
}
