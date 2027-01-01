use mod_api::{
    AttachmentCodec, AttachmentHolder, AttachmentQueries, AttachmentType, BlockEntityDrawContext,
    EntityInteractEvent, EntityInvulnerabilityCheckEvent, EntityRef, EntityRenderState, EntityRenderer,
    Flow, GoalSpec, Hand, Heightmap, Holder, Host, HostSide, HostTransaction, InteractionResult,
    LevelRandomHost, LevelRef, LivingIncomingDamageEvent, RandomSource, Registrar, ServerHost, SoundSource, SpawnLight,
    SpawnPlacementRule, SpawnPlacementType, Tag,
};

pub const ID: &str = "mocreatures_horizon:turtle";
const FOOD: &[&str] = &["minecraft:sugar_cane", "minecraft:melon_slice"];

static COURTSHIP: AttachmentType<i64> = timer("turtle_courtship");
static FLIPPED: AttachmentType<i64> = timer("turtle_flipped");
const fn timer(name: &'static str) -> AttachmentType<i64> {
    AttachmentType {
        namespace: "mocreatures_horizon", name, default: || 0,
        codec: Some(AttachmentCodec {
            encode: |deadline| Ok([("until".into(), Tag::Long(*deadline))].into()),
            decode: |data| match data.get(&"until".into()) {
                Some(Tag::Long(deadline)) => Ok(*deadline),
                _ => Err(mod_api::AttachmentError::Decode),
            },
        }),
        copy_on_death: false, sync: false,
    }
}
static HIDING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<u32>>> = std::sync::LazyLock::new(Default::default);
static HIT_FLIPS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<u32>>> = std::sync::LazyLock::new(Default::default);

pub fn register(registrar: &mut dyn Registrar) {
    registrar.declare_entity_attributes("turtle", "minecraft:wolf", vec![
        ("minecraft:max_health".into(), 10.0),
        ("minecraft:armor".into(), 10.0),
        ("minecraft:movement_speed".into(), 0.15),
        ("minecraft:scale".into(), 0.425 / 0.85),
    ]).expect("turtle attributes");
    registrar.declare_spawn_placement("turtle", SpawnPlacementRule {
        placement: SpawnPlacementType::OnGround,
        heightmap: Heightmap::MotionBlockingNoLeaves,
        spawnable_on: Some("mocreatures_horizon:turtle_spawnable_on".into()),
        light: SpawnLight::Any,
        biome_tag: Some("mocreatures_horizon:turtle_habitat".into()),
    }).expect("turtle habitat");
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(turtle) = host.entity(id) else { return; };
    let Some(mob) = host.mob(turtle) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 3, &GoalSpec::Tempt { speed: 0.8, items: FOOD.iter().map(|id| (*id).into()).collect(), can_scare: false });
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.8, interval: 50, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer { range: 6.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, turtle, 10.0);
}

fn owner_data(uuid: u128) -> Tag {
    Tag::IntArray([96, 64, 32, 0].map(|shift| (uuid >> shift) as i32).to_vec())
}

fn pitch(host: &mut dyn ServerHost, turtle: EntityRef, angle: f32) {
    let Some([yaw, old]) = turtle.rotation(host) else { return; };
    if old != angle { let _ = turtle.set_rotation(host, yaw, angle); }
}

pub fn leave(id: u32) {
    let _ = HIDING.lock().is_ok_and(|mut hiding| hiding.remove(&id));
    let _ = HIT_FLIPS.lock().is_ok_and(|mut pending| pending.remove(&id));
}

