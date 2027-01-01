//! What a block looks like to a drop: `BlockToneSampler.java`, `ModelFaces.java` and the tracing
//! half of `BloodSurfaces.java`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::Atlas;
use super::geom::{Aabb, Dir, clip_boxes, face_full, full_block, traverse};
use super::sign::{self, Rect};
use super::tile::{BASE, CanvasTile, DARK};
use crate::config;
use crate::vec::{V3, v3};

/// `BlockToneSampler.QuadInfo`: a face of the block's model, its texture from 0 to 1.
#[derive(Clone, Debug)]
pub struct Quad {
    pub corners: [V3; 4],
    pub u: [f32; 4],
    pub v: [f32; 4],
    pub sprite: u32,
    pub culled: Option<Dir>,
    pub translucent: bool,
}

/// A texture's first frame.
#[derive(Debug)]
pub struct Sprite {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
}

impl Sprite {
    pub fn alpha(&self, x: i32, y: i32) -> u8 {
        self.rgba[((y * self.w + x) * 4 + 3) as usize]
    }
    fn luminance(&self, x: i32, y: i32) -> i64 {
        let i = ((y * self.w + x) * 4) as usize;
        self.rgba[i..i + 3].iter().map(|&c| i64::from(c)).sum()
    }
}

/// What the mod asks of a block state, once.
#[derive(Debug, Default)]
pub struct Info {
    /// Without `minecraft:` cut off.
    pub id: String,
    pub props: BTreeMap<String, String>,
    pub air: bool,
    pub snow: bool,
    /// Lava, fire, magma, a lit campfire (`isHot`).
    pub hot: bool,
    /// Its sound is glass: a clear texture is still solid.
    pub glass: bool,
    /// Plants, leaves, lanterns: what a shader pack makes sway.
    pub plant: bool,
}

impl Info {
    pub fn name(&self) -> &str {
        self.id.strip_prefix("minecraft:").unwrap_or(&self.id)
    }
    pub fn is(&self, name: &str) -> bool {
        self.id.strip_prefix("minecraft:") == Some(name)
    }
    pub fn prop(&self, key: &str) -> Option<&str> {
        self.props.get(key).map(String::as_str)
    }
    pub fn facing(&self) -> Option<Dir> {
        self.prop("facing").and_then(Dir::parse)
    }
    pub fn number(&self, key: &str) -> i32 {
        self.prop(key).and_then(|v| v.parse().ok()).unwrap_or(0)
    }
    /// `HalfTransparentBlock`
    pub fn half_transparent(&self) -> bool {
        let n = self.name();
        n.ends_with("glass")
            || n.ends_with("copper_grate")
            || matches!(n, "ice" | "frosted_ice" | "slime_block" | "honey_block")
    }
    /// `HalfTransparentBlock` or `IronBarsBlock`: seen from behind too.
    pub fn see_through_block(&self) -> bool {
        let n = self.name();
        n.ends_with("glass")
            || n.ends_with("glass_pane")
            || n.ends_with("copper_grate")
            || n.ends_with("iron_bars")
            || n.ends_with("copper_bars")
            || matches!(n, "ice" | "frosted_ice" | "slime_block" | "honey_block")
    }
}

/// How a lid or shell stands: `ShulkerBoxBlockEntity.getProgress` or the larger openness of a
/// chest's halves.
#[derive(Clone, Copy, Debug)]
pub enum Lid {
    Shulker(f32),
    Chest(f32),
}

/// `PistonMovingBlockEntity`
#[derive(Clone, Copy, Debug)]
pub struct Moving {
    pub source: bool,
    /// The way it goes.
    pub direction: Dir,
    pub state: u32,
}

/// The game as the surfaces see it.
pub trait World {
    fn state(&self, pos: [i32; 3]) -> u32;
    fn info(&self, state: u32) -> Arc<Info>;
    /// Boxes from the block's corner.
    fn outline(&self, state: u32, pos: [i32; 3]) -> Vec<Aabb>;
    fn collision(&self, state: u32, pos: [i32; 3]) -> Vec<Aabb>;
    /// Every face of the model: unculled first, then by side.
    fn quads(&self, state: u32) -> Vec<Quad>;
    fn sprite(&self, sprite: u32) -> Option<Arc<Sprite>>;
    fn particle_sprite(&self, state: u32) -> Option<u32>;
    /// A texture by its path under `textures/`.
    fn texture(&self, path: &str) -> Option<Sprite>;
    /// `getOffset`
    fn offset(&self, state: u32, pos: [i32; 3]) -> V3;
    fn loaded(&self, chunk: [i32; 2]) -> bool;
    /// How high the fluid stands in the block, if there is one.
    fn fluid(&self, pos: [i32; 3]) -> Option<f64>;
    fn raining_at(&self, pos: [i32; 3]) -> bool;
    fn lid(&self, pos: [i32; 3], partial: f32) -> Option<Lid>;
    fn moving(&self, pos: [i32; 3]) -> Option<Moving>;
    fn time(&self) -> i64;
    fn player(&self) -> Option<V3>;
    fn shaders(&self) -> bool;
    /// The folders this world's and this dimension's blood is kept in.
    fn place(&self) -> Option<(String, String)> {
        None
    }
    /// How many chunks far one sees.
    fn view_chunks(&self) -> i32 {
        8
    }
}

