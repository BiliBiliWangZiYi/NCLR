//! The fairy souls: where they are, which the player found on each profile, and a short way from one
//! to the next. `assets/hql/paths.tsv` has, for each island after a line `=Name`, its places to walk
//! through: `x y z`, `S` and the block of the soul taken there, `W` and what it costs more to go
//! there, and the places it leads to, counted from itself, with `:` and the cost if it isn't the
//! distance.

use crate::json::{Json, quoted};
use crate::ui::World;
use mod_api::{WorldDepth, WorldLine, WorldQuad};
use std::collections::{BTreeMap, BTreeSet};

static PATHS: &str = include_str!("../assets/hql/paths.tsv");
const RGB: u32 = 0xFF_55FF;
const NEXT: u32 = 0x55_FFFF;
/// Hypixel's menu that counts them, island by island.
pub const GUIDE: &str = "Fairy Souls Guide";
/// How far a soul just clicked may be.
const REACH: f64 = 10.0;
/// Further than this in a tick is a teleport.
const JUMP: f64 = 30.0;
/// How much further than it was the next one may get before another is chosen.
const AWAY: f32 = 60.0;
/// And for how many ticks: a fall or a jump passes places that are far by foot.
const ASTRAY: u8 = 60;
/// What a soul no way leads to costs besides its distance: it comes last.
const LOST: f64 = 100_000.0;

type Block = [i32; 3];
fn middle(at: Block) -> [f64; 3] {
    at.map(|n| f64::from(n) + 0.5)
}
pub fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Whether the soul just clicked is a new one, when the chat tells of one.
pub fn said(line: &str) -> Option<bool> {
    match line.trim() {
        "SOUL! You found a Fairy Soul!" => Some(true),
        "You have already found that Fairy Soul!" => Some(false),
        _ => None,
    }
}
/// How many of an island the menu says are found, and of how many: "Fairy Souls: 10/11".
pub fn counted(line: &str) -> Option<(usize, usize)> {
    let (found, all) = line.trim().strip_prefix("Fairy Souls: ")?.split_once('/')?;
    Some((found.trim().parse().ok()?, all.trim().parse().ok()?)).filter(|n| n.1 > 0)
}
/// `/hql souls reset` forgets those of the island, `/hql souls all` has them all found.
pub fn order(command: &str) -> Option<bool> {
    let command = command.trim().trim_start_matches('/').to_lowercase();
    match command.split_whitespace().collect::<Vec<_>>()[..] {
        ["hql", "souls", "reset"] => Some(false),
        ["hql", "souls", "all"] => Some(true),
        _ => None,
    }
}
/// The name an island has here.
pub fn island(name: &str) -> &str {
    match name.trim() {
        "Moonglade Marsh" => "Galatea",
        "Gold Mine" | "Gold Mines" => "Golemforge",
        "Safari" => "Critter Safari",
        name => name,
    }
}

