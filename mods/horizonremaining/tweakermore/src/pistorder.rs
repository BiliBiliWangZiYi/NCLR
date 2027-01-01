//! `impl/features/pistorder`: the order in which a piston moves its blocks, shown on them.
use std::sync::Mutex;

use crate::flags::{message, number, on};
use crate::info_view;

type Pos = [i32; 3];

const DIRECTIONS: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const RED: u32 = 0xff_5555;
const DARK_RED: u32 = 0xaa_0000;

/// The client's level, as `PistonStructureResolver` asks for it.
pub trait Level {
    /// The state's id; `None` for air.
    fn state(&self, pos: Pos) -> Option<u32>;
    /// `PistonBaseBlock.isPushable`.
    fn pushable(&self, state: Option<u32>, pos: Pos, direction: Pos, destroy: bool, connection: Pos) -> bool;
    fn slime(&self, state: u32) -> bool;
    fn honey(&self, state: u32) -> bool;
    /// `PushReaction.DESTROY`.
    fn popped(&self, state: u32) -> bool;
}

fn step(p: Pos, d: Pos, n: i32) -> Pos {
    std::array::from_fn(|i| p[i] + d[i] * n)
}

/// `PistonStructureResolver`, with blocks taken for air and any push limit.
struct Resolver<'a> {
    level: &'a dyn Level,
    air: Vec<Pos>,
    limit: usize,
    piston: Pos,
    push: Pos,
    to_push: Vec<Pos>,
    to_destroy: Vec<Pos>,
    immovable: Option<Pos>,
}

impl Resolver<'_> {
    fn state(&self, p: Pos) -> Option<u32> {
        if self.air.contains(&p) { None } else { self.level.state(p) }
    }

    fn sticky(&self, s: Option<u32>) -> bool {
        s.is_some_and(|s| self.level.slime(s) || self.level.honey(s))
    }

    fn sticks(&self, a: Option<u32>, b: Option<u32>) -> bool {
        let (Some(x), Some(y)) = (a, b) else { return self.sticky(a) || self.sticky(b) };
        let l = self.level;
        !(l.honey(x) && l.slime(y) || l.slime(x) && l.honey(y)) && (self.sticky(a) || self.sticky(b))
    }

    fn resolve(&mut self, facing: Pos, extending: bool) -> bool {
        self.to_push.clear();
        self.to_destroy.clear();
        self.immovable = None;
        let start = step(self.piston, facing, if extending { 1 } else { 2 });
        let next = self.state(start);
        if !self.level.pushable(next, start, self.push, false, facing) {
            if extending && next.is_some_and(|s| self.level.popped(s)) {
                self.to_destroy.push(start);
                return true;
            }
            self.immovable = Some(start);
            return false;
        }
        if !self.line(start, self.push) {
            return false;
        }
        let mut i = 0;
        while i < self.to_push.len() {
            let p = self.to_push[i];
            if self.sticky(self.state(p)) && !self.branches(p) {
                return false;
            }
            i += 1;
        }
        true
    }

    fn line(&mut self, start: Pos, direction: Pos) -> bool {
        let push = self.push;
        let back = push.map(|v| -v);
        let mut next = self.state(start);
        if next.is_none()
            || !self.level.pushable(next, start, push, false, direction)
            || start == self.piston
            || self.to_push.contains(&start)
        {
            return true;
        }
        let mut count = 1;
        if count + self.to_push.len() > self.limit {
            return false;
        }
        while self.sticky(next) {
            let p = step(start, back, count as i32);
            let previous = next;
            next = self.state(p);
            if next.is_none() || !self.sticks(previous, next) || !self.level.pushable(next, p, push, false, back) || p == self.piston {
                break;
            }
            count += 1;
            if count + self.to_push.len() > self.limit {
                return false;
            }
        }
        for i in (0..count).rev() {
            self.to_push.push(step(start, back, i as i32));
        }
        let mut added = count;
        for i in 1.. {
            let p = step(start, push, i);
            if let Some(collision) = self.to_push.iter().position(|q| *q == p) {
                // `reorderListAtCollision`.
                let split = self.to_push.len() - added;
                self.to_push[collision..].rotate_left(split - collision);
                for j in 0..=collision + added {
                    let Some(q) = self.to_push.get(j).copied() else { break };
                    if self.sticky(self.state(q)) && !self.branches(q) {
                        return false;
                    }
                }
                return true;
            }
            next = self.state(p);
            let Some(state) = next else { return true };
            if !self.level.pushable(next, p, push, true, push) || p == self.piston {
                self.immovable = Some(p);
                return false;
            }
            if self.level.popped(state) {
                self.to_destroy.push(p);
                return true;
            }
            if self.to_push.len() >= self.limit {
                return false;
            }
            self.to_push.push(p);
            added += 1;
        }
        true
    }

    fn branches(&mut self, from: Pos) -> bool {
        let state = self.state(from);
        for d in DIRECTIONS {
            let along = (0..3).any(|i| d[i] != 0 && self.push[i] != 0);
            if !along {
                let p = step(from, d, 1);
                if self.sticks(self.state(p), state) && !self.line(p, d) {
                    return false;
                }
            }
        }
        true
    }
}

/// `PistorderDisplay`.
struct Display {
    piston: Pos,
    state: u32,
    facing: Pos,
    sticky: bool,
    push: bool,
    indirect: bool,
    color: u32,
    moved: Vec<Pos>,
    broken: Vec<Pos>,
    success: bool,
    immovable: Option<Pos>,
}

