use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentHolder, AttachmentQueries, AttachmentType,
    BlockEntityDrawContext, EntityInteractEvent, EntityRef, EntityRenderState, EntityRenderer, GameMode,
    GoalSpec, Hand, Heightmap, Holder, Host, HostSide, HostTransaction, InteractionResult, ItemStack,
    LevelRef, Registrar, ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag,
};

pub const TYPES: [(&str, bool, u32); 6] = [
    ("goat_white", false, 0xe1d8c3),
    ("goat_gray", false, 0x8e877e),
    ("goat_brown", false, 0xa87953),
    ("goat_buck_white", true, 0xc8bca7),
    ("goat_buck_gray", true, 0x746a64),
    ("goat_buck_brown", true, 0x7d5137),
];

pub fn sex(kind: &str) -> Option<bool> {
    let name = kind.strip_prefix("mocreatures_horizon:")?;
    TYPES.iter().find(|entry| entry.0 == name).map(|entry| entry.1)
}

fn entity_sex(host: &dyn Host, entity: EntityRef) -> Option<bool> {
    sex(&entity.kind(host)?.id(host))
}

// Positive entries expire courtship; negative entries record the five-minute breeding cooldown.
static COURTSHIP: AttachmentType<i64> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "goat_courtship",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |time| Ok([("deadline".into(), Tag::Long(*time))].into()),
        decode: |data| match data.get(&"deadline".into()) {
            Some(Tag::Long(time)) => Ok(*time),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

#[derive(Clone, Default)]
struct Challenge {
    target: u32,
    charge_at: i64,
    expires: i64,
}

static CHALLENGE: AttachmentType<Challenge> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "goat_challenge",
    default: Challenge::default,
    codec: None,
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    for (name, male, _) in TYPES {
        registrar.declare_entity_attributes(name, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), 10.0),
            ("minecraft:armor".into(), 1.0),
            ("minecraft:attack_damage".into(), 2.5),
            ("minecraft:movement_speed".into(), 0.25),
            ("minecraft:jump_strength".into(), if male { 0.50 } else { 0.45 }),
            ("minecraft:safe_fall_distance".into(), 1024.0),
            ("minecraft:scale".into(), 0.90 / 0.85),
        ]).expect("goat attributes");
        registrar.declare_spawn_placement(name, SpawnPlacementRule {
            placement: SpawnPlacementType::OnGround,
            heightmap: Heightmap::MotionBlockingNoLeaves,
            spawnable_on: Some("mocreatures_horizon:goat_spawnable_on".into()),
            light: SpawnLight::Bright,
            biome_tag: Some("mocreatures_horizon:goat_habitat".into()),
        }).expect("goat spawn placement");
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, loaded: bool) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    if let Some(goals) = mob.goals(host) {
        for goal in goals { mob.remove_goal(host, goal.id); }
    }
    if let Some(goals) = mob.target_goals(host) {
        for goal in goals { mob.remove_target_goal(host, goal.id); }
    }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 3, &GoalSpec::Tempt { speed: 1.0, items: vec!["minecraft:wheat".into()], can_scare: false });
    mob.add_goal(host, 4, &GoalSpec::Panic { speed: 1.0, water_range: None });
    mob.add_goal(host, 7, &GoalSpec::Stroll { speed: 1.0, interval: 100, water_avoiding: Some(0.9), swim: false, flying: false });
    mob.add_goal(host, 8, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.025, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, 10.0);
    if !loaded && id % 6 == 0 && entity.nbt(host).is_some_and(|data| {
        !matches!(data.get(&"PersistenceRequired".into()), Some(Tag::Byte(1)))
            && !data.contains_key(&"Owner".into())
    }) && host.living(entity).is_some_and(|living| living.baby(host) == Some(false)) {
        let _ = entity.merge_nbt(host, [("Age".into(), Tag::Int(-24_000))].into());
    }
}

fn anger(host: &mut dyn ServerHost, entity: EntityRef, target: EntityRef, time: i64) {
    let row = Challenge { target: target.id(), charge_at: time + 25, expires: time + 145 };
    let _ = CHALLENGE.set(host, Holder::Entity(entity.id()), row);
}

fn calm(host: &mut dyn ServerHost, entity: EntityRef) {
    let _ = CHALLENGE.remove(host, Holder::Entity(entity.id()));
    if let Some(mob) = host.mob(entity) { let _ = mob.stop(host); }
}

