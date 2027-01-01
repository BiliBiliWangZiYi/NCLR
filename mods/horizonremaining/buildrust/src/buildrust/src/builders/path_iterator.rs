//! The path iterator (`TileBuilder.PathIterator`): the places along a path marker's path where a builder stamps its blueprint.

use super::architect::{Blueprint, Dir};
use super::builder::{turns, Around, Builder};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// A box's min and max corners, inclusive (`BptBuilderBase.getBoundingBox`).
pub type Area = ([i32; 3], [i32; 3]);

/// Whether two boxes overlap, edges included (`PathIterator.collision`).
pub fn collision(left: Area, right: Area) -> bool {
    (0..3).all(|i| left.0[i] <= right.1[i] && left.1[i] >= right.0[i])
}

/// The box a blueprint covers placed at `at` (`xMin` .. `zMax`).
pub fn bounds(bp: &Blueprint, at: [i32; 3]) -> Area {
    let min = [0, 1, 2].map(|i| at[i] - bp.anchor[i]);
    let max = [0, 1, 2].map(|i| min[i] + bp.size[i] - 1);
    (min, max)
}

/// One straight segment of a path: the walk from the last node to `to`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathIterator {
    /// The node this segment runs to (`to`).
    pub to: [i32; 3],
    /// Where the walk is, in float blocks (`ix`, `iy`, `iz`).
    pub at: [f32; 3],
    /// The step per call: the direction divided by its length and by ten (`cx`, `cy`, `cz`).
    pub step: [f64; 3],
    /// The way a placed blueprint faces (`o`).
    pub dir: Dir,
    /// The squared distance to `to` at the last place (`lastDistance`).
    pub last: f64,
    /// The box of the last blueprint placed (`oldBoundingBox`).
    pub old_box: Option<Area>,
    /// The nodes after `to` (`currentIterator`).
    pub rest: VecDeque<[i32; 3]>,
}

impl PathIterator {
    /// The constructor: the segment from `from` to the next node of `path`; None when no node is left.
    pub fn new(from: [i32; 3], mut path: VecDeque<[i32; 3]>) -> Option<Self> {
        let to = path.pop_front()?;
        let d = [0, 1, 2].map(|i| f64::from(to[i] - from[i]));
        let size = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        // the placed blueprint faces the axis the segment runs along most
        let dir = if d[0].abs() > d[2].abs() {
            if d[0] > 0.0 {
                Dir::East
            } else {
                Dir::West
            }
        } else if d[2] > 0.0 {
            Dir::South
        } else {
            Dir::North
        };
        let mut it = PathIterator {
            to,
            at: from.map(|v| v as f32),
            step: d.map(|v| v / size / 10.0),
            dir,
            last: 0.0,
            old_box: None,
            rest: path,
        };
        it.last = it.distance();
        Some(it)
    }

    /// The squared distance from the walk to `to`, in float as the original computes it.
    fn distance(&self) -> f64 {
        let sq = |i: usize| {
            let e = self.at[i] - self.to[i] as f32;
            e * e
        };
        f64::from(sq(0) + sq(1) + sq(2))
    }

    /// `next`: the next builder along the segment, or None where the segment ends (the walk moves away from `to`).
    /// A place whose box overlaps the last one is skipped.
    pub fn next(&mut self, bp: &Blueprint, around: &dyn Around) -> Option<Builder> {
        let placed = bp.turned(turns(self.dir));
        loop {
            // Math.round: floor(x + 0.5)
            let at = self.at.map(|v| (v + 0.5).floor() as i32);
            let area = bounds(&placed, at);
            let free = match self.old_box {
                None => true,
                Some(old) => !collision(old, area),
            };
            if free {
                self.old_box = Some(area);
                return Some(Builder::new(&placed, at, around));
            }
            // a tenth of a block per call
            let here = self.at;
            self.at = [0, 1, 2].map(|i| (f64::from(here[i]) + self.step[i]) as f32);
            let d = self.distance();
            if d > self.last {
                return None;
            }
            self.last = d;
        }
    }

    /// `iterate`: the segment from `to` on, keeping the last box; None when the path has no node left.
    pub fn iterate(self) -> Option<Self> {
        let mut next = Self::new(self.to, self.rest)?;
        next.old_box = self.old_box;
        Some(next)
    }
}
