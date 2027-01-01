use super::{BREEDS, Breed, NS, READY, GESTATION, timer, timer_at, owner_tag};
use mod_api::{
    AttachmentType, EntityInteractEvent, EntityInvulnerabilityCheckEvent, EntityRef, Holder,
    HostTransaction, InteractionResult, PlayerRef, ServerHost, Tag,
};

static TRANSFORM: AttachmentType<i64> = timer("horse_transform");
fn dye(name: &str) -> Option<u8> {
    Some(match name {
        "minecraft:yellow_dye" => 48, "minecraft:purple_dye" => 49,
        "minecraft:light_blue_dye" => 51, "minecraft:pink_dye" => 52, "minecraft:lime_dye" => 53,
        "minecraft:black_dye" => 54, "minecraft:red_dye" => 55, "minecraft:blue_dye" => 56,
        "minecraft:cyan_dye" => 57, "minecraft:green_dye" => 58, "minecraft:orange_dye" => 59,
        _ => return None,
    })
}

pub fn interact(
    host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>, animal: EntityRef,
    player: PlayerRef, breed: &Breed, item: &str,
) -> Option<InteractionResult> {
    let key = Holder::Entity(animal.id());
    let source = event.stack?;
    let living = host.living(animal)?;
    if let Some(index) = super::super::equipment::armor_index(item) {
        if living.baby(host) != Some(false) || (index==3 && !breed.magic()) || (index!=3 && breed.number>=21) {
            return Some(InteractionResult::Consume);
        }
        super::super::equipment::equip(host, animal, player, event.hand, source, index, 0.0).ok()?;
        return Some(InteractionResult::SuccessServer);
    }

    let essence = item.strip_prefix("mocreatures_horizon:essence_of_");
    let colored = (breed.number==50).then(|| dye(item)).flatten();
    if essence.is_none() && colored.is_none() { return None; }
    if timer_at(host,key,&TRANSFORM)!=0 || super::aboard(host,animal) {
        return Some(InteractionResult::Consume);
    }
    let altitude = animal.position(host)?[1];
    let level = animal.level(host)?;
    let now = level.game_time(host)?;
    let number = breed.number;
    let target = colored.or_else(|| match essence {
        Some("undead") => match number {
            1..=20 | 60 | 61 => Some(23), 32|39|40 => Some(25), 36|48..=59 => Some(24), _=>None,
        },
        Some("fire") if number==61 => Some(38),
        Some("darkness") if number==61 => Some(32),
        Some("darkness") if number==39 => Some(40),
        Some("lightness") if number==38 => Some(36),
        Some("lightness") if number==32 && altitude>128. => Some(39),
        Some("lightness") if matches!(number,26..=28) => Some(number-3),
        _=>None,
    });
    let can_heal = match essence {
        Some("undead") => matches!(number,21..=28),
        Some("fire") => number==38,
        Some("darkness") => number==32,
        Some("lightness") => breed.magic() || matches!(number,23..=28),
        _=>false,
    };
    if target.is_none() && !can_heal { return Some(InteractionResult::Consume); }
    let at_health = living.health(host).is_some_and(|health| f64::from(health) >= breed.health());
    let breedable_essence = matches!(essence,Some("fire"|"darkness"|"lightness"))
        && can_heal && at_health && living.baby(host)==Some(false) && super::can_breed(number);
    host.transaction(|host,_| {
        if essence.is_some() {
            if player.is_creative(host)!=Some(true) { super::super::equipment::return_bottle(host,player,event.hand,source)?; }
        } else {
            super::super::eggs::spend_one(host,player,event.hand,source)?;
        }
        if let Some(target) = target {
            TRANSFORM.set(host,key,((now+100)<<8)|i64::from(target)).map_err(|_|())?;
        }
        if can_heal { let _ = living.set_health(host,breed.health() as f32); }
        if breedable_essence && target.is_none() {
            READY.set(host,key,now+GESTATION*2).map_err(|_|())?;
        }
        Ok::<(),()>(())
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

pub fn transform(host: &mut dyn ServerHost, animal: EntityRef, owner: u128, now: i64) -> bool {
    let key = Holder::Entity(animal.id());
    let timer = timer_at(host,key,&TRANSFORM);
    if timer==0 { return false; }
    if now < timer>>8 { return true; }
    let Some(target) = BREEDS.iter().find(|breed| breed.number == (timer&255) as u8) else { return true; };
    let Some(level) = animal.level(host) else { return true; };
    let Some(dimension) = level.dimension().id(host) else { return true; };
    let Some(at) = animal.position(host) else { return true; };
    let Some(source) = animal.nbt(host) else { return true; };
    let mut data: mod_api::Compound = [
        ("Owner".into(),owner_tag(owner)),
        ("PersistenceRequired".into(),Tag::Byte(1)),
    ].into();
    for field in ["Age","Rotation","Sitting","CustomName","CustomNameVisible"] {
        if let Some(value) = source.get(&field.into()) { data.insert(field.into(),value.clone()); }
    }
    let _ = host.transaction(|host,_| {
        let id = host.summon(&dimension,&format!("{NS}{}",target.path),at,data).ok_or(())?;
        super::super::ride::copy_saddle(host,animal.id(),id)?;
        super::super::bear_chest::copy_chest(host,animal.id(),id)?;
        super::super::equipment::copy_armor(host, animal.id(), id, 0.0)?;
        animal.discard(host).then_some(()).ok_or(())
    });
    true
}

pub fn invulnerability(event: &mut EntityInvulnerabilityCheckEvent<'_>) {
    if super::kind(event.kind).is_some_and(|breed| breed.number==38)
        && matches!(event.source.damage_type.strip_prefix("minecraft:").unwrap_or(event.source.damage_type),
            "in_fire" | "on_fire" | "lava" | "hot_floor" | "campfire")
    { event.invulnerable = true; }
}
