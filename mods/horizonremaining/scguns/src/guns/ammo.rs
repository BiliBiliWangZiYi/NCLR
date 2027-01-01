// Ammo files (`data/<ns>/ammo/*.json`): which gun types accept them, damage, bonuses and effects.
// Linked to: guns (loading and firing), guns/hud, guns/mobs.

use super::*;
use std::collections::BTreeMap;

const LOADED_AMMO: &str = "loaded_ammo";
// Off hand slot in the inventory: as with arrows, it counts first.
const OFFHAND: u32 = 40;

pub(super) struct Ammo {
    pub id: String,
    fits: Vec<String>,
    damage: f64,
    bonus: Vec<(String, f64)>,
    // (effect, ticks, level from 0)
    effects: Vec<(String, i32, i32)>,
    fire: i32,
    freeze: i32,
}

static AMMO: RwLock<BTreeMap<String, Arc<Ammo>>> = RwLock::new(BTreeMap::new());
// (shot, target) pairs that already got the effects: once per shot, not per pellet.
static AFFECTED: Mutex<Vec<(u64, u128)>> = Mutex::new(Vec::new());

fn read(id: &str, json: &Value) -> Ammo {
    let number = |value: &Value, default: f64| value.as_f64().unwrap_or(default).max(0.0);
    let ticks = |key: &str| (number(&json[key], 0.0) * 20.0).min(72_000.0) as i32;
    Ammo {
        id: id.to_string(),
        fits: json["fits"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|kind| kind.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        damage: number(&json["damage"], 1.0),
        bonus: json["bonus"]
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(target, by)| (target.clone(), number(by, 1.0)))
                    .collect()
            })
            .unwrap_or_default(),
        effects: json["effects"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|effect| {
                        let name = effect["id"].as_str()?.to_string();
                        let time = (number(&effect["seconds"], 5.0) * 20.0).min(72_000.0) as i32;
                        let level = number(&effect["level"], 1.0).clamp(1.0, 256.0) as i32;
                        Some((name, time, level - 1))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        fire: ticks("fire"),
        freeze: ticks("freeze"),
    }
}

struct Listener;

impl ServerReloadListener for Listener {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        let mut all = BTreeMap::new();
        for id in context.list() {
            let Some(json) = context
                .read(id)
                .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
            else {
                continue;
            };
            let key = format!("{}:{}", id.namespace(), id.path());
            all.insert(key.clone(), Arc::new(read(&key, &json)));
        }
        Ok(<dyn ReloadApply>::new(move || {
            *AMMO.write_guard() = all;
        }))
    }
}

pub(super) fn register(event: &mut AddServerReloadListenersEvent<'_>) {
    if let (Ok(id), Ok(converter)) = (
        Identifier::parse("scguns:ammo"),
        FileToIdConverter::json("ammo"),
    ) {
        let _ = event.listeners.add_listener(id, converter, Arc::new(Listener));
    }
}

// Ammo a gun accepts: its `ammo` field if present; otherwise all that fit its type.
fn accepted(gun: &Gun) -> Vec<String> {
    if let Some(only) = &gun.ammo {
        return vec![only.clone()];
    }
    let fitting: Vec<String> = AMMO
        .read_guard()
        .values()
        .filter(|ammo| gun.kind.as_ref().is_some_and(|kind| ammo.fits.contains(kind)))
        .map(|ammo| ammo.id.clone())
        .collect();
    if fitting.is_empty() {
        vec![DEFAULT_AMMO.to_string()]
    } else {
        fitting
    }
}

fn is_item(host: &dyn Host, stack: &ItemStack, id: &str) -> bool {
    Identifier::parse(id)
        .ok()
        .and_then(|id| host.item_key(&id))
        == Some(stack.item())
}

// The ammo already inside the gun.
pub(super) fn loaded_in(gun: &Gun, held: &ItemStack) -> Option<String> {
    let data = crate::blueprint::stored_data(held);
    let stored = data.get(&LOADED_AMMO.into())?;
    accepted(gun)
        .into_iter()
        .find(|id| *stored == Tag::String(id.as_str().into()))
}

pub(super) fn mark(data: &mut Compound, id: &str) {
    data.insert(LOADED_AMMO.into(), Tag::String(id.into()));
}