pub fn damage(level: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if event.kind != ID || event.container.new_damage() <= 0.0 { return Flow::Continue; }
    let entity_hit = event.source.causing != 0 || event.source.direct != 0
        || matches!(event.source.damage_type.trim_start_matches("minecraft:"),
            "player_attack" | "mob_attack" | "mob_attack_no_aggro" | "arrow" | "trident" | "sting");
    if !entity_hit { return Flow::Continue; }
    let id = event.entity as u32;
    let hidden = HIDING.lock().is_ok_and(|hiding| hiding.contains(&id));
    if hidden {
        event.container.set_new_damage((event.container.new_damage() - 4.0).max(0.5));
    }
    if level.with_random(|random| matches!(random.next_int_bound(if hidden { 10 } else { 3 }), Ok(0))) == Some(true) {
        if let Ok(mut pending) = HIT_FLIPS.lock() { pending.insert(id); }
    }
    Flow::Continue
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if event.kind == ID && (matches!(event.source.damage_type, "minecraft:drown" | "drown")
        || super::carried_pet::carries(event.entity as u32)) {
        event.invulnerable = true;
    }
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main { return None; }
    let item = event.stack.map(|stack| match side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    });
    if matches!(item.as_deref(), Some("minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears")) {
        return Some(InteractionResult::Consume);
    }
    if item.as_ref().is_some_and(|id| !FOOD.contains(&id.as_str())) { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let turtle = host.entity(event.entity as u32)?;
    let living = host.living(turtle)?;
    let player = host.players().acting_player()?;
    let owner = living.owner(&**host);
    if living.alive(&**host) != Some(true) || owner.is_some_and(|id| id != player.uuid()) {
        return Some(InteractionResult::Consume);
    }
    let key = Holder::Entity(turtle.id());
    let now = turtle.level(&**host)?.game_time(&**host)?;
    if let Some(food) = event.stack {
        if living.baby(&**host) == Some(true) {
            let Tag::Int(age) = turtle.nbt(*host)?.get(&"Age".into())?.clone() else { return None; };
            let advance = (age.saturating_neg() / 200) * 20;
            host.transaction(|host, _| {
                if advance > 0 && !turtle.merge_nbt(host, [("Age".into(), Tag::Int(age + advance))].into()) { return Err(()); }
                super::eggs::spend_one(host, player, event.hand, food)
            }).ok()?;
        } else if owner.is_some() && COURTSHIP.get_existing(*host, key).ok()?.unwrap_or(0).unsigned_abs() <= now as u64 {
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, food)?;
                COURTSHIP.set(host, key, now + 600).map_err(|_| ())
            }).ok()?;
        } else {
            return None;
        }
    } else if FLIPPED.get_existing(*host, key).ok()?.is_some_and(|until| until > now) {
        let _ = FLIPPED.remove(*host, key);
        pitch(*host, turtle, 0.0);
    } else if owner.is_some() {
        if !super::carried_pet::begin(turtle, player.entity(), true) { return Some(InteractionResult::Consume); }
    } else {
        FLIPPED.set(*host, key, now + 260).ok()?;
        leave(turtle.id());
        pitch(*host, turtle, 80.0);
    }
    Some(InteractionResult::SuccessServer)
}

fn eat_bait(host: &mut dyn ServerHost, turtle: EntityRef, level: LevelRef, pos: [f64; 3]) {
    let Some(mob) = host.mob(turtle) else { return; };
    let bait = level.entities_in(host, pos.map(|x| x - 10.0), pos.map(|x| x + 10.0)).unwrap_or_default()
        .into_iter().filter_map(|entity| {
            let item = host.item_entity(entity)?;
            let stack = item.stack(host)?;
            if !FOOD.contains(&stack.item().id(host).as_str()) { return None; }
            let distance = entity.distance_to_sqr(host, pos)?;
            let at = entity.position(host)?;
            (distance < 100.0 && level.line_of_sight(host, [pos[0], pos[1] + 0.24, pos[2]], at) == Some(true))
                .then_some((distance, entity, item, stack, at))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distance, entity, item, stack, at)) = bait else { return; };
    if distance >= 4.0 {
        let _ = mob.move_to(host, at, 0.8);
        return;
    }
    let nearest = level.online_players(host).unwrap_or_default().into_iter().filter_map(|player| {
        if player.entity().spectator(host) == Some(true) { return None; }
        let distance = player.entity().distance_to_sqr(host, pos)?;
        (distance < 576.0).then_some((distance, player.uuid()))
    }).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, owner)) = nearest else { return; };
    let _ = host.transaction(|host, _| {
        let moved = if let Some(remaining) = stack.shrink(1) {
            item.set_stack(host, remaining).map_err(|_| ())?
        } else {
            entity.discard(host)
        };
        if !moved { return Err(()); }
        turtle.merge_nbt(host, [("Owner".into(), owner_data(owner)), ("PersistenceRequired".into(), Tag::Byte(1))].into()).then_some(()).ok_or(())
    });
}

