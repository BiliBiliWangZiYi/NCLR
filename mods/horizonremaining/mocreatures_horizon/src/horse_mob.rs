use mod_api::{
    BlockEntityDrawContext, EntityInvulnerabilityCheckEvent, EntityRef, EntityRenderState,
    EntityRenderer, GoalSpec, Heightmap, Host, LivingDeathEvent, MobFilter,
    MobSpawnPlacementCheckEvent, Registrar, ServerHost, SpawnCheck, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType, SpawnReason,
};

pub const WIDTH: f32 = 1.3964844;
pub const HEIGHT: f32 = 1.6;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Horse {
    Undead,
    Skeleton,
    Bat,
    Nightmare,
}

impl Horse {
    pub const ALL: [Self; 4] = [Self::Undead, Self::Skeleton, Self::Bat, Self::Nightmare];

    pub fn path(self) -> &'static str {
        match self {
            Self::Undead => "undead_horse",
            Self::Skeleton => "skeleton_horse",
            Self::Bat => "bat_horse",
            Self::Nightmare => "nightmare",
        }
    }

    fn habitat(self) -> &'static str {
        match self {
            Self::Nightmare => "mocreatures_horizon:nightmare_habitat",
            _ => "mocreatures_horizon:hostile_horse_habitat",
        }
    }
}

pub fn kind(id: &str) -> Option<Horse> {
    let path = id.strip_prefix("mocreatures_horizon:")?;
    Horse::ALL.into_iter().find(|horse| horse.path() == path)
}

pub fn register(registrar: &mut dyn Registrar) {
    for horse in Horse::ALL {
        registrar.declare_entity_attributes(horse.path(), "minecraft:zombie", vec![
            ("minecraft:max_health".into(), 30.0),
            ("minecraft:attack_damage".into(), 4.0),
            ("minecraft:movement_speed".into(), 0.30),
            ("minecraft:spawn_reinforcements".into(), 0.0),
            ("minecraft:safe_fall_distance".into(), if horse == Horse::Bat { 1024.0 } else { 3.0 }),
        ]).expect("hostile horse attributes");
        registrar.declare_spawn_placement(horse.path(), SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Dark,
            biome_tag: Some(horse.habitat().into()),
        }).expect("hostile horse placement");
    }
}