/// `BloodSurfaces.Hit`
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub pos: [i32; 3],
    pub face: Dir,
    pub point: V3,
    /// Where it lands on a lid as that lies shut.
    pub on_paint: V3,
}

impl Hit {
    pub fn new(pos: [i32; 3], face: Dir, point: V3) -> Self {
        Self { pos, face, point, on_paint: point }
    }
}

// ---- ModelFaces ----

const REACH: f64 = 0.25;
const EDGE: f64 = 0.5 / 16.0;
const MAX_QUADS: usize = 1024;
/// How near a drop must come to a blade of grass.
const DROP_RADIUS: f64 = 0.04;
const BLADE_STEP: f64 = 1.0 / 16.0;
const MAX_CACHE: usize = 2048;

/// A texture with holes, over the face it is drawn on.
#[derive(Clone, Debug)]
pub struct Cutout {
    origin: V3,
    u: V3,
    v: V3,
    w: f64,
    h: f64,
    mask: Vec<bool>,
    pw: i32,
    ph: i32,
}

impl Cutout {
    fn opaque(&self, p: V3) -> bool {
        let d = p - self.origin;
        let x = ((d.dot(self.u) / self.w * f64::from(self.pw)).floor() as i32).clamp(0, self.pw - 1);
        let y = ((d.dot(self.v) / self.h * f64::from(self.ph)).floor() as i32).clamp(0, self.ph - 1);
        self.mask[(y * self.pw + x) as usize]
    }
}

#[derive(Clone, Debug)]
pub struct Face {
    pub dir: Dir,
    pub bounds: Aabb,
    pub quad: usize,
    pub cut: Option<Cutout>,
}

#[derive(Clone, Debug)]
pub struct Slanted {
    pub index: usize,
    corner: V3,
    e1: V3,
    e2: V3,
    pub n: V3,
    cut: Option<Cutout>,
}

impl Slanted {
    pub fn score(&self, p: V3) -> f64 {
        let d = p - self.corner;
        let (a, b) = (d.dot(self.e1) / self.e1.length_sqr(), d.dot(self.e2) / self.e2.length_sqr());
        let past = |t: f64| (-t).max(t - 1.0).max(0.0);
        d.dot(self.n).abs() * 4.0 + past(a) * self.e1.length() + past(b) * self.e2.length()
    }
}

#[derive(Debug)]
struct Solid {
    bounds: Aabb,
    cuts: Vec<Cutout>,
}

#[derive(Debug, Default)]
pub struct ModelFaces {
    pub faces: Vec<Face>,
    pub slanted: Vec<Slanted>,
    solids: Vec<Solid>,
    pub usable: bool,
    pub plain: bool,
    pub within_outline: bool,
    reach: Option<Aabb>,
    covered: [bool; 6],
}

