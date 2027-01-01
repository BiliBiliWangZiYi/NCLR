//! The entity owns the loot, including across chunk unloads. A chest window
//! is only a view. Never accept a stack or a slot change from the client.
use super::*;
use crate::wildlife::model::Body;
use std::{collections::BTreeMap, sync::Mutex};

const ROWS: u8 = 3;
const SLOTS: usize = ROWS as usize * 9;
const CONTENTS: AttachmentType<Compound> = AttachmentType {
    namespace: "civilization",
    name: "carcass",
    default: Compound::default,
    copy_on_death: false,
    sync: false,
    codec: Some(AttachmentCodec {
        encode: |v| Ok(v.clone()),
        decode: |v| Ok(v.clone()),
    }),
};
type Window = (u128, i32);
static VIEWS: Mutex<BTreeMap<Window, EntityRef>> = Mutex::new(BTreeMap::new());

fn game() -> impl Iterator<Item = (&'static str, Body)> {
    POPULATIONS
        .iter()
        .map(|p| (p.id, Body::Beast(p.species)))
        .chain([
            ("minecraft:rabbit", Body::Rabbit),
            ("minecraft:chicken", Body::Chicken),
            ("minecraft:goat", Body::Beast(Sheep)),
            ("minecraft:polar_bear", Body::Beast(Bear)),
            ("minecraft:cow", Body::Beast(Ox)),
            ("minecraft:mooshroom", Body::Beast(Ox)),
            ("minecraft:pig", Body::Beast(Boar)),
            ("minecraft:sheep", Body::Beast(Sheep)),
        ])
}
fn path(id: &str) -> String {
    format!("carcass_{}", id.split_once(':').unwrap().1)
}
fn source(id: &str) -> Option<&'static str> {
    let name = id.strip_prefix("civilization:carcass_")?;
    game()
        .find(|(kind, _)| kind.split_once(':').unwrap().1 == name)
        .map(|p| p.0)
}
pub(super) fn register(r: &mut dyn Registrar) {
    for (kind, _) in game() {
        super::super::attach(r, &format!("civilization:{}", path(kind)), Fallen);
    }
}

// Disabling AI also stops normal mob travel. Settle a mid-leap kill on
// the terrain and recheck when the block supporting it is dug away.
struct Fallen;
#[mod_api::horizon_part]
impl EntityPart for Fallen {
    fn general_entity_tick(&self, h: &mut dyn ServerHost, e: &mut GeneralEntityTickEvent) {
        let body = e.entity;
        if body.on_ground(h) == Some(true) && body.tick_count(h).unwrap_or_default() % 10 != 0 {
            return;
        }
        let speed = body.velocity(h).map_or(0., |v| v[1]);
        let fall = if body.is_in_water(h) == Some(true) {
            -0.07
        } else {
            (speed - 0.08).clamp(-1.5, -0.08)
        };
        let next = fall * 0.98;
        if speed != next {
            body.set_velocity(h, [0., next, 0.]);
        }
    }
}

pub(super) fn renderers(e: &mut RegisterEntityRenderersEvent) {
    for (kind, form) in game() {
        e.renderers.register(
            format!("civilization:{}", path(kind)),
            std::sync::Arc::new(form),
        );
    }
}

pub(crate) fn spawn(
    h: &mut dyn ServerHost,
    victim: EntityRef,
    kind: &str,
    drops: &[ItemDrop],
) -> Option<EntityRef> {
    let level = victim.level(h)?;
    let pos = victim.position(h)?;
    let (food, n) = meat(kind)?;
    let mut loot = vec![paleo::stack(h, food, n)?];
    for (name, count) in products(kind) {
        loot.push(paleo::stack(h, &format!("civilization:{name}"), count)?);
    }
    // Retain feathers, equipment and other extras once, excluding the meat
    // and hides already supplied by this species.
    for d in drops {
        let id = d.stack.item().id(h);
        if !matches!(id.as_str(), "minecraft:leather" | "minecraft:rabbit_hide")
            && !crate::forage::MEATS
                .contains(&id.replace("minecraft:cooked_", "minecraft:").as_str())
        {
            loot.push(d.stack.clone());
        }
    }
    if loot.len() > SLOTS {
        return None;
    }
    let mut data = Compound::default();
    for (i, s) in loot.iter().enumerate() {
        data.insert(
            i.to_string().as_str().into(),
            Tag::Compound(s.to_saved_nbt(h)?),
        );
    }
    let mut spawn = EntitySpawn::new(SpawnBody::Living {
        reason: SpawnReason::Conversion,
    });
    spawn.rotation = Some([
        victim
            .body_yaw(h)
            .or_else(|| victim.rotation(h).map(|r| r[0]))
            .unwrap_or(0.),
        0.,
    ]);
    let body = level.spawn_entity(h, &format!("civilization:{}", path(kind)), pos, &spawn)?;
    // Horizon draws template mobs through EntityRenderer. Keep only the
    // terrain physics and picking of the template, never its wolf behaviour.
    let Some(mob) = h.mob(body) else {
        body.discard(h);
        return None;
    };
    // A mob spawn may snap to the centre of its block.
    body.teleport_to(h, pos, spawn.rotation);
    mob.set_no_ai(h, true);
    mob.set_persistence_required(h);
    body.set_silent(h, true);
    body.set_invulnerable(h, true);
    if CONTENTS
        .set(h.attachments(), Holder::Entity(body.id()), data)
        .is_err()
    {
        body.discard(h);
        return None;
    }
    Some(body)
}