pub fn interact(side: HostSide<'_>, event: &EntityInteractEvent<'_>, male: bool) -> Option<InteractionResult> {
    let stack = event.stack?;
    let item = match &side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    };
    if matches!(item.as_str(), "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears") {
        return Some(InteractionResult::Consume);
    }
    if !matches!(item.as_str(), "minecraft:wheat" | "minecraft:bucket") { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let entity = host.entity(event.entity as u32)?;
    let living = host.living(entity)?;
    let player = host.players().acting_player()?;
    let level = entity.level(host)?;
    let time = level.game_time(host)?;
    let baby = living.baby(host) == Some(true);
    if living.alive(host) != Some(true) { return Some(InteractionResult::Consume); }
    if item == "minecraft:wheat" {
        if baby {
            let data = entity.nbt(host)?;
            let Some(Tag::Int(age)) = data.get(&"Age".into()) else { return Some(InteractionResult::Consume); };
            let age = (*age + (age.saturating_neg() / 200) * 20).min(0);
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, stack)?;
                entity.merge_nbt(host, [("Age".into(), Tag::Int(age))].into()).then_some(()).ok_or(())
            }).ok()?;
        } else {
            let holder = Holder::Entity(entity.id());
            if COURTSHIP.get_existing(host, holder).ok()?.unwrap_or_default().unsigned_abs() > time as u64 {
                return Some(InteractionResult::Consume);
            }
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, stack)?;
                COURTSHIP.set(host, holder, time + 600).map_err(|_| ())
            }).ok()?;
        }
        calm(host, entity);
        return Some(InteractionResult::SuccessServer);
    }
    if baby { return Some(InteractionResult::Consume); }
    if male {
        if matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)) {
            anger(host, entity, player.entity(), time);
        }
        return Some(InteractionResult::Consume);
    }

    let milk = ItemStack::new(host.item_key(&mod_api::Identifier::parse("minecraft:milk_bucket").ok()?)?, 1)?;
    let creative = player.is_creative(host) == Some(true);
    let source = match event.hand { Hand::Main => player.selected_slot(host)? as u32, Hand::Off => 40 };
    let [x, y, z] = player.entity().position(host)?;
    host.transaction(|host, _| {
        if !creative && stack.count() == 1 {
            return player.set_inventory_slot(host, source, Some(milk)).map_err(|_| ());
        }
        super::eggs::spend_one(host, player, event.hand, stack)?;
        let held = player.inventory_slots(host).ok_or(())?;
        if let Some(slot) = (0..36).find(|slot| !held.iter().any(|(used, _)| slot == used)) {
            player.set_inventory_slot(host, slot, Some(milk)).map_err(|_| ())
        } else {
            level.spawn_item(host, x, y + 0.35, z, milk, 0).map_err(|_| ())?.map(|_| ()).ok_or(())
        }
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

fn adult(host: &dyn Host, entity: EntityRef) -> bool {
    host.living(entity).is_some_and(|living| living.alive(host) == Some(true) && living.baby(host) != Some(true))
}

fn in_love(host: &mut dyn ServerHost, entity: EntityRef, time: i64) -> bool {
    COURTSHIP.get_existing(host, Holder::Entity(entity.id()))
        .is_ok_and(|value| value.is_some_and(|deadline| deadline > time))
}

pub fn breed(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(time) = level.game_time(host) else { return; };
    if time % 20 != 0 { return; }
    let Some(dim) = level.dimension().id(host) else { return; };
    let Ok(rows) = host.query(&COURTSHIP) else { return; };
    for row in rows.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(first) = row.holder else { continue; };
        if first.level(host) != Some(level) { continue; }
        let holder = Holder::Entity(first.id());
        let deadline = COURTSHIP.get_existing(host, holder).ok().flatten().unwrap_or_default();
        if deadline.unsigned_abs() <= time as u64 {
            let _ = COURTSHIP.remove(host, holder);
            continue;
        }
        if deadline < 0 || entity_sex(host, first) != Some(false) || !adult(host, first) { continue; }
        let Some(pos) = first.position(host) else { continue; };
        let Some((distance, second)) = level.entities_in(host, pos.map(|v| v - 8.0), pos.map(|v| v + 8.0))
            .unwrap_or_default().into_iter().filter_map(|candidate| {
                if entity_sex(host, candidate) != Some(true) || !adult(host, candidate) || !in_love(host, candidate, time) {
                    return None;
                }
                candidate.distance_to_sqr(host, pos).map(|distance| (distance, candidate))
            }).min_by(|a, b| a.0.total_cmp(&b.0)) else { continue; };
        if distance > 4.0 {
            if let Some(at) = second.position(host) && let Some(mob) = host.mob(first) {
                let _ = mob.move_to(host, at, 1.0);
            }
            continue;
        }
        let index = (time as usize ^ first.id() as usize ^ second.id() as usize) % TYPES.len();
        let child = format!("mocreatures_horizon:{}", TYPES[index].0);
        let _ = host.transaction(|host, _| {
            host.summon(&dim, &child, pos, [
                ("Age".into(), Tag::Int(-24_000)),
                ("Health".into(), Tag::Float(10.0f32.to_bits())),
                ("PersistenceRequired".into(), Tag::Byte(1)),
            ].into()).ok_or(())?;
            let cooldown = -(time + 6_000);
            COURTSHIP.set(host, holder, cooldown).map_err(|_| ())?;
            COURTSHIP.set(host, Holder::Entity(second.id()), cooldown).map_err(|_| ())
        });
    }
}

fn active_player(host: &dyn Host, entity: EntityRef, players: &[mod_api::PlayerRef]) -> bool {
    players.iter().any(|p| p.entity() == entity
        && matches!(p.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)))
}