impl ModelFaces {
    fn build(quads: &[Quad], info: &Info, outline: &[Aabb], sprites: &impl Fn(u32) -> Option<Arc<Sprite>>) -> Self {
        if quads.is_empty() || quads.len() > MAX_QUADS || outline.is_empty() {
            return Self::default();
        }
        let full = full_block(outline);
        let mut cuts: Vec<Option<Cutout>> =
            quads.iter().map(|q| if info.glass { None } else { cutout(q, sprites) }).collect();
        if full && cuts.iter().all(Option::is_none) && plain_cube(quads) {
            return Self { usable: true, plain: true, within_outline: true, covered: [true; 6], ..Self::default() };
        }
        let cell = Aabb::CUBE.inflate(REACH);
        let (mut faces, mut slanted) = (Vec::new(), Vec::new());
        let mut reach: Option<Aabb> = None;
        for (i, q) in quads.iter().enumerate() {
            let bounds = q.bounds();
            if !bounds.inflate(1.0e-4).intersects(&cell) {
                continue;
            }
            if let Some(dir) = q.facing() {
                if (0..3).any(|axis| bounds.size(axis) < 1.0e-4 && dir.axis() != axis) {
                    continue;
                }
                faces.push(Face { dir, bounds, quad: i, cut: cuts[i].take() });
            } else {
                let c = &q.corners;
                let (e1, e2) = (c[1] - c[0], c[3] - c[0]);
                let n = e1.cross(c[2] - c[0]);
                if e1.length_sqr() < 1.0e-8 || e2.length_sqr() < 1.0e-8 || n.length_sqr() < 1.0e-10 {
                    continue;
                }
                slanted.push(Slanted { index: i, corner: c[0], e1, e2, n: n.normalize(), cut: cuts[i].take() });
            }
            reach = Some(reach.map_or(bounds, |r| r.union(bounds)));
        }
        let Some(reach) = reach else { return Self::default() };
        let swung = info.name().ends_with("fence_gate") && info.prop("open") == Some("true");
        let bounds = if swung {
            Aabb::CUBE
        } else {
            outline.iter().skip(1).fold(outline[0], |a, b| a.union(*b))
        }
        .inflate(1.0 / 16.0 + 1.0e-3);
        let within = !full
            && (0..3).all(|i| bounds.min[i] <= reach.min[i] && bounds.max[i] >= reach.max[i])
            && faces.iter().all(|f| f.cut.is_none())
            && slanted.iter().all(|s| s.cut.is_none());
        let covered = Dir::ALL.map(|d| {
            let (axis, side) = (d.axis(), if d.positive() { 1.0 } else { 0.0 });
            faces.iter().any(|f| {
                f.dir == d
                    && f.cut.is_none()
                    && (f.bounds.min[axis] - side).abs() <= EDGE
                    && (0..3).filter(|&i| i != axis).all(|i| f.bounds.min[i] <= EDGE && f.bounds.max[i] >= 1.0 - EDGE)
            })
        });
        Self {
            solids: solids(&faces),
            faces,
            slanted,
            usable: true,
            plain: false,
            within_outline: within,
            reach: Some(reach.inflate(1.0e-3)),
            covered,
        }
    }

    pub fn covers(&self, side: Dir) -> bool {
        self.covered[side as usize]
    }
    pub fn has_face(&self, dir: Dir, b: &Aabb) -> bool {
        self.faces.iter().any(|f| {
            f.dir == dir
                && (0..3).all(|i| (f.bounds.min[i] - b.min[i]).abs() < 1.0e-3 && (f.bounds.max[i] - b.max[i]).abs() < 1.0e-3)
        })
    }
    pub fn inside_solid(&self, p: V3) -> bool {
        self.solids.iter().any(|s| s.bounds.inflate(0.002).contains(p) && s.cuts.iter().all(|c| c.opaque(p)))
    }

    pub fn clip(&self, pos: [i32; 3], from: V3, to: V3) -> Option<Hit> {
        let (f, d) = (from - V3::of(pos), to - from);
        let reach = self.reach?;
        if !reach.contains(f) && reach.clip(f, f + d).is_none() {
            return None;
        }
        let mut best = f64::MAX;
        let mut side = None;
        for s in &self.slanted {
            let along = d.dot(s.n);
            if along >= -1.0e-9 {
                continue;
            }
            let t = (s.corner - f).dot(s.n) / along;
            if !(-1.0e-6..=1.0 + 1.0e-6).contains(&t) || t >= best {
                continue;
            }
            let at = f + d * t;
            let p = at - s.corner;
            let (a, b) = (p.dot(s.e1) / s.e1.length_sqr(), p.dot(s.e2) / s.e2.length_sqr());
            let on = -1.0e-3..=1.0 + 1.0e-3;
            if !on.contains(&a) || !on.contains(&b) || s.cut.as_ref().is_some_and(|c| !c.opaque(at)) {
                continue;
            }
            best = t;
            side = Some(Dir::nearest(s.n));
        }
        for face in &self.faces {
            let axis = face.dir.axis();
            let along = d.0[axis];
            if along * if face.dir.positive() { 1.0 } else { -1.0 } >= -1.0e-9 {
                continue;
            }
            let t = (face.bounds.min[axis] - f.0[axis]) / along;
            if !(-1.0e-6..=1.0 + 1.0e-6).contains(&t) || t >= best {
                continue;
            }
            let p = f + d * t;
            let on = (0..3)
                .filter(|&i| i != axis)
                .all(|i| p.0[i] >= face.bounds.min[i] - 1.0e-4 && p.0[i] <= face.bounds.max[i] + 1.0e-4);
            if !on || face.cut.as_ref().is_some_and(|c| !c.opaque(p)) {
                continue;
            }
            best = t;
            side = Some(face.dir);
        }
        side.map(|dir| Hit::new(pos, dir, from + d * best.max(0.0)))
    }
}

