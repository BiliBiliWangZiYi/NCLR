//! Diana's burrows: where they are, told by the particles the server puts on them, where the spade
//! points, told by the curve of those it throws, and what is drawn over the world for them. What
//! each particle means and the shape of the curve come from SBO (Apache-2.0); the code is its own.

use crate::data::plain;
use mod_api::{WorldDepth, WorldLine, WorldQuad};

pub const HUB: &str = "Hub";
/// The particles that are looked at, by their names.
pub const PARTICLES: [&str; 5] = ["enchant", "enchanted_hit", "crit", "dripping_lava", "large_smoke"];
const ENCHANT: usize = 0;
const HIT: usize = 1;
const CRIT: usize = 2;
const LAVA: usize = 3;
const SMOKE: usize = 4;
/// The spades that point to a burrow.
const SPADES: [&str; 3] = ["ANCESTRAL_SPADE", "ARCHAIC_SPADE", "DEIFIC_SPADE"];
pub fn spade(id: &str) -> bool {
    SPADES.contains(&id)
}

/// One packet of particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puff {
    /// Which of `PARTICLES`.
    pub kind: usize,
    pub at: [f64; 3],
    pub spread: [f32; 3],
    pub speed: f32,
    pub count: i32,
}
pub fn varint(bytes: &mut &[u8]) -> Option<i32> {
    let mut out = 0u32;
    for n in 0..5 {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        out |= u32::from(byte & 0x7F) << (7 * n);
        if byte & 0x80 == 0 {
            return Some(out as i32);
        }
    }
    None
}
pub fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (own, rest) = bytes.split_first_chunk::<N>()?;
    *bytes = rest;
    Some(*own)
}
impl Puff {
    /// Reads the body of a `level_particles` packet; `ids` are the numbers of `PARTICLES`.
    pub fn read(mut body: &[u8], ids: &[i32; 5]) -> Option<Self> {
        let body = &mut body;
        let id = varint(body)?;
        // None of these carries anything of its own.
        let kind = ids.iter().position(|i| *i == id)?;
        take::<2>(body)?;
        let mut at = [0.0; 3];
        for n in &mut at {
            *n = f64::from_be_bytes(take(body)?);
        }
        let mut floats = [0.0; 6];
        for n in &mut floats {
            *n = f32::from_be_bytes(take(body)?);
        }
        let [x, y, z, speed, ..] = floats;
        Some(Self { kind, at, spread: [x, y, z], speed, count: varint(body)? })
    }
    fn is(&self, kind: usize, count: i32, speed: f32, spread: [f32; 3]) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.006;
        self.kind == kind && self.count == count && near(self.speed, speed) && (0..3).all(|n| near(self.spread[n], spread[n]))
    }
    /// What it says of the block it is on: a burrow, and of which kind if it tells.
    fn burrow(&self) -> Option<Kind> {
        if self.is(ENCHANT, 5, 0.05, [0.5, 0.4, 0.5]) {
            Some(Kind::Unknown)
        } else if self.is(HIT, 4, 0.01, [0.5, 0.1, 0.5]) {
            Some(Kind::Start)
        } else if self.is(CRIT, 3, 0.01, [0.5, 0.1, 0.5]) {
            Some(Kind::Mob)
        } else if self.is(LAVA, 2, 0.01, [0.35, 0.1, 0.35]) {
            Some(Kind::Treasure)
        } else {
            None
        }
    }
    /// The block under it.
    fn block(&self) -> [i32; 3] {
        [self.at[0].floor() as i32, self.at[1].round() as i32 - 1, self.at[2].floor() as i32]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Unknown,
    /// The first of a chain, empty.
    Start,
    Mob,
    Treasure,
    /// Where the spade points: nothing was seen there yet.
    Guess,
    /// One of the rare creatures, not a burrow.
    Boss,
}
impl Kind {
    pub fn rgb(self) -> u32 {
        match self {
            Self::Mob => 0xFF_3030,
            Self::Treasure => 0xFF_C21E,
            Self::Boss => 0xFF_55FF,
            _ => 0x30_FF50,
        }
    }
    /// The key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Unknown => "hql.diana.burrow",
            Self::Start => "hql.diana.start",
            Self::Mob => "hql.diana.mob",
            Self::Treasure => "hql.diana.treasure",
            Self::Guess => "hql.diana.guess",
            Self::Boss => "hql.diana.boss",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burrow {
    pub block: [i32; 3],
    pub kind: Kind,
    /// Since when the player is beside a guess where nothing shows, 0 for not.
    near: u64,
}
impl Burrow {
    /// The mark of a rare creature that stands at `at`: the block under it.
    pub fn boss(at: [f64; 3]) -> Self {
        let [x, y, z] = at.map(|n| n.floor() as i32);
        Self { block: [x, y - 1, z], kind: Kind::Boss, near: 0 }
    }
}

/// How long a dug block is not looked at, a click counts for the message that follows it, the
/// spade throws, its particles may be apart, and a wrong guess stays, in milliseconds.
const DUG: u64 = 1000;
const CLICK: u64 = 3000;
const THROWS: u64 = 3000;
const APART: u64 = 300;
const WRONG: u64 = 3000;

pub fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|n| (a[n] - b[n]).powi(2)).sum::<f64>().sqrt()
}
fn top(block: [i32; 3]) -> [f64; 3] {
    [f64::from(block[0]) + 0.5, f64::from(block[1]) + 1.0, f64::from(block[2]) + 0.5]
}