pub fn tick(host: &mut dyn ServerHost, id: u32) -> bool {
    let Some(turtle) = host.entity(id) else { return false; };
    if super::carried_pet::tick(host, turtle) { return true; }
    let Some(level) = turtle.level(host) else { return false; };
    let Some(now) = level.game_time(host) else { return false; };
    let Some(living) = host.living(turtle) else { return false; };
    if living.alive(host) != Some(true) { leave(id); return false; }
    let key = Holder::Entity(id);
    let wet = turtle.is_in_water(host) == Some(true);
    if HIT_FLIPS.lock().is_ok_and(|mut pending| pending.remove(&id)) {
        let _ = FLIPPED.set(host, key, now + 260);
    }
    if let Ok(Some(until)) = FLIPPED.get_existing(host, key) {
        if !wet && until > now {
            let _ = HIDING.lock().is_ok_and(|mut hiding| hiding.remove(&id));
            pitch(host, turtle, 80.0);
            let _ = turtle.set_velocity(host, [0.0; 3]);
            return true;
        }
        let _ = FLIPPED.remove(host, key);
        pitch(host, turtle, 0.0);
        let _ = turtle.play_sound(host, "minecraft:entity.chicken.egg", 0.5, 0.85);
    }
    if wet && (now + i64::from(id)) % 10 == 0 { let _ = turtle.set_air_supply(host, 300); }
    let Some(mob) = host.mob(turtle) else { return false; };
    if mob.no_ai(host) != Some(false) { return false; }
    let Some(pos) = turtle.position(host) else { return false; };
    let phase = now + i64::from(id);
    if let Some(owner) = living.owner(host) {
        if living.baby(host) == Some(false)
            && let Some(scale) = living.attribute_base(host, "minecraft:scale")
            && scale < 5.0 / 3.0
            && level.with_random(host, |random| matches!(random.next_int_bound(900), Ok(0))) == Some(true)
        {
            let _ = living.set_attribute_base(host, "minecraft:scale", (scale + 0.5 / 90.0).min(5.0 / 3.0));
        }
        if phase % 20 == 0
            && let Some(player) = host.player(owner)
            && player.level(host) == Some(level)
            && let Some(at) = player.entity().position(host)
            && turtle.distance_to_sqr(host, at).is_some_and(|distance| (4.0..=100.0).contains(&distance))
        { let _ = mob.move_to(host, at, 0.8); }
        return false;
    }
    if phase % 5 == 0 {
        let danger = !wet && level.entities_in(host, pos.map(|n| n - 4.0), pos.map(|n| n + 4.0)).unwrap_or_default()
            .into_iter().any(|other| {
                if other == turtle || other.spectator(host) == Some(true) || other.kind(host).is_some_and(|kind| kind.id(host) == ID)
                    || host.living(other).and_then(|value| value.alive(host)) != Some(true) { return false; }
                let Some([min, max]) = other.bounding_box(host) else { return false; };
                (max[1] - min[1] > 0.425 || max[0] - min[0] > 0.6) && living.has_line_of_sight(host, other) == Some(true)
            });
        if danger {
            if HIDING.lock().is_ok_and(|mut hiding| hiding.insert(id)) {
                let _ = level.play_sound(host, "minecraft:entity.cat.hiss", pos, SoundSource::Neutral, 0.6, 0.8);
            }
        } else if HIDING.lock().is_ok_and(|mut hiding| hiding.remove(&id)) {
            pitch(host, turtle, 0.0);
        }
    }
    if HIDING.lock().is_ok_and(|hiding| hiding.contains(&id)) {
        pitch(host, turtle, -80.0);
        let _ = turtle.set_velocity(host, [0.0; 3]);
        return true;
    }
    if phase % 10 == 0 { eat_bait(host, turtle, level, pos); }
    false
}

fn adult_owner(host: &dyn Host, entity: EntityRef) -> Option<u128> {
    let living = host.living(entity)?;
    if living.alive(host) != Some(true) || living.baby(host) != Some(false)
        || super::carried_pet::is_carried(entity) { return None; }
    living.owner(host)
}

