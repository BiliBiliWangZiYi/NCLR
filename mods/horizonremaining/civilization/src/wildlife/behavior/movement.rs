//! Navigation and contact damage for the current decision. A charge is
//! committed to a bearing; a bite or grab still needs reach and sight.
use super::*;
use sense::{Nearby, Target};

fn side(a: EntityRef) -> f64 {
    if a.id().is_multiple_of(2) { 1. } else { -1. }
}

pub(super) fn bearing(from: Point, to: Point) -> Point {
    let x = to[0] - from[0];
    let z = to[2] - from[2];
    let length = x.hypot(z).max(0.01);
    [x / length, 0., z / length]
}

fn heading([x, _, z]: Point) -> Option<f32> {
    (x.hypot(z) > 0.001).then(|| (-x).atan2(z).to_degrees() as f32)
}

fn behind(yaw: f32, [x, _, z]: Point) -> bool {
    let (sin, cos) = (yaw as f64).to_radians().sin_cos();
    z * cos - x * sin < -0.001
}

// Do not carry a short lunge past the victim between contact checks.
fn pounce_velocity(pos: Point, at: Point) -> Point {
    let [x, _, z] = bearing(pos, at);
    let gap = (at[0] - pos[0]).hypot(at[2] - pos[2]);
    let speed = (gap / THINK_INTERVAL as f64).min(0.78);
    [x * speed, 0.25, z * speed]
}

// LookControl only turns the head. Impulses bypass the navigator that
// normally turns a walking mob, so send the facing with the movement.
pub(super) fn face(h: &mut dyn ServerHost, a: EntityRef, direction: Point) {
    let Some(yaw) = heading(direction) else {
        return;
    };
    let pitch = a.rotation(h).map_or(0., |r| r[1]);
    a.set_rotation(h, yaw, pitch);
    a.set_head_yaw(h, yaw);
}

fn flank(pos: Point, at: Point, radius: f64, sideways: f64) -> Point {
    let [x, _, z] = bearing(at, pos);
    [
        at[0] + x * radius + z * sideways,
        at[1],
        at[2] + z * radius - x * sideways,
    ]
}

pub(super) fn avoid_fire(
    h: &mut dyn ServerHost,
    m: MobRef,
    pos: Point,
    target: Point,
    den: Option<refuge::Den>,
    source: Point,
    depth: f64,
) {
    let a = m.entity();
    m.stop(h);
    if depth <= -0.5 {
        // Circle just outside the light instead of pathing through it.
        m.move_to(
            h,
            flank(pos, source, distance(pos, source) + 1., 3. * side(a)),
            0.65,
        );
        m.look_at(h, target);
        return;
    }
    // A straight line away from the hearth can run into the back of
    // the den. Get out through its mouth before retreating normally.
    let exit = den.and_then(|home| home.escape(pos));
    let goal = exit.unwrap_or_else(|| offset(pos, source, 6.));
    // The middle of a burning hearth is taller than a normal step.
    // Let the bear clear it in one jump without resetting its fall.
    let lift = if exit.is_some() && distance(pos, source) < 2.25 {
        if a.on_ground(h) == Some(true) {
            0.4
        } else {
            a.velocity(h).map_or(0., |v| v[1])
        }
    } else {
        0.10
    };
    face(h, a, bearing(pos, goal));
    a.set_velocity(
        h,
        [(goal[0] - pos[0]) * 0.045, lift, (goal[2] - pos[2]) * 0.045],
    );
    m.move_to(h, goal, 1.45);
}

fn eat(h: &mut dyn ServerHost, food: EntityRef) -> bool {
    if let Some(item) = h.item_entity(food) {
        let Some(stack) = item.stack(h) else {
            return false;
        };
        if !sense::raw(&stack.item().id(h)) {
            return false;
        }
        if let Some(rest) = stack.shrink(1) {
            item.set_stack(h, rest) == Ok(true)
        } else {
            food.discard(h)
        }
    } else {
        hunt::carcass::scavenge(h, food).is_some()
    }
}

