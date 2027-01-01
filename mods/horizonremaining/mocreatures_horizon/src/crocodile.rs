use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityRef, EntityRenderState, EntityRenderer,
    GameMode, GoalSpec, Heightmap, Holder, Host, LevelRef, Registrar, ServerHost,
    SpawnLight, SpawnPlacementRule, SpawnPlacementType,
};

pub const ID: &str = "mocreatures_horizon:crocodile";

#[derive(Clone, Default)]
struct Activity {
    last_bite: i64,
    rest_until: i64,
    waypoint: Option<[f64; 3]>,
}

static ACTIVITY: AttachmentType<Activity> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "crocodile_activity",
    default: Activity::default,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    registrar.declare_entity_attributes("crocodile", "minecraft:wolf", vec![
        ("minecraft:max_health".into(), 25.0),
        ("minecraft:movement_speed".into(), 0.25),
        ("minecraft:attack_damage".into(), 5.0),
        ("minecraft:armor".into(), 6.0),
        ("minecraft:scale".into(), 0.50 / 0.85),
    ]).expect("crocodile attributes");
    registrar.declare_spawn_placement("crocodile", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: Some("mocreatures_horizon:crocodile_spawnable_on".into()),
        light: SpawnLight::Bright,
        biome_tag: Some("mocreatures_horizon:crocodile_habitat".into()),
    }).expect("crocodile habitat");
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 7, &GoalSpec::Stroll { speed: 0.9, interval: 90, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 9, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, 25.0);
}

fn can_hunt(host: &dyn Host, target: EntityRef, hunt_players: bool) -> bool {
    let Some(kind) = target.kind(host).map(|kind| kind.id(host)) else { return false; };
    if kind == "minecraft:player" {
        return hunt_players && target.spectator(host) != Some(true)
            && target.level(host).and_then(|level| level.online_players(host)).unwrap_or_default().into_iter()
                .any(|player| player.entity() == target && matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)));
    }
    matches!(kind.as_str(), "minecraft:parrot" | "minecraft:turtle")
        || ["bird_", "crab_", "mouse_", "rat_", "filch_lizard_", "ostrich_", "snake_", "turtle_"]
            .iter().any(|prefix| kind.strip_prefix("mocreatures_horizon:").is_some_and(|n| n.starts_with(prefix)))
        || kind == "mocreatures_horizon:turkey"
        || (super::fish::is_fish(&kind) && !kind.contains("dolphin") && !kind.contains("ray")
            && !kind.contains("jellyfish") && kind != super::fish::SHARK)
}

fn swim(host: &mut dyn ServerHost, croc: EntityRef, level: LevelRef, pos: [f64; 3], goal: [f64; 3], speed: f64) -> bool {
    let gap = [goal[0] - pos[0], goal[1] - pos[1], goal[2] - pos[2]];
    let length = gap[0].hypot(gap[2]).hypot(gap[1]);
    if length < 0.10 { return false; }
    let delta = gap.map(|n| n * speed / length);
    let ahead = [pos[0] + delta[0] * 2.0, pos[1] + delta[1] * 2.0 + 0.12, pos[2] + delta[2] * 2.0];
    if !super::fish::submerged(host, level, ahead) || level.line_of_sight(host, pos, ahead) != Some(true) { return false; }
    let yaw = (-gap[0]).atan2(gap[2]).to_degrees() as f32;
    let pitch = (-gap[1]).atan2(gap[0].hypot(gap[2])).to_degrees().clamp(-30.0, 30.0) as f32;
    let _ = croc.set_rotation(host, yaw, pitch);
    croc.set_velocity(host, delta)
}

