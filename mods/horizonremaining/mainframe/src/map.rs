//! Drawing a map in a window: the land from above, what's on it, and the player.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use mod_api::{Camera, ClientHost, DrawContext, GuiVertex, HostBlockStates, Identifier};

use crate::desk::{Base, MapView, Mark, Spot};
use crate::ground::{Tiles, WALL};

/// The land's picture on the player's screen. One on a monitor has a name of its own.
const TEXTURE: &str = "mainframe:ground";
/// How long a thing takes to get to its new place.
const GLIDE: Duration = Duration::from_millis(350);
/// Land drawn past the map's edges, for when it moves.
const MARGIN: i32 = 16;
/// The longest side of the land's texture.
const MAX_SIDE: i32 = 2048;
/// Half the side of a device's plate, in pixels.
const PLATE: f32 = 6.5;

/// `Mark::flags`: Lua's are in lua/mainframe/network.lua.
const ME: i32 = 1;
const CHOSEN: i32 = 2;
const OFF: i32 = 4;
const GONE: i32 = 8;
const LOW: i32 = 16;
/// Attached to a device: drawn as big as its block, and only from close.
const PART: i32 = 32;
/// Part of the GPS.
const BASE: i32 = 64;

const INK: u32 = 0xFF12_1618;
const CREAM: u32 = 0xFFF4_E9DC;
const COPPER: [u8; 3] = [0xE7, 0x9A, 0x72];
const GOLD: [u8; 3] = [0xF2, 0xC8, 0x5C];
/// How far a wireless modem is heard, up and down too.
const HEARD: i64 = 64;
/// Land nobody has seen.
const UNKNOWN: [[u8; 3]; 2] = [[0x16, 0x1B, 0x1E], [0x20, 0x28, 0x2C]];

struct Land {
    colours: Vec<u8>,
    heights: Vec<i32>,
}

/// The land a computer's map has, and its picture as last made.
#[derive(Default)]
pub struct Lands {
    all: HashMap<(String, i32, i32), Land>,
    /// Goes up with each change.
    version: u64,
    /// The game's 64 map colours, once asked for.
    palette: Vec<[u8; 3]>,
    made: Option<Made>,
    texture: Option<String>,
}

#[derive(Clone, PartialEq)]
struct Made {
    dimension: String,
    /// Its first block, and its size.
    at: [i32; 2],
    size: [i32; 2],
    reach: Vec<Spot>,
    bases: Vec<Base>,
    planned: bool,
    version: u64,
}

impl Lands {
    pub fn named(texture: String) -> Self {
        Lands { texture: Some(texture), ..Lands::default() }
    }

    fn texture(&self) -> &str {
        self.texture.as_deref().unwrap_or(TEXTURE)
    }

    pub fn receive(&mut self, tiles: Tiles) {
        for t in tiles.all {
            if t.colours.len() == 256 && t.heights.len() == 256 {
                let land = Land {
                    colours: t.colours.iter().map(|c| c.0 as u8).collect(),
                    heights: t.heights.iter().map(|h| h.0 + t.floor.0).collect(),
                };
                self.all.insert((t.dimension, t.x.0, t.z.0), land);
                self.version += 1;
            }
        }
    }

    /// Make the land's picture for `map`, if what it shows changed.
    pub fn prepare(&mut self, host: &mut dyn ClientHost, map: &MapView) {
        if self.palette.is_empty() {
            let states = host.block_states();
            self.palette = (0..64u8).map(|id| states.map_color_rgba(id << 2 | 2).map_or([0; 3], |c| soften([c[0], c[1], c[2]]))).collect();
        }
        let want = Made {
            dimension: map.dimension.clone(),
            at: [map.x.0, map.z.0].map(|v| v.div_euclid(16)),
            size: [map.width.0, map.height.0].map(|v| v * 2 / map.scale.0 + 2 * MARGIN),
            reach: map.reach.clone(),
            bases: map.bases.clone(),
            planned: map.planned.0 != 0,
            version: self.version,
        };
        // Whole steps of half a margin, not to make it again at each block.
        let step = MARGIN / 2;
        let size = want.size.map(|v| (v + step).min(MAX_SIDE));
        let want = Made { at: [0, 1].map(|i| (want.at[i] - size[i] / 2).div_euclid(step) * step), size, ..want };
        if self.made.as_ref() == Some(&want) {
            return;
        }
        let pixels = self.picture(&want);
        let [w, h] = want.size.map(|v| v as u32);
        let Ok(id) = Identifier::parse(self.texture()) else { return };
        if host.update_dynamic_texture(&id, w, h, &pixels).is_ok() || host.create_dynamic_texture(&id, w, h, &pixels).is_ok() {
            self.made = Some(want);
        }
    }

