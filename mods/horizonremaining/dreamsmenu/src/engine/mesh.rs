// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Turns a scene's blocks and boxes into quads, lit as `ModelBlockRenderer` lights blocks:
//! block light spread from the lamps, ambient occlusion and the faces' own shade.
use super::{fnr_dreams_fx::{Layer, Vertex}, fnr_dreams_layout::{Box3, Layout}};
use std::collections::{HashMap, VecDeque};

/// Down, up, north, south, west, east.
pub const DIRS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const SHADE: [f32; 6] = [0.5, 1.0, 0.8, 0.8, 0.6, 0.6];
type Pos = [i32; 3];

#[derive(Clone, Copy)]
pub struct Facts {
    pub emission: u8,
    /// Light passes nothing but through the block's own faces: `getLightDampening` 15.
    pub blocks_light: bool,
    pub solid: bool,
    pub permeable: bool,
    /// Its collision shape is a full block.
    pub full: bool,
    pub shade: f32,
}
const AIR: Facts = Facts { emission: 0, blocks_light: false, solid: false, permeable: true, full: false, shade: 1.0 };

#[derive(Clone)]
pub struct Quad {
    pub pos: [[f32; 3]; 4],
    /// Places in the atlas.
    pub uv: [[f32; 2]; 4],
    pub facing: usize,
    pub cull: Option<usize>,
    /// Whether the face is darkened by where it points.
    pub shade: Option<usize>,
    pub emission: u8,
    pub tint: [f32; 3],
    pub layer: Layer,
    pub occlusion: bool,
}

/// A texture's rectangle in the atlas and the colour over it.
#[derive(Clone, Copy)]
pub struct Sprite {
    pub uv: [f32; 4],
    pub tint: [f32; 3],
}

/// What the mesher asks about the scene's palette.
pub trait Blocks {
    fn facts(&self, state: usize) -> Facts;
    fn quads(&self, state: usize, pos: Pos, out: &mut Vec<Quad>);
    /// Whether `state`'s face toward `dir` shows beside `neighbor`.
    fn shows(&mut self, state: usize, neighbor: usize, dir: usize) -> bool;
    /// The texture a box made of this block wears on a side.
    fn side(&self, block: &str, dir: usize) -> Option<Sprite>;
    fn present(&self, color: &str, top: bool) -> Option<Sprite>;
}

struct World {
    blocks: HashMap<Pos, usize>,
    facts: Vec<Facts>,
    light: HashMap<Pos, u8>,
}

fn step(p: Pos, d: usize) -> Pos {
    std::array::from_fn(|i| p[i] + DIRS[d][i])
}

impl World {
    fn new(room: &Layout, blocks: &impl Blocks) -> Self {
        let facts: Vec<_> = (0..room.palette.len()).map(|s| blocks.facts(s)).collect();
        let blocks: HashMap<Pos, usize> =
            room.blocks.as_chunks::<4>().0.iter().map(|b| ([b[0], b[1], b[2]], b[3] as usize)).collect();
        let mut world = Self { blocks, facts, light: HashMap::new() };
        let mut queue = VecDeque::new();
        for (&pos, &state) in &world.blocks {
            let emission = world.facts[state].emission;
            if emission > 0 {
                world.light.insert(pos, emission);
                queue.push_back(pos);
            }
        }
        while let Some(pos) = queue.pop_front() {
            let level = world.light[&pos];
            for d in 0..6 {
                let next = step(pos, d);
                let spread = level.saturating_sub(if world.at(next).blocks_light { 15 } else { 1 });
                if spread > world.level(next) {
                    world.light.insert(next, spread);
                    queue.push_back(next);
                }
            }
        }
        world
    }
    fn at(&self, p: Pos) -> Facts {
        self.blocks.get(&p).map_or(AIR, |&s| self.facts[s])
    }
    fn level(&self, p: Pos) -> u8 {
        self.light.get(&p).copied().unwrap_or(0)
    }
    /// Light from 0 to 240; a lamp counts as lit by itself.
    fn seen(&self, p: Pos) -> u32 {
        u32::from(self.level(p).max(self.at(p).emission)) << 4
    }

