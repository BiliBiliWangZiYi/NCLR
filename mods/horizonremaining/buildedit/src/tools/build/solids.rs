//! The shapes of the shape tool, as blocks.
use super::fine::{Fine, bit};
use crate::tools::keep::{Keep, Keeper, choices};
use crate::tuning::build as t;
use crate::world::P;
use crate::world::clip::Clip;
use crate::world::edit::Builder;
use crate::world::mask::Selection;
use glam::{DMat3, DVec3};
use std::sync::OnceLock;

choices! {
    pub enum Kind {
        Sphere = "Sphere",
        Cuboid = "Cuboid" => "Box",
        Octahedron = "Octahedron" => "Diamond",
        Supersphere = "Supersphere" => "Soft box",
        Cylinder = "Cylinder",
        Tube = "Tube",
        Cone = "Cone",
        Pyramid = "Pyramid",
        Torus = "Torus" => "Ring",
        Dodecahedron = "Dodecahedron" => "12 sides",
        Icosahedron = "Icosahedron" => "20 sides",
        Supercylinder = "Supercylinder" => "Soft pole",
        Capsule = "Capsule",
        Disk = "Disk",
        Plane = "Plane" => "Square",
        Polygon = "Regular polygon" => "Polygon",
        Superellipse = "Superellipse" => "Squircle",
        Spiral = "Archimedean spiral" => "Spiral",
    }
}
impl Kind {
    pub fn flat(self) -> bool {
        self as u8 >= Kind::Disk as u8
    }
    /// Its line drawing in [`crate::editor::icons`].
    pub fn picture(self) -> &'static str {
        match self {
            Kind::Sphere => "solid_sphere",
            Kind::Cuboid => "solid_cuboid",
            Kind::Octahedron => "solid_octahedron",
            Kind::Supersphere => "solid_supersphere",
            Kind::Cylinder => "solid_cylinder",
            Kind::Tube => "solid_tube",
            Kind::Cone => "solid_cone",
            Kind::Pyramid => "solid_pyramid",
            Kind::Torus => "solid_torus",
            Kind::Dodecahedron => "solid_dodecahedron",
            Kind::Icosahedron => "solid_icosahedron",
            Kind::Supercylinder => "solid_supercylinder",
            Kind::Capsule => "solid_capsule",
            Kind::Disk => "solid_disk",
            Kind::Plane => "solid_plane",
            Kind::Polygon => "solid_polygon",
            Kind::Superellipse => "solid_superellipse",
            Kind::Spiral => "solid_spiral",
        }
    }
    /// In plain words.
    pub fn what(self) -> &'static str {
        match self {
            Kind::Sphere => "A round ball.",
            Kind::Cuboid => "A box with straight sides.",
            Kind::Octahedron => "Two pyramids, one upside down under the other.",
            Kind::Supersphere => "Between a ball and a box: Boxiness sets how far.",
            Kind::Cylinder => "A round column.",
            Kind::Tube => "A round column that is open inside, like a pipe or a tower wall.",
            Kind::Cone => "Round below, with a tip on top.",
            Kind::Pyramid => "Square below, with a tip on top.",
            Kind::Torus => "A round ring like a tyre.",
            Kind::Dodecahedron => "A ball of twelve flat faces with five corners each.",
            Kind::Icosahedron => "A ball of twenty flat triangles.",
            Kind::Supercylinder => "A column between round and square: Boxiness sets how far.",
            Kind::Capsule => "A column with a round top and bottom.",
            Kind::Disk => "A flat round plate, like a coin.",
            Kind::Plane => "A flat square plate.",
            Kind::Polygon => "A flat plate with as many corners as you like.",
            Kind::Superellipse => "A flat plate between round and square.",
            Kind::Spiral => "A flat line that winds outwards.",
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Solid {
    pub kind: Kind,
    /// Blocks along x, y, z before it is turned; only the first counts unless `separate`.
    pub size: [f32; 3],
    pub separate: bool,
    /// Of the superquadrics: 2 is round, larger gets boxier, below 1 hollow-sided.
    pub power: f32,
    /// Thickness of a tube's wall or a torus' ring, as part of the radius.
    pub ring: f32,
    pub sides: u32,
    pub turns: f32,
    /// Blocks, of flat ones.
    pub thick: f32,
    pub hollow: bool,
    pub wall: u32,
    pub metaball: bool,
    /// Blocks of melting.
    pub melt: f32,
    /// What is left from below, 0 to 1.
    pub cutoff: f32,
    /// With stairs and slabs, if the block has some.
    pub halves: bool,
}
impl Default for Solid {
    fn default() -> Self {
        Self { kind: Kind::Sphere, size: [9.0; 3], separate: false, power: 4.0, ring: 0.3, sides: 6, turns: 3.0, thick: 1.0, hollow: false, wall: 1, metaball: false, melt: 2.0, cutoff: 1.0, halves: false }
    }
}
impl Keep for Solid {
    fn keep(&mut self, k: &mut Keeper) {
        k.field("shape", &mut self.kind);
        k.field("size", &mut self.size);
        k.field("separate_xyz", &mut self.separate);
        k.field("exponent", &mut self.power);
        k.field("ring", &mut self.ring);
        k.field("sides", &mut self.sides);
        k.field("turns", &mut self.turns);
        k.field("thickness", &mut self.thick);
        k.field("hollow", &mut self.hollow);
        k.field("wall", &mut self.wall);
        k.field("metaball", &mut self.metaball);
        k.field("melt", &mut self.melt);
        k.field("cutoff", &mut self.cutoff);
        k.field("stairs_and_slabs", &mut self.halves);
    }
}
const PHI: f64 = 1.618_033_988_749_895;
/// Face normals of a dodecahedron and an icosahedron whose tips reach 1 along the axes; every
/// face is [`PHI`] / normal length away.
fn faces(dodeca: bool) -> &'static [DVec3] {
    static ALL: OnceLock<[Vec<DVec3>; 2]> = OnceLock::new();
    &ALL.get_or_init(|| {
        let cycle = |a: f64, b: f64| [DVec3::new(a, 0.0, b), DVec3::new(b, a, 0.0), DVec3::new(0.0, b, a)];
        let both = |v: [DVec3; 3]| v.into_iter().zip([2, 0, 1]).flat_map(|(v, i)| { let mut w = v; w[(i + 1) % 3] *= -1.0; let mut u = v; u[i] *= -1.0; [v, if w == v { u } else { w }] });
        let twelve: Vec<DVec3> = both(cycle(1.0, PHI)).collect();
        let mut twenty: Vec<DVec3> = both(cycle(1.0 / PHI, PHI)).collect();
        twenty.extend([(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, z)| DVec3::new(x, 1.0, z)));
        [twelve, twenty]
    })[usize::from(!dodeca)]
}
impl Solid {
    /// Its size with what follows from the shape.
    pub fn full(&self) -> DVec3 {
        let [x, y, z] = self.size.map(|v| f64::from(v).max(0.1));
        let mut s = if self.separate { DVec3::new(x, y, z) } else { DVec3::splat(x) };
        if !self.separate && self.kind == Kind::Torus {
            s.y *= self.ring();
        }
        if !self.separate && self.kind == Kind::Capsule {
            s.y *= 2.0;
        }
        if self.kind.flat() {
            s.y = f64::from(self.thick).max(1.0);
        }
        s
    }
    fn ring(&self) -> f64 {
        f64::from(self.ring).clamp(0.01, 1.0)
    }
    /// `u` is -1 to 1 within the shape's box, `half` that box's half size in blocks.
    pub fn has(&self, u: DVec3, half: DVec3) -> bool {
        // A block just on the border belongs to it.
        const ONE: f64 = 1.0 + 1e-9;
        let a = u.abs();
        let flat = u.x.hypot(u.z);
        let e = f64::from(self.power).max(0.1);
        match self.kind {
            Kind::Sphere => u.length_squared() <= ONE,
            Kind::Cuboid => a.max_element() <= ONE,
            Kind::Octahedron => a.element_sum() <= ONE,
            Kind::Supersphere => a.x.powf(e) + a.y.powf(e) + a.z.powf(e) <= ONE,
            Kind::Cylinder => flat <= ONE && a.y <= ONE,
            Kind::Tube => flat <= ONE && flat > 1.0 - self.ring() && a.y <= ONE,
            Kind::Cone => a.y <= ONE && flat <= (1.0 - u.y) / 2.0 + 1e-9,
            Kind::Pyramid => a.y <= ONE && a.x.max(a.z) <= (1.0 - u.y) / 2.0 + 1e-9,
            Kind::Torus => {
                let t = self.ring() / 2.0;
                ((flat - (1.0 - t)) / t).hypot(u.y) <= ONE
            }
            Kind::Dodecahedron => faces(true).iter().all(|n| n.dot(u).abs() <= PHI + 1e-9),
            Kind::Icosahedron => faces(false).iter().all(|n| n.dot(u).abs() <= PHI + 1e-9),
            Kind::Supercylinder => a.x.powf(e) + a.z.powf(e) <= ONE && a.y <= ONE,
            Kind::Capsule => {
                let r = half.x.min(half.y);
                DVec3::new(u.x, ((a.y * half.y - (half.y - r)) / r).max(0.0), u.z).length_squared() <= ONE
            }
            Kind::Disk => flat <= ONE,
            Kind::Plane => a.x.max(a.z) <= ONE,
            Kind::Polygon => {
                let part = std::f64::consts::TAU / f64::from(self.sides.max(3));
                let angle = u.z.atan2(u.x).rem_euclid(part) - part / 2.0;
                flat * angle.cos() <= (part / 2.0).cos() + 1e-9
            }
            Kind::Superellipse => a.x.powf(e) + a.z.powf(e) <= ONE,
            Kind::Spiral => {
                // One arm, its windings `gap` apart and `thick` wide.
                let gap = 1.0 / f64::from(self.turns).max(0.1);
                let wide = (self.ring() * gap).max(1.0 / half.x);
                let off = (flat - gap * u.z.atan2(u.x) / std::f64::consts::TAU).rem_euclid(gap);
                flat <= ONE && off.min(gap - off) <= wide / 2.0 + 1e-9
            }
        }
    }
    /// The blocks when turned and scaled by `m`, and the size of their box; each cut in `parts`
    /// along every axis.
    fn grid(&self, m: DMat3, parts: i32) -> Grid {
        let half = self.full() / 2.0;
        let reach = if self.metaball { (f64::from(self.melt) * 2.0).ceil() } else { 0.0 };
        let mut size: [i32; 3] = std::array::from_fn(|i| ((0..3).map(|k| (m.col(k)[i] * half[k] * 2.0).abs()).sum::<f64>() + reach * 2.0 - 1e-6).ceil().max(1.0) as i32);
        let all: f64 = size.iter().map(|v| f64::from(*v)).product();
        if all > t::CELLS_MAX {
            let k = (t::CELLS_MAX / all).cbrt();
            size = size.map(|v| ((f64::from(v) * k) as i32).max(1));
        }
        let mut g = Grid::new(size.map(|v| v * parts));
        let back = m.inverse();
        let middle = DVec3::from_array(size.map(|v| f64::from(v) / 2.0));
        // How thick a turned plane must be so that no holes show.
        let up = m.col(1).normalize_or(DVec3::Y);
        let thick = if self.kind.flat() { (half.y * m.col(1).length() - 0.5 + up.abs().max_element() / 2.0).max(up.abs().max_element() / 2.0) } else { 0.0 };
        let wall = f64::from(self.wall.max(1));
        g.fill(|[x, y, z]| {
            let p = DVec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5) / f64::from(parts) - middle;
            let mut u = back * p / half;
            if self.cutoff < 1.0 && (u.y + 1.0) / 2.0 > f64::from(self.cutoff) + 1e-9 {
                return false;
            }
            if self.kind.flat() {
                let off = p.dot(up);
                if off > thick - 1e-9 || off < -thick - 1e-9 {
                    return false;
                }
                u.y = 0.0;
                if self.hollow {
                    let step = wall / half;
                    let round = [DVec3::X, -DVec3::X, DVec3::Z, -DVec3::Z];
                    return self.has(u, half) && !round.iter().all(|r| self.has(u + *r * step, half));
                }
            }
            self.has(u, half)
        });
        if self.metaball {
            g = g.melted(f64::from(self.melt) * f64::from(parts));
        }
        if self.hollow && !self.kind.flat() {
            g = g.shell(self.wall.max(1) as i32 * parts);
        }
        g
    }
    pub fn clip(&self, m: DMat3, state: u32, fine: Option<&Fine>) -> Clip {
        let mut out = Builder::default();
        let Some(f) = fine else {
            let g = self.grid(m, 1);
            g.each(|p| out.set(p, state));
            return Clip { edit: out.finish(""), size: g.size, entities: vec![], biomes: None };
        };
        let g = self.grid(m, 2);
        let mut blocks = Grid::new(g.size.map(|v| v / 2));
        let cubes = |p: P| (0..8).filter(|i| g.at([p[0] * 2 + (i & 1), p[1] * 2 + (i >> 2 & 1), p[2] * 2 + (i >> 1 & 1)])).fold(0, |c, i| c | bit(i & 1, i >> 2 & 1, i >> 1 & 1));
        blocks.fill(|p| cubes(p) != 0);
        blocks.each(|p| {
            let c = cubes(p);
            if let Some(s) = f.even(c, c.count_ones() >= 4) {
                out.set(p, s);
            }
        });
        Clip { edit: out.finish(""), size: blocks.size, entities: vec![], biomes: None }
    }
    /// Places its box has.
    pub fn work(&self) -> f64 {
        let wide = if self.metaball { f64::from(self.melt).max(0.3) } else { 0.0 };
        (self.full().max(DVec3::ONE) + wide * 4.0).element_product() * if self.halves { 8.0 } else { 1.0 } * if self.metaball { 20.0f64.max(wide * 5.0) } else { 1.0 }
    }
    /// Why it is too large to be made.
    pub fn too_large(&self) -> Option<String> {
        let blocks = self.full().max(DVec3::ONE).element_product();
        crate::editor::too_large(blocks, t::CELLS_MAX).or_else(|| (self.work() > t::CELLS_MAX * 5.0).then(|| crate::editor::TOO_LONG.into()))
    }
}

