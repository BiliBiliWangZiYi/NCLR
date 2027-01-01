//! The quarry (`TileQuarry`): clears its box, builds the frame round it, then digs the columns top-down to bedrock with a head that
//! travels over them. The glue applies what `tick` returns and draws the head; the domain never touches a world.

use super::quarry_area::Area;
use crate::power::{self, Config, Power, QUARRY_FRAME};
use rekkit_core::grid::BlockPos;
use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

const ID: &str = "buildrust:quarry";
/// MJ for each frame block the builder places or clears (`buildFrame`, `useEnergy(25, 25)`).
pub const MJ_PER_FRAME: f32 = 25.0;
/// MJ for each block the head digs (`dig`, `useEnergy(60, 60)`).
pub const MJ_PER_DIG: f32 = 60.0;
/// The head's energy each tick: 2 MJ plus a 500th of what it holds (`g`, `2.0F + getEnergyStored() / 500.0F`).
const MOVE_BASE_MJ: f32 = 2.0;
const MOVE_STORED_DIVISOR: f32 = 500.0;
/// The head's speed in blocks a tick: 0.1 plus a 200th of the energy it used (`g`, `moveHead(0.1 + energy / 200.0F)`).
const SPEED_BASE: f64 = 0.1;
const SPEED_ENERGY_DIVISOR: f64 = 200.0;

/// What the quarry asks of the world; the glue answers from the level.
pub trait Around {
    /// The game time.
    fn now(&self) -> i64;
    /// The lowest block of the world: 0 in the original.
    fn bottom(&self) -> i32;
    /// `BlockUtil.canChangeBlock`: the block may be changed at all.
    fn can_change(&self, at: BlockPos) -> bool;
    /// `BlockUtil.isSoftBlock`: the block needs no digging.
    fn is_soft(&self, at: BlockPos) -> bool;
    /// Whether the block is this quarry's frame.
    fn is_frame(&self, at: BlockPos) -> bool;
    /// The chunk ticket's `getMaxChunkListDepth`; `None` when no chunk loader is left (`setBoundaries`).
    fn chunk_depth(&self) -> Option<i32>;
    /// `isQuarriableBlock`: changeable and not soft, so the head digs it.
    fn can_dig(&self, at: BlockPos) -> bool {
        self.can_change(at) && !self.is_soft(at)
    }
}

/// What the glue must do after a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Nothing,
    /// Remove the block while the box is cleared; no drops.
    Clear(BlockPos),
    /// Place a frame block.
    Place(BlockPos),
    /// Break the block the head has reached; the glue drops what it gives (`positionReached`).
    Dig(BlockPos),
    /// The head is here now; the glue draws the arm there.
    MoveHead([f64; 3]),
}

/// Where the quarry is (`isDigging`, `bluePrintBuilder.done`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// Not digging.
    Idle,
    /// Removing whatever stands in the box.
    Clearing,
    /// Placing the frame round the box.
    Framing,
    /// Digging the columns, one target at a time.
    Digging,
}

/// The energy the head uses in a tick, given what the quarry holds.
pub fn move_energy(stored: f32) -> f32 {
    MOVE_BASE_MJ + stored / MOVE_STORED_DIVISOR
}