fn slots(h: &dyn Host, data: &Compound) -> Vec<Option<ItemStack>> {
    (0..SLOTS)
        .map(|i| {
            let Tag::Compound(s) = data.get(&i.to_string().as_str().into())? else {
                return None;
            };
            ItemStack::from_saved_nbt(h, s)
        })
        .collect()
}

// Spawn always puts the meat in slot zero. Re-read the same server-side
// inventory at bite time, in case a player or another scavenger got there first.
pub(crate) fn has_meat(h: &mut dyn ServerHost, body: EntityRef) -> bool {
    CONTENTS
        .get_existing(h.attachments(), Holder::Entity(body.id()))
        .ok()
        .flatten()
        .is_some_and(|data| data.contains_key(&"0".into()))
}

pub(crate) fn scavenge(h: &mut dyn ServerHost, body: EntityRef) -> Option<()> {
    let holder = Holder::Entity(body.id());
    let mut data = CONTENTS.get_existing(h.attachments(), holder).ok()??;
    let key = "0".into();
    let Tag::Compound(saved) = data.get(&key)? else {
        return None;
    };
    let stack = ItemStack::from_saved_nbt(h, saved)?;
    if !crate::forage::MEATS.contains(&stack.item().id(h).as_str()) {
        return None;
    }
    if let Some(rest) = stack.shrink(1) {
        data.insert(key, Tag::Compound(rest.to_saved_nbt(h)?));
    } else {
        data.remove(&key);
    }
    CONTENTS.set(h.attachments(), holder, data.clone()).ok()?;
    refresh(h, body, &data);
    Some(())
}

fn valid(h: &dyn Host, p: PlayerRef, body: EntityRef, reach: EntityReach) -> bool {
    p.is_spectator(h) == Some(false)
        && p.entity().is_alive(h) == Some(true)
        && p.within_entity_reach(h, body, reach) == Some(true)
}

pub fn interact(side: HostSide, e: &EntityInteractEvent) -> Option<InteractionResult> {
    let kind = source(e.kind)?;
    if let HostSide::Server(h) = side {
        let _ = open(h, e.entity as u32, kind);
    }
    Some(InteractionResult::Success)
}

fn open(h: &mut dyn ServerHost, id: u32, kind: &str) -> Option<()> {
    let p = h.players().acting_player()?;
    let body = h.entity(id)?;
    if !valid(h, p, body, EntityReach::Interact) {
        return None;
    }
    let living = LivingRef::new(p.entity());
    journal::observe_carcass(h, p);
    let Some(hand) = [Hand::Main, Hand::Off].into_iter().find(|&hand| {
        living
            .hand_item(h, hand)
            .is_some_and(|s| tools::KNIFE_IDS.contains(&s.item().id(h).as_str()))
    }) else {
        let _ = p.action_bar(h, tr("action.civilization.carcass.knife"));
        return None;
    };
    let holder = Holder::Entity(id);
    let mut data = CONTENTS.get_existing(h.attachments(), holder).ok()??;
    let contents = slots(h, &data);
    if contents.iter().all(Option::is_none) {
        return None;
    }
    let title = Text::translate(
        "container.civilization.carcass",
        vec![tr(&format!("entity.{}", kind.replace(':', ".")))],
    );
    let window = h
        .open_menu(p.uuid(), ROWS, title, contents, MenuReplace::CloseFirst)
        .ok()??;
    VIEWS.lock().unwrap().insert((p.uuid(), window), body);
    if data.insert("opened".into(), Tag::Byte(1)).is_none() {
        if CONTENTS.set(h.attachments(), holder, data).is_err() {
            h.close_menu(p.uuid());
            return None;
        }
        if p.is_creative(h) == Some(false) {
            living.hurt_and_break(
                h,
                if hand == Hand::Main {
                    EquipmentSlot::MainHand
                } else {
                    EquipmentSlot::OffHand
                },
                1,
            );
        }
        body.play_sound(h, "minecraft:entity.sheep.shear", 0.7, 0.82);
    }
    journal::practice(h, p, "butcher");
    Some(())
}