fn solids(faces: &[Face]) -> Vec<Solid> {
    let same = |a: &Aabb, b: &Aabb| {
        [0, 2].iter().all(|&i| (a.min[i] - b.min[i]).abs() < 1.0e-3 && (a.max[i] - b.max[i]).abs() < 1.0e-3)
    };
    let solid = |b: Aabb| {
        let grown = b.inflate(1.0e-3);
        let cuts = faces
            .iter()
            .filter_map(|f| {
                let axis = f.dir.axis();
                let plane = f.bounds.min[axis];
                let on = (plane - b.min[axis]).abs() < 1.0e-3 || (plane - b.max[axis]).abs() < 1.0e-3;
                f.cut.clone().filter(|_| on && grown.contains(f.bounds.center()))
            })
            .collect();
        Solid { bounds: b, cuts }
    };
    let flat = |b: &Aabb, lo: f64, hi: f64| Aabb { min: [b.min[0], lo, b.min[2]], max: [b.max[0], hi, b.max[2]] };
    let mut used = vec![false; faces.len()];
    let mut out = Vec::new();
    for up in faces.iter().filter(|f| f.dir == Dir::Up) {
        let top = up.bounds.min[1];
        let mut under: Option<usize> = None;
        for (j, down) in faces.iter().enumerate() {
            if down.dir == Dir::Down
                && !used[j]
                && down.bounds.min[1] < top - 1.0e-4
                && same(&up.bounds, &down.bounds)
                && under.is_none_or(|m| down.bounds.min[1] > faces[m].bounds.min[1])
            {
                under = Some(j);
            }
        }
        let bottom = under.map_or(top - 1.0 / 16.0, |j| {
            used[j] = true;
            faces[j].bounds.min[1]
        });
        out.push(solid(flat(&up.bounds, bottom, top)));
    }
    for (j, down) in faces.iter().enumerate() {
        if down.dir == Dir::Down && !used[j] {
            let low = down.bounds.min[1];
            out.push(solid(flat(&down.bounds, low, low + 1.0 / 16.0)));
        }
    }
    out
}

fn plain_cube(quads: &[Quad]) -> bool {
    quads.iter().all(|q| {
        q.facing().is_some_and(|d| (q.bounds().min[d.axis()] - if d.positive() { 1.0 } else { 0.0 }).abs() <= EDGE)
    })
}

/// Which corners a quad's texture starts at, and runs right and down to.
pub struct Frame {
    pub origin: V3,
    pub right: V3,
    pub down: V3,
    pub u: (f32, f32),
    pub v: (f32, f32),
}

impl Quad {
    pub fn facing(&self) -> Option<Dir> {
        let c = &self.corners;
        let n = (c[1] - c[0]).cross(c[2] - c[0]);
        if n.length_sqr() < 1.0e-10 {
            return None;
        }
        let n = n.normalize();
        let axis = (0..3).find(|&i| n.0[i].abs() > 0.99)?;
        Some(Dir::ALL[[[4, 5], [0, 1], [2, 3]][axis][usize::from(n.0[axis] > 0.0)]])
    }
    pub fn bounds(&self) -> Aabb {
        Aabb {
            min: std::array::from_fn(|i| self.corners.iter().map(|c| c.0[i]).fold(1.0e9, f64::min)),
            max: std::array::from_fn(|i| self.corners.iter().map(|c| c.0[i]).fold(-1.0e9, f64::max)),
        }
    }
    pub fn frame(&self) -> Option<Frame> {
        let ends = |a: &[f32; 4]| (a.iter().copied().fold(1.0e9, f32::min), a.iter().copied().fold(-1.0e9, f32::max));
        let (u, v) = (ends(&self.u), ends(&self.v));
        if u.1 - u.0 < 1.0e-4 || v.1 - v.0 < 1.0e-4 {
            return None;
        }
        let near = |a: f32, b: f32| (a - b).abs() < 1.0e-4;
        let (mut origin, mut right, mut down) = (None, None, None);
        for i in 0..4 {
            let (u_min, v_min) = (near(self.u[i], u.0), near(self.v[i], v.0));
            if u_min && v_min {
                origin = Some(i);
            } else if near(self.u[i], u.1) && v_min {
                right = Some(i);
            } else if u_min && near(self.v[i], v.1) {
                down = Some(i);
            }
        }
        let origin = self.corners[origin?];
        Some(Frame { origin, right: self.corners[right?] - origin, down: self.corners[down?] - origin, u, v })
    }
}

