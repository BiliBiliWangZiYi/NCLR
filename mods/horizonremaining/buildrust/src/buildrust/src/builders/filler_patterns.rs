//! The filler's patterns (`FillerRegistry`, `FillerFillAll`, `FillerFlattener`, `FillerRemover`, `FillerFillWalls`, `FillerFillPyramid`, `FillerFillStairs`).

use serde::{Deserialize, Serialize};

/// `amq.ao` in the recipes, read as the brick block (inferred from the field, not checked in game).
const BRICK: &str = "minecraft:bricks";
/// `amq.P` in the recipes, read as glass (inferred from the field, not checked in game).
const GLASS: &str = "minecraft:glass";

const B: Option<&str> = Some(BRICK);
const G: Option<&str> = Some(GLASS);
const N: Option<&str> = None;

/// The 3x3 shapes of `BuildRustBuilders.loadRecipes`, in the order they are registered.
const RECIPES: [(Pattern, [Option<&str>; 9]); 6] = [
    (Pattern::FillAll, [B, B, B, B, B, B, B, B, B]),
    (Pattern::Flattener, [N, N, N, G, G, G, B, B, B]),
    (Pattern::Remover, [G, G, G, G, G, G, G, G, G]),
    (Pattern::FillWalls, [B, B, B, B, N, B, B, B, B]),
    (Pattern::FillPyramid, [N, N, N, N, B, N, B, B, B]),
    (Pattern::FillStairs, [N, N, B, N, B, B, B, B, B]),
];

/// One of the six filler patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    FillAll,
    Flattener,
    Remover,
    FillWalls,
    FillPyramid,
    FillStairs,
}

/// What the filler sees at a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// Air.
    Empty,
    /// Fluid or plant: the filler builds over it (`isSoftBlock`).
    Soft,
    /// Solid and breakable.
    Solid,
    /// Protected: the pattern stops (`canChangeBlock`).
    Unbreakable,
}

impl Cell {
    fn soft(self) -> bool {
        matches!(self, Self::Empty | Self::Soft)
    }
}

/// The next thing a pattern does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Put the stack on this soft block.
    Place([i32; 3]),
    /// Break this solid block.
    Break([i32; 3]),
    /// Nothing is left to do.
    Done,
}

/// The pattern the 3x3 grid of item ids picks (`FillerRegistry.findMatchingRecipe`); none if no shape matches.
pub fn from_grid(grid: &[Option<&str>; 9]) -> Option<Pattern> {
    RECIPES
        .iter()
        .find(|(_, shape)| shape == grid)
        .map(|(pattern, _)| *pattern)
}

impl Pattern {
    /// `iteratePattern`: the next block of the box `area` to act on, in the original's order. `base` is the filler's own position and `at` reads a block.
    pub fn next(
        self,
        base: [i32; 3],
        area: ([i32; 3], [i32; 3]),
        at: &dyn Fn([i32; 3]) -> Cell,
    ) -> Step {
        let (lo, hi) = area;
        match self {
            Self::FillAll => fill(lo, hi, at).map_or(Step::Done, Step::Place),
            Self::Flattener => flatten(lo, hi, at),
            Self::Remover => topmost_solid(lo, hi, at).map_or(Step::Done, Step::Break),
            Self::FillWalls => walls(lo, hi, at),
            Self::FillPyramid => pyramid(base, lo, hi, at),
            Self::FillStairs => stairs(base, lo, hi, at),
        }
    }
}

/// `FillerPattern.fill`: the first soft block of the box in y, x, z order; none if an unbreakable block comes first.
fn fill(lo: [i32; 3], hi: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell) -> Option<[i32; 3]> {
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let p = [x, y, z];
                match at(p) {
                    Cell::Unbreakable => return None,
                    cell if cell.soft() => return Some(p),
                    _ => {}
                }
            }
        }
    }
    None
}

