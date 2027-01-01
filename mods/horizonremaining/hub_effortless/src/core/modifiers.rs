//! Build modifiers: Mirror, Array and Radial Mirror (`buildmodifier/*` in the original), applied
//! to a shape's blocks after the build mode made them, in the original's order: array, then
//! mirror, then radial mirror.
//!
//! Pure math like `shapes`: the client draws the result as the preview, the server works it out
//! again from the same settings (sent with the build) and checks them against its limits.
//!
//! Each copy comes with the transform that made it ([`Xf`]), so a block that turns (stairs, logs,
//! furnaces) can be turned the same way (`orient::transform`).

use super::shapes::{bounds, P};

/// Most copies an array makes, and most slices a radial mirror cuts.
pub const MAX_COPIES: u8 = 8;
/// Most a modifier's centre may be from the player's eye, beyond the build reach.
pub const CENTER_SLACK: i32 = 16;

/// What made a copy: mirrored along these axes, then turned `turn` steps of `slices` (a full
/// turn) clockwise seen from above (south → west → north → east).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Xf {
    pub flip_x: bool,
    pub flip_y: bool,
    pub flip_z: bool,
    pub turn: u8,
    pub slices: u8,
}

impl Xf {
    /// Quarter turns clockwise, when the turn is a whole number of them (else None: the block
    /// keeps its state).
    pub fn quarter_turns(&self) -> Option<u8> {
        if self.turn == 0 || self.slices == 0 {
            return Some(0);
        }
        let deg = 360 * self.turn as u32 / self.slices as u32;
        (360 * self.turn as u32 % self.slices as u32 == 0 && deg % 90 == 0).then_some((deg / 90 % 4) as u8)
    }
}

/// The modifier settings of one build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Mirror planes: bit 0 x, bit 1 y, bit 2 z (0: no mirror).
    pub mirror: u8,
    /// Copies of the array, the shape itself included (0 or 1: no array).
    pub array: u8,
    /// One array step.
    pub offset: P,
    /// Slices of the radial mirror (0 or 1: none).
    pub radial: u8,
    /// Twice the centre of the mirror and the radial mirror (so it can sit on a block's middle,
    /// odd, or on its edge, even).
    pub center2: P,
}

impl Modifiers {
    pub fn any(&self) -> bool {
        self.mirror & 7 != 0 || self.array > 1 || self.radial > 1
    }

    /// Whether a mirror or radial mirror needs the centre.
    pub fn uses_center(&self) -> bool {
        self.mirror & 7 != 0 || self.radial > 1
    }

    /// `m=<mirror>,<array>,<ox>,<oy>,<oz>,<radial>,<cx2>,<cy2>,<cz2>`.
    pub fn encode(&self) -> String {
        let [ox, oy, oz] = self.offset;
        let [cx, cy, cz] = self.center2;
        format!("m={},{},{ox},{oy},{oz},{},{cx},{cy},{cz}", self.mirror & 7, self.array, self.radial)
    }

    pub fn decode(s: &str) -> Option<Modifiers> {
        let v: Vec<i64> = s.strip_prefix("m=")?.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [mirror, array, ox, oy, oz, radial, cx, cy, cz]: [i64; 9] = v.try_into().ok()?;
        let small = |n: i64| (0..=MAX_COPIES as i64).contains(&n);
        let coord = |n: i64| n.abs() <= 60_000_000;
        if !(0..=7).contains(&mirror) || !small(array) || !small(radial) {
            return None;
        }
        if ![ox, oy, oz].iter().all(|n| n.abs() <= 1024) || ![cx, cy, cz].iter().all(|n| coord(*n)) {
            return None;
        }
        Some(Modifiers {
            mirror: mirror as u8,
            array: array as u8,
            offset: [ox as i32, oy as i32, oz as i32],
            radial: radial as u8,
            center2: [cx as i32, cy as i32, cz as i32],
        })
    }
}