fn cutout(q: &Quad, sprites: &impl Fn(u32) -> Option<Arc<Sprite>>) -> Option<Cutout> {
    let frame = q.frame()?;
    let (w, h) = (frame.right.length(), frame.down.length());
    if w < 1.0e-4 || h < 1.0e-4 {
        return None;
    }
    let sprite = sprites(q.sprite)?;
    let size = |share: f32, texels: i32| crate::kinds::java_round(share * texels as f32).min(64).max(1);
    let (pw, ph) = (size(frame.u.1 - frame.u.0, sprite.w), size(frame.v.1 - frame.v.0, sprite.h));
    let mask = alpha_mask(&sprite, frame.u, frame.v, pw, ph);
    if mask.iter().all(|&m| m) {
        return None;
    }
    Some(Cutout { origin: frame.origin, u: frame.right * (1.0 / w), v: frame.down * (1.0 / h), w, h, mask, pw, ph })
}

/// Which pixels of a stretch of texture show anything.
pub fn alpha_mask(s: &Sprite, u: (f32, f32), v: (f32, f32), pw: i32, ph: i32) -> Vec<bool> {
    const SLACK: f64 = 0.25;
    let span = |a: (f32, f32), g: i32, n: i32, size: i32| {
        let at = |g: i32| f64::from((a.0 + (a.1 - a.0) * g as f32 / n as f32) * size as f32);
        let lo = ((at(g) + SLACK).floor() as i32).clamp(0, size - 1);
        let hi = ((at(g + 1) - SLACK).ceil() as i32).min(size).max(lo + 1);
        lo..hi
    };
    (0..ph)
        .flat_map(|gy| (0..pw).map(move |gx| (gx, gy)))
        .map(|(gx, gy)| {
            let xs = span(u, gx, pw, s.w);
            span(v, gy, ph, s.h).any(|y| xs.clone().any(|x| s.alpha(x, y) >= 16))
        })
        .collect()
}

/// `toneGrid`: the darker spots of a texture, `res` cells a side.
fn tone_grid(s: &Sprite, res: i32) -> Option<Vec<u8>> {
    let mut light = Vec::with_capacity((res * res) as usize);
    let (mut mean, mut cells) = (0.0f32, 0);
    for gy in 0..res {
        for gx in 0..res {
            let x0 = gx * s.w / res;
            let y0 = gy * s.h / res;
            let (mut sum, mut n) = (0i64, 0);
            for y in y0..((gy + 1) * s.h / res).max(y0 + 1) {
                for x in x0..((gx + 1) * s.w / res).max(x0 + 1) {
                    if s.alpha(x, y) >= 16 {
                        sum += s.luminance(x, y);
                        n += 1;
                    }
                }
            }
            let v = if n == 0 { -1.0 } else { sum as f32 / n as f32 };
            if v >= 0.0 {
                mean += v;
                cells += 1;
            }
            light.push(v);
        }
    }
    if cells == 0 {
        return None;
    }
    mean /= cells as f32;
    let dark: Vec<bool> = light.iter().map(|&v| v >= 0.0 && mean > 0.0 && v / mean < 0.80).collect();
    let at = |x: i32, y: i32| (0..res).contains(&x) && (0..res).contains(&y) && dark[(y * res + x) as usize];
    Some(
        (0..res * res)
            .map(|i| {
                let (x, y) = (i % res, i / res);
                let joined = at(x - 1, y) || at(x + 1, y) || at(x, y - 1) || at(x, y + 1);
                if at(x, y) && joined { DARK } else { BASE }
            })
            .collect(),
    )
}

// ---- the caches, and what is asked of them ----

#[derive(Default)]
pub struct Shapes {
    faces: RefCell<HashMap<u32, Arc<ModelFaces>>>,
    quads: RefCell<HashMap<u32, Arc<Vec<Quad>>>>,
    cross: RefCell<HashMap<u32, bool>>,
    see_through: RefCell<HashMap<u32, bool>>,
    tones: RefCell<HashMap<(u32, i32), Option<Arc<Vec<u8>>>>>,
    pub(super) rects: RefCell<HashMap<u32, Arc<Vec<Rect>>>>,
    pub(super) lidded: RefCell<HashMap<u32, bool>>,
    pub(super) shells: RefCell<HashMap<String, Arc<sign::ShulkerCuts>>>,
}

pub(super) fn cached<V: Clone>(cache: &RefCell<HashMap<u32, V>>, state: u32, make: impl FnOnce() -> V) -> V {
    if let Some(v) = cache.borrow().get(&state) {
        return v.clone();
    }
    let v = make();
    let mut cache = cache.borrow_mut();
    if cache.len() >= MAX_CACHE {
        cache.clear();
    }
    cache.insert(state, v.clone());
    v
}

pub fn detailed() -> bool {
    config::get().surfaces.detailed_shapes
}