pub(super) fn reach(kind: Species) -> f64 {
    if matches!(kind, Ox | Bear | Croc) {
        2.3
    } else {
        1.8
    }
}

fn strike(
    h: &mut dyn ServerHost,
    a: EntityRef,
    kind: Species,
    pos: Point,
    target: &Target,
    mind: &mut Mind,
) -> bool {
    let s = &target.scene;
    if !s.visible || s.d >= reach(kind) || s.now < mind.next_hit {
        return false;
    }
    let victim = target.player.entity();
    let damage = match kind {
        Ox => 8.,
        Boar => 6.,
        Bear => 10.,
        Cat => 9.,
        Croc => 7.,
        Wolf => 5.,
        Hyena => 4.,
        Sheep | Deer => return false,
    };
    mind.next_hit = s.now + 20;
    if victim.hurt(h, "minecraft:mob_attack", damage, Some(a), Some(a)) != Some(true) {
        return false;
    }
    if matches!(kind, Boar | Ox) {
        let k = if kind == Ox { 0.65 } else { 0.45 };
        victim.push(h, [mind.aim[0] * k, 0.22, mind.aim[2] * k]);
    }
    mind.landed_hit(kind, pos, s.now);
    true
}

fn retreat(
    h: &mut dyn ServerHost,
    m: MobRef,
    kind: Species,
    pos: Point,
    target: &Target,
    mind: &mut Mind,
    scared: bool,
) {
    let s = &target.scene;
    if let Some(home) = mind.home
        && ((kind == Croc && (!s.water || !scared)) || (!scared && matches!(kind, Bear | Ox)))
    {
        if kind == Croc && !s.water {
            crocodile::return_to_water(h, m, pos, home);
        } else if distance(pos, home) > 1.2 {
            m.move_to(h, home, 1.24);
        } else {
            m.stop(h);
            m.look_at(h, target.at);
        }
        return;
    }
    let fleeing = scared && mind.afraid(s.now);
    let gap = if scared {
        mind::SAFE_GAP
    } else if kind == Boar {
        9.
    } else if matches!(kind, Wolf | Hyena | Croc) {
        5.
    } else {
        7.
    };
    if s.d < gap {
        let away = offset(pos, target.at, if scared { 10. } else { 6. });
        let goal = if kind == Cat
            && let Some(l) = m.entity().level(h)
        {
            [
                away,
                flank(pos, target.at, s.d + 4., 4.),
                flank(pos, target.at, s.d + 4., -4.),
            ]
            .into_iter()
            .find(|&p| sense::cover(h, l, p))
            .unwrap_or(away)
        } else {
            away
        };
        let exit = escape_route(h, m.entity(), pos, goal);
        if kind == Croc && s.water {
            crocodile::swim(h, m, mind, pos, exit, 0.38);
        } else {
            m.move_to(h, exit, if fleeing { 1.56 } else { 1.12 });
        }
    } else {
        m.stop(h);
        m.look_at(h, target.at);
    }
}

// A point straight away from the player can be inside a hillside. If the
// first few steps are blocked, give navigation a clear diagonal or side exit.
fn escape_route(h: &dyn Host, a: EntityRef, pos: Point, goal: Point) -> Point {
    let Some(l) = a.level(h) else { return goal };
    let [x, _, z] = bearing(pos, goal);
    let [px, py, pz] = pos;
    let side = side(a);
    for (forward, across) in [(1., 0.), (0.6, 0.8), (0.6, -0.8), (0., 1.), (0., -1.)] {
        let dx = x * forward + z * across * side;
        let dz = z * forward - x * across * side;
        let start = [px, py + 0.9, pz];
        let end = [px + 4. * dx, py + 0.9, pz + 4. * dz];
        if l.clip(h, start, end, ClipBlock::Collider, ClipFluid::None)
            .is_some_and(|hit| hit.miss)
        {
            return if across == 0. {
                goal
            } else {
                [px + 6. * dx, py, pz + 6. * dz]
            };
        }
    }
    goal
}

