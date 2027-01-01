use mod_api::{
    AttachmentCodec, AttachmentType, BlockEntityDrawContext, Compound, EntityRef,
    EntityRenderState, EntityRenderer, GameMode, GoalSpec, Heightmap, Holder, Host,
    LevelRef, ParticleKey, ParticleOptions, Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag,
};

pub const ID: &str = "mocreatures_horizon:mole";
const SCALE: f64 = 0.5 / 0.85;
const DIGGING: i32 = 1;
const BURIED: i32 = 2;
static SOIL_PARTICLES: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();
const PEEKING: i32 = 3;
static BURROW: AttachmentType<Compound> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "mole_burrow",
    default: Compound::default,
    codec: Some(AttachmentCodec {
        encode: |state| Ok(state.clone()),
        decode: |state| Ok(state.clone()),
    }),
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    let _ = SOIL_PARTICLES.set(registrar.particle_key("minecraft:block"));
    registrar.declare_entity_attributes("mole", "minecraft:wolf", vec![
        ("minecraft:max_health".into(), 6.0),
        ("minecraft:movement_speed".into(), 0.2),
        ("minecraft:scale".into(), SCALE),
    ]).expect("mole attributes");
    registrar.declare_spawn_placement("mole", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: Some("mocreatures_horizon:mole_soil".into()),
        light: SpawnLight::Any,
        biome_tag: Some("mocreatures_horizon:mole_habitat".into()),
    }).expect("mole spawn placement");
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() {
        mob.remove_goal(host, goal.id);
    }
    for goal in mob.target_goals(host).unwrap_or_default() {
        mob.remove_target_goal(host, goal.id);
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::Stroll {
        speed: 1.0, interval: 100, water_avoiding: Some(0.8), swim: false, flying: false,
    });
    mob.add_goal(host, 4, &GoalSpec::LookAtPlayer {
        range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    super::sizes::restore_wolf_max_health(host, entity, 6.0);
}

fn diggable(host: &dyn Host, level: LevelRef, pos: [f64; 3]) -> bool {
    let tile = [pos[0].floor() as i32, (pos[1] - 0.5).floor() as i32, pos[2].floor() as i32];
    level.block_state(host, tile).and_then(|state| host.block_in_tag(state.block(), "mocreatures_horizon:mole_soil")) == Some(true)
}

fn scatter_soil(host: &mut dyn ServerHost, level: LevelRef, pos: [f64; 3]) {
    let tile = [pos[0].floor() as i32, (pos[1] - 0.5).floor() as i32, pos[2].floor() as i32];
    if let (Some(&key), Some(state)) = (SOIL_PARTICLES.get(), level.block_state(host, tile)) {
        let _ = level.send_particles(host, &ParticleOptions::simple(key), Some(state), pos, [0.18, 0.09, 0.18], 0.1, 7);
    }
}

fn danger(host: &dyn Host, level: LevelRef, entity: EntityRef, pos: [f64; 3]) -> bool {
    let players = level.online_players(host).unwrap_or_default();
    level.entities_in(host, pos.map(|n| n - 4.0), pos.map(|n| n + 4.0))
        .unwrap_or_default().into_iter().any(|other| {
            if other == entity || other.kind(host).is_some_and(|kind| kind.id(host) == ID)
                || host.living(other).and_then(|living| living.alive(host)) != Some(true)
                || players.iter().any(|player| player.entity() == other && player.game_mode(host) == Some(GameMode::Spectator))
            {
                return false;
            }
            let Some([min, max]) = other.bounding_box(host) else { return false; };
            if max[0] - min[0] < 0.5 && max[1] - min[1] < 0.5 { return false; }
            let eyes = [pos[0], pos[1] + 0.26, pos[2]];
            let target = [(min[0] + max[0]) * 0.5, min[1] * 0.25 + max[1] * 0.75, (min[2] + max[2]) * 0.5];
            level.line_of_sight(host, eyes, target) == Some(true)
        })
}

struct Burrow {
    stage: i32,
    until: i64,
    y: f64,
    invulnerable: bool,
}

impl Burrow {
    fn read(host: &mut dyn ServerHost, key: Holder) -> Option<Self> {
        let data = BURROW.get_existing(host, key).ok()??;
        let (Tag::Int(stage), Tag::Long(until), Tag::Double(y), Tag::Byte(invulnerable)) = (
            data.get(&"stage".into())?, data.get(&"until".into())?,
            data.get(&"y".into())?, data.get(&"invulnerable".into())?,
        ) else { return None; };
        Some(Self { stage: *stage, until: *until, y: f64::from_bits(*y), invulnerable: *invulnerable != 0 })
    }

    fn save(&self, host: &mut dyn ServerHost, key: Holder) {
        let _ = BURROW.set(host, key, [
            ("stage".into(), Tag::Int(self.stage)),
            ("until".into(), Tag::Long(self.until)),
            ("y".into(), Tag::Double(self.y.to_bits())),
            ("invulnerable".into(), Tag::Byte(i8::from(self.invulnerable))),
        ].into());
    }
}

fn position(host: &mut dyn ServerHost, entity: EntityRef, x: f64, y: f64, z: f64, pitch: f32) {
    let _ = entity.set_velocity(host, [0.0; 3]);
    let yaw = entity.rotation(host).map_or(0.0, |rotation| rotation[0]);
    let _ = entity.teleport_to(host, [x, y, z], Some([yaw, pitch]));
}

pub fn tick(host: &mut dyn ServerHost, id: u32) -> bool {
    let Some(entity) = host.entity(id) else { return false; };
    let Some(living) = host.living(entity) else { return false; };
    if living.alive(host) != Some(true) { return false; }
    let Some(level) = entity.level(host) else { return false; };
    let Some(time) = level.game_time(host) else { return false; };
    let Some([x, y, z]) = entity.position(host) else { return false; };
    let key = Holder::Entity(id);
    let ai = host.mob(entity).and_then(|mob| mob.no_ai(host)) == Some(false);
    let Some(mut burrow) = Burrow::read(host, key) else {
        if (time + i64::from(id)) % 5 != 0 || !ai || entity.on_ground(host) != Some(true)
            || !diggable(host, level, [x, y, z]) || !danger(host, level, entity, [x, y, z])
        {
            return false;
        }
        let prior = entity.permanently_invulnerable(host).unwrap_or(false);
        Burrow { stage: DIGGING, until: time + 12, y, invulnerable: prior }.save(host, key);
        scatter_soil(host, level, [x, y, z]);
        position(host, entity, x, y - 0.12, z, 45.0);
        return true;
    };
    if !ai || !diggable(host, level, [x, burrow.y, z]) {
        position(host, entity, x, burrow.y, z, 0.0);
        let _ = entity.set_invulnerable(host, burrow.invulnerable);
        let _ = BURROW.remove(host, key);
        return false;
    }
    if time < burrow.until && burrow.stage != PEEKING { return true; }
    match burrow.stage {
        DIGGING => {
            scatter_soil(host, level, [x, y, z]);
            position(host, entity, x, burrow.y - 0.65, z, 0.0);
            let _ = entity.set_invulnerable(host, true);
            burrow.stage = BURIED;
            burrow.until = time + 20;
        }
        BURIED if danger(host, level, entity, [x, burrow.y, z]) => {
            burrow.until = time + 20;
        }
        BURIED => {
            position(host, entity, x, burrow.y - 0.19, z, -50.0);
            let _ = entity.set_invulnerable(host, burrow.invulnerable);
            burrow.stage = PEEKING;
            burrow.until = time + 24;
        }
        PEEKING if time >= burrow.until || (time % 4 == 0 && danger(host, level, entity, [x, burrow.y, z])) => {
            position(host, entity, x, burrow.y - 0.65, z, 0.0);
            let _ = entity.set_invulnerable(host, true);
            burrow.stage = BURIED;
            burrow.until = time + 20;
        }
        _ => return true,
    }
    burrow.save(host, key);
    true
}

pub struct Mole;

impl EntityRenderer for Mole {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        if state.pitch.abs() > 25.0 {
            draw.rotate_about([1.0, 0.0, 0.0], state.pitch * 0.55, [0.0, 0.15, 0.05]);
        }
        cube(draw, [-0.204, 0.07, -0.308], [0.204, 0.426, 0.185], 0x493a41);
        cube(draw, [-0.152, 0.075, -0.367], [0.152, 0.330, -0.255], 0x493a41);
        cube(draw, [-0.042, 0.063, -0.466], [0.042, 0.147, -0.352], 0x9c6768);
        cube(draw, [-0.145, 0.108, 0.131], [0.145, 0.359, 0.354], 0x51424b);
        cube(draw, [-0.085, 0.113, 0.325], [0.085, 0.235, 0.462], 0x63505a);
        cube(draw, [-0.046, 0.162, 0.445], [0.046, 0.226, 0.493], 0xc98686);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.197;
            let swing = (living.walk_animation_pos * 0.8).sin() * side * 25.0 * living.walk_animation_speed;
            draw.push();
            draw.rotate_about([1.0, 0.0, 0.0], swing, [x, 0.12, 0.18]);
            cube(draw, [x - 0.093, 0.032, 0.100], [x + 0.093, 0.141, 0.307], 0xb67d7d);
            for offset in [-0.063_f32, -0.021, 0.021, 0.063] {
                cube(draw, [x + offset - 0.009, 0.036, 0.305], [x + offset + 0.009, 0.074, 0.364], 0xdcbfae);
            }
            draw.pop();
            cube(draw, [x - 0.056, 0.017, -0.300], [x + 0.056, 0.080, -0.156], 0x936065);
            let eye = side * 0.130;
            cube(draw, [eye - 0.018, 0.276, 0.342], [eye + 0.018, 0.302, 0.360], 0x1d1820);
        }
        draw.pop();
        Ok(())
    }
}
