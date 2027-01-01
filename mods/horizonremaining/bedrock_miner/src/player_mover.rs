//! `automine/PlayerMover.kt`: walks the player to a place.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::mc::{self, *};
use crate::path_finder::{self, Goal};

const SPEED: f64 = 0.215;
const SPRINT_SPEED: f64 = 0.27;
const SPRINT_DISTANCE: f64 = 4.0;
const AIR_SPEED: f64 = 0.19;
const AIR_DROP_SPEED: f64 = 0.11;
const JUMP_VELOCITY: f64 = 0.42;
const NO_PROGRESS_TICKS: i32 = 40;
const PROGRESS_EPSILON: f64 = 0.02;
const JUMP_COOLDOWN_TICKS: i64 = 4;
const WAYPOINT_REACH: f64 = 0.7;
const MAX_PLAN_FAILURES: i32 = 2;
const AVOID_TTL: i64 = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Walk {
    Idle,
    Moving,
    Arrived,
    Stuck,
}

struct Mover {
    goal: Option<Goal>,
    last_remaining: f64,
    no_progress: i32,
    tick: i64,
    last_jump: i64,
    last_replan: i64,
    avoid: HashMap<Pos, i64>,
    path: Vec<Pos>,
    plan_failures: i32,
}

thread_local!(static MOVER: RefCell<Mover> = RefCell::new(Mover {
    goal: None,
    last_remaining: f64::MAX,
    no_progress: 0,
    tick: 0,
    last_jump: -100,
    last_replan: -100,
    avoid: HashMap::new(),
    path: Vec::new(),
    plan_failures: 0,
}));

pub fn target() -> Option<V3> {
    MOVER.with_borrow(|m| m.goal.map(|g| g.at))
}
pub fn path() -> Vec<Pos> {
    MOVER.with_borrow(|m| if m.goal.is_some() { m.path.clone() } else { Vec::new() })
}
pub fn set_target(goal: Goal) {
    MOVER.with_borrow_mut(|m| {
        if m.goal.is_none_or(|g| dist_sqr(g.at, goal.at) > 1.0) {
            m.last_remaining = f64::MAX;
            m.no_progress = 0;
            m.path.clear();
            m.plan_failures = 0;
        }
        m.goal = Some(goal);
    });
}
pub fn clear() {
    MOVER.with_borrow_mut(Mover::clear);
}
pub fn tick(player: &Player) -> Walk {
    MOVER.with_borrow_mut(|m| m.tick(player))
}

/// `Mth.wrapDegrees`.
pub fn wrap_degrees(v: f32) -> f32 {
    let v = v % 360.0;
    if v >= 180.0 {
        v - 360.0
    } else if v < -180.0 {
        v + 360.0
    } else {
        v
    }
}

fn stop(player: &Player) {
    mc::set_velocity([0.0, player.velocity[1], 0.0]);
}

/// The block the feet are in, a hair up.
fn feet_y(feet: V3) -> i32 {
    (feet[1] + 0.001).floor() as i32
}

impl Mover {
    fn clear(&mut self) {
        self.goal = None;
        self.path.clear();
    }

    fn stuck(&mut self) -> Walk {
        self.clear();
        Walk::Stuck
    }

    /// Four ticks without progress, for a step not dared.
    fn held_up(&mut self, player: &Player) -> Walk {
        stop(player);
        self.no_progress += 4;
        if self.no_progress > NO_PROGRESS_TICKS { self.stuck() } else { Walk::Moving }
    }

    fn avoid_next(&mut self) {
        if let Some(p) = self.path.first() {
            self.avoid.insert(*p, self.tick + AVOID_TTL);
        }
    }