/// The spade's throw being watched.
struct Throw {
    at: u64,
    eye: [f64; 3],
    look: [f64; 3],
    points: Vec<[f64; 3]>,
    last: u64,
    exact: bool,
}

/// A place of the Hub to warp to: its setting, whose end is the word after `/warp`, its name, where
/// one lands, how many blocks getting out costs, and whether it is used from the start. The scrolls
/// of the others are rarer. The Hub's own comes first, always there.
pub struct Warp {
    pub key: &'static str,
    pub name: &'static str,
    at: [f64; 3],
    more: f64,
    pub on: bool,
}
pub const WARPS: [Warp; 8] = [
    Warp { key: "warp_hub", name: "Hub", at: [0.5, 77.0, -0.5], more: 0.0, on: true },
    Warp { key: "warp_castle", name: "Castle", at: [-250.0, 130.0, 45.0], more: 0.0, on: true },
    Warp { key: "warp_wizard", name: "Wizard", at: [44.5, 119.0, 93.5], more: 0.0, on: true },
    Warp { key: "warp_da", name: "Dark Auction", at: [91.5, 75.0, 173.5], more: 0.0, on: true },
    Warp { key: "warp_stonks", name: "Stonks", at: [-36.5, 70.0, -81.5], more: 0.0, on: false },
    Warp { key: "warp_taylor", name: "Taylor", at: [29.5, 73.0, -41.5], more: 0.0, on: false },
    Warp { key: "warp_museum", name: "Museum", at: [29.5, 72.0, 1.5], more: 0.0, on: false },
    Warp { key: "warp_crypt", name: "Crypt", at: [-160.5, 62.0, -106.5], more: 10.0, on: false },
];
impl Warp {
    pub fn command(&self) -> String {
        self.key.replacen('_', " ", 1)
    }
}
/// Nearer than this, to the burrow or to where the warp lands, one goes on foot.
const CLOSE: f64 = 60.0;
/// How many blocks a warp must save.
const SAVES: f64 = 22.0;
/// Which of `usable` brings a player at `at` nearer to `to`, when it is worth it.
pub fn shorter(at: [f64; 3], to: [f64; 3], usable: &[bool; 8]) -> Option<usize> {
    let away = |n: &usize| far(WARPS[*n].at, to);
    let best = (0..WARPS.len()).filter(|n| usable[*n]).min_by(|a, b| away(a).total_cmp(&away(b)))?;
    let walk = far(at, to);
    (walk > away(&best) + SAVES + WARPS[best].more && walk > CLOSE && far(at, WARPS[best].at) > CLOSE).then_some(best)
}

