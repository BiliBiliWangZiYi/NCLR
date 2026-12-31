//! Per-side configuration packed in an int: six relative sides, three bits
//! each (18 bits). Side order is Mekanism's `RelativeSide`, which most tech
//! mods share: 0 bottom, 1 top, 2 front, 3 back, 4 left, 5 right.
//!
//! Modes 0..=7 are the mod's own; the kit names the common ones.

use mod_api::Direction;

pub(crate) const NONE: i32 = 0;
pub(crate) const INPUT: i32 = 1;
pub(crate) const OUTPUT: i32 = 2;
pub(crate) const INPUT_OUTPUT: i32 = 3;

/// Every side set to `mode`.
pub(crate) const fn all(mode: i32) -> i32 {
    mode | (mode << 3) | (mode << 6) | (mode << 9) | (mode << 12) | (mode << 15)
}

/// `cfg` with one side (`face`) set to `mode`.
pub(crate) const fn with_mode(cfg: i32, face: usize, mode: i32) -> i32 {
    (cfg & !(7 << (face * 3))) | ((mode & 7) << (face * 3))
}

pub(crate) const fn mode(cfg: i32, face: usize) -> i32 {
    (cfg >> (face * 3)) & 7
}

pub(crate) const fn can_input(mode: i32) -> bool {
    matches!(mode, INPUT | INPUT_OUTPUT)
}

pub(crate) const fn can_output(mode: i32) -> bool {
    matches!(mode, OUTPUT | INPUT_OUTPUT)
}

/// A saved config, `default` when absent.
pub(crate) fn read(saved: &mod_api::Tag, key: &str, default: i32) -> i32 {
    match saved.get(key) {
        Some(mod_api::Tag::Int(v)) => *v & 0x3FFFF,
        _ => default,
    }
}

/// The mode after `current` among `allowed`, or before it when `back`
/// (`SideDataButton`'s left and right click), wrapping around.
pub(crate) fn cycle(current: i32, allowed: &[i32], back: bool) -> i32 {
    let Some(at) = allowed.iter().position(|m| *m == current) else {
        return allowed.first().copied().unwrap_or(NONE);
    };
    let n = allowed.len();
    allowed[if back { (at + n - 1) % n } else { (at + 1) % n }]
}

/// An 18-bit config in two 15-bit-safe data slots (12 + 6 bits).
pub(crate) const fn to_slots(cfg: i32) -> (i32, i32) {
    (cfg & 0xFFF, (cfg >> 12) & 0x3F)
}

pub(crate) fn from_slots(data: &[i32], first: usize) -> i32 {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    (d(first) & 0xFFF) | ((d(first + 1) & 0x3F) << 12)
}

/// The world direction of relative side `face` on a block facing `facing`
/// (a blockstate `facing` value). Left and right are as seen by a player
/// looking at the front (`RelativeSide.LEFT` is `facing.getClockWise()`); a
/// block facing up or down follows `RelativeSide.getDirection`.
pub(crate) fn relative_face_to_direction(facing: &str, face: usize) -> Direction {
    if facing == "up" || facing == "down" {
        let up = facing == "up";
        return match face {
            0 => if up { Direction::North } else { Direction::South },
            1 => if up { Direction::South } else { Direction::North },
            2 => if up { Direction::Up } else { Direction::Down },
            3 => if up { Direction::Down } else { Direction::Up },
            4 => Direction::East,
            _ => Direction::West,
        };
    }
    let front = match facing {
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        _ => Direction::North,
    };
    let clockwise = |d: Direction| match d {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        _ => Direction::North,
    };
    match face {
        0 => Direction::Down,
        1 => Direction::Up,
        2 => front,
        3 => front.opposite(),
        4 => clockwise(front),
        _ => clockwise(front).opposite(),
    }
}

/// The relative side `dir` is on a block facing `facing`.
pub(crate) fn face_of(facing: &str, dir: Direction) -> Option<usize> {
    (0..6).find(|&face| relative_face_to_direction(facing, face) == dir)
}

/// Portuguese names of the relative sides, in order.
pub(crate) const FACE_NAMES_PT: [&str; 6] = ["Baixo", "Cima", "Frente", "Trás", "Esquerda", "Direita"];
