//! `ModelFacesOfMob.Face`, `MobTextures.Alpha` and `MobFace`: a side of a mob's model as it is drawn, and its blood.

use std::sync::Arc;

use crate::kinds::{GLOW_BIT, mix};
use crate::surface::{Atlas, Effect};
use crate::vec::{Rng, V3, v3};

/// Which texels of a texture are drawn.
#[derive(Debug)]
pub struct Alpha {
    pub opaque: Vec<bool>,
    pub w: i32,
    pub h: i32,
}

impl Alpha {
    /// `MobTextures.read`: None for a texture without holes.
    pub fn read(w: i32, h: i32, alpha: impl Fn(i32, i32) -> u8) -> Option<Self> {
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 1 << 22 {
            return None;
        }
        let opaque: Vec<bool> = (0..w * h).map(|i| alpha(i % w, i / w) >= 16).collect();
        opaque.contains(&false).then_some(Self { opaque, w, h })
    }
    fn at(&self, u: f64, v: f64) -> bool {
        let (x, y) = ((u * f64::from(self.w)).floor() as i32, (v * f64::from(self.h)).floor() as i32);
        x < 0 || y < 0 || x >= self.w || y >= self.h || self.opaque[(y * self.w + x) as usize]
    }
}

/// A polygon of a model: its address, as the models stay where they are.
pub type Key = usize;

#[derive(Clone, Debug)]
pub struct Face {
    pub key: Key,
    pub cube: i32,
    /// Its corners from the camera, and in the world.
    pub p: [[f32; 3]; 4],
    pub w: [V3; 4],
    s: [f32; 4],
    t: [f32; 4],
    u: [f32; 4],
    v: [f32; 4],
    pub alpha: Option<Arc<Alpha>>,
    pub n: V3,
    pub pw: i32,
    pub ph: i32,
}

