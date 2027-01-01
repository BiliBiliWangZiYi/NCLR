//! Slice 4: the pneumatic wrench's pure rules.
//!
//! `runtime.rs` is slice 1's file and `tubes.rs` slice 2's; each slice's pure part is its own
//! small, tested module. No game types: the glue maps `mod_api::Direction` to [`Side`] here
//! and back.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `AbstractPneumaticCraftBlock.onWrenched` and `PneumaticWrenchItem.onItemUseFirst`, read
//! 2026-12-16):
//!
//! * a plain right-click with the wrench **rotates** a rotatable block: the facing turns one
//!   quarter clockwise around the clicked face's axis, and a click on the facing's own axis
//!   changes nothing;
//! * a block that may only face horizontally (the flux compressor) is rotated as if the
//!   clicked face were `up`, i.e. always around Y;
//! * a sneak right-click **dismantles** the block (drops it, then removes it) instead of
//!   rotating it.
//!
//! "Clockwise around an axis" is the quarter turn seen from the axis's positive side: the
//! cross product `facing × axis`. The Y case is the one Minecraft's own
//! `Rotation.CLOCKWISE_90` fixes (`north -> east`), and the same geometric rule extends to
//! X and Z, which vanilla never rotates.

use crate::tubes::Side;

/// The side's unit vector, in the game's axes (east = +X, up = +Y, south = +Z).
#[must_use]
pub const fn normal(side: Side) -> [i32; 3] {
    match side {
        Side::Down => [0, -1, 0],
        Side::Up => [0, 1, 0],
        Side::North => [0, 0, -1],
        Side::South => [0, 0, 1],
        Side::West => [-1, 0, 0],
        Side::East => [1, 0, 0],
    }
}

/// The side a unit vector names, if any.
#[must_use]
pub fn side_of(vector: [i32; 3]) -> Option<Side> {
    Side::ALL.into_iter().find(|side| normal(*side) == vector)
}

/// Whether two sides lie on the same axis (`Direction.getAxis` equality).
#[must_use]
pub fn on_same_axis(a: Side, b: Side) -> bool {
    (0..3).any(|axis| normal(a)[axis] != 0 && normal(b)[axis] != 0)
}

/// The side's axis, as its positive direction (X east, Y up, Z south).
#[must_use]
pub fn axis_of(side: Side) -> Side {
    let [x, y, z] = normal(side);
    if x != 0 {
        Side::East
    } else if y != 0 {
        Side::Up
    } else {
        debug_assert!(z != 0);
        Side::South
    }
}

/// One quarter turn of `facing` clockwise around `axis`'s axis, seen from the axis's
/// positive side (the cross product with [`axis_of`]). `Direction.getClockWise` takes the
/// axis alone, so clicking the north or the south face of a block turns the same way. A
/// facing on the axis itself stays put.
#[must_use]
pub fn clockwise(facing: Side, axis: Side) -> Side {
    let [fx, fy, fz] = normal(facing);
    let [ax, ay, az] = normal(axis_of(axis));
    let turned = [fy * az - fz * ay, fz * ax - fx * az, fx * ay - fy * ax];
    side_of(turned).unwrap_or(facing)
}

/// Upstream's rotate branch: the clicked face turns the facing, forced to `up` for a block
/// that may only face horizontally (`canRotateToTopOrBottom`).
#[must_use]
pub fn rotated(facing: Side, clicked: Side, vertical_ok: bool) -> Side {
    let clicked = if vertical_ok { clicked } else { Side::Up };
    if on_same_axis(facing, clicked) {
        facing
    } else {
        clockwise(facing, clicked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clockwise_is_the_quarter_turn_seen_from_the_positive_axis() {
        // The Y case is Minecraft's own Rotation.CLOCKWISE_90: north -> east -> south -> west.
        assert_eq!(clockwise(Side::North, Side::Up), Side::East);
        assert_eq!(clockwise(Side::East, Side::Up), Side::South);
        assert_eq!(clockwise(Side::South, Side::Up), Side::West);
        assert_eq!(clockwise(Side::West, Side::Up), Side::North);
        // X, by the same geometric rule: up -> north -> down -> south.
        assert_eq!(clockwise(Side::Up, Side::East), Side::North);
        assert_eq!(clockwise(Side::North, Side::East), Side::Down);
        // Z: up -> east -> down -> west.
        assert_eq!(clockwise(Side::Up, Side::South), Side::East);
        assert_eq!(clockwise(Side::East, Side::South), Side::Down);
        // A facing on the axis does not move (the cross product is zero).
        assert_eq!(clockwise(Side::Up, Side::Up), Side::Up);
        // `Direction.getClockWise` takes the axis alone: either face of an axis gives the
        // same turn.
        assert_eq!(
            clockwise(Side::East, Side::North),
            clockwise(Side::East, Side::South)
        );
        assert_eq!(clockwise(Side::East, Side::North), Side::Down);
        assert_eq!(
            clockwise(Side::Up, Side::West),
            clockwise(Side::Up, Side::East)
        );
    }

    #[test]
    fn the_compressor_turns_around_y_from_any_clicked_face() {
        // Horizontal-only: the click is forced to `up`, so every face gives the same step.
        assert_eq!(rotated(Side::East, Side::Up, false), Side::South);
        assert_eq!(rotated(Side::East, Side::North, false), Side::South);
        assert_eq!(rotated(Side::South, Side::Down, false), Side::West);
        assert_eq!(rotated(Side::West, Side::East, false), Side::North);
        assert_eq!(rotated(Side::North, Side::West, false), Side::East);
    }

    #[test]
    fn the_dynamo_turns_around_the_clicked_faces_axis() {
        // Six-way: the clicked face's axis turns the coil.
        assert_eq!(rotated(Side::East, Side::Up, true), Side::South);
        assert_eq!(rotated(Side::East, Side::North, true), Side::Down);
        // Clicking the face the coil already points along changes nothing (upstream's axis test).
        assert_eq!(rotated(Side::East, Side::East, true), Side::East);
        assert_eq!(rotated(Side::Up, Side::Down, true), Side::Up);
        // Four clicks around Y come back to where they started.
        let mut facing = Side::East;
        for _ in 0..4 {
            facing = rotated(facing, Side::Up, true);
        }
        assert_eq!(facing, Side::East);
    }
}
