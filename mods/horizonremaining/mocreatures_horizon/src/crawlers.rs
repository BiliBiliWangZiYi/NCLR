use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityRef, EntityRenderState, EntityRenderer,
    GoalSpec, Heightmap, Holder, Registrar, ServerHost, SpawnLight, SpawnPlacementRule,
    SpawnPlacementType,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Family { Ant, Maggot, Snail, Slug }

#[derive(Clone, Copy)]
pub struct Crawler {
    pub family: Family,
    pub body: u32,
    pub shell: u32,
}

pub const TYPES: &[(&str, Crawler)] = &[
    ("ant", Crawler { family: Family::Ant, body: 0x493025, shell: 0x624237 }),
    ("maggot", Crawler { family: Family::Maggot, body: 0xe4d8b4, shell: 0xada485 }),
    ("snail_brown", Crawler { family: Family::Snail, body: 0x8c8553, shell: 0x825b37 }),
    ("snail_green", Crawler { family: Family::Snail, body: 0x8f9a64, shell: 0x536331 }),
    ("snail_red", Crawler { family: Family::Snail, body: 0xca9b74, shell: 0xa34e35 }),
    ("snail_yellow", Crawler { family: Family::Snail, body: 0xb8a67a, shell: 0xe0b94f }),
    ("slug_black", Crawler { family: Family::Slug, body: 0x403e39, shell: 0x6c6355 }),
    ("slug_golden", Crawler { family: Family::Slug, body: 0xd3a04a, shell: 0xa2722c }),
];

static CARGO: AttachmentType<Option<EntityRef>> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "ant_carried_food",
    default: || None,
    codec: None,
    copy_on_death: false,
    sync: false,
};
static CARRIER: AttachmentType<Option<EntityRef>> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "ant_carrying_food",
    default: || None,
    codec: None,
    copy_on_death: false,
    sync: false,
};
static WITHDRAWN: AttachmentType<bool> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "snail_withdrawn",
    default: || false,
    codec: None,
    copy_on_death: false,
    sync: false,
};

fn find(kind: &str) -> Option<Crawler> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    TYPES.iter().find(|(id, _)| *id == path).map(|(_, crawler)| *crawler)
}

pub fn register(registrar: &mut dyn Registrar) {
    for &(id, crawler) in TYPES {
        let (habitat, health, speed, armor, height) = match crawler.family {
            Family::Ant => ("ant", 3.0, 0.28, 1.0, 0.20),
            Family::Maggot => ("maggot", 4.0, 0.10, 0.0, 0.20),
            Family::Snail | Family::Slug => ("snail", 4.0, 0.10, 2.0, 0.30),
        };
        registrar.declare_entity_attributes(id, "minecraft:cat", vec![
            ("minecraft:max_health".into(), health),
            ("minecraft:movement_speed".into(), speed),
            ("minecraft:armor".into(), armor),
            ("minecraft:scale".into(), height / 0.70),
            ("minecraft:safe_fall_distance".into(), 1024.0),
        ]).expect("crawler attributes");
        registrar.declare_spawn_placement(id, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Any,
            biome_tag: Some(format!("mocreatures_horizon:{habitat}_habitats").into()),
        }).expect("crawler spawn rule");
    }
}

pub fn rejects_template_item(kind: &str, item: &str) -> bool {
    matches!(item, "minecraft:cod" | "minecraft:salmon") && find(kind).is_some()
}

pub fn join(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some(crawler) = find(kind) else { return };
    let Some(mob) = host.entity(id).and_then(|entity| host.mob(entity)) else { return };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 1, &GoalSpec::Stroll {
        speed: if crawler.family == Family::Ant { 1.2 } else { 0.8 },
        interval: 30, water_avoiding: Some(0.85), swim: false, flying: false,
    });
}

pub fn before_tick(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some(crawler) = find(kind) else { return };
    let Some(entity) = host.entity(id) else { return };
    let Some(mob) = host.mob(entity) else { return };
    if mob.no_ai(host) != Some(false) || host.living(entity).and_then(|living| living.alive(host)) != Some(true) { return; }
    let Some(level) = entity.level(host) else { return };
    let Some(time) = level.game_time(host) else { return };
    match crawler.family {
        Family::Snail | Family::Slug | Family::Maggot => {
            if crawler.family == Family::Snail {
                let holder = Holder::Entity(entity.id());
                let withdrawn = WITHDRAWN.get_existing(host, holder).ok().flatten().unwrap_or(false);
                let threatened = if (time + i64::from(id)) % 8 == 0 { sees_threat(host, entity) } else { withdrawn };
                if threatened != withdrawn { let _ = WITHDRAWN.set(host, holder, threatened); }
                if threatened {
                    mob.stop(host);
                    if let Some([_, y, _]) = entity.velocity(host) { entity.set_velocity(host, [0.0, y.min(0.0), 0.0]); }
                    return;
                }
            }
            super::climbing::before_tick(host, id);
        }
        Family::Ant => carry_food(host, entity, time),
    }
}