impl Face {
    /// `addPolygon`: `v` is the polygon in its model (x, y, z, u, v), `p` its corners from the camera.
    pub fn new(key: Key, cube: i32, v: &[[f32; 5]; 4], p: [[f32; 3]; 4], n: V3, camera: V3) -> Option<Self> {
        let range = |i: usize| v.iter().fold((f32::MAX, f32::MIN), |(lo, hi), c| (lo.min(c[i]), hi.max(c[i])));
        let ((u0, u1), (v0, v1)) = (range(3), range(4));
        if u1 - u0 < 1e-6 || v1 - v0 < 1e-6 {
            return None;
        }
        let (mut across, mut down) = (0f32, 0f32);
        for k in 0..4 {
            let (a, b) = (&v[k], &v[(k + 1) % 4]);
            let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let len = f64::from(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32;
            if (a[3] - b[3]).abs() > (a[4] - b[4]).abs() {
                across = across.max(len);
            } else {
                down = down.max(len);
            }
        }
        if across < 0.5 || down < 0.5 || n.length_sqr() < 1e-8 {
            return None;
        }
        Some(Self {
            key,
            cube,
            p,
            w: p.map(|c| V3(c.map(f64::from)) + camera),
            s: std::array::from_fn(|k| (v[k][3] - u0) / (u1 - u0)),
            t: std::array::from_fn(|k| (v[k][4] - v0) / (v1 - v0)),
            u: std::array::from_fn(|k| v[k][3]),
            v: std::array::from_fn(|k| v[k][4]),
            alpha: None,
            n: n.normalize(),
            pw: crate::kinds::java_round(across).clamp(1, 16),
            ph: crate::kinds::java_round(down).clamp(1, 16),
        })
    }

    pub fn point(&self, a: f64, b: f64) -> V3 {
        self.w[0] + (self.w[1] - self.w[0]) * a + (self.w[3] - self.w[0]) * b
    }
    /// The place of a texture spot, as shares of the face.
    pub fn at(&self, fx: f64, fy: f64) -> V3 {
        let [a, b] = self.edge_weights(fx, fy);
        self.point(a, b)
    }
    pub fn edge_weights(&self, fx: f64, fy: f64) -> [f64; 2] {
        let d = |c: &[f32; 4], k: usize| f64::from(c[k] - c[0]);
        let (s1, s3, t1, t3) = (d(&self.s, 1), d(&self.s, 3), d(&self.t, 1), d(&self.t, 3));
        let det = s1 * t3 - s3 * t1;
        if det.abs() < 1e-9 {
            return [0.0; 2];
        }
        let (dx, dy) = (fx - f64::from(self.s[0]), fy - f64::from(self.t[0]));
        [(dx * t3 - s3 * dy) / det, (s1 * dy - dx * t1) / det]
    }
    fn blend(c: &[f32; 4], a: f64, b: f64) -> f64 {
        f64::from(c[0]) + f64::from(c[1] - c[0]) * a + f64::from(c[3] - c[0]) * b
    }
    pub fn drawn_at(&self, a: f64, b: f64) -> bool {
        self.alpha.as_ref().is_none_or(|alpha| alpha.at(Self::blend(&self.u, a, b), Self::blend(&self.v, a, b)))
    }
    pub fn s_at(&self, a: f64, b: f64) -> f64 {
        Self::blend(&self.s, a, b)
    }
    pub fn t_at(&self, a: f64, b: f64) -> f64 {
        Self::blend(&self.t, a, b)
    }
    pub fn s0(&self) -> [f64; 2] {
        [f64::from(self.s[0]), f64::from(self.t[0])]
    }
    /// The canvas pixel at a place on the face.
    pub fn pixel(&self, a: f64, b: f64) -> [i32; 2] {
        let cut = |share: f64, n: i32| (share * f64::from(n)).min(f64::from(n - 1)).max(0.0) as i32;
        [cut(self.s_at(a, b), self.pw), cut(self.t_at(a, b), self.ph)]
    }
    /// Along both edges, and off the plane.
    pub fn locate(&self, at: V3) -> Option<[f64; 3]> {
        let (e1, e3, q) = (self.w[1] - self.w[0], self.w[3] - self.w[0], at - self.w[0]);
        let (a11, a13, a33) = (e1.dot(e1), e1.dot(e3), e3.dot(e3));
        let det = a11 * a33 - a13 * a13;
        if det < 1e-12 {
            return None;
        }
        let (b1, b3) = (q.dot(e1), q.dot(e3));
        Some([(b1 * a33 - b3 * a13) / det, (a11 * b3 - a13 * b1) / det, q.dot(self.n)])
    }
    /// The corner's place in the texture region of its canvas.
    pub fn corner(&self, k: usize) -> [f32; 2] {
        [self.s[k] * self.pw as f32, self.t[k] * self.ph as f32]
    }
    /// Which canvas pixels lie on texels that are drawn; None when all are.
    fn mask(&self) -> Option<Vec<bool>> {
        self.alpha.as_ref()?;
        let spot = |i: i32| {
            let share = |c: i32, n: i32| (f64::from(c) + 0.5) / f64::from(n);
            let [a, b] = self.edge_weights(share(i % self.pw, self.pw), share(i / self.pw, self.ph));
            self.drawn_at(a, b)
        };
        let drawn: Vec<bool> = (0..self.pw * self.ph).map(spot).collect();
        drawn.contains(&false).then_some(drawn)
    }
}

pub const MAX_DEPTH: i32 = 6;
const TONE: [f32; 4] = [0.86, 1.0, 1.0, 1.18];

/// When blood gets on a body, and how long it lasts.
#[derive(Clone, Copy, Debug)]
pub struct When {
    pub now: i32,
    pub lifetime: i32,
}

/// `MobFace`
#[derive(Clone, Debug)]
pub struct Canvas {
    pub pw: i32,
    pub ph: i32,
    depth: Vec<u8>,
    tone: Vec<u8>,
    rgb: Vec<i32>,
    born: Vec<i32>,
    life: Vec<i32>,
    pub count: usize,
    pub slot: i32,
    pub dirty: bool,
    pub glow: i32,
    pub last_seen: i32,
    pub drawn: Option<Arc<Vec<bool>>>,
}

impl Canvas {
    pub fn new(pw: i32, ph: i32, drawn: Option<Arc<Vec<bool>>>) -> Self {
        let n = (pw * ph) as usize;
        Self {
            pw,
            ph,
            depth: vec![0; n],
            tone: vec![0; n],
            rgb: vec![0; n],
            born: vec![0; n],
            life: vec![0; n],
            count: 0,
            slot: -1,
            dirty: false,
            glow: 0,
            last_seen: 0,
            drawn,
        }
    }
    pub fn of(face: &Face) -> Self {
        Self::new(face.pw, face.ph, face.mask().map(Arc::new))
    }
    pub fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.pw && y < self.ph
    }
    pub fn depth_at(&self, x: i32, y: i32) -> i32 {
        i32::from(self.depth[(y * self.pw + x) as usize])
    }

