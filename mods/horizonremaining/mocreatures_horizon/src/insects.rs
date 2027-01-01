use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityRenderState, EntityRenderer, GoalSpec,
    Heightmap, Holder, Host, LightLayer, LivingChangeTargetEvent, MobFilter, Registrar, ServerHost, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Family { Butterfly, Moth, Dragonfly, Firefly, Fly, Cricket, Grasshopper, Bee, Roach }

#[derive(Clone, Copy)]
pub struct Insect {
    pub family: Family,
    pub wing: u32,
    pub accent: u32,
}

pub const TYPES: &[(&str, Insect)] = &[
    ("butterfly_tortoiseshell", Insect { family: Family::Butterfly, wing: 0xc76524, accent: 0x4f3530 }),
    ("butterfly_leopard", Insect { family: Family::Butterfly, wing: 0xec8e32, accent: 0x583331 }),
    ("butterfly_staff_sergeant", Insect { family: Family::Butterfly, wing: 0x3c3229, accent: 0xf4e1b0 }),
    ("butterfly_lemon_emigrant", Insect { family: Family::Butterfly, wing: 0xbdd359, accent: 0x74873e }),
    ("butterfly_blue_morpho", Insect { family: Family::Butterfly, wing: 0x418ada, accent: 0x224977 }),
    ("butterfly_small_white", Insect { family: Family::Butterfly, wing: 0xe7e3c9, accent: 0x7a796b }),
    ("butterfly_red_admiral", Insect { family: Family::Butterfly, wing: 0x352a28, accent: 0xcf5938 }),
    ("moth_yellow_shell", Insect { family: Family::Moth, wing: 0xb2964a, accent: 0xe6cc86 }),
    ("moth_common_idia", Insect { family: Family::Moth, wing: 0x82745d, accent: 0xc1b08e }),
    ("moth_peach_blossom", Insect { family: Family::Moth, wing: 0x665446, accent: 0xd6a9a4 }),
    ("dragonfly_blue", Insect { family: Family::Dragonfly, wing: 0xadcdd3, accent: 0x31689e }),
    ("dragonfly_cyan", Insect { family: Family::Dragonfly, wing: 0xaacdcf, accent: 0x45948c }),
    ("dragonfly_green", Insect { family: Family::Dragonfly, wing: 0xc0cba9, accent: 0x608f36 }),
    ("dragonfly_red", Insect { family: Family::Dragonfly, wing: 0xc6bfb3, accent: 0xa74232 }),
    ("bee", Insect { family: Family::Bee, wing: 0xded6a8, accent: 0xe5ae35 }),
    ("roach", Insect { family: Family::Roach, wing: 0x8d493a, accent: 0x78442d }),
    ("firefly", Insect { family: Family::Firefly, wing: 0x9c8351, accent: 0xe2e962 }),
    ("fly", Insect { family: Family::Fly, wing: 0xc2c7c2, accent: 0x833728 }),
    ("grasshopper_bright_green", Insect { family: Family::Grasshopper, wing: 0x628338, accent: 0xb8ad54 }),
    ("grasshopper_olive_green", Insect { family: Family::Grasshopper, wing: 0x59633a, accent: 0x82894b }),
    ("cricket_brown", Insect { family: Family::Cricket, wing: 0x673d29, accent: 0x997750 }),
    ("cricket_light_brown", Insect { family: Family::Cricket, wing: 0xaa895e, accent: 0xd1ab73 }),
];

static LAST_HOP: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "insect_last_hop",
    default: || -31,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub(crate) fn find(kind: &str) -> Option<Insect> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    TYPES.iter().find(|(id, _)| *id == path).map(|(_, insect)| *insect)
}

