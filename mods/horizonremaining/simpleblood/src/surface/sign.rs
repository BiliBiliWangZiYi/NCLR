//! `SignFaces.java`: signs, banners, chests and shulker boxes, which block entities draw.

use std::f64::consts::PI;
use std::sync::Arc;

use super::blocks::{Hit, Info, Lid, Shapes, Sprite, World, cached};
use super::geom::{Aabb, Dir, swing};
use crate::vec::{V3, v3};

/// The holes of a texture over a face.
#[derive(Clone, Debug)]
pub struct Cut {
    mask: Vec<bool>,
    w: i32,
    h: i32,
}

impl Cut {
    fn opaque(&self, a: f64, b: f64) -> bool {
        let x = ((a * f64::from(self.w)).floor() as i32).clamp(0, self.w - 1);
        let y = ((b * f64::from(self.h)).floor() as i32).clamp(0, self.h - 1);
        self.mask[(y * self.w + x) as usize]
    }
}

#[derive(Clone, Debug)]
pub struct Rect {
    pub origin: V3,
    pub u: V3,
    pub v: V3,
    pub w: f64,
    pub h: f64,
    pub n: V3,
    /// The hinge: a point and an axis.
    pub hinge: Option<(V3, V3)>,
    pub cut: Option<Arc<Cut>>,
}

impl Rect {
    pub fn mask(&self, pw: i32, ph: i32) -> Option<Vec<bool>> {
        let cut = self.cut.as_ref()?;
        Some(
            (0..ph)
                .flat_map(|y| (0..pw).map(move |x| (x, y)))
                .map(|(x, y)| cut.opaque((f64::from(x) + 0.5) / f64::from(pw), (f64::from(y) + 0.5) / f64::from(ph)))
                .collect(),
        )
    }
    fn with_cut(&self, cut: &Option<Arc<Cut>>) -> Self {
        Self { cut: cut.clone(), ..self.clone() }
    }
    /// The same face seen from behind.
    fn inside(self) -> Self {
        Self { n: self.n * -1.0, ..self }
    }
}

#[derive(Debug, Default)]
pub struct ShulkerCuts {
    shell_sides: Option<Arc<Cut>>,
    shell_under: Option<Arc<Cut>>,
    base_sides: Option<Arc<Cut>>,
    base_top: Option<Arc<Cut>>,
}

fn shulker_sides(s: &Sprite, scale: i32, v: i32, h: i32) -> Option<Arc<Cut>> {
    let (w, h) = (16 * scale, h * scale);
    let mut mask = vec![true; (w * h) as usize];
    for side in 0..4 {
        for y in 0..h {
            for x in 0..w {
                if s.alpha(side * w + x, v * scale + y) < 16 {
                    mask[(y * w + x) as usize] = false;
                    mask[(y * w + (w - 1 - x)) as usize] = false;
                }
            }
        }
    }
    mask.contains(&false).then(|| Arc::new(Cut { mask, w, h }))
}
fn shulker_square(s: &Sprite, scale: i32, u: i32, v: i32) -> Option<Arc<Cut>> {
    let w = 16 * scale;
    let mut mask = vec![true; (w * w) as usize];
    for y in 0..w {
        for x in 0..w {
            if s.alpha(u * scale + x, v * scale + y) >= 16 {
                continue;
            }
            let (mx, my) = (w - 1 - x, w - 1 - y);
            for (a, b) in [(x, y), (mx, y), (x, my), (mx, my), (y, x), (my, x), (y, mx), (my, mx)] {
                mask[(b * w + a) as usize] = false;
            }
        }
    }
    mask.contains(&false).then(|| Arc::new(Cut { mask, w, h: w }))
}

fn is_sign(n: &str) -> bool {
    n.ends_with("_sign")
}
fn is_banner(n: &str) -> bool {
    n.ends_with("_banner")
}
pub fn is_shulker(n: &str) -> bool {
    n == "shulker_box" || n.ends_with("_shulker_box")
}
fn is_chest(n: &str) -> bool {
    n == "chest" || n.ends_with("_chest") || n.ends_with("copper_chest")
}

/// A sign or banner.
pub fn applies(info: &Info) -> bool {
    is_sign(info.name()) || is_banner(info.name())
}
pub fn on_banner(info: &Info) -> bool {
    is_banner(info.name())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub angle: f64,
    pub slide: f64,
}

