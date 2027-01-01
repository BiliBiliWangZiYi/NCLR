//! The oil the original puts in the ground for one chunk (`OilPopulate`, 2.2.14): desert surface pools and the
//! medium and large underground deposits. `oil` decides every write and returns them in the original's order; the glue
//! sets the blocks. The original reads back what it has just set, so the reads here see this chunk's writes too.

use rekkit_core::grid::BlockPos;
use std::collections::BTreeMap;

/// The highest block the searches start at. The original starts at 128, over all of its ground; hills are higher
/// now. Other heights are the original's: the sea is where it was, only the floor has moved down.
pub const TOP: i32 = 319;
const OIL: &str = "buildrust:oil";
const AIR: &str = "minecraft:air";

/// One block the original sets.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub at: BlockPos,
    pub block: &'static str,
}

/// What a block is, for the checks the original makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Air,
    /// What the spring sits on.
    Bedrock,
    /// The desert surface that gets a pool.
    Sand,
    /// `BuildRustEnergy.oilStill`.
    OilStill,
    /// `BuildRustEnergy.oilMoving`.
    OilMoving,
    /// Still or flowing.
    Water,
    /// Wood and leaves: the surface search steps over them.
    Pass,
    /// Grass: the surface search steps over it and the spring bores through it.
    Soft,
    /// Stone, dirt and gravel: the spring bores through them.
    Bore,
    Other,
}

/// The biomes the original names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Biome {
    /// Where surface pools can form.
    Desert,
    Hell,
    Sky,
    Other,
}

impl Biome {
    /// The biomes no deposit is made in (`doPopulate`, `SpringPopulate.doPopulate`).
    pub fn left_out(self) -> bool {
        matches!(self, Biome::Hell | Biome::Sky)
    }
}

/// What the populators ask of the world.
pub trait Terrain {
    /// The lowest y of the world.
    fn bottom(&self) -> i32;
    /// The block at `pos`.
    fn kind_at(&self, pos: BlockPos) -> Kind;
    /// The biome of the block column at (x, z).
    fn biome_at(&self, x: i32, z: i32) -> Biome;
}

/// The random draws of the original (`java.util.Random`): the same calls, in the same order.
pub trait Rolls {
    /// `nextInt(n)`: a value from 0 up to n.
    fn next_int(&mut self, n: i32) -> i32;
    /// `nextFloat()`.
    fn next_float(&mut self) -> f32;
    /// `nextDouble()`.
    fn next_double(&mut self) -> f64;
}

/// The world as this chunk leaves it: the terrain with the writes made so far on top, and the writes in order.
struct Ground<'a, T: Terrain, R: Rolls> {
    terrain: &'a T,
    rolls: &'a mut R,
    written: BTreeMap<BlockPos, Kind>,
    places: Vec<Place>,
}

impl<'a, T: Terrain, R: Rolls> Ground<'a, T, R> {
    fn new(terrain: &'a T, rolls: &'a mut R) -> Self {
        Self {
            terrain,
            rolls,
            written: BTreeMap::new(),
            places: Vec::new(),
        }
    }

    fn kind(&self, x: i32, y: i32, z: i32) -> Kind {
        let at = BlockPos::new(x, y, z);
        self.written
            .get(&at)
            .copied()
            .unwrap_or_else(|| self.terrain.kind_at(at))
    }

    fn is_oil(&self, x: i32, y: i32, z: i32) -> bool {
        matches!(self.kind(x, y, z), Kind::OilStill | Kind::OilMoving)
    }

    fn write(&mut self, x: i32, y: i32, z: i32, kind: Kind, block: &'static str) {
        let at = BlockPos::new(x, y, z);
        self.written.insert(at, kind);
        self.places.push(Place { at, block });
    }

    fn oil(&mut self, x: i32, y: i32, z: i32) {
        self.write(x, y, z, Kind::OilStill, OIL);
    }

    fn air(&mut self, x: i32, y: i32, z: i32) {
        self.write(x, y, z, Kind::Air, AIR);
    }

    /// `doPopulate` for a chunk that is not left out: the desert pool, then the medium or large deposit.
    fn populate(&mut self, x: i32, z: i32, biome: Biome) {
        // A surface pool in 3 percent of desert chunks (`nextFloat() > 0.97`).
        if biome == Biome::Desert && self.rolls.next_float() > 0.97 {
            let start_x = self.rolls.next_int(10) + 2;
            let start_z = self.rolls.next_int(10) + 2;
            let (i, k) = (start_x + x, start_z + z);
            // The first non-air block from the top decides: sand gets the pool, anything else ends the search.
            for j in (66..=TOP).rev() {
                if self.kind(i, j, k) != Kind::Air {
                    if self.kind(i, j, k) == Kind::Sand {
                        self.surface_deposit(i, j, k, 3);
                    }
                    break;
                }
            }
        }

        // Both draws happen every time, as in the original: 0.15 percent medium, 0.005 percent large.
        let medium = self.rolls.next_double() <= 0.0015;
        let large = self.rolls.next_double() <= 5.0E-5;
        if !medium && !large {
            return;
        }
        let cx = x;
        // The centre is 20..29 up; large wins over medium when both come up.
        let cy = 20 + self.rolls.next_int(10);
        let cz = z;
        // Radius 8..16 for large, 4..7 for medium.
        let r = if large {
            8 + self.rolls.next_int(9)
        } else {
            4 + self.rolls.next_int(4)
        };
        self.sphere(cx, cy, cz, r);
        self.column(cx, cy, cz, large);
    }