    /// Each vertex's brightness and light.
    fn lit(&self, pos: Pos, own: Facts, quad: &Quad) -> [(f32, u32); 4] {
        let (d, axis) = (quad.facing, quad.facing_axis());
        let edge = if DIRS[d][axis] > 0 { 1.0 } else { 0.0 };
        let level = quad.pos.iter().all(|v| v[axis] == quad.pos[0][axis]);
        let at_edge = quad.pos.iter().all(|v| (v[axis] - edge).abs() < 1.0e-4);
        // The quad lies on the block's side, so what is in front of it lights it.
        let flush = level && (at_edge || own.full);
        if !quad.occlusion {
            let from = if quad.cull.is_some() || flush { step(pos, quad.cull.unwrap_or(d)) } else { pos };
            return [(1.0, self.seen(from)); 4];
        }
        let front = step(pos, d);
        let base = if flush { front } else { pos };
        let center_light = if flush || !self.at(front).solid { self.seen(front) } else { self.seen(pos) };
        let center_shade = self.at(base).shade;
        let [u, v] = [[0, 2], [0, 1], [1, 2]][[1, 2, 0].iter().position(|&a| a == axis).expect("an axis")];
        let aside = |p: Pos, along: usize, by: i32| {
            let mut p = p;
            p[along] += by;
            p
        };
        // The four corners of the block's side, by u and v.
        let corner = |su: i32, sv: i32| {
            let (a, b) = (aside(base, u, su), aside(base, v, sv));
            let open = |p: Pos| self.at(step(p, d)).permeable;
            let across = if open(a) || open(b) { aside(a, v, sv) } else { a };
            let shade = (self.at(a).shade + self.at(b).shade + self.at(across).shade + center_shade) * 0.25;
            // Dark neighbours take the middle's light rather than drag it down.
            let light = |p: Pos| match self.seen(p) {
                0 if center_light >> 4 > 2 => center_light,
                l => l,
            };
            (shade, ((light(a) + light(b) + light(across) + center_light) >> 2) as f32)
        };
        let corners = [corner(-1, -1), corner(1, -1), corner(-1, 1), corner(1, 1)];
        quad.pos.map(|p| {
            let (a, b) = (p[u].clamp(0.0, 1.0), p[v].clamp(0.0, 1.0));
            let w = [(1.0 - a) * (1.0 - b), a * (1.0 - b), (1.0 - a) * b, a * b];
            let mix = |f: fn(&(f32, f32)) -> f32| corners.iter().zip(w).map(|(c, w)| f(c) * w).sum::<f32>();
            (mix(|c| c.0).clamp(0.0, 1.0), mix(|c| c.1) as u32)
        })
    }
}

impl Quad {
    fn facing_axis(&self) -> usize {
        match self.facing {
            0 | 1 => 1,
            2 | 3 => 2,
            _ => 0,
        }
    }
}

pub struct Meshes {
    pub solid: Vec<Vertex>,
    pub cutout: Vec<Vertex>,
    pub translucent: Vec<Vertex>,
    /// The light blocks give each place, up to 15.
    pub light: HashMap<Pos, u8>,
}

fn vertex(pos: [f32; 3], rgb: [f32; 3], uv: [f32; 2], light: u32, sky: u32, normal: usize) -> Vertex {
    let [r, g, b] = rgb.map(|c| (c * 255.0).clamp(0.0, 255.0) as u8);
    let [x, y, z] = DIRS[normal].map(|n| (n * 127) as i8);
    Vertex { pos, color: [r, g, b, 255], uv, light: [light as i16, sky as i16], normal: [x, y, z, 0] }
}

