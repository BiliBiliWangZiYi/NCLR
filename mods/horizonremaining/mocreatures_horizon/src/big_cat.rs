use mod_api::{
    BlockEntityDrawContext, EntityRef, EntityRenderState, EntityRenderer, GoalSpec, Heightmap, Host,
    AttachmentCodec, AttachmentHolder, AttachmentQueries, AttachmentType, EntityInteractEvent,
    Hand, Holder, HostSide, HostTransaction, InteractionResult, LevelRef, LivingDeathEvent, RandomSource, Registrar,
    ServerHost, SpawnLight, SpawnPlacementRule, SpawnPlacementType, Tag,
};

#[derive(Clone, Copy)]
enum Pattern { Plain, Mane, Stripes, Spots }

pub struct Cat {
    pub name: &'static str,
    health: f64,
    attack: f64,
    height: f64,
    pattern: Pattern,
    fur: u32,
    marks: u32,
    habitat: Option<&'static str>,
}

pub const CATS: &[Cat] = &[
    Cat { name: "lion", health: 35.0, attack: 7.0, height: 1.275,
        pattern: Pattern::Mane, fur: 0xb58643, marks: 0x6d4327, habitat: Some("lion") },
    Cat { name: "lioness", health: 30.0, attack: 7.0, height: 1.275,
        pattern: Pattern::Plain, fur: 0xbf955c, marks: 0x8f6338, habitat: Some("lion") },
    Cat { name: "lion_white", health: 35.0, attack: 7.5, height: 1.275,
        pattern: Pattern::Mane, fur: 0xe3dcc9, marks: 0xaca599, habitat: Some("lion") },
    Cat { name: "lioness_white", health: 30.0, attack: 7.5, height: 1.275,
        pattern: Pattern::Plain, fur: 0xe1dbcb, marks: 0xafa795, habitat: Some("lion") },
    Cat { name: "tiger", health: 35.0, attack: 7.0, height: 1.275,
        pattern: Pattern::Stripes, fur: 0xbd6e32, marks: 0x432b23, habitat: Some("tiger") },
    Cat { name: "tiger_white", health: 40.0, attack: 7.5, height: 1.275,
        pattern: Pattern::Stripes, fur: 0xe5e0d8, marks: 0x484344, habitat: Some("tiger") },
    Cat { name: "leopard", health: 25.0, attack: 6.0, height: 1.01,
        pattern: Pattern::Spots, fur: 0xb8964e, marks: 0x483927, habitat: Some("leopard") },
    Cat { name: "leopard_snow", health: 25.0, attack: 6.0, height: 1.01,
        pattern: Pattern::Spots, fur: 0xccc4b8, marks: 0x625b55, habitat: Some("leopard_snow") },
    Cat { name: "panther", health: 25.0, attack: 6.0, height: 1.065,
        pattern: Pattern::Plain, fur: 0x333036, marks: 0x1d1a1f, habitat: Some("tiger") },
    Cat { name: "leoger", health: 40.0, attack: 6.5, height: 1.3815,
        pattern: Pattern::Spots, fur: 0xc98a50, marks: 0x694936, habitat: None },
    Cat { name: "liard", health: 30.0, attack: 6.5, height: 1.065,
        pattern: Pattern::Spots, fur: 0xac844f, marks: 0x634630, habitat: None },
    Cat { name: "liger", health: 35.0, attack: 7.0, height: 1.43525,
        pattern: Pattern::Stripes, fur: 0xbb884c, marks: 0x806148, habitat: None },
    Cat { name: "lither", health: 25.0, attack: 6.5, height: 1.17,
        pattern: Pattern::Plain, fur: 0x696260, marks: 0x373137, habitat: None },
    Cat { name: "panthard", health: 25.0, attack: 6.0, height: 1.063175,
        pattern: Pattern::Spots, fur: 0x645a54, marks: 0x372c31, habitat: None },
    Cat { name: "panthger", health: 30.0, attack: 6.5, height: 1.2225,
        pattern: Pattern::Stripes, fur: 0x684d44, marks: 0x302730, habitat: None },
];