struct Node {
    at: [f64; 3],
    /// What it costs more to go there.
    more: f32,
    ways: Vec<(usize, f32)>,
}
struct Soul {
    node: usize,
    at: Block,
}
/// An island: its places, from where each is reached, and its souls.
struct Map {
    name: String,
    nodes: Vec<Node>,
    back: Vec<Vec<(usize, f32)>>,
    souls: Vec<Soul>,
    /// How far each place is from each soul, once it was looked for.
    reach: Vec<Option<Vec<f32>>>,
}
fn lines(name: &str) -> Option<impl Iterator<Item = &'static str> + use<>> {
    let mut all = PATHS.lines();
    all.by_ref().find(|l| l.strip_prefix('=') == Some(name))?;
    Some(all.take_while(|l| !l.starts_with('=')))
}
/// The souls of an island, without the ways there.
fn souls(name: &str) -> BTreeSet<Block> {
    lines(name).into_iter().flatten().filter_map(|l| block(l.split(' ').nth(3)?.strip_prefix('S')?)).collect()
}
fn block(text: &str) -> Option<Block> {
    let mut parts = text.split(',').map(|n| n.trim().parse().ok());
    let at = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(at)
}
impl Map {
    fn load(name: &str) -> Option<Self> {
        let (mut nodes, mut souls) = (Vec::new(), Vec::new());
        for (n, line) in lines(name)?.enumerate() {
            let mut parts = line.split(' ');
            let mut next = || parts.next()?.parse::<f64>().ok();
            let at = [next()?, next()?, next()?].map(|n| n + 0.5);
            let mut node = Node { at, more: 0.0, ways: Vec::new() };
            for part in parts {
                if let Some(at) = part.strip_prefix('S') {
                    souls.push(Soul { node: n, at: block(at)? });
                } else if let Some(more) = part.strip_prefix('W') {
                    node.more = more.parse().ok()?;
                } else {
                    let (to, cost) = part.split_once(':').map_or((part, None), |(to, cost)| (to, cost.parse().ok()));
                    // Less than nothing: the distance, when the other place is known.
                    node.ways.push((n.checked_add_signed(to.parse().ok()?)?, cost.unwrap_or(-1.0)));
                }
            }
            nodes.push(node);
        }
        let mut back = vec![Vec::new(); nodes.len()];
        for n in 0..nodes.len() {
            for way in 0..nodes[n].ways.len() {
                let (to, cost) = nodes[n].ways[way];
                let there = nodes.get(to)?;
                let cost = if cost < 0.0 { far(nodes[n].at, there.at) as f32 } else { cost } + there.more;
                nodes[n].ways[way].1 = cost;
                back[to].push((n, cost));
            }
        }
        let reach = souls.iter().map(|_| None).collect();
        Some(Self { name: name.to_owned(), nodes, back, souls, reach })
    }
    /// How far every place is from soul `n`.
    fn look(&mut self, n: usize) {
        use std::cmp::Reverse;
        let mut reach = vec![f32::INFINITY; self.nodes.len()];
        // Ordered by their bits, as numbers that aren't negative are.
        let mut open = std::collections::BinaryHeap::from([(Reverse(0_u32), self.souls[n].node)]);
        reach[self.souls[n].node] = 0.0;
        while let Some((Reverse(bits), at)) = open.pop() {
            let here = f32::from_bits(bits);
            if here > reach[at] {
                continue;
            }
            for &(from, cost) in &self.back[at] {
                let there = here + cost;
                if there < reach[from] {
                    reach[from] = there;
                    open.push((Reverse(there.to_bits()), from));
                }
            }
        }
        self.reach[n] = Some(reach);
    }
    /// What it costs to go to soul `n` from the place `from`.
    fn cost(&self, from: usize, n: usize) -> f64 {
        let walk = self.reach[n].as_ref().map_or(f32::INFINITY, |r| r[from]);
        if walk.is_finite() { f64::from(walk) } else { LOST + far(self.nodes[from].at, middle(self.souls[n].at)) }
    }
    /// The place the player at `feet` is at: near, and the better if it is on the way to `goal`.
    fn enter(&self, feet: [f64; 3], goal: Option<usize>) -> usize {
        // A floor below is further than it looks.
        let near = |n: &Node| far([n.at[0], feet[1] + (n.at[1] - 0.5 - feet[1]) * 2.0, n.at[2]], feet);
        let nearest = self.nodes.iter().map(near).fold(f64::INFINITY, f64::min);
        let ahead = |n: usize| goal.map_or(0.0, |goal| self.cost(n, goal));
        let all = self.nodes.iter().enumerate().map(|(n, node)| (n, near(node))).filter(|n| n.1 <= nearest + 2.0);
        all.map(|(n, away)| (n, away * 1.5 + ahead(n))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |n| n.0)
    }
    /// The souls `left` in an order that makes the way short: first the nearest, as the player walks.
    fn order(&self, from: usize, left: &[usize]) -> Vec<usize> {
        let Some(first) = (0..left.len()).min_by(|a, b| self.cost(from, left[*a]).total_cmp(&self.cost(from, left[*b]))) else { return Vec::new() };
        let count = left.len();
        let costs: Vec<Vec<f64>> = left.iter().map(|a| left.iter().map(|b| self.cost(self.souls[*a].node, *b)).collect()).collect();
        // From each to the nearest one left.
        let mut way = vec![first];
        while way.len() < count {
            let last = way[way.len() - 1];
            way.extend((0..count).filter(|n| !way.contains(n)).min_by(|a, b| costs[last][*a].total_cmp(&costs[last][*b])));
        }
        // Then better: a part of it the other way round, or a few of them elsewhere. What a change
        // saves is told by the ways it cuts and joins, and `on` and `back`, the way so far.
        let step = |way: &[usize], a: usize, b: usize| if b < count { costs[way[a]][way[b]] } else { 0.0 };
        for _ in 0..60 {
            let mut better = false;
            let (mut on, mut back) = (vec![0.0; count], vec![0.0; count]);
            for a in 1..count {
                for n in a..count {
                    (on[n], back[n]) = (on[n - 1] + step(&way, n - 1, n), back[n - 1] + step(&way, n, n - 1));
                }
                for b in a + 1..count {
                    let after = if b + 1 < count { step(&way, a, b + 1) } else { 0.0 };
                    let turned = step(&way, a - 1, b) + back[b] - back[a] + after;
                    if turned < step(&way, a - 1, a) + on[b] - on[a] + step(&way, b, b + 1) - 0.01 {
                        way[a..=b].reverse();
                        better = true;
                        for n in a..count {
                            (on[n], back[n]) = (on[n - 1] + step(&way, n - 1, n), back[n - 1] + step(&way, n, n - 1));
                        }
                    }
                }
            }
            for size in 1..=3.min(count.saturating_sub(1)) {
                for a in 1..=count - size {
                    // The part is `a..end`; it goes between `to` and the one after.
                    let end = a + size;
                    let joined = if end < count { step(&way, a - 1, end) } else { 0.0 };
                    let saved = step(&way, a - 1, a) + step(&way, end - 1, end) - joined;
                    let gain = |to: usize| {
                        let after = if to + 1 < count { step(&way, end - 1, to + 1) } else { 0.0 };
                        saved + step(&way, to, to + 1) - step(&way, to, a) - after
                    };
                    let places = (0..a - 1).chain(end..count);
                    let Some((to, most)) = places.map(|to| (to, gain(to))).max_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
                    if most > 0.01 {
                        if to < a { way[to + 1..end].rotate_right(size) } else { way[a..=to].rotate_left(size) }
                        better = true;
                    }
                }
            }
            if !better {
                break;
            }
        }
        way.into_iter().map(|n| left[n]).collect()
    }
    /// The points from `feet` to soul `n`, the soul itself last.
    fn path(&self, feet: [f64; 3], n: usize) -> Vec<[f64; 3]> {
        let mut points = Vec::new();
        let mut at = self.enter(feet, Some(n));
        if let Some(reach) = self.reach[n].as_ref().filter(|r| r[at].is_finite()) {
            points.push(self.nodes[at].at);
            while at != self.souls[n].node && points.len() <= self.nodes.len() {
                let next = self.nodes[at].ways.iter().min_by(|a, b| (a.1 + reach[a.0]).total_cmp(&(b.1 + reach[b.0])));
                let Some(next) = next else { break };
                at = next.0;
                points.push(self.nodes[at].at);
            }
        }
        points.push(middle(self.souls[n].at));
        // What is behind: the player is between two points, or at one of them.
        let body = [feet[0], feet[1] + 0.5, feet[2]];
        let beside = |p: &[[f64; 3]]| {
            let way: [f64; 3] = std::array::from_fn(|n| p[1][n] - p[0][n]);
            let long = way.iter().map(|n| n * n).sum::<f64>().max(1e-9);
            let part = ((0..3).map(|n| (body[n] - p[0][n]) * way[n]).sum::<f64>() / long).clamp(0.0, 1.0);
            far(std::array::from_fn(|n| p[0][n] + way[n] * part), body) < 2.0
        };
        let passed = points.windows(2).take(6).rposition(beside).map_or(0, |n| n + 1);
        points.drain(..passed);
        points
    }
}

