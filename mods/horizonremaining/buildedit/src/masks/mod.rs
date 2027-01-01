//! Tool masks: conditions on a block and what is round it, written as text.
//!
//! ```text
//! block = stone                     block = (oak_log[axis=y], #minecraft:logs, dirt)
//! above = air   below = ..          the block over / under it
//! near(3) = water                   within 3 blocks;  neighbour = ..: 6 sides, adjacent = ..: 4 sides
//! block = (@logs, @glass)           groups of blocks by a plain word (`groups.rs`)
//! y >= 64       slope <= 20         0 is flat ground, 90 a wall
//! angle(45, 10)                     a slope of 45, give or take 10
//! selection     sky     surface     in the selection, sees the sky, solid and touches air or liquid
//! top  underside  wall  edge  nook  parts of the surface; nook: air where walls or floor meet
//! random(30)    patches(6, 40)      30 % of all blocks; 40 % in patches 6 blocks wide; both take a seed
//! offset(0, -1, 0){ surface }       the same test for the block below
//! lua[[ return .. ]]                a script that says true or false (`script/mask.rs`)
//! not{ .. }  and{ a, b }  or{ a, b }        also  !a   a & b   a | b   ( .. )
//! ```
//! Conditions one after another must all hold.
pub mod groups;
mod text;
pub mod words;

use crate::api::BlockMask;
use crate::noise;
use crate::tuning::terrain::NORMAL_REACH;
use crate::world::blocks::Reader;
use crate::world::mask::Selection;
use crate::world::states::{States, is};
use crate::world::P;
use std::sync::{Arc, RwLock};

pub const SIDES: [P; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// The mask of `text`; the error names the place that is not understood.
pub fn parse(text: &str, states: &Arc<States>) -> Result<Arc<dyn BlockMask>, String> {
    Ok(Arc::new(Node::parse(text, states)?))
}

/// The selection "selection" asks. The editor sets it when it changes.
static SELECTION: RwLock<Option<Arc<Selection>>> = RwLock::new(None);
pub fn selected(s: &Selection) {
    *SELECTION.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(s.clone()));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compare {
    Less,
    LessEqual,
    Equal,
    NotEqual,
    GreaterEqual,
    Greater,
}
impl Compare {
    fn test(self, a: i32, b: i32) -> bool {
        match self {
            Compare::Less => a < b,
            Compare::LessEqual => a <= b,
            Compare::Equal => a == b,
            Compare::NotEqual => a != b,
            Compare::GreaterEqual => a >= b,
            Compare::Greater => a > b,
        }
    }
    /// What holds where this does not.
    pub fn turned(self) -> Self {
        match self {
            Compare::Less => Compare::GreaterEqual,
            Compare::LessEqual => Compare::Greater,
            Compare::Equal => Compare::NotEqual,
            Compare::NotEqual => Compare::Equal,
            Compare::GreaterEqual => Compare::Less,
            Compare::Greater => Compare::LessEqual,
        }
    }
}
/// Parts of the surface: where a solid block is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Top,
    Underside,
    Wall,
    /// Open along two axes or more.
    Edge,
    /// Not solid itself, with something solid along two axes or more.
    Nook,
}
impl Part {
    pub const ALL: [(Part, &str); 5] = [(Part::Top, "top"), (Part::Underside, "underside"), (Part::Wall, "wall"), (Part::Edge, "edge"), (Part::Nook, "nook")];
    fn test(self, blocks: &mut Reader<'_>, states: &States, p: P) -> bool {
        let mut solid = |d: P| states.is(blocks.get(plus(p, d)), is::SOLID);
        if solid([0; 3]) == (self == Part::Nook) {
            return false;
        }
        match self {
            Part::Top => !solid(SIDES[1]),
            Part::Underside => !solid(SIDES[0]),
            Part::Wall => SIDES[2..].iter().any(|d| !solid(*d)),
            Part::Edge => SIDES.chunks(2).filter(|a| a.iter().any(|d| !solid(*d))).count() > 1,
            Part::Nook => SIDES.chunks(2).filter(|a| a.iter().any(|d| solid(*d))).count() > 1,
        }
    }
}
/// Blocks laid by chance with the same seed must not follow the mask's pattern.
const APART: u64 = 0x6d61_736b;
/// Block states by name, state, tag or group.
#[derive(Clone, PartialEq, Debug)]
pub struct Set {
    /// As written, without brackets.
    pub names: Vec<String>,
    bits: Vec<u64>,
}
impl Set {
    pub fn new(names: Vec<String>, states: &States) -> Result<Self, String> {
        let mut bits = vec![0u64; states.states.len().div_ceil(64)];
        for name in &names {
            let mut add = |s: u32| bits[s as usize / 64] |= 1 << (s % 64);
            if let Some(tag) = name.strip_prefix('#') {
                let tag = states.tags.get(tag).or_else(|| states.tags.get(&format!("minecraft:{tag}"))).ok_or_else(|| format!("no block tag {name}"))?;
                tag.iter().filter_map(|b| states.blocks.get(*b as usize)).flat_map(|b| &b.states).for_each(|s| add(*s));
                continue;
            }
            if let Some(word) = name.strip_prefix('@') {
                let g = groups::find(word).ok_or_else(|| format!("no group {name}"))?;
                (0..states.states.len() as u32).filter(|&s| g.has(states, s)).for_each(add);
                continue;
            }
            let (id, rest) = name.split_once('[').unwrap_or((name, ""));
            let block = states.block(id.trim()).ok_or_else(|| format!("no block {id}"))?;
            let wanted: Vec<(&str, &str)> = rest.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.trim(), v.trim())).collect();
            let mut any = false;
            for s in block.states.iter().filter(|s| wanted.iter().all(|(k, v)| states.get(**s, k) == Some(v))) {
                add(*s);
                any = true;
            }
            if !any {
                return Err(format!("{id} has no state {rest}").replace(']', ""));
            }
        }
        Ok(Self { names, bits })
    }
    pub fn has(&self, state: u32) -> bool {
        self.bits.get(state as usize / 64).is_some_and(|w| w >> (state % 64) & 1 != 0)
    }
}

