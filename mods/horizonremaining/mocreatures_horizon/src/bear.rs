use mod_api::{
    AttachmentType, BlockEntityDrawContext, EntityInteractEvent, EntityRef, EntityRenderer,
    EntityRenderState, GameMode, GoalSpec, Heightmap, Holder, Host, HostSide, HostTransaction,
    InteractionResult, Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag,
};

pub const PANDA: &str = "mocreatures_horizon:bear_panda";
pub const POLAR: &str = "mocreatures_horizon:bear_polar";
const PANDA_HEALTH: f32 = 20.0;
const POLAR_HEALTH: f32 = 45.0;
const MEAT: &[&str] = &[
    "minecraft:beef", "minecraft:chicken", "minecraft:cooked_beef", "minecraft:cooked_chicken",
    "minecraft:cod", "minecraft:salmon", "minecraft:tropical_fish", "minecraft:cooked_cod",
    "minecraft:cooked_salmon", "minecraft:rabbit", "minecraft:cooked_rabbit", "minecraft:mutton",
    "minecraft:cooked_mutton", "minecraft:porkchop", "minecraft:cooked_porkchop",
    "mocreatures_horizon:raw_rat", "mocreatures_horizon:raw_turkey",
];
static REST_UNTIL: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "bear_rest_until",
    default: || 0,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn supported(kind: &str) -> bool {
    matches!(kind, PANDA | POLAR)
}

fn health(kind: &str) -> f32 {
    if kind == POLAR { POLAR_HEALTH } else { PANDA_HEALTH }
}