/// The head's speed in blocks a tick, given the energy it used.
pub fn head_speed(energy: f32) -> f64 {
    SPEED_BASE + f64::from(energy) / SPEED_ENERGY_DIVISOR
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quarry {
    /// The quarry's own block.
    pub pos: BlockPos,
    /// The way its block faces; the default box lies opposite it.
    pub facing: Direction,
    /// The box it works in.
    pub area: Area,
    /// Whether a chunk loader was granted; without one the quarry does nothing (`isAlive`).
    alive: bool,
    pub stage: Stage,
    /// The next cell the builder looks at in the stage's list.
    cursor: usize,
    /// The columns still to visit, top-down and serpentine (`visitList`). Not saved, as in the
    /// original: the glue keeps the quarry in memory between ticks.
    #[serde(skip)]
    visit: VecDeque<BlockPos>,
    /// The block the head aims at: one above the block it digs (`targetX/Y/Z`).
    pub target: BlockPos,
    /// Where the head is (`headPosX/Y/Z`).
    pub head: [f64; 3],
    /// The direction the head travels in (`headTrajectory`).
    heading: f64,
    /// The head is on its way to `target` (`inProcess`).
    pub in_process: bool,
    moving_h: bool,
    moving_v: bool,
    /// What came in from the power network; the glue keeps it apart, as Engine does.
    #[serde(skip)]
    pub power: Power,
}

impl Quarry {
    /// An idle quarry at `pos` facing `facing`, with the default box behind it. The first dig moves the head into the box.
    pub fn new(pos: BlockPos, facing: Direction) -> Self {
        let BlockPos(x, y, z) = pos;
        Self {
            pos,
            facing,
            area: Area::default_behind(pos, facing),
            alive: false,
            stage: Stage::Idle,
            cursor: 0,
            visit: VecDeque::new(),
            target: pos,
            head: [f64::from(x), f64::from(y), f64::from(z)],
            heading: 0.0,
            in_process: false,
            moving_h: false,
            moving_v: false,
            power: Power::default(),
        }
    }

    /// Whether the quarry has its chunk loader and may work.
    pub fn alive(&self) -> bool {
        self.alive
    }

    /// The power config of the stage it is in: the frame's while it builds, the digging one otherwise (`configure`).
    pub fn config(&self) -> Config {
        match self.stage {
            Stage::Clearing | Stage::Framing => QUARRY_FRAME,
            _ => power::config(ID).expect("the quarry has a power config"),
        }
    }

    /// Sets the box and starts the frame (`setBoundaries`, `initializeBluePrintBuilder`, `isDigging`). `marks` are two land-mark
    /// corners; `None`, or marks that do not fit, give the default box. Without a chunk loader the quarry stays stopped.
    pub fn start<W: Around>(&mut self, world: &W, marks: Option<(BlockPos, BlockPos)>) {
        self.visit.clear();
        let Some(depth) = world.chunk_depth() else {
            self.alive = false;
            self.stage = Stage::Idle;
            return;
        };
        self.alive = true;
        self.area = marks
            .and_then(|(a, b)| Area::from_marks(a, b, depth))
            .unwrap_or_else(|| Area::default_behind(self.pos, self.facing));
        self.stage = Stage::Clearing;
        self.cursor = 0;
    }

    /// Builds the frame over again, as a wrench asks it to (`reinitalize`).
    pub fn rebuild(&mut self) {
        if self.alive {
            self.stage = Stage::Clearing;
            self.cursor = 0;
        }
    }

    /// One tick (`TileQuarry.g`): the head moves while it has a target, otherwise the quarry builds or digs.
    pub fn tick<W: Around>(&mut self, world: &W) -> Action {
        let now = world.now();
        let action = self.step(world);
        let config = self.config();
        self.power.fade(&config, now);
        action
    }

    fn step<W: Around>(&mut self, world: &W) -> Action {
        if !self.alive {
            return Action::Nothing;
        }
        if self.in_process {
            return self.drive_head(world);
        }
        match self.stage {
            Stage::Idle => Action::Nothing,
            Stage::Clearing | Stage::Framing => self.build(world),
            Stage::Digging => self.dig(world),
        }
    }

    /// The head's move for one tick: it takes the energy that sets its speed, and moves only if it got some.
    fn drive_head<W: Around>(&mut self, world: &W) -> Action {
        let energy = move_energy(self.power.stored);
        let used = self.power.spend(energy, energy);
        if used <= 0.0 {
            return Action::Nothing;
        }
        match self.move_head(world, head_speed(used)) {
            Some(at) => Action::Dig(at),
            None => Action::MoveHead(self.head),
        }
    }

    /// Moves the head `speed` blocks on each axis still to cover (`moveHead`). `Some` when it reaches its target and the block below
    /// is to be dug. Horizontal and vertical movement finish independently; the target is reached when the second one finishes.
    fn move_head<W: Around>(&mut self, world: &W, speed: f64) -> Option<BlockPos> {
        let BlockPos(tx, ty, tz) = self.target;
        let (tx, ty, tz) = (f64::from(tx), f64::from(ty), f64::from(tz));
        let [mut x, mut y, mut z] = self.head;
        let mut dig = None;
        if self.moving_h {
            if (tx - x).abs() < speed * 2.0 && (tz - z).abs() < speed * 2.0 {
                x = tx;
                z = tz;
                self.moving_h = false;
                if !self.moving_v {
                    dig = self.position_reached(world);
                    y = ty;
                }
            } else {
                x += self.heading.cos() * speed;
                z += self.heading.sin() * speed;
            }
        }
        if self.moving_v {
            if (ty - y).abs() < speed * 2.0 {
                y = ty;
                self.moving_v = false;
                if !self.moving_h {
                    dig = self.position_reached(world);
                    x = tx;
                    z = tz;
                }
            } else if ty > y {
                y += speed;
            } else {
                y -= speed;
            }
        }
        self.head = [x, y, z];
        dig
    }

    /// The head is at its target (`positionReached`): the block below it is dug if it can be.
    fn position_reached<W: Around>(&mut self, world: &W) -> Option<BlockPos> {
        self.in_process = false;
        let BlockPos(x, y, z) = self.target;
        let at = BlockPos::new(x, y - 1, z);
        world.can_dig(at).then_some(at)
    }

    /// Starts the next target (`dig`): 60 MJ, then the first column with nothing diggable above it. With none left, the head parks
    /// at the box's corner and the quarry goes idle.
    fn dig<W: Around>(&mut self, world: &W) -> Action {
        if self.power.spend(MJ_PER_DIG, MJ_PER_DIG) != MJ_PER_DIG {
            return Action::Nothing;
        }
        // `createUtilsIfNeeded`: a head outside the box starts at its corner.
        let Area { min, max } = self.area;
        let within = |at: f64, low: i32, high: i32| f64::from(low) <= at && at <= f64::from(high);
        if !within(self.head[0], min.0, max.0) || !within(self.head[2], min.2, max.2) {
            self.head = [min.0 + 1, self.pos.1 + 2, min.2 + 1].map(f64::from);
        }
        if !self.find_target(world) {
            let BlockPos(x, _, z) = self.area.min;
            self.target = BlockPos::new(x + 1, self.pos.1 + 2, z + 1);
            self.stage = Stage::Idle;
        }
        let [hx, _, hz] = self.head;
        let BlockPos(tx, _, tz) = self.target;
        self.heading = (f64::from(tz) - hz).atan2(f64::from(tx) - hx);
        self.in_process = true;
        self.moving_h = true;
        self.moving_v = true;
        Action::Nothing
    }

    /// One step of the frame builder (`buildFrame`): cells that need no work are skipped for nothing, then 25 MJ buys a clear or a
    /// place. A cell it cannot change is left alone, so the stage cannot stall on it.
    fn build<W: Around>(&mut self, world: &W) -> Action {
        let framing = self.stage == Stage::Framing;
        let cells = if framing {
            self.area.frame(self.pos.1)
        } else {
            self.area.cells(self.pos.1)
        };
        let mut next = self.cursor;
        while next < cells.len() && !self.needs_work(world, cells[next], framing) {
            next += 1;
        }
        if next == cells.len() {
            self.stage = if framing {
                Stage::Digging
            } else {
                Stage::Framing
            };
            self.cursor = 0;
            return Action::Nothing;
        }
        self.cursor = next;
        if self.power.spend(MJ_PER_FRAME, MJ_PER_FRAME) != MJ_PER_FRAME {
            return Action::Nothing;
        }
        let at = cells[next];
        if framing {
            Action::Place(at)
        } else {
            Action::Clear(at)
        }
    }

    /// Whether the builder still acts on `at`: clearing takes what is not soft, framing what is not already the frame.
    fn needs_work<W: Around>(&self, world: &W, at: BlockPos, framing: bool) -> bool {
        let stays = world.is_frame(at) || !framing && world.is_soft(at);
        world.can_change(at) && !stays
    }

    /// Fills the visit list (`createColumnVisitList`): the inner columns from the top of the search down to the world's bottom, serpentine,
    /// a column dropped once a block in it cannot change. Stops early once the list passes its cap.
    fn create_visit<W: Around>(&mut self, world: &W) {
        self.visit.clear();
        let (sx, _, sz) = self.area.size();
        let cap = (sz * sx * 2) as usize;
        let mut blocked = BTreeSet::new();
        for y in (world.bottom()..=self.pos.1 + 3).rev() {
            let mut xs: Vec<i32> = (0..sx - 2).collect();
            let odd = y.rem_euclid(2);
            if odd != 0 {
                xs.reverse();
            }
            for x in xs {
                let mut zs: Vec<i32> = (0..sz - 2).collect();
                if x % 2 != odd {
                    zs.reverse();
                }
                for z in zs {
                    if blocked.contains(&(x, z)) {
                        continue;
                    }
                    let at = BlockPos::new(self.area.min.0 + x + 1, y, self.area.min.2 + z + 1);
                    if !world.can_change(at) {
                        blocked.insert((x, z));
                    } else if !world.is_soft(at) {
                        self.visit.push_back(at);
                    }
                    if self.visit.len() > cap {
                        return;
                    }
                }
            }
        }
    }

    /// Takes the next column whose block can be dug with nothing diggable above it up to the search top (`findTarget`). A column
    /// with something above is passed over and the list rebuilt from the world.
    fn find_target<W: Around>(&mut self, world: &W) -> bool {
        loop {
            if self.visit.is_empty() {
                self.create_visit(world);
            }
            let Some(at) = self.visit.pop_front() else {
                return false;
            };
            let top = self.pos.1 + 3;
            let covered = (at.1 + 1..top).any(|y| world.can_dig(BlockPos::new(at.0, y, at.2)));
            if !covered {
                self.target = BlockPos::new(at.0, at.1 + 1, at.2);
                return true;
            }
            self.create_visit(world);
        }
    }
}
