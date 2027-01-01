//! `SceneRenderer.java`: the little scene as faces on the screen, its block models and its figures.

use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::{Mutex, PoisonError};

use super::pages::Figure;
use crate::kinds::java_round;
use crate::mob::face::Face;
use crate::particle::{SPRAY, STREAK};
use crate::surface::geom::{Dir, beside};
use crate::surface::preview::{self, Preview, TEXTURES};
use crate::vec::{V3, v3};

/// A face to draw: its corners from the box's middle, x to the right, y down and z to the viewer, in GUI pixels.
#[derive(Clone, Debug)]
pub struct Quad {
    pub p: [[f32; 3]; 4],
    /// An atlas name; empty for plain colour.
    pub texture: String,
    pub uv: [[f32; 2]; 4],
    pub argb: u32,
    /// By the light of the dark, not of day.
    pub dim: bool,
}

/// A scene as the game draws it: what hides what is behind, then what lies over it in this order.
#[derive(Debug, Default)]
pub struct Painted {
    pub solid: Vec<Quad>,
    pub over: Vec<Quad>,
}

/// The own skin's atlas name, and if its arms are slim.
static OWN_SKIN: Mutex<Option<(String, bool)>> = Mutex::new(None);

pub fn set_own_skin(skin: Option<(String, bool)>) {
    *OWN_SKIN.lock().unwrap_or_else(PoisonError::into_inner) = skin;
}
fn own_skin() -> Option<(String, bool)> {
    OWN_SKIN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

const PLAIN: [[f32; 2]; 4] = [[0.5; 2]; 4];
const WHOLE: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
const WATER_TINT: i32 = 0x6A_82C4;
const DARK_TINT: i32 = 0x2A_3040;
/// The hurt overlay's red over a body.
const HURT: u32 = 0x4DFF_0000;
/// `ALPHA_CUTOUT` of the unlit render type.
const LEAST_ALPHA: i32 = 26;

/// `Gfx.scale`
fn scale(rgb: i32, k: f32) -> i32 {
    [16, 8, 0].iter().fold(0, |out, shift| out | java_round((rgb >> shift & 0xff) as f32 * k).clamp(0, 255) << shift)
}
fn face_shade(face: Dir) -> f32 {
    match face {
        Dir::Up => 1.0,
        Dir::Down => 0.5,
        Dir::North | Dir::South => 0.8,
        _ => 0.6,
    }
}
fn argb(rgb: i32, alpha: i32) -> u32 {
    (alpha as u32) << 24 | (rgb & 0xFF_FFFF) as u32
}

/// `viewRotation`, about the focus.
#[derive(Clone, Copy)]
pub struct View {
    yaw: f64,
    pitch: f64,
    scale: f64,
    focus: V3,
}

impl View {
    pub fn new(yaw: f32, pitch: f32, scale: f32, focus: V3) -> Self {
        Self { yaw: f64::from(yaw), pitch: f64::from(pitch) + PI, scale: f64::from(scale), focus }
    }
    fn turn(&self, v: V3) -> V3 {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        let (x, z) = (v.x() * cy + v.z() * sy, v.z() * cy - v.x() * sy);
        v3(x, v.y() * cp - z * sp, v.y() * sp + z * cp)
    }
    fn back(&self, v: V3) -> V3 {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        let (y, z) = (v.y() * cp + v.z() * sp, v.z() * cp - v.y() * sp);
        v3(v.x() * cy - z * sy, y, z * cy + v.x() * sy)
    }
    pub fn toward_viewer(&self) -> V3 {
        self.back(v3(0.0, 0.0, -1.0)).normalize()
    }
    /// On the screen, towards the viewer.
    fn seen(&self, v: V3) -> V3 {
        let v = self.turn(v);
        v3(v.x(), v.y(), -v.z())
    }
    fn at(&self, p: V3) -> [f32; 3] {
        (self.seen(p - self.focus) * self.scale).0.map(|c| c as f32)
    }
}

/// A turn and a move: the columns, then the origin.
#[derive(Clone, Copy)]
struct Pose([V3; 4]);

impl Pose {
    const HERE: Self = Self([v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 0.0, 0.0)]);

    fn turn(&self, v: V3) -> V3 {
        self.0[0] * v.x() + self.0[1] * v.y() + self.0[2] * v.z()
    }
    fn point(&self, p: V3) -> V3 {
        self.turn(p) + self.0[3]
    }
    fn then(&self, columns: [V3; 3]) -> Self {
        let [a, b, c] = columns.map(|v| self.turn(v));
        Self([a, b, c, self.0[3]])
    }
    fn moved(&self, by: V3) -> Self {
        Self([self.0[0], self.0[1], self.0[2], self.point(by)])
    }
    fn x(&self, a: f64) -> Self {
        let (s, c) = a.sin_cos();
        self.then([v3(1.0, 0.0, 0.0), v3(0.0, c, s), v3(0.0, -s, c)])
    }
    fn y(&self, a: f64) -> Self {
        let (s, c) = a.sin_cos();
        self.then([v3(c, 0.0, -s), v3(0.0, 1.0, 0.0), v3(s, 0.0, c)])
    }
    fn z(&self, a: f64) -> Self {
        let (s, c) = a.sin_cos();
        self.then([v3(c, s, 0.0), v3(-s, c, 0.0), v3(0.0, 0.0, 1.0)])
    }
}

