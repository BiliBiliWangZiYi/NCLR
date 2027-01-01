//! The builder (`BptBuilderBlueprint`, `BptBuilderTemplate`, `TileBuilder.doWork`): builds one blueprint or template, 25 MJ a step.

use super::architect::{Block, Blueprint, Cell, Dir, Kind};
use crate::power::Power;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// What one step costs (`TileBuilder.doWork`, `useEnergy(25, 25)`).
pub const STEP_MJ: f32 = 25.0;

/// What the world is, for the builder.
pub trait Around {
    /// The block at `pos`; None for air.
    fn block(&self, pos: [i32; 3]) -> Option<Block>;
    /// `BlockUtil.isSoftBlock`: air, water and the like, which a build may replace.
    fn soft(&self, pos: [i32; 3]) -> bool;
    /// Whether block `id` is solid (`amq.p[id].c()`); a blueprint's solid blocks are built first.
    fn solid(&self, id: &str) -> bool;
    /// Whether `item` is a block; any does for a template.
    fn is_block(&self, item: &str) -> bool;
}

/// One material slot's stack: the item key and how many.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub item: String,
    pub count: u32,
}

/// What the glue does for this step; it applies it, then ticks again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    Idle,
    /// Break the block at `pos`.
    Break([i32; 3]),
    /// Put `cell` at `pos`; `item` is the stack that was taken for it ('' for air).
    Place {
        pos: [i32; 3],
        cell: Cell,
        item: String,
    },
    /// Everything is built or cleared.
    Done,
}

/// One cell to get right: where, and what it must be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub pos: [i32; 3],
    pub cell: Cell,
}

/// The builder's state: the three queues the original keeps, and the power it has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Builder {
    #[serde(skip)]
    pub power: Power,
    pub kind: Kind,
    /// Cells to clear, top layer first (`clearList`).
    pub clear: VecDeque<Target>,
    /// Solid blocks, or every template cell (`primaryList`, `buildList`).
    pub primary: VecDeque<Target>,
    /// Other blocks and air (`secondaryList`); a blueprint only.
    pub secondary: VecDeque<Target>,
    pub done: bool,
}

/// The quarter turns a blueprint gets when placed facing `dir` (`TileBuilder.instanciateBluePrint`):
/// east 0, south 1, west 2, north 3.
pub fn turns(dir: Dir) -> u8 {
    match dir {
        Dir::East => 0,
        Dir::South => 1,
        Dir::West => 2,
        Dir::North => 3,
    }
}

impl Builder {
    /// The constructors: `bp` already turned for its way, its anchor at `at`. A template clears its empty cells and
    /// builds its full ones; a blueprint clears every cell and builds the rest.
    pub fn new(bp: &Blueprint, at: [i32; 3], around: &dyn Around) -> Self {
        let [sx, sy, sz] = bp.size;
        let pos = |i: i32, j: i32, k: i32| {
            [
                i + at[0] - bp.anchor[0],
                j + at[1] - bp.anchor[1],
                k + at[2] - bp.anchor[2],
            ]
        };
        let mut b = Builder {
            power: Power::default(),
            kind: bp.kind,
            clear: VecDeque::new(),
            primary: VecDeque::new(),
            secondary: VecDeque::new(),
            done: false,
        };
        for j in (0..sy).rev() {
            for i in 0..sx {
                for k in 0..sz {
                    let cell = bp.cell([i, j, k]).clone();
                    if bp.kind == Kind::Blueprint || cell == Cell::Empty {
                        b.clear.push_back(Target {
                            pos: pos(i, j, k),
                            cell,
                        });
                    }
                }
            }
        }
        for j in 0..sy {
            for i in 0..sx {
                for k in 0..sz {
                    let cell = bp.cell([i, j, k]).clone();
                    let target = Target {
                        pos: pos(i, j, k),
                        cell: cell.clone(),
                    };
                    match (&cell, bp.kind) {
                        (Cell::Empty, Kind::Template) => {}
                        (Cell::Empty, Kind::Blueprint) => b.secondary.push_back(target),
                        (Cell::Full, _) => b.primary.push_back(target),
                        (Cell::Block(block), _) => {
                            if around.solid(&block.id) {
                                b.primary.push_back(target);
                            } else {
                                b.secondary.push_back(target);
                            }
                        }
                    }
                }
            }
        }
        b
    }

