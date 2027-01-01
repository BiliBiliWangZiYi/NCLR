// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The power computers give out, for the blocks around them to read, and what reaches them.

use super::*;

// Redstone ---------------------------------------------------------------------------------------

/// Every computer's redstone outputs, by level and position, indexed by [`dir_index`]. Kept apart
/// from [`SERVER`] so a neighbour reading our signal while we update it never waits on that lock.
/// Keyed by level and position (`minecraft:overworld`, pos).
pub(super) static OUTPUTS: Mutex<Option<HashMap<(&'static str, [i32; 3]), [u8; 6]>>> = Mutex::new(None);

/// The power a computer gives on its `face` side: Horizon's `block_signal` names our own side, the one
/// touching the block that reads it (not vanilla's direction from the reader toward us).
pub fn output_signal(dimension: &'static str, pos: [i32; 3], face: Direction) -> i32 {
    let outputs = OUTPUTS.lock().unwrap();
    let side = dir_index(face);
    outputs
        .as_ref()
        .and_then(|o| o.get(&(dimension, pos)))
        .map_or(0, |o| i32::from(o[side]))
}

pub(super) fn set_outputs(dimension: &'static str, pos: [i32; 3], new: [u8; 6]) -> bool {
    let mut outputs = OUTPUTS.lock().unwrap();
    let map = outputs.get_or_insert_with(HashMap::new);
    let old = map.get(&(dimension, pos)).copied().unwrap_or([0; 6]);
    if new == [0; 6] {
        map.remove(&(dimension, pos));
    } else {
        map.insert((dimension, pos), new);
    }
    old != new
}

pub(super) fn read_inputs(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> [u8; 6] {
    let mut inputs = [0u8; 6];
    for (i, &d) in DIRS.iter().enumerate() {
        inputs[i] = level.signal(host, offset(pos, d), d).unwrap_or(0).clamp(0, 15) as u8;
    }
    inputs
}