fn wander_water(host: &dyn Host, level: LevelRef, pos: [f64; 3], phase: i64) -> Option<[f64; 3]> {
    let direction = (phase.rem_euclid(617) as f64) * std::f64::consts::TAU / 617.0;
    for step in 0..7 {
        let heading = direction + f64::from(step) * std::f64::consts::TAU / 7.0;
        for distance in [3.0, 1.2] {
            let at = [pos[0] + heading.cos() * distance, pos[1] + 0.10, pos[2] + heading.sin() * distance];
            if super::fish::submerged(host, level, at) && level.line_of_sight(host, pos, at) == Some(true) { return Some(at); }
        }
    }
    None
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(croc) = host.entity(id) else { return; };
    let Some(mob) = host.mob(croc) else { return; };
    let Some(living) = host.living(croc) else { return; };
    let Some(level) = croc.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let phase = time + i64::from(id);
    if phase % 4 != 0 || mob.no_ai(host) != Some(false) || living.alive(host) != Some(true) { return; }
    let Some(pos) = croc.position(host) else { return; };
    let wet = super::fish::submerged(host, level, [pos[0], pos[1] + 0.12, pos[2]]);
    if croc.no_gravity(host) != Some(wet) { let _ = croc.set_no_gravity(host, wet); }
    if wet && phase % 20 == 0 { let _ = croc.set_air_supply(host, 300); }
    let key = Holder::Entity(id);
    let mut active = ACTIVITY.get_existing(host, key).ok().flatten().unwrap_or_default();
    let mut changed = false;

    let peace = level.difficulty(host) == Some("peaceful");
    let mut target = mob.target(host).map(|living| living.entity());
    if phase % 20 == 0 || target.is_some_and(|target| host.living(target).and_then(|living| living.alive(host)) != Some(true)) {
        let attacker = living.last_attacker(host).filter(|&entity| {
            entity.kind(host).is_some_and(|kind| kind.id(host) != ID)
                && entity.distance_to_sqr(host, pos).is_some_and(|d| d <= 144.0)
                && host.living(entity).and_then(|living| living.alive(host)) == Some(true)
        });
        let candidates = level.entities_in(host, pos.map(|v| v - 10.0), pos.map(|v| v + 10.0)).unwrap_or_default();
        let nearby = candidates.into_iter().filter_map(|entity| {
            if !can_hunt(host, entity, !peace) || host.living(entity)?.alive(host) != Some(true) { return None; }
            let distance = entity.distance_to_sqr(host, pos)?;
            let at = entity.position(host)?;
            (distance <= 100.0 && level.line_of_sight(host, [pos[0], pos[1] + 0.28, pos[2]], [at[0], at[1] + 0.25, at[2]]) == Some(true))
                .then_some((distance, entity))
        }).min_by(|a,b| a.0.total_cmp(&b.0)).map(|(_, entity)| entity);
        let next = attacker.or(nearby);
        if target != next {
            let next_living = next.and_then(|entity| host.living(entity));
            let _ = mob.set_target(host, next_living);
            target = next;
        }
    }

    if let Some((prey, at)) = target.and_then(|prey| prey.position(host).map(|at| (prey, at))) {
        if active.rest_until > time { active.rest_until = 0; changed = true; }
        let distance = prey.distance_to_sqr(host, pos).unwrap_or(f64::INFINITY);
        if distance < 2.30 && time >= active.last_bite.saturating_add(20)
            && level.line_of_sight(host, [pos[0], pos[1] + 0.2, pos[2]], [at[0], at[1] + 0.22, at[2]]) == Some(true) {
            let _ = prey.hurt(host, "minecraft:mob_attack", 5.0, Some(croc), Some(croc));
            active.last_bite = time;
            changed = true;
        } else if wet {
            if !swim(host, croc, level, pos, at, 0.205) && phase % 20 == 0 { let _ = mob.move_to(host, at, 1.0); }
        } else if phase % 12 == 0 {
            let _ = mob.move_to(host, at, 1.0);
        }
    } else if wet {
        let choose = active.waypoint.is_none_or(|at| {
            (at[0] - pos[0]).hypot(at[2] - pos[2]) < 0.4 || !super::fish::submerged(host, level, at)
        });
        if choose || phase % 80 == 0 {
            active.waypoint = wander_water(host, level, pos, phase);
            changed = true;
        }
        if !active.waypoint.is_some_and(|goal| swim(host, croc, level, pos, goal, 0.115)) {
            let _ = croc.set_velocity(host, [0.0; 3]);
            active.waypoint = None;
            changed = true;
        }
    } else if active.rest_until > time {
        let _ = mob.stop(host);
    } else if phase.rem_euclid(500) == 0 {
        active.rest_until = time + 120;
        changed = true;
        let _ = mob.stop(host);
    } else if phase.rem_euclid(500) == 240 {
        let b = pos.map(|n| n.floor());
        let water = (-7_i32..=7).flat_map(|dx| (-7_i32..=7).map(move |dz| (dx,dz)))
            .filter(|(dx,dz)| dx * dx + dz * dz <= 49)
            .filter_map(|(dx,dz)| {
                let at = [b[0] + f64::from(dx) + 0.5, b[1], b[2] + f64::from(dz) + 0.5];
                super::fish::submerged(host, level, at).then_some((dx * dx + dz * dz, at))
            }).min_by_key(|(distance, _)| *distance);
        if let Some((_, at)) = water { let _ = mob.move_to(host, at, 0.9); }
    }
    if changed { let _ = ACTIVITY.set(host, key, active); }
}