/// `FillerPattern.empty`: the last solid block of the highest layer that has one, scanning down from `hi`; none if the box is clear or an unbreakable block comes first.
fn topmost_solid(lo: [i32; 3], hi: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell) -> Option<[i32; 3]> {
    for y in (lo[1]..=hi[1]).rev() {
        let mut found = None;
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let p = [x, y, z];
                match at(p) {
                    Cell::Unbreakable => return None,
                    cell if !cell.soft() => found = Some(p),
                    _ => {}
                }
            }
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

/// `FillerFillWalls.iteratePattern`: the six faces of the box, floor first.
fn walls(lo: [i32; 3], hi: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell) -> Step {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    [
        ([x0, y0, z0], [x1, y0, z1]),
        ([x0, y0, z0], [x0, y1, z1]),
        ([x0, y0, z0], [x1, y1, z0]),
        ([x1, y0, z0], [x1, y1, z1]),
        ([x0, y0, z1], [x1, y1, z1]),
        ([x0, y1, z0], [x1, y1, z1]),
    ]
    .iter()
    .find_map(|&(a, b)| fill(a, b, at))
    .map_or(Step::Done, Step::Place)
}

/// `FillerFillPyramid.iteratePattern`: square rings from the filler's side inwards, one fill per ring.
fn pyramid(base: [i32; 3], lo: [i32; 3], hi: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell) -> Step {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    let size_x = x1 - x0 + 1;
    let size_z = z1 - z0 + 1;
    let step_y = if base[1] <= y0 { 1 } else { -1 };
    let mut height = if step_y == 1 { y0 } else { y1 };
    let mut step = 0;
    while step <= size_x / 2 && step <= size_z / 2 && height >= y0 && height <= y1 {
        if let Some(p) = fill(
            [x0 + step, height, z0 + step],
            [x1 - step, height, z1 - step],
            at,
        ) {
            return Step::Place(p);
        }
        step += 1;
        height += step_y;
    }
    Step::Done
}

/// `FillerFillStairs.iteratePattern`: each layer one step narrower, set in from the side the filler is on.
fn stairs(base: [i32; 3], lo: [i32; 3], hi: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell) -> Step {
    let [x_min, y_min, z_min] = lo;
    let [x_max, y_max, z_max] = hi;
    let size_x = x_max - x_min + 1;
    let size_z = z_max - z_min + 1;
    let (mut height, height_step) = if base[1] <= y_min {
        (y_min, 1)
    } else {
        (y_max, -1)
    };
    // The side the filler is beside: west, east, north, south.
    let side = match base {
        [bx, _, _] if bx == x_min - 1 => Some(0),
        [bx, _, _] if bx == x_max + 1 => Some(1),
        [_, _, bz] if bz == z_min - 1 => Some(2),
        [_, _, bz] if bz == z_max + 1 => Some(3),
        _ => None,
    };
    let mut steps = [0; 4];
    let (mut x, mut z, mut dim_x, mut dim_z, mut diag_x, mut diag_z) = (0, 0, 0, 0, 0, 0);
    if let Some(side) = side {
        steps[side] = 1;
    } else {
        if base[0] <= x_min {
            x = x_min;
        } else if base[0] >= x_max {
            x = x_max;
        }
        if base[2] <= z_min {
            z = z_min;
        } else if base[2] >= z_max {
            z = z_max;
        }
        (diag_x, dim_x, diag_z, dim_z) = if height_step == 1 {
            (-1, size_x - 1, -1, size_z - 1)
        } else {
            (1, 0, 1, 0)
        };
    }

    let (mut x1, mut x2, mut z1, mut z2) = (x_min, x_max, z_min, z_max);
    if height_step == -1 {
        if steps[0] == 1 {
            x1 = x_max - size_x + 1;
            x2 = x1;
        }
        if steps[1] == 1 {
            x2 = x_min + size_x - 1;
            x1 = x2;
        }
        if steps[2] == 1 {
            z1 = z_max - size_z + 1;
            z2 = z1;
        }
        if steps[3] == 1 {
            z2 = z_min + size_z - 1;
            z1 = z2;
        }
    }

    if side.is_some() {
        while x2 - x1 + 1 > 0
            && z2 - z1 + 1 > 0
            && x2 - x1 < size_x
            && z2 - z1 < size_z
            && height >= y_min
            && height <= y_max
        {
            if let Some(p) = fill([x1, height, z1], [x2, height, z2], at) {
                return Step::Place(p);
            }
            if height_step == 1 {
                x1 += steps[0];
                x2 -= steps[1];
                z1 += steps[2];
                z2 -= steps[3];
            } else {
                x2 += steps[0];
                x1 -= steps[1];
                z2 += steps[2];
                z1 -= steps[3];
            }
            height += height_step;
        }
    } else {
        while dim_x >= 0
            && dim_x < size_x
            && dim_z >= 0
            && dim_z < size_z
            && height >= y_min
            && height <= y_max
        {
            if height_step == 1 {
                if base[0] >= x_max {
                    x1 = x - size_x + 1;
                    x2 = x1 + dim_x;
                } else {
                    x2 = x + size_x - 1;
                    x1 = x2 - dim_x;
                }
                if base[2] >= z_max {
                    z1 = z - size_z + 1;
                    z2 = z1 + dim_z;
                } else {
                    z2 = z + size_z - 1;
                    z1 = z2 - dim_z;
                }
            } else {
                if base[0] <= x_min {
                    x1 = x;
                    x2 = x1 + dim_x;
                } else {
                    x2 = x;
                    x1 = x2 - dim_x;
                }
                if base[2] <= z_min {
                    z1 = z;
                    z2 = z1 + dim_z;
                } else {
                    z2 = z;
                    z1 = z2 - dim_z;
                }
            }
            if let Some(p) = fill([x1, height, z1], [x2, height, z2], at) {
                return Step::Place(p);
            }
            dim_x += diag_x;
            dim_z += diag_z;
            height += height_step;
        }
    }
    Step::Done
}

/// `FillerFlattener.iteratePattern`: fills the lowest reachable soft block under the box, column by column; once nothing is left below, clears the solid blocks in the box up to y 256.
fn flatten(lo: [i32; 3], hi: [i32; 3], at: &dyn Fn([i32; 3]) -> Cell) -> Step {
    let width = (hi[0] - lo[0] + 1).max(0) as usize;
    let depth = (hi[2] - lo[2] + 1).max(0) as usize;
    // A column is blocked once a solid block stops the fill from reaching below it.
    let mut blocked = vec![false; width * depth];
    let mut last = None;
    for y in (0..lo[1]).rev() {
        let mut found = false;
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                let p = [x, y, z];
                let cell = at(p);
                if cell == Cell::Unbreakable {
                    return Step::Done;
                }
                let column = (x - lo[0]) as usize * depth + (z - lo[2]) as usize;
                let Some(seen) = blocked.get_mut(column) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                if cell.soft() {
                    found = true;
                    last = Some(p);
                } else {
                    *seen = true;
                }
            }
        }
        if !found {
            break;
        }
    }
    if let Some(p) = last {
        return Step::Place(p);
    }
    topmost_solid(lo, [hi[0], 256, hi[2]], at).map_or(Step::Done, Step::Break)
}