pub fn breed(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(now) = level.game_time(host).filter(|now| now % 20 == 0) else { return; };
    let Some(dim) = level.dimension().id(host) else { return; };
    let Ok(rows) = host.query(&COURTSHIP) else { return; };
    for row in rows.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(first) = row.holder else { continue; };
        if first.level(host) != Some(level) { continue; }
        let holder = Holder::Entity(first.id());
        let Ok(Some(until)) = COURTSHIP.get_existing(host, holder) else { continue; };
        if until.unsigned_abs() <= now as u64 {
            let _ = COURTSHIP.remove(host, holder);
            continue;
        }
        if until <= 0 { continue; }
        let Some(owner) = adult_owner(host, first) else { continue; };
        let Some(pos) = first.position(host) else { continue; };
        let Some(second) = level.entities_in(host, pos.map(|v| v - 2.0), pos.map(|v| v + 2.0)).unwrap_or_default()
            .into_iter().filter(|entity| entity.id() > first.id()
                && entity.kind(host).is_some_and(|kind| kind.id(host) == ID)
                && entity.distance_to_sqr(host, pos).is_some_and(|d| d <= 4.0)
                && adult_owner(host, *entity).is_some()
                && COURTSHIP.get_existing(host, Holder::Entity(entity.id())).ok().flatten().is_some_and(|t| t > now))
            .min_by_key(|entity| entity.id()) else { continue; };
        let _ = host.transaction(|host, _| {
            host.summon(&dim, ID, pos, [("Age".into(), Tag::Int(-24000)), ("Owner".into(), owner_data(owner)),
                ("PersistenceRequired".into(), Tag::Byte(1))].into()).ok_or(())?;
            COURTSHIP.set(host, holder, -(now + 6000)).map_err(|_| ())?;
            COURTSHIP.set(host, Holder::Entity(second.id()), -(now + 6000)).map_err(|_| ())
        });
    }
}

pub struct Renderer;

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let hidden = state.pitch < -75.0;
        let flipped = state.pitch > 75.0;
        let step = living.walk_animation_pos * 0.72;
        let speed = living.walk_animation_speed;
        let cube = super::color_box;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        draw.scale([living.age_scale * living.scale / 0.5; 3]);
        if flipped {
            draw.rotate_about([0.0, 0.0, 1.0], 180.0 + (state.age * 0.4).sin() * 12.0, [0.0, 0.215, 0.0]);
        }
        cube(draw, [-0.252, 0.071, -0.319], [0.252, 0.141, 0.306], 0xb5a16c);
        cube(draw, [-0.253, 0.138, -0.325], [0.253, 0.237, 0.317], 0x484f2d);
        cube(draw, [-0.203, 0.227, -0.272], [0.203, 0.334, 0.266], 0x63713a);
        cube(draw, [-0.138, 0.322, -0.172], [0.138, 0.394, 0.173], 0x75844b);
        for x in [-0.106_f32, 0.018] {
            for z in [-0.128_f32, 0.010] {
                cube(draw, [x, 0.391, z], [x + 0.093, 0.404, z + 0.103], 0x8a8750);
            }
        }
        if !hidden {
            cube(draw, [-0.034, 0.098, -0.395], [0.034, 0.165, -0.301], 0x5e824a);
            cube(draw, [-0.103, 0.111, 0.275], [0.103, 0.252, 0.453], 0x709454);
            cube(draw, [-0.087, 0.131, 0.450], [0.087, 0.182, 0.466], 0x9baa6d);
            for side in [-1.0_f32, 1.0] {
                let x = side * 0.090;
                cube(draw, [x - 0.014, 0.197, 0.406], [x + 0.014, 0.225, 0.445], 0x20261c);
                let x = side * 0.224;
                for (phase, z) in [(0.0, 0.202), (std::f32::consts::PI, -0.193)] {
                    draw.push();
                    draw.rotate_about([0.0, 1.0, 0.0], (step + phase).sin() * side * speed * 32.0, [x, 0.105, z]);
                    cube(draw, [x - 0.065, 0.035, z - 0.058], [x + 0.065, 0.132, z + 0.088], 0x65834d);
                    draw.pop();
                }
            }
        }
        draw.pop();
        Ok(())
    }
}
