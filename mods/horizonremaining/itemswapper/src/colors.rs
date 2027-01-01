//! `ColorUtil` and `BlockTextureManager`: each full block's main colour, from its particle sprite.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::{BlockKey, ClientHost, HostBlockStates, ItemKey};

/// `UnpackedColor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    a: i32,
    r: i32,
    g: i32,
    b: i32,
}

impl Color {
    /// The record's `hashCode`, which orders the Java's `HashMap`.
    fn hash(self) -> u32 {
        [self.r, self.g, self.b].iter().fold(self.a as u32, |h, c| h.wrapping_mul(31).wrapping_add(*c as u32))
    }
}

/// `TexturePage`: a page of its own each time, as the Java's record compares its array by identity.
#[derive(Debug)]
pub struct Palette {
    pub color: Color,
    pub base: Color,
}

impl PartialEq for Palette {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

fn distance(one: Color, two: Color) -> f64 {
    if one.a == 0 && two.a == 0 {
        return 0.0;
    }
    let square = |a: i32, b: i32| f64::from(b - a) * f64::from(b - a);
    let normal = f64::from((255.0_f64 * 255.0 * 3.0).sqrt() as f32);
    (square(one.r, two.r) + square(one.g, two.g) + square(one.b, two.b)).sqrt() / normal
}

/// `primaryColorDetection`: the average of the largest group of near colours, RGBA8 pixels.
fn primary(pixels: &[u8]) -> Option<Color> {
    struct Group {
        key: Color,
        size: i32,
        sum: [i64; 4],
    }
    // In the order the Java's `HashMap` walks them: by bucket, then by insertion.
    let mut groups: Vec<Group> = Vec::new();
    for p in pixels.chunks_exact(4) {
        let c = Color { r: p[0].into(), g: p[1].into(), b: p[2].into(), a: p[3].into() };
        match groups.iter().position(|g| distance(c, g.key) < f64::from(0.3_f32)) {
            Some(i) => {
                let group = &mut groups[i];
                group.size += 1;
                for (sum, part) in group.sum.iter_mut().zip([c.a, c.r, c.g, c.b]) {
                    *sum += i64::from(part);
                }
            }
            None => {
                groups.push(Group { key: c, size: 1, sum: [c.a, c.r, c.g, c.b].map(i64::from) });
                let mut table = 16_u32;
                while groups.len() as u32 > table / 4 * 3 {
                    table *= 2;
                }
                groups.sort_by_key(|g| (g.key.hash() ^ (g.key.hash() >> 16)) & (table - 1));
            }
        }
    }
    // The first of the largest.
    let largest = groups.iter().rev().max_by_key(|g| g.size)?;
    let [a, r, g, b] = largest.sum.map(|s| (s / i64::from(largest.size)) as i32);
    Some(Color { a, r, g, b })
}

/// `java.awt.Color.RGBtoHSB`.
fn to_hsb(c: Color) -> [f32; 3] {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let brightness = max as f32 / 255.0;
    let saturation = if max == 0 { 0.0 } else { (max - min) as f32 / max as f32 };
    let mut hue = 0.0;
    if saturation != 0.0 {
        let part = |v: i32| (max - v) as f32 / (max - min) as f32;
        let (red, green, blue) = (part(c.r), part(c.g), part(c.b));
        hue = if c.r == max {
            blue - green
        } else if c.g == max {
            2.0 + red - blue
        } else {
            4.0 + green - red
        } / 6.0;
        if hue < 0.0 {
            hue += 1.0;
        }
    }
    [hue, saturation, brightness]
}

/// `java.awt.Color.getHSBColor`.
fn from_hsb(hue: f32, s: f32, v: f32) -> Color {
    let byte = |x: f32| (x * 255.0 + 0.5) as i32;
    let [r, g, b] = if s == 0.0 {
        [v, v, v]
    } else {
        let h = (hue - hue.floor()) * 6.0;
        let f = h - h.floor();
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        match h as i32 {
            0 => [v, t, p],
            1 => [q, v, p],
            2 => [p, v, t],
            3 => [p, q, v],
            4 => [t, p, v],
            _ => [v, p, q],
        }
    };
    Color { a: 255, r: byte(r), g: byte(g), b: byte(b) }
}

/// `createTetradPalette(color).get(offset)`.
pub fn tetrad(color: Color, offset: usize) -> Color {
    let [h, s, v] = to_hsb(color);
    let dull = f64::from(s) < 0.1 || f64::from(v) < 0.2;
    let first = if dull { v } else { h };
    let second = (first + 30.0 / 360.0) % 1.0;
    let turn = [first, second, (first + 0.5) % 1.0, (second + 0.5) % 1.0][offset.min(3)];
    if dull { from_hsb(h, s, turn) } else { from_hsb(turn, s, v) }
}

/// What the engine holds of one block, by the mixin that reads it.
struct Fact {
    block: String,
    /// `canOcclude() && !hasBlockEntity()`.
    full: bool,
    /// `getCloneItemStack`.
    pick: String,
}

#[derive(Default)]
struct Known {
    states: usize,
    facts: Vec<Fact>,
    /// The colours, and the sprite version they were read at.
    colors: Option<(u64, Arc<Colors>)>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn known<R>(f: impl FnOnce(&mut Known) -> R) -> R {
    f(KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Known::default))
}

pub fn wants_facts(states: usize) -> bool {
    known(|k| k.states != states)
}

/// `(block, full, pick item)` for every block of a table of `states` states.
pub fn set_facts(states: usize, facts: Vec<(String, bool, String)>) {
    known(|k| {
        k.states = states;
        k.facts = facts.into_iter().map(|(block, full, pick)| Fact { block, full, pick }).collect();
        k.colors = None;
    });
}

/// The item pick block takes of `block`.
pub fn pick_item(host: &dyn ClientHost, block: BlockKey) -> Option<String> {
    known(|k| k.facts.iter().find(|f| host.block_key(&f.block) == Some(block)).map(|f| f.pick.clone()))
}

#[derive(Default)]
pub struct Colors {
    /// Each full block's item (air for none) and colour.
    blocks: Vec<(String, Color)>,
    /// The colour of the block an item places.
    items: HashMap<String, Color>,
}

impl Colors {
    /// `getColor` of the block `item` places.
    pub fn of_item(&self, item: &str) -> Option<Color> {
        self.items.get(item).copied()
    }