pub fn build(room: &Layout, blocks: &mut impl Blocks) -> Meshes {
    let world = World::new(room, blocks);
    let mut out = Meshes { solid: Vec::new(), cutout: Vec::new(), translucent: Vec::new(), light: HashMap::new() };
    let mut quads = Vec::new();
    // In the layout's own order, so a scene always comes out the same.
    for block in room.blocks.as_chunks::<4>().0 {
        let (pos, state) = ([block[0], block[1], block[2]], block[3] as usize);
        quads.clear();
        blocks.quads(state, pos, &mut quads);
        for quad in &quads {
            if let Some(dir) = quad.cull
                && let Some(&neighbor) = world.blocks.get(&step(pos, dir))
                && !blocks.shows(state, neighbor, dir)
            {
                continue;
            }
            let lit = world.lit(pos, world.facts[state], quad);
            let shade = quad.shade.map_or(1.0, |d| SHADE[d]);
            let to = match quad.layer {
                Layer::Solid => &mut out.solid,
                Layer::Cutout => &mut out.cutout,
                Layer::Translucent => &mut out.translucent,
            };
            for i in 0..4 {
                let p = std::array::from_fn(|a| quad.pos[i][a] + pos[a] as f32);
                let light = lit[i].1.max(u32::from(quad.emission) << 4);
                let rgb = quad.tint.map(|c| c * shade * lit[i].0);
                to.push(vertex(p, rgb, quad.uv[i], light, u32::from(quad.emission) << 4, quad.facing));
            }
        }
    }
    for part in &room.boxes {
        emit_box(part, &world, blocks, &mut out.solid);
    }
    out.light = world.light;
    out
}

fn emit_box(part: &Box3, world: &World, blocks: &impl Blocks, out: &mut Vec<Vertex>) {
    let min = [part.x0, part.y0, part.z0];
    let max = [part.x1, part.y1, part.z1];
    for d in 0..6 {
        let sprite = match (&part.present, &part.texture) {
            (Some(color), _) => blocks.present(color, d == 1),
            (_, Some(block)) => blocks.side(block, d),
            _ => None,
        };
        let Some(sprite) = sprite else { continue };
        let (light, sky) = if part.emissive {
            (240, 240)
        } else {
            let at = std::array::from_fn(|i| {
                let half = (max[i] - min[i]) / 2.0 + 0.05;
                ((min[i] + max[i]) / 2.0 + DIRS[d][i] as f32 * half).floor() as i32
            });
            (u32::from(world.level(at)) << 4, 0)
        };
        let shade = if part.emissive { 1.0 } else { SHADE[d] };
        let rgb = sprite.tint.map(|c| c * shade);
        let axis = DIRS[d].iter().position(|n| *n != 0).expect("a direction");
        let fixed = if DIRS[d][axis] > 0 { max[axis] } else { min[axis] };
        // A present's texture spans its whole side; a block's repeats every block.
        let cuts = |a: usize| {
            let mut cuts = vec![min[a]];
            while part.present.is_none() && (cuts[cuts.len() - 1] + 1.0e-4).floor() + 1.0 < max[a] - 1.0e-4 {
                cuts.push((cuts[cuts.len() - 1] + 1.0e-4).floor() + 1.0);
            }
            cuts.push(max[a]);
            cuts
        };
        let [a, c] = [[1, 2], [0, 2], [0, 1]][axis];
        let (along_a, along_c) = (cuts(a), cuts(c));
        for sa in along_a.windows(2) {
            for sc in along_c.windows(2) {
                let (mut lo, mut hi) = ([fixed; 3], [fixed; 3]);
                (lo[a], hi[a], lo[c], hi[c]) = (sa[0], sa[1], sc[0], sc[1]);
                let local = |p: [f32; 3]| -> [f32; 3] {
                    std::array::from_fn(|i| {
                        if part.present.is_some() {
                            (p[i] - min[i]) / (max[i] - min[i])
                        } else {
                            p[i] - (lo[i] + 1.0e-4).floor()
                        }
                    })
                };
                out.extend(corners(d, lo, hi).map(|p| {
                    let [x, y, z] = local(p);
                    let [s, t] = match d {
                        0 => [x, 1.0 - z],
                        1 => [x, z],
                        2 => [1.0 - x, 1.0 - y],
                        3 => [x, 1.0 - y],
                        4 => [z, 1.0 - y],
                        _ => [1.0 - z, 1.0 - y],
                    };
                    let [u0, v0, u1, v1] = sprite.uv;
                    vertex(p, rgb, [u0 + (u1 - u0) * s, v0 + (v1 - v0) * t], light, sky, d)
                }));
            }
        }
    }
}

/// A box side's corners from its upper left, going round to the left.
pub fn corners(d: usize, [x0, y0, z0]: [f32; 3], [x1, y1, z1]: [f32; 3]) -> [[f32; 3]; 4] {
    match d {
        0 => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
        1 => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        2 => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
        3 => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
        4 => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
        _ => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
    }
}