pub fn register(registrar: &mut dyn Registrar) {
    for &(id, insect) in TYPES {
        let cricket = insect.family == Family::Cricket;
        let template = if cricket { "minecraft:cat" } else { "minecraft:parrot" };
        let height = if cricket { 0.70 } else { 0.90 };
        let armor = if matches!(insect.family, Family::Dragonfly | Family::Firefly | Family::Cricket | Family::Grasshopper | Family::Roach) { 1.0 } else { 0.0 };
        let scale = 0.30 / height;
        let mut attributes = vec![
            ("minecraft:max_health".into(), 4.0),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:armor".into(), armor),
            ("minecraft:scale".into(), scale),
            ("minecraft:safe_fall_distance".into(), 1024.0),
        ];
        if !cricket { attributes.push(("minecraft:flying_speed".into(), 0.60)); }
        if insect.family == Family::Bee { attributes.push(("minecraft:attack_damage".into(), 1.0)); }
        registrar.declare_entity_attributes(id, template, attributes).expect("insect attributes");
        registrar.declare_spawn_placement(id, SpawnPlacementRule {
            placement: if cricket || matches!(insect.family, Family::Grasshopper | Family::Roach) { SpawnPlacementType::OnGround } else { SpawnPlacementType::NoRestrictions },
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: None,
            light: SpawnLight::Any,
            biome_tag: Some(format!("mocreatures_horizon:{}_habitats", insect.habitat()).into()),
        }).expect("insect spawn rule");
    }
}

impl Insect {
    fn habitat(self) -> &'static str {
        match self.family {
            Family::Butterfly | Family::Moth => "butterfly",
            Family::Dragonfly => "dragonfly",
            Family::Firefly => "firefly",
            Family::Fly => "fly",
            Family::Cricket => "cricket",
            Family::Grasshopper => "grasshopper",
            Family::Bee => "bee",
            Family::Roach => "roach",
        }
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some(insect) = find(kind) else { return };
    let Some(mob) = host.entity(id).and_then(|entity| host.mob(entity)) else { return };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    let flying = insect.family != Family::Cricket;
    mob.add_goal(host, 0, &GoalSpec::Float);
    if insect.family == Family::Bee {
        mob.add_goal(host, 1, &GoalSpec::MeleeAttack { speed: 1.15, follow_unseen: true });
        mob.add_target_goal(host, 1, &GoalSpec::HurtByTarget { alert: false });
    } else if insect.family == Family::Roach {
        mob.add_goal(host, 1, &GoalSpec::AvoidEntity {
            what: MobFilter::Player, max_dist: 6.0, walk: 0.8, sprint: 1.3,
        });
    }
    let preferred_food = match insect.family {
        Family::Fly | Family::Roach => &["minecraft:rotten_flesh"][..],
        Family::Bee => &["minecraft:dandelion", "minecraft:poppy", "minecraft:blue_orchid",
            "minecraft:allium", "minecraft:azure_bluet", "minecraft:oxeye_daisy",
            "minecraft:red_tulip", "minecraft:orange_tulip", "minecraft:white_tulip",
            "minecraft:pink_tulip", "minecraft:cornflower", "minecraft:lily_of_the_valley"][..],
        _ => &[],
    };
    if !preferred_food.is_empty() {
        mob.add_goal(host, 2, &GoalSpec::Tempt {
            speed: 1.0, items: preferred_food.iter().map(|item| (*item).to_owned()).collect(), can_scare: false,
        });
    }
    mob.add_goal(host, 5, &GoalSpec::Stroll {
        speed: if flying { 0.8 } else { 1.2 }, interval: 25,
        water_avoiding: Some(0.85), swim: false, flying,
    });
}

pub fn restrict_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    let entity = event.mob.entity();
    if event.new_target.is_some()
        && entity.kind(host).is_some_and(|kind| kind.id(host) == "mocreatures_horizon:bee")
        && entity.level(host).and_then(|level| level.difficulty(host)) == Some("peaceful") {
        *event.new_target = None;
    }
}

pub fn rejects_template_item(kind: &str, item: &str) -> bool {
    find(kind).is_some() && matches!(item, "minecraft:cookie" | "minecraft:cod" | "minecraft:salmon" |
        "minecraft:wheat_seeds" | "minecraft:melon_seeds" | "minecraft:pumpkin_seeds" |
        "minecraft:beetroot_seeds" | "minecraft:torchflower_seeds" | "minecraft:pitcher_pod")
}