fn take_count(slot: i32, mode: i32, button: i32, count: u32) -> Option<u32> {
    if !(0..SLOTS as i32).contains(&slot) {
        return None;
    }
    match (mode, button) {
        (0, 0) | (1, 0 | 1) => Some(count),
        (0, 1) => Some(1),
        _ => None,
    }
}
pub fn clicked(h: &mut dyn ServerHost, e: &MenuClickedEvent) {
    let _ = take(h, e);
}
fn take(h: &mut dyn ServerHost, e: &MenuClickedEvent) -> Option<()> {
    let body = *VIEWS.lock().unwrap().get(&(e.uuid, e.window))?;
    let menu = h.menu(e.uuid, e.window)?;
    let p = h.player(e.uuid)?;
    if !valid(h, p, body, EntityReach::Container) {
        h.close_menu(e.uuid);
        return None;
    }
    let holder = Holder::Entity(body.id());
    let mut data = CONTENTS.get_existing(h.attachments(), holder).ok()??;
    let key = e.slot.to_string().as_str().into();
    let Tag::Compound(saved) = data.get(&key)? else {
        return None;
    };
    let stack = ItemStack::from_saved_nbt(h, saved)?;
    let amount = take_count(e.slot, e.mode, e.button, stack.count())?;
    if menu.slot(h, e.slot as usize)?? != stack || menu.carried(h)?.is_some() {
        return None;
    }
    let resource = ItemResource::of(&stack);
    if let Some(rest) = stack.shrink(amount) {
        data.insert(key, Tag::Compound(rest.to_saved_nbt(h)?));
    } else {
        data.remove(&key);
    }
    // Merge matching stacks before filling empty inventory slots. Roll back
    // the whole take if the inventory is full or the entity has disappeared.
    let inventory = p.entity().capability(h, &ENTITY_ITEMS, ())?;
    let result = h.transaction(|h, tx| {
        let mut left = amount;
        for filled in [true, false] {
            for slot in 0..36 {
                if inventory.resource(h, slot).is_some() != filled {
                    continue;
                }
                left -= inventory.insert(h, tx, slot, &resource, left);
                if left == 0 {
                    return CONTENTS
                        .set(h.attachments(), holder, data.clone())
                        .map_err(|_| ());
                }
            }
        }
        Err(())
    });
    if result.is_err() {
        let _ = p.action_bar(h, tr("action.civilization.carcass.full"));
        return None;
    }
    refresh(h, body, &data);
    Some(())
}

fn refresh(h: &mut dyn ServerHost, body: EntityRef, data: &Compound) {
    let remaining = slots(h, data);
    let empty = remaining.iter().all(Option::is_none);
    let viewers: Vec<_> = VIEWS
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(&k, &v)| (v == body).then_some(k))
        .collect();
    for (uuid, window) in viewers {
        if h.menu(uuid, window).is_some() {
            if empty {
                h.close_menu(uuid);
            } else {
                let _ = h.menu_set_items(uuid, window, remaining.clone());
            }
        }
    }
    if empty {
        body.discard(h);
    }
}
pub fn close(e: &MenuClosedEvent) {
    VIEWS.lock().unwrap().remove(&(e.uuid, e.window));
}
pub fn reset() {
    VIEWS.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_taking_from_a_loot_slot_is_allowed() {
        assert_eq!(take_count(0, 0, 0, 4), Some(4));
        assert_eq!(take_count(8, 0, 1, 4), Some(1));
        assert_eq!(take_count(26, 1, 0, 4), Some(4));
        for mode in 0..=6 {
            for slot in [-999, -1, 27, 62] {
                assert_eq!(take_count(slot, mode, 0, 4), None);
            }
            if mode >= 2 {
                assert_eq!(take_count(0, mode, 0, 4), None);
            }
        }
    }
    #[test]
    fn each_land_animal_has_a_distinct_saved_body_and_room_for_its_loot() {
        for (kind, _) in game() {
            let filename = format!("data/civilization/horizon/entity_type/{}.json", path(kind));
            assert!(std::path::Path::new(&filename).is_file(), "{filename}");
            assert_eq!(source(&format!("civilization:{}", path(kind))), Some(kind));
            assert!(meat(kind).is_some());
            assert!(products(kind).len() < SLOTS);
        }
        assert_eq!(source("minecraft:deer"), None);
    }
}
