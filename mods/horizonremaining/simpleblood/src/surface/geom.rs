//! `Direction`, `AABB`, and the vector helpers the surface classes share.

use crate::vec::{V3, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dir {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl Dir {
    pub const ALL: [Self; 6] = [Self::Down, Self::Up, Self::North, Self::South, Self::West, Self::East];
    /// `Direction.Plane.HORIZONTAL`
    pub const LEVEL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    pub fn step(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }
    pub fn vec(self) -> V3 {
        V3::of(self.step())
    }
    /// 0 x, 1 y, 2 z
    pub fn axis(self) -> usize {
        match self {
            Self::West | Self::East => 0,
            Self::Down | Self::Up => 1,
            Self::North | Self::South => 2,
        }
    }
    pub fn level(self) -> bool {
        self.axis() != 1
    }
    pub fn positive(self) -> bool {
        matches!(self, Self::Up | Self::South | Self::East)
    }
    pub fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::North => Self::South,
            Self::South => Self::North,
            Self::West => Self::East,
            Self::East => Self::West,
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "down" => Self::Down,
            "up" => Self::Up,
            "north" => Self::North,
            "south" => Self::South,
            "west" => Self::West,
            "east" => Self::East,
            _ => return None,
        })
    }
    /// `Direction.toYRot`
    pub fn y_rot(self) -> f64 {
        match self {
            Self::South => 0.0,
            Self::West => 90.0,
            Self::North => 180.0,
            Self::East => 270.0,
            // `(data2d & 3) * 90` with data2d -1
            Self::Down | Self::Up => 270.0,
        }
    }
    /// The nearest side of a slanted normal (`ModelFaces.facing`).
    pub fn nearest(n: V3) -> Self {
        let (ax, ay, az) = (n.x().abs(), n.y().abs(), n.z().abs());
        if ay >= ax && ay >= az {
            if n.y() > 0.0 { Self::Up } else { Self::Down }
        } else if ax >= az {
            if n.x() > 0.0 { Self::East } else { Self::West }
        } else if n.z() > 0.0 {
            Self::South
        } else {
            Self::North
        }
    }
    /// `BloodSurfaces.axisDirection`
    pub fn of_axis(d: V3) -> Self {
        if d.x() > 0.5 {
            Self::East
        } else if d.x() < -0.5 {
            Self::West
        } else if d.y() > 0.5 {
            Self::Up
        } else if d.y() < -0.5 {
            Self::Down
        } else if d.z() > 0.5 {
            Self::South
        } else {
            Self::North
        }
    }
}

pub fn beside(pos: [i32; 3], dir: Dir) -> [i32; 3] {
    let step = dir.step();
    std::array::from_fn(|i| pos[i] + step[i])
}

/// `BlockPos.asLong`
pub fn pos_long(p: [i32; 3]) -> i64 {
    (i64::from(p[0]) & 0x3FF_FFFF) << 38 | (i64::from(p[2]) & 0x3FF_FFFF) << 12 | i64::from(p[1]) & 0xFFF
}
/// `BlockPos.of`
pub fn pos_of(long: i64) -> [i32; 3] {
    [(long >> 38) as i32, (long << 52 >> 52) as i32, (long << 26 >> 38) as i32]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    pub const CUBE: Self = Self { min: [0.0; 3], max: [1.0; 3] };

    pub fn new(a: [f64; 6]) -> Self {
        Self { min: [a[0], a[1], a[2]], max: [a[3], a[4], a[5]] }
    }
    pub fn inflate(self, by: f64) -> Self {
        Self { min: self.min.map(|v| v - by), max: self.max.map(|v| v + by) }
    }
    /// `contains`: the far sides do not count.
    pub fn contains(&self, p: V3) -> bool {
        (0..3).all(|i| p.0[i] >= self.min[i] && p.0[i] < self.max[i])
    }
    pub fn intersects(&self, o: &Self) -> bool {
        (0..3).all(|i| self.min[i] < o.max[i] && self.max[i] > o.min[i])
    }
    pub fn union(self, o: Self) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(o.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(o.max[i])),
        }
    }
    pub fn size(&self, axis: usize) -> f64 {
        self.max[axis] - self.min[axis]
    }
    pub fn center(&self) -> V3 {
        V3(std::array::from_fn(|i| self.min[i] + (self.max[i] - self.min[i]) * 0.5))
    }
    pub fn shifted(self, by: V3) -> Self {
        Self { min: std::array::from_fn(|i| self.min[i] + by.0[i]), max: std::array::from_fn(|i| self.max[i] + by.0[i]) }
    }
    /// How far a point lies past the box, along every axis but `skip`.
    pub fn outside(&self, p: V3, skip: usize) -> f64 {
        (0..3).filter(|&i| i != skip).map(|i| (self.min[i] - p.0[i]).max(p.0[i] - self.max[i]).max(0.0)).sum()
    }
    /// `AABB.clip`: where the way in crosses a side, and which one.
    pub fn clip(&self, from: V3, to: V3) -> Option<(f64, Dir)> {
        let d = to - from;
        let mut best: Option<(f64, Dir)> = None;
        for axis in 0..3 {
            let along = d.0[axis];
            if along.abs() < 1.0e-7 {
                continue;
            }
            let (plane, dir) = if along > 0.0 {
                (self.min[axis], [Dir::West, Dir::Down, Dir::North][axis])
            } else {
                (self.max[axis], [Dir::East, Dir::Up, Dir::South][axis])
            };
            let t = (plane - from.0[axis]) / along;
            if !(t > 0.0 && t < best.map_or(1.0, |b| b.0)) {
                continue;
            }
            let inside = (0..3).filter(|&i| i != axis).all(|i| {
                let c = from.0[i] + d.0[i] * t;
                c > self.min[i] - 1.0e-7 && c < self.max[i] + 1.0e-7
            });
            if inside {
                best = Some((t, dir));
            }
        }
        best
    }
}