/// A piston clicked on: its state, where it faces.
#[derive(Clone, Copy)]
pub struct Piston {
    pub pos: Pos,
    pub state: u32,
    pub facing: Pos,
    pub sticky: bool,
    pub extended: bool,
}

/// `java.util.Random.nextInt(0x50)`.
fn random(seed: &mut i64) -> u32 {
    loop {
        *seed = seed.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & ((1 << 48) - 1);
        let u = (*seed >> 17) as i32;
        let r = u % 0x50;
        if u.wrapping_sub(r).wrapping_add(0x4f) >= 0 {
            return r as u32;
        }
    }
}

impl Display {
    fn new(p: Piston, level: &dyn Level) -> Self {
        let [x, y, z] = p.pos;
        let hash = y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x);
        let mut seed = (i64::from(hash) ^ 0x5_DEEC_E66D) & ((1 << 48) - 1);
        let color = (0..3).map(|i| (random(&mut seed) + 0xaf) << (8 * i)).sum();
        let mut d = Display {
            piston: p.pos,
            state: p.state,
            facing: p.facing,
            sticky: p.sticky,
            push: !p.extended,
            indirect: false,
            color,
            moved: Vec::new(),
            broken: Vec::new(),
            success: false,
            immovable: None,
        };
        d.refresh(level);
        d
    }

    /// `refreshInformation` and `analyze`.
    fn refresh(&mut self, level: &dyn Level) {
        let moved = self.indirect && !self.sticky;
        let piston = if moved { step(self.piston, self.facing, 1) } else { self.piston };
        let mut air = Vec::new();
        if moved {
            air.push(self.piston);
        }
        if !self.push {
            air.push(step(piston, self.facing, 1));
        }
        let push = if self.push { self.facing } else { self.facing.map(|v| -v) };
        let mut r = Resolver { level, air, limit: 12, piston, push, to_push: Vec::new(), to_destroy: Vec::new(), immovable: None };
        self.success = r.resolve(self.facing, self.push);
        if !self.success {
            r.limit = r.limit.max(number("pistorderMaxSimulationPushLimit") as usize);
            r.resolve(self.facing, self.push);
        }
        r.to_push.reverse();
        r.to_destroy.reverse();
        (self.moved, self.broken, self.immovable) = (r.to_push, r.to_destroy, r.immovable);
    }

    /// `onClick`: whether it stays.
    fn clicked(&mut self, level: &dyn Level) -> bool {
        let front = |n| level.state(step(self.piston, self.facing, n));
        if self.indirect || front(1).is_some() || front(2).is_none() {
            return false;
        }
        if self.sticky {
            self.push = false;
        }
        self.indirect = true;
        self.refresh(level);
        true
    }

    fn labels(&self, out: &mut Vec<info_view::Label>) {
        let mark = if self.success { "\u{a7}a\u{221a}" } else { "\u{a7}c\u{d7}" };
        let action = if self.push { "Push" } else { "Retract" };
        let head = [format!("\u{a7}6{action} {mark}"), format!("{}\u{a7}6 blocks", self.moved.len())];
        out.push(label(self.piston, head.to_vec(), self.color));
        for (i, p) in self.moved.iter().enumerate() {
            out.push(label(*p, vec![(i + 1).to_string()], self.color));
        }
        for (i, p) in self.broken.iter().enumerate() {
            out.push(label(*p, vec![(i + 1).to_string()], RED));
        }
        if let Some(p) = self.immovable {
            out.push(label(p, vec!["\u{d7}".into()], DARK_RED));
        }
    }
}

fn label(pos: Pos, rows: Vec<String>, color: u32) -> info_view::Label {
    let alpha = (255.0 * number("pistorderTextAlpha")) as u32;
    info_view::Label::plain(pos, rows, number("pistorderTextScale"), color & 0xff_ffff | alpha << 24, on("pistorderTextShadow"))
}

static DISPLAYS: Mutex<(u64, Vec<Display>)> = Mutex::new((0, Vec::new()));

fn displays() -> std::sync::MutexGuard<'static, (u64, Vec<Display>)> {
    DISPLAYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `onPlayerRightClickBlockWithMainHand`, on a piston with an empty hand: whether it counts.
pub fn click(level: &dyn Level, p: Piston) -> bool {
    if p.extended && !p.sticky {
        return false;
    }
    let mut all = displays();
    match all.1.iter().position(|d| d.piston == p.pos) {
        Some(i) => {
            if !all.1[i].clicked(level) {
                all.1.remove(i);
            }
        }
        None => all.1.push(Display::new(p, level)),
    }
    true
}

/// Once a client tick. `world` tells the levels apart; `loaded` whether a block's chunk is there.
pub fn tick(level: &dyn Level, world: u64, player: [f64; 3], loaded: &dyn Fn(Pos) -> bool) {
    let mut all = displays();
    if !on("pistorder") || all.0 != world {
        all.1.clear();
        all.0 = world;
    }
    all.1.retain(|d| !loaded(d.piston) || level.state(d.piston) == Some(d.state));
    if on("pistorderDynamicallyInfoUpdate") {
        for d in &mut all.1 {
            d.refresh(level);
        }
    }
    let mut out = Vec::new();
    for d in &all.1 {
        d.labels(&mut out);
    }
    info_view::show_pistons(out, player, number("pistorderMaxRenderDistance"));
}

/// `clearDisplay`.
pub fn clear() {
    if on("pistorder") {
        message("Pistorder information display cleared".into());
        displays().1.clear();
    }
}
