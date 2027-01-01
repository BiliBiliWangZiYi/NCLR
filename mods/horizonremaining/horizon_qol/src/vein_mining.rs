//! Pure Vein Mining enchantment helpers and 3D ore-vein BFS collection.
//!
//! Kept free of host calls so it can be unit tested directly with `cargo test`.

use std::collections::{HashSet, VecDeque};

/// Registry ID of the Vein Mining enchantment.
pub const ENCHANTMENT_ID: &str = "horizon_qol:vein_mining";

/// Maximum Chebyshev search radius from the mined origin ore.
pub const MAX_VEIN_SEARCH_RADIUS: i32 = 24;

/// Maximum ores broken per vein (including origin) for enchantment levels I–V.
pub const LEVEL_BLOCK_LIMITS: [usize; 5] = [8, 16, 32, 48, 64];

/// Hard cap applied when commands or other mods grant Vein Mining above level V.
pub const MAX_OVERLEVELED_BLOCKS: usize = 256;

/// Returns the Vein Mining level carried by `enchantments`, or `0` if absent.
pub fn vein_mining_level(enchantments: &[(String, u32)]) -> u32 {
    enchantments
        .iter()
        .find_map(|(id, level)| (id == ENCHANTMENT_ID).then_some(*level))
        .unwrap_or(0)
}

/// Returns the maximum number of connected ores (including origin) mined at `level`.
pub fn max_ores_for_level(level: u32) -> usize {
    match level {
        0 => 0,
        1..=5 => LEVEL_BLOCK_LIMITS[(level - 1) as usize],
        l => 64usize
            .saturating_add((l as usize - 5).saturating_mul(16))
            .min(MAX_OVERLEVELED_BLOCKS),
    }
}

/// Collects up to `max_blocks` 26-connected matching ore positions around `origin`.
///
/// Unlike tree felling, veins expand in all 3D directions (`dx, dy, dz in -1..=1`).
/// The returned list always begins with `origin`, contains unique positions, is ordered
/// nearest-first by BFS wave, and stays within Chebyshev distance `max_radius`.
pub fn collect_vein_ores<F>(
    origin: [i32; 3],
    max_blocks: usize,
    max_radius: i32,
    mut is_matching_ore: F,
) -> Vec<[i32; 3]>
where
    F: FnMut([i32; 3]) -> bool,
{
    if max_blocks == 0 {
        return Vec::new();
    }

    let mut result = Vec::with_capacity(max_blocks.min(64));
    let mut visited = HashSet::with_capacity(max_blocks.min(64));
    let mut queue = VecDeque::new();

    visited.insert(origin);
    queue.push_back(origin);

    while let Some(pos) = queue.pop_front() {
        result.push(pos);
        if result.len() >= max_blocks {
            break;
        }

        for dy in -1..=1 {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let next = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                    if !within_radius(origin, next, max_radius) || visited.contains(&next) {
                        continue;
                    }
                    visited.insert(next);
                    if is_matching_ore(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    result
}

fn within_radius(origin: [i32; 3], pos: [i32; 3], max_radius: i32) -> bool {
    (pos[0] - origin[0]).abs() <= max_radius
        && (pos[1] - origin[1]).abs() <= max_radius
        && (pos[2] - origin[2]).abs() <= max_radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_levels_to_block_caps() {
        assert_eq!(max_ores_for_level(0), 0);
        assert_eq!(max_ores_for_level(1), 8);
        assert_eq!(max_ores_for_level(2), 16);
        assert_eq!(max_ores_for_level(3), 32);
        assert_eq!(max_ores_for_level(4), 48);
        assert_eq!(max_ores_for_level(5), 64);
        assert_eq!(max_ores_for_level(6), 80);
        assert_eq!(max_ores_for_level(50), MAX_OVERLEVELED_BLOCKS);
    }

    #[test]
    fn finds_vein_mining_enchantment_level() {
        let none = vec![("minecraft:efficiency".to_owned(), 5)];
        assert_eq!(vein_mining_level(&none), 0);

        let present = vec![
            ("minecraft:fortune".to_owned(), 3),
            (ENCHANTMENT_ID.to_owned(), 4),
        ];
        assert_eq!(vein_mining_level(&present), 4);
    }

    #[test]
    fn collects_3d_diagonal_and_downward_ores_with_origin_first() {
        let blocks: HashSet<[i32; 3]> = [
            [0, 10, 0],  // origin
            [1, 9, 1],   // diagonal downward
            [2, 8, 1],   // further downward
            [-1, 11, 0], // diagonal upward
            [0, 10, 4],  // disconnected (gap of >= 2 from all others)
        ]
        .into_iter()
        .collect();

        let collected = collect_vein_ores([0, 10, 0], 16, MAX_VEIN_SEARCH_RADIUS, |p| {
            blocks.contains(&p)
        });
        assert_eq!(collected[0], [0, 10, 0]);
        assert_eq!(collected.len(), 4);
        assert!(collected.contains(&[1, 9, 1]));
        assert!(collected.contains(&[2, 8, 1]));
        assert!(collected.contains(&[-1, 11, 0]));
        assert!(!collected.contains(&[0, 10, 4]));
    }

    #[test]
    fn respects_max_blocks_and_radius_and_has_no_duplicates() {
        let collected = collect_vein_ores([0, 0, 0], 5, 10, |p| p[1] == 0 && p[2] == 0);
        assert_eq!(collected.len(), 5);
        assert_eq!(collected[0], [0, 0, 0]);
        let unique: HashSet<[i32; 3]> = collected.iter().copied().collect();
        assert_eq!(unique.len(), 5);

        let bounded = collect_vein_ores([0, 0, 0], 64, 2, |p| p[1] == 0 && p[2] == 0);
        assert_eq!(bounded.len(), 5); // x = -2..=2
        assert!(bounded.iter().all(|p| p[0].abs() <= 2));
    }

    #[test]
    fn zero_max_blocks_returns_empty() {
        assert!(collect_vein_ores([0, 0, 0], 0, 8, |_| true).is_empty());
    }
}