/// The array step along the horizontal direction a yaw faces: the shape's size that way plus
/// `gap` (so copies sit side by side, `gap` blocks apart).
pub fn array_step(blocks: &[P], yaw: f32, gap: i32) -> P {
    let Some((lo, hi)) = bounds(blocks) else { return [0, 0, 0] };
    let dir: P = match ((yaw as f64 / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
        0 => [0, 0, 1],
        1 => [-1, 0, 0],
        2 => [0, 0, -1],
        _ => [1, 0, 0],
    };
    let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
    [dir[0] * (size[0] + gap), 0, dir[2] * (size[2] + gap)]
}

fn mirror_axis(p: P, axis: usize, c2: i32) -> P {
    // Block b spans [b, b+1]; across the plane at c2/2 it spans [c2-b-1, c2-b].
    let mut q = p;
    q[axis] = c2 - p[axis] - 1;
    q
}

fn turn(p: P, c2: P, step: u8, slices: u8) -> P {
    if step == 0 {
        return p;
    }
    let a = std::f64::consts::TAU * step as f64 / slices as f64;
    let (s, c) = a.sin_cos();
    let (cx, cz) = (c2[0] as f64 / 2.0, c2[2] as f64 / 2.0);
    let (dx, dz) = (p[0] as f64 + 0.5 - cx, p[2] as f64 + 0.5 - cz);
    // Clockwise seen from above: +z (south) goes to -x (west).
    let x = cx + dx * c - dz * s;
    let z = cz + dx * s + dz * c;
    // Rounded off float noise first, so exact quarter turns land on whole blocks.
    let snap = |v: f64| ((v * 1e6).round() / 1e6).floor() as i32;
    [snap(x), p[1], snap(z)]
}

/// The shape's blocks with every copy the modifiers make, each with its transform; the shape
/// itself first, and no position twice (the first copy to reach it keeps it).
pub fn apply(blocks: &[P], m: &Modifiers) -> Vec<(P, Xf)> {
    let mut out: Vec<(P, Xf)> = blocks.iter().map(|p| (*p, Xf::default())).collect();
    if m.array > 1 {
        let base = out.clone();
        for i in 1..m.array as i32 {
            let d = [m.offset[0] * i, m.offset[1] * i, m.offset[2] * i];
            out.extend(base.iter().map(|(p, x)| ([p[0] + d[0], p[1] + d[1], p[2] + d[2]], *x)));
        }
    }
    for (axis, bit) in [(0usize, 1u8), (1, 2), (2, 4)] {
        if m.mirror & bit == 0 {
            continue;
        }
        let mirrored: Vec<(P, Xf)> = out
            .iter()
            .map(|(p, x)| {
                let mut x = *x;
                match axis {
                    0 => x.flip_x = !x.flip_x,
                    1 => x.flip_y = !x.flip_y,
                    _ => x.flip_z = !x.flip_z,
                }
                (mirror_axis(*p, axis, m.center2[axis]), x)
            })
            .collect();
        out.extend(mirrored);
    }
    if m.radial > 1 {
        let base = out.clone();
        for step in 1..m.radial {
            out.extend(base.iter().map(|(p, x)| {
                let mut x = *x;
                x.turn = step;
                x.slices = m.radial;
                (turn(*p, m.center2, step, m.radial), x)
            }));
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|(p, _)| seen.insert(*p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ps(v: &[(P, Xf)]) -> Vec<P> {
        let mut p: Vec<P> = v.iter().map(|(p, _)| *p).collect();
        p.sort();
        p
    }

    #[test]
    fn nothing_changes_without_modifiers() {
        let b = vec![[1, 2, 3], [4, 5, 6]];
        let m = Modifiers::default();
        assert!(!m.any());
        assert_eq!(ps(&apply(&b, &m)), vec![[1, 2, 3], [4, 5, 6]]);
    }

    #[test]
    fn mirror_on_a_block_middle_and_edge() {
        // Centre on block 10's middle (c2 = 21): 12 ↔ 8, 10 stays.
        let m = Modifiers { mirror: 1, center2: [21, 0, 0], ..Default::default() };
        assert_eq!(ps(&apply(&[[12, 0, 0]], &m)), vec![[8, 0, 0], [12, 0, 0]]);
        assert_eq!(ps(&apply(&[[10, 0, 0]], &m)), vec![[10, 0, 0]]);
        // Centre on the edge between 9 and 10 (c2 = 20): 10 ↔ 9.
        let m = Modifiers { mirror: 1, center2: [20, 0, 0], ..Default::default() };
        assert_eq!(ps(&apply(&[[10, 0, 0]], &m)), vec![[9, 0, 0], [10, 0, 0]]);
        // X and Z: four copies, the far one flipped both ways.
        let m = Modifiers { mirror: 5, center2: [1, 0, 1], ..Default::default() };
        let out = apply(&[[2, 0, 3]], &m);
        assert_eq!(ps(&out), vec![[-2, 0, -3], [-2, 0, 3], [2, 0, -3], [2, 0, 3]]);
        let far = out.iter().find(|(p, _)| *p == [-2, 0, -3]).unwrap().1;
        assert!(far.flip_x && far.flip_z && !far.flip_y);
    }

    #[test]
    fn array_then_mirror() {
        let m = Modifiers { array: 3, offset: [2, 0, 0], mirror: 1, center2: [1, 0, 0], ..Default::default() };
        assert_eq!(
            ps(&apply(&[[1, 0, 0]], &m)),
            vec![[-5, 0, 0], [-3, 0, 0], [-1, 0, 0], [1, 0, 0], [3, 0, 0], [5, 0, 0]]
        );
    }

    #[test]
    fn radial_quarter_turns() {
        // Around block 0's middle, a block south of it goes west, north, east.
        let m = Modifiers { radial: 4, center2: [1, 0, 1], ..Default::default() };
        let out = apply(&[[0, 5, 3]], &m);
        assert_eq!(ps(&out), vec![[-3, 5, 0], [0, 5, -3], [0, 5, 3], [3, 5, 0]]);
        let west = out.iter().find(|(p, _)| *p == [-3, 5, 0]).unwrap().1;
        assert_eq!(west.quarter_turns(), Some(1));
        let east = out.iter().find(|(p, _)| *p == [3, 5, 0]).unwrap().1;
        assert_eq!(east.quarter_turns(), Some(3));
        // Six slices: 60° steps aren't quarter turns.
        let m = Modifiers { radial: 6, center2: [1, 0, 1], ..Default::default() };
        let out = apply(&[[0, 0, 4]], &m);
        assert_eq!(out.len(), 6);
        assert_eq!(out[1].1.quarter_turns(), None);
        assert_eq!(out[3].1.quarter_turns(), Some(2));
    }

    #[test]
    fn overlaps_are_kept_once() {
        let m = Modifiers { mirror: 1, center2: [21, 0, 0], ..Default::default() };
        let out = apply(&[[9, 0, 0], [10, 0, 0], [11, 0, 0]], &m);
        assert_eq!(out.len(), 3);
        // The original keeps its own (untransformed) copy.
        assert!(out.iter().all(|(_, x)| *x == Xf::default()));
    }

    #[test]
    fn steps_follow_the_look() {
        let wall = vec![[0, 0, 0], [0, 1, 0], [0, 0, 1], [0, 1, 1], [0, 0, 2], [0, 1, 2]];
        // Facing south (+z): three blocks deep, gap 1 → 4.
        assert_eq!(array_step(&wall, 0.0, 1), [0, 0, 4]);
        // Facing east (+x): one block wide, gap 0 → 1.
        assert_eq!(array_step(&wall, 270.0, 0), [1, 0, 0]);
        assert_eq!(array_step(&wall, 90.0, 2), [-3, 0, 0]);
        assert_eq!(array_step(&[], 0.0, 1), [0, 0, 0]);
    }

    #[test]
    fn wire_format() {
        let m = Modifiers { mirror: 5, array: 3, offset: [0, 0, -4], radial: 4, center2: [21, 129, -7] };
        assert_eq!(m.encode(), "m=5,3,0,0,-4,4,21,129,-7");
        assert_eq!(Modifiers::decode(&m.encode()), Some(m));
        for bad in ["m=8,1,0,0,0,1,0,0,0", "m=0,9,0,0,0,1,0,0,0", "m=0,1,0,0,0,9,0,0,0", "m=0,1,2000,0,0,1,0,0,0", "m=0,1", "x=0,1,0,0,0,1,0,0,0"] {
            assert_eq!(Modifiers::decode(bad), None, "{bad}");
        }
    }
}
