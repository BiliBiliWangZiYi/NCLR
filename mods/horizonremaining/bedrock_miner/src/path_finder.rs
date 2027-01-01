//! `automine/PathFinder.kt`: A* over the blocks one can stand in.
use std::collections::{HashMap, HashSet, VecDeque};

use crate::mc::{Pos, V3, above, below};

const MAX_NODES: usize = 3200;
const HORIZONTAL_LIMIT: i32 = 28;
const UP_LIMIT: i32 = 8;
const DOWN_LIMIT: i32 = 10;
const CARDINALS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONALS: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// Whether a block has no collision (`PlayerMover.isPassable`).
pub type Open<'a> = &'a dyn Fn(Pos) -> bool;

/// Where to, and what counts as there.
#[derive(Clone, Copy)]
pub struct Goal {
    pub at: V3,
    pub radius: f64,
    pub vertical: f64,
    pub max_drop: i32,
}

pub struct Path {
    pub waypoints: Vec<Pos>,
    pub reached: bool,
}

/// `java.util.PriorityQueue`, which decides between equal costs.
#[derive(Default)]
struct Queue(Vec<(Pos, f64)>);

impl Queue {
    fn add(&mut self, e: (Pos, f64)) {
        self.0.push(e);
        let mut k = self.0.len() - 1;
        while k > 0 {
            let parent = (k - 1) / 2;
            if e.1 >= self.0[parent].1 {
                break;
            }
            self.0.swap(k, parent);
            k = parent;
        }
    }
    fn poll(&mut self) -> Option<Pos> {
        let last = self.0.pop()?;
        let Some(first) = self.0.first().copied() else { return Some(last.0) };
        self.0[0] = last;
        let (mut k, n) = (0, self.0.len());
        while k < n / 2 {
            let mut child = 2 * k + 1;
            if child + 1 < n && self.0[child].1 > self.0[child + 1].1 {
                child += 1;
            }
            if last.1 <= self.0[child].1 {
                break;
            }
            self.0.swap(k, child);
            k = child;
        }
        Some(first.0)
    }
}

pub fn find(open: Open, start: Pos, goal: Goal, max_nodes: Option<usize>, avoid: &HashSet<Pos>) -> Option<Path> {
    let start = resolve_start(open, start);
    let start_h = heuristic(start, goal.at);
    let mut queue = Queue::default();
    let mut costs = HashMap::from([(start, 0.0)]);
    let mut from = HashMap::new();
    queue.add((start, start_h));
    let (mut best, mut best_h) = (start, start_h);
    for _ in 0..max_nodes.unwrap_or(MAX_NODES) {
        let Some(current) = queue.poll() else { break };
        let cost_here = costs[&current];
        if is_goal(current, goal.at, goal.radius, goal.vertical) {
            return Some(Path { waypoints: reconstruct(&from, current), reached: true });
        }
        let h = heuristic(current, goal.at);
        if h < best_h {
            (best, best_h) = (current, h);
        }
        neighbors(open, start, current, goal.max_drop, &mut |next, cost| {
            let cost = cost_here + cost + if avoid.contains(&next) { 500.0 } else { 0.0 };
            if cost < costs.get(&next).copied().unwrap_or(f64::MAX) {
                costs.insert(next, cost);
                from.insert(next, current);
                queue.add((next, cost + heuristic(next, goal.at)));
            }
        });
    }
    (best != start && best_h < start_h - 0.6).then(|| Path { waypoints: reconstruct(&from, best), reached: false })
}

