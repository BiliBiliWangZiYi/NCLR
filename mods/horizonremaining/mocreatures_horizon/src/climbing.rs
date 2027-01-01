use mod_api::{AttachmentType, EntityRef, Holder, ServerHost};

const CLIMB_SPEED: f64 = 0.20;
const WALL_REACH: f64 = 0.065;

static DIRECTION: AttachmentType<[f64; 2]> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "rodent_wall_direction",
    default: || [0.0; 2],
    codec: None,
    copy_on_death: false,
    sync: false,
};

fn horizontal_unit(x: f64, z: f64) -> Option<[f64; 2]> {
    let distance = x.hypot(z);
    (distance > 0.005).then(|| [x / distance, z / distance])
}

pub fn before_tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return };
    let holder = Holder::Entity(entity.id());
    let previous = DIRECTION.get_existing(host, holder).ok().flatten();
    let moving = climb(host, entity, previous);
    match (previous, moving) {
        (old, Some(new)) if old != Some(new) => {
            let _ = DIRECTION.set(host, holder, new);
        }
        (Some(_), None) => {
            let _ = DIRECTION.remove(host, holder);
        }
        _ => {}
    }
}

fn climb(host: &mut dyn ServerHost, entity: EntityRef, previous: Option<[f64; 2]>) -> Option<[f64; 2]> {
    let mob = host.mob(entity)?;
    if mob.no_ai(host) != Some(false) || entity.is_in_water(host) == Some(true) {
        return None;
    }

    let position = entity.position(host)?;
    let level = entity.level(host)?;
    let [vel_x, vel_y, vel_z] = entity.velocity(host)?;
    let [min, max] = entity.bounding_box(host)?;
    let wanted = if mob.is_done(host) == Some(false) {
        mob.wanted_position(host)
    } else {
        mob.target(host).and_then(|target| target.entity().position(host))
            .filter(|target| target[1] > position[1] + 0.50)
    };
    let intended = wanted.and_then(|at| horizontal_unit(at[0] - position[0], at[2] - position[2]));
    let [dx, dz] = intended.or(previous).or_else(|| horizontal_unit(vel_x, vel_z))?;

    // Probe the leading side of the actual hitbox, above foot level so the floor does not count.
    let near_wall = [
        min[0] + dx * WALL_REACH, min[1] + 0.035, min[2] + dz * WALL_REACH,
        max[0] + dx * WALL_REACH, max[1], max[2] + dz * WALL_REACH,
    ];
    if level.has_collisions(host, near_wall) != Some(true) { return None; }

    let above = [min[0], min[1] + 0.04, min[2], max[0], max[1] + CLIMB_SPEED, max[2]];
    if level.has_collisions(host, above) != Some(false) { return None; }

    // Leave block collision and gravity to the stock engine.
    entity.set_velocity(host, [dx * WALL_REACH, vel_y.max(CLIMB_SPEED), dz * WALL_REACH])
        .then_some([dx, dz])
}
