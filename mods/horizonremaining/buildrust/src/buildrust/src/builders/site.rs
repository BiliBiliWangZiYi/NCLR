//! The builder block (`TileBuilder`) and its robot (`EntityRobot`): which blueprint goes where, and how fast.

use super::architect::{Blueprint, Cell, Dir};
use super::builder::{turns, Act, Around, Builder, Stack, STEP_MJ};
use super::path_iterator::{bounds, Area, PathIterator};
use crate::power::{self, Power};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

pub const ID: &str = "buildrust:builder";
/// The steps the robot has waiting at most.
const MAX_TARGETS: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    /// The path the blueprint is built along, from the builder itself; empty without path markers.
    pub path: Vec<[i32; 3]>,
    pub done: bool,
    /// The number of the blueprint in slot 0.
    item: Option<u32>,
    /// The steps paid for that the robot hasn't done yet.
    queue: VecDeque<Act>,
    wait: usize,
    /// The box being built, for its outline.
    pub area: Option<Area>,
    /// The game time of the last step paid for (`SafeTimeTracker`): a step once per latency.
    #[serde(default)]
    pub work_at: i64,
    #[serde(skip)]
    build: Option<Builder>,
    #[serde(skip)]
    walk: Option<PathIterator>,
}

impl Site {
    pub fn new(path: Vec<[i32; 3]>) -> Self {
        Self {
            path,
            done: true,
            item: None,
            queue: VecDeque::new(),
            wait: 0,
            area: None,
            work_at: 0,
            build: None,
            walk: None,
        }
    }

    /// The block the robot works on.
    pub fn target(&self) -> Option<[i32; 3]> {
        match self.queue.front()? {
            Act::Break(pos) | Act::Place { pos, .. } => Some(*pos),
            _ => None,
        }
    }

    /// `iterateBpt`: the next blueprint along the path, or the only one.
    fn iterate(&mut self, bp: &Blueprint, at: [i32; 3], front: Dir, around: &dyn Around) {
        if self.path.len() > 1 {
            let start =
                || PathIterator::new(self.path[0], self.path[1..].iter().copied().collect());
            let mut walk = self.walk.take().or_else(start);
            self.build = walk.as_mut().and_then(|walk| walk.next(bp, around));
            if self.build.is_none() {
                walk = walk.and_then(PathIterator::iterate);
            }
            self.area = walk.as_ref().and_then(|walk| walk.old_box);
            self.done = walk.is_none();
            self.walk = walk;
        } else if self.build.take().is_some() {
            self.done = true;
        } else {
            let placed = bp.turned(turns(front.opposite()));
            self.area = Some(bounds(&placed, at));
            self.build = Some(Builder::new(&placed, at, around));
        }
    }

    /// One tick: plans a step while there is power, and says which one the robot does now. `item` is the number and
    /// the blueprint of what is in slot 0; the materials a step needs are taken from `stock` as it is planned.
    pub fn tick(
        &mut self,
        item: (Option<u32>, Option<&Blueprint>),
        (at, front): ([i32; 3], Dir),
        power: &mut Power,
        now: i64,
        around: &dyn Around,
        stock: &mut [Option<Stack>],
    ) -> Option<Act> {
        if self.item != item.0 {
            *self = Self {
                item: item.0,
                done: false,
                ..Self::new(std::mem::take(&mut self.path))
            };
        }
        let bp = item.1?;
        if !self.done && self.queue.len() < MAX_TARGETS {
            let over = self.build.as_ref().is_none_or(|build| build.done);
            // After a reload the steps that were waiting come first: the new plan would hold them again.
            if over && (self.build.is_some() || self.queue.is_empty()) {
                self.iterate(bp, at, front, around);
            }
            // `doWork` runs once per latency, and only with the MJ for a step (`PowerProvider.update`).
            let ready =
                power.stored >= STEP_MJ && power::due(&mut self.work_at, now, power::latency(ID));
            if let Some(build) = self.build.as_mut().filter(|build| !build.done && ready) {
                std::mem::swap(&mut build.power, power);
                let act = build.tick(around, stock);
                std::mem::swap(&mut build.power, power);
                if matches!(act, Act::Break(_) | Act::Place { .. }) {
                    self.queue.push_back(act);
                }
            }
        }
        if self.done && self.queue.is_empty() {
            self.area = None;
        }
        // `EntityRobot.updateWait`: the more is waiting, the faster it goes.
        if self.queue.is_empty() {
            return None;
        }
        if self.wait == 0 {
            self.wait = MAX_TARGETS + 2 - self.queue.len();
        } else {
            self.wait -= 1;
        }
        if self.wait > 0 {
            return None;
        }
        self.queue.pop_front()
    }

    /// `neededItems`: what the blocks still to be placed take, the most needed first.
    pub fn needs(&self) -> Vec<(String, u32)> {
        let mut counts = BTreeMap::new();
        let build = self.build.iter();
        for target in build.flat_map(|build| build.primary.iter().chain(&build.secondary)) {
            if let Cell::Block(block) = &target.cell {
                for item in &block.needs {
                    *counts.entry(item.clone()).or_insert(0) += 1;
                }
            }
        }
        let mut needs: Vec<_> = counts.into_iter().collect();
        needs.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        needs
    }

    /// `powerRequest`: whether it takes any power.
    pub fn wants_power(&self) -> bool {
        self.build.is_some() && !self.done
    }
}