pub fn kind(id: &str) -> Option<&'static Cat> {
    let name = id.strip_prefix("mocreatures_horizon:")?;
    let name = name.strip_prefix("ghost_").unwrap_or(name);
    CATS.iter().find(|cat| cat.name == name)
}

pub fn ghost_id(cat: &Cat) -> String { format!("mocreatures_horizon:ghost_{}", cat.name) }

pub fn is_ghost(id: &str) -> bool {
    id.starts_with("mocreatures_horizon:ghost_") && kind(id).is_some()
}

pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.cancelled || is_ghost(event.kind) { return; }
    let Some(cat) = kind(event.kind) else { return; };
    let Some(body) = host.entity(event.entity) else { return; };
    super::pet_ghost::raise(host, body, &ghost_id(cat), cat.health as f32, 40);
}

pub fn register(registrar: &mut dyn Registrar) {
    for cat in CATS {
        let ghost = format!("ghost_{}", cat.name);
        for id in [cat.name, ghost.as_str()] {
            registrar.declare_entity_attributes(id, "minecraft:wolf", vec![
                ("minecraft:max_health".into(), cat.health),
                ("minecraft:attack_damage".into(), cat.attack),
                ("minecraft:movement_speed".into(), 0.25),
                ("minecraft:follow_range".into(), 24.0),
                ("minecraft:safe_fall_distance".into(), 5.0),
                ("minecraft:scale".into(), cat.height / 0.85),
            ]).expect("cat attributes");
        }
        if let Some(habitat) = cat.habitat {
            registrar.declare_spawn_placement(cat.name, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: None,
                light: SpawnLight::Bright,
                biome_tag: Some(format!("mocreatures_horizon:big_cat_{habitat}")),
            }).expect("cat habitat");
        }
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, cat: &Cat) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 2, &GoalSpec::MeleeAttack { speed: 1.0, follow_unseen: false });
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.8, interval: 30, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer { range: 8.0, probability: 0.02, only_horizontal: false, mobs: false, only: None });
    super::sizes::restore_wolf_max_health(host, entity, cat.health);
}

fn prey(host: &dyn Host, entity: mod_api::EntityRef) -> bool {
    let Some(id) = entity.kind(host).map(|kind| kind.id(host)) else { return false; };
    matches!(id.as_str(), "minecraft:pig" | "minecraft:sheep" | "minecraft:chicken" | "minecraft:rabbit"
        | "mocreatures_horizon:boar" | "mocreatures_horizon:duck" | "mocreatures_horizon:turkey")
        || id.strip_prefix("mocreatures_horizon:").is_some_and(|name|
            ["bunny_", "deer_", "goat_", "ostrich_"].iter().any(|prefix| name.starts_with(prefix)))
}

static PROVOKER: AttachmentType<Option<u128>> = AttachmentType {
    namespace: "mocreatures_horizon", name: "big_cat_provoker", default: || None,
    codec: None, copy_on_death: false, sync: false,
};

pub fn provoke(host: &mut dyn ServerHost, body: EntityRef, player: mod_api::PlayerRef) {
    let Some(living) = host.living(body) else { return; };
    if living.baby(host) != Some(false)
        || body.level(host).and_then(|level| level.difficulty(host)) == Some("peaceful")
        || player.entity().spectator(host) == Some(true)
    {
        return;
    }
    let _ = PROVOKER.set(host, Holder::Entity(body.id()), Some(player.uuid()));
    if let Some(mob) = host.mob(body) && let Some(target) = host.living(player.entity()) {
        let _ = mob.set_target(host, Some(target));
    }
}

