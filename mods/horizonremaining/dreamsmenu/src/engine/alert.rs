// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! An animal hit by snowballs: it flinches, shakes the snow off, and in the end runs and hides.
use super::fnr_dreams_throw::Ground;
use glam::Vec3;
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap, VecDeque}, f32::consts::PI};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Startled,
    Shaking,
    Fleeing,
    Hidden,
    Returning,
}

const SHAKE_TIME: f32 = 1.3;
/// A hidden animal peeks out this often, for the last `PEEK_TIME` of it.
const PEEK_PERIOD: f32 = 3.4;
const PEEK_TIME: f32 = 1.1;

pub struct Alert {
    hits: VecDeque<f32>,
    state: State,
    changed: Option<State>,
    clock: f32,
    time: f32,
    /// Since the last ball came near, and since the last one hit.
    quiet: f32,
    since_hit: f32,
    flee_next: bool,
}

impl Default for Alert {
    fn default() -> Self {
        Self {
            hits: VecDeque::new(),
            state: State::Idle,
            changed: None,
            clock: 0.0,
            time: 0.0,
            quiet: f32::MAX / 2.0,
            since_hit: f32::MAX / 2.0,
            flee_next: false,
        }
    }
}

impl Alert {
    pub fn state(&self) -> State {
        self.state
    }
    pub fn time(&self) -> f32 {
        self.time
    }
    pub fn active(&self) -> bool {
        self.state != State::Idle
    }

    pub fn hit(&mut self) {
        self.hits.push_back(self.clock);
        while self.hits.front().is_some_and(|t| self.clock - t > 12.0) {
            self.hits.pop_front();
        }
        (self.quiet, self.since_hit) = (0.0, 0.0);
        match self.state {
            State::Idle | State::Startled | State::Shaking => {
                self.flee_next |= self.hits.len() >= 3;
                self.enter(State::Startled);
            }
            State::Returning => {
                self.flee_next = true;
                self.enter(State::Startled);
            }
            State::Fleeing | State::Hidden => {}
        }
    }

    pub fn provoke(&mut self) {
        self.quiet = 0.0;
    }

    pub fn update(&mut self, dt: f32) {
        for t in [&mut self.clock, &mut self.time, &mut self.quiet, &mut self.since_hit] {
            *t += dt;
        }
        match self.state {
            State::Startled if self.time >= 0.4 => {
                if std::mem::take(&mut self.flee_next) {
                    self.hits.clear();
                    self.enter(State::Fleeing);
                } else {
                    self.enter(State::Shaking);
                }
            }
            State::Shaking if self.time >= SHAKE_TIME => self.enter(State::Idle),
            State::Hidden if self.time >= 1.5 && self.quiet >= 5.0 => self.enter(State::Returning),
            _ => {}
        }
    }

    /// It is where it ran to, or could not run.
    pub fn arrived(&mut self) {
        match self.state {
            State::Fleeing => self.enter(State::Hidden),
            State::Returning => self.enter(State::Idle),
            _ => {}
        }
    }

    pub fn take_change(&mut self) -> Option<State> {
        self.changed.take()
    }

    pub fn flinch(&self) -> f32 {
        let left = (1.0 - self.since_hit / 0.45).max(0.0);
        left * left
    }

    pub fn shake(&self) -> f32 {
        if self.state != State::Shaking {
            return 0.0;
        }
        (self.time / 0.12).min((SHAKE_TIME - self.time) / 0.45).clamp(0.0, 1.0)
    }

    /// How far a hidden animal has its head out.
    pub fn peek(&self) -> f32 {
        if self.state != State::Hidden || self.time < 1.0 || self.since_hit <= 0.7 {
            return 0.0;
        }
        let t = ((self.time - 1.0) % PEEK_PERIOD - (PEEK_PERIOD - PEEK_TIME)) / PEEK_TIME;
        if t > 0.0 { (t.min(1.0) * PI).sin() } else { 0.0 }
    }

    fn enter(&mut self, next: State) {
        (self.state, self.changed, self.time) = (next, Some(next), 0.0);
    }
}

/// How far from its start a way may lead, in blocks.
const RADIUS: i32 = 24;

type Cell = [i32; 2];

fn cell(p: Vec3) -> Cell {
    [p.x.floor() as i32, p.z.floor() as i32]
}
fn middle([x, z]: Cell) -> Vec3 {
    Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5)
}

/// Every place an animal can walk to, nearest first.
struct Flood {
    order: Vec<Cell>,
    from: HashMap<Cell, Cell>,
}

