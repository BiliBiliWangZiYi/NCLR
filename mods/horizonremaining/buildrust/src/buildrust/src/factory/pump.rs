//! The pump (`TilePump`): lowers its tube to a fluid source, takes the source, and offers the tank to its neighbours.
//! The glue applies what `tick` returns; the domain never touches a world.

use crate::power::{self, Power};
use rekkit_core::fluid::{FluidStack, FluidTank};
use rekkit_core::grid::BlockPos;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const ID: &str = "buildrust:pump";
/// What the tank holds (`TilePump.MAX_LIQUID`).
pub const TANK_MB: u32 = 1_000;
/// What one source block gives (`Utils.liquidFromBlockId`): a bucket.
const BLOCK_MB: u32 = 1_000;
/// MJ for each block taken (`TilePump.g`, `useEnergy(10, 10)`).
const MJ_PER_BLOCK: f32 = 10.0;
/// How far the tube falls in a tick (`TilePump.g`, `tube.u - 0.01`).
pub const TUBE_SPEED: f64 = 0.01;
/// The pump looks for a new source every this many ticks (`TilePump.g`, `G % 100`).
const RESCAN_EVERY: i64 = 100;
/// The squared horizontal reach, 64 blocks (`addToPumpIfLiquid`, `> 4096`).
const RADIUS_SQ: i32 = 4_096;
/// The fluid whose source is kept unless the config says to consume water (`amq.E.cm`, the still water block).
const WATER: &str = "minecraft:water";

/// What the pump asks of the world; the glue answers from the level.
pub trait Around {
    /// Which block something is.
    type Block: Copy + PartialEq;
    /// The lowest height of the world; the original's is 1, above its bedrock.
    fn bottom(&self) -> i32;
    /// The game time.
    fn now(&self) -> i64;
    /// The block id at `pos`, `None` for air.
    fn block_at(&self, pos: BlockPos) -> Option<Self::Block>;
    /// The fluid a fluid block holds (`Utils.liquidFromBlockId`), `None` for any other block.
    fn fluid_at(&self, pos: BlockPos) -> Option<&'static str>;
    /// Whether the fluid block is a source (metadata 0), the only kind taken.
    fn is_source(&self, pos: BlockPos) -> bool;
    /// `BuildRustCore.consumeWaterSources`.
    fn consume_water_sources(&self) -> bool;
}

