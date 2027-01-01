//! Pictures of copied blocks, worked out on the processor from the blocks' own models and
//! textures: the clipboard's, which can be turned, and those of blueprints.
//!
//! [`Cells`] collects the blocks (on any thread), [`Model`] what they look like (on the game's),
//! [`Model::render`] draws them from any side on all cores, [`Turning`] does all of it for a window.
use crate::api::Cx;
use crate::world::clip::Clip;
use crate::world::states::{States, is};
use crate::world::{S, block_at, index_in, section_of};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::Arc;

/// Down, up, north, south, west, east: the axis across, the side's two axes, its brightness.
const SIDES: [(usize, usize, usize, f64, f32); 6] = [(1, 0, 2, 0.0, 0.5), (1, 0, 2, 1.0, 1.0), (2, 0, 1, 0.0, 0.8), (2, 0, 1, 1.0, 0.8), (0, 2, 1, 0.0, 0.62), (0, 2, 1, 1.0, 0.62)];
/// How light a corner is with so many of its three neighbours built.
const NOOK: [f32; 4] = [1.0, 0.84, 0.72, 0.6];

/// A texture and its smaller sizes, the largest first.
struct Texture {
    levels: Vec<(usize, Vec<u8>)>,
}
impl Texture {
    fn new(rgba: Vec<u8>) -> Self {
        let edge = ((rgba.len() / 4) as f64).sqrt() as u32;
        let levels = if edge == 0 { Vec::new() } else { crate::api::Pixels::new([edge, edge], rgba).levels };
        Self { levels: levels.into_iter().map(|(s, p)| (s[0] as usize, p)).collect() }
    }
    fn rgba(&self) -> &[u8] {
        self.levels.first().map_or(&[], |l| &l.1)
    }
}
/// A flat rectangle of a block.
struct Face {
    side: usize,
    /// Its place along the side's axis, 0 to 1.
    plane: f64,
    rect: [f32; 4],
    uv: [f32; 6],
    texture: usize,
    tint: [f32; 3],
}
#[derive(Default)]
struct Look {
    faces: Vec<Face>,
    /// Two crossed pictures (flowers).
    cross: Option<(usize, [f32; 3])>,
    /// Nothing is seen between two that touch (glass, water).
    clear: bool,
    /// It darkens the nooks beside it.
    solid: bool,
    /// Only its outline is known: the game draws it by itself.
    guess: bool,
}
/// The blocks of a clip: per section their place in `states`, one up; 0 is nothing.
pub struct Cells {
    /// Its lowest block and the one past its highest, without the empty room round them.
    ends: [[i32; 3]; 2],
    sections: HashMap<S, Box<[u16; 4096]>>,
    states: Vec<u32>,
}
impl Cells {
    pub fn new(clip: &Clip, states: &States) -> Self {
        let mut numbers: HashMap<u32, u16> = HashMap::new();
        let mut sections = HashMap::new();
        let mut ends = [[i32::MAX; 3], [0; 3]];
        for s in &clip.edit.sections {
            let mut cells = Box::new([0u16; 4096]);
            let mut last = (u32::MAX, 0);
            for i in s.mask.iter() {
                let state = s.states.get(i);
                if last.0 != state {
                    let next = numbers.len() as u16 + 1;
                    last = (state, if states.is(state, is::AIR) { 0 } else { *numbers.entry(state).or_insert(next) });
                }
                cells[i] = last.1;
                if last.1 > 0 {
                    let p = block_at(s.at, i);
                    ends = [std::array::from_fn(|k| ends[0][k].min(p[k])), std::array::from_fn(|k| ends[1][k].max(p[k] + 1))];
                }
            }
            sections.insert(s.at, cells);
        }
        let mut all: Vec<(u32, u16)> = numbers.into_iter().collect();
        all.sort_by_key(|s| s.1);
        if ends[0][0] == i32::MAX {
            ends = [[0; 3], clip.size];
        }
        Self { ends, sections, states: all.into_iter().map(|s| s.0).collect() }
    }
}
/// Where a picture is taken from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    /// The camera stands so many degrees round and above.
    pub yaw: f64,
    pub pitch: f64,
    /// 1 shows all of it.
    pub zoom: f64,
}
pub struct Model {
    cells: Cells,
    looks: Vec<Look>,
    textures: Arc<Vec<Texture>>,
}
/// How finely a picture is worked out: rays to each side of a pixel, and what they see of the textures.
struct Fine {
    /// Steps down in the textures' sizes for a texture of one pixel.
    level: f64,
    nooks: bool,
}
type Section<'a> = Option<(S, Option<&'a [u16; 4096]>)>;
fn tint(rgb: Option<u32>) -> [f32; 3] {
    rgb.map_or([1.0; 3], |c| [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0))
}
impl Model {
    pub fn new(cx: &mut Cx<'_>, cells: Cells) -> Self {
        let (looks, textures) = looks(cx, &cells.states);
        Self { cells, looks, textures: Arc::new(textures) }
    }
    /// `size` pixels, straight alpha, each the mean of `rays` x `rays`.
    pub fn render(&self, view: View, size: [usize; 2], rays: usize) -> Vec<u8> {
        let (sy, cy) = (view.yaw / 360.0 * TAU).sin_cos();
        let (sp, cp) = (view.pitch / 360.0 * TAU).sin_cos();
        let dir = [-sy * cp, -sp, cy * cp];
        let right = [-cy, 0.0, -sy];
        let up = [-sy * sp, cp, cy * sp];
        let [low, high] = self.cells.ends.map(|p| p.map(f64::from));
        let middle: [f64; 3] = std::array::from_fn(|i| (low[i] + high[i]) / 2.0);
        let half: [f64; 3] = std::array::from_fn(|i| (high[i] - low[i]) / 2.0);
        // Turned round, it keeps its size.
        let wide = half[0].hypot(half[2]);
        let tall = wide * sp.abs() + half[1] * cp.abs();
        let [w, h] = size.map(|v| v.max(1) as f64);
        // Blocks to a pixel.
        let step = (2.0 * wide / w).max(2.0 * tall / h).max(1e-6) * 1.04 / view.zoom.max(0.01);
        let back = wide + half[1] + 1.0;
        let fine = Fine { level: (step / rays as f64).log2(), nooks: step < 0.7 };
        let row = |y: usize, out: &mut [u8]| {
            for (x, pixel) in out.chunks_exact_mut(4).enumerate() {
                let mut sum = [0f32; 4];
                for n in 0..rays * rays {
                    let at = |v: usize, n: usize| v as f64 + (n as f64 + 0.5) / rays as f64;
                    let (a, b) = ((at(x, n % rays) - w / 2.0) * step, (h / 2.0 - at(y, n / rays)) * step);
                    let from = std::array::from_fn(|i| middle[i] + right[i] * a + up[i] * b - dir[i] * back);
                    let c = self.trace(from, dir, &fine);
                    (0..4).for_each(|i| sum[i] += c[i]);
                }
                if sum[3] > 0.0 {
                    let c = |i: usize| (sum[i] / sum[3] * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                    pixel.copy_from_slice(&[c(0), c(1), c(2), (sum[3] / (rays * rays) as f32 * 255.0 + 0.5) as u8]);
                }
            }
        };
        let mut out = vec![0; size[0] * size[1] * 4];
        // Rows go to whoever is free: those in the middle take longest.
        let rows = std::sync::Mutex::new(out.chunks_exact_mut(size[0].max(1) * 4).enumerate());
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2).clamp(1, 8));
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let next = rows.lock().unwrap_or_else(|e| e.into_inner()).next();
                    let Some((y, part)) = next else { break };
                    row(y, part);
                });
            }
        });
        out
    }
    fn cell<'a>(&'a self, p: [i32; 3], section: &mut Section<'a>) -> u16 {
        let s = section_of(p);
        if section.is_none_or(|k| k.0 != s) {
            *section = Some((s, self.cells.sections.get(&s).map(|b| &**b)));
        }
        section.and_then(|k| k.1).map_or(0, |c| c[index_in(p)])
    }
    /// The colour a ray brings back, times how solid it is.
    fn trace(&self, from: [f64; 3], dir: [f64; 3], fine: &Fine) -> [f32; 4] {
        let inv = dir.map(|d| if d.abs() < 1e-9 { 1e9 } else { 1.0 / d });
        let (mut near, mut far) = (0.0f64, f64::INFINITY);
        for i in 0..3 {
            let (a, b) = ((f64::from(self.cells.ends[0][i]) - from[i]) * inv[i], (f64::from(self.cells.ends[1][i]) - from[i]) * inv[i]);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        let (mut color, mut left) = ([0.0f32; 3], 1.0f32);
        let mut section: Section<'_> = None;
        let mut before = 0;
        let mut t = near + 1e-6;
        while t < far && left > 0.02 {
            let cell: [i32; 3] = std::array::from_fn(|i| (from[i] + dir[i] * t).floor() as i32);
            let look = self.cell(cell, &mut section);
            // An empty section is passed at once.
            let (low, edge) = if section.is_some_and(|k| k.1.is_none()) { (block_at(section_of(cell), 0), 16) } else { (cell, 1) };
            let leave = (0..3).map(|i| (f64::from(low[i] + if dir[i] > 0.0 { edge } else { 0 }) - from[i]) * inv[i]).filter(|v| *v > t - 1e-9).fold(f64::INFINITY, f64::min);
            if look > 0 && !(look == before && self.looks[look as usize - 1].clear) {
                self.block(look, cell, from, dir, inv, fine, &mut color, &mut left);
            }
            before = look;
            t = leave.max(t) + 1e-6;
        }
        let a = 1.0 - left;
        if a <= 0.02 { [0.0; 4] } else { [color[0], color[1], color[2], a] }
    }
    /// What the ray meets in one block, nearest first.
    #[allow(clippy::too_many_arguments)]
    fn block(&self, look: u16, cell: [i32; 3], from: [f64; 3], dir: [f64; 3], inv: [f64; 3], fine: &Fine, color: &mut [f32; 3], left: &mut f32) {
        const MOST: usize = 16;
        let look = &self.looks[look as usize - 1];
        let from: [f64; 3] = std::array::from_fn(|i| from[i] - f64::from(cell[i]));
        let (mut hits, mut n) = ([(0.0f64, [0f32; 4]); MOST], 0);
        let point = |t: f64| -> [f64; 3] { std::array::from_fn(|i| from[i] + dir[i] * t) };
        for f in &look.faces {
            let (axis, a, b, out, shade) = SIDES[f.side];
            // Only faces turned to the camera.
            if (dir[axis] > 0.0) == (out > 0.5) || n == MOST {
                continue;
            }
            let t = (f.plane - from[axis]) * inv[axis];
            let p = point(t);
            let (u, v) = (p[a] as f32, p[b] as f32);
            if u < f.rect[0] - 1e-4 || u > f.rect[2] + 1e-4 || v < f.rect[1] - 1e-4 || v > f.rect[3] + 1e-4 {
                continue;
            }
            let [u0, v0, uu, uv, vu, vv] = f.uv;
            let shade = if fine.nooks && f.plane == out { shade * self.nook(cell, f.side, u, v) } else { shade };
            hits[n] = (t, self.sample(f.texture, [u0 + u * uu + v * vu, v0 + u * uv + v * vv], f.tint, shade, fine));
            n += 1;
        }
        if let Some((texture, tint)) = look.cross {
            for sign in [1.0, -1.0] {
                // x - 0.5 = sign * (z - 0.5)
                let d = dir[0] - sign * dir[2];
                let t = ((sign * (from[2] - 0.5)) - (from[0] - 0.5)) / d;
                let p = point(t);
                if d.abs() > 1e-9 && n < MOST && p.iter().all(|v| (0.0..=1.0).contains(v)) {
                    hits[n] = (t, self.sample(texture, [p[0] as f32, 1.0 - p[1] as f32], tint, 0.95, fine));
                    n += 1;
                }
            }
        }
        hits[..n].sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, c) in &hits[..n] {
            (0..3).for_each(|i| color[i] += c[i] * c[3] * *left);
            *left *= 1.0 - c[3];
        }
    }
    /// How much light comes to a place on a block's side, by what stands round it.
    fn nook(&self, cell: [i32; 3], side: usize, u: f32, v: f32) -> f32 {
        let (axis, a, b, out, _) = SIDES[side];
        let mut section: Section<'_> = None;
        let mut built = |da: i32, db: i32| {
            let mut p = cell;
            p[axis] += if out > 0.5 { 1 } else { -1 };
            p[a] += da;
            p[b] += db;
            let look = self.cell(p, &mut section);
            usize::from(look > 0 && self.looks[look as usize - 1].solid)
        };
        let (l, r, d, t) = (built(-1, 0), built(1, 0), built(0, -1), built(0, 1));
        let mut corner = |x: usize, y: usize, da: i32, db: i32| NOOK[if x + y == 2 { 3 } else { x + y + built(da, db) }];
        let (ld, rd, lt, rt) = (corner(l, d, -1, -1), corner(r, d, 1, -1), corner(l, t, -1, 1), corner(r, t, 1, 1));
        let (u, v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
        (ld * (1.0 - u) + rd * u) * (1.0 - v) + (lt * (1.0 - u) + rt * u) * v
    }
    fn sample(&self, texture: usize, at: [f32; 2], tint: [f32; 3], shade: f32, fine: &Fine) -> [f32; 4] {
        let Some(t) = self.textures.get(texture).filter(|t| !t.levels.is_empty()) else { return [0.6 * shade, 0.6 * shade, 0.6 * shade, 1.0] };
        // Where many of its pixels fall on one ray, their mean.
        let level = ((t.levels[0].0 as f64).log2() + fine.level).round().clamp(0.0, (t.levels.len() - 1) as f64);
        let (edge, rgba) = &t.levels[level as usize];
        let at = at.map(|v| ((v.max(0.0) * *edge as f32) as usize).min(edge - 1));
        let p = &rgba[(at[1] * edge + at[0]) * 4..][..4];
        let c = |i: usize| f32::from(p[i]) / 255.0 * tint[i] * shade;
        [c(0), c(1), c(2), f32::from(p[3]) / 255.0]
    }
}
/// A model on its way: the blocks are read on a thread, their looks asked of the game after that.
pub struct Making(Receiver<Cells>);
impl Making {
    pub fn new(clip: Arc<Clip>, states: Arc<States>) -> Self {
        let (send, receive) = channel();
        std::thread::spawn(move || _ = send.send(Cells::new(&clip, &states)));
        Self(receive)
    }
    /// Once, when it is ready.
    pub fn done(&self, cx: &mut Cx<'_>) -> Option<Arc<Model>> {
        self.0.try_recv().ok().map(|c| Arc::new(Model::new(cx, c)))
    }
}
fn looks(cx: &mut Cx<'_>, states: &[u32]) -> (Vec<Look>, Vec<Texture>) {
    // Tests have no game with textures: whole blocks, told apart by their names.
    if cfg!(test) {
        let upright = [0.0, 1.0, 1.0, 0.0, 0.0, -1.0];
        let grey = |s: &u32| 70 + (cx.states.text(*s).bytes().fold(7u32, |h, c| (h ^ u32::from(c)).wrapping_mul(0x0100_0193)) >> 9 & 127) as u8;
        let whole = |t: usize| Look { faces: (0..6).map(|side| Face { side, plane: SIDES[side].3, rect: [0.0, 0.0, 1.0, 1.0], uv: upright, texture: t, tint: [1.0; 3] }).collect(), solid: true, ..Look::default() };
        return ((0..states.len()).map(whole).collect(), states.iter().map(|s| { let g = grey(s); Texture::new(vec![g, g, g, 255]) }).collect());
    }
    let here = cx.camera.pos.map(|v| v.floor() as i32);
    let names = cx.states.clone();
    let host = cx.game.host();
    let keys: Vec<mod_api::BlockState> = states.iter().filter_map(|&s| host.block_state_id(&names.text(s)).or_else(|| host.block_state_id("minecraft:stone"))).collect();
    let sprites = host.block_sprites(&keys);
    let fluids = host.texture_sprites(&["block/water_still", "block/lava_still"]);
    let mut wanted: Vec<mod_api::SpriteRef> = Vec::new();
    let mut texture = |s: mod_api::SpriteRef| {
        wanted.iter().position(|w| (w.array, w.layer) == (s.array, s.layer)).unwrap_or_else(|| {
            wanted.push(s);
            wanted.len() - 1
        })
    };
    const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    let upright = |side: usize| if side < 2 { [0.0, 0.0, 1.0, 0.0, 0.0, 1.0] } else { [0.0, 1.0, 1.0, 0.0, 0.0, -1.0] };
    let mut looks = Vec::new();
    for ((&state, key), sprites) in states.iter().zip(&keys).zip(sprites) {
        let mut l = Look::default();
        let id = names.of(state).map_or("", |b| b.id.as_str());
        let fluid = match id {
            "minecraft:water" => fluids.first(),
            "minecraft:lava" => fluids.get(1),
            _ => None,
        };
        if let Some(Some(f)) = fluid {
            let (t, c) = (texture(*f), if id.ends_with("water") { [0.25, 0.46, 0.9] } else { [1.0; 3] });
            l.faces.extend((0..6).map(|side| Face { side, plane: SIDES[side].3, rect: WHOLE, uv: upright(side), texture: t, tint: c }));
        } else if let Some(s) = sprites {
            for (side, f) in s.sides.iter().enumerate().flat_map(|(i, l)| l.iter().map(move |f| (i, f))) {
                let c = if f.tint_index < 0 { [1.0; 3] } else { tint(host.block_tint_color(*key, f.tint_index, here)) };
                let deep = f64::from(f.inset);
                l.faces.push(Face { side, plane: if SIDES[side].3 > 0.5 { 1.0 - deep } else { deep }, rect: f.rect, uv: f.uv, texture: texture(f.sprite), tint: c });
            }
            if let (true, Some(p)) = (l.faces.is_empty(), s.particle) {
                let t = texture(p);
                if names.is(state, is::SOLID | is::DATA) {
                    // Drawn by the game itself (chests, beds): its outline with the particle's picture.
                    l.guess = true;
                    for b in host.tags_outline(*key) {
                        for side in 0..6 {
                            let (axis, u, v, out, _) = SIDES[side];
                            let plane = if out > 0.5 { b[axis + 3] } else { b[axis] };
                            l.faces.push(Face { side, plane, rect: [b[u], b[v], b[u + 3], b[v + 3]].map(|v| v as f32), uv: upright(side), texture: t, tint: [1.0; 3] });
                        }
                    }
                } else {
                    let c = host.block_tint_color(*key, 0, here);
                    l.cross = Some((t, tint(c)));
                }
            }
        }
        // Water stands in it, a little lower than a whole block.
        if names.get(state, "waterlogged") == Some("true") && let Some(Some(f)) = fluids.first() {
            let t = texture(*f);
            const TOP: f32 = 0.875;
            l.faces.extend((0..6).map(|side| Face { side, plane: if side == 1 { f64::from(TOP) } else { SIDES[side].3 }, rect: if side < 2 { WHOLE } else { [0.0, 0.0, 1.0, TOP] }, uv: upright(side), texture: t, tint: [0.25, 0.46, 0.9] }));
        }
        l.clear = names.is(state, is::FLUID) || ["glass", "ice"].iter().any(|n| id.ends_with(n));
        l.solid = names.is(state, is::OPAQUE);
        looks.push(l);
    }
    let pixels = host.sprite_pixels(&wanted).unwrap_or_default();
    let textures = pixels.into_iter().map(|p| p.unwrap_or_default()).map(Texture::new).collect();
    (looks, textures)
}
/// The outline boxes of a state, empty for none.
trait Outline {
    fn tags_outline(&self, state: mod_api::BlockState) -> Vec<[f64; 6]>;
}
impl Outline for dyn mod_api::ClientHost + '_ {
    fn tags_outline(&self, state: mod_api::BlockState) -> Vec<[f64; 6]> {
        self.state_outline(state).unwrap_or_default()
    }
}

