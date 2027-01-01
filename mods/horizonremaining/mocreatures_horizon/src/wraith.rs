use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityInvulnerabilityCheckEvent, EntityRenderState,
    EntityRenderer, GoalSpec, Hand, Heightmap, Holder, MobFilter, ParticleKey, ParticleOptions,
    Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag,
};

pub const WRAITH: &str = "mocreatures_horizon:wraith";
pub const FLAME: &str = "mocreatures_horizon:flame_wraith";
pub const SCRATCH: &str = "mocreatures_horizon:scratch_wraith";
static FLAME_PARTICLE: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

static LAST_ATTACK: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "wraith_last_attack",
    default: || -20,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn is_wraith(kind: &str) -> bool {
    matches!(kind, WRAITH | FLAME | SCRATCH)
}

pub fn register(registrar: &mut dyn Registrar) {
    let _ = FLAME_PARTICLE.set(registrar.particle_key("minecraft:flame"));
    for name in ["wraith", "flame_wraith", "scratch_wraith"] {
        let flame = name == "flame_wraith";
        registrar.declare_entity_attributes(name, "minecraft:zombie", vec![
            ("minecraft:max_health".into(), if flame { 25.0 } else { 20.0 }),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:attack_damage".into(), if flame { 4.0 } else { 3.0 }),
            ("minecraft:armor".into(), 0.0),
            ("minecraft:knockback_resistance".into(), 1.0),
            ("minecraft:scale".into(), 1.75 / 1.95),
            ("minecraft:safe_fall_distance".into(), 1024.0),
            ("minecraft:spawn_reinforcements".into(), 0.0),
        ]).expect("wraith attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Dark,
            biome_tag: Some(format!("mocreatures_horizon:{}_habitat", if flame { "flame_wraith" } else { "wraith" }).into()),
        }).expect("wraith habitat");
    }
}

pub fn try_spawn_scratch(host: &mut dyn ServerHost, id: u32) -> bool {
    let Some(entity) = host.entity(id) else { return false; };
    let Some(level) = entity.level(host) else { return false; };
    let Some(time) = level.game_time(host) else { return false; };
    let hash = (time as u64).rotate_left(32) ^ u64::from(id);
    let hash = (hash ^ (hash >> 17)).wrapping_mul(0x9e3779b97f4a7c15);
    if (hash >> 32) % 20 != 0 { return false; }
    if entity.nbt(host).is_some_and(|data| {
        matches!(data.get(&"PersistenceRequired".into()), Some(Tag::Byte(1)))
            || data.contains_key(&"CustomName".into())
    }) { return false; }
    let Some(dim) = level.dimension().id(host) else { return false; };
    let Some(pos) = entity.position(host) else { return false; };
    host.summon(&dim, SCRATCH, pos, mod_api::Compound::default()).is_some()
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
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Player, must_see: true, must_reach: false, interval: 10,
    });
    mob.add_target_goal(host, 3, &GoalSpec::NearestTarget {
        prey: MobFilter::Species(vec!["minecraft:iron_golem".into()]),
        must_see: true, must_reach: false, interval: 10,
    });
    if mob.no_ai(host) == Some(false) { let _ = entity.set_no_gravity(host, true); }
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if event.kind == FLAME && matches!(event.source.damage_type.trim_start_matches("minecraft:"),
        "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire") {
        event.invulnerable = true;
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let Some([x, y, z]) = entity.position(host) else { return; };
    let phase = time + i64::from(id);
    let flame = kind == FLAME;
    if flame {
        if entity.fire_ticks(host).is_some_and(|ticks| ticks > 0) { let _ = entity.clear_fire(host); }
        if phase.rem_euclid(8) == 0 && let Some(&key) = FLAME_PARTICLE.get() {
            let _ = level.send_particles(host, &ParticleOptions::simple(key), None,
                [x, y + 0.80, z], [0.22, 0.62, 0.22], 0.007, 2);
        }
        let at = [x.floor() as i32, y.floor() as i32, z.floor() as i32];
        if phase.rem_euclid(25) == 0 && level.get_sky_darken(host) == Some(0)
            && level.dimension().id(host).is_some_and(|dim| dim == "minecraft:overworld")
            && level.can_see_sky(host, at) == Some(true)
        {
            let _ = entity.hurt(host, "minecraft:generic", 2.0, None, None);
        }
    }
    if phase.rem_euclid(4) != 0 { return; }
    let Some(mob) = host.mob(entity) else { return; };
    if mob.no_ai(host) != Some(false) { return; }
    let eye = [x, y + 1.4, z];
    let target = mob.target(host).filter(|t| t.alive(host) == Some(true)).map(|t| t.entity());
    let heading = (phase.rem_euclid(593) as f64) * std::f64::consts::TAU / 593.0;
    let mut velocity = [heading.cos() * 0.05, 0.0, heading.sin() * 0.05];

    if let Some(target) = target && let Some([a, b, c]) = target.position(host) {
        let range = (a - x).hypot(c - z);
        let sees_target = level.line_of_sight(host, eye, [a, b + 0.85, c]) == Some(true);
        if range < 2.0 && (b - y).abs() < 1.65 && sees_target {
            let holder = Holder::Entity(id);
            let last = LAST_ATTACK.get_existing(host, holder).ok().flatten().unwrap_or(-20);
            if time - last >= 20 {
                let base = host.living(entity).and_then(|living| living.attribute_base(host, "minecraft:attack_damage"))
                    .unwrap_or(if flame { 4.0 } else { 3.0 }) as f32;
                let _ = LAST_ATTACK.set(host, holder, time);
                if let Some(living) = host.living(entity) { let _ = living.swing(host, Hand::Main, false); }
                if target.hurt(host, "minecraft:mob_attack", base, Some(entity), Some(entity)) == Some(true)
                    && flame && level.dimension().id(host).is_some_and(|dim| dim != "minecraft:the_nether")
                    && target.fire_immune(host) != Some(true)
                    && target.fire_ticks(host).is_some_and(|ticks| ticks < 600)
                {
                    let _ = target.set_remaining_fire_ticks(host, 600);
                }
            }
        }
        let speed = if range > 1.25 { 0.23 / range.max(0.1) } else { 0.0 };
        velocity = [(a - x) * speed, ((b + 0.32 - y) * 0.20).clamp(-0.18, 0.18), (c - z) * speed];
    } else {
        let below = [x, y - 2.7, z];
        let too_low = level.line_of_sight(host, [x, y + 0.08, z], below) == Some(false);
        let too_high = level.line_of_sight(host, [x, y + 0.08, z], [x, y - 8.0, z]) == Some(true);
        velocity[1] = if too_low { 0.14 } else if too_high { -0.09 } else { 0.02 * heading.sin() };
    }

    let [dx, dy, dz] = velocity;
    let next = [x + dx * 3.0, y + dy * 3.0, z + dz * 3.0];
    let clear_at = |offset: f64| level.line_of_sight(host,
        [x, y + offset, z], [next[0], next[1] + offset, next[2]]) == Some(true);
    if !clear_at(0.18) || !clear_at(1.58) {
        velocity = [0.0, if level.line_of_sight(host, eye, [x, y + 2.25, z]) == Some(true) { 0.16 } else { 0.0 }, 0.0];
    }
    if dx.hypot(dz) > 0.02 {
        let _ = entity.set_rotation(host, (-dx).atan2(dz).to_degrees() as f32, 0.0);
    }
    let _ = entity.set_velocity(host, velocity);
}