/// What the glue must do after a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Nothing,
    /// Move the tube to this height.
    Lower(f64),
    /// The tank took the source at `at`; the glue clears it when `clear`.
    Take {
        at: BlockPos,
        clear: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pump {
    /// The pump's own block.
    pub pos: BlockPos,
    /// Where the tube is.
    pub tube: f64,
    /// The height the tube is aimed at.
    pub aim_y: i32,
    pub tank: FluidTank,
    /// Source blocks to take, by height (`blocksToPump`). Not saved, as in the original: it looks again.
    #[serde(skip)]
    blocks: BTreeMap<i32, VecDeque<BlockPos>>,
    /// What came in from the power network; the glue keeps it apart, as Engine does.
    #[serde(skip)]
    pub power: Power,
}

/// The state of one flood fill (`initializePumpFromPosition`).
struct Flood<B> {
    /// The block the fill spreads through.
    id: Option<B>,
    marked: BTreeSet<BlockPos>,
    /// The liquid found this round, which the next round visits.
    found: BTreeSet<BlockPos>,
    /// The height the sides go to; the original keeps the last one set, and so does this.
    layer: i32,
}

/// Whether a block is a source the pump can take.
fn pumpable<W: Around>(world: &W, at: BlockPos) -> bool {
    world.fluid_at(at).is_some() && world.is_source(at)
}

impl Pump {
    /// A pump at `pos` with its tube at `tube`, its tank empty.
    pub fn new(pos: BlockPos, tube: f64) -> Self {
        Self {
            pos,
            tube,
            aim_y: pos.1,
            tank: FluidTank::new(TANK_MB),
            blocks: BTreeMap::new(),
            power: Power::default(),
        }
    }

    /// Whether it knows of a source to take (`isActive`).
    pub fn active(&self) -> bool {
        self.peek().is_some()
    }

    /// One tick (`TilePump.g`): the tube falls, or the pump takes a source, or it looks for one.
    pub fn tick<W: Around>(&mut self, world: &W) -> Action {
        let now = world.now();
        let config = power::config(ID).expect("the pump has a power config");
        let action = self.step(world, now);
        self.power.fade(&config, now);
        action
    }

    fn step<W: Around>(&mut self, world: &W, now: i64) -> Action {
        if self.tube - f64::from(self.aim_y) > TUBE_SPEED {
            self.tube -= TUBE_SPEED;
            return Action::Lower(self.tube);
        }
        if self.tank.amount_mb() > 0 {
            return Action::Nothing;
        }
        match self.peek() {
            Some(top) if pumpable(world, top) => self.take(world, top),
            _ => {
                if now % RESCAN_EVERY == 0 {
                    self.rescan(world);
                }
                Action::Nothing
            }
        }
    }

    /// Takes the source `top` would fill from, if the tank fits a block and the power is there.
    fn take<W: Around>(&mut self, world: &W, top: BlockPos) -> Action {
        let Some(fluid) = world.fluid_at(top) else {
            return Action::Nothing;
        };
        if self.tank.fill(FluidStack::new(fluid, BLOCK_MB), false) != BLOCK_MB {
            return Action::Nothing;
        }
        if self.power.spend(MJ_PER_BLOCK, MJ_PER_BLOCK) != MJ_PER_BLOCK {
            return Action::Nothing;
        }
        // The original removes the block at the head of the list, not the one it measured.
        let at = self.pop().unwrap_or(top);
        let clear = fluid != WATER || world.consume_water_sources();
        self.tank.fill(FluidStack::new(fluid, BLOCK_MB), true);
        Action::Take { at, clear }
    }

    /// Floods from the aimed height; if that finds nothing, aims at the next liquid below (`g`).
    fn rescan<W: Around>(&mut self, world: &W) {
        let BlockPos(x, _, z) = self.pos;
        self.flood(world, BlockPos::new(x, self.aim_y, z));
        if self.peek().is_some() {
            return;
        }
        for y in (world.bottom()..self.pos.1).rev() {
            let at = BlockPos::new(x, y, z);
            if world.fluid_at(at).is_some() {
                self.aim_y = y;
                return;
            }
            // Something solid in the way stops the search.
            if world.block_at(at).is_some() {
                return;
            }
        }
    }

    /// The flood fill from `start` through its block id (`initializePumpFromPosition`).
    fn flood<W: Around>(&mut self, world: &W, start: BlockPos) {
        self.blocks.entry(start.1).or_default();
        if world.fluid_at(start).is_none() {
            return;
        }
        let mut flood = Flood {
            id: world.block_at(start),
            marked: BTreeSet::new(),
            found: BTreeSet::new(),
            layer: start.1,
        };
        self.add(world, start, &mut flood);
        while !flood.found.is_empty() {
            let visit = std::mem::take(&mut flood.found);
            for index in visit {
                let BlockPos(i, j, k) = index;
                for next in [
                    BlockPos::new(i + 1, j, k),
                    BlockPos::new(i - 1, j, k),
                    BlockPos::new(i, j, k + 1),
                    BlockPos::new(i, j, k - 1),
                ] {
                    self.add(world, next, &mut flood);
                }
                flood.layer = j + 1;
                self.blocks.entry(flood.layer).or_default();
                self.add(world, BlockPos::new(i, j + 1, k), &mut flood);
            }
        }
    }

    /// Marks `at` if it is the flood's block, queues it if it is a source, and keeps it for the next round if it is liquid (`addToPumpIfLiquid`).
    fn add<W: Around>(&mut self, world: &W, at: BlockPos, flood: &mut Flood<W::Block>) {
        if world.block_at(at) != flood.id || !flood.marked.insert(at) {
            return;
        }
        let BlockPos(x, _, z) = at;
        let BlockPos(l, _, n) = self.pos;
        if (x - l) * (x - l) + (z - n) * (z - n) > RADIUS_SQ {
            return;
        }
        if pumpable(world, at) {
            self.blocks.entry(flood.layer).or_default().push_front(at);
        }
        if world.fluid_at(at).is_some() {
            flood.found.insert(at);
        }
    }

    /// The source the next take fills from: the last of the highest layer (`getNextIndexToPump(false)`).
    fn peek(&self) -> Option<BlockPos> {
        self.blocks
            .iter()
            .rev()
            .find(|(_, list)| !list.is_empty())
            .and_then(|(_, list)| list.back().copied())
    }

    /// Removes the head of the highest layer, dropping the layer when it empties (`getNextIndexToPump(true)`).
    fn pop(&mut self) -> Option<BlockPos> {
        let y = *self
            .blocks
            .iter()
            .rev()
            .find(|(_, list)| !list.is_empty())?
            .0;
        let list = self.blocks.get_mut(&y)?;
        let at = list.pop_front();
        if list.is_empty() {
            self.blocks.remove(&y);
        }
        at
    }

    /// Pours the whole tank into one neighbour: `accept` takes a fluid and an amount and returns what went in (`g`'s side loop).
    pub fn offer(&mut self, accept: impl FnOnce(&str, u32) -> u32) -> u32 {
        let Some(fluid) = self.tank.fluid_id().map(String::from) else {
            return 0;
        };
        let moved = accept(&fluid, self.tank.amount_mb());
        if moved > 0 {
            self.tank.drain(moved, true);
        }
        moved
    }
}