/// The mean colour of each state as r * 65536 + g * 256 + b, from the textures it shows.
pub fn colors(cx: &mut Cx<'_>, states: &[u32]) -> Vec<Option<u32>> {
    let (looks, textures) = looks(cx, states);
    let mean = |t: usize, tint: [f32; 3]| {
        let mut sum = [0f32; 4];
        for p in textures.get(t).map_or(&[][..], Texture::rgba).chunks_exact(4) {
            let a = f32::from(p[3]);
            (0..3).for_each(|i| sum[i] += f32::from(p[i]) * tint[i] * a);
            sum[3] += a;
        }
        sum
    };
    looks
        .iter()
        .map(|l| {
            let parts = l.faces.iter().map(|f| (f.texture, f.tint)).chain(l.cross);
            let all = parts.map(|(t, c)| mean(t, c)).fold([0f32; 4], |a, b| std::array::from_fn(|i| a[i] + b[i]));
            (all[3] > 0.0).then(|| (0..3).fold(0, |c, i| c << 8 | (all[i] / all[3]).round().clamp(0.0, 255.0) as u32))
        })
        .collect()
}

/// Edge of a [`tiles`] picture.
pub const TILE: usize = 8;
/// A small picture of each state's side, row by row from the top: what a wall of it looks like.
/// Kept, and grey where the game has none.
pub fn tiles(cx: &mut Cx<'_>, states: &[u32]) -> Vec<Arc<[[u8; 3]; TILE * TILE]>> {
    type Kept = HashMap<u32, Arc<[[u8; 3]; TILE * TILE]>>;
    static KEPT: std::sync::Mutex<Option<Kept>> = std::sync::Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = kept.get_or_insert_default();
    let new: Vec<u32> = states.iter().copied().filter(|s| !kept.contains_key(s)).collect();
    if !new.is_empty() {
        // Tests have no game with textures.
        let (looks, textures) = if cfg!(test) { Default::default() } else { looks(cx, &new) };
        for (i, state) in new.iter().enumerate() {
            // Any side, before the top and the bottom.
            let face = looks.get(i).and_then(|l| l.faces.iter().min_by_key(|f| (SIDES[f.side].0 == 1, f.side)).map(|f| (f.texture, f.tint)).or(l.cross));
            let texture = face.and_then(|(t, c)| Some((textures.get(t).filter(|t| !t.levels.is_empty())?, c)));
            let name = cx.states.text(*state);
            // Told apart by their names.
            let plain = 70 + (name.bytes().fold(7u32, |h, c| (h ^ u32::from(c)).wrapping_mul(0x0100_0193)) >> 9 & 127) as u8;
            kept.insert(*state, Arc::new(std::array::from_fn(|i| {
                let Some((t, tint)) = texture else { return [plain; 3] };
                let (edge, rgba) = &t.levels[0];
                let (x, y) = (i % TILE * edge / TILE, i / TILE * edge / TILE);
                let n = (edge / TILE).max(1);
                let mut sum = [0f32; 4];
                for (dx, dy) in (0..n * n).map(|k| (k % n, k / n)) {
                    let p = &rgba[((y + dy).min(edge - 1) * edge + (x + dx).min(edge - 1)) * 4..][..4];
                    (0..3).for_each(|c| sum[c] += f32::from(p[c]) * f32::from(p[3]) * tint[c]);
                    sum[3] += f32::from(p[3]);
                }
                std::array::from_fn(|c| if sum[3] > 0.0 { (sum[c] / sum[3]).round() as u8 } else { 40 })
            })));
        }
    }
    states.iter().map(|s| kept[s].clone()).collect()
}

