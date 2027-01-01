use mod_api::{
    AttachmentType, ClipBlock, ClipFluid, EntityRef, Holder, Host, LevelRef, RandomSource,
    ServerHost,
};

#[derive(Clone, Copy)]
struct Flight {
    goal: [f64; 3],
    end: i64,
    landing: bool,
}

static FLIGHT: AttachmentType<Option<Flight>> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "wyvern_roaming_flight",
    default: || None,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn cancel(host: &mut dyn ServerHost, entity: EntityRef) {
    let key = Holder::Entity(entity.id());
    if FLIGHT.get_existing(host, key).ok().flatten().is_some() {
        let _ = FLIGHT.remove(host, key);
    }
}

pub fn tick(host: &mut dyn ServerHost, entity: EntityRef, level: LevelRef, at: [f64; 3], now: i64) -> bool {
    let key = Holder::Entity(entity.id());
    let mut flight = match FLIGHT.get_existing(host, key).ok().flatten().flatten() {
        Some(flight) => flight,
        None => {
            let Some(flight) = start(host, level, at, now) else { return false; };
            flight
        }
    };
    let [x, y, z] = at;
    let dx = flight.goal[0] - x;
    let dz = flight.goal[2] - z;
    let distance = dx.hypot(dz);
    flight.landing |= now >= flight.end || (distance < 0.8 && (y - flight.goal[1]).abs() < 0.8);
    let velocity = if flight.landing {
        landing_velocity(host, level, at)
    } else {
        let speed = if y < flight.goal[1] - 2.5 { 0.06 } else { 0.20 };
        let factor = speed / distance.max(1.0);
        let approach = [x + dx * factor * 6.0, y, z + dz * factor * 6.0];
        let rise = ((flight.goal[1] - y) * 0.18).clamp(-0.16, 0.29);
        let motion = [dx * factor, rise, dz * factor];
        if ground_below(host, level, approach, 18.0).is_some() && clear_step(host, level, at, motion) {
            Some(motion)
        } else {
            flight.landing = true;
            landing_velocity(host, level, at)
        }
    };
    let Some(velocity) = velocity.filter(|motion| !flight.landing || clear_step(host, level, at, *motion)) else {
        let _ = FLIGHT.remove(host, key);
        return false;
    };
    if FLIGHT.set(host, key, Some(flight)).is_err() { return false; }
    if let Some(mob) = host.mob(entity) { let _ = mob.stop(host); }
    if velocity[0].hypot(velocity[2]) > 0.02 {
        let yaw = (-velocity[0]).atan2(velocity[2]).to_degrees() as f32;
        let _ = entity.set_rotation(host, yaw, 0.0);
    }
    let _ = entity.set_no_gravity(host, true);
    let _ = entity.set_velocity(host, velocity);
    true
}

fn start(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], now: i64) -> Option<Flight> {
    let [x, y, z] = at;
    // This hook is called once per four ticks. Roll at the original average takeoff interval.
    let (heading, lift) = level.with_random(host, |random| {
        (random.next_int_bound(75) == Ok(0)).then(|| (
            random.next_int_bound(8).unwrap_or(0),
            f64::from(6 + random.next_int_bound(5).unwrap_or(0)),
        ))
    })??;
    let ground = ground_below(host, level, at, 0.35)?;
    if (y - ground).abs() > 0.35 { return None; }
    if level.line_of_sight(host, [x, y + 0.2, z], [x, y + 4.0, z]) != Some(true) {
        return None;
    }
    for offset in 0..8 {
        let angle = f64::from(heading + offset) * std::f64::consts::FRAC_PI_4;
        let [tx, tz] = [x + 9.0 * angle.cos(), z + 9.0 * angle.sin()];
        let target_ground = ground_below(host, level, [tx, y + 3.0, tz], 12.0);
        if target_ground.is_none_or(|floor| (floor - y).abs() > 5.0) { continue; }
        let goal = [tx, y + lift, tz];
        if level.line_of_sight(host, [x, y + lift + 1.3, z], [tx, y + lift + 1.3, tz]) == Some(true) {
            return Some(Flight { goal, end: now + 250, landing: false });
        }
    }
    None
}

fn landing_velocity(host: &dyn Host, level: LevelRef, at: [f64; 3]) -> Option<[f64; 3]> {
    let height = at[1] - ground_below(host, level, at, 18.0)?;
    (height > 0.25).then_some([0.0, (-height * 0.23).clamp(-0.25, -0.08), 0.0])
}

pub fn grounded(host: &mut dyn ServerHost, entity: EntityRef, level: LevelRef) -> bool {
    let key = Holder::Entity(entity.id());
    if FLIGHT.get_existing(host, key).ok().flatten().flatten().is_some() {
        return false;
    }
    entity.on_ground(host) == Some(true) || entity.position(host).is_some_and(|at| {
        ground_below(host, level, at, 0.25).is_some_and(|floor| (at[1] - floor).abs() <= 0.25)
    })
}

fn ground_below(host: &dyn Host, level: LevelRef, [x, y, z]: [f64; 3], depth: f64) -> Option<f64> {
    let block_at = [x, y, z].map(|v| v.floor() as i32);
    if !level.is_loaded(host, block_at) { return None; }
    let hit = level.clip(host, [x, y + 0.08, z], [x, y - depth, z], ClipBlock::Collider, ClipFluid::None)?;
    (!hit.miss && !hit.world_border && !hit.inside).then_some(hit.location[1])
}

fn clear_step(host: &dyn Host, level: LevelRef, [x, y, z]: [f64; 3], motion: [f64; 3]) -> bool {
    [0.10, 1.9].into_iter().all(|height| {
        let start = [x, y + height, z];
        let end = std::array::from_fn(|axis| start[axis] + motion[axis] * 2.5);
        level.line_of_sight(host, start, end) == Some(true)
    })
}
