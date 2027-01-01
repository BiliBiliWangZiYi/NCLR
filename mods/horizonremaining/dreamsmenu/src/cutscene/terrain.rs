// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What the cutscenes' camera has to know of the world round the player.
use super::cine::V3;
use mod_api::{ClientHost, ClipBlock, ClipFluid, Heightmap, LevelRef};

/// The world as the camera's planner sees it.
pub trait Terrain {
    /// Whether a block there can't be walked into, or burns.
    fn solid(&self, at: V3) -> bool;
    /// Whether anything is seen there.
    fn occupied(&self, at: V3) -> bool;
    /// How far a ray gets, by the blocks' collision or else by their outlines.
    fn reach(&self, from: V3, to: V3, outlines: bool) -> Option<f64>;
    /// The height of the ground.
    fn surface(&self, x: f64, z: f64) -> f64;
    /// The block on top of the ground.
    fn top(&self, x: f64, z: f64) -> String;

    /// The place to stand next to `around`'s height.
    fn floor(&self, x: f64, z: f64, around: f64) -> Option<f64> {
        let base = around.floor();
        (0..=6)
            .map(|i| base + f64::from(if i % 2 == 0 { -(i / 2) } else { (i + 1) / 2 }))
            .find(|&y| !self.solid(V3::new(x, y, z)) && !self.solid(V3::new(x, y + 1.0, z)) && self.solid(V3::new(x, y - 1.0, z)))
    }

    fn free(&self, at: V3) -> bool {
        [0.0, -0.15, 0.2].iter().all(|&by| !self.occupied(at.up(by)))
    }

    fn clear(&self, from: V3, to: V3) -> bool {
        self.reach(from, to, false).is_none()
    }

    fn see(&self, from: V3, to: V3) -> bool {
        self.reach(from, to, true).is_none()
    }

    /// How far it is open along `way`, up to `most`.
    fn open(&self, from: V3, way: V3, most: f64) -> f64 {
        (1..=(most * 2.0) as u32)
            .map(|i| f64::from(i) * 0.5)
            .find(|&d| self.occupied(from + way * d))
            .map_or(most, |d| d - 0.5)
    }
}

pub struct World<'a> {
    pub host: &'a dyn ClientHost,
    pub level: LevelRef,
    /// The ground's height where it isn't known.
    pub fallback: f64,
}

impl World<'_> {
    pub fn block(&self, pos: [i32; 3]) -> String {
        self.level.block(self.host, pos).map_or_else(|| "minecraft:air".to_owned(), |block| block.id(self.host))
    }
}

impl World<'_> {
    /// Whether someone whose feet are there has ground under them. The game tells it of the
    /// player on the server only.
    pub fn stands(&self, feet: V3) -> bool {
        const HALF: f64 = 0.29;
        let corners = [(0.0, 0.0), (HALF, HALF), (HALF, -HALF), (-HALF, HALF), (-HALF, -HALF)];
        corners.into_iter().any(|(x, z)| {
            let at = feet + V3::new(x, 0.05, z);
            self.reach(at, at.up(-0.15), false).is_some()
        })
    }
}

/// Blocks with nothing to see or touch.
fn nothing(block: &str) -> bool {
    let name = block.strip_prefix("minecraft:").unwrap_or(block);
    matches!(name, "air" | "cave_air" | "void_air" | "water" | "bubble_column" | "light" | "structure_void")
}

impl Terrain for World<'_> {
    fn solid(&self, at: V3) -> bool {
        let block = self.block(at.block());
        !nothing(&block) && (block == "minecraft:lava" || !self.host.block_collision(at.block()).is_empty())
    }

    fn occupied(&self, at: V3) -> bool {
        !nothing(&self.block(at.block()))
    }

    fn reach(&self, from: V3, to: V3, outlines: bool) -> Option<f64> {
        let blocks = if outlines { ClipBlock::Outline } else { ClipBlock::Collider };
        let hit = self.level.clip(self.host, from.0, to.0, blocks, ClipFluid::None)?;
        (!hit.miss).then(|| (V3(hit.location) - from).length())
    }

    fn surface(&self, x: f64, z: f64) -> f64 {
        let column = [(x.floor() as i32, z.floor() as i32)];
        let heights = self.host.client_surface_heights(&column, Heightmap::MotionBlocking);
        heights.ok().and_then(|h| h.first().copied().flatten()).map_or(self.fallback, f64::from)
    }

    fn top(&self, x: f64, z: f64) -> String {
        self.block(V3::new(x, self.surface(x, z) - 1.0, z).block())
    }
}