impl Flood {
    fn new(walkable: &dyn Fn(Cell) -> bool, start: Cell, farthest: f32) -> Self {
        const STEPS: [Cell; 8] = [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];
        let mut cost = HashMap::from([(start, 0)]);
        let mut from = HashMap::new();
        let mut order = Vec::new();
        // Whole numbers, a ten-thousandth of a block each, so they can be sorted.
        let farthest = (farthest * 10_000.0) as u32;
        let mut queue = BinaryHeap::from([(Reverse(0), Reverse(0), start)]);
        let mut turn = 0;
        while let Some((Reverse(so_far), _, at @ [x, z])) = queue.pop() {
            if so_far > cost[&at] {
                continue;
            }
            order.push(at);
            for [dx, dz] in STEPS {
                let next = [x + dx, z + dz];
                let near = (next[0] - start[0]).abs() <= RADIUS && (next[1] - start[1]).abs() <= RADIUS;
                if !near || !walkable(next) {
                    continue;
                }
                let diagonal = dx != 0 && dz != 0;
                if diagonal && !(walkable([x + dx, z]) && walkable([x, z + dz])) {
                    continue;
                }
                let c = so_far + if diagonal { 14_142 } else { 10_000 };
                if c <= farthest && cost.get(&next).is_none_or(|&known| c < known) {
                    cost.insert(next, c);
                    from.insert(next, at);
                    turn += 1;
                    queue.push((Reverse(c), Reverse(turn), next));
                }
            }
        }
        Self { order, from }
    }

    fn way(&self, walkable: &dyn Fn(Cell) -> bool, to: Cell, exact: Option<Vec3>) -> Vec<Vec3> {
        let mut raw: Vec<Vec3> = std::iter::successors(Some(to), |at| self.from.get(at).copied()).map(middle).collect();
        raw.reverse();
        if let (Some(last), Some(exact)) = (raw.last_mut(), exact) {
            *last = exact.with_y(0.0);
        }
        if raw.len() <= 1 {
            return raw;
        }
        // Straight on for as long as nothing is in the way.
        let mut out = Vec::new();
        let mut i = 0;
        while i < raw.len() - 1 {
            let j = (i + 2..raw.len()).rev().find(|&j| clear(walkable, raw[i], raw[j])).unwrap_or(i + 1);
            out.push(raw[j]);
            i = j;
        }
        out
    }
}

/// Whether an animal can walk straight from `a` to `b`.
fn clear(walkable: &dyn Fn(Cell) -> bool, a: Vec3, b: Vec3) -> bool {
    let way = b - a;
    let length = way.length();
    if length < 1.0e-4 {
        return true;
    }
    let side = Vec3::new(-way.z, 0.0, way.x) / length * 0.32;
    let steps = ((length / 0.12).ceil() as i32).max(1);
    (0..=steps).all(|i| {
        let p = a + way * (i as f32 / steps as f32);
        [p, p + side, p - side].into_iter().all(|p| walkable(cell(p)))
    })
}

fn nearest_walkable(walkable: &dyn Fn(Cell) -> bool, p: Vec3) -> Option<Cell> {
    let [x, z] = cell(p);
    let near = (-2..=2).flat_map(|dx| (-2..=2).map(move |dz| [x + dx, z + dz]));
    near.filter(|&c| walkable(c))
        .min_by(|&a, &b| middle(a).distance_squared(p.with_y(0.0)).total_cmp(&middle(b).distance_squared(p.with_y(0.0))))
}

/// The way from one place to another.
pub fn find(walkable: &dyn Fn(Cell) -> bool, start: Vec3, goal: Vec3, farthest: f32) -> Option<Vec<Vec3>> {
    let [from, to] = [nearest_walkable(walkable, start)?, nearest_walkable(walkable, goal)?];
    let flood = Flood::new(walkable, from, farthest);
    (flood.from.contains_key(&to) || from == to).then(|| flood.way(walkable, to, walkable(cell(goal)).then_some(goal)))
}

/// The way to the nearest place the thrower at `feet` can't see.
pub fn hide(walkable: &dyn Fn(Cell) -> bool, ground: &Ground, animal: Vec3, feet: Vec3, fire: Vec3) -> Option<Vec<Vec3>> {
    let thrower = feet + Vec3::Y * 1.1;
    let flood = Flood::new(walkable, nearest_walkable(walkable, animal)?, 14.0);
    let away = |spot: Vec3, from: Vec3| spot.distance(from.with_y(0.0)) >= 1.3;
    let spot = flood.order.iter().copied().find(|&c| {
        let spot = middle(c);
        away(spot, feet) && away(spot, fire) && [0.2, 0.6].into_iter().all(|h| covered(ground, thrower, spot.with_y(h)))
    })?;
    Some(flood.way(walkable, spot, None))
}

fn covered(ground: &Ground, from: Vec3, to: Vec3) -> bool {
    let way = to - from;
    let length = way.length();
    let steps = ((length / 0.15).ceil() as i32).max(2);
    (1..steps).map(|i| i as f32 / steps as f32).any(|t| length * t > 0.3 && length * (1.0 - t) > 0.4 && ground.solid(from + way * t))
}