/// The cells of a straight walk, or `None` when something is in the way.
pub fn direct_walk(open: Open, start: Pos, goal: Goal, avoid: &HashSet<Pos>) -> Option<Vec<Pos>> {
    let origin = resolve_start(open, start);
    let (sx, sz) = (f64::from(origin[0]) + 0.5, f64::from(origin[2]) + 0.5);
    let (dx, dz) = (goal.at[0] - sx, goal.at[2] - sz);
    let distance = (dx * dx + dz * dz).sqrt();
    if distance > 24.0 {
        return None;
    }
    if distance < 0.9 {
        return Some(Vec::new());
    }
    let steps = ((distance / 0.35).ceil() as i32).max(1);
    let two_high = |p: Pos| open(p) && open(above(p, 1));
    let mut cells = Vec::new();
    let mut last = origin;
    for i in 1..=steps {
        let along = |s: f64, d: f64| (s + d * f64::from(i) / f64::from(steps)).floor() as i32;
        let (cx, cz) = (along(sx, dx), along(sz, dz));
        let y = last[1];
        if cx == last[0] && cz == last[2] {
            continue;
        }
        let diagonal = cx != last[0] && cz != last[2];
        if diagonal && !(two_high([cx, y, last[2]]) && two_high([last[0], y, cz])) {
            return None;
        }
        let mut cell = [cx, y, cz];
        if !is_standable(open, cell) {
            if diagonal {
                return None;
            }
            let up = above(cell, 1);
            if is_standable(open, up) && open(above(last, 2)) {
                cell = up;
            } else {
                if !two_high(cell) {
                    return None;
                }
                let mut probe = cell;
                let mut depth = 0;
                loop {
                    if depth >= goal.max_drop {
                        return None;
                    }
                    if !open(below(probe)) {
                        break;
                    }
                    probe = below(probe);
                    depth += 1;
                }
                if depth >= 2 && is_trap_region(open, probe, 8) {
                    return None;
                }
                cell = probe;
            }
        }
        if avoid.contains(&cell) {
            return None;
        }
        last = cell;
        cells.push(cell);
    }
    is_goal(last, goal.at, goal.radius + 0.35, goal.vertical).then(|| simplify(cells))
}

pub fn can_reach(open: Open, start: Pos, goal: Goal) -> bool {
    find(open, start, goal, Some(900), &HashSet::new()).is_some_and(|p| p.reached)
}

fn is_goal(p: Pos, goal: V3, radius: f64, vertical: f64) -> bool {
    let (dx, dz) = (f64::from(p[0]) + 0.5 - goal[0], f64::from(p[2]) + 0.5 - goal[2]);
    dx * dx + dz * dz <= (radius + 0.25) * (radius + 0.25) && (goal[1] - f64::from(p[1])).abs() < vertical
}

fn heuristic(p: Pos, goal: V3) -> f64 {
    let (dx, dz) = (f64::from(p[0]) + 0.5 - goal[0], f64::from(p[2]) + 0.5 - goal[2]);
    (dx * dx + dz * dz).sqrt() + 0.5 * (f64::from(p[1]) - goal[1]).abs()
}

fn reconstruct(from: &HashMap<Pos, Pos>, end: Pos) -> Vec<Pos> {
    let mut points: Vec<Pos> = std::iter::successors(Some(end), |p| from.get(p).copied()).collect();
    points.pop();
    points.reverse();
    simplify(points)
}

/// Leaves out the points in the middle of straight level lines.
fn simplify(points: Vec<Pos>) -> Vec<Pos> {
    let last = points.len().saturating_sub(1);
    let straight = |i: usize| {
        let ([ax, ay, az], [bx, by, bz], [cx, cy, cz]) = (points[i - 1], points[i], points[i + 1]);
        cx - bx == bx - ax && cz - bz == bz - az && cy == by && by == ay
    };
    (0..points.len()).filter(|&i| i == 0 || i == last || !straight(i)).map(|i| points[i]).collect()
}

fn side(p: Pos, (dx, dz): (i32, i32)) -> Pos {
    [p[0] + dx, p[1], p[2] + dz]
}

/// A pit of at most `cap` cells with no way out.
pub fn is_trap_region(open: Open, start: Pos, cap: usize) -> bool {
    let mut visited = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(cell) = queue.pop_front() {
        for d in CARDINALS {
            let s = side(cell, d);
            if !open(above(s, 1)) {
                continue;
            }
            if open(s) {
                if open(below(s)) {
                    return false;
                }
                if visited.insert(s) {
                    if visited.len() > cap {
                        return false;
                    }
                    queue.push_back(s);
                }
            } else if open(above(s, 2)) && open(above(cell, 2)) {
                return false;
            }
        }
    }
    true
}