pub fn register(registrar: &mut dyn Registrar) {
    for (kind, height, attack) in [(PANDA, 1.05, 4.0), (POLAR, 1.834, 7.5)] {
        let name = kind.trim_start_matches("mocreatures_horizon:");
        registrar.declare_entity_attributes(name, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), f64::from(health(kind))),
            ("minecraft:attack_damage".into(), attack),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:follow_range".into(), 20.0),
            ("minecraft:scale".into(), height / 0.85),
        ]).expect("bear attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some(if kind == POLAR {
                "mocreatures_horizon:polar_bear_spawnable_on".into()
            } else {
                "minecraft:animals_spawnable_on".into()
            }),
            light: SpawnLight::Bright,
            biome_tag: Some(format!("mocreatures_horizon:{name}_habitat").into()),
        }).expect("bear spawn placement");
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, kind: &str, loaded: bool) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    if kind == POLAR { mob.add_goal(host, 5, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false }); }
    mob.add_goal(host, 6, &GoalSpec::Stroll { speed: 0.85, interval: 100, water_avoiding: Some(0.78), swim: false, flying: false });
    mob.add_goal(host, 7, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.025, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, f64::from(health(kind)));
    if !loaded && id % 4 == 0 && entity.nbt(host).is_some_and(|data| {
        !matches!(data.get(&"PersistenceRequired".into()), Some(Tag::Byte(1)))
            && !data.contains_key(&"Owner".into())
    }) && host.living(entity).is_some_and(|bear| bear.baby(host) == Some(false)) {
        let _ = entity.merge_nbt(host, [("Age".into(), Tag::Int(-24_000))].into());
    }
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>, kind: &str) -> Option<InteractionResult> {
    let item = event.stack.map(|stack| match side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    });
    let feeding = item.as_deref().is_some_and(|name| MEAT.contains(&name)
        || kind == PANDA && matches!(name, "mocreatures_horizon:sugar_lump" | "minecraft:sugar_cane"));
    let whip = item.as_deref() == Some("mocreatures_horizon:whip");
    if feeding || whip {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
        let entity = host.entity(event.entity as u32)?;
        let bear = host.living(entity)?;
        let player = host.players().acting_player()?;
        let owner = bear.owner(&**host);
        let baby = bear.baby(&**host) == Some(true);
        let own = owner == Some(player.uuid());
        if bear.alive(&**host) != Some(true) || owner.is_some() && !own { return Some(InteractionResult::Consume); }
        if whip {
            if own && entity.is_vehicle(&**host) != Some(true) {
                let sitting = entity.nbt(*host).is_some_and(|data| matches!(data.get(&"Sitting".into()), Some(Tag::Byte(1))));
                let _ = entity.merge_nbt(*host, [("Sitting".into(), Tag::Byte(i8::from(!sitting)))].into());
                if let Some(mob) = host.mob(entity) {
                    let _ = mob.stop(*host);
                    let _ = mob.set_target(*host, None);
                }
            }
            return Some(InteractionResult::SuccessServer);
        }
        let can_tame = if kind == POLAR { baby }
            else { item.as_deref().is_some_and(|name| !MEAT.contains(&name)) };
        if !own && !can_tame { return Some(InteractionResult::Consume); }
        let max = health(kind);
        if own && !baby && bear.health(&**host).is_some_and(|hp| hp >= max) {
            return Some(InteractionResult::Consume);
        }
        let mut nbt = mod_api::Compound::default();
        if !own {
            let uuid = player.uuid();
            nbt.insert("Owner".into(), Tag::IntArray([96, 64, 32, 0].map(|shift| (uuid >> shift) as i32).to_vec()));
            nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
            nbt.insert("Sitting".into(), Tag::Byte(0));
        }
        if baby && let Some(Tag::Int(age)) = entity.nbt(*host)?.get(&"Age".into()) {
            nbt.insert("Age".into(), Tag::Int((*age + 600).min(0)));
        }
        host.transaction(|host, _| {
            super::eggs::spend_one(host, player, event.hand, event.stack.ok_or(())?)?;
            if !nbt.is_empty() && !entity.merge_nbt(host, nbt) { return Err(()); }
            super::sizes::restore_wolf_max_health(host, entity, f64::from(max));
            bear.set_health(host, max).then_some(()).ok_or(())
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }

    if item.as_deref() == Some("minecraft:name_tag") { return None; }
    let result = super::ride::interact(side, event).unwrap_or(InteractionResult::Consume);
    if let HostSide::Server(host) = side
        && item.is_none()
        && let Some(entity) = host.entity(event.entity as u32)
        && entity.is_vehicle(&**host) == Some(true)
        && entity.nbt(*host).is_some_and(|data| matches!(data.get(&"Sitting".into()), Some(Tag::Byte(1))))
    {
        let _ = entity.merge_nbt(*host, [("Sitting".into(), Tag::Byte(0))].into());
        super::sizes::restore_wolf_max_health(*host, entity, f64::from(health(kind)));
    }
    Some(result)
}

fn polar_prey(host: &dyn Host, entity: EntityRef) -> bool {
    let Some(kind) = entity.kind(host).map(|key| key.id(host)) else { return false; };
    matches!(kind.as_str(), "minecraft:salmon" | "minecraft:cod" | "minecraft:chicken" |
        "minecraft:rabbit" | "mocreatures_horizon:duck" | "mocreatures_horizon:turkey")
        || kind.strip_prefix("mocreatures_horizon:").is_some_and(|name| {
            ["bunny_", "mouse_", "rat_", "bird_", "fishy_"].iter().any(|prefix| name.starts_with(prefix))
        })
}

pub fn tick(host: &mut dyn ServerHost, id: u32, kind: &str) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let phase = time + i64::from(id);
    if phase % 20 != 0 { return; }
    let Some(mob) = host.mob(entity) else { return; };
    let Some(bear) = host.living(entity) else { return; };
    if mob.no_ai(host) != Some(false) || bear.alive(host) != Some(true) { return; }
    let Some(pos) = entity.position(host) else { return; };
    let key = Holder::Entity(id);
    let rest = REST_UNTIL.get_existing(host, key).ok().flatten().unwrap_or(0);
    let owned = bear.owner(host).is_some();
    let baby = bear.baby(host) == Some(true);

    if phase % 300 == 0 && !owned && (kind == PANDA || baby) && rest <= time {
        let _ = REST_UNTIL.set(host, key, time + 100);
    }
    if owned || baby || kind == PANDA || entity.is_vehicle(host) == Some(true) {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        if !owned && rest > time { let _ = mob.stop(host); }
        return;
    }

    let distance = match level.difficulty(host) {
        Some("normal" | "hard") => 16.0,
        Some("easy") => 8.0,
        _ => 0.0,
    };
    let players = level.online_players(host).unwrap_or_default();
    let can_hunt = |other: EntityRef| {
        let Some(otherkind) = other.kind(host).map(|key| key.id(host)) else { return false; };
        let Some([x,y,z]) = other.position(host) else { return false; };
        if host.living(other).is_none_or(|l| l.alive(host) != Some(true)) { return false; }
        if otherkind == "minecraft:player" {
            if other.distance_to_sqr(host, pos).is_none_or(|d| d >= distance * distance)
                || !players.iter().any(|p| p.entity() == other
                    && matches!(p.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)))
            { return false; }
        } else if !polar_prey(host, other) {
            return false;
        }
        level.line_of_sight(host, [pos[0], pos[1] + 1.2, pos[2]], [x,y + 0.4,z]) == Some(true)
    };
    let target = bear.last_attacker(host).filter(|&other| can_hunt(other)).or_else(|| {
        let radius = 16.0;
        level.entities_in(host, pos.map(|v| v-radius), pos.map(|v| v+radius)).unwrap_or_default()
            .into_iter().filter_map(|other| {
                if !can_hunt(other) { return None; }
                let d = other.distance_to_sqr(host, pos)?;
                (d < radius * radius).then_some((d, other))
            }).min_by(|a,b| a.0.total_cmp(&b.0)).map(|(_, other)| other)
    }).and_then(|other| host.living(other));
    if mob.target(host) != target { let _ = mob.set_target(host, target); }
}