/// Small pictures of blocks as they stand in the world with their properties. Asked for by the
/// tiles of the panels, made once a frame by [`make`], kept by state and size.
#[derive(Default)]
struct Small {
    wanted: Vec<(u32, usize)>,
    /// None: only the game itself can draw it (chests, beds).
    kept: HashMap<(u32, usize), Option<egui::TextureHandle>>,
    /// The last size of a state, shown until the right one is there.
    sizes: HashMap<u32, usize>,
    coming: Vec<Receiver<Vec<(u32, usize, Vec<u8>)>>>,
}
/// So many pictures are kept, and made at once.
const KEPT: usize = 1500;
const AT_ONCE: usize = 48;
static SMALL: std::sync::Mutex<Option<Small>> = std::sync::Mutex::new(None);
fn small<R>(f: impl FnOnce(&mut Small) -> R) -> R {
    f(SMALL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}
/// Paints the block as it is, waterlogged, turned or open; false when there is no picture (yet).
pub fn real(ui: &egui::Ui, state: u32, rect: egui::Rect) -> bool {
    let pixels = (rect.width() * ui.ctx().pixels_per_point()).round().max(1.0) as usize;
    let picture = small(|s| {
        let old = s.sizes.get(&state).copied();
        match s.kept.get(&(state, pixels)) {
            Some(p) => p.clone(),
            None => {
                if !s.wanted.contains(&(state, pixels)) {
                    s.wanted.push((state, pixels));
                }
                old.and_then(|n| s.kept.get(&(state, n)).cloned().flatten())
            }
        }
    });
    let Some(p) = picture else { return false };
    egui::Image::new((p.id(), rect.size())).paint_at(ui, rect);
    true
}
/// Once a frame: works out the pictures that were asked for, on a thread of their own.
pub fn make(cx: &mut Cx<'_>, ctx: &egui::Context) {
    let new = small(|s| {
        let mut done = Vec::new();
        s.coming.retain(|r| match r.try_recv() {
            Ok(all) => {
                done.extend(all);
                false
            }
            Err(e) => e == TryRecvError::Empty,
        });
        for (state, n, rgba) in done {
            let image = egui::ColorImage::from_rgba_unmultiplied([n, n], &rgba);
            s.kept.insert((state, n), Some(ctx.load_texture("buildedit block", image, egui::TextureOptions::LINEAR)));
            s.sizes.insert(state, n);
        }
        if s.kept.len() > KEPT {
            (s.kept, s.sizes) = Default::default();
        }
        if s.coming.is_empty() { s.wanted.drain(..s.wanted.len().min(AT_ONCE)).collect() } else { Vec::new() }
    });
    if new.is_empty() {
        return;
    }
    let states: Vec<u32> = new.iter().map(|w| w.0).collect();
    let (looks, textures) = looks(cx, &states);
    let textures = Arc::new(textures);
    let mut models = Vec::new();
    for ((state, n), look) in new.into_iter().zip(looks) {
        if look.guess || (look.faces.is_empty() && look.cross.is_none()) {
            small(|s| s.kept.insert((state, n), None));
            continue;
        }
        let mut cells = Box::new([0u16; 4096]);
        cells[index_in([0; 3])] = 1;
        let cells = Cells { ends: [[0; 3], [1; 3]], sections: HashMap::from([(section_of([0; 3]), cells)]), states: vec![state] };
        models.push((state, n, Model { cells, looks: vec![look], textures: textures.clone() }));
    }
    let (send, receive) = channel();
    std::thread::spawn(move || _ = send.send(models.into_iter().map(|(state, n, m)| (state, n, m.render(Turning::FIRST, [n, n], RAYS[1]))).collect()));
    small(|s| s.coming.push(receive));
}
/// The blocks of another world may have other numbers.
pub fn forget() {
    small(|s| *s = Small::default());
}

/// Small pictures that lie among each other in a preview, told apart more easily: those of a like
/// brightness are moved away from each other, and their own grain is made weaker.
pub fn apart(all: &mut [[[u8; 3]; TILE * TILE]]) {
    let mean = |t: &[[u8; 3]; TILE * TILE]| -> f32 { t.iter().flatten().map(|v| f32::from(*v)).sum::<f32>() / (TILE * TILE * 3) as f32 };
    let means: Vec<f32> = all.iter().map(mean).collect();
    let (low, high) = means.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    if high - low < 1.0 {
        return;
    }
    let (middle, more) = ((low + high) / 2.0, (70.0 / (high - low)).clamp(1.0, 4.0) - 1.0);
    for (t, m) in all.iter_mut().zip(means) {
        let by = (m - middle) * more;
        t.iter_mut().flatten().for_each(|v| *v = (f32::from(*v) * 0.6 + m * 0.4 * if more > 0.0 { 1.0 } else { f32::from(*v) / m.max(1.0) } + by).clamp(0.0, 255.0) as u8);
    }
}

/// Rays to a pixel's side: while it is turned, and at rest.
const RAYS: [usize; 2] = [1, 3];
/// A clip's picture in a window, turned by dragging and made larger by the wheel. Each picture is
/// worked out on threads of its own, a quick one first.
pub struct Turning {
    of: Option<Arc<Clip>>,
    making: Option<Making>,
    model: Option<Arc<Model>>,
    pub view: View,
    /// The view of a new clip and after a double click.
    first: View,
    next: Option<(Receiver<Vec<u8>>, Taken)>,
    shown: Option<(egui::TextureHandle, Taken)>,
}
/// What a picture was made for: the view, its pixels, the rays.
type Taken = (View, [usize; 2], usize);
impl Default for Turning {
    fn default() -> Self {
        Self { of: None, making: None, model: None, view: Self::FIRST, first: Self::FIRST, next: None, shown: None }
    }
}
impl From<View> for Turning {
    fn from(first: View) -> Self {
        Self { view: first, first, ..Self::default() }
    }
}
impl Turning {
    pub const FIRST: View = View { yaw: 135.0, pitch: 30.0, zoom: 1.0 };
    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>, clip: &Arc<Clip>, size: egui::Vec2) -> egui::Response {
        self.of(cx, clip);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        if r.dragged_by(egui::PointerButton::Primary) {
            let by = r.drag_delta();
            self.view.yaw = (self.view.yaw + f64::from(by.x) * 0.6).rem_euclid(360.0);
            self.view.pitch = (self.view.pitch + f64::from(by.y) * 0.6).clamp(-90.0, 90.0);
        }
        if r.double_clicked() {
            self.view = self.first;
        }
        if r.hovered() {
            // With Ctrl or by a pinch: scrolling alone is for the panel.
            self.view.zoom = (self.view.zoom * f64::from(ui.input(|i| i.zoom_delta()))).clamp(1.0, 12.0);
        }
        self.paint(ui, rect, r.dragged());
        r
    }
    /// Shows this clip from now on.
    pub fn of(&mut self, cx: &mut Cx<'_>, clip: &Arc<Clip>) {
        if self.of.as_ref().is_none_or(|o| !Arc::ptr_eq(o, clip)) {
            // The old picture stays until the new one is there.
            let shown = self.shown.take().map(|(t, of)| (t, (of.0, of.1, 0)));
            *self = Self { of: Some(clip.clone()), making: Some(Making::new(clip.clone(), cx.states.clone())), view: View { zoom: self.first.zoom, ..self.view }, first: self.first, shown, ..Default::default() };
        }
        if let Some(m) = self.making.as_ref().and_then(|m| m.done(cx)) {
            (self.model, self.making) = (Some(m), None);
        }
    }
    /// Paints the picture as it is, and asks for a finer one.
    pub fn paint(&mut self, ui: &egui::Ui, rect: egui::Rect, dragged: bool) {
        // A pixel of the picture for each of the screen's.
        let scale = ui.ctx().pixels_per_point();
        let rect = egui::Rect::from_min_size((rect.min * scale).round() / scale, rect.size());
        let pixels = [rect.width(), rect.height()].map(|v| (v * scale).round().max(1.0) as usize);
        match self.next.as_ref().map(|n| n.0.try_recv()) {
            Some(Ok(rgba)) => if let Some((_, taken)) = self.next.take() {
                let image = egui::ColorImage::from_rgba_unmultiplied(taken.1, &rgba);
                match &mut self.shown {
                    Some((t, of)) => {
                        t.set(image, egui::TextureOptions::LINEAR);
                        *of = taken;
                    }
                    s => *s = Some((ui.ctx().load_texture("buildedit clip", image, egui::TextureOptions::LINEAR), taken)),
                }
            },
            Some(Err(TryRecvError::Disconnected)) => self.next = None,
            _ => {}
        }
        if let (Some(model), None) = (&self.model, &self.next) {
            let had = self.shown.as_ref().map(|s| s.1);
            let still = had.is_some_and(|h| h.0 == self.view && h.1 == pixels && h.2 > 0) && !dragged;
            let want = (self.view, pixels, RAYS[usize::from(still)]);
            if had != Some(want) && !(dragged && had.is_some_and(|h| h.0 == self.view && h.2 > 0)) {
                let (send, receive) = channel();
                let model = model.clone();
                std::thread::spawn(move || _ = send.send(model.render(want.0, want.1, want.2)));
                self.next = Some((receive, want));
            }
        }
        if let Some((t, _)) = self.shown.as_ref() {
            egui::Image::new((t.id(), rect.size())).paint_at(ui, rect);
        }
    }
    /// The picture as it is now, for a file.
    pub fn model(&self) -> Option<Arc<Model>> {
        self.model.clone()
    }
}

