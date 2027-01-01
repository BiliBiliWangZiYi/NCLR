//! The terrestrial mob navigator can follow a bank, but it can finish a
//! short path in water without ever moving. Swim under normal collision
//! physics and hand movement back to navigation on dry ground.
use super::*;
use movement::{bearing, face};

pub(super) fn water(h: &dyn Host, l: LevelRef, point: Point) -> bool {
    l.fluid_state(h, point.map(|v| v.floor() as i32))
        .is_some_and(|f| {
            Some(f.fluid) == h.fluid_key("minecraft:water")
                || Some(f.fluid) == h.fluid_key("minecraft:flowing_water")
        })
}

// A low lip can hide the player for the last stroke. This permits
// movement only. Contact damage still requires real line of sight.
pub(super) fn over_bank(h: &dyn Host, l: LevelRef, pos: Point, at: Point) -> bool {
    if at[1] < pos[1] - 1. {
        return false;
    }
    let above = [pos[0], pos[1].floor() + 2.1, pos[2]];
    let eyes = [at[0], at[1] + 1.5, at[2]];
    l.clip(h, above, eyes, ClipBlock::Collider, ClipFluid::None)
        .is_some_and(|hit| hit.miss)
}

pub(super) fn rest(
    h: &mut dyn ServerHost,
    m: MobRef,
    pos: Point,
    mind: &mut Mind,
    wet: bool,
    now: i64,
) {
    let Some(home) = mind.home else { return };
    let action = mind.rest_at_shore(now, distance(pos, home));
    let entering = action != mind.action;
    if entering {
        m.stop(h);
        mind.switch(action, now);
    }
    if action == Action::Bask {
        bask(h, m, pos, mind, wet, entering);
    } else if !wet {
        return_to_water(h, m, pos, home);
    }
}