pub fn pose(w: &dyn World, pos: [i32; 3], partial: f32) -> Pose {
    match w.lid(pos, partial) {
        Some(Lid::Shulker(p)) if p > 0.0 => {
            Pose { angle: -1.5 * PI * f64::from(p), slide: 0.5 * f64::from(p) }
        }
        Some(Lid::Chest(o)) if o > 0.0 => {
            let o = 1.0 - o;
            Pose { angle: -f64::from(1.0 - o * o * o) * PI / 2.0, slide: 0.0 }
        }
        Some(_) => Pose::default(),
        None => Pose { angle: sway(w.time(), partial, pos), slide: 0.0 },
    }
}

/// A banner in the wind.
fn sway(time: i64, partial: f32, pos: [i32; 3]) -> f64 {
    let own = pos[0].wrapping_mul(7).wrapping_add(pos[1].wrapping_mul(9)).wrapping_add(pos[2].wrapping_mul(13));
    let f = f64::from((i64::from(own) + time).rem_euclid(100) as f32 + partial) / 100.0;
    (-0.0125 + 0.01 * (2.0 * PI * f).cos()) * PI
}

fn turn(p: V3, a: f64) -> V3 {
    let (c, s) = (a.cos(), a.sin());
    v3(p.x() * c + p.z() * s, p.y(), -p.x() * s + p.z() * c)
}

struct Build {
    out: Vec<Rect>,
    angle: f64,
}

impl Build {
    #[allow(clippy::too_many_arguments)]
    fn rect(&mut self, o: V3, u: V3, v: V3, w: f64, h: f64, n: V3, hinge: Option<V3>) {
        const MID: V3 = v3(0.5, 0.0, 0.5);
        let a = self.angle;
        self.out.push(Rect {
            origin: turn(o - MID, a) + MID,
            u: turn(u, a),
            v: turn(v, a),
            w,
            h,
            n: turn(n, a),
            hinge: hinge.map(|p| (turn(p - MID, a) + MID, turn(v3(1.0, 0.0, 0.0), a))),
            cut: None,
        });
    }
    fn cuboid(&mut self, b: [f64; 6], top: bool, hinge: Option<V3>) {
        let [x0, y0, z0, x1, y1, z1] = b.map(|v| v / 16.0);
        let (sx, sy, sz) = (x1 - x0, y1 - y0, z1 - z0);
        let (x, y, z) = (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0));
        let (nx, ny, nz) = (x * -1.0, y * -1.0, z * -1.0);
        if top {
            self.rect(v3(x0, y1, z0), x, z, sx, sz, y, hinge);
        }
        self.rect(v3(x0, y0, z1), x, nz, sx, sz, ny, hinge);
        self.rect(v3(x1, y1, z0), nx, ny, sx, sy, nz, hinge);
        self.rect(v3(x0, y1, z1), x, ny, sx, sy, z, hinge);
        self.rect(v3(x0, y1, z0), z, ny, sz, sy, nx, hinge);
        self.rect(v3(x1, y1, z1), nz, ny, sz, sy, x, hinge);
    }
}

/// `Direction.getRotation` on a vector.
fn rotate(facing: Dir, p: V3) -> V3 {
    let V3([x, y, z]) = p;
    match facing {
        Dir::Up => p,
        Dir::Down => v3(x, -y, -z),
        // rotationX(90°), then turned about z
        Dir::South => v3(x, -z, y),
        Dir::North => v3(-x, -z, -y),
        Dir::West => v3(-y, -z, x),
        Dir::East => v3(y, -z, -x),
    }
}

impl Shapes {
    pub fn lidded(&self, w: &dyn World, state: u32) -> bool {
        let info = w.info(state);
        if !is_chest(info.name()) && !is_shulker(info.name()) {
            return false;
        }
        cached(&self.lidded, state, || {
            if is_shulker(info.name()) {
                return info.facing().is_some();
            }
            if !info.facing().is_some_and(Dir::level) {
                return false;
            }
            let outline = w.outline(state, [0; 3]);
            let Some(b) = outline.iter().copied().reduce(Aabb::union) else { return false };
            b.min[1].abs() < 1.0e-4
                && (b.max[1] - 14.0 / 16.0).abs() < 1.0e-4
                && b.size(0) > 13.5 / 16.0
                && b.size(2) > 13.5 / 16.0
        })
    }