fn sees_threat(host: &dyn ServerHost, entity: EntityRef) -> bool {
    let Some(level) = entity.level(host) else { return false };
    let Some(pos) = entity.position(host) else { return false };
    let Some(snail) = host.living(entity) else { return false };
    level.entities_in(host, pos.map(|v| v - 3.0), pos.map(|v| v + 3.0))
        .unwrap_or_default().into_iter().any(|other| {
            if other == entity || other.spectator(host) == Some(true)
                || other.distance_to_sqr(host, pos).is_none_or(|distance| distance > 9.0) {
                return false;
            }
            let Some(living) = host.living(other) else { return false };
            let Some([min, max]) = other.bounding_box(host) else { return false };
            let scale = living.attribute_value(host, "minecraft:scale").unwrap_or(1.0);
            living.alive(host) == Some(true) && (max[0] - min[0]) * scale > 0.5
                && (max[1] - min[1]) * scale > 0.5
                && snail.has_line_of_sight(host, other) == Some(true)
        })
}

fn carry_food(host: &mut dyn ServerHost, ant: EntityRef, time: i64) {
    let Some(pos) = ant.position(host) else { return };
    let Some(level) = ant.level(host) else { return };
    let ant_key = Holder::Entity(ant.id());
    if let Some(item) = CARGO.get_existing(host, ant_key).ok().flatten().flatten() {
        if host.item_entity(item).is_some() && item.level(host) == Some(level)
            && item.distance_to_sqr(host, pos).is_some_and(|distance| distance <= 2.25) {
            item.set_velocity(host, [0.0; 3]);
            item.teleport_to(host, [pos[0], pos[1] + 0.23, pos[2]], None);
            return;
        }
        let _ = CARGO.remove(host, ant_key);
    }

    if (time + i64::from(ant.id())) % 16 != 0 { return; }
    let mut closest = 64.0;
    let mut found = None;
    for item in level.entities_in(host, pos.map(|v| v - 8.0), pos.map(|v| v + 8.0)).unwrap_or_default() {
        let Some(drop) = host.item_entity(item) else { continue };
        let Some(stack) = drop.stack(host) else { continue };
        if host.item_default_component(stack.item(), "minecraft:food").is_none() { continue; }
        let Some(distance) = item.distance_to_sqr(host, pos) else { continue };
        if distance >= closest { continue; }
        let key = Holder::Entity(item.id());
        if let Some(owner) = CARRIER.get_existing(host, key).ok().flatten().flatten() {
            if CARGO.get_existing(host, Holder::Entity(owner.id())).ok().flatten().flatten() == Some(item)
                && host.living(owner).and_then(|living| living.alive(host)) == Some(true) {
                continue;
            }
        }
        closest = distance;
        found = Some(item);
    }
    let Some(item) = found else { return };
    if closest >= 1.0 {
        if let (Some(mob), Some(target)) = (host.mob(ant), item.position(host)) {
            mob.move_to(host, target, 1.2);
        }
        return;
    }
    if CARRIER.set(host, Holder::Entity(item.id()), Some(ant)).is_ok() {
        let _ = CARGO.set(host, ant_key, Some(item));
    }
}

impl EntityRenderer for Crawler {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()); };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        let step = entity.age * 0.34;
        match self.family {
            Family::Ant => {
                for (z, half, tall) in [(-0.072_f32, 0.045, 0.09), (0.0, 0.027, 0.066), (0.065, 0.038, 0.08)] {
                    super::color_box(draw, [-half, 0.031, z - 0.046], [half, tall, z + 0.038], self.body);
                }
                for side in [-1.0_f32, 1.0] {
                    for (index, z) in [-0.056_f32, 0.0, 0.055].into_iter().enumerate() {
                        let x = side * 0.049;
                        let offset = (step + index as f32 * 3.14).sin() * living.walk_animation_speed * 0.02;
                        super::color_box(draw, [x - 0.041, 0.008, z - 0.011 + offset],
                            [x + 0.041, 0.035, z + 0.005 + offset], self.shell);
                    }
                }
            }
            Family::Maggot => {
                for i in 0..5 {
                    let z = (i as f32 - 2.0) * 0.038;
                    let y = (step + z * 26.0).sin() * 0.012 * living.walk_animation_speed;
                    super::color_box(draw, [-0.052, 0.012 + y, z - 0.021], [0.052, 0.079 + y, z + 0.020],
                        if i % 2 == 0 { self.body } else { self.shell });
                }
            }
            Family::Snail | Family::Slug => {
                super::color_box(draw, [-0.072, 0.0, -0.163], [0.072, 0.053, 0.124], self.body);
                super::color_box(draw, [-0.053, 0.037, 0.085], [0.053, 0.104, 0.16], self.body);
                for x in [-0.035_f32, 0.035] {
                    super::color_box(draw, [x - 0.012, 0.088, 0.128], [x + 0.012, 0.16, 0.15], self.shell);
                }
                if self.family == Family::Snail {
                    super::color_box(draw, [-0.077, 0.039, -0.104], [0.077, 0.195, 0.066], self.shell);
                    super::color_box(draw, [-0.046, 0.08, -0.081], [0.046, 0.178, 0.045], self.body);
                }
            }
        }
        draw.pop();
        Ok(())
    }
}
