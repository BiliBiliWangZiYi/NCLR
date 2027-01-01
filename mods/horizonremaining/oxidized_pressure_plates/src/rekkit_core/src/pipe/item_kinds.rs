use super::connect::{Family, Material, Neighbour, Pipe};
use crate::side::Direction;

fn after(current: Option<Direction>) -> impl Iterator<Item = Direction> {
    let start = current.map_or(0, |side| side as usize + 1);
    Direction::ALL.into_iter().cycle().skip(start).take(6)
}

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

pub fn next_source(
    current: Option<Direction>,
    gives: impl Fn(Direction) -> bool,
) -> Option<Direction> {

    after(current.or(Some(Direction::Down))).find(|&side| gives(side))
}

pub fn keep_source(
    current: Option<Direction>,
    gives: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    match current {
        Some(side) if gives(side) => current,
        _ => next_source(current, gives),
    }
}

pub fn open(pipe: Pipe, facing: Option<Direction>, side: Direction) -> bool {
    match (pipe.family, pipe.material) {
        (Family::Items | Family::Liquids, Material::Iron) => facing == Some(side),
        (Family::Liquids, Material::Wood | Material::Emerald) => facing != Some(side),
        _ => true,
    }
}
