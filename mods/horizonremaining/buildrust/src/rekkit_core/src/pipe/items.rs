//! The items in one pipe (`PipeTransportItems`, `EntityPassiveItem`, the speeds of `PipeItemsGold` and `PipeItemsStone`).

use super::connect::{Material, Pipe};
use super::routing::choices;
use crate::inventory::ItemStack;
use crate::side::Direction;
use serde::{Deserialize, Serialize};

/// `Utils.pipeNormalSpeed`: blocks an item moves per tick in a plain pipe.
pub const NORMAL_SPEED: f32 = 0.01;
/// `BuildRustTransport.groupItemsTrigger`: above this many items the pipe merges them.
pub const GROUP_TRIGGER: usize = 32;
/// `BuildRustTransport.maxItemsInPipes`: still above this after merging, the pipe bursts.
pub const MAX_ITEMS: usize = 100;

/// One item in a pipe (`EntityData` with its `EntityPassiveItem`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Travelling {
    pub id: u32,
    pub stack: ItemStack,
    /// The face it entered through; `progress` 0 is here.
    pub from: Direction,
    /// The face it leaves through, chosen as it enters; none if no side took it.
    pub to: Option<Direction>,
    /// 0 at `from`, 0.5 at the middle, 1 at `to`.
    pub progress: f32,
    /// Blocks per tick.
    pub speed: f32,
    /// Still heading for the middle (`EntityData#toCenter`).
    pub toward_center: bool,
    /// Faces it came in through in this pipe; it does not go back out of them.
    pub blacklist: Vec<Direction>,
    pub color: Option<u8>,
}

/// What a tick leaves for the glue to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// The item reached the far face `side`. The glue enters the next pipe through `side.opposite()`
    /// with `item.speed`, inserts it into an inventory (`reverse` what does not fit), or drops it.
    Leave { item: Travelling, side: Direction },
    /// It reached the middle and no side took it: drop it there.
    Drop(Travelling),
    /// Over `MAX_ITEMS`: the pipe bursts (explosion power 1.0) and its items are gone.
    Explode,
}

/// What the pipe asks of the world; the glue implements it.
pub trait Around {
    /// Sides the pipe joins with its output open (`Pipe#outputOpen`), a bit per `Direction::ALL`.
    fn exits(&self) -> u8;
    /// `canReceivePipeObjects` for one side: a neighbour pipe, or an inventory with room for `stack`.
    fn accepts(&self, side: Direction, stack: &ItemStack) -> bool;
    /// The diamond pipe's filter slots; no other pipe has any.
    fn filters(&self) -> &[Option<ItemStack>] {
        &[]
    }
    /// A number below `below`, which is at least 1 (`worldObj.rand.nextInt`).
    fn random(&mut self, below: u32) -> u32;
}

/// The items of one pipe (`PipeTransportItems#travelingEntities`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemPipe {
    pub items: Vec<Travelling>,
    pub next_id: u32,
}

/// `PipeTransportItems#readjustSpeed` through the pipe's hook: gold accelerates, stone slows at half
/// a step, every other pipe slows by a full step. Speed never drops below `NORMAL_SPEED`.
pub fn readjust(pipe: Pipe, speed: f32) -> f32 {
    match pipe.material {
        // PipeItemsGold#readjustSpeed: doubles each tick up to 30 normal steps.
        Material::Gold => (speed.max(NORMAL_SPEED) * 2.0).min(NORMAL_SPEED * 30.0),
        // PipeItemsStone#readjustSpeed.
        Material::Stone => slow(speed, NORMAL_SPEED / 2.0),
        // PipeTransportItems#defaultReajustSpeed.
        _ => slow(speed, NORMAL_SPEED),
    }
}

/// `defaultReajustSpeed`: above normal, slow by `step`; never below normal.
fn slow(speed: f32, step: f32) -> f32 {
    let slowed = if speed > NORMAL_SPEED {
        speed - step
    } else {
        speed
    };
    slowed.max(NORMAL_SPEED)
}

impl ItemPipe {
    /// `PipeTransportItems#entityEntering`: an item comes in through the face `from`, at its entry
    /// face. The first tick readjusts its speed, as the Java does on entry.
    pub fn enter(&mut self, stack: ItemStack, from: Direction, speed: f32) {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.items.push(Travelling {
            id,
            stack,
            from,
            to: None,
            progress: 0.0,
            speed,
            toward_center: true,
            blacklist: vec![from],
            color: None,
        });
        if self.items.len() > GROUP_TRIGGER {
            self.group();
        }
    }

    /// `PipeTransportItems#reverseItem`: an inventory that took only part of an item sends the rest
    /// back through the face it left by. The glue hands the item back here with its stack reduced.
    pub fn reverse(&mut self, mut item: Travelling) {
        let back = item.to.take().unwrap_or(item.from);
        item.from = back;
        item.progress = 0.0;
        item.toward_center = true;
        if !item.blacklist.contains(&back) {
            item.blacklist.push(back);
        }
        self.items.push(item);
    }

    /// `PipeTransportItems#groupEntities`: an item merges into an earlier one of the same stack while
    /// the sum stays under the max stack size.
    fn group(&mut self) {
        let mut merged: Vec<Travelling> = Vec::with_capacity(self.items.len());
        for item in std::mem::take(&mut self.items) {
            let target = merged.iter_mut().find(|kept| {
                kept.stack.can_merge(&item.stack)
                    && kept.stack.count + item.stack.count < kept.stack.max_stack_size
            });
            match target {
                Some(kept) => kept.stack.count += item.stack.count,
                None => merged.push(item),
            }
        }
        self.items = merged;
    }

    /// `PipeTransportItems#moveSolids`: moves every item one tick. As it enters, an item picks its
    /// exit at random among the choices (`resolveDestination`); at the far face it leaves.
    pub fn tick(&mut self, pipe: Pipe, around: &mut dyn Around) -> Vec<Out> {
        let mut out = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        for mut item in std::mem::take(&mut self.items) {
            // Entry is progress 0, so this runs once per entry, as `entityEntering` does.
            if item.progress <= 0.0 {
                item.speed = readjust(pipe, item.speed);
                let exits = around.exits();
                let accepts = |side| around.accepts(side, &item.stack);
                let picks = choices(pipe, &item, exits, accepts, around.filters());
                item.to = match picks.len() as u32 {
                    0 => None,
                    n => picks.get(around.random(n) as usize).copied(),
                };
            }
            item.progress += item.speed;
            if item.toward_center {
                if item.progress < 0.5 {
                    kept.push(item);
                    continue;
                }
                item.progress = 0.5;
                item.toward_center = false;
                if pipe.material == Material::Void {
                    // PipeItemsVoid#centerReached and #drop: gone.
                } else if item.to.is_some() {
                    kept.push(item);
                } else {
                    out.push(Out::Drop(item));
                }
            } else if item.progress < 1.0 {
                kept.push(item);
            } else {
                item.progress = 1.0;
                match item.to {
                    Some(side) => out.push(Out::Leave { item, side }),
                    None => out.push(Out::Drop(item)),
                }
            }
        }
        self.items = kept;
        if self.items.len() > MAX_ITEMS {
            self.items.clear();
            out.push(Out::Explode);
        }
        out
    }
}
