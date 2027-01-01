use mod_api::{
    AttachmentType, EntityInteractEvent, EntityRef, Holder, HostTransaction, Identifier,
    InteractionResult, ItemStack, PlayerRef, ServerHost,
};

static EQUIPPED: AttachmentType<i64> = AttachmentType {
    sync: true, ..crate::wild_horse::timer("elephant_tusks")
};

const ITEMS: [&str; 3] = [
    "mocreatures_horizon:tusks_wood", "mocreatures_horizon:tusks_iron",
    "mocreatures_horizon:tusks_diamond",
];

const DURABILITY: [u32; 3] = [59, 250, 1000];

fn tier(item: &str) -> Option<usize> {
    ITEMS.iter().position(|&id| id == item)
}

pub fn handles(item: &str) -> bool {
    tier(item).is_some() || matches!(item, "minecraft:wooden_pickaxe" | "minecraft:stone_pickaxe"
        | "minecraft:iron_pickaxe" | "minecraft:golden_pickaxe" | "minecraft:diamond_pickaxe"
        | "minecraft:netherite_pickaxe" | "minecraft:copper_pickaxe")
}

pub fn attachment() -> &'static AttachmentType<i64> { &EQUIPPED }

pub fn color(packed: i64) -> Option<u32> {
    [0x9e6736, 0xbac5cd, 0x52d9c6].get(((packed >> 32) - 1) as usize).copied()
}

pub fn synchronize(host: &mut dyn ServerHost, body: EntityRef) {
    let key = Holder::Entity(body.id());
    if let Ok(Some(value)) = EQUIPPED.get_existing(host, key) {
        let _ = EQUIPPED.set(host, key, value);
    }
}

pub fn interact(
    host: &mut dyn ServerHost, body: EntityRef, player: PlayerRef, event: &EntityInteractEvent<'_>,
) -> Option<InteractionResult> {
    let stack = event.stack?;
    let key = Holder::Entity(body.id());
    let item = stack.item().id(host);
    let new = tier(&item).map(|tier| (tier, stack.damage()));
    if new.is_some_and(|(tier, damage)| damage >= DURABILITY[tier]) { return Some(InteractionResult::Consume); }
    if new.is_none() && EQUIPPED.get_existing(host, key).ok()?.is_none() { return None; }
    host.transaction(|host, _| {
        release(host, body)?;
        if let Some((tier, damage)) = new {
            crate::eggs::spend_one(host, player, event.hand, stack)?;
            EQUIPPED.set(host, key, (((tier + 1) as i64) << 32) | i64::from(damage)).map_err(|_| ())?;
        }
        Ok::<(), ()>(())
    }).ok()?;
    super::play_gear_sound(host, body, super::ARMOR_SOUND);
    Some(InteractionResult::SuccessServer)
}

pub fn release(host: &mut dyn ServerHost, body: EntityRef) -> Result<(), ()> {
    let key = Holder::Entity(body.id());
    let Some(value) = EQUIPPED.get_existing(host, key).map_err(|_| ())? else { return Ok(()); };
    let item = ITEMS.get(((value >> 32) - 1) as usize).ok_or(())?;
    let level = body.level(host).ok_or(())?;
    let [x, y, z] = body.position(host).ok_or(())?;
    let key_id = host.item_key(&Identifier::parse(item).map_err(|_| ())?).ok_or(())?;
    let mut stack = ItemStack::new(key_id, 1).ok_or(())?;
    stack.set_damage(value as u32);
    level.spawn_item(host, x, y + 0.2, z, stack, 10).map_err(|_| ())?.ok_or(())?;
    EQUIPPED.remove(host, key).map_err(|_| ())?;
    Ok(())
}

pub fn strength(host: &mut dyn ServerHost, body: EntityRef) -> Option<u32> {
    let value = EQUIPPED.get_existing(host, Holder::Entity(body.id())).ok().flatten()?;
    let strength = (value >> 32) as u32;
    (1..=3).contains(&strength).then_some(strength)
}

pub fn wear(host: &mut dyn ServerHost, body: EntityRef) -> bool {
    let key = Holder::Entity(body.id());
    let Ok(Some(value)) = EQUIPPED.get_existing(host, key) else { return false; };
    let Some(&limit) = DURABILITY.get(((value >> 32) - 1) as usize) else { return false; };
    let damage = (value as u32).saturating_add(1);
    if damage >= limit {
        if EQUIPPED.remove(host, key).is_err() { return false; }
        super::play_gear_sound(host, body, super::TUSK_BREAK_SOUND);
        return false;
    }
    EQUIPPED.set(host, key, ((value >> 32) << 32) | i64::from(damage)).is_ok()
}