impl Shapes {
    pub fn clear(&self) {
        self.faces.borrow_mut().clear();
        self.quads.borrow_mut().clear();
        self.cross.borrow_mut().clear();
        self.see_through.borrow_mut().clear();
        self.tones.borrow_mut().clear();
        self.rects.borrow_mut().clear();
        self.lidded.borrow_mut().clear();
        self.shells.borrow_mut().clear();
    }
    pub fn quads(&self, w: &dyn World, state: u32) -> Arc<Vec<Quad>> {
        cached(&self.quads, state, || Arc::new(w.quads(state)))
    }
    /// `BlockShapes.outline`
    pub fn outline(&self, w: &dyn World, state: u32, pos: [i32; 3]) -> Vec<Aabb> {
        if w.info(state).air { Vec::new() } else { w.outline(state, pos) }
    }
    pub fn collision(&self, w: &dyn World, state: u32, pos: [i32; 3]) -> Vec<Aabb> {
        if w.info(state).air { Vec::new() } else { w.collision(state, pos) }
    }
    /// `BlockToneSampler.isCrossModel`: planes through the block, as flowers are.
    pub fn cross_model(&self, w: &dyn World, state: u32) -> bool {
        cached(&self.cross, state, || {
            let quads = self.quads(w, state);
            if quads.is_empty() || quads.iter().any(|q| q.culled.is_some()) {
                return false;
            }
            let planes = (0..quads.len())
                .filter(|&i| {
                    let Some(d) = quads[i].facing() else { return true };
                    let b = quads[i].bounds();
                    (0..quads.len()).any(|j| {
                        let c = quads[j].bounds();
                        j != i
                            && quads[j].facing() == Some(d.opposite())
                            && (0..3).all(|k| (b.min[k] - c.min[k]).abs() < 1.0e-3 && (b.max[k] - c.max[k]).abs() < 1.0e-3)
                    })
                })
                .count();
            planes * 2 >= quads.len()
        })
    }
    /// `BloodSurfaces.isCrossModel`
    pub fn is_cross(&self, w: &dyn World, state: u32) -> bool {
        detailed() && self.cross_model(w, state)
    }
    pub fn see_through(&self, w: &dyn World, state: u32) -> bool {
        cached(&self.see_through, state, || self.quads(w, state).iter().any(|q| q.translucent))
    }
    pub fn sways(&self, w: &dyn World, state: u32) -> bool {
        if !config::get().surfaces.skip_swaying_blocks || !w.shaders() {
            return false;
        }
        let info = w.info(state);
        !info.air && (info.plant || self.cross_model(w, state))
    }
    /// A block entity draws it: a sign, a banner, a chest.
    pub fn hand_drawn(&self, w: &dyn World, state: u32) -> bool {
        detailed() && sign::applies(&w.info(state)) || self.lidded(w, state)
    }
    pub fn tilted(&self, w: &dyn World, state: u32) -> bool {
        let info = w.info(state);
        if !detailed() || info.air || sign::applies(&info) || self.lidded(w, state) {
            return false;
        }
        let outline = w.outline(state, [0; 3]);
        !outline.is_empty() && self.model_faces(w, state, &outline).is_some_and(|f| !f.slanted.is_empty())
    }
    pub fn model_faces(&self, w: &dyn World, state: u32, outline: &[Aabb]) -> Option<Arc<ModelFaces>> {
        if !detailed() || self.cross_model(w, state) {
            return None;
        }
        let faces = cached(&self.faces, state, || {
            let quads = self.quads(w, state);
            Arc::new(ModelFaces::build(&quads, &w.info(state), outline, &|s| w.sprite(s)))
        });
        (faces.usable && !faces.plain).then_some(faces)
    }

