//! Energy pushed out of a block (`TileComponentEjector.energy` and the
//! generators' emitters): a budget split evenly between the neighbours on the
//! given sides that take FE through Horizon's `ENERGY` capability.

use mod_api::{Direction, ENERGY, HostTransaction, LevelRef, ServerHost};

/// Sends up to `budget` FE from `pos` out of `sides`, split evenly between
/// the neighbours that accept it (a second pass gives the rest to whoever
/// still takes it). Returns what went; the caller takes it from its buffer.
pub(crate) fn push_split(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sides: impl IntoIterator<Item = Direction>,
    budget: i32,
) -> i32 {
    if budget <= 0 {
        return 0;
    }
    let mut targets = Vec::new();
    for dir in sides {
        let [dx, dy, dz] = dir.normal();
        let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(target) = level.capability(host, &ENERGY, at, Some(dir.opposite())) {
            targets.push(target);
        }
    }
    let mut left = budget;
    let mut sent = 0;
    for pass in 0..2 {
        let count = targets.len() as i32;
        for (i, target) in targets.iter().enumerate() {
            if left <= 0 {
                break;
            }
            let share = if pass == 0 { (left / (count - i as i32).max(1)).max(1) } else { left };
            let went = host
                .transaction(|host, tx| Ok::<u32, ()>(target.insert(host, tx, share as u32)))
                .unwrap_or(0) as i32;
            left -= went;
            sent += went;
        }
    }
    sent
}