    /// The ball of oil around the centre (`doPopulate`, first loop). No draws.
    fn sphere(&mut self, cx: i32, cy: i32, cz: i32, r: i32) {
        let r2 = r * r;
        for bx in -r..=r {
            for by in -r..=r {
                for bz in -r..=r {
                    if bx * bx + by * by + bz * bz <= r2 {
                        self.oil(bx + cx, by + cy, bz + cz);
                    }
                }
            }
        }
    }

    /// From the top down to the centre: the first solid block gets the surface pool and the oil above it, and every
    /// block below it becomes oil (`doPopulate`, second loop).
    fn column(&mut self, cx: i32, cy: i32, cz: i32, large: bool) {
        let mut started = false;
        for y in (cy..=TOP).rev() {
            let kind = self.kind(cx, y, cz);
            if !started && !matches!(kind, Kind::Air | Kind::Pass | Kind::Soft) {
                started = true;
                // The pool's radius: 20..39 for large, 5..9 for medium.
                let radius = if large {
                    20 + self.rolls.next_int(20)
                } else {
                    5 + self.rolls.next_int(5)
                };
                self.surface_deposit(cx, y, cz, radius);
                // The spout: 30 blocks up for large, 4 for medium, capped at the world height.
                let top = if large {
                    (y + 30).min(TOP)
                } else {
                    (y + 4).min(TOP)
                };
                for h in y + 1..=top {
                    self.oil(cx, h, cz);
                }
            } else if started {
                self.oil(cx, y, cz);
            }
        }
    }

    /// The pool at (x, y, z) of the given radius, its edge thinning out (`generateSurfaceDeposit`).
    fn surface_deposit(&mut self, x: i32, y: i32, z: i32, radius: i32) {
        self.set_oil_with_proba(1.0, x, y, z, true);

        for w in 1..=radius {
            // The chance falls from near 1 at the middle to a little under 1 at the rim (`radius - w + 4` over `radius + 4`).
            let proba = (radius - w + 4) as f32 / (radius + 4) as f32;
            for d in -w..=w {
                self.set_oil_with_proba(proba, x + d, y, z + w, false);
                self.set_oil_with_proba(proba, x + d, y, z - w, false);
                self.set_oil_with_proba(proba, x + w, y, z + d, false);
                self.set_oil_with_proba(proba, x - w, y, z + d, false);
            }
        }

        // Where the ground under the pool is not still oil but has oil on three sides, the pool fills it too.
        for dx in x - radius..=x + radius {
            for dz in z - radius..=z + radius {
                if self.kind(dx, y - 1, dz) != Kind::OilStill
                    && self.is_oil(dx + 1, y - 1, dz)
                    && self.is_oil(dx - 1, y - 1, dz)
                    && self.is_oil(dx, y - 1, dz + 1)
                    && self.is_oil(dx, y - 1, dz - 1)
                {
                    self.set_oil_with_proba(1.0, dx, y, dz, true);
                }
            }
        }
    }

    /// One block of the pool: placed with chance `proba` when it sits on something, or always when `force`
    /// (`setOilWithProba`). The draw is taken first, even when forced, as the original does.
    fn set_oil_with_proba(&mut self, proba: f32, x: i32, y: i32, z: i32, force: bool) {
        let roll = self.rolls.next_float();
        let supported = roll <= proba && self.kind(x, y - 2, z) != Kind::Air;
        if !supported && !force {
            return;
        }
        let adjacent = (-1..=1).any(|d| {
            self.is_oil(x + d, y - 1, z)
                || self.is_oil(x - d, y - 1, z)
                || self.is_oil(x, y - 1, z + d)
                || self.is_oil(x, y - 1, z - d)
        });
        if !adjacent && !force {
            return;
        }
        // Water and oil are kept as oil; anything else is cleared to air first.
        if matches!(
            self.kind(x, y, z),
            Kind::Water | Kind::OilStill | Kind::OilMoving
        ) {
            self.oil(x, y, z);
        } else {
            self.air(x, y, z);
        }
        self.oil(x, y - 1, z);
    }
}

/// The oil for the chunk whose corner block is (`chunk_x`, `chunk_z`) (`OilPopulate.doPopulate`).
pub fn oil<T: Terrain, R: Rolls>(
    terrain: &T,
    rolls: &mut R,
    chunk_x: i32,
    chunk_z: i32,
) -> Vec<Place> {
    // The original reads the biome at the chunk's far corner (`x + 16, z + 16`).
    let biome = terrain.biome_at(chunk_x + 16, chunk_z + 16);
    let mut ground = Ground::new(terrain, rolls);
    if !biome.left_out() {
        ground.populate(chunk_x, chunk_z, biome);
    }
    ground.places
}