pub enum Coat { Black, Brown, Panda, Polar }

pub struct Bear {
    pub coat: Coat,
}

impl EntityRenderer for Bear {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &entity.living else { return Ok(()); };
        let (fur, shoulder, muzzle, legs, pale_head, dark_ears) = match self.coat {
            Coat::Brown => (0x744b31, 0x946749, 0xbf9071, 0x744b31, 0x744b31, 0x211d1e),
            Coat::Black => (0x302c2d, 0x4d4240, 0xa97e61, 0x302c2d, 0x302c2d, 0x211d1e),
            Coat::Panda => (0xe6e2d5, 0x33323c, 0xf1eadc, 0x34323c, 0xf1ebdd, 0x292933),
            Coat::Polar => (0xe9e5d6, 0xf7f3e7, 0xf4f0e1, 0xe7e2d7, 0xf6f2e6, 0xd5cebf),
        };
        let dark = 0x211d1e;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        let synced_scale = match (living.scale, &self.coat) {
            (1.0, Coat::Panda) => 1.05 / 0.85,
            (1.0, Coat::Polar) => 1.834 / 0.85,
            (scale, _) => scale,
        };
        let scale = super::sizes::model_scale(
            synced_scale, living.age_scale, super::sizes::WOLF_HEIGHT, 0.675,
        );
        draw.scale([scale; 3]);
        if living.is_upside_down {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.0, 0.33, 0.0]);
        } else if living.death_time > 0.0 {
            let angle = (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0;
            draw.rotate_about([0.0, 0.0, 1.0], angle, [0.0, 0.25, 0.0]);
        }

        if !super::color_box(draw, [-0.235, 0.24, -0.40], [0.235, 0.60, 0.30], fur) {
            draw.pop();
            return Err("Missing bear fur sprite".into());
        }
        super::color_box(draw, [-0.24, 0.29, 0.045], [0.24, 0.67, 0.36], shoulder);
        super::color_box(draw, [-0.065, 0.36, -0.50], [0.065, 0.46, -0.37], fur);
        for side in [-1.0, 1.0] {
            for end in [-1.0, 1.0] {
                let x = side * 0.145;
                let z = end * 0.275;
                let angle = (living.walk_animation_pos * 0.6662).cos()
                    * 45.0 * side * end * living.walk_animation_speed;
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], angle, [x, 0.34, z]);
                super::color_box(draw, [x - 0.075, 0.06, z - 0.08], [x + 0.075, 0.36, z + 0.08], legs);
                super::color_box(draw, [x - 0.082, 0.0, z - 0.078], [x + 0.082, 0.095, z + 0.113], if matches!(self.coat, Coat::Polar) { 0xd9d2c4 } else { dark });
                draw.pop();
            }
        }

        let pivot = [0.0, 0.48, 0.32];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, pivot);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, pivot);
        super::color_box(draw, [-0.155, 0.34, 0.28], [0.155, 0.63, 0.53], pale_head);
        super::color_box(draw, [-0.098, 0.375, 0.515], [0.098, 0.505, 0.635], muzzle);
        super::color_box(draw, [-0.07, 0.458, 0.625], [0.07, 0.504, 0.661], dark);
        for side in [-1.0, 1.0] {
            let x = side * 0.116;
            super::color_box(draw, [x - 0.047, 0.57, 0.318], [x + 0.047, 0.675, 0.392], dark_ears);
            super::color_box(draw, [x - 0.024, 0.600, 0.374], [x + 0.024, 0.651, 0.400], muzzle);
            if matches!(self.coat, Coat::Panda) {
                super::color_box(draw, [x - 0.046, 0.442, 0.523], [x + 0.039, 0.553, 0.542], dark_ears);
                super::color_box(draw, [x - 0.014, 0.522, 0.541], [x + 0.013, 0.538, 0.547], 0xc6bea8);
            }
            super::color_box(draw, [x - 0.028, 0.516, 0.508], [x + 0.028, 0.540, 0.537], dark);
        }
        draw.pop();
        Ok(())
    }
}