pub struct Wraith {
    pub flame: bool,
    pub rare: bool,
}

impl EntityRenderer for Wraith {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let (cloth, edge, trim, eyes) = if self.flame {
            (0x422832, 0x701f1d, 0xf0792d, 0xffdc72)
        } else if self.rare {
            (0x64556f, 0x312a4a, 0xac99c3, 0xf8e077)
        } else {
            (0x465669, 0x25354a, 0x879eb3, 0xbcebf0)
        };
        let phase = living.walk_animation_pos * 0.38;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        cube(draw, [-0.228, 0.573, -0.177], [0.228, 1.357, 0.169], cloth);
        cube(draw, [-0.236, 0.588, -0.181], [0.236, 0.733, 0.173], edge);
        cube(draw, [-0.213, 0.698, 0.164], [0.213, 0.736, 0.184], trim);
        for (i, x) in [-0.183_f32, -0.091, 0.045, 0.151].into_iter().enumerate() {
            let drift = (phase + i as f32).sin();
            let low = [0.27, 0.40, 0.24, 0.32][i];
            cube(draw, [x, low, -0.18 + drift * 0.02], [x + 0.084, 0.65, 0.15], if i % 2 == 0 { cloth } else { edge });
        }
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.28;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], 12.0 + phase.sin() * side * 13.0, [x, 1.27, 0.0]);
            cube(draw, [x - 0.080, 0.791, -0.077], [x + 0.08, 1.287, 0.081], edge);
            cube(draw, [x - 0.058, 0.745, -0.041], [x + 0.058, 0.866, 0.093], trim);
            draw.pop();
        }
        draw.push();
        let neck = [0.0, 1.294, 0.0];
        draw.rotate_about([0.0, 1.0, 0.0], -(state.yaw - living.body_rot), neck);
        draw.rotate_about([1.0, 0.0, 0.0], state.pitch, neck);
        cube(draw, [-0.220, 1.270, -0.204], [0.220, 1.744, 0.188], edge);
        cube(draw, [-0.172, 1.318, 0.184], [0.172, 1.622, 0.195], 0x1e2530);
        for x in [-0.086_f32, 0.086] {
            cube(draw, [x - 0.040, 1.480, 0.194], [x + 0.040, 1.520, 0.202], eyes);
        }
        cube(draw, [-0.176, 1.624, 0.152], [0.176, 1.655, 0.220], trim);
        draw.pop();
        draw.pop();
        Ok(())
    }
}