pub fn before_tick(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some(insect) = find(kind) else { return };
    
    let Some(entity) = host.entity(id) else { return };
    let Some(mob) = host.mob(entity) else { return };
    if mob.no_ai(host) != Some(false) { return; }
    let Some(level) = entity.level(host) else { return };
    let Some(time) = level.game_time(host) else { return };
    if matches!(insect.family, Family::Cricket | Family::Grasshopper) {
        if entity.on_ground(host) != Some(true) { return; }
        let Some([x, _, z]) = entity.velocity(host) else { return };
        if x.abs().max(z.abs()) <= 0.05 { return; }
        let holder = Holder::Entity(entity.id());
        let last = LAST_HOP.get_existing(host, holder).ok().flatten().unwrap_or(-31);
        if time - last >= 31 && entity.set_velocity(host, [x * 5.0, 0.45, z * 5.0]) {
            let _ = LAST_HOP.set(host, holder, time);
        }
        return;
    }

    if insect.family == Family::Roach && (time + i64::from(id)) % 8 == 0 {
        flee_nearby_creature(host, entity);
    }
    flutter(host, entity, insect.family, time);
    if !matches!(insect.family, Family::Moth | Family::Fly) { return; }
    if insect.family == Family::Fly && mob.is_done(host) == Some(false) { return; }
    if (time + i64::from(id)) % 32 != 0 { return; }
    let Some(pos) = entity.position(host) else { return };
    let [x, y, z] = pos.map(|v| v.floor() as i32);
    let Some(mut best) = level.brightness(host, LightLayer::Block, [x, y, z]) else { return };
    let mut target = None;
    for (dx, dy, dz) in [(2,0,0),(-2,0,0),(0,0,2),(0,0,-2),(0,2,0),(0,-2,0)] {
        let at = [x + dx, y + dy, z + dz];
        if let Some(light) = level.brightness(host, LightLayer::Block, at) && light > best {
            best = light;
            target = Some(at.map(|v| f64::from(v) + 0.5));
        }
    }
    if let Some(at) = target { mob.move_to(host, at, 1.0); }
}

fn flee_nearby_creature(host: &mut dyn ServerHost, roach: mod_api::EntityRef) {
    if roach.on_ground(host) != Some(true) { return; }
    let Some(level) = roach.level(host) else { return; };
    let Some(at) = roach.position(host) else { return; };
    let Some(eyes) = roach.eye_position(host) else { return; };
    let mut nearest = 36.0;
    let mut away = None;
    for other in level.entities_in(host, at.map(|v| v - 6.0), at.map(|v| v + 6.0)).unwrap_or_default() {
        if other == roach || other.spectator(host) == Some(true) { continue; }
        let Some(living) = host.living(other) else { continue; };
        if living.alive(host) != Some(true) { continue; }
        let Some(peer) = other.position(host) else { continue; };
        let [x, z] = [at[0] - peer[0], at[2] - peer[2]];
        let flat = x.hypot(z);
        let distance = flat * flat + (at[1] - peer[1]).powi(2);
        if flat < 0.05 || distance >= nearest { continue; }
        if other.kind(host).is_some_and(|kind| {
            let id = kind.id(host);
            find(&id).is_some() || super::crab::is_crab(&id)
        }) { continue; }
        let Some([min, max]) = other.bounding_box(host) else { continue; };
        let scale = living.attribute_value(host, "minecraft:scale").unwrap_or(1.0);
        if ((max[0] - min[0]).max(max[1] - min[1])) * scale <= 0.3 { continue; }
        let Some(target_eyes) = other.eye_position(host) else { continue; };
        if level.line_of_sight(host, eyes, target_eyes) != Some(true) { continue; }
        nearest = distance;
        away = Some([x / flat, z / flat]);
    }
    if let Some([x, z]) = away {
        let _ = roach.set_velocity(host, [x * 0.28, 0.12, z * 0.28]);
    }
}