/// A mask as a tree. [`Node::text`] writes it so that [`Node::parse`] reads the same.
#[derive(Clone, PartialEq, Debug)]
pub enum Node {
    Or(Vec<Node>),
    And(Vec<Node>),
    Not(Box<Node>),
    /// Tests the block this far away.
    Offset(P, Box<Node>),
    Block(Set),
    Above(Set),
    Below(Set),
    Near(i32, Set),
    Neighbour(Set),
    Adjacent(Set),
    Y(Compare, i32),
    Angle(f32, f32),
    /// In whole degrees; false inside ground and far from it.
    Slope(Compare, i32),
    Selection,
    Sky,
    Surface,
    Part(Part),
    /// Per cent of all blocks, and a seed.
    Random(i32, u32),
    /// How wide a patch is, per cent, seed.
    Patches(i32, i32, u32),
    Lua(crate::script::mask::Code),
}
fn plus(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] + b[i])
}
/// Solid itself and beside something that is not.
pub fn surface(blocks: &mut Reader<'_>, states: &States, p: P) -> bool {
    states.is(blocks.get(p), is::SOLID) && SIDES.iter().any(|d| !states.is(blocks.get(plus(p, *d)), is::SOLID))
}
/// The way out of the ground at `p`, from the solid blocks within `r`; None inside ground or air.
pub fn normal(blocks: &mut Reader<'_>, states: &States, p: P, r: i32) -> Option<[f32; 3]> {
    let mut sum = [0i32; 3];
    for y in -r..=r {
        for z in -r..=r {
            for x in -r..=r {
                if x * x + y * y + z * z <= r * r + 1 && states.is(blocks.get(plus(p, [x, y, z])), is::SOLID) {
                    sum = [sum[0] - x, sum[1] - y, sum[2] - z];
                }
            }
        }
    }
    let v = sum.map(|v| v as f32);
    let long = v.iter().map(|v| v * v).sum::<f32>().sqrt();
    (long > 0.5).then(|| v.map(|v| v / long))
}
/// 0 on flat ground, 90 at a wall, 180 under a ceiling.
fn slope(blocks: &mut Reader<'_>, states: &States, p: P) -> Option<f32> {
    normal(blocks, states, p, NORMAL_REACH).map(|n| n[1].clamp(-1.0, 1.0).acos().to_degrees())
}
impl Node {
    pub fn parse(text: &str, states: &Arc<States>) -> Result<Self, String> {
        text::parse(text, states)
    }
    pub fn text(&self) -> String {
        text::write(self)
    }
    /// About how long a test takes, in blocks read.
    fn cost(&self) -> u32 {
        match self {
            Node::Or(l) | Node::And(l) => l.iter().map(Node::cost).fold(0, u32::saturating_add),
            Node::Not(n) | Node::Offset(_, n) => n.cost(),
            Node::Y(..) => 0,
            Node::Block(_) | Node::Above(_) | Node::Below(_) | Node::Random(..) | Node::Selection => 1,
            Node::Neighbour(_) | Node::Adjacent(_) | Node::Surface | Node::Part(_) | Node::Sky => 6,
            Node::Patches(..) => 10,
            Node::Angle(..) | Node::Slope(..) => 40,
            Node::Near(r, _) => 4 * (r * r * r).unsigned_abs() + 7,
            Node::Lua(_) => 20_000,
        }
    }
    /// The same mask with what is quickly answered first.
    pub fn quick(self) -> Self {
        let sorted = |l: Vec<Node>| {
            let mut l: Vec<Node> = l.into_iter().map(Node::quick).collect();
            l.sort_by_key(Node::cost);
            l
        };
        match self {
            Node::Or(l) => Node::Or(sorted(l)),
            Node::And(l) => Node::And(sorted(l)),
            Node::Not(n) => Node::Not(Box::new(n.quick())),
            Node::Offset(by, n) => Node::Offset(by, Box::new(n.quick())),
            n => n,
        }
    }
}
impl BlockMask for Node {
    fn test(&self, blocks: &mut Reader<'_>, states: &States, p: P) -> bool {
        match self {
            Node::Or(l) => l.iter().any(|n| n.test(blocks, states, p)),
            Node::And(l) => l.iter().all(|n| n.test(blocks, states, p)),
            Node::Not(n) => !n.test(blocks, states, p),
            Node::Offset(by, n) => n.test(blocks, states, plus(p, *by)),
            Node::Block(s) => s.has(blocks.get(p)),
            Node::Above(s) => s.has(blocks.get(plus(p, [0, 1, 0]))),
            Node::Below(s) => s.has(blocks.get(plus(p, [0, -1, 0]))),
            Node::Near(r, s) => {
                let shape = crate::tools::brush::Shape::Sphere;
                (-r..=*r).any(|y| (-r..=*r).any(|z| (-r..=*r).any(|x| shape.has([x, y, z], *r) && s.has(blocks.get(plus(p, [x, y, z]))))))
            }
            Node::Neighbour(s) => SIDES.iter().any(|d| s.has(blocks.get(plus(p, *d)))),
            Node::Adjacent(s) => SIDES[2..].iter().any(|d| s.has(blocks.get(plus(p, *d)))),
            Node::Y(how, y) => how.test(p[1], *y),
            Node::Angle(at, range) => slope(blocks, states, p).is_some_and(|a| (a - at).abs() <= *range),
            Node::Slope(how, at) => slope(blocks, states, p).is_some_and(|a| how.test(a.round() as i32, *at)),
            Node::Selection => SELECTION.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(p)),
            Node::Sky => blocks.top(p[0], p[2]).is_none_or(|y| p[1] >= y),
            Node::Surface => surface(blocks, states, p),
            Node::Part(part) => part.test(blocks, states, p),
            Node::Random(part, seed) => noise::white(p, u64::from(*seed) ^ APART) * 100.0 < *part as f32,
            Node::Patches(size, part, seed) => {
                let size = f64::from((*size).max(1)) * 1.6;
                crate::mix::even(noise::simplex(p.map(|v| f64::from(v) / size), u64::from(*seed) ^ APART)) * 100.0 < *part as f32
            }
            Node::Lua(c) => c.test(blocks, states, p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::blocks::Blocks;
    use crate::world::AIR;
    use crate::world::states::sample;
    /// Stone below y 0, a stair on it at 5 0 5, stone roof at y 20 where x is negative.
    struct World;
    impl Blocks for World {
        fn get(&self, p: P) -> u32 {
            if p[1] < 0 || p[1] == 20 && p[0] < 0 { 1 } else if p == [5, 0, 5] { 3 } else { AIR }
        }
        fn section(&self, s: P, out: &mut [u32; 4096]) -> bool {
            (0..4096).for_each(|i| out[i] = self.get(crate::world::block_at(s, i)));
            s[1].abs() < 8
        }
    }
    fn test(text: &str, p: P) -> bool {
        let mut s = sample();
        s.tags.insert("minecraft:stairs".into(), vec![2, 3]);
        let s = Arc::new(s);
        let node = Node::parse(text, &s).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(Node::parse(&node.text(), &s).as_ref(), Ok(&node), "{}", node.text());
        node.test(&mut Reader::new(&World), &s, p)
    }
    #[test]
    fn conditions() {
        for (text, yes, no) in [
            ("block = stone", [0, -1, 0], [0, 0, 0]),
            ("block=(#stairs, stone)", [5, 0, 5], [0, 0, 0]),
            ("block = oak_stairs[half=bottom]", [5, 0, 5], [0, -1, 0]),
            ("block != stone", [5, 0, 5], [0, -1, 0]),
            ("above = oak_stairs", [5, -1, 5], [4, -1, 5]),
            ("below = stone", [0, 0, 0], [0, 1, 0]),
            ("near(3) = #minecraft:stairs", [5, 0, 8], [5, 0, 9]),
            ("neighbour = oak_stairs", [5, -1, 5], [5, -1, 4]),
            ("adjacent = oak_stairs", [5, 0, 4], [5, -1, 5]),
            ("y >= -1", [0, -1, 0], [0, -2, 0]),
            ("angle(0, 10) surface", [0, -1, 0], [0, -2, 0]),
            ("offset(0,-1,0){ surface }", [0, 0, 0], [0, -1, 0]),
            ("slope <= 5 & block = stone", [0, -1, 0], [0, -4, 0]),
            ("block = @air", [0, 0, 0], [0, -1, 0]),
            ("block = (@solid, @liquid)", [0, -1, 0], [0, 0, 0]),
            ("above = @stairs", [5, -1, 5], [4, -1, 5]),
            ("top", [0, -1, 0], [0, -2, 0]),
            ("top", [-3, 20, 0], [0, 20, 0]),
            ("underside", [-3, 20, 0], [0, -1, 0]),
            ("wall", [-1, 20, 0], [-2, 20, 0]),
            ("edge", [-1, 20, 0], [-2, 20, 0]),
            ("nook", [5, 0, 4], [3, 0, 4]),
            ("random(100, 7)", [9, 9, 9], [9, 9, 9]),
            ("patches(6, 100)", [9, 9, 9], [9, 9, 9]),
            ("sky", [3, 5, 0], [-3, 5, 0]),
            ("sky & surface", [3, -1, 0], [-3, -1, 0]),
            ("y < 0 & !(block = air | y < -5)", [0, -3, 0], [0, -7, 0]),
            ("or{ y = 4, and{ y = 5; surface } }", [0, 4, 0], [0, 5, 0]),
            ("not{ y > 4 }", [0, 4, 0], [0, 5, 0]),
            ("block = stone or block = air and y < 3", [0, 2, 0], [0, 3, 0]),
        ] {
            assert!(test(text, yes), "{text} at {yes:?}");
            if yes == no {
                continue;
            }
            assert!(!test(text, no), "{text} not at {no:?}");
        }
    }
    #[test]
    fn errors_name_the_place() {
        let s = Arc::new(sample());
        for (text, part) in [("block = foo", "foo"), ("y >", "number"), ("surface }", "}"), ("blob = air", "blob"), ("near = air", "("), ("block = #x", "#x"), ("block = @x", "@x"), ("random()", "number"), ("slope 4", "comparison"), ("offset(1,2){surface}", ","), ("", "empty")] {
            let e = Node::parse(text, &s).unwrap_err();
            assert!(e.contains(part), "{text}: {e}");
        }
    }
    #[test]
    fn chance_belongs_to_the_place_and_keeps_its_share() {
        let s = Arc::new(sample());
        for text in ["random(30)", "patches(6, 30)", "random(30, 8)", "patches(6, 30, 8)"] {
            let n = Node::parse(text, &s).unwrap();
            assert_eq!(n.text(), text);
            let mut r = Reader::new(&World);
            let all: Vec<bool> = (0..64_000).map(|i| n.test(&mut r, &s, [i % 40 * 3, i / 40 % 40 * 3, i / 1600 * 3])).collect();
            let part = all.iter().filter(|b| **b).count() as f32 / all.len() as f32;
            assert!((part - 0.3).abs() < 0.05, "{text}: {part}");
            assert_eq!(n.test(&mut r, &s, [3, 0, 0]), all[1]);
        }
    }
    #[test]
    fn quick_questions_come_first_and_change_nothing() {
        let s = Arc::new(sample());
        let n = Node::parse("near(3) = oak_stairs, or{ slope <= 20, y > 2 }, surface, block = stone, y <= 64", &s).unwrap();
        let q = n.clone().quick();
        assert_eq!(q.text(), "and{ y <= 64, block = stone, surface, or{ y > 2, slope <= 20 }, near(3) = oak_stairs }");
        let mut r = Reader::new(&World);
        for p in (0..4000).map(|i| [i % 20 - 4, i / 20 % 10 - 5, i / 200 - 4]) {
            assert_eq!(n.test(&mut r, &s, p), q.test(&mut r, &s, p), "{p:?}");
        }
    }
    #[test]
    fn a_million_blocks_are_quick() {
        let s = Arc::new(sample());
        for text in ["block = stone & surface & y >= -3", "edge", "random(30) & top", "patches(6, 40)", "block = stone & slope <= 20", "!(near(3) = oak_stairs) & surface"] {
            let (n, mut r) = (Node::parse(text, &s).unwrap().quick(), Reader::new(&World));
            let t = std::time::Instant::now();
            let n = (0..1_000_000).filter(|i| n.test(&mut r, &s, [i % 100, i / 10_000 - 50, i / 100 % 100])).count();
            println!("MS a million blocks, {text}: {:.0} ({n})", t.elapsed().as_secs_f64() * 1000.0);
        }
    }
}