    fn shulker_cuts(&self, w: &dyn World, info: &Info) -> Arc<ShulkerCuts> {
        let colour = info.name().strip_suffix("_shulker_box");
        let name = colour.map_or_else(|| "shulker".to_owned(), |c| format!("shulker_{c}"));
        if let Some(cuts) = self.shells.borrow().get(&name) {
            return cuts.clone();
        }
        let cuts = w
            .texture(&format!("entity/shulker/{name}.png"))
            .and_then(|s| {
                let scale = (s.w / 64).max(1);
                (s.w >= 64 * scale && s.h >= 52 * scale).then(|| ShulkerCuts {
                    shell_sides: shulker_sides(&s, scale, 16, 12),
                    shell_under: shulker_square(&s, scale, 32, 0),
                    base_sides: shulker_sides(&s, scale, 44, 8),
                    base_top: shulker_square(&s, scale, 16, 28),
                })
            })
            .unwrap_or_default();
        let cuts = Arc::new(cuts);
        self.shells.borrow_mut().insert(name, cuts.clone());
        cuts
    }

    pub fn rects(&self, w: &dyn World, state: u32) -> Arc<Vec<Rect>> {
        cached(&self.rects, state, || Arc::new(self.build_rects(w, state)))
    }
    fn build_rects(&self, w: &dyn World, state: u32) -> Vec<Rect> {
        let info = w.info(state);
        let n = info.name();
        let standing = -22.5 * f64::from(info.number("rotation"));
        let wall = -info.facing().map_or(0.0, Dir::y_rot);
        let mut b = Build { out: Vec::new(), angle: 0.0 };
        if n.ends_with("_wall_hanging_sign") {
            b.angle = wall.to_radians();
            b.cuboid([1.0, 0.0, 7.0, 15.0, 10.0, 9.0], true, None);
            b.cuboid([0.0, 14.0, 6.0, 16.0, 16.0, 10.0], true, None);
        } else if n.ends_with("_hanging_sign") {
            b.angle = standing.to_radians();
            b.cuboid([1.0, 0.0, 7.0, 15.0, 10.0, 9.0], true, None);
        } else if n.ends_with("_wall_sign") {
            b.angle = wall.to_radians();
            b.cuboid([0.0, 4.33333, 0.33333, 16.0, 12.33333, 1.66667], true, None);
        } else if is_sign(n) {
            b.angle = standing.to_radians();
            b.cuboid([7.33333, 0.0, 7.33333, 8.66667, 9.33333, 8.66667], false, None);
            b.cuboid([0.0, 9.33333, 7.33333, 16.0, 17.33333, 8.66667], true, None);
        } else if n.ends_with("_wall_banner") {
            b.angle = wall.to_radians();
            b.cuboid([1.33333, 12.33333, 0.33333, 14.66667, 13.66667, 1.66667], true, None);
            let hinge = v3(0.5, 13.66667 / 16.0, 1.0 / 16.0);
            b.cuboid([1.33333, -13.0, 1.66667, 14.66667, 13.66667, 2.33333], true, Some(hinge));
        } else if is_banner(n) {
            b.angle = standing.to_radians();
            b.cuboid([7.33333, 0.0, 7.33333, 8.66667, 28.0, 8.66667], false, None);
            b.cuboid([1.33333, 28.0, 7.33333, 14.66667, 29.33333, 8.66667], true, None);
            let hinge = v3(0.5, 29.33333 / 16.0, 0.5);
            b.cuboid([1.33333, 2.66667, 8.66667, 14.66667, 29.33333, 9.33333], true, Some(hinge));
        } else if self.lidded(w, state) && is_shulker(n) {
            return self.shulker(w, &info);
        } else if self.lidded(w, state) {
            b.angle = wall.to_radians();
            let kind = info.prop("type");
            let x0 = if kind == Some("left") { 0.0 } else { 1.0 };
            let x1 = if kind == Some("right") { 16.0 } else { 15.0 };
            b.cuboid([x0, 0.0, 1.0, x1, 9.0, 15.0], false, None);
            let (x, z) = (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
            let corner = v3(x0 / 16.0, 10.0 / 16.0, 1.0 / 16.0);
            b.rect(corner, x, z, (x1 - x0) / 16.0, 14.0 / 16.0, v3(0.0, 1.0, 0.0), None);
            b.cuboid([x0, 9.0, 1.0, x1, 14.0, 15.0], true, Some(v3(0.5, 9.0 / 16.0, 1.0 / 16.0)));
        }
        b.out
    }
    fn shulker(&self, w: &dyn World, info: &Info) -> Vec<Rect> {
        let cuts = self.shulker_cuts(w, info);
        let side = |r: &Rect| r.n.y().abs() < 0.5;
        let middle = v3(0.5, 0.5, 0.5);
        let mut shell = Build { out: Vec::new(), angle: 0.0 };
        shell.cuboid([0.0, 4.0, 0.0, 16.0, 16.0, 16.0], true, Some(middle));
        let mut base = Build { out: Vec::new(), angle: 0.0 };
        base.cuboid([0.0, 0.0, 0.0, 16.0, 8.0, 16.0], true, None);
        let mut up = Vec::new();
        for r in &shell.out {
            up.push(if side(r) {
                r.with_cut(&cuts.shell_sides)
            } else if r.n.y() < 0.0 {
                r.with_cut(&cuts.shell_under)
            } else {
                r.clone()
            });
        }
        for r in shell.out.iter().filter(|r| r.n.y() >= 0.0) {
            up.push(if side(r) { r.with_cut(&cuts.shell_sides) } else { r.clone() }.inside());
        }
        for r in &base.out {
            up.push(if side(r) {
                r.with_cut(&cuts.base_sides)
            } else if r.n.y() > 0.0 {
                r.with_cut(&cuts.base_top)
            } else {
                r.clone()
            });
        }
        for r in base.out.iter().filter(|r| r.n.y() <= 0.0) {
            up.push(if side(r) { r.with_cut(&cuts.base_sides) } else { r.clone() }.inside());
        }
        let facing = info.facing().unwrap_or(Dir::Up);
        up.into_iter()
            .map(|r| Rect {
                origin: rotate(facing, r.origin - middle) + middle,
                u: rotate(facing, r.u),
                v: rotate(facing, r.v),
                n: rotate(facing, r.n),
                hinge: r.hinge.map(|(p, _)| (rotate(facing, p - middle) + middle, rotate(facing, v3(0.0, 1.0, 0.0)))),
                ..r
            })
            .collect()
    }

    pub fn sign_clip(&self, w: &dyn World, state: u32, pos: [i32; 3], from: V3, to: V3) -> Option<Hit> {
        let corner = V3::of(pos);
        let (f0, d0) = (from - corner, to - from);
        let mut moved = None;
        let mut best: Option<(f64, Dir, V3, V3)> = None;
        for r in self.rects(w, state).iter() {
            let (mut f, mut d) = (f0, d0);
            if let Some((pivot, axis)) = r.hinge {
                let p = *moved.get_or_insert_with(|| pose(w, pos, 1.0));
                if p != Pose::default() {
                    let rest = |q: V3| swing(q - axis * p.slide - pivot, axis, -p.angle) + pivot;
                    f = rest(f0);
                    d = rest(f0 + d0) - f;
                }
            }
            let along = d.dot(r.n);
            if along >= -1.0e-9 {
                continue;
            }
            let t = (r.origin - f).dot(r.n) / along;
            if !(-1.0e-6..=1.0 + 1.0e-6).contains(&t) || best.is_some_and(|b| t >= b.0) {
                continue;
            }
            let p = f + d * t - r.origin;
            let (a, b) = (p.dot(r.u), p.dot(r.v));
            const EPS: f64 = 1.0e-4;
            if a < -EPS || a > r.w + EPS || b < -EPS || b > r.h + EPS {
                continue;
            }
            if r.cut.as_ref().is_some_and(|c| !c.opaque(a / r.w, b / r.h)) {
                continue;
            }
            best = Some((t, Dir::nearest(r.n), f, d));
        }
        let (t, face, f, d) = best?;
        let t = t.max(0.0);
        Some(Hit { pos, face, point: from + d0 * t, on_paint: f + d * t + corner })
    }

    /// Is there something drawn at this spot of the block?
    pub fn on_drawn(&self, w: &dyn World, state: u32, local: V3, face: Dir) -> bool {
        self.rects(w, state).iter().any(|r| {
            let p = local - r.origin;
            let (a, b) = (p.dot(r.u), p.dot(r.v));
            const EPS: f64 = 0.02;
            Dir::nearest(r.n) == face
                && p.dot(r.n).abs() <= 0.06
                && (-EPS..=r.w + EPS).contains(&a)
                && (-EPS..=r.h + EPS).contains(&b)
                && r.cut.as_ref().is_none_or(|c| c.opaque((a / r.w).clamp(0.0, 1.0), (b / r.h).clamp(0.0, 1.0)))
        })
    }
}
