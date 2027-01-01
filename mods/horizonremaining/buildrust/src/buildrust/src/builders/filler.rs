//! The filler (`TileFiller`): runs its pattern, 25 MJ a block.

use super::filler_patterns::{from_grid, Cell, Pattern, Step};
use crate::power::Power;
use serde::{Deserialize, Serialize};

pub const ID: &str = "buildrust:filler";
/// What one block costs (`doWork`).
pub const STEP_MJ: f32 = 25.0;

/// What the caller does for this step; it applies it, then ticks again while it gets `Place` or `Break`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Idle,
    Place([i32; 3]),
    Break([i32; 3]),
    /// The pattern has finished.
    Done,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Filler {
    #[serde(skip)]
    pub power: Power,
    /// What the grid's recipe picked; none while it picks nothing.
    pub pattern: Option<Pattern>,
    /// The box the markers gave, once it is known.
    pub area: Option<([i32; 3], [i32; 3])>,
    pub done: bool,
    /// The game time of the last `doWork` (`SafeTimeTracker`): a run once per latency.
    #[serde(default)]
    pub work_at: i64,
}

impl Filler {
    /// `computeRecipe`: a new pattern starts it again; no pattern means it is done.
    pub fn set_recipe(&mut self, grid: &[Option<&str>; 9]) {
        let pattern = from_grid(grid);
        if pattern != self.pattern {
            self.pattern = pattern;
            self.done = pattern.is_none();
        }
    }

    /// `q_` and `doWork`: the step for the block at `base` (the filler's own position), paid for in MJ. A placement needs `has_stack`.
    pub fn tick(&mut self, base: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell, has_stack: bool) -> Act {
        let Some(area) = self.area else {
            self.done = true;
            return Act::Idle;
        };
        let Some(pattern) = self.pattern.filter(|_| !self.done) else {
            return Act::Idle;
        };
        let act = match pattern.next(base, area, at) {
            Step::Done => {
                self.done = true;
                return Act::Done;
            }
            Step::Place(p) if has_stack => Act::Place(p),
            Step::Place(_) => return Act::Idle,
            Step::Break(p) => Act::Break(p),
        };
        if self.power.spend(STEP_MJ, STEP_MJ) >= STEP_MJ {
            act
        } else {
            Act::Idle
        }
    }
}