pub struct Crocodile;

impl EntityRenderer for Crocodile {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let olive = 0x51613b;
        let dark = 0x343d31;
        let pale = 0x96956b;
        let flex = (living.walk_animation_pos * 0.55).sin() * living.walk_animation_speed;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        cube(draw, [-0.235, 0.068, -0.41], [0.235, 0.36, 0.31], olive);
        cube(draw, [-0.214, 0.047, -0.38], [0.214, 0.125, 0.35], pale);
        for x in [-0.095_f32, 0.095] {
            for n in 0..6 {
                let z = -0.36 + n as f32 * 0.11;
                cube(draw, [x-0.042, 0.344, z], [x+0.042, 0.405, z+0.076], dark);
            }
        }
        cube(draw, [-0.172, 0.143, 0.26], [0.172, 0.37, 0.50], olive);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.142;
            cube(draw, [x-0.042, 0.295, 0.441], [x+0.042, 0.393, 0.519], dark);
            cube(draw, [x-0.017, 0.357, 0.503], [x+0.017, 0.378, 0.524], 0xcdac60);
            for z in [-0.289_f32, 0.213] {
                draw.push();
                draw.rotate_about([0.0, 1.0, 0.0], side * z.signum() * flex * 32.0, [side*0.21, 0.14, z]);
                cube(draw, [side*0.28-0.085, 0.086, z-0.073], [side*0.28+0.085, 0.166, z+0.064], olive);
                cube(draw, [side*0.34-0.064, 0.014, z-0.052], [side*0.34+0.064, 0.091, z+0.137], dark);
                draw.pop();
            }
        }
        cube(draw, [-0.133, 0.171, 0.434], [0.133, 0.292, 0.872], olive);
        cube(draw, [-0.115, 0.128, 0.475], [0.115, 0.181, 0.856], pale);
        for z in [0.52, 0.63, 0.74, 0.81] {
            for x in [-0.112_f32, 0.112] {
                cube(draw, [x-0.012, 0.154, z], [x+0.012, 0.197, z+0.023], 0xddd6b4);
            }
        }
        draw.rotate_about([0.0, 1.0, 0.0], flex * 22.0 + (state.age * 0.16).sin() * if living.is_in_water { 23.0 } else { 5.0 }, [0.0,0.16,-0.39]);
        for (z, width) in [(-0.56,0.166),(-0.705,0.127),(-0.839,0.094),(-0.961,0.064),(-1.072,0.032)] {
            cube(draw, [-width, 0.079, z-0.019], [width, 0.16+width*0.52, z+0.16], olive);
        }
        draw.pop();
        Ok(())
    }
}