    /// A pixel for each block: lit from the north-west, darker out of reach, with a line where the reach ends.
    fn picture(&self, of: &Made) -> Vec<u8> {
        let [w, h] = of.size.map(|v| v as usize);
        // With a row and a column before the first ones, for the slopes.
        let (wide, high) = (w + 1, h + 1);
        let (mut colours, mut heights) = (vec![0u8; wide * high], vec![i32::MIN; wide * high]);
        let from = of.at.map(|v| v - 1);
        for cz in from[1].div_euclid(16)..=(from[1] + high as i32 - 1).div_euclid(16) {
            for cx in from[0].div_euclid(16)..=(from[0] + wide as i32 - 1).div_euclid(16) {
                let Some(land) = self.all.get(&(of.dimension.clone(), cx, cz)) else { continue };
                for i in 0..256 {
                    let (x, z) = (cx * 16 + i as i32 % 16 - from[0], cz * 16 + i as i32 / 16 - from[1]);
                    if x >= 0 && z >= 0 && (x as usize) < wide && (z as usize) < high {
                        let n = z as usize * wide + x as usize;
                        (colours[n], heights[n]) = (land.colours[i], land.heights[i]);
                    }
                }
            }
        }
        let within = |x: i32, z: i32| {
            of.reach.iter().any(|d| {
                let far = i64::from(x - d.x.0).pow(2) + i64::from(z - d.z.0).pow(2);
                far <= i64::from(d.reach.0).pow(2)
            })
        };
        // GPS: where one standing on the ground hears four bases. Land nobody saw counts as being at their height.
        let found = |x: i32, z: i32, height: i32| {
            let y = |b: &Base| if height == i32::MIN { 0 } else { i64::from(height + 1 - b.y.0) };
            let far = |b: &Base| i64::from(x - b.x.0).pow(2) + y(b).pow(2) + i64::from(z - b.z.0).pow(2);
            of.bases.iter().filter(|b| far(b) <= HEARD * HEARD).nth(3).is_some()
        };
        let gps = !of.bases.is_empty();
        let lit: Vec<bool> = (0..wide * high)
            .map(|n| {
                let (x, z) = (from[0] + (n % wide) as i32, from[1] + (n / wide) as i32);
                if gps { found(x, z, heights[n]) } else { within(x, z) }
            })
            .collect();
        let line = if gps { GOLD } else { COPPER };
        let mut out = Vec::with_capacity(w * h * 4);
        for z in 1..high {
            for x in 1..wide {
                let n = z * wide + x;
                let (wx, wz) = (from[0] + x as i32, from[1] + z as i32);
                let mut rgb = if heights[n] == i32::MIN || colours[n] == 0 {
                    UNKNOWN[usize::from((wx + wz).rem_euclid(6) == 0)]
                } else {
                    let near = [heights[n - 1], heights[n - wide]].map(|o| if o == i32::MIN { 0 } else { heights[n] - o });
                    self.colour(colours[n], near[0] + near[1], lit[n])
                };
                let edge = lit[n] != lit[n - 1] || lit[n] != lit[n - wide];
                if edge && (gps || !of.reach.is_empty()) && (!of.planned || (wx - wz).rem_euclid(6) < 3) {
                    rgb = [0, 1, 2].map(|i| ((u32::from(rgb[i]) * 2 + u32::from(line[i]) * 3) / 5) as u8);
                }
                out.extend([rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        out
    }

    /// `up`: how much higher it is than the blocks north and west of it.
    fn colour(&self, packed: u8, up: i32, lit: bool) -> [u8; 3] {
        let id = packed & 63;
        let base = if id == WALL { [0x30, 0x2C, 0x2C] } else { self.palette.get(usize::from(id)).copied().unwrap_or([128; 3]) };
        let deep = [1.0, 0.86, 0.72, 0.58][usize::from(packed >> 6)];
        let slope = (1.0 + up as f32 * 0.09).clamp(0.62, 1.22);
        let grey = base.iter().map(|&c| f32::from(c)).sum::<f32>() / 3.0;
        base.map(|c| {
            let c = f32::from(c) * deep * slope;
            (if lit { c } else { (c * 0.6 + grey * 0.4) * 0.45 }).clamp(0.0, 255.0) as u8
        })
    }
}

/// The game's colours are meant for paper: a little quieter they sit better among the desktop's.
fn soften(rgb: [u8; 3]) -> [u8; 3] {
    let grey = rgb.iter().map(|&c| f32::from(c)).sum::<f32>() / 3.0;
    rgb.map(|c| (f32::from(c) * 0.72 + grey * 0.2 + 12.0) as u8)
}

/// A map as last received, with where its things were before, to take them smoothly to where they are now.
#[derive(Default)]
pub struct Map {
    pub view: MapView,
    from: HashMap<i32, [f32; 2]>,
    middle: [f32; 2],
    since: Option<Instant>,
}

/// Where a map's middle is, how many pixels a block has, and its rectangle on the screen.
#[derive(Clone, Copy)]
struct Frame {
    middle: [f32; 2],
    scale: f32,
    rect: [f32; 4],
}

impl Frame {
    fn point(&self, [x, z]: [f32; 2]) -> [f32; 2] {
        let [left, top, w, h] = self.rect;
        [left + w / 2.0 + (x - self.middle[0]) * self.scale, top + h / 2.0 + (z - self.middle[1]) * self.scale]
    }
    /// The same, brought inside the map, and whether it had to be.
    fn kept(&self, at: [f32; 2]) -> ([f32; 2], bool) {
        let [x, y] = self.point(at);
        let [left, top, w, h] = self.rect;
        let edge = PLATE + 4.0;
        let kept = [x.min(left + w - edge).max(left + edge), y.min(top + h - edge).max(top + edge)];
        (kept, kept != [x, y])
    }
}

/// The middle of a mark's block.
fn place(m: &Mark) -> [f32; 2] {
    [m.x.0 as f32 + 0.5, m.z.0 as f32 + 0.5]
}

impl Map {
    pub fn set(&mut self, view: MapView) {
        let same = self.view.dimension == view.dimension;
        let now: HashMap<i32, [f32; 2]> = self.view.marks.iter().map(|m| (m.id.0, self.at(m))).collect();
        let middle = [view.x.0 as f32 / 16.0, view.z.0 as f32 / 16.0];
        self.middle = if same && view.glide.0 != 0 { self.now_at() } else { middle };
        self.from = if same { now } else { HashMap::new() };
        self.since = Some(Instant::now());
        self.view = view;
    }

    /// How much of the way things have gone, 0 to 1.
    fn gone(&self) -> f32 {
        self.since.map_or(1.0, |at| (at.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.0))
    }
    fn now_at(&self) -> [f32; 2] {
        let (to, t) = ([self.view.x.0 as f32 / 16.0, self.view.z.0 as f32 / 16.0], self.gone());
        [0, 1].map(|i| self.middle[i] + (to[i] - self.middle[i]) * t)
    }
    fn at(&self, m: &Mark) -> [f32; 2] {
        let to = place(m);
        // One that's suddenly far was carried there.
        let from = self.from.get(&m.id.0).filter(|f| (f[0] - to[0]).abs() + (f[1] - to[1]).abs() < 8.0).copied().unwrap_or(to);
        let t = self.gone();
        [0, 1].map(|i| from[i] + (to[i] - from[i]) * t)
    }

    /// Draw it with its window's inside at `corner`, only in `holes`.
    pub fn draw(&self, draw: &mut dyn DrawContext, you: Option<&Camera>, lands: &Lands, corner: [f32; 2], holes: &[[f32; 4]], mouse: Option<[f32; 2]>) {
        let v = &self.view;
        if v.dimension.is_empty() || v.width.0 <= 0 || v.height.0 <= 0 {
            return;
        }
        let rect = [corner[0] + v.left.0 as f32, corner[1] + v.top.0 as f32, v.width.0 as f32, v.height.0 as f32];
        let frame = Frame { middle: self.now_at(), scale: v.scale.0 as f32 / 2.0, rect };
        for h in holes {
            if draw.push_clip([corner[0] + h[0], corner[1] + h[1], h[2], h[3]]).is_err() {
                continue;
            }
            if draw.push_clip(rect).is_ok() {
                self.contents(draw, you, lands, frame, mouse.filter(|m| holes.iter().any(|h| crate::client::inside(*m, [corner[0] + h[0], corner[1] + h[1], h[2], h[3]]))));
                let _ = draw.pop_clip();
            }
            let _ = draw.pop_clip();
        }
    }

    fn contents(&self, draw: &mut dyn DrawContext, you: Option<&Camera>, lands: &Lands, f: Frame, mouse: Option<[f32; 2]>) {
        draw.fill(f.rect, 0xFF16_1B1E);
        if let Some(made) = lands.made.as_ref().filter(|m| m.dimension == self.view.dimension) {
            let [x, y] = f.point(made.at.map(|v| v as f32));
            let size = made.size.map(|v| v as f32);
            draw.sprite(lands.texture(), [0.0, 0.0, size[0], size[1]], [x, y, size[0] * f.scale, size[1] * f.scale], None);
        }
        let devices = || self.view.marks.iter().filter(|m| m.flags.0 & PART == 0);
        // The way each one's signal comes, as dots that travel.
        let phase = beat(900) * 8.0;
        for m in devices().filter(|m| m.flags.0 & GONE == 0) {
            let Some(via) = devices().find(|o| o.id == m.via && o.id != m.id) else { continue };
            let (a, b) = (f.point(self.at(m)), f.point(self.at(via)));
            let far = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let mut along = PLATE + phase;
            while along < (far - PLATE).min(3000.0) {
                let p = [0, 1].map(|i| a[i] + (b[i] - a[i]) * along / far);
                draw.fill([p[0] - 1.0, p[1] - 1.0, 2.0, 2.0], 0xC0F2_C85C);
                along += 8.0;
            }
        }
        if f.scale >= 8.0 {
            for m in self.view.marks.iter().filter(|m| m.flags.0 & PART != 0) {
                let ([x, y], s) = (f.point(place(m)), f.scale);
                draw.fill([x - s / 2.0, y - s / 2.0, s, s], INK);
                let s = s - 1.0;
                draw.sprite(&format!("mainframe:glyph_{}", m.kind), [0.0, 0.0, 9.0, 9.0], [x - s / 2.0, y - s / 2.0, s, s], None);
            }
        }
        // The chosen one over the others, and its name first.
        let mut order: Vec<&Mark> = devices().collect();
        order.sort_by_key(|m| (m.flags.0 & CHOSEN, m.flags.0 & ME));
        for m in &order {
            self.device(draw, m, f);
        }
        // Only the one under the pointer says its name: all of them at once are clutter.
        let under = |m: &&&Mark| {
            let [x, y] = f.kept(self.at(m)).0;
            mouse.is_some_and(|p| (p[0] - x).abs() <= PLATE + 1.0 && (p[1] - y).abs() <= PLATE + 1.0)
        };
        if let Some(m) = order.iter().rev().find(under) {
            name(draw, &m.label, f.kept(self.at(m)).0, f.rect);
        }
        if let Some(you) = you.filter(|y| y.dimension == self.view.dimension) {
            let at = f.point([you.position[0] as f32, you.position[2] as f32]);
            let yaw = you.yaw.to_radians();
            arrow(draw, at, [-yaw.sin(), yaw.cos()], 5.0, CREAM);
        }
        // North, and how much a stretch of it is.
        let [left, top, w, h] = f.rect;
        let x = left + w - 10.0;
        arrow(draw, [x, top + 8.0], [0.0, -1.0], 5.0, 0xFFE7_9A72);
        draw.text("N", [x - 2.5, top + 14.0], CREAM, true);
        let blocks = [256.0, 128.0, 64.0, 32.0, 16.0, 8.0, 4.0].into_iter().find(|b| b * f.scale <= 72.0).unwrap_or(2.0);
        let (x, y, wide) = (left + 5.0, top + h - 5.0, blocks * f.scale);
        draw.fill([x - 1.0, y - 3.0, wide + 2.0, 5.0], INK);
        draw.fill([x, y - 2.0, wide, 3.0], CREAM);
        draw.fill([x + 1.0, y - 2.0, wide - 2.0, 2.0], INK);
        draw.text(&format!("{blocks} blocks"), [x, y - 13.0], CREAM, true);
    }

    fn device(&self, draw: &mut dyn DrawContext, m: &Mark, f: Frame) {
        let at = self.at(m);
        let ([x, y], away) = f.kept(at);
        let flags = m.flags.0;
        let tone = if flags & GONE != 0 {
            [0xFF6E_2C26, 0xFF9C_463C, 0xFF45_1A16]
        } else if flags & OFF != 0 {
            [0xFF3D_454B, 0xFF66_7178, 0xFF26_2B30]
        } else if flags & ME != 0 {
            [0xFFB9_6547, 0xFFE7_9A72, 0xFF83_402A]
        } else {
            [0xFF3E_6F63, 0xFF5E_9A8A, 0xFF29_4C44]
        };
        if flags & CHOSEN != 0 {
            // Corners that breathe around it.
            let r = PLATE + 3.0 + (beat(1200) * std::f32::consts::TAU).sin().abs() * 1.5;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let (cx, cy) = (x + sx * r, y + sy * r);
                draw.fill([cx.min(cx - sx * 4.0), cy - 0.5, 4.0, 1.0], CREAM);
                draw.fill([cx - 0.5, cy.min(cy - sy * 4.0), 1.0, 4.0], CREAM);
            }
        }
        if away {
            // It's past the edge, that way.
            let to = f.point(at);
            let far = ((to[0] - x).powi(2) + (to[1] - y).powi(2)).sqrt().max(0.01);
            let way = [(to[0] - x) / far, (to[1] - y) / far];
            arrow(draw, [x + way[0] * PLATE, y + way[1] * PLATE], way, 4.0, 0xFFF2_C85C);
        } else if let Some(way) = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]].get((m.facing.0 - 1) as usize) {
            arrow(draw, [x + way[0] * (PLATE + 2.0), y + way[1] * (PLATE + 2.0)], *way, 4.0, CREAM);
        }
        if flags & BASE != 0 {
            draw.fill([x - PLATE - 1.5, y - PLATE - 1.5, 16.0, 16.0], 0xFFF2_C85C);
        }
        crate::client::panel(draw, [x - PLATE, y - PLATE, 13.0, 13.0], tone);
        let tint = (flags & (OFF | GONE) != 0).then_some(0xFFB0_B0B0);
        draw.sprite(&format!("mainframe:glyph_{}", m.kind), [0.0, 0.0, 9.0, 9.0], [x - 4.5, y - 4.5, 9.0, 9.0], tint);
        if flags & LOW != 0 && beat(1000) < 0.6 {
            draw.sprite("mainframe:glyph_fuel", [0.0, 0.0, 9.0, 9.0], [x + 2.5, y - 11.0, 9.0, 9.0], None);
        }
    }
}

/// How far into a beat of so many milliseconds the clock is, 0 to 1.
pub fn beat(ms: u128) -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    (START.get_or_init(Instant::now).elapsed().as_millis() % ms) as f32 / ms as f32
}

