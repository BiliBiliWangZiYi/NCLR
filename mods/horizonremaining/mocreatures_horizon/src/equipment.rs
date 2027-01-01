use mod_api::{
    AttachmentType, EntityRef, Hand, Holder, Host, HostTransaction, Identifier, ItemStack,
    PlayerRef, ServerHost,
};

static ARMOR: AttachmentType<i64> = super::wild_horse::timer("horse_armor");

const ARMORS: &[(&str, f64)] = &[
    ("minecraft:iron_horse_armor", 5.0),
    ("minecraft:golden_horse_armor", 7.0),
    ("minecraft:diamond_horse_armor", 11.0),
    ("mocreatures_horizon:crystal_horse_armor", 15.0),
];

fn stack(host: &dyn Host, name: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(name).ok()?)?, 1)
}

fn drop_worn(host: &mut dyn ServerHost, animal: EntityRef, worn: i64) -> Result<(), ()> {
    let Some(&(name,_)) = worn.checked_sub(1).and_then(|index| ARMORS.get(index as usize)) else { return Ok(()); };
    let [x,y,z] = animal.position(host).ok_or(())?;
    let level = animal.level(host).ok_or(())?;
    let worn_item = stack(host,name).ok_or(())?;
    level.spawn_item(host,x,y+0.24,z,worn_item,10).map_err(|_|())?.ok_or(())?;
    Ok(())
}

pub fn drop_armor(host: &mut dyn ServerHost, animal: EntityRef) {
    let _ = host.transaction(|host, _| release_armor(host, animal));
}

pub fn release_armor(host: &mut dyn ServerHost, animal: EntityRef) -> Result<(), ()> {
    let worn = worn_armor(host, animal.id());
    if worn == 0 { return Ok(()); }
    drop_worn(host, animal, worn)?;
    ARMOR.remove(host, Holder::Entity(animal.id())).map_err(|_| ()).map(|_| ())
}

/// A pet that stays in the world must also lose the armor's attribute bonus.
pub fn release_live_armor(host: &mut dyn ServerHost, animal: EntityRef) -> Result<(), ()> {
    let worn = worn_armor(host, animal.id());
    if worn == 0 {
        return Ok(());
    }
    let (_, bonus) = ARMORS.get((worn - 1) as usize).ok_or(())?;
    let living = host.living(animal).ok_or(())?;
    let armor = living.attribute_base(host, "minecraft:armor").ok_or(())?;
    release_armor(host, animal)?;
    let restored = (armor - bonus).max(0.0);
    if armor != restored && !living.set_attribute_base(host, "minecraft:armor", restored) {
        return Err(());
    }
    Ok(())
}


fn worn_armor(host: &mut dyn ServerHost, id: u32) -> i64 {
    ARMOR.get_existing(host, Holder::Entity(id)).ok().flatten().unwrap_or(0)
}

pub fn armor_index(item: &str) -> Option<usize> {
    ARMORS.iter().position(|&(name, _)| name == item)
}

pub fn equip(
    host: &mut dyn ServerHost, animal: EntityRef, player: PlayerRef, hand: Hand,
    source: &ItemStack, index: usize, base: f64,
) -> Result<(), ()> {
    let (_, armor) = ARMORS.get(index).ok_or(())?;
    let previous = worn_armor(host, animal.id());
    let living = host.living(animal).ok_or(())?;
    let key = Holder::Entity(animal.id());
    host.transaction(|host, _| {
        drop_worn(host, animal, previous)?;
        super::eggs::spend_one(host, player, hand, source)?;
        ARMOR.set(host, key, (index + 1) as i64).map_err(|_| ())?;
        living.set_attribute_base(host, "minecraft:armor", base + armor).then_some(()).ok_or(())
    })
}

pub fn copy_armor(host: &mut dyn ServerHost, old: u32, new: u32, base: f64) -> Result<(), ()> {
    let worn = worn_armor(host, old);
    if worn == 0 { return Ok(()); }
    let (_, armor) = ARMORS.get((worn - 1) as usize).ok_or(())?;
    let body = host.entity(new).ok_or(())?;
    let living = host.living(body).ok_or(())?;
    ARMOR.set(host, Holder::Entity(new), worn).map_err(|_| ())?;
    living.set_attribute_base(host, "minecraft:armor", base + armor).then_some(()).ok_or(())
}

pub fn return_bottle(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, source: &ItemStack) -> Result<(), ()> {
    let bottle = stack(host,"minecraft:glass_bottle").ok_or(())?;
    if source.count() == 1 {
        let slot = if hand == Hand::Main { player.selected_slot(host).ok_or(())? as u32 } else { 40 };
        return player.set_inventory_slot(host,slot,Some(bottle)).map_err(|_|());
    }
    super::eggs::spend_one(host, player,hand,source)?;
    let [x,y,z] = player.entity().position(host).ok_or(())?;
    let level = player.level(host).ok_or(())?;
    level.spawn_item(host,x,y+0.2,z,bottle,0).map_err(|_|())?.ok_or(())?;
    Ok(())
}