pub fn placement(event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.reason == SpawnReason::Natural && event.pos.y < 50
        && matches!(kind(event.kind), Some(Horse::Undead | Horse::Skeleton))
    {
        *event.result = SpawnCheck::Fail;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 8, &GoalSpec::LookAtPlayer {
        range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
    mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    mob.add_target_goal(host, 2, &GoalSpec::NearestTarget {
        prey: MobFilter::Player, must_see: false, must_reach: false, interval: 10,
    });
    mob.add_target_goal(host, 3, &GoalSpec::NearestTarget {
        prey: MobFilter::Species(vec!["minecraft:iron_golem".into()]),
        must_see: true, must_reach: false, interval: 10,
    });
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if kind(event.kind) == Some(Horse::Nightmare) && matches!(
        event.source.damage_type.strip_prefix("minecraft:").unwrap_or(event.source.damage_type),
        "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire"
    ) {
        event.invulnerable = true;
    }
}

pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.cancelled || kind(event.kind) != Some(Horse::Undead) { return; }
    let Some(entity) = host.entity(event.entity) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(dimension) = level.dimension().id(host) else { return; };
    let Some([x, y, z]) = entity.position(host) else { return; };
    let _ = host.summon(&dimension, "minecraft:slime", [x - 0.125, y + 0.5, z - 0.125], Default::default());
}

pub fn tick(host: &mut dyn ServerHost, horse: Horse, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    if horse == Horse::Nightmare && entity.fire_ticks(host).is_some_and(|ticks| ticks > 0) {
        let _ = entity.clear_fire(host);
    }
    let Some(mob) = host.mob(entity) else { return; };
    if mob.no_ai(host) != Some(false) || host.living(entity).and_then(|living| living.alive(host)) != Some(true) {
        return;
    }
    let Some(level) = entity.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    let phase = now.wrapping_add(i64::from(id) * 17);
    let Some(at) = entity.position(host) else { return; };

    if phase % 100 == 0 && entity.is_vehicle(host) != Some(true) {
        find_rider(host, entity, level, at);
    }
    if horse != Horse::Bat || phase % 4 != 0 { return; }
    let target = mob.target(host).and_then(|target| target.entity().position(host));
    if let Some(target) = target && fly(host, entity, level, at, target) {
        return;
    }
    let _ = entity.set_no_gravity(host, false);
}

fn find_rider(host: &mut dyn ServerHost, mount: EntityRef, level: mod_api::LevelRef, [x, y, z]: [f64; 3]) {
    let Some(nearby) = level.entities_in(host, [x - 4., y - 2., z - 4.], [x + 4., y + 2., z + 4.]) else { return; };
    for rider in nearby {
        if rider.is_passenger(host) != Some(true)
            && rider.kind(host).is_some_and(|kind| matches!(kind.id(host).as_str(),
                "minecraft:skeleton" | "minecraft:zombie" | "mocreatures_horizon:silver_skeleton"))
            && host.living(rider).and_then(|living| living.alive(host)) == Some(true)
        {
            let _ = rider.start_riding(host, mount, false);
            break;
        }
    }
}

fn fly(host: &mut dyn ServerHost, horse: EntityRef, level: mod_api::LevelRef, [x, y, z]: [f64; 3], [tx, ty, tz]: [f64; 3]) -> bool {
    let dx = tx - x;
    let dz = tz - z;
    let distance = dx.hypot(dz);
    if distance < 0.05 || distance > 26.0 { return false; }
    if level.line_of_sight(host, [x, y + 1.1, z], [tx, ty + 1.1, tz]) != Some(true) {
        return false;
    }
    let has_ground = level.line_of_sight(host, [x, y + 0.05, z], [x, y - 10.0, z]) == Some(false);
    let rise = if has_ground {
        ((ty - y + if distance > 3.0 { 0.6 } else { 0.0 }) * 0.20).clamp(-0.23, 0.24)
    } else {
        -0.17
    };
    let speed = if distance > 1.55 { 0.28 / distance } else { 0.0 };
    let velocity = [dx * speed, rise, dz * speed];
    for half_width in [-0.69, 0.0, 0.69] {
        let side = [-dz / distance * half_width, dx / distance * half_width];
        for height in [0.08, 1.52] {
            let from = [x + side[0], y + height, z + side[1]];
            let to = std::array::from_fn(|axis| from[axis] + velocity[axis] * 1.8);
            if level.line_of_sight(host, from, to) != Some(true) { return false; }
        }
    }
    let _ = horse.set_no_gravity(host, true);
    let _ = horse.set_velocity(host, velocity);
    true
}

pub struct Renderer(pub Horse);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let (coat, mane, eyes) = match self.0 {
            Horse::Undead => (0x597049, 0x30352a, 0xcddd9c),
            Horse::Skeleton => (0xd7d0b7, 0x888176, 0x323029),
            Horse::Bat => (0x44354d, 0x211c2b, 0xe69160),
            Horse::Nightmare => (0x2f282c, 0xbc491e, 0xffbf49),
        };
        render_horse(state, draw, Appearance {
            coat, mane, eyes, skeletal: self.0 == Horse::Skeleton, feathered: false,
            winged: self.0 == Horse::Bat, horn: self.0 == Horse::Bat, scale: 1.0, markings: 0,
        })
    }
}

pub struct WildRenderer(pub &'static super::wild_horse::Breed);

impl EntityRenderer for WildRenderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let breed = self.0;
        let scale = breed.size() * state.living.as_ref().map_or(1.0, |living| living.age_scale);
        render_horse(state, draw, Appearance {
            coat: breed.coat, mane: breed.mane, eyes: 0x302722, skeletal: matches!(breed.number, 26..=28),
            feathered: breed.number != 32, winged: breed.flies(),
            horn: matches!(breed.number, 24 | 27 | 32 | 36 | 48..=59), scale, markings: breed.number,
        })
    }
}

struct Appearance {
    coat: u32, mane: u32, eyes: u32,
    skeletal: bool, feathered: bool, winged: bool, horn: bool, scale: f32, markings: u8,
}