    fn tick(&mut self, player: &Player) -> Walk {
        self.tick += 1;
        let Some(goal) = self.goal else { return Walk::Idle };
        let feet = player.pos;
        let [dx, dy, dz] = sub(goal.at, feet);
        let horizontal = (dx * dx + dz * dz).sqrt();
        if horizontal <= goal.radius && dy.abs() <= goal.vertical {
            stop(player);
            mc::set_sprinting(false);
            return Walk::Arrived;
        }
        self.drop_passed(feet);
        let to_go = horizontal > (goal.radius + 1.2).max(1.5) || dy.abs() > 1.2;
        let need_plan = self.path.is_empty() && to_go;
        let plan_broken = !self.path.is_empty() && !self.next_valid(feet);
        let stalled = matches!(self.no_progress, 4 | 16 | 28);
        if need_plan || plan_broken || stalled {
            if stalled {
                self.avoid_next();
            }
            self.replan(player, goal, self.no_progress < 4);
            if self.path.is_empty() && to_go {
                self.plan_failures += 1;
                if self.plan_failures >= MAX_PLAN_FAILURES {
                    return self.stuck();
                }
            } else {
                self.plan_failures = 0;
            }
        }
        if self.path.is_empty() && horizontal > 1.0e-3 && hazard_ahead(feet, dx / horizontal, dz / horizontal, goal.max_drop) {
            self.replan(player, goal, false);
            if self.path.is_empty() {
                return self.held_up(player);
            }
        }

        let next = self.path.first().map_or(goal.at, |p| [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]);
        let [wx, rise, wz] = sub(next, feet);
        let ahead_by = (wx * wx + wz * wz).sqrt();
        let along = |s: &[Pos]| f64::from((s[1][0] - s[0][0]).pow(2) + (s[1][2] - s[0][2]).pow(2)).sqrt();
        let remaining = ahead_by + self.path.windows(2).map(along).sum::<f64>();
        if remaining < self.last_remaining - PROGRESS_EPSILON {
            self.no_progress = 0;
        } else {
            self.no_progress += 1;
            if self.no_progress > NO_PROGRESS_TICKS {
                return self.stuck();
            }
        }
        self.last_remaining = remaining;

        let (mut blocked, mut jumpable, mut head_blocked) = (false, true, false);
        if ahead_by > 1.0e-3 {
            let (x, z) = (wx / ahead_by, wz / ahead_by);
            let cell = |x: f64, z: f64| [(feet[0] + x).floor() as i32, feet_y(feet), (feet[2] + z).floor() as i32];
            let reach = |v: f64| if v > 0.0 { 0.8 } else { -0.8 };
            let cells = [
                Some(cell(x * 0.8, z * 0.8)),
                (x.abs() > 0.25).then(|| cell(reach(x), 0.0)),
                (z.abs() > 0.25).then(|| cell(0.0, reach(z))),
            ];
            for c in cells.into_iter().flatten() {
                let head = mc::passable(above(c, 1));
                if !mc::passable(c) {
                    blocked = true;
                    jumpable &= head && mc::passable(above(c, 2));
                } else if !head {
                    head_blocked = true;
                }
            }
        }
        let wall = blocked && !jumpable;
        if !self.path.is_empty() && rise > 0.5 && wall {
            self.avoid_next();
            self.replan_passage(player, goal);
        }
        if (head_blocked || wall) && self.path.is_empty() {
            self.replan_passage(player, goal);
            if self.path.is_empty() {
                mc::set_sprinting(false);
                return self.held_up(player);
            }
        }

        let mut velocity = player.velocity;
        if ahead_by > 1.0e-3 {
            let (mut x, mut z) = (wx / ahead_by, wz / ahead_by);
            let time = self.tick as f64;
            if (8..=NO_PROGRESS_TICKS).contains(&self.no_progress) {
                let wiggle = (time * 0.9).sin() * 0.35;
                (x, z) = (x - z * wiggle, z + x * wiggle);
                let norm = (x * x + z * z).sqrt();
                (x, z) = (x / norm, z / norm);
            }
            let sprinting =
                player.on_ground && remaining > SPRINT_DISTANCE && self.no_progress < 8 && rise <= 0.5 && !blocked && !head_blocked;
            mc::set_sprinting(sprinting);
            let speed = match (player.on_ground, sprinting) {
                (false, _) if rise < -0.5 => AIR_DROP_SPEED,
                (false, _) => AIR_SPEED,
                (_, true) => SPRINT_SPEED,
                _ => SPEED,
            };
            velocity = [x * speed, velocity[1], z * speed];
            mc::set_velocity(velocity);
            self.look(player, next, [x, z], time);
        }
        if blocked
            && jumpable
            && !head_blocked
            && rise < 1.3
            && (rise > 0.5 || player.horizontal_collision && rise >= -0.4)
            && player.on_ground
            && self.tick - self.last_jump >= JUMP_COOLDOWN_TICKS
        {
            self.last_jump = self.tick;
            mc::set_velocity([velocity[0], JUMP_VELOCITY, velocity[2]]);
        }
        Walk::Moving
    }