#[derive(Default)]
pub struct Diana {
    burrows: Vec<Burrow>,
    dug: Vec<([i32; 3], u64)>,
    /// The block last clicked.
    clicked: Option<([i32; 3], u64)>,
    throw: Option<Throw>,
}
impl Diana {
    pub fn burrows(&self) -> &[Burrow] {
        &self.burrows
    }
    /// Another world, or a chain that is lost.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn click(&mut self, block: [i32; 3], now: u64) {
        self.clicked = Some((block, now));
    }
    /// The spade was used from `eye`, along `look`.
    pub fn throws(&mut self, eye: [f64; 3], look: [f64; 3], now: u64) {
        self.throw = Some(Throw { at: now, eye, look, points: Vec::new(), last: now, exact: false });
    }

    pub fn puff(&mut self, puff: &Puff, now: u64) {
        if let Some(kind) = puff.burrow() {
            return self.found(puff.block(), kind, now);
        }
        if puff.is(SMOKE, puff.count, 0.01, [0.0; 3]) {
            let block = puff.block();
            if self.burrows.iter().any(|b| b.block == block && b.kind != Kind::Guess) {
                self.remove(block, now);
            }
            return;
        }
        if puff.kind == LAVA && puff.count == 2 && (puff.speed + 0.5).abs() < 0.006 {
            self.thrown(puff.at, now);
        }
    }
    fn found(&mut self, block: [i32; 3], kind: Kind, now: u64) {
        self.dug.retain(|d| now.saturating_sub(d.1) < DUG);
        if self.dug.iter().any(|d| d.0 == block) {
            return;
        }
        if let Some(own) = self.burrows.iter_mut().find(|b| b.block == block && b.kind != Kind::Guess) {
            if kind != Kind::Unknown {
                own.kind = kind;
            }
            return;
        }
        // What the spade pointed to.
        self.burrows.retain(|b| b.kind != Kind::Guess || far(top(b.block), top(block)) > 5.0);
        self.burrows.push(Burrow { block, kind, near: 0 });
    }
    fn remove(&mut self, block: [i32; 3], now: u64) {
        self.burrows.retain(|b| b.block != block);
        self.dug.push((block, now));
    }
    fn thrown(&mut self, at: [f64; 3], now: u64) {
        let Some(throw) = self.throw.as_mut().filter(|t| now.saturating_sub(t.at) < THROWS) else { return };
        // Those of the players around are left out.
        let joins = match throw.points.last() {
            Some(last) => far(*last, at) <= 3.0 && now.saturating_sub(throw.last) <= APART,
            None => far(throw.eye, at) <= 3.0,
        };
        if !joins || throw.exact {
            return;
        }
        throw.points.push(at);
        throw.last = now;
        if throw.points.len() < 4 {
            return;
        }
        let guess = match exact(&throw.points, throw.eye, throw.look) {
            Some(block) => {
                throw.exact = true;
                Some(block)
            }
            None => rough(&throw.points),
        };
        if let Some(block) = guess {
            self.guess(block);
        }
    }
    fn guess(&mut self, block: [i32; 3]) {
        self.burrows.retain(|b| b.kind != Kind::Guess);
        // It may be one that shows already.
        if !self.burrows.iter().any(|b| far(top(b.block), top(block)) <= 3.0) {
            self.burrows.push(Burrow { block, kind: Kind::Guess, near: 0 });
        }
    }
    /// The player is at `at`: a guess goes to the grass above or under it, and away when nothing
    /// is there. `ground` says whether a burrow can be in a block, `None` when it isn't loaded.
    pub fn tick(&mut self, at: [f64; 3], now: u64, ground: &dyn Fn([i32; 3]) -> Option<bool>) {
        let sure = self.throw.as_ref().is_some_and(|t| t.exact);
        for burrow in self.burrows.iter_mut().filter(|b| b.kind == Kind::Guess) {
            let [x, y, z] = burrow.block;
            if !sure && ground([x, y, z]) == Some(false) {
                let near = (1..=24).flat_map(|n| [n, -n]).find(|n| ground([x, y + n, z]) == Some(true));
                burrow.block[1] += near.unwrap_or(0);
            }
            if far(top(burrow.block), at) > 7.0 {
                burrow.near = 0;
            } else if burrow.near == 0 {
                burrow.near = now.max(1);
            }
        }
        self.burrows.retain(|b| b.near == 0 || now.saturating_sub(b.near) < WRONG);
    }
    /// Hears a message, without its colours; `at` is where the player is.
    pub fn hear(&mut self, line: &str, at: [f64; 3], now: u64) {
        let line = plain(line);
        let line = line.trim();
        if line.starts_with("Poof! You have cleared your griffin burrows") {
            return self.clear();
        }
        // The first blow tells what is in it, the last one that it is done.
        let done = dug(line).is_some();
        let kind = if done { None } else { inside(line) };
        if !done && kind.is_none() {
            return;
        }
        let clicked = self.clicked.filter(|c| now.saturating_sub(c.1) < CLICK).map(|c| c.0);
        let own = clicked.filter(|c| self.burrows.iter().any(|b| b.block == *c));
        let near = || {
            let near = self.burrows.iter().filter(|b| far(top(b.block), at) < 6.0);
            near.min_by(|a, b| far(top(a.block), at).total_cmp(&far(top(b.block), at))).map(|b| b.block)
        };
        let Some(block) = own.or_else(near) else { return };
        if done {
            self.remove(block, now);
        } else if let Some((burrow, kind)) = self.burrows.iter_mut().find(|b| b.block == block).zip(kind) {
            burrow.kind = kind;
        }
    }
    /// The one to go to: the nearest that shows, or where the spade points when that is nearer.
    pub fn next(&self, at: [f64; 3]) -> Option<&Burrow> {
        self.burrows.iter().min_by(|a, b| far(top(a.block), at).total_cmp(&far(top(b.block), at)))
    }
    /// The warp to take from `at` to the next burrow, `None` when going there is as fast. Another
    /// burrow may be the nearest once there, with a better warp: that one is taken at once.
    pub fn warp(&self, at: [f64; 3], usable: &[bool; 8]) -> Option<usize> {
        let (mut from, mut last) = (at, None);
        for _ in 0..WARPS.len() {
            let Some(best) = shorter(from, top(self.next(from)?.block), usable).filter(|b| last != Some(*b)) else { break };
            last = Some(best);
            from = WARPS[best].at;
        }
        last
    }
}