/// The way to one place of an island.
pub struct Guide {
    map: Map,
    pub goal: Block,
    path: Vec<[f64; 3]>,
}
impl Guide {
    /// On the island `area`, to the place to walk through that is nearest to `goal`.
    pub fn new(area: &str, goal: Block) -> Option<Self> {
        let mut map = Map::load(island(area))?;
        let away = |n: &usize| far(map.nodes[*n].at, middle(goal));
        let node = (0..map.nodes.len()).min_by(|a, b| away(a).total_cmp(&away(b)))?;
        (map.souls, map.reach) = (vec![Soul { node, at: goal }], vec![None]);
        map.look(0);
        Some(Self { map, goal, path: Vec::new() })
    }
    pub fn track(&mut self, feet: [f64; 3]) {
        self.path = self.map.path(feet, 0);
    }
    pub fn path(&self) -> &[[f64; 3]] {
        &self.path
    }
}

#[derive(Default)]
pub struct Souls {
    /// The file of the profile being played.
    file: String,
    /// Those found, by island.
    found: BTreeMap<String, BTreeSet<Block>>,
    map: Option<Map>,
    /// The next ones, in order, once the way is known.
    route: Option<Vec<usize>>,
    /// How near the first of them was at best.
    best: f32,
    /// For how many ticks the player has gone elsewhere.
    astray: u8,
    last: Option<[f64; 3]>,
    path: Vec<[f64; 3]>,
}
impl Souls {
    /// The profile played has its souls in `file`.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if self.file == file {
            return;
        }
        self.found.clear();
        self.replan();
        let kept = world.load(&file).and_then(|text| Json::parse(&text));
        self.file = file;
        for name in PATHS.lines().filter_map(|l| l.strip_prefix('=')) {
            let all = kept.as_ref().and_then(|k| k.get(name)?.list()).unwrap_or_default();
            let all: BTreeSet<_> = all.iter().filter_map(|at| block(at.text()?)).collect();
            if !all.is_empty() {
                self.found.insert(name.to_owned(), all);
            }
        }
    }
    fn keep(&self, world: &dyn World) {
        let island = |(name, all): (&String, &BTreeSet<Block>)| {
            let all: Vec<_> = all.iter().map(|[x, y, z]| format!("\"{x},{y},{z}\"")).collect();
            format!("{}:[{}]", quoted(name), all.join(","))
        };
        world.keep(&self.file, &format!("{{{}}}", self.found.iter().map(island).collect::<Vec<_>>().join(",")));
    }
    fn replan(&mut self) {
        (self.route, self.best, self.astray) = (None, f32::INFINITY, 0);
        self.path.clear();
    }
    /// The player is on the island `area`.
    pub fn go(&mut self, area: &str) {
        let area = island(area);
        let known = self.map.as_ref().map(|m| m.name.as_str());
        if known != Some(area) && (known.is_some() || lines(area).is_some()) {
            self.map = Map::load(area);
            self.last = None;
            self.replan();
        }
    }
    fn has(&self, at: &Block) -> bool {
        self.map.as_ref().and_then(|m| self.found.get(&m.name)).is_some_and(|f| f.contains(at))
    }
    /// Those of the island still to find, the next to go to first.
    pub fn missing(&self) -> Vec<Block> {
        let next = self.next();
        let all = self.map.iter().flat_map(|m| &m.souls).map(|s| s.at).filter(|at| !self.has(at) && Some(*at) != next);
        next.into_iter().chain(all).collect()
    }
    /// How many of the island are found, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        let all = || self.map.iter().flat_map(|m| &m.souls);
        (all().filter(|s| self.has(&s.at)).count(), all().count())
    }
    pub fn next(&self) -> Option<Block> {
        Some(self.map.as_ref()?.souls[*self.route.as_ref()?.first()?].at)
    }
    pub fn path(&self) -> &[[f64; 3]] {
        &self.path
    }
    /// The player, whose eye is at `eye`, clicked a soul: of those there the one they look at, for
    /// some are side by side. A `new` one isn't one of those found.
    pub fn found(&mut self, world: &dyn World, eye: [f64; 3], look: [f64; 3], new: bool) -> bool {
        let Some(map) = &self.map else { return false };
        let aside = |at: Block| {
            let to: [f64; 3] = std::array::from_fn(|n| middle(at)[n] - eye[n]);
            let along = (0..3).map(|n| to[n] * look[n]).sum::<f64>().max(0.0);
            (new && self.has(&at), far(to, look.map(|n| n * along)))
        };
        let near = map.souls.iter().map(|s| s.at).filter(|at| far(middle(*at), eye) < REACH).map(|at| (at, aside(at)));
        let Some((at, _)) = near.min_by(|a, b| a.1.0.cmp(&b.1.0).then(a.1.1.total_cmp(&b.1.1))) else { return false };
        if self.found.entry(map.name.clone()).or_default().insert(at) {
            if let Some(route) = &mut self.route {
                route.retain(|n| map.souls[*n].at != at);
            }
            (self.best, self.last) = (f32::INFINITY, None);
            self.path.clear();
            self.keep(world);
        }
        true
    }
    /// All of the island `name` are found, or none.
    pub fn all(&mut self, world: &dyn World, name: &str, found: bool) -> bool {
        let name = island(name);
        let all = souls(name);
        if all.is_empty() {
            return false;
        }
        let all = found.then_some(all);
        if self.found.get(name) != all.as_ref() {
            match all {
                Some(all) => self.found.insert(name.to_owned(), all),
                None => self.found.remove(name),
            };
            self.replan();
            self.keep(world);
        }
        true
    }
    /// Hypixel's menu says that `found` of the `all` of an island are found. All of them: so it is
    /// here, if they are as many as are known. Fewer than are held for found here: some were moved,
    /// and nobody knows which, so all show again.
    pub fn told(&mut self, world: &dyn World, name: &str, (found, all): (usize, usize)) {
        let known = souls(island(name)).len();
        // The menu may count those of the Glacite Tunnels apart.
        let same = all == known || island(name) == "Dwarven Mines" && all + 3 >= known;
        if same && found >= all {
            self.all(world, name, true);
        } else if self.found.get(island(name)).is_some_and(|f| f.len() > found) {
            self.all(world, name, false);
        }
    }
    /// The island the player is on, if it has souls.
    pub fn here(&self) -> Option<&str> {
        self.map.as_ref().map(|m| m.name.as_str())
    }
    /// Follows the way, the feet at `feet`: a few souls are looked for at a time, so no frame waits.
    pub fn track(&mut self, feet: [f64; 3]) {
        let souls = self.map.iter().flat_map(|m| m.souls.iter().enumerate());
        let left: Vec<usize> = souls.filter(|s| !self.has(&s.1.at)).map(|s| s.0).collect();
        let Some(map) = &mut self.map else { return };
        let unseen: Vec<_> = left.iter().copied().filter(|n| map.reach[*n].is_none()).take(3).collect();
        if !unseen.is_empty() {
            unseen.into_iter().for_each(|n| map.look(n));
            return;
        }
        let jumped = self.last.replace(feet).is_some_and(|last| far(last, feet) > JUMP);
        let from = map.enter(feet, None);
        let away = |route: &[usize]| route.first().map_or(0.0, |n| map.cost(map.enter(feet, Some(*n)), *n) as f32);
        let now = self.route.as_deref().map_or(0.0, away);
        self.best = self.best.min(now);
        self.astray = if now > self.best + AWAY { self.astray + 1 } else { 0 };
        if self.route.is_none() || jumped || self.astray > ASTRAY {
            let route = map.order(from, &left);
            (self.best, self.astray) = (away(&route), 0);
            self.route = Some(route);
        }
        self.path = self.route.as_ref().and_then(|r| r.first()).map(|n| map.path(feet, *n)).unwrap_or_default();
    }
    /// No way is wanted.
    pub fn rest(&mut self) {
        if self.route.is_some() {
            self.replan();
        }
        self.last = None;
    }
}

