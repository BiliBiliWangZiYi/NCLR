//! What an animal does about its hunger: it looks for a trough, walks to it and eats.
use mod_api::*;

use crate::{animals::{self, Eater, Sight}, feeding, golems};

/// Ticks between two paths to the same trough.
const STEP: i64 = 20;
/// After this long on the way an animal gives up for a while.
const PATIENCE: i64 = 1200;
/// After this many steps without moving it does too.
const STUCK: u32 = 8;

pub struct Hungry;

#[mod_api::horizon_part]
impl EntityPart for Hungry {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        if let Some(eater) = animals::eater(goals.mob().id()) && !eater.swims { goals.add_goal(eater.priority, Eat(Trip::new(eater))); }
    }

    fn register_behaviors(&self, behaviors: &mut BehaviorRegistrar<'_>) {
        let kind = behaviors.mob().id().to_owned();
        let added = match animals::eater(&kind) {
            Some(eater) if eater.swims => behaviors.add(Activity::Idle, eater.priority, PATIENCE as i32, PATIENCE as i32, &[], Eat(Trip::new(eater))),
            None => behaviors.add(Activity::Idle, 0, 1, 1, &[], golems::Carrier::default()),
            _ => Ok(()),
        };
        if let Err(error) = added { eprintln!("{}: {kind}: {error}", crate::ID); }
    }
}

struct Target { level: LevelRef, pos: [i32; 3], item: ItemKey, since: i64, step: i64, was: [f64; 3], stuck: u32, gave_up: bool }

/// The way to a trough, the same for animals with goals and with a brain.
struct Trip { eater: Eater, wait: i32, target: Option<Target> }

/// What to do in this tick of the trip.
enum Move { None, Path([f64; 3]), Straight([f64; 3]), Eat }

impl Trip {
    fn new(eater: Eater) -> Self { Self { eater, wait: 0, target: None } }

    fn begin(&mut self, host: &dyn Host, mob: MobRef, random: impl FnOnce() -> i32) -> bool {
        self.wait -= 1;
        if self.wait > 0 { return false; }
        self.wait = 10 + random();
        let Some((level, time)) = now(host) else { return false };
        let Some(at) = mob.entity().position(host) else { return false };
        let Some((pos, item)) = feeding::find(host, level, self.eater, at) else { return false };
        if mob.living().baby(host) != Some(false) { self.wait = 100; return false; }
        match feeding::hungry(level, mob.entity(), time) {
            // The answer comes at the end of this tick.
            None => { self.wait = 1; false }
            Some(false) => false,
            Some(true) => {
                self.target = Some(Target { level, pos, item, since: time, step: i64::MIN, was: [f64::MAX; 3], stuck: 0, gave_up: false });
                true
            }
        }
    }

    fn goes_on(&self, host: &dyn Host, mob: MobRef) -> bool {
        let (Some(target), Some((level, time))) = (&self.target, now(host)) else { return false };
        !target.gave_up && level == target.level && time - target.since <= PATIENCE && feeding::offers(level, target.pos, target.item, self.eater.swims)
            && feeding::hungry(level, mob.entity(), time) != Some(false)
    }

    fn step(&mut self, host: &dyn Host, mob: MobRef) -> Move {
        let (Some(target), Some((level, time)), Some(at)) = (&mut self.target, now(host), mob.entity().position(host)) else { return Move::None };
        if animals::reaches(self.eater.sight, at, target.pos) {
            feeding::eat(level, mob.entity(), target.pos, target.item);
            return Move::Eat;
        }
        if target.step > time { return Move::None; }
        target.step = time + STEP;
        let up = if self.eater.sight == Sight::Flat { 1.0 } else { 0.0 };
        let to = [f64::from(target.pos[0]) + 0.5, f64::from(target.pos[1]) + up, f64::from(target.pos[2]) + 0.5];
        let still = (0..3).all(|axis| (at[axis] - target.was[axis]).abs() < 0.05);
        target.stuck = if still { target.stuck + 1 } else { 0 };
        target.gave_up = target.stuck >= STUCK;
        target.was = at;
        // The game finds no way for a wide animal that stands close to a wall. Such a one goes straight.
        if still && (at[0] - to[0]).hypot(at[2] - to[2]) < 4.0 { Move::Straight(to) } else { Move::Path(to) }
    }

    fn look(&self) -> Option<[f64; 3]> { self.target.as_ref().map(|one| [f64::from(one.pos[0]) + 0.5, f64::from(one.pos[1]), f64::from(one.pos[2]) + 0.5]) }

    fn end(&mut self) { if self.target.take().is_some_and(|one| one.gave_up) { self.wait = 100; } }
}

fn now(host: &dyn Host) -> Option<(LevelRef, i64)> { let level = host.level(host.dimension())?; Some((level, level.game_time(host)?)) }

struct Eat(Trip);

impl Goal for Eat {
    fn name(&self) -> &'static str { "EatFromTrough" }
    fn flags(&self) -> GoalFlags { GoalFlags::MOVE.union(GoalFlags::LOOK) }

    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        // The mob's own random is drawn from only when it matters, so that it stays as it was.
        let extra = if self.0.wait <= 1 { cx.random().next_int_bound(10).unwrap_or(0) } else { 0 };
        self.0.begin(cx.host(), cx.mob(), || extra)
    }

    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool { self.0.goes_on(cx.host(), cx.mob()) }

    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let speed = self.0.eater.speed;
        match self.0.step(cx.host(), cx.mob()) {
            Move::None => {}
            Move::Path(to) => { cx.move_to(to, speed); }
            Move::Straight(to) => { let _ = cx.move_to_path(vec![PathNode::new(to)], speed); }
            Move::Eat => cx.stop_navigation(),
        }
        if let Some(at) = self.0.look() { cx.look_at(at); }
    }

    fn stop(&mut self, cx: &mut GoalContext<'_>) { cx.stop_navigation(); self.0.end(); }
}

impl Behavior for Eat {
    fn name(&self) -> &'static str { "EatFromTrough" }
    fn check_extra_start_conditions(&mut self, cx: &mut BehaviorCx<'_>) -> bool { let extra = cx.mob().entity().id() as i32 % 10; self.0.begin(cx.host(), cx.mob(), || extra) }
    fn can_still_use(&mut self, cx: &mut BehaviorCx<'_>) -> bool { self.0.goes_on(cx.host(), cx.mob()) }

    fn tick(&mut self, cx: &mut BehaviorCx<'_>) {
        let speed = self.0.eater.speed;
        if let Move::Path(_) | Move::Straight(_) = self.0.step(cx.host(), cx.mob()) && let Some(target) = &self.0.target { let pos = target.pos; cx.set_walk_target(pos, speed, 1); }
    }

    fn stop(&mut self, _: &mut BehaviorCx<'_>) { self.0.end(); }
}