fn render_horse(state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext, look: Appearance) -> Result<(), String> {
    let Some(living) = &state.living else { return Ok(()); };
    let Appearance { coat, mane, eyes, skeletal, feathered, winged, horn, scale, markings } = look;
        let ghost = matches!(markings, 21 | 22);
        if ghost && living.is_baby { return Ok(()); }
        let sprite = ghost.then(|| super::pet_ghost::sprite(state, true));
        let cube = |draw: &mut dyn BlockEntityDrawContext, from, to, tint| {
            if let Some(sprite) = sprite { super::pet_ghost::cube(draw, sprite, from, to, tint) }
            else { super::color_box(draw, from, to, tint) }
        };
        draw.push();
        draw.rotate_about([0., 1., 0.], -living.body_rot, [0.; 3]);
        let horizontal = if ghost { scale * 1.3 } else { scale };
        draw.scale([horizontal, scale, horizontal]);
        if living.death_time > 0. {
            draw.rotate_about([0., 0., 1.], (living.death_time / 20.).clamp(0., 1.) * 90., [0., 0.55, 0.]);
        }
        if skeletal {
            cube(draw, [-0.12, 0.99, -0.50], [0.12, 1.13, 0.55], coat);
            for rib in [-0.39, -0.20, -0.01, 0.18] {
                cube(draw, [-0.27, 0.79, rib], [0.27, 0.88, rib + 0.065], coat);
                for x in [-0.3, 0.23] {
                    cube(draw, [x, 0.82, rib], [x + 0.07, 1.10, rib + 0.065], coat);
                }
            }
        } else {
            cube(draw, [-0.30, 0.68, -0.52], [0.30, 1.15, 0.52], coat);
            if matches!(markings, 60 | 61 | 67) {
                for z in [-0.40, -0.23, -0.06, 0.11, 0.28, 0.45] {
                    cube(draw, [-0.301, 0.696, z], [0.301, 1.151, z + 0.062], mane);
                }
            } else if matches!(markings, 7 | 11 | 12 | 13 | 16 | 17) {
                for (i, z) in [-0.43, -0.20, 0.03, 0.25, 0.39].into_iter().enumerate() {
                    let size = if matches!(markings, 11 | 12 | 17) { 0.14 } else { 0.064 };
                    let y = 0.74 + ((i * 13 + usize::from(markings)) % 5) as f32 * 0.056;
                    for x in [-0.302, 0.300] {
                        cube(draw, [x, y, z], [x + 0.002, y + size, z + size], mane);
                    }
                }
            }
        }
        for (index, (x, z)) in [(-0.22, -0.40), (0.22, -0.40), (-0.22, 0.40), (0.22, 0.40)].into_iter().enumerate() {
            draw.push();
            let step = (living.walk_animation_pos * 0.68 + (index % 3 == 0) as i32 as f32 * std::f32::consts::PI).sin()
                * living.walk_animation_speed.min(1.0) * 43.;
            draw.rotate_about([1., 0., 0.], step, [x, 0.77, z]);
            let half = if skeletal { 0.073 } else { 0.10 };
            cube(draw, [x - half, 0.13, z - half], [x + half, 0.82, z + half], coat);
            cube(draw, [x - 0.11, 0., z - 0.13], [x + 0.11, 0.17, z + 0.11], mane);
            draw.pop();
        }
        draw.push();
        draw.rotate_about([0., 1., 0.], living.y_rot, [0., 1.07, -0.42]);
        draw.rotate_about([1., 0., 0.], living.x_rot.clamp(-28., 28.) * 0.55, [0., 1.07, -0.42]);
        cube(draw, [-0.17, 0.93, -0.52], [0.17, 1.43, -0.25], coat);
        cube(draw, [-0.18, 1.16, -0.72], [0.18, 1.44, -0.38], coat);
        cube(draw, [-0.14, 1.14, -0.85], [0.14, 1.31, -0.65], mane);
        cube(draw, [-0.08, 1.06, -0.28], [0.08, 1.48, -0.18], mane);
        for x in [-0.14, 0.08] {
            cube(draw, [x, 1.40, -0.49], [x + 0.06, 1.60, -0.40], coat);
        }
        cube(draw, [-0.185, 1.32, -0.65], [-0.168, 1.38, -0.58], eyes);
        cube(draw, [0.168, 1.32, -0.65], [0.185, 1.38, -0.58], eyes);
        if horn {
            cube(draw, [-0.038, 1.41, -0.69], [0.038, 1.62, -0.62], mane);
        }
        draw.pop();
        draw.push();
        draw.rotate_about([1., 0., 0.], -22., [0., 1.05, 0.53]);
        draw.rotate_about([0., 0., 1.], (state.age * 0.13).sin() * 12., [0., 1.05, 0.53]);
        cube(draw, [-0.071, 0.54, 0.48], [0.071, 1.06, 0.63], mane);
        draw.pop();
        if winged {
            for side in [-1.0_f32, 1.0] {
                draw.push();
                draw.rotate_about([0., 0., 1.], side * (state.age * 0.44).sin() * 38., [side * 0.24, 1.04, -0.05]);
                let (left, right) = if side < 0. { (-1.29, -0.21) } else { (0.21, 1.29) };
                if feathered {
                    for (layer, z) in [-0.18, -0.01, 0.14, 0.29].into_iter().enumerate() {
                        let cut = layer as f32 * 0.12;
                        let (a, b) = if side < 0. { (left + cut, right) } else { (left, right - cut) };
                        cube(draw, [a, 1.02, z], [b, 1.10, z + 0.13], coat);
                    }
                } else {
                    cube(draw, [left, 1.02, -0.20], [right, 1.10, 0.38], 0x674f71);
                }
                cube(draw, [left, 1.09, -0.24], [right, 1.15, -0.17], mane);
                draw.pop();
            }
        }
        draw.pop();
        Ok(())
  }