pub fn tick(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    let Some(level) = entity.level(host) else { return; };
    if !level.game_time(host).is_some_and(|time| (time + i64::from(id)) % 24 == 0) { return; }
    let Some(mob) = host.mob(entity) else { return; };
    let Some(living) = host.living(entity) else { return; };
    if mob.no_ai(host) != Some(false) || living.alive(host) != Some(true) { return; }
    let wild_adult = living.owner(host).is_none() && living.baby(host) == Some(false);
    if let Some(owner) = living.owner(host) {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        if entity.is_vehicle(host) == Some(true) || entity.nbt(host)
            .is_some_and(|data| matches!(data.get(&"Sitting".into()), Some(Tag::Byte(1))))
        {
            let _ = mob.stop(host);
        } else if let Some(player) = host.player(owner)
            && player.level(host) == Some(level)
            && let Some(at) = player.entity().position(host)
            && entity.distance_to_sqr(host, at).is_some_and(|distance| (9.0..=144.0).contains(&distance))
        {
            let _ = mob.move_to(host, at, 1.0);
        }
        return;
    }
    if living.baby(host) == Some(true) {
        seek_bait(host, entity, level);
    }
    if !wild_adult || level.difficulty(host) == Some("peaceful") {
        if mob.target(host).is_some() { let _ = mob.set_target(host, None); }
        return;
    }
    let Some(pos) = entity.position(host) else { return; };
    let key = Holder::Entity(id);
    let provoker = PROVOKER.get_existing(host, key).ok().flatten().flatten();
    let provoked_target = provoker.and_then(|uuid| host.player(uuid)).map(|player| player.entity())
        .filter(|player| player.level(host) == Some(level) && player.spectator(host) != Some(true))
        .filter(|player| player.distance_to_sqr(host, pos).is_some_and(|d| d <= 256.0))
        .and_then(|player| host.living(player))
        .filter(|player| player.alive(host) == Some(true));
    if provoker.is_some() && provoked_target.is_none() { let _ = PROVOKER.remove(host, key); }
    let target = provoked_target.or_else(|| living.last_attacker(host)
        .filter(|attacker| *attacker != entity && attacker.spectator(host) != Some(true))
        .filter(|attacker| attacker.distance_to_sqr(host, pos).is_some_and(|d| d <= 144.0))
        .and_then(|attacker| host.living(attacker))
        .filter(|attacker| attacker.alive(host) == Some(true)))
        .or_else(|| level.entities_in(host, pos.map(|p| p - 12.0), pos.map(|p| p + 12.0))
            .unwrap_or_default().into_iter().filter_map(|other| {
                if !prey(host, other) || living.has_line_of_sight(host, other) != Some(true) { return None; }
                let target = host.living(other)?;
                let distance = other.distance_to_sqr(host, pos)?;
                (distance <= 144.0 && target.alive(host) == Some(true)).then_some((distance, target))
            }).min_by(|left, right| left.0.total_cmp(&right.0)).map(|(_, target)| target));
    if mob.target(host) != target { let _ = mob.set_target(host, target); }
}

const MEDALLION: &str = "mocreatures_horizon:medallion";
const BAIT: &[&str] = &["minecraft:porkchop", "minecraft:cod", "minecraft:salmon", "minecraft:tropical_fish", "minecraft:pufferfish"];
const FOOD: &[&str] = &[
    "minecraft:beef", "minecraft:cooked_beef", "minecraft:chicken", "minecraft:cooked_chicken",
    "minecraft:rabbit", "minecraft:cooked_rabbit", "minecraft:mutton", "minecraft:cooked_mutton",
    "minecraft:cooked_porkchop", "minecraft:cooked_cod", "minecraft:cooked_salmon",
];

static FED_CUB: AttachmentType<i64> = timer("cat_fed_cub");
static COURTSHIP: AttachmentType<i64> = timer("cat_courtship");

const fn timer(name: &'static str) -> AttachmentType<i64> {
    AttachmentType {
        namespace: "mocreatures_horizon", name, default: || 0,
        codec: Some(AttachmentCodec {
            encode: |value| Ok([("value".into(), Tag::Long(*value))].into()),
            decode: |data| match data.get(&"value".into()) {
                Some(Tag::Long(value)) => Ok(*value),
                _ => Err(mod_api::AttachmentError::Decode),
            },
        }),
        copy_on_death: false, sync: false,
    }
}

fn owner_nbt(owner: u128) -> Tag {
    Tag::IntArray([96, 64, 32, 0].map(|shift| (owner >> shift) as i32).to_vec())
}