/// `ModelPart.Cube`
struct Cube {
    part: Part,
    uv: [f32; 2],
    from: [f32; 3],
    size: [f32; 3],
    grow: f32,
    mirror: bool,
    /// A layer over the body, with holes.
    outer: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Head,
    Body,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

/// A side of a cube: its corners (x, y, z, u, v in pixels) and where it looks.
type Side = ([[f32; 5]; 4], V3);

impl Cube {
    fn sides(&self) -> [Side; 6] {
        let [w, h, d] = self.size;
        let ([mut x0, y0, z0], g) = (self.from.map(|c| c - self.grow), self.grow * 2.0);
        let (mut x1, y1, z1) = (x0 + w + g, y0 + h + g, z0 + d + g);
        if self.mirror {
            std::mem::swap(&mut x0, &mut x1);
        }
        let [u, v] = self.uv;
        let (u1, u2, u3, u4, u5) = (u + d, u + d + w, u + d + w + w, u + d + w + d, u + d + w + d + w);
        let (v1, v2) = (v + d, v + d + h);
        let corner = |right: bool, low: bool, back: bool| {
            [if right { x1 } else { x0 }, if low { y1 } else { y0 }, if back { z1 } else { z0 }]
        };
        let (c7, c0, c1, c2) =
            (corner(false, false, false), corner(true, false, false), corner(true, true, false), corner(false, true, false));
        let (c3, c4, c5, c6) =
            (corner(false, false, true), corner(true, false, true), corner(true, true, true), corner(false, true, true));
        let side = |c: [[f32; 3]; 4], [ua, va, ub, vb]: [f32; 4], n: V3| {
            let uv = [[ub, va], [ua, va], [ua, vb], [ub, vb]];
            let mut out: [[f32; 5]; 4] = std::array::from_fn(|k| [c[k][0], c[k][1], c[k][2], uv[k][0], uv[k][1]]);
            let mut n = n;
            if self.mirror {
                out.reverse();
                n.0[0] = -n.x();
            }
            (out, n)
        };
        [
            side([c4, c3, c7, c0], [u1, v, u2, v1], v3(0.0, -1.0, 0.0)),
            side([c1, c2, c6, c5], [u2, v1, u3, v], v3(0.0, 1.0, 0.0)),
            side([c7, c3, c6, c2], [u, v1, u1, v2], v3(-1.0, 0.0, 0.0)),
            side([c0, c7, c2, c1], [u1, v1, u2, v2], v3(0.0, 0.0, -1.0)),
            side([c4, c0, c1, c5], [u2, v1, u4, v2], v3(1.0, 0.0, 0.0)),
            side([c3, c4, c5, c6], [u4, v1, u5, v2], v3(0.0, 0.0, 1.0)),
        ]
    }
}

/// `HumanoidModel.createMesh`: the zombie, and the armour over it.
fn humanoid(grow: f32) -> Vec<Cube> {
    let cube = |part, uv, from, size, mirror| Cube { part, uv, from, size, grow, mirror, outer: false };
    let arm = [4.0, 12.0, 4.0];
    vec![
        cube(Part::Head, [0.0, 0.0], [-4.0, -8.0, -4.0], [8.0; 3], false),
        Cube { grow: grow + 0.5, outer: true, ..cube(Part::Head, [32.0, 0.0], [-4.0, -8.0, -4.0], [8.0; 3], false) },
        cube(Part::Body, [16.0, 16.0], [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], false),
        cube(Part::RightArm, [40.0, 16.0], [-3.0, -2.0, -2.0], arm, false),
        cube(Part::LeftArm, [40.0, 16.0], [-1.0, -2.0, -2.0], arm, true),
        cube(Part::RightLeg, [0.0, 16.0], [-2.0, 0.0, -2.0], arm, false),
        cube(Part::LeftLeg, [0.0, 16.0], [-2.0, 0.0, -2.0], arm, true),
    ]
}

/// `PlayerModel.createMesh`
fn player(slim: bool) -> Vec<Cube> {
    let cube = |part, uv, from, size| Cube { part, uv, from, size, grow: 0.0, mirror: false, outer: false };
    let over = |grow, cube: Cube| Cube { grow, outer: true, ..cube };
    let (arm, leg) = ([if slim { 3.0 } else { 4.0 }, 12.0, 4.0], [4.0, 12.0, 4.0]);
    let right = [if slim { -2.0 } else { -3.0 }, -2.0, -2.0];
    let (left, hip, chest) = ([-1.0, -2.0, -2.0], [-2.0, 0.0, -2.0], [-4.0, 0.0, -2.0]);
    let (head, trunk) = ([-4.0, -8.0, -4.0], [8.0, 12.0, 4.0]);
    vec![
        cube(Part::Head, [0.0, 0.0], head, [8.0; 3]),
        over(0.5, cube(Part::Head, [32.0, 0.0], head, [8.0; 3])),
        cube(Part::Body, [16.0, 16.0], chest, trunk),
        over(0.25, cube(Part::Body, [16.0, 32.0], chest, trunk)),
        cube(Part::RightArm, [40.0, 16.0], right, arm),
        over(0.25, cube(Part::RightArm, [40.0, 32.0], right, arm)),
        cube(Part::LeftArm, [32.0, 48.0], left, arm),
        over(0.25, cube(Part::LeftArm, [48.0, 48.0], left, arm)),
        cube(Part::RightLeg, [0.0, 16.0], hip, leg),
        over(0.25, cube(Part::RightLeg, [0.0, 32.0], hip, leg)),
        cube(Part::LeftLeg, [16.0, 48.0], hip, leg),
        over(0.25, cube(Part::LeftLeg, [0.0, 48.0], hip, leg)),
    ]
}

/// How far down a player's arms hang: slim ones half a pixel lower.
fn arms(slim: bool) -> Option<f64> {
    Some(if slim { 2.5 } else { 2.0 })
}

/// `drawMob`'s turns of the parts, about their joints. `player` has the height of a player's arms.
fn posed(root: &Pose, mob: &preview::Mob, part: Part, player: Option<f64>) -> Pose {
    let sway = f64::from((mob.age as f32 * 0.067).sin() * 0.05);
    let step = f64::from((mob.swing * 0.6662).cos() * 1.4 * mob.amount);
    let look = f64::from((mob.age as f32 * 0.03).sin() * 0.12);
    let (lift, out) = if player.is_some() { (0.0, f64::from(0.05f32)) } else { (f64::from(-1.45f32), 0.0) };
    let hang = player.unwrap_or(2.0);
    let (joint, [x, y, z]) = match part {
        Part::Head => ([0.0; 3], [0.05, look, 0.0]),
        Part::Body => ([0.0; 3], [0.0; 3]),
        Part::RightArm => ([-5.0, hang, 0.0], [lift + sway, 0.08, out]),
        Part::LeftArm => ([5.0, hang, 0.0], [lift - sway, -0.08, -out]),
        Part::RightLeg => ([-1.9, 12.0, 0.0], [step, 0.0, 0.0]),
        Part::LeftLeg => ([1.9, 12.0, 0.0], [-step, 0.0, 0.0]),
    };
    root.moved(V3(joint) * 0.0625).z(z).y(y).x(x)
}

/// Where the model stands; `falling` turns a dying one over.
fn stand(mob: &preview::Mob, falling: bool) -> Pose {
    let mut pose = Pose::HERE.moved(mob.at).y(PI + f64::from(mob.yaw));
    if falling && mob.death_ticks > 0 {
        pose = pose.z((f64::from(mob.death_ticks) / 20.0 * 1.6).sqrt().min(1.0) * FRAC_PI_2);
    }
    pose.then([v3(-1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.0, 0.0, 1.0)]).moved(v3(0.0, f64::from(-1.501f32), 0.0))
}

/// `Lighting.ENTITY_IN_UI` by the entity shader; `n` on the screen.
fn lit(n: V3) -> f32 {
    let light = |l: V3| l.normalize().dot(n).max(0.0);
    ((light(v3(0.2, -1.0, 1.0)) + light(v3(-0.2, -1.0, 0.0))) * 0.6 + 0.4).min(1.0) as f32
}

struct Painter<'a> {
    view: &'a View,
    out: Painted,
}

