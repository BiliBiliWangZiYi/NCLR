use mod_api::{
    AttachmentType, Compound, EntityInteractEvent, EntityRef, Holder, HostTransaction,
    InteractionResult, LivingDeathEvent, PlayerRef, RandomSource, ServerHost, Tag,
};

use super::wyvern::{BASE_ARMOR, FORMS, PREFIX, Wyvern};

static EVOLVE: AttachmentType<i64> = crate::wild_horse::timer("wyvern_evolution");

const LIGHTNESS: &str = "mocreatures_horizon:essence_of_lightness";
const DARKNESS: &str = "mocreatures_horizon:essence_of_darkness";
const UNDEAD: &str = "mocreatures_horizon:essence_of_undead";

pub fn handles(item: &str) -> bool {
    matches!(item, LIGHTNESS | DARKNESS | UNDEAD) || crate::equipment::armor_index(item).is_some()
}

pub fn interact(
    host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>, body: EntityRef,
    owner: PlayerRef, form: &Wyvern, item: &str,
) -> Option<InteractionResult> {
    let living = host.living(body)?;
    let source = event.stack?;
    if let Some(armor) = crate::equipment::armor_index(item) {
        if armor >= 3 || living.baby(host) != Some(false) { return Some(InteractionResult::Consume); }
        crate::equipment::equip(host, body, owner, event.hand, source, armor, BASE_ARMOR).ok()?;
        return Some(InteractionResult::SuccessServer);
    }
    if super::wyvern::is_ghost(event.kind) { return Some(InteractionResult::Consume); }
    let key = Holder::Entity(body.id());
    if EVOLVE.get_existing(host,key).ok().flatten().unwrap_or(0) != 0
        || body.is_vehicle(host) == Some(true) || body.is_passenger(host) == Some(true)
    {
        return Some(InteractionResult::Consume);
    }
    let level = body.level(host)?;
    let now = level.game_time(host)?;
    let outcome = match (form.number, item) {
        (5, UNDEAD) => 6,
        (5, LIGHTNESS) => 7,
        (5, DARKNESS) => 8,
        (1..=4, LIGHTNESS) if living.baby(host) == Some(false) => 0,
        _ => return Some(InteractionResult::Consume),
    };
    host.transaction(|host, _| {
        if owner.is_creative(host) != Some(true) {
            crate::equipment::return_bottle(host, owner, event.hand, source)?;
        }
        if outcome > 0 {
            EVOLVE.set(host, key, ((now + 100) << 8) | i64::from(outcome)).map_err(|_| ())?;
        } else {
            let [x,y,z] = owner.entity().position(host).ok_or(())?;
            crate::eggs::incubate(host, level, [x, y + 0.05, z], owner.uuid(), Some(format!("{PREFIX}{}",form.name)))?;
        }
        Ok::<(), ()>(())
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

pub fn tick(host: &mut dyn ServerHost, body: EntityRef, now: i64) -> bool {
    let key = Holder::Entity(body.id());
    let Some(plan) = EVOLVE.get_existing(host,key).ok().flatten().filter(|&plan| plan != 0) else { return false; };
    if now < plan >> 8 || body.is_vehicle(host) == Some(true) || body.is_passenger(host) == Some(true) {
        return true;
    }
    let Some(form) = FORMS.iter().find(|form| form.number == (plan & 255) as u8) else { return true; };
    let Some(living) = host.living(body) else { return true; };
    let Some(owner) = living.owner(host) else { return true; };
    let Some(at) = body.position(host) else { return true; };
    let Some(dimension) = body.level(host).and_then(|level| level.dimension().id(host)) else { return true; };
    let Some(before) = body.nbt(host) else { return true; };
    let mut nbt: Compound = [
        ("Owner".into(), Tag::IntArray([96, 64, 32, 0].map(|shift| (owner >> shift) as i32).to_vec())),
        ("PersistenceRequired".into(), Tag::Byte(1)),
    ].into();
    for field in ["Age", "Sitting", "Rotation", "CustomName", "CustomNameVisible", "NoAI"] {
        if let Some(value) = before.get(&field.into()) { nbt.insert(field.into(), value.clone()); }
    }
    let _ = host.transaction(|host, _| {
        let id = host.summon(&dimension, &format!("{PREFIX}{}", form.name), at, nbt).ok_or(())?;
        crate::ride::copy_saddle(host, body.id(), id)?;
        crate::bear_chest::copy_chest(host, body.id(), id)?;
        crate::equipment::copy_armor(host, body.id(), id, BASE_ARMOR)?;
        body.discard(host).then_some(()).ok_or(())
    });
    true
}

pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    if event.cancelled { return; }
    let Some(form) = super::wyvern::kind(event.kind) else { return; };
    let Some(body) = host.entity(event.entity) else { return; };
    crate::equipment::drop_armor(host, body);
    if super::wyvern::is_ghost(event.kind) { return; }
    super::pet_ghost::raise(host, body, &super::wyvern::ghost_id(form), form.health() as f32, 40);
    if form.number != 6 { return; }
    let Some(level) = body.level(host) else { return; };
    let Some([x,y,z]) = body.position(host) else { return; };
    let Some(world) = level.dimension().id(host) else { return; };
    let quantity = level.with_random(host, |random| 1 + random.next_int_bound(2).unwrap_or(0)).unwrap_or(1);
    for index in 0..quantity {
        let _ = host.summon(&world, "mocreatures_horizon:maggot", [x + f64::from(index)*0.3, y, z], Default::default());
    }
}