fn seek_bait(host: &mut dyn ServerHost, cub: mod_api::EntityRef, level: LevelRef) {
    let key = Holder::Entity(cub.id());
    if FED_CUB.get_existing(host, key).ok().flatten().is_some() { return; }
    let Some(pos) = cub.position(host) else { return; };
    let Some(mob) = host.mob(cub) else { return; };
    let food = level.entities_in(host, pos.map(|v| v - 12.0), pos.map(|v| v + 12.0)).unwrap_or_default()
        .into_iter().filter_map(|other| {
            let item = host.item_entity(other)?;
            let stack = item.stack(host)?;
            if !BAIT.contains(&stack.item().id(host).as_str()) { return None; }
            let distance = other.distance_to_sqr(host, pos)?;
            let at = other.position(host)?;
            (distance <= 144.0 && level.line_of_sight(host, [pos[0], pos[1] + 0.35, pos[2]], at) == Some(true))
                .then_some((distance, other, item, stack, at))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distance, object, item, stack, at)) = food else { return; };
    if distance > 4.0 {
        let _ = mob.move_to(host, at, 0.8);
        return;
    }
    let _ = host.transaction(|host, _| {
        let consumed = if let Some(rest) = stack.shrink(1) {
            item.set_stack(host, rest).map_err(|_| ())?
        } else {
            object.discard(host)
        };
        if !consumed { return Err(()); }
        FED_CUB.set(host, key, 1).map_err(|_| ())
    });
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>, cat: &Cat) -> Option<InteractionResult> {
    if event.hand != Hand::Main { return None; }
    if let Some(result) = super::bear_chest::interact(side, event) { return Some(result); }
    let Some(stack) = event.stack else {
        return super::ride::interact(side, event).or(Some(InteractionResult::Consume));
    };
    let item = match side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    };
    let name = item.as_str();
    if name == "minecraft:saddle" { return super::ride::interact(side, event); }
    if matches!(name, "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears") {
        return Some(InteractionResult::Consume);
    }
    if !matches!(name, MEDALLION | "mocreatures_horizon:whip")
        && !FOOD.contains(&name) && !BAIT.contains(&name) { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let entity = host.entity(event.entity as u32)?;
    let living = host.living(entity)?;
    let actor = host.players().acting_player()?;
    let owner = living.owner(&**host);
    let key = Holder::Entity(entity.id());
    if name == MEDALLION && owner.is_none() && living.baby(&**host) == Some(true)
        && FED_CUB.get_existing(*host, key).ok().flatten().is_some()
    {
        host.transaction(|host, _| {
            super::eggs::spend_one(host, actor, event.hand, stack)?;
            if !entity.merge_nbt(host, [("Owner".into(), owner_nbt(actor.uuid())), ("PersistenceRequired".into(), Tag::Byte(1))].into()) {
                return Err(());
            }
            super::sizes::restore_wolf_max_health(host, entity, cat.health);
            FED_CUB.remove(host, key).map_err(|_| ())?;
            Ok(())
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    if owner != Some(actor.uuid()) { return Some(InteractionResult::Consume); }
    if name == "mocreatures_horizon:whip" {
        let sitting = entity.nbt(*host).is_some_and(|value| matches!(value.get(&"Sitting".into()), Some(Tag::Byte(1))));
        let _ = entity.merge_nbt(*host, [("Sitting".into(), Tag::Byte(i8::from(!sitting)))].into());
        return Some(InteractionResult::SuccessServer);
    }
    if FOOD.contains(&name) || BAIT.contains(&name) {
        let now = entity.level(&**host)?.game_time(&**host)?;
        let ready = COURTSHIP.get_existing(*host, key).ok().flatten().unwrap_or(0);
        let adult = living.baby(&**host) == Some(false);
        host.transaction(|host, _| {
            super::eggs::spend_one(host, actor, event.hand, stack)?;
            let _ = living.set_health(host, cat.health as f32);
            if adult && !is_ghost(event.kind) && ready.unsigned_abs() <= now as u64 {
                COURTSHIP.set(host, key, now + 600).map_err(|_| ())?;
            }
            Ok::<(), ()>(())
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    Some(InteractionResult::Consume)
}

fn child_kind(a: &str, b: &str, alternate: bool) -> Option<&'static str> {
    let (left, right) = if a <= b { (a, b) } else { (b, a) };
    match (left, right) {
        ("lion", "lioness") | ("lion_white", "lioness_white") |
        ("lion", "lioness_white") | ("lion_white", "lioness") => {
            let white = left.ends_with("_white") && right.ends_with("_white");
            Some(match (white, alternate) {
                (false, false) => "lioness",
                (false, true) => "lion",
                (true, false) => "lioness_white",
                (true, true) => "lion_white",
            })
        }
        ("lion" | "lioness" | "lion_white" | "lioness_white", "tiger" | "tiger_white") => Some("liger"),
        ("leopard", "lion") => Some("liard"),
        ("lion", "panther") => Some("lither"),
        ("leopard", "tiger") => Some("leoger"),
        ("panther", "tiger") => Some("panthger"),
        ("leopard", "panther") => Some("panthard"),
        ("tiger", "tiger_white") => Some(if alternate { "tiger_white" } else { "tiger" }),
        ("leopard", "leopard_snow") => Some(if alternate { "leopard_snow" } else { "leopard" }),
        (left, right) if left == right => match left {
            "leopard" => Some("leopard"), "leopard_snow" => Some("leopard_snow"),
            "tiger" => Some("tiger"), "tiger_white" => Some("tiger_white"),
            "panther" => Some("panther"), _ => None,
        },
        _ => None,
    }
}

pub fn breed(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(now) = level.game_time(host).filter(|time| time % 20 == 0) else { return; };
    let Some(dimension) = level.dimension().id(host) else { return; };
    let Ok(rows) = host.query(&COURTSHIP) else { return; };
    for row in rows.iter().filter_map(Result::ok) {
        let AttachmentHolder::Entity(first) = row.holder else { continue; };
        if first.level(host) != Some(level) { continue; }
        let key = Holder::Entity(first.id());
        let Some(until) = COURTSHIP.get_existing(host, key).ok().flatten() else { continue; };
        if until.unsigned_abs() <= now as u64 {
            let _ = COURTSHIP.remove(host, key);
            continue;
        }
        if until < 0 { continue; }
        let Some(owner) = host.living(first).and_then(|value| value.owner(host)) else { continue; };
        let Some(first_cat) = first.kind(host).and_then(|value| kind(&value.id(host))) else { continue; };
        let Some(pos) = first.position(host) else { continue; };
        let alternate = level.with_random(host, |r| matches!(r.next_int_bound(2), Ok(1))) == Some(true);
        let candidate = level.entities_in(host, pos.map(|v| v - 3.0), pos.map(|v| v + 3.0)).unwrap_or_default()
            .into_iter().filter_map(|second| {
                if second.id() <= first.id() || second.distance_to_sqr(host, pos)? > 9.0
                    || COURTSHIP.get_existing(host, Holder::Entity(second.id())).ok().flatten()? <= now
                    || host.living(second)?.alive(host) != Some(true)
                    || host.living(second)?.owner(host).is_none() { return None; }
                let second_cat = second.kind(host).and_then(|value| kind(&value.id(host)))?;
                Some((second, child_kind(first_cat.name, second_cat.name, alternate)?))
            }).min_by_key(|(second, _)| second.id());
        let Some((second, baby)) = candidate else { continue; };
        let _ = host.transaction(|host, _| {
            host.summon(&dimension, &format!("mocreatures_horizon:{baby}"), pos, [
                ("Age".into(), Tag::Int(-24000)), ("Owner".into(), owner_nbt(owner)),
                ("PersistenceRequired".into(), Tag::Byte(1)),
            ].into()).ok_or(())?;
            COURTSHIP.set(host, key, -(now + 6000)).map_err(|_| ())?;
            COURTSHIP.set(host, Holder::Entity(second.id()), -(now + 6000)).map_err(|_| ())
        });
    }
}

pub struct Renderer(pub &'static Cat, pub bool);

impl EntityRenderer for Renderer {
    fn submit(&self, state: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(living) = &state.living else { return Ok(()); };
        let cat = self.0;
        if self.1 && living.is_baby { return Ok(()); }
        let sprite = self.1.then(|| super::pet_ghost::sprite(state, false));
        let cube = |draw: &mut dyn BlockEntityDrawContext, from, to, tint| {
            if let Some(sprite) = sprite { super::pet_ghost::cube(draw, sprite, from, to, tint) }
            else { super::color_box(draw, from, to, tint) }
        };
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -living.body_rot, [0.0; 3]);
        let scale = super::sizes::model_scale(living.scale, living.age_scale, super::sizes::WOLF_HEIGHT, 1.0);
        draw.scale([scale; 3]);
        if living.death_time > 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], (living.death_time / 20.0).clamp(0.0, 1.0) * 90.0, [0.0, 0.22, 0.0]);
        }
        cube(draw, [-0.245, 0.43, -0.56], [0.245, 0.83, 0.35], cat.fur);
        cube(draw, [-0.21, 0.38, -0.33], [0.21, 0.54, 0.32], 0xd5bf9d);
        for side in [-1.0, 1.0] {
            for end in [-1.0, 1.0] {
                let x = side * 0.166;
                let z = end * 0.33 - 0.08;
                let swing = (living.walk_animation_pos * 0.6662).cos() * 39.0
                    * side * end * living.walk_animation_speed;
                draw.push();
                draw.rotate_about([1.0, 0.0, 0.0], swing, [x, 0.60, z]);
                cube(draw, [x - 0.083, 0.06, z - 0.105], [x + 0.083, 0.62, z + 0.10], cat.fur);
                cube(draw, [x - 0.088, 0.0, z - 0.08], [x + 0.088, 0.13, z + 0.17], cat.marks);
                draw.pop();
            }
        }
        for i in 0..5 {
            let z = -0.49 + i as f32 * 0.16;
            let x = if i % 2 == 0 { 0.08 } else { -0.11 };
            match cat.pattern {
                Pattern::Stripes => { cube(draw, [-0.249, 0.59, z], [0.249, 0.834, z + 0.041], cat.marks); }
                Pattern::Spots => {
                    cube(draw, [x, 0.824, z], [x + 0.058, 0.835, z + 0.068], cat.marks);
                    for side in [-1.0_f32, 1.0] {
                        let x = side * 0.245;
                        let h = 0.63 + (i % 2) as f32 * 0.1;
                        cube(draw, [x - 0.007, h, z], [x + 0.007, h + 0.052, z + 0.074], cat.marks);
                    }
                }
                _ => {}
            }
        }
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], (state.age * 0.09).sin() * 12.0, [0.0, 0.71, -0.54]);
        cube(draw, [-0.055, 0.67, -0.94], [0.055, 0.77, -0.53], cat.fur);
        cube(draw, [-0.059, 0.57, -1.08], [0.059, 0.73, -0.91], cat.marks);
        draw.pop();
        let neck = [0.0, 0.70, 0.34];
        draw.rotate_about([0.0, 1.0, 0.0], -living.y_rot, neck);
        draw.rotate_about([1.0, 0.0, 0.0], living.x_rot, neck);
        if matches!(cat.pattern, Pattern::Mane) && living.age_scale >= 0.9 {
            cube(draw, [-0.29, 0.38, 0.16], [0.29, 0.96, 0.46], cat.marks);
        }
        cube(draw, [-0.18, 0.61, 0.33], [0.18, 0.925, 0.65], cat.fur);
        cube(draw, [-0.121, 0.628, 0.63], [0.121, 0.765, 0.77], 0xd7c4aa);
        cube(draw, [-0.073, 0.718, 0.759], [0.073, 0.771, 0.791], 0x352929);
        for side in [-1.0, 1.0] {
            let x = side * 0.127;
            cube(draw, [x - 0.045, 0.881, 0.37], [x + 0.045, 0.995, 0.472], cat.marks);
            cube(draw, [x - 0.032, 0.789, 0.643], [x + 0.032, 0.829, 0.657], 0xbdad4d);
        }
        draw.pop();
        Ok(())
    }
}
