//! The laser (`TileLaser`): it finds an assembly table with work in its box, feeds it up to 4 MJ a tick, and holds the beam between them.
//! The glue applies what `tick` returns; the domain never touches a world.

use crate::power::{self, Power};
use rekkit_core::grid::BlockPos;
use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

const ID: &str = "buildrust:laser";
/// How far the search box reaches each way from the laser (`findTable`, `l - 5`).
const REACH: i32 = 5;
/// Ticks between searches (`TileLaser.nextLaserSearch`).
const SEARCH_EVERY: i64 = 10;
/// Ticks between beam updates (`TileLaser.nextLaserUpdate`).
const UPDATE_EVERY: i64 = 10;
/// The most MJ it puts into the target each tick (`useEnergy(0, 4, true)`).
const MJ_PER_TICK: f32 = 4.0;
/// What `powerRequest` asks for while the laser has a beam or 200 MJ.
const REQUEST: i32 = 25;
/// The stored level below which the laser asks for power with no beam (`powerRequest`, `< 200`).
const WAKE_AT: f32 = 200.0;
/// How far the head sits out of the laser's face (`updateLaser`, `0.3`).
const HEAD_OUT: f64 = 0.3;
/// How many ticks the beam averages its power over (`EntityEnergyLaser.POWER_AVERAGING`).
const AVERAGING: usize = 100;
/// The resolution of a random unit number, `2^24` steps (`nextFloat`).
const UNIT: u32 = 1 << 24;

/// What the laser asks of the world; the glue answers from the level.
pub trait Around {
    /// The game time.
    fn now(&self) -> i64;
    /// Whether the block at `pos` is an assembly table or advanced workbench with work now (`ILaserTarget.hasCurrentWork`); false when it is gone.
    fn has_work(&self, pos: BlockPos) -> bool;
    /// A random number below `n` (`world.rand.nextInt`).
    fn random(&self, n: u32) -> u32;
}

/// The two ends of the beam: the head on the laser, the tail on the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ends {
    pub head: (f64, f64, f64),
    pub tail: (f64, f64, f64),
}

/// What the glue must do with the beam entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Beam {
    /// Nothing changes.
    Keep,
    /// The beam is removed (`removeLaser`).
    Remove,
    /// The beam is created if missing (`createLaser`); when `ends` is set, it is moved there and shown (`updateLaser`).
    Show { ends: Option<Ends> },
}

/// What the glue must do after a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// The MJ to put into the table at this position, when the laser has one.
    pub give: Option<(BlockPos, f32)>,
    pub beam: Beam,
}

/// The texture of the beam, by the power it carries (`EntityEnergyLaser.O`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Texture {
    Laser1,
    Laser2,
    Laser3,
    Laser4,
}

/// The texture for an average power: up to 1 MJ, up to 2, up to 3, and the fourth above that.
pub fn texture_for(average: f32) -> Texture {
    if average <= 1.0 {
        Texture::Laser1
    } else if average <= 2.0 {
        Texture::Laser2
    } else if average <= 3.0 {
        Texture::Laser3
    } else {
        Texture::Laser4
    }
}

/// The box the laser searches, as inclusive corners (`findTable`): 5 blocks each way, but on its facing axis only the half towards the face, the laser's own column included.
pub fn search_box(facing: Direction, pos: BlockPos) -> (BlockPos, BlockPos) {
    let BlockPos(x, y, z) = pos;
    let mut lo = [x - REACH, y - REACH, z - REACH];
    let mut hi = [x + REACH, y + REACH, z + REACH];
    match facing {
        Direction::West => hi[0] = x,
        Direction::East => lo[0] = x,
        Direction::Down => hi[1] = y,
        Direction::Up => lo[1] = y,
        Direction::North => hi[2] = z,
        Direction::South => lo[2] = z,
    }
    (
        BlockPos::new(lo[0], lo[1], lo[2]),
        BlockPos::new(hi[0], hi[1], hi[2]),
    )
}

/// A random number in `[0, 1)` from the world's generator.
fn unit<W: Around>(world: &W) -> f64 {
    f64::from(world.random(UNIT)) / f64::from(UNIT)
}