fn resolve_start(open: Open, start: Pos) -> Pos {
    let sides = CARDINALS.iter().flat_map(|d| [side(start, *d), below(side(start, *d))]);
    [start, above(start, -1), above(start, -2)].into_iter().chain(sides).find(|p| is_standable(open, *p)).unwrap_or(start)
}

fn is_standable(open: Open, p: Pos) -> bool {
    open(p) && open(above(p, 1)) && !open(below(p))
}

fn neighbors(open: Open, origin: Pos, current: Pos, max_drop: i32, visit: &mut dyn FnMut(Pos, f64)) {
    let far = |p: Pos| (p[0] - origin[0]).abs() > HORIZONTAL_LIMIT || (p[2] - origin[2]).abs() > HORIZONTAL_LIMIT;
    let may_climb = current[1] - origin[1] < UP_LIMIT;
    for d in CARDINALS {
        let flat = side(current, d);
        if far(flat) {
            continue;
        }
        if is_standable(open, flat) {
            visit(flat, 1.0);
            continue;
        }
        let up = above(flat, 1);
        if may_climb && is_standable(open, up) && open(above(current, 2)) {
            visit(up, 1.8);
            continue;
        }
        if open(flat) && open(up) {
            let mut cell = below(flat);
            let mut depth = 1;
            while depth <= max_drop && origin[1] - cell[1] <= DOWN_LIMIT && open(cell) {
                if !open(below(cell)) {
                    if depth < 2 || !is_trap_region(open, cell, 8) {
                        visit(cell, 1.0 + 0.3 * f64::from(depth));
                    }
                    break;
                }
                cell = below(cell);
                depth += 1;
            }
        }
    }
    for d in DIAGONALS {
        let flat = side(current, d);
        if far(flat) {
            continue;
        }
        let (a, b) = (side(current, (d.0, 0)), side(current, (0, d.1)));
        let heads = open(above(a, 1)) && open(above(b, 1));
        let sides = heads && open(a) && open(b);
        let (up, down) = (above(flat, 1), below(flat));
        if sides && is_standable(open, flat) {
            visit(flat, 1.45);
        } else if may_climb && is_standable(open, up) && open(above(current, 2)) && heads && open(above(a, 2)) && open(above(b, 2)) {
            visit(up, 2.2);
        } else if sides && open(flat) && open(up) && is_standable(open, down) {
            visit(down, 1.7);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(at: V3) -> Goal {
        Goal { at, radius: 0.5, vertical: 3.0, max_drop: 3 }
    }

    #[test]
    fn walks_round_a_wall_and_over_a_step() {
        // Floor at y 0, a wall three high at x 3 for z -4..=4, a step at x 6.
        let open = |p: Pos| p[1] > 0 && !(p[0] == 3 && p[1] <= 3 && p[2].abs() <= 4) && !(p[0] >= 6 && p[1] == 1);
        let none = HashSet::new();
        assert!(direct_walk(&open, [0, 1, 0], goal([8.5, 2.0, 0.5]), &none).is_none());
        let path = find(&open, [0, 1, 0], goal([8.5, 2.0, 0.5]), None, &none).unwrap();
        assert!(path.reached && path.waypoints.iter().any(|p| p[2].abs() >= 5));
        assert_eq!(path.waypoints.last(), Some(&[8, 2, 0]));
        assert_eq!(direct_walk(&open, [4, 1, 0], goal([8.5, 2.0, 0.5]), &none), Some(vec![[5, 1, 0], [6, 2, 0], [8, 2, 0]]));
    }

    #[test]
    fn knows_a_pit() {
        let open = |p: Pos| p[1] > 0 || p[0] == 0 && p[2] == 0 && p[1] > -3;
        assert!(is_trap_region(&open, [0, -2, 0], 8));
        assert!(!is_trap_region(&open, [5, 1, 5], 8));
    }
}
