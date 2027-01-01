//! What the obsidian pipe picks up (`PipeItemsObsidian`): dropped items and arrows up to four blocks
//! from its one open side, and items out of a chest minecart right in front of it.

use super::items::NORMAL_SPEED;
use crate::power::Power;
use rekkit_core::side::Direction;

/// `doWork` tries distance 1 to 4, nearest first.
pub const REACH: i32 = 4;
/// What a try that found nothing costs, and an item out of a minecart.
pub const IDLE_MJ: f32 = 1.0;
/// It leaves alone the last items it dropped itself.
pub const REMEMBERED: usize = 32;

/// `getOpenOrientation`: across from the only side it is joined on (`joined`, a bit a side).
pub fn mouth(joined: u8) -> Option<Direction> {
    let mut sides = Direction::ALL
        .into_iter()
        .filter(|side| joined & side.bit() != 0);
    let only = sides.next()?;
    sides.next().is_none().then(|| only.opposite())
}

/// `getSuckingBox`: the two corners, from the pipe's own corner, of the slice `distance` blocks out.
pub fn area(mouth: Direction, distance: i32) -> ([i32; 3], [i32; 3]) {
    let out = mouth.offset();
    let near = out.map(|along| if along > 0 { distance } else { -distance });
    let far = out.map(|along| match along {
        0 => distance + 1,
        1 => distance + 1,
        _ => 1 - distance,
    });
    (near, far)
}

/// `canSuck`: whether it has the MJ to pull from `distance`.
pub fn can(power: &Power, distance: i32) -> bool {
    power.would_spend(1.0, distance as f32) >= distance as f32
}

/// `pullItemIntoPipe`: how many of `count` items it takes, `distance` MJ each. Touching items are free.
pub fn take(power: &mut Power, count: u32, distance: i32) -> u32 {
    if distance == 0 {
        return count;
    }
    let distance = distance as f32;
    let used = power.spend(distance, count as f32 * distance);
    ((used / distance) as u32).min(count)
}

/// How fast an item that moved at `motion` goes on in the pipe.
pub fn speed(motion: [f64; 3]) -> f32 {
    let speed = motion.iter().map(|along| along * along).sum::<f64>().sqrt();
    ((speed / 2.0 - 0.05) as f32).max(NORMAL_SPEED)
}