/// What marks a soul: its block, seen through walls, and a beam over it.
pub fn shape(at: Block, next: bool) -> (Vec<WorldQuad>, Vec<WorldLine>) {
    let (rgb, alpha, high, wide) = if next { (NEXT, 0x80, 30.0, 3.0) } else { (RGB, 0x55, 8.0, 1.5) };
    let (quads, mut lines) = crate::etherwarp::marked(at, [0.2, 0.0, 0.2, 0.8, 0.8, 0.8], rgb, alpha, WorldDepth::Tested);
    let [x, y, z] = middle(at);
    lines.push(WorldLine::new([x, y + 0.3, z], [x, y + high, z], 0xA000_0000 | rgb, wide, WorldDepth::Tested));
    (quads, lines)
}
/// The line from the middle of the screen along the way.
pub fn line(path: &[[f64; 3]], camera: [f64; 3], look: [f64; 3]) -> Vec<WorldLine> {
    let from = std::array::from_fn(|n| camera[n] + look[n]);
    let points: Vec<_> = std::iter::once(from).chain(path.iter().copied().take(200)).collect();
    points.windows(2).map(|p| WorldLine::new(p[0], p[1], 0xE000_0000 | NEXT, 3.0, WorldDepth::Tested)).collect()
}
/// What is written over a soul, with how many are found over the next one, its colour, and where.
pub fn label(at: Block, next: Option<(usize, usize)>, camera: [f64; 3]) -> (String, u32, [f64; 3]) {
    let over = middle(at);
    let count = next.map(|(n, of)| format!(" ({n}/{of})")).unwrap_or_default();
    let rgb = if next.is_some() { NEXT } else { RGB };
    (format!("Fairy Soul{count} {:.0}m", far(over, camera)), 0xFF00_0000 | rgb, [over[0], over[1] + 1.0, over[2]])
}

#[cfg(test)]
impl Souls {
    /// How long the way through all those left is, and how long going each time to the nearest.
    pub fn lengths(&self, feet: [f64; 3]) -> (f64, f64) {
        let map = self.map.as_ref().unwrap();
        let start = map.enter(feet, None);
        let sum = |way: &[usize]| map.cost(start, way[0]) + way.windows(2).map(|p| map.cost(map.souls[p[0]].node, p[1])).sum::<f64>();
        let route = self.route.clone().unwrap();
        let (mut left, mut plain, mut at) = (route.clone(), Vec::new(), start);
        while !left.is_empty() {
            let n = (0..left.len()).min_by(|a, b| map.cost(at, left[*a]).total_cmp(&map.cost(at, left[*b]))).unwrap();
            plain.push(left.remove(n));
            at = map.souls[plain[plain.len() - 1]].node;
        }
        (sum(&route), sum(&plain))
    }
}