    pub fn add(&mut self, [x, y]: [i32; 2], units: i32, colour: i32, when: When, rng: &mut dyn Rng) -> bool {
        let i = (y * self.pw + x) as usize;
        if self.drawn.as_ref().is_some_and(|d| !d[i]) {
            return false;
        }
        let before = i32::from(self.depth[i]);
        self.rgb[i] = if before == 0 {
            self.count += 1;
            self.tone[i] = rng.int(TONE.len() as i32) as u8;
            self.life[i] = ((when.lifetime as f32 * (0.85 + rng.float() * 0.3)) as i32).max(20);
            colour
        } else {
            let wet = mix::wetness(when.now, self.born[i], self.life[i]);
            let spot = mix::spot(x, y, self.pw * 131 + self.ph);
            mix::join(self.rgb[i], before as f32, colour, units as f32, wet, spot, rng.float())
        };
        self.born[i] = when.now;
        self.depth[i] = (before + units).min(MAX_DEPTH) as u8;
        self.dirty = true;
        true
    }
    /// A pixel's worth off a place, and its colour.
    pub fn take(&mut self, x: i32, y: i32) -> i32 {
        let i = (y * self.pw + x) as usize;
        if self.depth[i] == 0 {
            return -1;
        }
        self.depth[i] -= 1;
        self.count -= usize::from(self.depth[i] == 0);
        self.dirty = true;
        self.rgb[i]
    }
    /// True when nothing is left.
    pub fn age(&mut self, now: i32, wash: i32) -> bool {
        for i in 0..self.depth.len() {
            if self.depth[i] == 0 {
                continue;
            }
            self.born[i] -= wash.max(0);
            if now - self.born[i] >= self.life[i] {
                self.depth[i] = 0;
                self.count -= 1;
                self.dirty = true;
            }
        }
        self.dirty |= wash > 0 && self.count > 0;
        self.count == 0
    }

    /// `refresh`: its picture into its slot of the shared texture.
    pub fn refresh(&mut self, atlas: &mut Atlas, now: i32, opacity: f32) -> Option<Effect> {
        if self.slot < 0 {
            self.slot = atlas.acquire()?;
        }
        let cut = |c: f32| (c as i32).clamp(0, 255) as u8;
        let mut rgba = vec![0; self.depth.len() * 4];
        let mut glowing = 0.0;
        for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
            if self.depth[i] == 0 {
                continue;
            }
            let (depth, c) = (f32::from(self.depth[i]), self.rgb[i]);
            let age = (now - self.born[i]) as f32 / self.life[i].max(1) as f32;
            let dry = ((age - 0.35) / 0.35).clamp(0.0, 1.0);
            if c & GLOW_BIT != 0 {
                glowing += 1.0 - dry;
            }
            let deep = ((depth - 1.0) / 3.0).min(1.0);
            let f = TONE[usize::from(self.tone[i])] * (1.0 - 0.16 * dry) * (1.0 - 0.08 * deep);
            let mut alpha = opacity * (0.55 + 0.45 * ((depth - 1.0) / 2.0).min(1.0));
            if age > 0.75 {
                alpha *= 1.0 - ((age - 0.75) / 0.25).min(1.0);
            }
            let tint = |shift: i32| cut((c >> shift & 0xff) as f32 * f);
            px.copy_from_slice(&[tint(16), tint(8), tint(0), cut(alpha * 255.0)]);
        }
        self.glow =
            if self.count == 0 { 0 } else { crate::kinds::java_round(15.0 * (glowing / self.count as f32).min(1.0)) };
        self.dirty = false;
        Some(Effect::Upload { slot: self.slot, w: self.pw, h: self.ph, rgba })
    }
    pub fn dispose(&mut self, atlas: &mut Atlas) {
        atlas.release(self.slot);
        self.slot = -1;
    }
}

/// The way down a face, as `flow` steps over its canvas; None where it is too level.
pub fn downhill(f: &Face, canvas: &Canvas) -> Option<[i32; 2]> {
    let (nx, ny, nz) = (f.n.x(), f.n.y(), f.n.z());
    let g = v3(nx * ny, -1.0 + ny * ny, nz * ny);
    if g.length() < 0.35 {
        return None;
    }
    let [a, b, _] = f.locate(f.w[0] + g)?;
    let [s0, t0] = f.s0();
    let (px, py) = ((f.s_at(a, b) - s0) * f64::from(canvas.pw), (f.t_at(a, b) - t0) * f64::from(canvas.ph));
    let sign = |c: f64| if c == 0.0 { 0 } else { c.signum() as i32 };
    let x = if px.abs() > py.abs() * 0.5 { sign(px) } else { 0 };
    let y = if py.abs() > px.abs() * 0.5 { sign(py) } else { 0 };
    ([x, y] != [0, 0]).then_some([x, y])
}