    /// Turns the head along the way, wandering a little.
    fn look(&self, player: &Player, next: V3, [x, z]: [f64; 2], time: f64) {
        let wander_yaw = ((time * 0.11).sin() * 5.0 + (time * 0.031).sin() * 3.5) as f32;
        let to_yaw = (-x).atan2(z).to_degrees() as f32 + wander_yaw;
        let yaw = player.yaw + (wrap_degrees(to_yaw - player.yaw) * 0.15).clamp(-8.0, 8.0);
        let gaze = self.path.get(3.min(self.path.len().wrapping_sub(1)));
        let gaze = gaze.map_or(next, |p| [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]);
        let [gx, gy, gz] = sub(gaze, player.pos);
        let distance = (gx * gx + gz * gz).sqrt().max(2.0);
        let rise = gy + 1.4 - 1.62;
        let to_pitch = ((-rise).atan2(distance).to_degrees() as f32).clamp(-18.0, 22.0) + ((time * 0.17).sin() * 2.0) as f32;
        let pitch = player.pitch + ((to_pitch - player.pitch) * 0.10).clamp(-4.0, 4.0);
        mc::set_look(yaw, pitch);
    }

    fn drop_passed(&mut self, feet: V3) {
        let passed = self.path.iter().take_while(|p| reached(feet, **p)).count();
        self.path.drain(..passed);
        while let [a, b, ..] = self.path[..] {
            let (sx, sz) = (f64::from(b[0] - a[0]), f64::from(b[2] - a[2]));
            let (rx, rz) = (feet[0] - (f64::from(a[0]) + 0.5), feet[2] - (f64::from(a[2]) + 0.5));
            let cuts = rx * rx + rz * rz < 1.25 * 1.25 && rx * sx + rz * sz > 0.0 && (f64::from(a[1]) - feet[1]).abs() <= 1.2;
            if !cuts {
                break;
            }
            self.path.remove(0);
        }
    }

    fn replan_passage(&mut self, player: &Player, goal: Goal) {
        if self.tick - self.last_replan >= 8 {
            self.last_replan = self.tick;
            self.replan(player, goal, false);
        }
    }

    fn replan(&mut self, player: &Player, goal: Goal, allow_direct: bool) {
        self.avoid.retain(|_, until| *until >= self.tick);
        let avoid: HashSet<Pos> = self.avoid.keys().copied().collect();
        let direct = if allow_direct { path_finder::direct_walk(&mc::passable, player.block(), goal, &avoid) } else { None };
        self.path = direct
            .or_else(|| path_finder::find(&mc::passable, player.block(), goal, None, &avoid).map(|p| p.waypoints))
            .unwrap_or_default();
        self.drop_passed(player.pos);
    }

    fn next_valid(&self, feet: V3) -> bool {
        let Some(&p) = self.path.first() else { return false };
        let y = feet_y(feet);
        let headroom = [feet[0].floor() as i32, y + 2, feet[2].floor() as i32];
        mc::passable(p) && mc::passable(above(p, 1)) && (p[1] <= y || mc::passable(headroom))
    }
}

fn reached(feet: V3, p: Pos) -> bool {
    let (dx, dz) = (f64::from(p[0]) + 0.5 - feet[0], f64::from(p[2]) + 0.5 - feet[2]);
    let dy = feet[1] - f64::from(p[1]);
    dx * dx + dz * dz <= WAYPOINT_REACH * WAYPOINT_REACH && dy > -0.35 && dy < 1.45
}

/// Whether the next step goes into a pit or a deep hole.
fn hazard_ahead(feet: V3, x: f64, z: f64, max_drop: i32) -> bool {
    let ahead = [(feet[0] + x * 0.9).floor() as i32, feet_y(feet), (feet[2] + z * 0.9).floor() as i32];
    if ahead[0] == feet[0].floor() as i32 && ahead[2] == feet[2].floor() as i32 {
        return false;
    }
    if !mc::passable(ahead) || !mc::passable(below(ahead)) {
        return false;
    }
    let mut probe = below(ahead);
    for depth in 1..=max_drop {
        if !mc::passable(below(probe)) {
            return depth >= 2 && path_finder::is_trap_region(&mc::passable, probe, 8);
        }
        probe = below(probe);
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn wraps_degrees() {
        assert_eq!([190.0, -190.0, 540.0, 90.0].map(super::wrap_degrees), [-170.0, 170.0, -180.0, 90.0]);
    }
}
