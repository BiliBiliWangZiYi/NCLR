// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Directions: a computer's own sides, and the ways of the world.

use super::*;

pub(super) fn to_facing(d: Direction) -> Facing {
    match d {
        Direction::North => Facing::North,
        Direction::East => Facing::East,
        Direction::West => Facing::West,
        _ => Facing::South,
    }
}

/// The way a turtle faces when a player places it: away from them, as in CC. Its block, like a
/// computer's, faces the player.
pub(super) fn placed_facing(block_front: Direction) -> Facing {
    let toward_player = to_facing(block_front);
    toward_player.left().left()
}

pub(crate) fn to_direction(f: Facing) -> Direction {
    match f {
        Facing::North => Direction::North,
        Facing::East => Direction::East,
        Facing::West => Direction::West,
        Facing::South => Direction::South,
    }
}

pub const DIRS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

pub(super) fn dir_index(d: Direction) -> usize {
    DIRS.iter().position(|&x| x == d).unwrap_or(0)
}

pub(super) fn offset(pos: [i32; 3], d: Direction) -> [i32; 3] {
    let [x, y, z] = pos;
    match d {
        Direction::Down => [x, y - 1, z],
        Direction::Up => [x, y + 1, z],
        Direction::North => [x, y, z - 1],
        Direction::South => [x, y, z + 1],
        Direction::West => [x - 1, y, z],
        Direction::East => [x + 1, y, z],
    }
}

pub(super) fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

/// The world direction of a CC side, for a computer whose front faces `front`. Left and right are the
/// computer's own, as if you stood behind it looking out of its screen.
pub(super) fn side_dir(side: &str, front: Direction) -> Option<Direction> {
    let left_of = |d: Direction| match d {
        Direction::North => Direction::West,
        Direction::West => Direction::South,
        Direction::South => Direction::East,
        Direction::East => Direction::North,
        other => other,
    };
    Some(match side {
        "top" => Direction::Up,
        "bottom" => Direction::Down,
        "front" => front,
        "back" => opposite(front),
        "left" => left_of(front),
        "right" => opposite(left_of(front)),
        _ => return None,
    })
}

pub(super) fn facing(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Direction {
    let state = level
        .block_state(host, pos)
        .and_then(|s| host.block_state_string(s))
        .unwrap_or_default();
    match state.split("facing=").nth(1).and_then(|r| r.split([',', ']']).next()) {
        Some("north") => Direction::North,
        Some("east") => Direction::East,
        Some("west") => Direction::West,
        _ => Direction::South,
    }
}
