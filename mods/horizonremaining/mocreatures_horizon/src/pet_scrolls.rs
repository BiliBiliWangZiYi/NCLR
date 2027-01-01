use mod_api::{
    AttachmentType, CustomClickActionEvent, EntityInteractEvent, EntityRef, Flow, Hand, Holder,
    HostSide, HostTransaction, InteractionResult, PermissionLevel, PlayerRef, ServerHost, Tag, Text,
};

const FOR_SALE: &str = "mocreatures_pet_for_sale";
const RENAME: &str = "mocreatures_horizon:scroll_of_renaming";
const ACTION: &str = "mocreatures_horizon:rename_pet";
const SHOW_DIALOG: &str = "dialog show @s mocreatures_horizon:rename_pet";

#[derive(Clone, Copy)]
struct Naming {
    entity: EntityRef,
    uuid: u128,
    hand: Hand,
    slot: u32,
    expires: i64,
}

static NAMING: AttachmentType<Option<Naming>> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "pending_pet_name",
    default: || None,
    codec: None,
    copy_on_death: false,
    sync: false,
};

fn for_sale(host: &dyn ServerHost, animal: EntityRef) -> bool {
    animal.tags(host).is_some_and(|tags| tags.iter().any(|tag| tag == FOR_SALE))
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if !event.kind.starts_with("mocreatures_horizon:") {
        return None;
    }
    let HostSide::Server(host) = side else { return None; };
    let host = &mut **host;
    let animal = host.entity(event.entity as u32)?;
    let pet = host.living(animal)?;
    let sale = for_sale(host, animal);
    let Some(held) = event.stack else { return sale.then_some(InteractionResult::Consume); };
    let item = held.item().id(host);
    if sale && item != RENAME {
        return Some(InteractionResult::Consume);
    }
    if !matches!(item.as_str(), RENAME | "mocreatures_horizon:scroll_of_freedom" | "mocreatures_horizon:scroll_of_sale") {
        return None;
    }
    let player = host.players().acting_player()?;
    let owner = pet.owner(host);
    if (owner != Some(player.uuid()) && !(sale && owner.is_none() && item == RENAME))
        || pet.alive(host) != Some(true)
    {
        return Some(InteractionResult::Fail);
    }

    if item == RENAME {
        let slot = match event.hand {
            Hand::Main => player.selected_slot(host)? as u32,
            Hand::Off => 40,
        };
        let pending = Naming {
            entity: animal,
            uuid: animal.uuid(host)?,
            hand: event.hand,
            slot,
            expires: animal.level(host)?.game_time(host)? + 1200,
        };
        let holder = Holder::Player(player.uuid());
        NAMING.set(host, holder, Some(pending)).ok()?;
        if player.entity().run_command(host, SHOW_DIALOG, PermissionLevel::Gamemasters) {
            return Some(InteractionResult::SuccessServer);
        }
        let _ = NAMING.remove(host, holder);
        return Some(InteractionResult::Fail);
    }

    if animal.is_vehicle(host) == Some(true) || animal.is_passenger(host) == Some(true) {
        return Some(InteractionResult::Fail);
    }
    let released = item == "mocreatures_horizon:scroll_of_freedom";
    let committed = host.transaction(|host, _| {
        if released {
            super::ride::release_saddle(host, animal)?;
            super::equipment::release_live_armor(host, animal)?;
            super::bear_chest::release_chest(host, animal)?;
            if super::elephant::is_elephant(event.kind) {
                super::elephant::release_gear(host, animal)?;
            }
        }
        // An empty UUID list is read as no owner by stock Horizon.
        let patch = [
            ("Owner".into(), Tag::IntArray(Vec::new())),
            ("Tame".into(), Tag::Byte(i8::from(!released))),
            ("Sitting".into(), Tag::Byte(0)),
            ("PersistenceRequired".into(), Tag::Byte(1)),
        ].into();
        if !animal.merge_nbt(host, patch) || pet.owner(host).is_some() {
            return Err(());
        }
        if released {
            animal.set_custom_name(host, None).map_err(|_| ())?;
            let _ = animal.set_custom_name_visible(host, false);
        } else if !animal.add_tag(host, FOR_SALE) {
            return Err(());
        }
        super::eggs::spend_one(host, player, event.hand, held)
    });
    Some(if committed.is_ok() { InteractionResult::SuccessServer } else { InteractionResult::Fail })
}

fn nearby(host: &dyn ServerHost, player: PlayerRef, animal: EntityRef) -> Option<()> {
    let actor = player.entity();
    if actor.level(host)? != animal.level(host)? {
        return None;
    }
    let a = actor.position(host)?;
    let b = animal.position(host)?;
    (a.into_iter().zip(b).map(|(x, y)| (x-y)*(x-y)).sum::<f64>() <= 36.0).then_some(())
}

fn rename(host: &mut dyn ServerHost, player: PlayerRef, supplied: &str) -> Option<()> {
    let holder = Holder::Player(player.uuid());
    let pending = NAMING.get_existing(host, holder).ok().flatten().flatten()?;
    NAMING.remove(host, holder).ok()?;
    let label = supplied.trim();
    if label.is_empty() || label.chars().count() > 32 || label.chars().any(char::is_control) {
        return None;
    }
    let animal = pending.entity;
    nearby(host, player, animal)?;
    if animal.uuid(host)? != pending.uuid || animal.level(host)?.game_time(host)? > pending.expires {
        return None;
    }
    let pet = host.living(animal)?;
    let owner = pet.owner(host);
    let sale = owner.is_none() && for_sale(host, animal);
    if pet.alive(host) != Some(true) || (!sale && owner != Some(player.uuid())) {
        return None;
    }
    if pending.hand == Hand::Main && player.selected_slot(host)? as u32 != pending.slot {
        return None;
    }
    let (_, held) = player.inventory_slots(host)?.into_iter().find(|(slot, _)| *slot == pending.slot)?;
    if held.item().id(host) != RENAME {
        return None;
    }
    host.transaction(|host, _| {
        super::eggs::spend_one(host, player, pending.hand, &held)?;
        if sale {
            let uuid = [96,64,32,0].map(|shift| (player.uuid() >> shift) as i32);
            let patch = [
                ("Owner".into(), Tag::IntArray(uuid.to_vec())),
                ("Tame".into(), Tag::Byte(1)),
            ].into();
            if !animal.merge_nbt(host, patch) || pet.owner(host) != Some(player.uuid())
                || !animal.remove_tag(host, FOR_SALE)
            {
                return Err(());
            }
        }
        animal.set_custom_name(host, Some(Text::literal(label))).map_err(|_| ())?;
        Ok::<(), ()>(())
    }).ok()
}

pub fn submit(host: &mut dyn ServerHost, event: &mut CustomClickActionEvent<'_>) -> Flow {
    if event.id != ACTION {
        return Flow::Continue;
    }
    if let Some(player) = host.player(event.player).or_else(|| host.players().acting_player())
        && let Some(Tag::Compound(values)) = event.payload
        && let Some(Tag::String(label)) = values.get(&"pet_name".into())
    {
        rename(host, player, &label.to_string_lossy());
    }
    Flow::Cancel
}
