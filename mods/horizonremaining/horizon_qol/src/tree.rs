//! Pure tree-felling definitions, canopy detection, and BFS log collection.
//!
//! Kept free of host calls so it is easy to read and unit test directly with `cargo test`.

use std::collections::{HashSet, VecDeque};

use crate::settings::SneakMode;

/// Maximum horizontal Chebyshev distance from the chopped base log.
pub const MAX_HORIZ_RADIUS: i32 = 12;

/// Maximum upward distance above the chopped base log.
pub const MAX_HEIGHT: i32 = 48;

/// Vanilla tree wood and Nether fungus families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreeKind {
    Oak,
    Spruce,
    Birch,
    Jungle,
    Acacia,
    DarkOak,
    Mangrove,
    Cherry,
    PaleOak,
    Crimson,
    Warped,
}

/// Maps a block registry ID to its [`TreeKind`] if it is a tree log or Nether stem.
pub fn tree_kind_for_block(block_id: &str) -> Option<TreeKind> {
    match block_id {
        "minecraft:oak_log" => Some(TreeKind::Oak),
        "minecraft:spruce_log" => Some(TreeKind::Spruce),
        "minecraft:birch_log" => Some(TreeKind::Birch),
        "minecraft:jungle_log" => Some(TreeKind::Jungle),
        "minecraft:acacia_log" => Some(TreeKind::Acacia),
        "minecraft:dark_oak_log" => Some(TreeKind::DarkOak),
        "minecraft:mangrove_log" => Some(TreeKind::Mangrove),
        "minecraft:cherry_log" => Some(TreeKind::Cherry),
        "minecraft:pale_oak_log" => Some(TreeKind::PaleOak),
        "minecraft:crimson_stem" => Some(TreeKind::Crimson),
        "minecraft:warped_stem" => Some(TreeKind::Warped),
        _ => None,
    }
}

/// Returns `true` if `block_id` is a natural canopy block for `kind`.
pub fn is_natural_canopy_block(block_id: &str, kind: TreeKind) -> bool {
    match kind {
        TreeKind::Oak => matches!(
            block_id,
            "minecraft:oak_leaves"
                | "minecraft:azalea_leaves"
                | "minecraft:flowering_azalea_leaves"
        ),
        TreeKind::Spruce => block_id == "minecraft:spruce_leaves",
        TreeKind::Birch => block_id == "minecraft:birch_leaves",
        TreeKind::Jungle => block_id == "minecraft:jungle_leaves",
        TreeKind::Acacia => block_id == "minecraft:acacia_leaves",
        TreeKind::DarkOak => block_id == "minecraft:dark_oak_leaves",
        TreeKind::Mangrove => block_id == "minecraft:mangrove_leaves",
        TreeKind::Cherry => block_id == "minecraft:cherry_leaves",
        TreeKind::PaleOak => block_id == "minecraft:pale_oak_leaves",
        TreeKind::Crimson => block_id == "minecraft:nether_wart_block",
        TreeKind::Warped => block_id == "minecraft:warped_wart_block",
    }
}

/// Returns `true` for leaf blocks that can undergo fast leaf decay.
pub fn is_leaf_block(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:oak_leaves"
            | "minecraft:spruce_leaves"
            | "minecraft:birch_leaves"
            | "minecraft:jungle_leaves"
            | "minecraft:acacia_leaves"
            | "minecraft:dark_oak_leaves"
            | "minecraft:mangrove_leaves"
            | "minecraft:cherry_leaves"
            | "minecraft:pale_oak_leaves"
            | "minecraft:azalea_leaves"
            | "minecraft:flowering_azalea_leaves"
    )
}

/// Returns `true` if `item_id` is an axe item.
pub fn is_axe_item_id(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:wooden_axe"
            | "minecraft:stone_axe"
            | "minecraft:copper_axe"
            | "minecraft:iron_axe"
            | "minecraft:golden_axe"
            | "minecraft:diamond_axe"
            | "minecraft:netherite_axe"
    ) || item_id.ends_with("_axe")
}

/// Decides whether tree felling should trigger for the player's sneak state and mode.
pub fn should_fell(sneaking: bool, mode: SneakMode) -> bool {
    match mode {
        SneakMode::Invert => !sneaking,
        SneakMode::Require => sneaking,
        SneakMode::Always => true,
    }
}