/// The average colour of each state's top and sides, 0 to 1; None for what is not a whole,
/// opaque block.
pub fn averages(cx: &mut Cx<'_>, states: &[u32]) -> Vec<Option<[f32; 3]>> {
    let (looks, textures) = looks(cx, states);
    let mean: Vec<Option<[f32; 3]>> = textures.iter().map(|t| {
        let (mut sum, mut n) = ([0f64; 3], 0u64);
        for p in t.rgba().as_chunks::<4>().0 {
            if p[3] < 250 {
                return None;
            }
            (0..3).for_each(|i| sum[i] += f64::from(p[i]));
            n += 1;
        }
        (n > 0).then(|| sum.map(|s| (s / n as f64 / 255.0) as f32))
    }).collect();
    looks.iter().map(|l| {
        let parts: Vec<[f32; 3]> = l.faces.iter().filter(|f| f.side != 0 && f.rect == [0.0, 0.0, 1.0, 1.0]).map(|f| mean[f.texture].map(|m| std::array::from_fn(|i| m[i] * f.tint[i]))).collect::<Option<_>>()?;
        (parts.len() >= 5).then(|| std::array::from_fn(|i| parts.iter().map(|p| p[i]).sum::<f32>() / parts.len() as f32))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cube(size: [i32; 3], blocks: &[[i32; 3]], rgba: Vec<u8>, clear: bool) -> Model {
        let faces = (0..6).map(|side| Face { side, plane: SIDES[side].3, rect: [0.0, 0.0, 1.0, 1.0], uv: [0.0, 0.0, 1.0, 0.0, 0.0, 1.0], texture: 0, tint: [1.0; 3] }).collect();
        let mut sections: HashMap<S, Box<[u16; 4096]>> = HashMap::new();
        blocks.iter().for_each(|p| sections.entry(section_of(*p)).or_insert_with(|| Box::new([0; 4096]))[index_in(*p)] = 1);
        Model { cells: Cells { ends: [[0; 3], size], sections, states: vec![1] }, looks: vec![Look { faces, clear, solid: !clear, ..Look::default() }], textures: Arc::new(vec![Texture::new(rgba)]) }
    }
    const FRONT: View = View { yaw: 0.0, pitch: 0.0, zoom: 1.0 };
    #[test]
    fn a_block_is_seen_from_its_side() {
        let m = cube([21, 3, 1], &[[20, 1, 0]], vec![255, 0, 0, 255], false);
        // The camera in front of it, looking along +z: the north side, at the left since west is right.
        for rays in RAYS {
            let p = m.render(FRONT, [41, 41], rays);
            let row = &p[20 * 41 * 4..21 * 41 * 4];
            let on: Vec<usize> = (0..41).filter(|x| row[x * 4 + 3] == 255).collect();
            assert!(!on.is_empty() && on.iter().all(|x| *x < 5), "{on:?}");
            assert_eq!(&row[on[0] * 4..on[0] * 4 + 4], &[204, 0, 0, 255]);
        }
    }
    #[test]
    fn small_blocks_are_their_mean_colour_and_glass_is_seen_through_once() {
        let all: Vec<[i32; 3]> = (0..64 * 64).map(|i| [i % 64, i / 64, 0]).collect();
        let check: Vec<u8> = (0..256).flat_map(|i| if (i / 16 + i) % 2 == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 255] }).collect();
        let p = cube([64, 64, 1], &all, check, false).render(FRONT, [32, 32], 3);
        assert!((p[(16 * 32 + 16) * 4]).abs_diff(102) < 6, "{}", p[(16 * 32 + 16) * 4]);
        let deep: Vec<[i32; 3]> = (0..8).map(|z| [0, 0, z]).collect();
        let p = cube([1, 1, 8], &deep, vec![255, 255, 255, 100], true).render(FRONT, [9, 9], 1);
        assert_eq!(p[(4 * 9 + 4) * 4 + 3], 100);
    }
}
