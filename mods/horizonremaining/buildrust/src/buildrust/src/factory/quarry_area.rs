//! The box the quarry works in (`TileQuarry.setBoundaries`, `initializeBluePrintBuilder`): the default one behind it, or one from two
//! land-mark corners, and the order its frame blocks are placed in. Pure geometry; the glue asks it, nothing here touches a world.

use rekkit_core::grid::BlockPos;
use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

/// The default box's far corner, as offsets from the quarry (`DefaultAreaProvider(l, m, n, l + 10, m + 4, n + 10)`): 11 by 5 by 11.
const DEFAULT_SPAN: [i32; 3] = [10, 4, 10];
/// The least a land-mark box may be across (`xSize < 3 || zSize < 3`).
const MIN_SPAN: i32 = 3;
/// The least a box may be high; a shorter one is raised to this (`ySize < 5`).
const MIN_HEIGHT: i32 = 5;

/// A box of blocks, both corners inclusive (`Box`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub min: BlockPos,
    pub max: BlockPos,
}

impl Area {
    /// The default box behind a quarry facing `facing` (`setBoundaries`, the `useDefault` switch): it lies opposite the facing.
    pub fn default_behind(quarry: BlockPos, facing: Direction) -> Self {
        let BlockPos(l, m, n) = quarry;
        let (x, z) = match facing.opposite() {
            // xMin = l + 1, zMin = n - 4 - 1
            Direction::East => (l + 1, n - 5),
            // xMin = l - 9 - 2, zMin = n - 4 - 1
            Direction::West => (l - 11, n - 5),
            // xMin = l - 4 - 1, zMin = n + 1
            Direction::South => (l - 5, n + 1),
            // The original's default branch: xMin = l - 4 - 1, zMin = n - 9 - 2.
            _ => (l - 5, n - 11),
        };
        Self {
            min: BlockPos::new(x, m, z),
            max: BlockPos::new(
                x + DEFAULT_SPAN[0],
                m + DEFAULT_SPAN[1],
                z + DEFAULT_SPAN[2],
            ),
        }
    }

    /// The box between two land-mark corners, or `None` when the original falls back to the default (`setBoundaries`):
    /// under 3 across, or `xSize * zSize >> 8` at or above the chunk ticket's depth. `chunk_depth` is `getMaxChunkListDepth`.
    pub fn from_marks(a: BlockPos, b: BlockPos, chunk_depth: i32) -> Option<Self> {
        let min = BlockPos::new(a.0.min(b.0), a.1.min(b.1), a.2.min(b.2));
        let max = BlockPos::new(a.0.max(b.0), a.1.max(b.1), a.2.max(b.2));
        let (sx, sy, sz) = Self { min, max }.size();
        if sx < MIN_SPAN
            || sz < MIN_SPAN
            || (i64::from(sx) * i64::from(sz)) >> 8 >= i64::from(chunk_depth)
        {
            return None;
        }
        // A short box is raised to the minimum height from its floor (`box.yMax = yMin + ySize - 1`).
        let top = min.1 + sy.max(MIN_HEIGHT) - 1;
        Some(Self {
            min,
            max: BlockPos::new(max.0, top, max.2),
        })
    }

    /// The width, height and depth in blocks.
    pub fn size(&self) -> (i32, i32, i32) {
        (
            self.max.0 - self.min.0 + 1,
            self.max.1 - self.min.1 + 1,
            self.max.2 - self.min.2 + 1,
        )
    }

    /// Every block in the box, top layer first: the order the area is cleared in (`BptBuilderBlueprint`'s clear list).
    /// Like the frame, it sits at the quarry's height `origin_y`, not the box floor.
    pub fn cells(&self, origin_y: i32) -> Vec<BlockPos> {
        let top = origin_y + self.size().1;
        (origin_y..top).rev().flat_map(|y| self.layer(y)).collect()
    }

    /// The frame's blocks in the order they are placed (`initializeBluePrintBuilder`, then `BptBuilderBlueprint`'s build lists):
    /// layer by layer from the bottom, a rim on the first and the last, the four corner posts between.
    pub fn frame(&self, origin_y: i32) -> Vec<BlockPos> {
        let last = origin_y + self.size().1 - 1;
        (origin_y..=last)
            .flat_map(|y| self.layer(y))
            .filter(|at| {
                let x = at.0 == self.min.0 || at.0 == self.max.0;
                let z = at.2 == self.min.2 || at.2 == self.max.2;
                x && z || (x || z) && (at.1 == origin_y || at.1 == last)
            })
            .collect()
    }

    fn layer(&self, y: i32) -> impl Iterator<Item = BlockPos> {
        let (min, max) = (self.min, self.max);
        (min.0..=max.0).flat_map(move |x| (min.2..=max.2).map(move |z| BlockPos::new(x, y, z)))
    }
}
