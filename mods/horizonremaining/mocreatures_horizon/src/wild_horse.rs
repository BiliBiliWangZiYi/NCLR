use mod_api::{
    AttachmentCodec, AttachmentType, EntityInteractEvent, EntityRef, EntitySizeEvent, GoalSpec,
    Hand, Heightmap, Holder, Host, HostSide, HostTransaction, Identifier, InteractionResult, ItemStack,
    LivingDeathEvent, MobSpawnPlacementCheckEvent, RandomSource, Registrar, ServerHost, SpawnCheck,
    SpawnLight, SpawnPlacementRule, SpawnPlacementType, SpawnReason, Tag,
};

mod breeds;
mod magic;
pub(super) mod whip_effects;
pub(super) mod sprint_stars;
pub use magic::invulnerability;
pub use breeds::{BREEDS, Breed, kind};

const NS: &str = "mocreatures_horizon:";
const GESTATION: i64 = 5100;

static READY: AttachmentType<i64> = timer("horse_courtship");
static PREGNANT: AttachmentType<i64> = timer("horse_gestation");
static TEMPER: AttachmentType<i64> = timer("horse_temper");

pub(crate) const fn timer(name: &'static str) -> AttachmentType<i64> {
    AttachmentType {
        namespace: "mocreatures_horizon", name, default: || 0,
        codec: Some(AttachmentCodec {
            encode: |timer| Ok([("value".into(), Tag::Long(*timer))].into()),
            decode: |data| match data.get(&"value".into()) {
                Some(Tag::Long(timer)) => Ok(*timer),
                _ => Err(mod_api::AttachmentError::Decode),
            },
        }),
        copy_on_death: false, sync: false,
    }
}

fn timer_at(host: &mut dyn ServerHost, key: Holder, timer: &AttachmentType<i64>) -> i64 {
    timer.get_existing(host, key).ok().flatten().unwrap_or_default()
}

pub fn register(registrar: &mut dyn Registrar) {
    for breed in BREEDS {
        let (_, jump) = breed.ride_stats();
        registrar.declare_entity_attributes(breed.path, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), breed.health()),
            ("minecraft:movement_speed".into(), 0.26),
            ("minecraft:armor".into(), 0.0),
            ("minecraft:jump_strength".into(), jump),
            ("minecraft:step_height".into(), 1.0),
            ("minecraft:safe_fall_distance".into(), if breed.flies() || breed.floats() { 1024.0 } else { 3.0 }),
        ]).expect("Mo' Creatures horse attributes");
        if matches!(breed.number, 6..=8 | 60) {
            registrar.declare_spawn_placement(breed.path, SpawnPlacementRule {
                placement: SpawnPlacementType::OnGround,
                heightmap: Heightmap::MotionBlockingNoLeaves,
                spawnable_on: Some("minecraft:animals_spawnable_on".into()),
                light: SpawnLight::Bright,
                biome_tag: Some("mocreatures_horizon:wild_horse_habitat".into()),
            }).expect("Mo' Creatures horse spawn placement");
        }
    }
}