/// Collects up to `max_logs` 26-connected log positions at or above `origin[1]`.
///
/// Restricting `next[1] >= origin[1]` ensures felling never mines downward into buried
/// trunks, tree roots beneath the cut point, or wooden floors under a pillar.
/// The returned list always begins with `origin` and contains each position at most once.
pub fn collect_tree_logs<F>(
    origin: [i32; 3],
    max_logs: usize,
    max_horiz_radius: i32,
    max_height: i32,
    mut is_same_log: F,
) -> Vec<[i32; 3]>
where
    F: FnMut([i32; 3]) -> bool,
{
    if max_logs == 0 {
        return Vec::new();
    }

    let mut result = Vec::with_capacity(max_logs.min(64));
    let mut visited = HashSet::with_capacity(max_logs.min(64));
    let mut queue = VecDeque::new();

    visited.insert(origin);
    queue.push_back(origin);

    while let Some(pos) = queue.pop_front() {
        result.push(pos);
        if result.len() >= max_logs {
            break;
        }

        for dy in 0..=1 {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let next = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                    if !within_bounds(origin, next, max_horiz_radius, max_height)
                        || visited.contains(&next)
                    {
                        continue;
                    }
                    visited.insert(next);
                    if is_same_log(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    result
}

/// Checks whether at least one natural canopy block exists within Chebyshev distance 2
/// of any collected log (scanning upper logs first to match trees immediately).
pub fn has_natural_canopy<F>(logs: &[[i32; 3]], mut is_canopy: F) -> bool
where
    F: FnMut([i32; 3]) -> bool,
{
    let mut checked = HashSet::new();
    for log in logs.iter().rev() {
        for dy in -2..=2 {
            for dx in -2..=2 {
                for dz in -2..=2 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let pos = [log[0] + dx, log[1] + dy, log[2] + dz];
                    if checked.insert(pos) && is_canopy(pos) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn within_bounds(origin: [i32; 3], pos: [i32; 3], max_horiz_radius: i32, max_height: i32) -> bool {
    let dy = pos[1] - origin[1];
    dy >= 0
        && dy <= max_height
        && (pos[0] - origin[0]).abs() <= max_horiz_radius
        && (pos[2] - origin[2]).abs() <= max_horiz_radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_logs_and_nether_stems() {
        assert_eq!(
            tree_kind_for_block("minecraft:oak_log"),
            Some(TreeKind::Oak)
        );
        assert_eq!(
            tree_kind_for_block("minecraft:pale_oak_log"),
            Some(TreeKind::PaleOak)
        );
        assert_eq!(
            tree_kind_for_block("minecraft:crimson_stem"),
            Some(TreeKind::Crimson)
        );
        assert_eq!(
            tree_kind_for_block("minecraft:warped_stem"),
            Some(TreeKind::Warped)
        );
        assert_eq!(tree_kind_for_block("minecraft:oak_planks"), None);
    }

    #[test]
    fn checks_natural_canopy_blocks() {
        assert!(is_natural_canopy_block(
            "minecraft:oak_leaves",
            TreeKind::Oak
        ));
        assert!(is_natural_canopy_block(
            "minecraft:flowering_azalea_leaves",
            TreeKind::Oak
        ));
        assert!(!is_natural_canopy_block(
            "minecraft:birch_leaves",
            TreeKind::Oak
        ));
        assert!(is_natural_canopy_block(
            "minecraft:nether_wart_block",
            TreeKind::Crimson
        ));
        assert!(is_natural_canopy_block(
            "minecraft:warped_wart_block",
            TreeKind::Warped
        ));
    }

    #[test]
    fn sneak_mode_matrix() {
        assert!(should_fell(false, SneakMode::Invert));
        assert!(!should_fell(true, SneakMode::Invert));
        assert!(!should_fell(false, SneakMode::Require));
        assert!(should_fell(true, SneakMode::Require));
        assert!(should_fell(false, SneakMode::Always));
        assert!(should_fell(true, SneakMode::Always));
    }

    #[test]
    fn collects_1x1_and_2x2_and_branching_trees() {
        let mut blocks = HashSet::new();
        // 2x2 trunk from y=64..68
        for y in 64..=68 {
            blocks.insert([0, y, 0]);
            blocks.insert([1, y, 0]);
            blocks.insert([0, y, 1]);
            blocks.insert([1, y, 1]);
        }
        // Diagonal branch
        blocks.insert([2, 69, 2]);
        blocks.insert([3, 70, 2]);

        let logs = collect_tree_logs([0, 64, 0], 64, MAX_HORIZ_RADIUS, MAX_HEIGHT, |p| {
            blocks.contains(&p)
        });
        assert_eq!(logs[0], [0, 64, 0]);
        assert_eq!(logs.len(), blocks.len());
    }

    #[test]
    fn never_collects_below_origin_y() {
        let blocks: HashSet<[i32; 3]> = (60..=66).map(|y| [0, y, 0]).collect();
        let logs = collect_tree_logs([0, 64, 0], 64, MAX_HORIZ_RADIUS, MAX_HEIGHT, |p| {
            blocks.contains(&p)
        });
        assert_eq!(logs, vec![[0, 64, 0], [0, 65, 0], [0, 66, 0]]);
    }

    #[test]
    fn respects_max_logs_and_bounds() {
        let logs = collect_tree_logs([0, 64, 0], 5, 2, 3, |p| p[0] == 0 && p[2] == 0);
        assert_eq!(logs.len(), 4); // y=64, 65, 66, 67

        let horiz = collect_tree_logs([0, 64, 0], 64, 2, 3, |p| p[1] == 64 && p[2] == 0);
        assert_eq!(horiz.len(), 5); // x=-2..=2
        assert!(horiz.iter().all(|p| p[0].abs() <= 2));
    }

    #[test]
    fn distinguishes_tree_from_log_cabin() {
        let logs = vec![[0, 64, 0], [0, 65, 0], [0, 66, 0]];
        assert!(!has_natural_canopy(&logs, |_| false));

        let leaves: HashSet<[i32; 3]> = [[1, 66, 0]].into_iter().collect();
        assert!(has_natural_canopy(&logs, |p| leaves.contains(&p)));
    }

    #[test]
    fn identifies_axes() {
        assert!(is_axe_item_id("minecraft:wooden_axe"));
        assert!(is_axe_item_id("minecraft:copper_axe"));
        assert!(is_axe_item_id("minecraft:netherite_axe"));
        assert!(is_axe_item_id("othermod:emerald_axe"));
        assert!(!is_axe_item_id("minecraft:iron_pickaxe"));
        assert!(!is_axe_item_id("minecraft:oak_log"));
    }
}