    /// `doWork` with `iterateBpt`: pays one step (25 MJ), then takes the next cell's action. `stock` is the
    /// material slots; the items the action uses are taken from it. Idle when there is no power or no item.
    pub fn tick(&mut self, around: &dyn Around, stock: &mut [Option<Stack>]) -> Act {
        if self.done {
            return Act::Done;
        }
        if self.power.spend(STEP_MJ, STEP_MJ) < STEP_MJ {
            return Act::Idle;
        }
        let act = self.next(around, stock);
        self.check_done();
        act
    }

    /// `getNextBlock`: the clear list first, then the primary list, then the secondary one.
    fn next(&mut self, around: &dyn Around, stock: &mut [Option<Stack>]) -> Act {
        if !self.clear.is_empty() {
            return clear_step(&mut self.clear, around);
        }
        if !self.primary.is_empty() {
            return match self.kind {
                Kind::Template => template_build(&mut self.primary, around, stock),
                Kind::Blueprint => blueprint_build(&mut self.primary, around, stock),
            };
        }
        if !self.secondary.is_empty() {
            return blueprint_build(&mut self.secondary, around, stock);
        }
        Act::Idle
    }

    /// `checkDone`: done once all three queues are empty.
    fn check_done(&mut self) {
        self.done = self.clear.is_empty() && self.primary.is_empty() && self.secondary.is_empty();
    }
}

/// Whether the world already matches `t`: air where the cell is empty and the world soft, a block where the
/// cell is full and the world hard, the exact block where the cell is a block.
fn valid(t: &Target, around: &dyn Around) -> bool {
    match &t.cell {
        Cell::Empty => around.soft(t.pos),
        Cell::Full => !around.soft(t.pos),
        Cell::Block(b) => b.ignored() || around.block(t.pos).is_some_and(|found| b.stands(&found)),
    }
}

/// `ClearIfInvalid`: the first wrong cell with a hard block is broken; the others are dropped as they come.
fn clear_step(list: &mut VecDeque<Target>, around: &dyn Around) -> Act {
    while let Some(t) = list.pop_front() {
        if !valid(&t, around) && !around.soft(t.pos) {
            return Act::Break(t.pos);
        }
    }
    Act::Idle
}

/// A template's build list: a wrong cell waits at the front until a stack can fill it.
fn template_build(
    list: &mut VecDeque<Target>,
    around: &dyn Around,
    stock: &mut [Option<Stack>],
) -> Act {
    while let Some(t) = list.front() {
        if valid(t, around) {
            list.pop_front();
            continue;
        }
        let Some(item) = take(stock, &t.cell, around) else {
            return Act::Idle;
        };
        let Some(t) = list.pop_front() else {
            return Act::Idle;
        };
        return Act::Place {
            pos: t.pos,
            cell: t.cell,
            item,
        };
    }
    Act::Idle
}

/// A blueprint's build list: a cell with no stack goes to the back of the list, and the first cell that can be
/// placed is done. Air needs no stack.
fn blueprint_build(
    list: &mut VecDeque<Target>,
    around: &dyn Around,
    stock: &mut [Option<Stack>],
) -> Act {
    let mut lacking = VecDeque::new();
    let mut act = Act::Idle;
    while let Some(t) = list.pop_front() {
        if valid(&t, around) {
            continue;
        }
        let item = match &t.cell {
            Cell::Empty => Some(String::new()),
            cell => take(stock, cell, around),
        };
        match item {
            Some(item) => {
                act = Act::Place {
                    pos: t.pos,
                    cell: t.cell,
                    item,
                };
                break;
            }
            None => lacking.push_back(t),
        }
    }
    list.append(&mut lacking);
    act
}

/// Takes what `cell` needs, all of it or nothing: a template's cell any block, a blueprint's its own items. The item
/// that goes there; None when something is missing.
fn take(stock: &mut [Option<Stack>], cell: &Cell, around: &dyn Around) -> Option<String> {
    let mut left = stock.to_vec();
    let needs = match cell {
        Cell::Block(block) => block.needs.as_slice(),
        _ => {
            let any = left.iter().flatten().find(|s| around.is_block(&s.item));
            &[any?.item.clone()]
        }
    };
    for need in needs {
        let holds = |slot: &&mut Option<Stack>| slot.as_ref().is_some_and(|s| s.item == *need);
        let slot = left.iter_mut().find(holds)?;
        *slot = slot.take().filter(|s| s.count > 1).map(|s| Stack {
            count: s.count - 1,
            ..s
        });
    }
    let item = needs.first().cloned().unwrap_or_default();
    stock.clone_from_slice(&left);
    Some(item)
}