pub fn placement(host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    let Some(breed) = kind(event.kind) else { return; };
    if event.reason != SpawnReason::Natural { return; }
    if !matches!(breed.number, 6..=8 | 60) || event.level.dimension().id(host).as_deref() != Some("minecraft:overworld") {
        *event.result = SpawnCheck::Fail;
        return;
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32, breed: &Breed) {
    let Some(entity) = host.entity(id) else { return; };
    super::sizes::restore_wolf_max_health(host, entity, breed.health());
    let Some(mob) = host.mob(entity) else { return; };
    for goal in mob.goals(host).unwrap_or_default() { mob.remove_goal(host, goal.id); }
    for goal in mob.target_goals(host).unwrap_or_default() { mob.remove_target_goal(host, goal.id); }
    mob.add_goal(host, 0, &GoalSpec::Float);
    mob.add_goal(host, 5, &GoalSpec::Stroll { speed: 0.75, interval: 85, water_avoiding: None, swim: false, flying: false });
    mob.add_goal(host, 6, &GoalSpec::LookAtPlayer {
        range: 7.0, probability: 0.02, only_horizontal: false, mobs: false, only: None,
    });
}

pub fn size(host: &dyn Host, event: &mut EntitySizeEvent<'_>, breed: &Breed) {
    let young = host.living(event.entity).and_then(|living| living.baby(host)) == Some(true);
    let scale = breed.size() * if young { 0.5 } else { 1.0 };
    *event.size = [super::horse_mob::WIDTH * scale, super::horse_mob::HEIGHT * scale, 1.31 * scale];
}

fn owner_tag(owner: u128) -> Tag {
    Tag::IntArray([96, 64, 32, 0].map(|shift| (owner >> shift) as i32).to_vec())
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>, breed: &Breed) -> Option<InteractionResult> {
    if event.hand != Hand::Main { return None; }
    if breed.bags() && let Some(result) = super::bear_chest::interact(side, event) { return Some(result); }
    let item = event.stack.map(|stack| match side {
        HostSide::Server(host) => stack.item().id(&**host),
        HostSide::Client(host) => stack.item().id(&**host),
    });
    if matches!(item.as_deref(), None | Some("minecraft:saddle")) {
        return super::ride::interact(side, event).or(Some(InteractionResult::Consume));
    }
    let id = item.as_deref()?;
    if id == "minecraft:name_tag" || id == "minecraft:lead" { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let animal = host.entity(event.entity as u32)?;
    let living = host.living(animal)?;
    let player = host.players().acting_player()?;
    let owner = living.owner(&**host);
    let owned = owner == Some(player.uuid());
    if owner.is_some() && !owned { return Some(InteractionResult::Consume); }
    let adult = living.baby(&**host) == Some(false);
    let level = animal.level(&**host)?;
    let key = Holder::Entity(animal.id());
    let now = level.game_time(&**host)?;
    let stack = event.stack?;
    if (id == "mocreatures_horizon:whip" || id == "minecraft:hay_block") && owned {
        if animal.is_vehicle(&**host) == Some(true) { return Some(InteractionResult::Consume); }
        let sitting = animal.nbt(*host).is_some_and(|tag| matches!(tag.get(&"Sitting".into()), Some(Tag::Byte(1))));
        let hay = id == "minecraft:hay_block";
        host.transaction(|host, _| {
            if hay { super::eggs::spend_one(host, player, event.hand, stack)?; }
            if !animal.merge_nbt(host, [("Sitting".into(), Tag::Byte(i8::from(hay || !sitting)))].into()) { return Err(()); }
            if hay && breed.normal_food() { let _ = living.set_health(host, breed.health() as f32); }
            Ok(())
        }).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    if owned && let Some(result) = magic::interact(*host, event, animal, player, breed, id) {
        return Some(result);
    }
    if !breed.normal_food() { return Some(InteractionResult::Consume); }
    if matches!(id, "minecraft:apple" | "minecraft:golden_apple") {
        let old_temper = timer_at(*host, key, &TEMPER);
        if breed.number == 60 && !owned && old_temper < 100
            && animal.velocity(&**host).is_some_and(|[x, _, z]| x.hypot(z) > 0.18)
        { return Some(InteractionResult::Consume); }
        host.transaction(|host, _| {
            super::eggs::spend_one(host, player, event.hand, stack)?;
            if !owned && !animal.merge_nbt(host, [
                ("Owner".into(), owner_tag(player.uuid())),
                ("PersistenceRequired".into(), Tag::Byte(1)),
            ].into()) { return Err(()); }
            super::sizes::restore_wolf_max_health(host, animal, breed.health());
            living.set_health(host, breed.health() as f32).then_some(()).ok_or(())
        }).ok()?;
    } else if matches!(id, "minecraft:wheat" | "minecraft:bread" | "mocreatures_horizon:sugar_lump") {
        let (temper_gain, heal) = match id {
            "minecraft:bread" => (100, 20.), "minecraft:wheat" => (25, 5.), _ => (25, 10.),
        };
        let temper = (timer_at(*host, key, &TEMPER) + temper_gain).min(if breed.number == 60 { 195 } else { 95 });
        let hp = living.health(&**host)?;
        host.transaction(|host, _| {
            super::eggs::spend_one(host, player, event.hand, stack)?;
            TEMPER.set(host, key, temper).map_err(|_| ())?;
            let _ = living.set_health(host, (hp + heal).min(breed.health() as f32));
            Ok::<(), ()>(())
        }).ok()?;
    } else if adult && owned && can_breed(breed.number) && matches!(id, "minecraft:pumpkin" | "minecraft:cake" | "minecraft:golden_carrot" | "minecraft:mushroom_stew") {
        if timer_at(*host, key, &PREGNANT) != 0 || timer_at(*host, key, &READY) > now {
            return Some(InteractionResult::Consume);
        }
        let bowl = if id == "minecraft:mushroom_stew" {
            Some(ItemStack::new(host.item_key(&Identifier::parse("minecraft:bowl").ok()?)?, 1)?)
        } else { None };
        host.transaction(|host, _| {
            super::eggs::spend_one(host, player, event.hand, stack)?;
            if let Some(bowl) = bowl {
                let [x,y,z] = player.entity().position(host).ok_or(())?;
                level.spawn_item(host, x, y + 0.2, z, bowl, 0).map_err(|_| ())?.ok_or(())?;
            }
            READY.set(host, key, now + GESTATION * 2).map_err(|_| ())?;
            let _ = living.set_health(host, breed.health() as f32);
            Ok::<(), ()>(())
        }).ok()?;
    } else {
        return Some(InteractionResult::Consume);
    }
    Some(InteractionResult::SuccessServer)
}

fn can_breed(number: u8) -> bool {
    !matches!(number, 21..=28 | 61 | 66..)
}

fn aboard(host: &dyn Host, animal: EntityRef) -> bool {
    animal.is_vehicle(host) == Some(true) || animal.is_passenger(host) == Some(true)
}

pub fn tick(host: &mut dyn ServerHost, id: u32, breed: &Breed) {
    let Some(animal) = host.entity(id) else { return; };
    let Some(living) = host.living(animal) else { return; };
    if breed.number == 38 && animal.fire_ticks(host).is_some_and(|ticks| ticks > 0) {
        let _ = animal.clear_fire(host);
    }
    let Some(level) = animal.level(host) else { return; };
    let Some(now) = level.game_time(host) else { return; };
    if living.alive(host) != Some(true) || aboard(host, animal) { return; }
    if breed.floats() && let Some([dx, dy, dz]) = animal.velocity(host) && dy < -0.16 {
        let _ = animal.set_velocity(host, [dx, -0.16, dz]);
    }
    if (now + i64::from(id)) % 20 != 0 { return; }
    if animal.nbt(host).is_some_and(|data| matches!(data.get(&"Sitting".into()), Some(Tag::Byte(1))))
        && let Some(mob) = host.mob(animal) {
        let _ = mob.stop(host);
    }
    let Some(owner) = living.owner(host) else { return; };
    if magic::transform(host, animal, owner, now) { return; }
    if living.baby(host) != Some(false) { return; }
    let key = Holder::Entity(id);
    let pregnancy = timer_at(host, key, &PREGNANT);
    let Some(pos) = animal.position(host) else { return; };
    if pregnancy != 0 {
        let due = pregnancy >> 8;
        if now < due { return; }
        let Some(foal) = breeds::by_number((pregnancy & 255) as u8) else { return; };
        let Some(world) = level.dimension().id(host) else { return; };
        let _ = host.transaction(|host, _| {
            host.summon(&world, &format!("{NS}{}", foal.path), pos, [
                ("Age".into(), Tag::Int(-24000)),
                ("Owner".into(), owner_tag(owner)),
                ("PersistenceRequired".into(), Tag::Byte(1)),
            ].into()).ok_or(())?;
            PREGNANT.remove(host, key).map_err(|_| ())
        });
        return;
    }
    if timer_at(host, key, &READY) <= now { return; }
    let nearby = level.entities_in(host, [pos[0]-5.,pos[1]-2.,pos[2]-5.], [pos[0]+5.,pos[1]+2.,pos[2]+5.]).unwrap_or_default();
    let mate = nearby.into_iter().filter(|mate| mate.id() > id).find_map(|mate| {
        if aboard(host, mate) || !mate.distance_to_sqr(host, pos).is_some_and(|distance| distance <= 25.) { return None; }
        let other = kind(&mate.kind(host)?.id(host))?;
        let living = host.living(mate)?;
        let holder = Holder::Entity(mate.id());
        (living.alive(host) == Some(true) && living.baby(host) == Some(false)
            && living.owner(host).is_some() && timer_at(host, holder, &READY) > now
            && timer_at(host, holder, &PREGNANT) == 0).then_some((other, holder))
    });
    let Some((mate, holder)) = mate else { return; };
    let roll = level.with_random(host, |random| random.next_int_bound(20).unwrap_or(0)).unwrap_or(0);
    let foal = breeds::offspring(breed.number, mate.number, roll);
    let due = ((now + GESTATION) << 8) | i64::from(foal);
    let _ = host.transaction(|host, _| {
        PREGNANT.set(host, key, due).map_err(|_| ())?;
        READY.remove(host, key).map_err(|_| ())?;
        READY.remove(host, holder).map_err(|_| ())
    });
}

pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.cancelled { return; }
    let Some(breed) = kind(event.kind) else { return; };
    let Some(animal) = host.entity(event.entity) else { return; };
    super::equipment::drop_armor(host, animal);
    if (!(11..=20).contains(&breed.number) && !breed.magic()) || matches!(breed.number, 21|22) { return; }
    let ghost = if breed.flies() { 21 } else { 22 };
    if let Some(form) = breeds::by_number(ghost) {
        super::pet_ghost::raise(host, animal, &format!("{NS}{}", form.path), form.health() as f32, 56);
    }
}