    pub fn trace(&self, w: &dyn World, from: V3, to: V3) -> Option<Hit> {
        let far = from.distance_sqr(to);
        if !(far <= 256.0) {
            return None;
        }
        let to = if far < 1.0e-8 { from.plus(0.0, -0.05, 0.0) } else { to };
        traverse(from, to, |pos| self.clip(w, pos, from, to))
    }
    fn clip(&self, w: &dyn World, pos: [i32; 3], from: V3, to: V3) -> Option<Hit> {
        let state = w.state(pos);
        if w.info(state).air {
            // a sign or tilted model may reach out of its own block
            let floor = f64::from(pos[1]);
            let under = [pos[0], pos[1] - 1, pos[2]];
            let below = w.state(under);
            let hit = if self.hand_drawn(w, below) {
                self.sign_clip(w, below, under, from, to)
            } else if self.tilted(w, below) {
                let outline = self.outline(w, below, under);
                self.model_faces(w, below, &outline).and_then(|f| f.clip(under, from, to))
            } else {
                None
            };
            if hit.is_some_and(|h| h.point.y() >= floor - 1.0e-6) {
                return hit;
            }
            let over = [pos[0], pos[1] + 1, pos[2]];
            let above = w.state(over);
            if self.hand_drawn(w, above) {
                let hit = self.sign_clip(w, above, over, from, to);
                return hit.filter(|h| h.point.y() <= floor + 1.0 + 1.0e-6);
            }
            return None;
        }
        if self.sways(w, state) {
            return None;
        }
        if self.hand_drawn(w, state) {
            return self.sign_clip(w, state, pos, from, to);
        }
        if !detailed() && (sign::applies(&w.info(state)) || self.cross_model(w, state)) {
            return None;
        }
        if self.cross_model(w, state) && self.collision(w, state, pos).is_empty() {
            let base = V3::of(pos) + w.offset(state, pos);
            let at = self.blade_contact(w, state, from - base, to - base)?;
            return Some(Hit::new(pos, Dir::Up, at + base));
        }
        let shape = self.outline(w, state, pos);
        if shape.is_empty() {
            return None;
        }
        let faces = self.model_faces(w, state, &shape);
        if let Some(faces) = &faces {
            let drawn = faces.clip(pos, from, to);
            if drawn.is_some() || !faces.within_outline {
                return drawn;
            }
        }
        let corner = V3::of(pos);
        let (at, dir, inside) = clip_boxes(&shape, from - corner, to - corner)?;
        (faces.is_none() || !inside).then(|| Hit::new(pos, dir, at + corner))
    }