/// "(2/4)" at the end of "You dug out a Griffin Burrow! (2/4)": which of the chain was dug.
pub fn dug(line: &str) -> Option<(u32, u32)> {
    let line = line.trim();
    if !line.starts_with("You ") || !line.to_lowercase().contains("griffin burrow") {
        return None;
    }
    let (n, of) = line.strip_suffix(')')?.rsplit_once('(')?.1.split_once('/')?;
    Some((n.parse().ok()?, of.parse().ok()?))
}
/// What a message says was in a burrow.
fn inside(line: &str) -> Option<Kind> {
    if crate::mytho::mob(line).is_some() {
        return Some(Kind::Mob);
    }
    let out = line.split_once("You dug out ")?.1;
    let known = out.ends_with("coins!") || ["Griffin Feather", "Mythos Fragment", "Myth the Fish"].iter().any(|w| out.contains(w));
    known.then_some(Kind::Treasure)
}

/// How far apart along the curve two particles are, in blocks.
const STEP: f64 = 1.8875;
type Curve = [[f64; 3]; 4];
fn on(curve: &Curve, t: f64) -> [f64; 3] {
    let u = 1.0 - t;
    let parts = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    std::array::from_fn(|n| (0..4).map(|k| curve[k][n] * parts[k]).sum())
}
/// How many particles the curve has room for: its length in twenty steps, the last left out.
fn count(curve: &Curve) -> f64 {
    let points: Vec<_> = (0..20).map(|n| on(curve, f64::from(n) * 0.05)).collect();
    points.windows(2).map(|w| far(w[0], w[1])).sum::<f64>() / STEP
}
/// The curve that ends at `end`: it leaves along the player's look, and comes down from above.
fn curve(first: [f64; 3], look: [f64; 3], end: [f64; 3]) -> Curve {
    let out = [first[0] + 4.0 * look[0], first[1] + 4.0 * look[1] + 3.0, first[2] + 4.0 * look[2]];
    [first, out, [end[0], end[1] + 3.0, end[2]], end]
}
/// The end that fits `points` best if the whole curve has `n` of them.
fn fitted(points: &[[f64; 3]], look: [f64; 3], n: f64) -> [f64; 3] {
    let known = curve(points[0], look, [0.0; 3]);
    let (mut up, mut down) = ([0.0; 3], 0.0);
    for (i, point) in points.iter().enumerate().skip(1) {
        let t = i as f64 / n;
        let weight = 3.0 * (1.0 - t) * t * t + t * t * t;
        let base = on(&known, t);
        (0..3).for_each(|k| up[k] += weight * (point[k] - base[k]));
        down += weight * weight;
    }
    up.map(|v| v / down)
}
/// The burrow the points lead to, when they are just those of a curve to the top of a block.
pub fn exact(points: &[[f64; 3]], eye: [f64; 3], look: [f64; 3]) -> Option<[i32; 3]> {
    // The first is a block away from the eyes: it tells the look better than the game's angles.
    let away = far(points[0], eye);
    let seen = std::array::from_fn(|n| (points[0][n] - eye[n]) / away);
    let looks = [((away - 1.0).abs() < 0.001).then_some(seen), Some(look)];
    looks.into_iter().flatten().find_map(|look| {
        let off = |n: f64| count(&curve(points[0], look, fitted(points, look, n))) - n;
        let try_at = |n: f64| {
            let end = fitted(points, look, n);
            let near = [end[0].floor() as i32, end[1].round() as i32 - 1, end[2].floor() as i32];
            let around = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [near[0] + x, near[1] + y, near[2] + z])));
            around.into_iter().find(|&block| {
                let curve = curve(points[0], look, top(block));
                let n = count(&curve);
                points.iter().enumerate().all(|(i, p)| far(*p, on(&curve, i as f64 / n)) < 0.0002)
            })
        };
        // Where the number of points and the length agree.
        let least = (points.len() - 1).max(1) as f64;
        let mut n = least;
        let mut before = off(n);
        while n < 270.0 {
            let next = n + 0.25;
            let now = off(next);
            if before.signum() != now.signum() {
                let (mut low, mut high) = (n, next);
                for _ in 0..50 {
                    let middle = (low + high) / 2.0;
                    if off(middle).signum() == before.signum() { low = middle } else { high = middle }
                }
                if let Some(block) = try_at((low + high) / 2.0) {
                    return Some(block);
                }
            }
            (n, before) = (next, now);
        }
        None
    })
}
/// The cubic through `points`, one number at a time: its four parts, by least squares.
fn cubic(points: &[[f64; 3]], k: usize, unit: f64) -> Option<[f64; 4]> {
    let mut rows = [[0.0; 5]; 4];
    for (i, point) in points.iter().enumerate() {
        let x = i as f64 / unit;
        let powers = [1.0, x, x * x, x * x * x];
        for (r, row) in rows.iter_mut().enumerate() {
            (0..4).for_each(|c| row[c] += powers[r] * powers[c]);
            row[4] += powers[r] * point[k];
        }
    }
    for c in 0..4 {
        let best = (c..4).max_by(|a, b| rows[*a][c].abs().total_cmp(&rows[*b][c].abs()))?;
        rows.swap(c, best);
        if rows[c][c].abs() < 1e-12 {
            return None;
        }
        let own = rows[c];
        for (_, row) in rows.iter_mut().enumerate().filter(|r| r.0 != c) {
            let by = row[c] / own[c];
            (c..5).for_each(|n| row[n] -= by * own[n]);
        }
    }
    Some(std::array::from_fn(|n| rows[n][4] / rows[n][n]))
}
/// About where the points lead, when they aren't just those of the curve.
pub fn rough(points: &[[f64; 3]]) -> Option<[i32; 3]> {
    let unit = (points.len() - 1) as f64;
    let parts = [cubic(points, 0, unit)?, cubic(points, 1, unit)?, cubic(points, 2, unit)?];
    // Its start: four blocks along the look and three up, which tells how long that is.
    let start = parts.map(|p| p[1] / unit);
    let speed = far(start, [0.0; 3]);
    if speed < 1e-6 {
        return None;
    }
    let up = start[1] / speed;
    let long = 3.0 * up + (9.0 * up * up + 7.0).sqrt();
    let t = 3.0 * long / speed / unit;
    let end = parts.map(|[a, b, c, d]| a + t * (b + t * (c + t * d)));
    let sound = end.iter().all(|n| n.is_finite()) && far(end, points[0]) < 600.0;
    sound.then(|| [end[0].floor() as i32, end[1].round() as i32 - 1, end[2].floor() as i32])
}