// The first ammo this gun accepts (what the HUD shows when nothing is carried).
pub(super) fn default_for(gun: &Gun) -> String {
    accepted(gun)
        .into_iter()
        .next()
        .unwrap_or_else(|| DEFAULT_AMMO.to_string())
}

// The first accepted ammo in the inventory (off hand first).
fn first_carried(host: &dyn Host, player: PlayerRef, gun: &Gun) -> Option<String> {
    let mut slots = player.inventory_slots(host)?;
    slots.sort_by_key(|(slot, _)| *slot != OFFHAND);
    let ids = accepted(gun);
    slots.iter().find_map(|(_, stack)| {
        ids.iter()
            .find(|id| is_item(host, stack, id))
            .cloned()
    })
}

// Ammo the next reload uses: the one in the magazine (no mixing), or the first the player carries.
pub(super) fn next(
    host: &dyn Host,
    player: PlayerRef,
    gun: &Gun,
    held: &ItemStack,
    rounds: i32,
) -> Option<String> {
    if rounds > 0 {
        // A gun loaded before ammo was marked takes the first accepted one.
        loaded_in(gun, held).or_else(|| accepted(gun).into_iter().next())
    } else {
        first_carried(host, player, gun)
    }
}

// Stacks of this ammo in the inventory: (slot, stack), off hand first.
pub(super) fn stacks(host: &dyn Host, player: PlayerRef, id: &str) -> Vec<(u32, ItemStack)> {
    let Some(mut slots) = player.inventory_slots(host) else {
        return Vec::new();
    };
    slots.sort_by_key(|(slot, _)| *slot != OFFHAND);
    slots.retain(|(_, stack)| is_item(host, stack, id));
    slots
}

fn get(id: &str) -> Option<Arc<Ammo>> {
    AMMO.read_guard().get(id).cloned()
}

// Ammo of a player's shot. In Creative, with nothing loaded, the carried one applies.
pub(super) fn for_shot(
    host: &dyn Host,
    player: PlayerRef,
    gun: &Gun,
    held: &ItemStack,
    infinite: bool,
) -> Option<Arc<Ammo>> {
    let id = if infinite {
        first_carried(host, player, gun).or_else(|| loaded_in(gun, held))
    } else {
        loaded_in(gun, held)
    };
    get(&id?)
}

// Ammo a mob or the Mannequin holds in its other hand, for its shots.
pub(super) fn for_mob(host: &mut dyn ServerHost, entity: EntityRef, gun: &Gun) -> Option<Arc<Ammo>> {
    let held = host.living(entity)?.hand_item(host, Hand::Off)?;
    let id = accepted(gun)
        .into_iter()
        .find(|id| is_item(host, &held, id))?;
    get(&id)
}

// How much the damage is multiplied against this target.
pub(super) fn multiplier(host: &dyn ServerHost, ammo: &Ammo, victim: EntityRef) -> f64 {
    let Some(kind) = victim.kind(host).map(|key| key.id(host)) else {
        return ammo.damage;
    };
    let bonus = ammo
        .bonus
        .iter()
        .find(|(target, _)| match target.strip_prefix('#') {
            Some(tag) => host.entity_type_in_tag(&kind, tag),
            None => *target == kind,
        })
        .map_or(1.0, |&(_, by)| by);
    ammo.damage * bonus
}

// Effects, fire and freezing on a target hit.
pub(super) fn affect(
    host: &mut dyn ServerHost,
    ammo: &Ammo,
    victim: EntityRef,
    living: LivingRef,
    shot: u64,
) {
    let Some(uuid) = victim.uuid(host) else {
        return;
    };
    {
        let mut done = AFFECTED.guard();
        if done.contains(&(shot, uuid)) {
            return;
        }
        if done.len() >= 64 {
            done.remove(0);
        }
        done.push((shot, uuid));
    }
    for (name, ticks, amplifier) in &ammo.effects {
        if let Some(key) = host.effect_key(name) {
            let effect = ActiveEffect::new(key, *ticks, *amplifier, false, true, true);
            let _ = living.add_effect(host, &effect);
        }
    }
    if ammo.fire > 0 {
        let _ = victim.set_remaining_fire_ticks(host, ammo.fire);
    }
    if ammo.freeze > 0 {
        // The game only hurts past 140 ticks of freezing.
        let _ = victim.set_ticks_frozen(host, ammo.freeze + 140);
    }
}