pub fn tick(host: &mut dyn ServerHost, id: u32, male: bool) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(living) = host.living(entity) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    let Some(level) = entity.level(host) else { return; };
    let Some(time) = level.game_time(host) else { return; };
    let phase = time + i64::from(id);
    if phase.rem_euclid(5) != 0 || mob.no_ai(host) != Some(false) || living.alive(host) != Some(true) { return; }
    let Some(pos) = entity.position(host) else { return; };
    let players = level.online_players(host).unwrap_or_default();
    if !players.iter().any(|p| p.entity().distance_to_sqr(host, pos).is_some_and(|d| d < 576.0)) { return; }
    let baby = living.baby(host) == Some(true);
    let key = Holder::Entity(id);
    let challenge = CHALLENGE.get_existing(host, key).ok().flatten();
    if let Some(row) = challenge {
        let tempting = players.iter().any(|p| {
            p.entity().distance_to_sqr(host, pos).is_some_and(|d| d <= 100.0)
                && host.living(p.entity()).is_some_and(|person| {
                    [Hand::Main, Hand::Off].iter().any(|&hand| person.hand_item(host, hand)
                        .is_some_and(|stack| stack.item().id(host) == "minecraft:wheat"))
                })
        });
        let target = host.entity(row.target).filter(|&target| {
            target.level(host) == Some(level)
                && host.living(target).is_some_and(|other| other.alive(host) == Some(true))
                && target.kind(host).is_some_and(|kind| kind.id(host) != "minecraft:player" || active_player(host, target, &players))
        });
        if tempting || row.expires <= time || target.is_none() {
            calm(host, entity);
            return;
        }
        let Some(target) = target else { return; };
        let Some(at) = target.position(host) else { return; };
        let [dx, dz] = [at[0] - pos[0], at[2] - pos[2]];
        let range = dx.hypot(dz);
        let yaw = (-dx).atan2(dz).to_degrees() as f32;
        let _ = entity.set_rotation(host, yaw, 0.0);
        if time < row.charge_at {
            let _ = mob.stop(host);
            return;
        }
        if range < 1.65 && (at[1] - pos[1]).abs() < 1.45
            && level.line_of_sight(host, [pos[0], pos[1] + 0.60, pos[2]], [at[0], at[1] + 0.55, at[2]]) == Some(true)
        {
            let sparring = entity_sex(host, target).is_some();
            let strength = if sparring { 0.4 } else { 0.8 };
            let length = range.max(0.08);
            let _ = target.set_velocity(host, [strength * dx / length, 0.31, strength * dz / length]);
            if sparring { calm(host, target); } else {
                let _ = target.hurt(host, "minecraft:mob_attack", 2.5, Some(entity), Some(entity));
            }
            calm(host, entity);
        } else if phase.rem_euclid(10) == 0 {
            let _ = mob.move_to(host, at, 1.65);
        }
        return;
    }
    if male && !baby && let Some(attacker) = living.last_attacker(host)
        && entity.nbt(host).is_some_and(|data| matches!(data.get(&"HurtTime".into()), Some(Tag::Short(ticks)) if *ticks >= 6))
        && attacker != entity
    {
        anger(host, entity, attacker, time);
        return;
    }
    if phase.rem_euclid(20) != 0 || in_love(host, entity, time) { return; }
    let nearby = level.entities_in(host, pos.map(|v| v - 14.0), pos.map(|v| v + 14.0)).unwrap_or_default();
    if let Some((dist, dropped)) = nearby.iter().copied().filter_map(|other| {
        if !other.kind(host).is_some_and(|kind| kind.id(host) == "minecraft:item") { return None; }
        let dist = other.distance_to_sqr(host, pos)?;
        (dist < 100.0).then_some((dist, other))
    }).min_by(|a, b| a.0.total_cmp(&b.0)) {
        if dist < 4.0 {
            if phase.rem_euclid(60) == 0 { let _ = dropped.discard(host); }
        } else if let Some(at) = dropped.position(host) {
            let _ = mob.move_to(host, at, 0.95);
        }
    } else if baby {
        if let Some(at) = nearby.iter().copied().filter_map(|other| {
            if entity_sex(host, other).is_none() || !adult(host, other) { return None; }
            other.distance_to_sqr(host, pos).map(|d| (d, other))
        }).filter(|(d, _)| (4.0..81.0).contains(d)).min_by(|a, b| a.0.total_cmp(&b.0))
            .and_then(|(_, parent)| parent.position(host)) {
            let _ = mob.move_to(host, at, 1.0);
        }
    } else if male && phase.rem_euclid(200) == 0 {
        if let Some((_, other)) = nearby.into_iter().filter_map(|other| {
            if other == entity || entity_sex(host, other) != Some(true) || !adult(host, other)
                || in_love(host, other, time) || CHALLENGE.get_existing(host, Holder::Entity(other.id())).ok().flatten().is_some()
            {
                return None;
            }
            other.distance_to_sqr(host, pos).filter(|d| *d < 196.0).map(|distance| (distance, other))
        }).min_by(|a, b| a.0.total_cmp(&b.0)) {
            anger(host, entity, other, time);
            anger(host, other, entity, time);
        }
    }
}