impl Painter<'_> {
    fn over(&mut self, p: [V3; 4], texture: &str, uv: [[f32; 2]; 4], rgb: i32, alpha: i32) {
        if alpha >= LEAST_ALPHA {
            let p = p.map(|c| self.view.at(c));
            self.out.over.push(Quad { p, texture: texture.to_owned(), uv, argb: argb(rgb, alpha), dim: false });
        }
    }
    fn billboard(&mut self, at: V3, [w, h]: [f32; 2], texture: &str, rgb: i32, alpha: i32) {
        let (r, u) = (self.view.back(v3(1.0, 0.0, 0.0)) * f64::from(w), self.view.back(v3(0.0, -1.0, 0.0)) * f64::from(h));
        self.over([at - r - u, at + r - u, at + r + u, at - r + u], texture, WHOLE, rgb, alpha);
    }

    fn blocks(&mut self, scene: &Preview) {
        let tint = if scene.has_water() { WATER_TINT } else if scene.dark() { DARK_TINT } else { 0xFF_FFFF };
        for (pos, what) in scene.blocks() {
            for face in [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East] {
                if scene.has_block(beside(pos, face)) || self.view.seen(face.vec()).z() <= 0.0 {
                    continue;
                }
                let at = |x: f64, y: f64, z: f64| self.view.at(V3::of(pos).plus(x, y, z));
                let (o, i) = (0.0, 1.0);
                let p = match face {
                    Dir::Up => [at(o, i, o), at(o, i, i), at(i, i, i), at(i, i, o)],
                    Dir::Down => [at(o, o, o), at(o, o, i), at(i, o, i), at(i, o, o)],
                    Dir::North => [at(i, i, o), at(i, o, o), at(o, o, o), at(o, i, o)],
                    Dir::South => [at(o, i, i), at(o, o, i), at(i, o, i), at(i, i, i)],
                    Dir::West => [at(o, i, o), at(o, o, o), at(o, o, i), at(o, i, i)],
                    Dir::East => [at(i, i, i), at(i, o, i), at(i, o, o), at(i, i, o)],
                };
                let uv = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
                let argb = argb(scale(tint, face_shade(face)), 255);
                self.out.solid.push(Quad { p, texture: TEXTURES[what].to_owned(), uv, argb, dim: false });
            }
        }
    }

    fn figure(&mut self, mob: &preview::Mob, cubes: &[Cube], texture: &str, [w, h]: [f32; 2], player: Option<f64>, dim: bool) {
        let root = stand(mob, true);
        let hurt = mob.hurt_ticks > 0 || mob.death_ticks > 0;
        for cube in cubes {
            let pose = posed(&root, mob, cube.part, player);
            for (corners, n) in cube.sides() {
                let mut n = self.view.seen(pose.turn(n)).normalize();
                if n.z() < 0.0 {
                    if !cube.outer {
                        continue;
                    }
                    // Seen from within, through the holes of the other side.
                    n = n * -1.0;
                }
                let view = self.view;
                let at = |[x, y, z]: [f32; 3]| view.at(pose.point(v3(x.into(), y.into(), z.into()) * 0.0625));
                let p = corners.map(|c| at([c[0], c[1], c[2]]));
                let uv = corners.map(|c| [c[3] / w, c[4] / h]);
                let grey = java_round(255.0 * lit(n));
                let quad = Quad { p, texture: texture.to_owned(), uv, argb: argb(grey * 0x01_0101, 255), dim };
                if hurt {
                    // The legs lie a little over each other: red once, not twice.
                    let inner = |x: f32| match cube.part {
                        Part::RightLeg if !cube.outer => x.min(1.9),
                        Part::LeftLeg if !cube.outer => x.max(-1.9),
                        _ => x,
                    };
                    let mut p = corners.map(|c| at([inner(c[0]), c[1], c[2]]));
                    for c in &mut p {
                        c[2] += 0.02;
                    }
                    self.out.over.push(if cube.outer {
                        Quad { p, argb: HURT, ..quad.clone() }
                    } else {
                        Quad { p, texture: String::new(), uv: PLAIN, argb: HURT, dim }
                    });
                }
                self.out.solid.push(quad);
            }
        }
    }

    fn mob(&mut self, scene: &mut Preview) {
        let (mob, dim) = (scene.mob.clone(), scene.dark());
        let own = if scene.figure == Figure::You { own_skin() } else { None };
        match (scene.figure, own) {
            (Figure::You, Some((skin, slim))) => self.figure(&mob, &player(slim), &skin, [64.0; 2], arms(slim), dim),
            (Figure::Other, _) => self.figure(&mob, &player(true), "entity/player/slim/alex", [64.0; 2], arms(true), dim),
            _ => self.figure(&mob, &humanoid(0.0), "entity/zombie/zombie", [64.0; 2], None, dim),
        }
        if mob.armored {
            let mut armour = humanoid(1.0);
            armour.retain(|c| !matches!(c.part, Part::RightLeg | Part::LeftLeg));
            for cube in &mut armour {
                cube.outer = true;
            }
            self.figure(&mob, &armour, "entity/equipment/humanoid/iron", [64.0, 32.0], None, false);
        }
        if scene.has_coat() {
            self.coat(scene, &mob);
        }
    }
    fn coat(&mut self, scene: &mut Preview, mob: &preview::Mob) {
        let root = stand(mob, false);
        let mut faces = Vec::new();
        for (c, cube) in humanoid(0.0).iter().enumerate() {
            let pose = posed(&root, mob, cube.part, None);
            for (i, (corners, n)) in cube.sides().into_iter().enumerate() {
                let p = corners.map(|c| pose.point(v3(c[0].into(), c[1].into(), c[2].into()) * 0.0625).0.map(|v| v as f32));
                let v = corners.map(|c| [c[0], c[1], c[2], c[3] / 64.0, c[4] / 64.0]);
                faces.extend(Face::new(c * 6 + i + 1, c as i32, &v, p, pose.turn(n), V3::default()));
            }
        }
        for (face, picture) in scene.on_body(&faces) {
            let far = V3(face.p[0].map(f64::from)).length();
            let lift = face.n * (0.002 + far * 0.0001);
            let at = |x: f64, y: f64| face.at(x / f64::from(picture.w), y / f64::from(picture.h)) + lift;
            for (x0, x1, y, rgba) in runs(picture) {
                let (x0, x1, y) = (f64::from(x0), f64::from(x1), f64::from(y));
                let p = [at(x0, y), at(x1, y), at(x1, y + 1.0), at(x0, y + 1.0)];
                self.over(p, "", PLAIN, rgb(rgba), rgba[3].into());
            }
        }
    }

    fn tiles(&mut self, scene: &Preview, shade: f32) {
        for (t, picture) in scene.tiles() {
            let grey = java_round(255.0 * shade * if t.custom { 0.9 } else { face_shade(t.face) }) as f32 / 255.0;
            let (u, v) = (t.u * (t.w / f64::from(picture.w)), t.v * (t.h / f64::from(picture.h)));
            let from = t.o + t.n * 0.004;
            let at = |x: i32, y: i32| from + u * f64::from(x) + v * f64::from(y);
            for (x0, x1, y, rgba) in runs(picture) {
                let p = [at(x0, y), at(x1, y), at(x1, y + 1), at(x0, y + 1)];
                self.over(p, "", PLAIN, scale(rgb(rgba), grey), rgba[3].into());
            }
        }
    }

    fn flying(&mut self, scene: &mut Preview, shade: f32) {
        for mut d in std::mem::take(&mut scene.drops) {
            let v = self.view.turn(d.vel);
            let mut pick = |flight: &crate::particle::Flight| flight.pick(v.x(), -v.y(), d.vel.length(), &mut d.shown);
            let name = match d.kind {
                preview::STREAK => format!("simpleblood:particle/blood_streak_{}", pick(&STREAK)),
                preview::DROP => "simpleblood:particle/blood_drop".to_owned(),
                _ => format!("simpleblood:particle/blood_spray_{}", pick(&SPRAY)),
            };
            let size = if d.kind == preview::DROP { [0.05, 0.10] } else { [d.size; 2] };
            self.billboard(d.at, size, &name, scale(d.colour, d.tone * shade), 243);
            scene.drops.push(d);
        }
        for f in &scene.fogs {
            let t = f.age as f32 / f.life.max(1) as f32;
            let fade = if t < 0.65 { 1.0 } else { 1.0 - ((t - 0.65) / 0.35).powi(2) };
            let grow = (0.4 + f.age as f32 / 40.0).min(1.0);
            let name = format!("simpleblood:particle/blood_fog_{}", f.sprite);
            self.billboard(f.at, [f.size * grow; 2], &name, f.colour, java_round(255.0 * f.alpha * fade));
        }
        for p in &scene.pieces {
            let tint = if scene.dark() && !p.bright() { scale(p.tint(), 0.25) } else { p.tint() };
            let up = if p.resting { f64::from(p.size) * 0.6 } else { 0.0 };
            let name = format!("simpleblood:particle/{}", p.texture());
            self.billboard(p.at.plus(0.0, up, 0.0), [p.size; 2], &name, tint, p.alpha());
        }
        for at in &scene.rain {
            self.billboard(*at, [0.008, 0.12], "", 0x9D_B8E0, 150);
        }
    }
}

