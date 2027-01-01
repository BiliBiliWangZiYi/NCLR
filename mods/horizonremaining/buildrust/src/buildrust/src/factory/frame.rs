//! The frame (`BlockFrame`): a decaying frame that a random tick may remove, and its collision box.

use rekkit_core::side::Direction;

/// The meta a frame decays from (`BlockFrame.b`, `meta == 1`).
pub const DECAYING: u8 = 1;
/// The range of the random call the glue makes (`random.nextInt(10)`, rolls 0 to 9).
pub const ROLLS: u32 = 10;

/// Whether a random tick removes the frame (`BlockFrame.b`, server side only): the meta must be `DECAYING` and `roll` (the glue's `random.nextInt(10)`) must be above 5, so 4 in 10. The frame is set to air with no drop, so a decay hands over nothing.
pub fn decays(meta: u8, roll: u32) -> bool {
    meta == DECAYING && roll > 5
}

/// The collision box of a frame (`BlockFrame.e`), as [min x, min y, min z, max x, max y, max z]: a 0.25 core that reaches the block edge on each side where `linked` says a frame or a pipe is (`Utils.checkLegacyPipesConnections`).
pub fn bounds(linked: impl Fn(Direction) -> bool) -> [f64; 6] {
    let min = |side: Direction| if linked(side) { 0.0 } else { 0.25 };
    let max = |side: Direction| if linked(side) { 1.0 } else { 0.75 };
    [
        min(Direction::West),
        min(Direction::Down),
        min(Direction::North),
        max(Direction::East),
        max(Direction::Up),
        max(Direction::South),
    ]
}