pub struct Goat {
    pub male: bool,
    pub fur: u32,
}

impl EntityRenderer for Goat {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cube = super::color_box;
        let phase = living.walk_animation_pos * 0.65;
        let stripe = if self.male { 0x5d4539 } else { 0xc2a58b };
        let hoof = 0x4d443d;
        let horn = 0x9b8069;
        let baby = living.age_scale < 0.99;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale; 3]);
        if !self.male { draw.scale([0.90, 0.90, 0.90]); }
        cube(draw, [-0.206, 0.306, -0.376], [0.206, 0.687, 0.349], self.fur);
        cube(draw, [-0.178, 0.292, -0.278], [0.178, 0.366, 0.270], stripe);
        cube(draw, [-0.141, 0.654, -0.486], [0.141, 0.756, -0.337], self.fur);
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.143;
            for (offset, z) in [(0.0, -0.251_f32), (std::f32::consts::PI, 0.232)] {
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], (phase + offset).sin() * side * living.walk_animation_speed * 41.0, [x, 0.321, z]);
                cube(draw, [x - 0.063, 0.117, z - 0.061], [x + 0.063, 0.397, z + 0.062], self.fur);
                cube(draw, [x - 0.050, 0.004, z - 0.049], [x + 0.050, 0.136, z + 0.077], hoof);
                draw.pop();
            }
        }
        draw.push();
        let neck = [0.0, 0.538, 0.240];
        draw.rotate_about([0.0, 1.0, 0.0], -(state.yaw - living.body_rot), neck);
        draw.rotate_about([1.0, 0.0, 0.0], state.pitch, neck);
        cube(draw, [-0.126, 0.449, 0.231], [0.126, 0.762, 0.435], self.fur);
        cube(draw, [-0.147, 0.617, 0.353], [0.147, 0.826, 0.536], self.fur);
        cube(draw, [-0.102, 0.598, 0.528], [0.102, 0.722, 0.642], stripe);
        cube(draw, [-0.061, 0.660, 0.634], [0.061, 0.704, 0.652], hoof);
        if self.male && !baby { cube(draw, [-0.055, 0.463, 0.561], [0.055, 0.606, 0.620], stripe); }
        for side in [-1.0_f32, 1.0] {
            let x = side * 0.123;
            cube(draw, [x - 0.027, 0.747, 0.529], [x + 0.027, 0.775, 0.542], 0xe9c971);
            cube(draw, [x - 0.024, 0.756, 0.540], [x + 0.024, 0.767, 0.546], 0x211c1d);
            draw.push();
            draw.rotate_about([0.0, 0.0, 1.0], side * (-15.0 + (state.age * 0.08).sin() * 3.0), [x, 0.753, 0.410]);
            let ear = side * 0.204;
            cube(draw, [ear - 0.077, 0.716, 0.359], [ear + 0.077, 0.770, 0.446], self.fur);
            draw.pop();
            if !baby {
                cube(draw, [x - 0.037, 0.809, 0.367], [x + 0.037, 0.891, 0.431], horn);
                if self.male {
                    cube(draw, [x - 0.033, 0.866, 0.294], [x + 0.033, 0.955, 0.405], horn);
                    cube(draw, [x - 0.026, 0.905, 0.246], [x + 0.026, 0.968, 0.337], 0xd6be9d);
                    cube(draw, [x - 0.020, 0.871, 0.214], [x + 0.020, 0.932, 0.280], 0xd6be9d);
                }
            }
        }
        draw.pop();
        draw.pop();
        Ok(())
    }
}