/// A box of yes and no.
pub struct Grid {
    pub size: [i32; 3],
    on: Vec<bool>,
}
impl Grid {
    pub fn new(size: [i32; 3]) -> Self {
        Self { size, on: vec![false; size.iter().map(|v| *v as usize).product()] }
    }
    fn at(&self, p: P) -> bool {
        (0..3).all(|i| (0..self.size[i]).contains(&p[i])) && self.on[((p[1] * self.size[2] + p[2]) * self.size[0] + p[0]) as usize]
    }
    /// Level by level, on several threads.
    pub fn fill(&mut self, f: impl Fn(P) -> bool + Sync) {
        let [w, _, d] = self.size;
        let level = (w * d) as usize;
        let row = |y: usize, out: &mut [bool]| out.iter_mut().enumerate().for_each(|(i, v)| *v = f([i as i32 % w, y as i32, i as i32 / w]));
        if self.on.len() < 20_000 {
            self.on.chunks_mut(level).enumerate().for_each(|(y, c)| row(y, c));
            return;
        }
        let next = std::sync::Mutex::new(self.on.chunks_mut(level).enumerate());
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().min(8)) {
                s.spawn(|| {
                    loop {
                        let Some((y, c)) = next.lock().unwrap_or_else(|e| e.into_inner()).next() else { return };
                        row(y, c);
                    }
                });
            }
        });
    }
    pub fn each(&self, mut f: impl FnMut(P)) {
        let [w, _, d] = self.size;
        self.on.iter().enumerate().filter(|v| *v.1).for_each(|(i, _)| {
            let i = i as i32;
            f([i % w, i / (w * d), i / w % d]);
        });
    }
    /// Only what is at most `wall` blocks from the outside.
    fn shell(&self, wall: i32) -> Self {
        let mut out = Self::new(self.size);
        out.fill(|p| self.at(p) && !(0..3).all(|i| [-wall, wall].iter().all(|d| { let mut q = p; q[i] += d; self.at(q) })));
        out
    }
    fn melted(&self, by: f64) -> Self {
        let mut s = Selection::default();
        self.each(|p| s.insert(p));
        let mut out = Self::new(self.size);
        match crate::world::shape::smooth(&s, by.max(0.3), 0.5) {
            Some(s) => out.fill(|p| s.contains(p)),
            None => return Self { size: self.size, on: self.on.clone() },
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn count(s: &Solid, m: DMat3) -> i64 {
        let mut n = 0;
        s.grid(m, 1).each(|_| n += 1);
        n
    }
    #[test]
    fn volumes_are_about_right() {
        let of = |kind| count(&Solid { kind, size: [40.0; 3], ..Default::default() }, DMat3::IDENTITY) as f64 / 64000.0;
        let near = |kind, want: f64| assert!((of(kind) - want).abs() < 0.012, "{kind:?} {} {want}", of(kind));
        let pi = std::f64::consts::PI;
        near(Kind::Sphere, pi / 6.0);
        near(Kind::Cuboid, 1.0);
        near(Kind::Octahedron, 1.0 / 6.0);
        near(Kind::Cylinder, pi / 4.0);
        near(Kind::Cone, pi / 12.0);
        near(Kind::Pyramid, 1.0 / 3.0);
        // Volumes for tips at distance 1: a = 2 / phi^2 and a = 2 / phi.
        near(Kind::Dodecahedron, (15.0 + 7.0 * 5f64.sqrt()) / 4.0 * (2.0 / PHI / PHI).powi(3) / 8.0);
        near(Kind::Icosahedron, 5.0 * (3.0 + 5f64.sqrt()) / 12.0 * (2.0 / PHI).powi(3) / 8.0);
    }
    #[test]
    fn turned_flats_have_no_holes_and_hollow_ones_a_wall() {
        let disk = Solid { kind: Kind::Disk, size: [30.0; 3], ..Default::default() };
        for a in [0.0, 0.3, 0.7, 1.2] {
            let g = disk.grid(DMat3::from_rotation_z(a), 1);
            let mut seen = std::collections::HashSet::new();
            let up = DMat3::from_rotation_z(a).col(1);
            // Seen along the axis closest to its normal every column is hit once.
            let k = if up.y.abs() > up.x.abs() { 1 } else { 0 };
            g.each(|p| assert!(seen.insert([p[(k + 1) % 3], p[(k + 2) % 3]]), "{a}"));
        }
        let stones = super::super::fine::tests::stones();
        let round = Solid { size: [11.0; 3], halves: true, ..Default::default() };
        let c = round.clip(DMat3::IDENTITY, 1, Fine::of(&stones, 1).as_ref());
        let kinds: std::collections::BTreeSet<u32> = c.edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| s.states.get(i))).collect();
        assert!(c.size == [11; 3] && kinds.contains(&1) && kinds.len() > 4, "{kinds:?}");
        let ball = Solid { size: [15.0; 3], hollow: true, ..Default::default() };
        let (full, shell) = (count(&Solid { hollow: false, ..ball.clone() }, DMat3::IDENTITY), count(&ball, DMat3::IDENTITY));
        assert!(shell * 2 < full && shell > 300, "{full} {shell}");
        assert_eq!(count(&Solid { cutoff: 0.5, size: [16.0; 3], kind: Kind::Cuboid, ..Default::default() }, DMat3::IDENTITY), 16 * 16 * 8);
        assert!(count(&Solid { metaball: true, size: [15.0; 3], kind: Kind::Cuboid, ..Default::default() }, DMat3::IDENTITY) < 15 * 15 * 15);
        for kind in Kind::ALL {
            for hollow in [false, true] {
                assert!(count(&Solid { kind: *kind, hollow, size: [21.0; 3], ..Default::default() }, DMat3::from_rotation_x(0.4)) > 20, "{kind:?}");
            }
        }
    }
}