pub(super) fn act(
    h: &mut dyn ServerHost,
    m: MobRef,
    kind: Species,
    pos: Point,
    target: &Target,
    near: &Nearby,
    mind: &mut Mind,
) {
    use Action::*;
    let a = m.entity();
    let s = &target.scene;
    let at = target.at;
    let t = s.now + i64::from(a.id());
    mind.observe_pursuit(kind, s, pos, at);
    let action = mind.decide(kind, s);
    let entering = action != mind.action;
    if entering {
        m.stop(h);
        mind.switch(action, s.now);
        if action == Windup {
            mind.aim = bearing(pos, at);
            if kind == Ox {
                mind.home = Some(near.herd.unwrap_or(pos));
            }
        } else if kind == Bear && matches!(action, Warn | Chase) && mind.home.is_none() {
            mind.home = Some(pos);
        }
    }
    m.set_aggressive(h, action.attacking());
    match action {
        Flee | Recover => retreat(h, m, kind, pos, target, mind, action == Flee),
        Bask => crocodile::bask(h, m, pos, mind, s.water, entering),
        Idle => {
            if let Some(home) = mind.home {
                if distance(pos, home) > 3. && t % 40 == 0 {
                    m.move_to(h, home, 0.82);
                } else if s.d < 14. {
                    m.look_at(h, at);
                }
            } else if t % 80 == 0 && m.is_done(h) != Some(false) {
                let angle = (t as f64 * 1.72).sin() * std::f64::consts::PI;
                m.move_to(
                    h,
                    [pos[0] + 5. * angle.cos(), pos[1], pos[2] + 5. * angle.sin()],
                    0.72,
                );
            }
        }
        Watch | Warn => {
            m.stop(h);
            face(h, a, bearing(pos, at));
            m.look_at(h, at);
        }
        Bluff => {
            m.look_at(h, at);
            if s.d > 4.2 {
                // Large mobs stop about a block short of their navigation goal.
                m.move_to(h, flank(pos, at, 2.7, 0.), 1.42);
            } else {
                m.stop(h);
            }
        }
        Shadow => {
            m.look_at(h, at);
            let across = match near.rank {
                0 if s.pack > 0 => 0.,
                0 => 2. * side(a),
                n if n % 2 == 1 => 4.,
                _ => -4.,
            };
            m.move_to(h, flank(pos, at, 6., across), 0.92);
        }
        Stalk => {
            m.look_at(h, at);
            if kind == Croc {
                if s.water {
                    crocodile::swim(h, m, mind, pos, at, 0.27);
                } else if !crocodile::cross_step(h, m, mind, pos, at) {
                    m.move_to(h, at, 0.92);
                }
            } else {
                let step = offset(pos, at, -3.);
                let hidden = a.level(h).and_then(|l| {
                    [
                        step,
                        flank(pos, at, s.d - 3., 2.),
                        flank(pos, at, s.d - 3., -2.),
                    ]
                    .into_iter()
                    .find(|&p| sense::cover(h, l, p))
                });
                let goal = hidden.unwrap_or_else(|| {
                    let [x, _, z] = target.player.entity().view_vector(h).unwrap_or_default();
                    [at[0] - 3. * x, at[1], at[2] - 3. * z]
                });
                m.move_to(h, goal, 0.68);
            }
        }
        Feed => {
            if let Some((food, point)) = near.food {
                m.look_at(h, point);
                if distance(pos, point) < 1.6 {
                    m.stop(h);
                    if eat(h, food) {
                        a.play_sound(h, "minecraft:entity.generic.eat", 0.7, 0.8);
                        mind.fed_until = s.now + 200;
                        mind.switch(Recover, s.now);
                    }
                } else {
                    m.move_to(h, point, 1.24);
                }
            }
        }
        Windup | Charge => {
            // Fixed horizontal direction. A sidestep after wind-up works;
            // the animal cannot turn mid-rush or hit someone behind it.
            let [x, _, z] = mind.aim;
            face(h, a, mind.aim);
            m.look_at(h, [pos[0] + x * 5., pos[1], pos[2] + z * 5.]);
            if action == Windup {
                m.stop(h);
                return;
            }
            let ahead = (at[0] - pos[0]) * x + (at[2] - pos[2]) * z;
            let across = (at[0] - pos[0]) * z - (at[2] - pos[2]) * x;
            if ahead >= 0. && across.abs() < 1.15 && strike(h, a, kind, pos, target, mind) {
                return;
            }
            if t % THINK_INTERVAL == 0 && a.on_ground(h) == Some(true) {
                let speed = if kind == Ox { 0.88 } else { 0.75 };
                a.set_velocity(h, [speed * x, 0., speed * z]);
            }
        }
        Chase | Counter | Pounce => {
            // Let navigation turn around obstacles between launch and contact.
            let close = s.d < reach(kind);
            if close || (!s.water && (entering || action == Pounce)) {
                let direction = bearing(pos, at);
                // Damage arrives before the client finishes interpolating a
                // U-turn. Face a pursuer at our back first, then recheck sight
                // and reach on the next decision without spending the bite.
                let turning = close && a.body_yaw(h).is_some_and(|yaw| behind(yaw, direction));
                face(h, a, direction);
                if turning {
                    m.stop(h);
                    return;
                }
            }
            m.look_at(h, at);
            if strike(h, a, kind, pos, target, mind) {
                m.stop(h);
                return;
            }
            if kind == Croc && s.water {
                crocodile::swim(
                    h,
                    m,
                    mind,
                    pos,
                    at,
                    if action == Pounce { 0.53 } else { 0.43 },
                );
                return;
            }
            if kind == Croc && crocodile::cross_step(h, m, mind, pos, at) {
                return;
            }
            if entering && action == Pounce && s.d > 1.8 {
                // Starting a path here can turn the airborne mob back
                // towards the first node, behind its launch point.
                a.set_velocity(h, pounce_velocity(pos, at));
                return;
            }
            m.move_to(h, at, if action == Pounce { 1.62 } else { 1.23 });
        }
        Drag => {
            // At most three gentle horizontal pulls. No rooting or teleporting.
            if let Some(home) = mind.home
                && let Some(l) = a.level(h)
                && crocodile::water(h, l, home)
            {
                let [x, _, z] = bearing(at, home);
                target.player.entity().push(h, [x * 0.16, 0., z * 0.16]);
                m.move_to(h, home, 0.94);
            } else {
                mind.switch(Recover, s.now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_front_tracks_the_attack_in_all_quadrants() {
        let pos = [3., 69., -4.];
        for x in [-1., 0., 1.] {
            for z in [-1., 0., 1.] {
                let at = [pos[0] + x, 72., pos[2] + z];
                let direction = bearing(pos, at);
                if x == 0. && z == 0. {
                    assert_eq!(heading(direction), None);
                    continue;
                }
                // The live model faces local +Z, then rotates by -yaw.
                let angle = -heading(direction).unwrap().to_radians();
                assert!((angle.sin() as f64 - direction[0]).abs() < 1e-6);
                assert!((angle.cos() as f64 - direction[2]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn rear_contact_requires_a_turn_before_a_bite() {
        for yaw in [-180., -90., 0., 90., 180., 360.] {
            let (sin, cos) = (yaw as f64).to_radians().sin_cos();
            let rear = [sin, 0., -cos];
            assert!(behind(yaw, rear));
            assert!(!behind(heading(rear).unwrap(), rear));
            assert!(!behind(yaw, [-sin, 0., cos]));
            assert!(!behind(yaw, [cos, 0., sin]));
            assert!(!behind(yaw, [0.; 3]));
        }
    }

    #[test]
    fn short_pounces_do_not_pass_the_target_before_contact() {
        let start = [0.; 3];
        for gap in [2., 3., 4., 5.5] {
            let [x, _, z] = pounce_velocity(start, [0., 0., -gap]);
            assert_eq!(x, 0.);
            assert!(z < 0. && -z * THINK_INTERVAL as f64 <= gap);
        }
        assert_eq!(pounce_velocity(start, [5., 0., 0.])[0], 0.78);
    }
}