    /// `getBlocksByAverageColor`, as their items.
    pub fn nearest(&self, target: Color) -> Vec<String> {
        let mut blocks: Vec<(f64, &String)> =
            self.blocks.iter().map(|(item, color)| (distance(target, *color), item)).collect();
        blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
        blocks.into_iter().map(|(_, item)| item.clone()).collect()
    }
}

const BANNED: [&str; 12] = [
    "_slab", "_stairs", "_fence", "_gate", "_carpet", "_wall", "piston", "cake", "repeater", "comparator",
    "waxed_", "infested_",
];

fn read(host: &dyn ClientHost, full: &[String]) -> Colors {
    let mut blocks = Vec::new();
    let mut states = Vec::new();
    for name in full {
        let Some(key) = host.block_key(name) else { continue };
        let Some(range) = host.block_states().states_of(key) else { continue };
        blocks.push((name, key));
        states.push(range.first());
    }
    let particles: Vec<_> = host.block_sprites(&states).into_iter().map(|s| s.and_then(|s| s.particle)).collect();
    let wanted: Vec<_> = particles.iter().flatten().copied().collect();
    let pixels = match host.sprite_pixels(&wanted) {
        Ok(pixels) => pixels,
        Err(e) => {
            log::warn!("no block colours: {e}");
            Vec::new()
        }
    };
    let mut pixels = pixels.into_iter();
    let mut colors = Colors::default();
    for ((name, key), particle) in blocks.into_iter().zip(particles) {
        let Some(rgba) = particle.and_then(|_| pixels.next().flatten()) else { continue };
        let Some(color) = primary(&rgba) else { continue };
        let item = host.block_item(key).map(|i: ItemKey| i.id(host).to_string());
        if let Some(item) = &item {
            // The block named like the item is the one its `BlockItem` places.
            if item == name || !colors.items.contains_key(item) {
                colors.items.insert(item.clone(), color);
            }
        }
        colors.blocks.push((item.unwrap_or_else(|| crate::groups::AIR.to_owned()), color));
    }
    colors
}

/// The colour map, read on first use and again after a resource reload.
pub fn get(host: &dyn ClientHost) -> Arc<Colors> {
    let version = host.block_sprites_version();
    if let Some(found) = known(|k| k.colors.as_ref().filter(|(v, _)| *v == version).map(|(_, c)| c.clone())) {
        return found;
    }
    let full: Vec<String> = known(|k| {
        k.facts
            .iter()
            .filter(|f| f.full && !BANNED.iter().any(|b| f.block.contains(b)))
            .map(|f| f.block.clone())
            .collect()
    });
    let colors = Arc::new(read(host, &full));
    // Nothing yet while the facts or the sprites are still to come.
    if !colors.blocks.is_empty() {
        known(|k| k.colors = Some((version, colors.clone())));
    }
    colors
}