/// `VoxelShape.clip` on a block's boxes: the point, the side, and whether the way began inside.
pub fn clip_boxes(boxes: &[Aabb], from: V3, to: V3) -> Option<(V3, Dir, bool)> {
    let d = to - from;
    if boxes.is_empty() || d.length_sqr() < 1.0e-7 {
        return None;
    }
    let start = from + d * 0.001;
    if boxes.iter().any(|b| b.contains(start)) {
        // `Direction.getApproximateNearest(delta).getOpposite()`
        let (ax, ay, az) = (d.x().abs(), d.y().abs(), d.z().abs());
        let towards = if ay >= ax && ay >= az {
            if d.y() > 0.0 { Dir::Up } else { Dir::Down }
        } else if az >= ax {
            if d.z() > 0.0 { Dir::South } else { Dir::North }
        } else if d.x() > 0.0 {
            Dir::East
        } else {
            Dir::West
        };
        return Some((start, towards.opposite(), true));
    }
    let mut best: Option<(f64, Dir)> = None;
    for b in boxes {
        if let Some(hit) = b.clip(from, to)
            && best.is_none_or(|b| hit.0 < b.0)
        {
            best = Some(hit);
        }
    }
    best.map(|(t, dir)| (from + d * t, dir, false))
}

/// Does one side of the shape fill the whole square (`Block.isFaceFull`)?
pub fn face_full(boxes: &[Aabb], dir: Dir) -> bool {
    let axis = dir.axis();
    let on_side: Vec<&Aabb> = boxes
        .iter()
        .filter(|b| if dir.positive() { b.max[axis] >= 1.0 - 1.0e-7 } else { b.min[axis] <= 1.0e-7 })
        .collect();
    covers_square(&on_side, axis)
}

fn covers_square(boxes: &[&Aabb], axis: usize) -> bool {
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let cuts = |k: usize| {
        let mut c: Vec<f64> = boxes.iter().flat_map(|x| [x.min[k], x.max[k]]).map(|v| v.clamp(0.0, 1.0)).collect();
        c.extend([0.0, 1.0]);
        c.sort_by(f64::total_cmp);
        c.dedup_by(|x, y| (*x - *y).abs() < 1.0e-7);
        c
    };
    let (ca, cb) = (cuts(a), cuts(b));
    ca.windows(2).all(|u| {
        cb.windows(2).all(|v| {
            let (p, q) = ((u[0] + u[1]) / 2.0, (v[0] + v[1]) / 2.0);
            boxes.iter().any(|x| p >= x.min[a] && p <= x.max[a] && q >= x.min[b] && q <= x.max[b])
        })
    })
}

/// `Block.isShapeFullBlock`
pub fn full_block(boxes: &[Aabb]) -> bool {
    if boxes.iter().any(|b| (0..3).any(|i| b.min[i] < -1.0e-7 || b.max[i] > 1.0 + 1.0e-7)) {
        return false;
    }
    if boxes.iter().any(|b| (0..3).all(|i| b.min[i] <= 1.0e-7 && b.max[i] >= 1.0 - 1.0e-7)) {
        return true;
    }
    if boxes.is_empty() {
        return false;
    }
    // each layer between two heights must be covered
    let mut ys: Vec<f64> = boxes.iter().flat_map(|b| [b.min[1], b.max[1]]).chain([0.0, 1.0]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|x, y| (*x - *y).abs() < 1.0e-7);
    ys.windows(2).all(|y| {
        let mid = (y[0] + y[1]) / 2.0;
        let layer: Vec<&Aabb> = boxes.iter().filter(|b| b.min[1] <= mid && b.max[1] >= mid).collect();
        covers_square(&layer, 1)
    })
}

/// `SurfaceRenderer.swing`: `p` turned about the axis `k`.
pub fn swing(p: V3, k: V3, angle: f64) -> V3 {
    let (c, s) = (angle.cos(), angle.sin());
    let across = k.cross(p);
    p * c + across * s + k * (k.dot(p) * (1.0 - c))
}

pub fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

pub const NO: V3 = v3(0.0, 0.0, 0.0);

/// `BlockGetter.traverseBlocks`
pub fn traverse<T>(from: V3, to: V3, mut see: impl FnMut([i32; 3]) -> Option<T>) -> Option<T> {
    if from == to {
        return None;
    }
    let lerp = |t: f64, a: V3, b: V3| a + (b - a) * t;
    let (end, start) = (lerp(-1.0e-7, to, from), lerp(-1.0e-7, from, to));
    let mut at = start.block();
    if let Some(hit) = see(at) {
        return Some(hit);
    }
    let d = end - start;
    let sign = d.0.map(|v| if v > 0.0 { 1i32 } else if v < 0.0 { -1 } else { 0 });
    let step: [f64; 3] = std::array::from_fn(|i| if sign[i] == 0 { f64::MAX } else { f64::from(sign[i]) / d.0[i] });
    let mut next: [f64; 3] = std::array::from_fn(|i| {
        let frac = start.0[i] - start.0[i].floor();
        step[i] * if sign[i] > 0 { 1.0 - frac } else { frac }
    });
    while next.iter().any(|&t| t <= 1.0) {
        let axis = if next[0] < next[1] {
            if next[0] < next[2] { 0 } else { 2 }
        } else if next[1] < next[2] {
            1
        } else {
            2
        };
        at[axis] += sign[axis];
        next[axis] += step[axis];
        if let Some(hit) = see(at) {
            return Some(hit);
        }
    }
    None
}
