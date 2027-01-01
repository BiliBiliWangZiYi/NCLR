//! Client: outlines in the world of what a GPS station still needs, around the computer whose GPS window asks for
//! them. They stay when its screen is closed, and follow what is placed. Nothing but `tick` and `draw` needs the game.

use std::sync::Mutex;

use mod_api::{ClientHost, WorldDepth, WorldDrawContext, WorldLine, WorldQuad, WorldText};

type Pos = [i32; 3];

/// The computer to build around, and the window that asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Station {
    pub computer: u32,
    pub window: i32,
    pub at: Pos,
    /// Which way its screen looks, along x and z.
    pub front: [i32; 2],
}

/// What is in a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Free,
    Computer,
    Turtle,
    Modem,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ghost {
    Computer,
    Modem,
    /// Something else is where a computer goes.
    InTheWay,
}

#[derive(Default)]
struct State {
    station: Option<Station>,
    dimension: String,
    ghosts: Vec<(Pos, Ghost)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(STATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// A window's map came: it asks for outlines, or no longer does.
pub fn ask(computer: u32, window: i32, station: Option<Station>, dimension: &str) {
    with(|s| {
        if station.is_some() {
            (s.station, s.dimension) = (station, dimension.to_string());
        } else if s.station.is_some_and(|o| o.computer == computer && o.window == window) {
            *s = State::default();
        }
    });
}

/// The windows a computer has now, none if its desktop went: the outlines go with theirs.
pub fn windows(computer: u32, open: impl Fn(i32) -> bool) {
    with(|s| {
        if s.station.is_some_and(|o| o.computer == computer && !open(o.window)) {
            *s = State::default();
        }
    });
}

fn plus(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
const AROUND: [Pos; 6] = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]];

/// What to show: where computers go, and a modem for those already there that have none. One modem serves every
/// computer it touches, so it goes where it touches most.
fn missing(block: impl Fn(Pos) -> Block, at: Pos, [fx, fz]: [i32; 2]) -> Vec<(Pos, Ghost)> {
    if block(at) != Block::Computer {
        return Vec::new();
    }
    let has = |p: Pos| matches!(block(p), Block::Computer | Block::Turtle);
    let sides = [plus(at, [fz, 0, -fx]), plus(at, [-fz, 0, fx])];
    let beside = sides.into_iter().find(|p| has(*p)).or_else(|| sides.into_iter().find(|p| block(*p) == Block::Free)).unwrap_or(sides[0]);
    let spots = [plus(at, [0, 1, 0]), plus(at, [-fx, 0, -fz]), beside];
    let mut out: Vec<_> = spots
        .into_iter()
        .filter(|p| !has(*p))
        .map(|p| (p, if block(p) == Block::Free { Ghost::Computer } else { Ghost::InTheWay }))
        .collect();
    let all = [at, spots[0], spots[1], spots[2]];
    let touches = |a: Pos, b: Pos| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>() == 1;
    let mut lacking: Vec<Pos> =
        all.into_iter().filter(|p| block(*p) == Block::Computer && !AROUND.iter().any(|d| block(plus(*p, *d)) == Block::Modem)).collect();
    while !lacking.is_empty() {
        let mut best: Option<(usize, Pos)> = None;
        for p in lacking.iter().flat_map(|c| AROUND.map(|d| plus(*c, d))) {
            // Not where a computer goes, and not over a screen.
            if block(p) != Block::Free || all.contains(&p) || all.iter().any(|c| plus(*c, [fx, 0, fz]) == p) {
                continue;
            }
            let serves = lacking.iter().filter(|c| touches(**c, p)).count();
            if best.is_none_or(|(n, _)| serves > n) {
                best = Some((serves, p));
            }
        }
        let Some((_, p)) = best else { break };
        out.push((p, Ghost::Modem));
        lacking.retain(|c| !touches(*c, p));
    }
    out
}

fn kind(state: &str) -> Block {
    match state.split('[').next().unwrap_or("") {
        "mainframe:computer" => Block::Computer,
        "mainframe:turtle" => Block::Turtle,
        "mainframe:wireless_modem" => Block::Modem,
        // What a block is placed over.
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:water" | "minecraft:short_grass" | "minecraft:tall_grass"
        | "minecraft:fern" | "minecraft:large_fern" | "minecraft:dead_bush" | "minecraft:vine" | "minecraft:snow" => Block::Free,
        _ => Block::Other,
    }
}

/// Once a client tick: look at the blocks there.
pub fn tick(host: &dyn ClientHost) {
    with(|s| {
        let Some(station) = s.station else { return };
        let Some(level) = host.level(host.dimension()) else {
            *s = State::default();
            return;
        };
        let block = |p: Pos| -> Block {
            let state = level.block_state(host, p).and_then(|b| host.block_state_string(b));
            state.map_or(Block::Other, |b| kind(b.as_ref()))
        };
        s.ghosts = if host.dimension() == s.dimension { missing(block, station.at, station.front) } else { Vec::new() };
    });
}

/// The corners of a box, and the sides and edges between them.
fn corners(p: Pos, from: f64, to: f64) -> [[f64; 3]; 8] {
    std::array::from_fn(|n| std::array::from_fn(|i| f64::from(p[i]) + if n >> i & 1 == 1 { to } else { from }))
}
const FACES: [[usize; 4]; 6] = [[2, 0, 1, 3], [6, 4, 5, 7], [0, 4, 5, 1], [2, 6, 7, 3], [0, 4, 6, 2], [1, 5, 7, 3]];
const EDGES: [[usize; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];

/// The outlines, over the world.
pub fn draw(draw: &mut dyn WorldDrawContext, time: f64) {
    with(|s| {
        // It breathes.
        let beat = ((time / 10.0).sin() * 0.5 + 0.5) as f32;
        for (at, ghost) in &s.ghosts {
            let (colour, from, to, name) = match ghost {
                Ghost::Computer => (0xE7_9A72, 0.02, 0.98, "Computer or turtle"),
                Ghost::Modem => (0x7C_BBAA, 0.2, 0.8, "Wireless modem"),
                Ghost::InTheWay => (0xE0_4A3C, -0.01, 1.01, "In the way"),
            };
            let shade = |alpha: f32| (alpha as u32) << 24 | colour;
            let c = corners(*at, from, to);
            let quads = FACES.map(|f| WorldQuad::new(f.map(|n| c[n]), shade(40.0 + 45.0 * beat), WorldDepth::Tested));
            let _ = draw.quads(&quads);
            for (depth, alpha) in [(WorldDepth::ThroughWalls, 70.0), (WorldDepth::Tested, 235.0)] {
                let _ = draw.lines(&EDGES.map(|[a, b]| WorldLine::new(c[a], c[b], shade(alpha), 3.0, depth)));
            }
            let middle = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5, f64::from(at[2]) + 0.5];
            let _ = draw.text(&WorldText::new(middle, name, 0xFFFF_FFFF, WorldDepth::ThroughWalls).scale(0.6).background());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const AT: Pos = [0, 64, 0];
    /// Looking north, over ground.
    fn show(blocks: &[(Pos, Block)]) -> Vec<(Pos, Ghost)> {
        let blocks: HashMap<_, _> = blocks.iter().copied().collect();
        let block = |p: Pos| blocks.get(&p).copied().unwrap_or(if p[1] < 64 { Block::Other } else { Block::Free });
        missing(block, AT, [0, -1])
    }

    #[test]
    fn a_station_is_shown_piece_by_piece() {
        let computer = (AT, Block::Computer);
        let places = |all: &[(Pos, Ghost)], what| all.iter().filter(|g| g.1 == what).map(|g| g.0).collect::<Vec<_>>();
        let first = show(&[computer]);
        assert_eq!(places(&first, Ghost::Computer), [[0, 65, 0], [0, 64, 1], [-1, 64, 0]], "above, behind and beside");
        assert_eq!(places(&first, Ghost::Modem).len(), 1);
        // Three computers in place: two modems do for the four, none of them over a screen.
        let mut blocks = vec![computer, ([0, 65, 0], Block::Computer), ([0, 64, 1], Block::Computer), ([1, 64, 0], Block::Computer)];
        let then = show(&blocks);
        assert!(places(&then, Ghost::Computer).is_empty(), "either side does");
        let modems = places(&then, Ghost::Modem);
        assert!(modems.len() <= 3 && modems.iter().all(|p| p[2] >= 0 && p[1] >= 64), "{modems:?}");
        blocks.extend(modems.into_iter().map(|p| (p, Block::Modem)));
        assert_eq!(show(&blocks), [], "with them it's done");
        assert_eq!(show(&[]), [], "the computer has gone");
    }

    #[test]
    fn turtles_bring_their_own_modem_and_stone_is_in_the_way() {
        let all = [(AT, Block::Computer), ([0, 65, 0], Block::Turtle), ([0, 64, 1], Block::Other), ([-1, 64, 0], Block::Other), ([1, 65, 0], Block::Modem), ([0, 64, -1], Block::Modem)];
        assert_eq!(show(&all), [([0, 64, 1], Ghost::InTheWay), ([1, 64, 0], Ghost::Computer)]);
    }
}