/// `SafeTimeTracker.markTimeIfDelay`: true, and marks `now`, when `every` ticks have passed since `last`.
fn due(last: &mut i64, now: i64, every: i64) -> bool {
    if now < *last {
        *last = now;
    }
    if *last + every <= now {
        *last = now;
        true
    } else {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laser {
    /// The laser's own block.
    pub pos: BlockPos,
    /// The way it faces; the search box and the head follow it (`ForgeDirection.values()[meta]`).
    pub facing: Direction,
    /// The table it feeds (`laserTarget`). Kept when the table goes, until a search replaces it, as in the original.
    pub target: Option<BlockPos>,
    /// The last search (`searchTracker`).
    pub searched_at: i64,
    /// The last beam update (`laserTickTracker`).
    pub updated_at: i64,
    /// Whether the beam exists (`laser != null`); the entity is not saved, so it starts without one.
    #[serde(skip)]
    pub beam: bool,
    /// What came in from the power network; the glue keeps it apart, as Engine does.
    #[serde(skip)]
    pub power: Power,
    /// The last `AVERAGING` MJ pushed into the beam (`EntityEnergyLaser.power`), kept on the beam, not saved.
    #[serde(skip)]
    samples: Vec<f32>,
    #[serde(skip)]
    next_sample: usize,
    #[serde(skip)]
    sum: f32,
}

impl Laser {
    /// A laser at `pos` facing `facing`, with no target and no beam.
    pub fn new(pos: BlockPos, facing: Direction) -> Self {
        Self {
            pos,
            facing,
            target: None,
            searched_at: 0,
            updated_at: 0,
            beam: false,
            power: Power::default(),
            samples: Vec::new(),
            next_sample: 0,
            sum: 0.0,
        }
    }

    /// One tick (`TileLaser.g`): it removes the beam with no power, else finds or keeps a table, feeds it, and moves the beam.
    pub fn tick<W: Around>(&mut self, world: &W) -> Step {
        let now = world.now();
        let config = power::config(ID).expect("the laser has a power config");
        let step = self.step(world, now);
        self.power.fade(&config, now);
        step
    }

    fn step<W: Around>(&mut self, world: &W, now: i64) -> Step {
        if self.power.stored <= 0.0 {
            return self.remove();
        }
        let valid = self.target.is_some_and(|at| world.has_work(at));
        if !valid && due(&mut self.searched_at, now, SEARCH_EVERY) {
            self.find(world);
        }
        let Some(target) = self.target.filter(|&at| world.has_work(at)) else {
            return self.remove();
        };
        let created = !self.beam;
        self.beam = true;
        let ends = due(&mut self.updated_at, now, UPDATE_EVERY).then(|| self.ends(world, target));
        let mj = self.power.spend(0.0, MJ_PER_TICK);
        self.push_power(mj);
        let beam = if created || ends.is_some() {
            Beam::Show { ends }
        } else {
            Beam::Keep
        };
        Step {
            give: Some((target, mj)),
            beam,
        }
    }

    /// Takes a random table with work from the search box (`findTable`); keeps the old target when there is none.
    fn find<W: Around>(&mut self, world: &W) {
        let (lo, hi) = search_box(self.facing, self.pos);
        let mut found = Vec::new();
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    let at = BlockPos::new(x, y, z);
                    if world.has_work(at) {
                        found.push(at);
                    }
                }
            }
        }
        if !found.is_empty() {
            let pick = world.random(found.len() as u32) as usize;
            self.target = Some(found[pick]);
        }
    }

    /// The beam's ends (`updateLaser`): the head just out of the laser's face, the tail on a random spot of the table's top.
    fn ends<W: Around>(&self, world: &W, target: BlockPos) -> Ends {
        let (dx, dy, dz) = match self.facing {
            Direction::West => (-HEAD_OUT, 0.0, 0.0),
            Direction::East => (HEAD_OUT, 0.0, 0.0),
            Direction::Down => (0.0, -HEAD_OUT, 0.0),
            Direction::Up => (0.0, HEAD_OUT, 0.0),
            Direction::North => (0.0, 0.0, -HEAD_OUT),
            Direction::South => (0.0, 0.0, HEAD_OUT),
        };
        let BlockPos(x, y, z) = self.pos;
        let head = (
            f64::from(x) + 0.5 + dx,
            f64::from(y) + 0.5 + dy,
            f64::from(z) + 0.5 + dz,
        );
        let BlockPos(tx, ty, tz) = target;
        // The original draws x's jitter before z's.
        let jitter_x = (unit(world) - 0.5) / 5.0;
        let jitter_z = (unit(world) - 0.5) / 5.0;
        let tail = (
            f64::from(tx) + 0.475 + jitter_x,
            f64::from(ty) + 0.5625,
            f64::from(tz) + 0.475 + jitter_z,
        );
        Ends { head, tail }
    }

    /// Drops the beam if there is one (`removeLaser`).
    fn remove(&mut self) -> Step {
        let beam = if self.beam { Beam::Remove } else { Beam::Keep };
        self.beam = false;
        Step { give: None, beam }
    }

    /// Records the MJ pushed this tick (`pushPower`): a ring of the last 100, with a running sum.
    fn push_power(&mut self, mj: f32) {
        if self.samples.len() != AVERAGING {
            self.samples = vec![0.0; AVERAGING];
            self.next_sample = 0;
            self.sum = 0.0;
        }
        self.sum = self.sum - self.samples[self.next_sample] + mj;
        self.samples[self.next_sample] = mj;
        self.next_sample = (self.next_sample + 1) % AVERAGING;
    }

    /// The average MJ per tick the beam carries (`getPowerAverage`).
    pub fn average(&self) -> f32 {
        self.sum / AVERAGING as f32
    }

    /// The texture of the beam now (`EntityEnergyLaser.O`).
    pub fn texture(&self) -> Texture {
        texture_for(self.average())
    }

    /// What the laser asks of the network (`powerRequest`): 25 while it has a beam or holds 200 MJ, else 0.
    pub fn power_request(&self) -> i32 {
        if !self.beam && self.power.stored >= WAKE_AT {
            0
        } else {
            REQUEST
        }
    }
}