fn rgb(c: [u8; 4]) -> i32 {
    i32::from(c[0]) << 16 | i32::from(c[1]) << 8 | i32::from(c[2])
}

/// The pixels of a picture that are there, side by side ones of one colour together: from x to x, y, colour.
fn runs(picture: &preview::Picture) -> Vec<(i32, i32, i32, [u8; 4])> {
    let mut out: Vec<(i32, i32, i32, [u8; 4])> = Vec::new();
    for (i, c) in picture.rgba.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i as i32 % picture.w, i as i32 / picture.w);
        if c[3] == 0 {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 == x && last.2 == y && last.3 == *c => last.1 += 1,
            _ => out.push((x, x + 1, y, *c)),
        }
    }
    out
}

/// `drawScene`
pub fn paint(scene: &mut Preview, view: &View) -> Painted {
    scene.camera = view.toward_viewer();
    let mut painter = Painter { view, out: Painted::default() };
    painter.blocks(scene);
    if scene.mob.present {
        painter.mob(scene);
    }
    let shade = if scene.dark() && !scene.blood_glows() { 0.25 } else { 1.0 };
    painter.tiles(scene, shade);
    painter.flying(scene, shade);
    if scene.has_water() {
        let veil = view.focus + scene.camera * 4.0;
        painter.billboard(veil, [8.0; 2], "", 0x0B_2A66, 96);
        painter.billboard(veil, [8.0; 2], "misc/underwater", 0xB0_C8FF, 36);
    }
    let depth = |q: &Quad| q.p.iter().map(|c| c[2]).sum::<f32>();
    painter.out.solid.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
    painter.out
}
