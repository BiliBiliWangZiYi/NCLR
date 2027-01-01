use mod_api::{
    EntityInteractEvent, EntityRef, HostSide, InteractionResult,
    ItemPart, Registrar, ServerHost, Tag, UseOnEvent,
};

pub const EGG: &str = "mocreatures_horizon:incubating_scorpion_egg";

pub const PETS: &[&str] = &[
    "pet_cave_scorpion", "pet_dirt_scorpion", "pet_fire_scorpion",
    "pet_frost_scorpion", "pet_undead_scorpion",
];

pub fn index(kind: &str) -> Option<usize> {
    let path = kind.strip_prefix("mocreatures_horizon:")?;
    PETS.iter().position(|&pet| pet == path)
}

pub fn register(registrar: &mut dyn Registrar) {
    for (id, family) in PETS.iter().zip(super::scorpion::WILD) {
        registrar.declare_entity_attributes(id, "minecraft:wolf", vec![
            ("minecraft:max_health".into(), 20.0),
            ("minecraft:movement_speed".into(), 0.30),
            ("minecraft:attack_damage".into(), 3.0),
            ("minecraft:scale".into(), 1.0),
        ]).expect("pet scorpion attributes");
        let key = registrar.item_key(&format!("mocreatures_horizon:{}_egg", family.id));
        registrar.item_part(key, Egg(id));
    }
}

struct Egg(&'static str);

#[mod_api::horizon_part]
impl ItemPart for Egg {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        super::eggs::place(side, event, Some(format!("mocreatures_horizon:{}", self.0)))
    }
}

pub fn join(host: &mut dyn ServerHost, id: u32) {
    let Some(entity) = host.entity(id) else { return; };
    super::sizes::restore_wolf_max_health(host, entity, 20.0);
}

fn small_enough_to_carry(host: &mut dyn ServerHost, small: EntityRef) -> bool {
    let age = small.nbt(host).and_then(|data| data.get(&"Age".into()).cloned());
    matches!(age, Some(Tag::Int(ticks)) if ticks < -14_400)
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    index(event.kind)?;
    if event.stack.is_some_and(|stack| {
        let id = match side {
            HostSide::Client(host) => stack.item().id(&**host),
            HostSide::Server(host) => stack.item().id(&**host),
        };
        matches!(id.as_str(), "minecraft:bone" | "minecraft:wolf_armor" | "minecraft:shears")
    }) {
        return Some(InteractionResult::Consume);
    }
    if let Some(result) = super::ride::interact(side, event) { return Some(result); }
    if event.stack.is_some() { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let pet = host.entity(event.entity as u32)?;
    let player = host.players().acting_player()?;
    let living = host.living(pet)?;
    let rider = player.entity();
    if living.owner(&**host).is_some_and(|owner| owner != player.uuid()) { return Some(InteractionResult::Consume); }
    if pet.vehicle(&**host) == Some(rider) {
        let _ = pet.stop_riding(&mut **host);
        return Some(InteractionResult::SuccessServer);
    }
    if small_enough_to_carry(&mut **host, pet) {
        let owner = [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32);
        if pet.start_riding(&mut **host, rider, true) {
            if living.owner(&**host).is_none() {
                let _ = pet.merge_nbt(&mut **host, [("Owner".into(), Tag::IntArray(owner.to_vec()))].into());
                super::sizes::restore_wolf_max_health(&mut **host, pet, 20.0);
            }
            return Some(InteractionResult::SuccessServer);
        }
    }
    Some(InteractionResult::Consume)
}

pub fn input(host: &mut dyn ServerHost, event: &mod_api::PlayerInputEvent<'_>) {
    if event.flags & 32 == 0 { return; }
    let Some(player) = host.player(event.player) else { return; };
    let rider = player.entity();
    let Some(pets) = rider.passengers(host) else { return; };
    for pet in pets {
        if pet.kind(host).is_some_and(|kind| index(&kind.id(host)).is_some()) {
            let _ = pet.stop_riding(host);
        }
    }
}

