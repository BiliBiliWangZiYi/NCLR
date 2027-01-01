//! Whether a world seed puts a dungeon where one was found: `Decorator::can_start_world` for the inner loop of the search, which
//! asks it thousands of millions of times. It gives the same answers; a test compares the two.
use super::scx_feature::{DecoratorDetail, Detail, Feature, FeatureData};
use super::scx_worldgen_random::{upgrade_seed_to_128bit, WorldgenRandom};

#[derive(Clone, Copy, Debug)]
struct Dungeon {
    /// The chunk's first block.
    x: i64,
    z: i64,
    /// What the feature adds to the seed of the chunk.
    salt: i64,
    /// How often the game tries, and the heights it draws from.
    tries: u32,
    heights: u32,
    /// The spawner: where in the chunk, and how high above the lowest height.
    at_x: u64,
    at_z: u64,
    height: u32,
}

/// Several dungeons of one world, the quickest to rule a seed out first.
pub struct Dungeons(Vec<Dungeon>);

impl Dungeons {
    pub fn new(data: &[FeatureData]) -> Dungeons {
        let mut all: Vec<Dungeon> = data
            .iter()
            .filter_map(|d| {
                let (Feature::Decorator(f), Detail::Decorator(detail)) = (&*d.feature, &d.detail) else { return None };
                let (tries, heights, at_x, at_z, height) = match detail {
                    DecoratorDetail::Dungeon(g) => (10, 320, g.offset_x, g.offset_z, g.block_y),
                    DecoratorDetail::DeepDungeon { offset_x, offset_z, block_y } => (4, 58, *offset_x, *offset_z, block_y + 58),
                    _ => return None,
                };
                let salt = i64::from(f.get_index(d.biome)) + i64::from(10000 * f.get_step(d.biome));
                Some(Dungeon { x: i64::from(d.chunk_x << 4), z: i64::from(d.chunk_z << 4), salt, tries, heights, at_x: at_x as u64, at_z: at_z as u64, height: height as u32 })
            })
            .collect();
        // The deep ones have fewer tries to go through.
        all.sort_by_key(|d| d.tries);
        Dungeons(all)
    }

    /// Whether the seed has all of them but `misses` at most.
    #[inline]
    pub fn fit(&self, world: i64, misses: usize) -> bool {
        // The two factors of a chunk's place are the same for every chunk of a world.
        let mut rand = WorldgenRandom::new(world);
        let (by_x, by_z) = (rand.next_long() | 1, rand.next_long() | 1);
        let mut missed = 0;
        self.0.iter().all(|d| {
            missed += usize::from(!d.fits(world, by_x, by_z));
            missed <= misses
        })
    }
}

/// How many seeds are looked at side by side. Each number a seed draws waits for the one before it, so one seed alone leaves most of
/// the processor idle.
pub const LANES: usize = 4;

impl Dungeons {
    /// Which of these seeds might fit, as bits: all that do, and about one in sixty of the others.
    #[inline]
    pub fn might_fit(&self, worlds: &[i64; LANES]) -> u32 {
        let Some(d) = self.0.first() else { return (1 << LANES) - 1 };
        let mut lanes = Lanes::new(worlds);
        let mut parts = [[0u64; LANES]; 4];
        for p in &mut parts {
            *p = lanes.draw();
        }
        let mut chunks = [0i64; LANES];
        for i in 0..LANES {
            let by = |high: u64, low: u64| (((high >> 32) << 32) as i64).wrapping_add(i64::from((low >> 32) as i32)) | 1;
            let (by_x, by_z) = (by(parts[0][i], parts[1][i]), by(parts[2][i], parts[3][i]));
            chunks[i] = (d.x.wrapping_mul(by_x).wrapping_add(d.z.wrapping_mul(by_z)) ^ worlds[i]).wrapping_add(d.salt);
        }
        let mut lanes = Lanes::new(&chunks);
        let most = (1u64 << 31) / u64::from(d.heights) * u64::from(d.heights);
        let mut hits = [false; LANES];
        for t in 0..d.tries {
            if t > 0 {
                // The room of the try before.
                lanes.step();
                lanes.step();
            }
            let (x, z, y) = (lanes.draw(), lanes.draw(), lanes.draw());
            for i in 0..LANES {
                // A height drawn again puts the rest out of step, so such a seed is left to the exact test.
                hits[i] |= (x[i] >> 60 == d.at_x) & (z[i] >> 60 == d.at_z) | (y[i] >> 33 >= most);
            }
        }
        hits.iter().enumerate().fold(0, |bits, (i, h)| bits | u32::from(*h) << i)
    }
}

/// Xoroshiro128++ for several seeds at once.
struct Lanes {
    lo: [u64; LANES],
    hi: [u64; LANES],
}

impl Lanes {
    #[inline(always)]
    fn new(seeds: &[i64; LANES]) -> Lanes {
        let mut l = Lanes { lo: [0; LANES], hi: [0; LANES] };
        for i in 0..LANES {
            let (lo, hi) = upgrade_seed_to_128bit(seeds[i]);
            (l.lo[i], l.hi[i]) = (lo as u64, hi as u64);
        }
        l
    }

    #[inline(always)]
    fn step(&mut self) {
        for i in 0..LANES {
            let hi = self.hi[i] ^ self.lo[i];
            self.lo[i] = self.lo[i].rotate_left(49) ^ hi ^ (hi << 21);
            self.hi[i] = hi.rotate_left(28);
        }
    }

    #[inline(always)]
    fn draw(&mut self) -> [u64; LANES] {
        let mut out = [0; LANES];
        for i in 0..LANES {
            out[i] = self.lo[i].wrapping_add(self.hi[i]).rotate_left(17).wrapping_add(self.lo[i]);
        }
        self.step();
        out
    }
}

impl Dungeon {
    #[inline(always)]
    fn fits(&self, world: i64, by_x: i64, by_z: i64) -> bool {
        let chunk = self.x.wrapping_mul(by_x).wrapping_add(self.z.wrapping_mul(by_z)) ^ world;
        let (lo, hi) = upgrade_seed_to_128bit(chunk.wrapping_add(self.salt));
        let (mut lo, mut hi) = (lo as u64, hi as u64);
        // Xoroshiro128++.
        let mut draw = || {
            let out = lo.wrapping_add(hi).rotate_left(17).wrapping_add(lo);
            hi ^= lo;
            lo = lo.rotate_left(49) ^ hi ^ (hi << 21);
            hi = hi.rotate_left(28);
            out
        };
        // `nextInt(bound)` draws again for the few numbers above the last whole multiple of the bound.
        let most = (1u32 << 31) / self.heights * self.heights;
        for _ in 0..self.tries {
            let (x, z) = (draw() >> 60, draw() >> 60);
            let mut y = (draw() >> 33) as u32;
            while y >= most {
                y = (draw() >> 33) as u32;
            }
            if x == self.at_x && z == self.at_z && y % self.heights == self.height {
                return true;
            }
            // The room's size, twice.
            draw();
            draw();
        }
        false
    }
}