/// What marks a burrow: its block, seen through the ground, and a thin beam over it.
pub fn shape(burrow: &Burrow) -> (Vec<WorldQuad>, Vec<WorldLine>) {
    let rgb = burrow.kind.rgb();
    let soft = burrow.kind == Kind::Guess;
    let (quads, mut lines) = crate::etherwarp::marked(burrow.block, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0], rgb, if soft { 0x40 } else { 0x70 }, WorldDepth::Tested);
    let from = top(burrow.block);
    lines.push(WorldLine::new(from, [from[0], from[1] + 40.0, from[2]], 0xB000_0000 | rgb, if soft { 1.5 } else { 3.0 }, WorldDepth::Tested));
    (quads, lines)
}
/// The line from the middle of the screen to the burrow to go to.
pub fn line(burrow: &Burrow, camera: [f64; 3], look: [f64; 3]) -> WorldLine {
    let from = std::array::from_fn(|n| camera[n] + look[n]);
    WorldLine::new(from, top(burrow.block), 0xE000_0000 | burrow.kind.rgb(), 2.5, WorldDepth::Tested)
}
/// What is written over it, and where.
pub fn label(burrow: &Burrow, name: &str, at: [f64; 3]) -> (String, [f64; 3]) {
    let over = top(burrow.block);
    (format!("{name} {:.0}m", far(over, at)), [over[0], over[1] + 0.8, over[2]])
}
/// Writes over the middle of the screen the warp to take and its key.
pub fn draw_warp(draw: &mut dyn mod_api::DrawContext, name: &str, key: &str) {
    let [w, h] = draw.size();
    let (word, under) = ("Warp ", format!("[{key}]"));
    let first = draw.text_width(word) * 2.0;
    let left = ((w - first - draw.text_width(name) * 2.0) / 2.0).floor();
    let top = (h / 2.0 - 48.0).floor();
    draw.text_scaled(word, [left, top], 0xFFFF_FF55, true, 2.0);
    draw.text_scaled(name, [left + first, top], 0xFFFF_AA00, true, 2.0);
    let left = ((w - draw.text_width(&under)) / 2.0).floor();
    draw.text(&under, [left, top + 20.0], 0xFF55_FF55, true);
}