// Dry footing at water level or one block above it, with room to climb.
fn landing(h: &dyn Host, l: LevelRef, point: Point) -> Option<Point> {
    let [x, y, z] = point.map(|v| v.floor() as i32);
    let states = h.block_states();
    for floor in [y, y + 1] {
        if states.is_solid_render(l.block_state(h, [x, floor, z])?) == Some(true)
            && states.path_type(l.block_state(h, [x, floor + 1, z])?) == Some(PathType::Open)
            && states.path_type(l.block_state(h, [x, floor + 2, z])?) == Some(PathType::Open)
        {
            return Some([x as f64 + 0.5, (floor + 1) as f64, z as f64 + 0.5]);
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Climb {
    dx: f64,
    dz: f64,
    top: f64,
}

const LOOK_AHEAD: f64 = 0.8;
const SIDE_STEP: f64 = 0.4;

// Where a step protrudes from just one side, angle towards the lower
// shoulder. Otherwise the mob can end up a whole terrace above its prey.
fn approach(
    blocks: &[[f64; 6]],
    pos: Point,
    [dx, _, dz]: Point,
    half: f64,
    limit: f64,
) -> Option<Climb> {
    let height = |side: f64| {
        let x = pos[0] + dx * LOOK_AHEAD - dz * side;
        let z = pos[2] + dz * LOOK_AHEAD + dx * side;
        blocks
            .iter()
            .filter(|b| b[0] < x + half && b[3] > x - half && b[2] < z + half && b[5] > z - half)
            .map(|b| b[4])
            .fold(pos[1], f64::max)
    };
    let mut best = Climb {
        dx,
        dz,
        top: height(0.),
    };
    if best.top <= pos[1] {
        return None;
    }
    for side in [-SIDE_STEP, SIDE_STEP] {
        let top = height(side);
        if top < best.top {
            let [dx, _, dz] = bearing(
                [0.; 3],
                [LOOK_AHEAD * dx - side * dz, 0., LOOK_AHEAD * dz + side * dx],
            );
            best = Climb { dx, dz, top };
        }
    }
    (best.top <= limit + 0.01).then_some(best)
}

// Probe the body's whole leading edge. At a bend one shoulder can meet
// the bank while the centre of the snout still points at open water.
fn step(h: &dyn Host, a: EntityRef, pos: Point, to: Point, wet: bool) -> Option<Climb> {
    let [width, height] = a.dimensions(h)?;
    let [dx, _, dz] = bearing(pos, to);
    let half = width * 0.5;
    let x = pos[0] + dx * LOOK_AHEAD;
    let z = pos[2] + dz * LOOK_AHEAD;
    let limit = if wet {
        pos[1].floor() + 2.
    } else {
        pos[1] + 1.
    };
    let blocks = a.level(h)?.collision_boxes(
        h,
        [
            x - half - SIDE_STEP,
            pos[1] + 0.01,
            z - half - SIDE_STEP,
            x + half + SIDE_STEP,
            limit + height,
            z + half + SIDE_STEP,
        ],
    )?;
    approach(&blocks, pos, [dx, 0., dz], half, limit)
}

// Keep the original direction until the stroke ends. Steering back to
// the centre of an already crossed block pulls the animal into the river.
pub(super) fn climb(h: &mut dyn ServerHost, a: EntityRef, pos: Point, bank: Climb) {
    if a.on_ground(h) == Some(false) {
        let vy = a.velocity(h).map_or(0., |v| v[1]);
        let vy = if pos[1] < bank.top { vy.max(0.30) } else { vy };
        a.set_velocity(h, [bank.dx * 0.31, vy, bank.dz * 0.31]);
    }
}

pub(super) fn cross_step(
    h: &mut dyn ServerHost,
    m: MobRef,
    mind: &mut Mind,
    pos: Point,
    to: Point,
) -> bool {
    let a = m.entity();
    if a.on_ground(h) == Some(true)
        // On a bend one shoulder can meet a higher step even when the
        // player and the crocodile are standing at the same elevation.
        && to[1] >= pos[1] - 0.01
        && let Some(bank) = step(h, a, pos, to, false)
    {
        m.stop(h);
        face(h, a, [bank.dx, 0., bank.dz]);
        if bank.top > pos[1] {
            mind.bank = Some(bank);
            a.set_velocity(h, [bank.dx * 0.28, 0.42, bank.dz * 0.28]);
        } else {
            a.set_velocity(h, [bank.dx * 0.42, 0., bank.dz * 0.42]);
        }
        return true;
    }
    false
}

pub(super) fn swim(
    h: &mut dyn ServerHost,
    m: MobRef,
    mind: &mut Mind,
    pos: Point,
    to: Point,
    speed: f64,
) {
    let a = m.entity();
    let direction = step(h, a, pos, to, true);
    let [x, _, z] = direction.map_or_else(|| bearing(pos, to), |b| [b.dx, 0., b.dz]);
    mind.bank = direction.filter(|b| b.top > pos[1]);
    let rise = if let Some(step) = mind.bank {
        if step.top - pos[1] > 1. { 0.50 } else { 0.32 }
    } else {
        a.velocity(h).map_or(0., |v| v[1])
    };
    m.stop(h);
    face(h, a, [x, 0., z]);
    m.look_at(h, to);
    a.set_velocity(h, [x * speed, rise, z * speed]);
}

pub(super) fn return_to_water(h: &mut dyn ServerHost, m: MobRef, pos: Point, home: Point) {
    m.move_to(h, home, 1.24);
    // Ground navigation can stop just short of the water's edge.
    if distance(pos, home) < 2.8 && m.entity().on_ground(h) == Some(true) {
        let [x, _, z] = bearing(pos, home);
        face(h, m.entity(), [x, 0., z]);
        m.entity().set_velocity(h, [x * 0.32, 0., z * 0.32]);
    }
}

pub(super) fn bask(
    h: &mut dyn ServerHost,
    m: MobRef,
    pos: Point,
    mind: &mut Mind,
    wet: bool,
    entering: bool,
) {
    if entering {
        let Some(l) = m.entity().level(h) else { return };
        let directions = [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)];
        mind.aim = (1..=4)
            .find_map(|r| {
                directions.iter().find_map(|(x, z)| {
                    landing(h, l, [pos[0] + x * r as f64, pos[1], pos[2] + z * r as f64])
                })
            })
            .unwrap_or(pos);
    }
    if distance(pos, mind.aim) < 0.8 {
        m.stop(h);
    } else if wet {
        swim(h, m, mind, pos, mind.aim, 0.21);
    } else {
        m.move_to(h, mind.aim, 0.75);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shoulder_at_the_river_bend_takes_the_lower_line() {
        let pos = [17.375, 62.5, -42.5];
        let east = [1., 0., 0.];
        let corner = [18., 62., -44., 19., 63., -43.];
        let turn = approach(&[corner], pos, east, 0.625, 64.).unwrap();
        assert!(turn.dx > 0. && turn.dz > 0.);
        assert_eq!(turn.top, pos[1]);
        let bank = [18., 62., -43., 19., 63., -42.];
        let shelf = [18., 63., -44., 19., 64., -43.];
        let step = approach(&[corner, bank, shelf], pos, east, 0.625, 64.).unwrap();
        assert!(step.dz > 0.);
        assert_eq!(step.top, 63.);
    }

    #[test]
    fn climb_is_limited_by_the_next_ledge() {
        let pos = [0.5, 63., 0.3];
        let forward = [0., 0., 1.];
        let step = [-1., 63., 1., 2., 64., 2.];
        let wall = [-1., 64., 1., 2., 65., 2.];
        assert!(approach(&[], pos, forward, 0.625, 64.).is_none());
        let up = approach(&[step], pos, forward, 0.625, 64.).unwrap();
        assert_eq!((up.dx, up.dz, up.top), (0., 1., 64.));
        assert!(approach(&[step, wall], pos, forward, 0.625, 64.).is_none());
    }
}