    /// `bladeContact`: where a drop on its way first meets something drawn of a plant.
    fn blade_contact(&self, w: &dyn World, state: u32, p0: V3, p1: V3) -> Option<V3> {
        let way = p1 - p0;
        let mut best: Option<(f64, V3)> = None;
        for q in self.quads(w, state).iter() {
            let c = &q.corners;
            let (e1, e3) = (c[1] - c[0], c[3] - c[0]);
            let n = e1.cross(e3);
            if n.length_sqr() < 1.0e-12 || e1.length_sqr() < 1.0e-8 || e3.length_sqr() < 1.0e-8 {
                continue;
            }
            let n = n.normalize();
            let (d0, d1) = ((p0 - c[0]).dot(n), (p1 - c[0]).dot(n));
            let (t_in, t_out) = if (d1 - d0).abs() < 1.0e-9 {
                if d0.abs() > DROP_RADIUS {
                    continue;
                }
                (0.0, 1.0)
            } else {
                let (a, b) = ((DROP_RADIUS - d0) / (d1 - d0), (-DROP_RADIUS - d0) / (d1 - d0));
                (a.min(b).max(0.0), a.max(b).min(1.0))
            };
            let before = |t: f64| best.is_none_or(|b| t < b.0);
            if t_in > t_out || !before(t_in) {
                continue;
            }
            let Some(sprite) = w.sprite(q.sprite) else { continue };
            let steps = (((t_out - t_in) * way.length() / BLADE_STEP).ceil() as i32).max(1);
            let met = (0..=steps)
                .map(|s| t_in + (t_out - t_in) * f64::from(s) / f64::from(steps))
                .take_while(|&t| before(t))
                .find_map(|t| {
                    let p = p0 + way * t;
                    let on = p - n * (p - c[0]).dot(n);
                    let d = on - c[0];
                    let (a, b) = (d.dot(e1) / e1.length_sqr(), d.dot(e3) / e3.length_sqr());
                    if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) {
                        return None;
                    }
                    let texel = |c: &[f32; 4], size: i32| {
                        let at = f64::from(c[0]) + a * f64::from(c[1] - c[0]) + b * f64::from(c[3] - c[0]);
                        ((at * f64::from(size)).floor() as i32).clamp(0, size - 1)
                    };
                    (sprite.alpha(texel(&q.u, sprite.w), texel(&q.v, sprite.h)) >= 16).then_some((t, on))
                });
            best = met.or(best);
        }
        best.map(|b| b.1)
    }

    pub fn visible_solid_at(&self, w: &dyn World, p: V3) -> bool {
        let pos = p.block();
        let state = w.state(pos);
        if w.info(state).air || self.sways(w, state) {
            return false;
        }
        let shape = self.outline(w, state, pos);
        if shape.is_empty() {
            return false;
        }
        let local = p - V3::of(pos);
        match self.model_faces(w, state, &shape) {
            Some(faces) => faces.inside_solid(local),
            None => shape.iter().any(|b| b.inflate(0.002).contains(local)),
        }
    }
    /// Can the side of a block be seen, or is a whole face against it?
    pub fn exposed(&self, w: &dyn World, pos: [i32; 3], dir: Dir) -> bool {
        let next = super::geom::beside(pos, dir);
        let state = w.state(next);
        let shape = self.outline(w, state, next);
        if shape.is_empty() || self.cross_model(w, state) || self.sways(w, state) || !face_full(&shape, dir.opposite()) {
            return true;
        }
        self.model_faces(w, state, &shape).is_some_and(|f| !f.covers(dir.opposite()))
    }

    /// `BlockToneSampler.sample`: the darker spots of the block under a tile.
    pub fn base_tones(&self, w: &dyn World, tile: &CanvasTile) -> Option<Vec<u8>> {
        let quads = self.quads(w, tile.state);
        let sprite = quads
            .iter()
            .find(|q| q.culled == Some(tile.face))
            .map(|q| q.sprite)
            .or_else(|| w.particle_sprite(tile.state))?;
        let res = tile.res;
        let known = self.tones.borrow().get(&(sprite, res)).cloned();
        let grid = known.unwrap_or_else(|| {
            let grid = w.sprite(sprite).and_then(|s| tone_grid(&s, res)).map(Arc::new);
            self.tones.borrow_mut().insert((sprite, res), grid.clone());
            grid
        })?;
        let corner = V3::of(tile.pos);
        let start = |axis: V3| {
            let from = V3(std::array::from_fn(|i| corner.0[i] + if axis.0[i] < 0.0 { 1.0 } else { 0.0 }));
            super::geom::round((tile.o - from).dot(axis) * f64::from(res))
        };
        let (u, v) = (start(tile.u), start(tile.v));
        Some(
            (0..tile.ph)
                .flat_map(|y| (0..tile.pw).map(move |x| (x, y)))
                .map(|(x, y)| grid[((v + y).rem_euclid(res) * res + (u + x).rem_euclid(res)) as usize])
                .collect(),
        )
    }

    /// `quadTile`: a tile over one face of the model, holes and all.
    #[allow(clippy::too_many_arguments)]
    pub fn quad_tile(&self, w: &dyn World, key: super::tile::Key, state: u32, quad: &Quad, res: i32, offset: V3, now: i32) -> Option<CanvasTile> {
        let frame = quad.frame()?;
        let (width, height) = (frame.right.length(), frame.down.length());
        if width < 1.0e-4 || height < 1.0e-4 {
            return None;
        }
        let (u, v) = (frame.right * (1.0 / width), frame.down * (1.0 / height));
        let sprite = w.sprite(quad.sprite);
        let (sw, sh) = sprite.as_ref().map_or((16, 16), |s| (s.w, s.h));
        let side = |share: f32, texels: i32| {
            crate::kinds::java_round(share * texels as f32 * res as f32 / 16.0).clamp(1, Atlas::TILE)
        };
        let (pw, ph) = (side(frame.u.1 - frame.u.0, sw), side(frame.v.1 - frame.v.0, sh));
        let mask = sprite.as_ref().map(|s| alpha_mask(s, frame.u, frame.v, pw, ph));
        let origin = frame.origin + V3::of(key.pos) + offset;
        let mut tile = CanvasTile::plane(key, state, origin, u, v, width, height, res, now, mask, pw, ph);
        if let Some(s) = &sprite {
            let side = |share: f32, texels: i32| crate::kinds::java_round(share * texels as f32).clamp(1, Atlas::TILE);
            let (tw, th) = (side(frame.u.1 - frame.u.0, sw), side(frame.v.1 - frame.v.0, sh));
            if tw > pw || th > ph {
                tile.cut_to(tw, th, alpha_mask(s, frame.u, frame.v, tw, th));
            }
        }
        let c = &quad.corners;
        let n = (c[1] - c[0]).cross(c[2] - c[0]);
        if n.length_sqr() > 1.0e-8 && n.dot(tile.n) < 0.0 {
            tile.n = tile.n * -1.0;
        }
        Some(tile)
    }

    // ---- cauldrons ----

    pub fn cauldron_water(&self, w: &dyn World, state: u32) -> f64 {
        let info = w.info(state);
        if info.is("water_cauldron") { f64::from(6 + 3 * info.number("level")) / 16.0 } else { 0.0 }
    }
    pub fn in_cauldron_water(&self, w: &dyn World, p: V3) -> bool {
        const E: f64 = 1.0e-3;
        let pos = p.block();
        let height = self.cauldron_water(w, w.state(pos));
        let l = p - V3::of(pos);
        let rim = 2.0 / 16.0 - E..=14.0 / 16.0 + E;
        height > 0.0 && l.y() <= height + E && rim.contains(&l.x()) && rim.contains(&l.z())
    }
}

#[allow(dead_code)]
pub const UP: V3 = v3(0.0, 1.0, 0.0);