fn flutter(host: &mut dyn ServerHost, entity: mod_api::EntityRef, family: Family, time: i64) {
    let (period, clearance, lift) = match family {
        Family::Butterfly => (82, 1.0, 0.12),
        Family::Moth => (116, 1.25, 0.11),
        Family::Dragonfly => (65, 1.65, 0.18),
        Family::Firefly => (90, 0.95, 0.10),
        Family::Fly => (58, 1.25, 0.15),
        Family::Bee => (75, 1.4, 0.13),
        Family::Roach => (140, 0.6, 0.11),
        Family::Cricket | Family::Grasshopper => return,
    };
    let phase = (time + i64::from(entity.id()) * 13).rem_euclid(period);
    if phase >= 14 { return; }
    let Some(level) = entity.level(host) else { return; };
    let Some([min, max]) = entity.bounding_box(host) else { return; };
    let ground = [min[0], min[1] - clearance, min[2], max[0], min[1], max[2]];
    let across = level.has_collisions(host, ground) == Some(true);
    let [x, y, z] = entity.position(host).unwrap_or(min);
    let water = level.fluid_height(host, [x.floor() as i32, (y - clearance).floor() as i32, z.floor() as i32])
        .is_some_and(|height| height > 0.0);
    if !across && !water { return; }
    let overhead = [min[0], max[1], min[2], max[0], max[1] + lift, max[2]];
    if level.has_collisions(host, overhead) != Some(false) { return; }
    if let Some([x, y, z]) = entity.velocity(host) && y < lift {
        entity.set_velocity(host, [x, lift, z]);
    }
}

impl EntityRenderer for Insect {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()); };
        let body = if matches!(self.family, Family::Cricket | Family::Grasshopper) { self.wing } else { 0x322c26 };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale * (if matches!(self.family, Family::Butterfly) { 0.7 } else { 1.0 }); 3]);
        if !super::color_box(draw, [-0.042, 0.100, -0.12], [0.042, 0.17, 0.121], body) {
            draw.pop();
            return Err("Missing insect sprite".into());
        }
        super::color_box(draw, [-0.053, 0.118, 0.097], [0.053, 0.185, 0.175], self.accent);
        if self.family == Family::Dragonfly {
            super::color_box(draw, [-0.027, 0.112, -0.30], [0.027, 0.153, -0.08], self.accent);
        }
        if self.family == Family::Bee {
            for (i, z) in [-0.13_f32, -0.07, -0.01, 0.05].into_iter().enumerate() {
                super::color_box(draw, [-0.054, 0.099, z], [0.054, 0.181, z + 0.038],
                    if i % 2 == 0 { self.accent } else { 0x302824 });
            }
        }
        if self.family == Family::Roach {
            super::color_box(draw, [-0.069, 0.065, -0.155], [0.069, 0.13, 0.12], self.accent);
        }
        if self.family == Family::Firefly {
            let old_light = draw.light();
            let glow = (entity.age * 0.11).sin().max(0.0);
            let block_light = (7.0 + glow * 8.0).round() as u32;
            draw.set_light((old_light & !0xff00) | (block_light << 12));
            super::color_box(draw, [-0.041, 0.102, -0.184], [0.041, 0.161, -0.089], self.accent);
            draw.set_light(old_light);
        }
        for side in [-1.0_f32, 1.0] {
            draw.push();
            draw.scale([side, 1.0, 1.0]);
            if matches!(self.family, Family::Cricket | Family::Grasshopper) {
                super::color_box(draw, [0.032, 0.035, -0.123], [0.084, 0.12, 0.047], self.accent);
                super::color_box(draw, [0.076, 0.008, -0.143], [0.108, 0.062, -0.048], self.wing);
                super::color_box(draw, [0.026, 0.165, 0.151], [0.041, 0.188, 0.245], body);
            } else {
                let broad = matches!(self.family, Family::Butterfly | Family::Moth);
                let beat = (entity.age * if broad { 0.87 } else { 2.25 }).sin() * if broad { 49.0 } else { 23.0 };
                draw.rotate_about([0.0, 0.0, 1.0], beat, [0.035, 0.151, 0.0]);
                if broad {
                    super::color_box(draw, [0.035, 0.148, -0.066], [0.239, 0.165, 0.123], self.wing);
                    super::color_box(draw, [0.076, 0.148, -0.159], [0.191, 0.165, -0.061], self.wing);
                    super::color_box(draw, [0.186, 0.165, -0.036], [0.228, 0.169, 0.099], self.accent);
                } else {
                    let width = if self.family == Family::Dragonfly { 0.23 } else { 0.13 };
                    super::color_box(draw, [0.032, 0.151, -0.012], [width, 0.163, 0.040], self.wing);
                    if self.family == Family::Dragonfly {
                        super::color_box(draw, [0.032, 0.151, -0.084], [width * 0.91, 0.163, -0.038], self.wing);
                    }
                }
            }
            draw.pop();
        }
        draw.pop();
        Ok(())
    }
}