/// A device's name under it, or over it where there's no room.
fn name(draw: &mut dyn DrawContext, text: &str, [x, y]: [f32; 2], map: [f32; 4]) {
    if text.is_empty() {
        return;
    }
    let w = draw.text_width(text) + 3.0;
    let left = (x - w / 2.0).min(map[0] + map[2] - w).max(map[0]).round();
    let below = y + PLATE + 5.0;
    let top = if below + 10.0 > map[1] + map[3] { y - PLATE - 15.0 } else { below }.round();
    draw.fill([left, top, w, 10.0], 0xD012_1618);
    draw.text(text, [left + 2.0, top + 1.0], CREAM, false);
}

/// An arrow head with its middle at `at`, pointing along `way`.
fn arrow(draw: &mut dyn DrawContext, at: [f32; 2], way: [f32; 2], size: f32, argb: u32) {
    let corner = |along: f32, across: f32, argb| GuiVertex {
        pos: [at[0] + way[0] * along - way[1] * across, at[1] + way[1] * along + way[0] * across],
        argb,
    };
    let head = |s: f32, argb| [corner(s, 0.0, argb), corner(-s * 0.7, s * 0.8, argb), corner(-s * 0.7, -s * 0.8, argb)];
    draw.triangles(&[head(size + 1.8, INK), head(size, argb)]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::VarInt;

    fn lands() -> Lands {
        let mut lands = Lands { palette: vec![[100, 200, 50]; 64], ..Lands::default() };
        let tile = crate::ground::Tile {
            dimension: "d".into(),
            colours: vec![VarInt(1); 256],
            // A step up at x = 8.
            heights: (0..256).map(|i| VarInt(if i % 16 >= 8 { 2 } else { 0 })).collect(),
            floor: VarInt(60),
            ..Default::default()
        };
        lands.receive(Tiles { computer: VarInt(1), all: vec![tile] });
        lands
    }
    fn spot(x: i32, z: i32, reach: i32) -> Spot {
        Spot { x: VarInt(x), z: VarInt(z), reach: VarInt(reach) }
    }

    #[test]
    fn land_has_slopes_and_is_dark_out_of_reach() {
        let lands = lands();
        let made = Made { dimension: "d".into(), at: [-2, 0], size: [20, 16], reach: vec![spot(4, 8, 40)], bases: vec![], planned: false, version: 1 };
        let pixels = lands.picture(&made);
        assert_eq!(pixels.len(), 20 * 16 * 4);
        let at = |pixels: &[u8], x: i32, z: i32| pixels[((z * 20 + x + 2) * 4) as usize..][..3].to_vec();
        assert_eq!(at(&pixels, 4, 5), [100, 200, 50]);
        assert_eq!(at(&pixels, 8, 5), [118, 236, 59], "a slope to the light");
        assert!(UNKNOWN.iter().any(|u| at(&pixels, -1, 5) == u) && UNKNOWN.iter().any(|u| at(&pixels, 17, 5) == u));
        let dark = lands.picture(&Made { reach: vec![spot(0, 8, 3)], ..made });
        assert!(at(&dark, 12, 5)[1] < 90 && at(&dark, 1, 8) == [100, 200, 50]);
        assert!(at(&dark, 4, 8)[0] > 130, "a copper line where it ends");
    }

    #[test]
    fn gps_lights_the_land_that_hears_four_bases() {
        let lands = lands();
        let base = |x, y, z| Base { x: VarInt(x), y: VarInt(y), z: VarInt(z) };
        // The ground is at 60 to the west and 62 to the east: only one standing higher hears them all.
        let bases = vec![base(8, 126, 8), base(8, 126, 9), base(9, 126, 8), base(8, 125, 8)];
        let made = Made { dimension: "d".into(), at: [-2, 0], size: [20, 16], reach: vec![], bases, planned: false, version: 1 };
        let green = |made: &Made, x: i32| lands.picture(made)[((5 * 20 + x + 2) * 4 + 1) as usize];
        assert!(green(&made, 4) < 90 && green(&made, 11) > 190, "{} {}", green(&made, 4), green(&made, 11));
        let three = Made { bases: made.bases[..3].to_vec(), ..made };
        assert!(green(&three, 11) < 90, "three aren't enough");
    }

    #[test]
    fn what_is_past_the_edge_is_kept_at_it() {
        let f = Frame { middle: [0.0, 0.0], scale: 2.0, rect: [10.0, 20.0, 100.0, 60.0] };
        assert_eq!(f.point([5.0, -5.0]), [70.0, 40.0]);
        assert_eq!(f.kept([5.0, -5.0]), ([70.0, 40.0], false));
        assert_eq!(f.kept([500.0, 0.0]), ([110.0 - 10.5, 50.0], true));
    }
}
