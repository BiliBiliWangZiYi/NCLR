//! `Jade.canBeTarget`, the hide lists (`TargetOperationRepositoryImpl`) and the
//! provider order (`PriorityStore`).
use crate::config::{Id, read, write};
use crate::json::J;
use mod_api::{BlockState, ClientHost, EntityRef, EquipmentSlot, FluidState};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::RwLock;

/// Ids hidden by `hide-blocks.json`, `hide-entities.json` and `hide-mob-effects.json`.
#[derive(Default)]
pub struct Hidden {
    pub blocks: HashSet<String>,
    pub entities: HashSet<String>,
    pub effects: HashSet<String>,
}

pub static HIDDEN: RwLock<Option<Hidden>> = RwLock::new(None);

pub fn hidden(f: impl FnOnce(&Hidden) -> bool) -> bool {
    HIDDEN.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(f)
}

/// `TargetOperationRepositoryImpl.reload` of one file. A new file gets the defaults
/// and the comment in the player's language.
pub fn load_hide_list(
    file: &Path,
    defaults: &[&str],
    comment: &str,
    known: &[String],
    log: &mut Vec<String>,
) -> HashSet<String> {
    let (j, error) = read(file);
    log.extend(error.map(|e| format!("Failed to read config file {}: {e}", file.display())));
    let list = j.as_ref().and_then(|j| j.get("values")).and_then(J::arr);
    let values: Vec<String> = match list {
        Some(a) => a.iter().filter_map(|v| v.str().map(String::from)).collect(),
        None => {
            let values = J::Arr(defaults.iter().map(|d| J::s(*d)).collect());
            let j = J::Obj(vec![("__comment".into(), J::s(comment)), ("values".into(), values)]);
            if let Err(e) = write(file, &j) {
                log.push(format!("Failed to write config file {}: {e}", file.display()));
            }
            defaults.iter().map(|d| d.to_string()).collect()
        }
    };
    let mut out = HashSet::new();
    for v in values {
        if v.len() > 1 && v.starts_with('/') && v.ends_with('/') {
            match regex::Regex::new(&v[1..v.len() - 1]) {
                Ok(p) => out.extend(known.iter().filter(|id| p.is_match(id)).cloned()),
                Err(e) => log.push(format!("Failed to parse ignore list entry: {v}: {e}")),
            }
            continue;
        }
        match Id::parse(&v).map(|id| id.to_string()).filter(|id| known.contains(id)) {
            Some(id) => {
                out.insert(id);
            }
            None => log.push(format!("Failed to parse ignore list entry: {v}")),
        }
    }
    out
}

/// `priorities.sort`: the providers in tooltip order. `keys` are the provider ids
/// with their default priority, `extra` the config keys. `sort-order.json` may
/// set priorities; ids it does not have yet are added as null.
pub fn sort_order(file: &Path, keys: &[(Id, i32)], extra: &[Id], log: &mut Vec<String>) -> Vec<Id> {
    let mut priority: HashMap<Id, i32> = keys.iter().cloned().collect();
    let mut order: Vec<Id> = keys.iter().map(|k| k.0.clone()).collect();
    let (j, error) = read(file);
    log.extend(error.map(|e| format!("Failed to read config file {}: {e}", file.display())));
    let saved = j.as_ref().and_then(J::obj).unwrap_or_default();
    for (k, v) in saved {
        if let (Some(id), Some(v)) = (Id::parse(k), v.i32()) {
            if priority.insert(id.clone(), v).is_none() {
                order.push(id);
            }
        }
    }
    let mut map: BTreeMap<String, J> = BTreeMap::new();
    for id in order.iter().filter(|id| !saved.iter().any(|(k, _)| Id::parse(k).as_ref() == Some(id))) {
        map.insert(id.to_string(), J::Null);
    }
    if !map.is_empty() {
        for (k, v) in saved {
            let id = Id::parse(k).map_or_else(|| k.clone(), |id| id.to_string());
            map.insert(id, v.i32().map_or(J::Null, J::int));
        }
        if let Err(e) = write(file, &J::Obj(map.into_iter().collect())) {
            log.push(format!("Failed to write config file {}: {e}", file.display()));
        }
    }
    for id in extra {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    let by = |id: &Id| priority.get(id).copied().unwrap_or(0);
    let (mut out, rest): (Vec<Id>, Vec<Id>) = order.into_iter().partition(Id::is_primary);
    out.sort_by_key(by);
    for id in rest {
        let main = Id { ns: id.ns.clone(), path: id.path.split('.').next().unwrap_or("").into() };
        let at = out.iter().position(|o| *o == main).map_or(0, |i| i + 1);
        out.insert(at, id);
    }
    out
}

pub fn fluid_at(host: &dyn ClientHost, pos: [i32; 3]) -> Option<FluidState> {
    let state: BlockState = host.client_session().client_level()?.block_state(host, pos)?;
    host.state_fluid_state(state).filter(|f| !f.is_empty())
}

/// `blockInteractionRange` and `entityInteractionRange` of the local player.
pub fn interaction_ranges(host: &dyn ClientHost) -> [f64; 2] {
    let player = host.local_player().and_then(|p| host.living(p.entity()));
    let get = |id: &str, def: f64| player.and_then(|p| p.attribute_value(host, id)).unwrap_or(def);
    [get("minecraft:block_interaction_range", 4.5), get("minecraft:entity_interaction_range", 3.0)]
}

/// The entity's type id.
pub fn type_id(host: &dyn ClientHost, e: EntityRef) -> String {
    e.kind(host).map(|k| k.id(host).to_string()).unwrap_or_default()
}

fn has_no_armor(host: &dyn ClientHost, e: EntityRef) -> bool {
    let Some(living) = host.living(e) else { return true };
    let armor =
        [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::Body];
    armor.into_iter().all(|slot| living.equipment(host, slot).is_none())
}

/// The types whose class is a `Projectile`.
const PROJECTILES: [&str; 19] = [
    "arrow",
    "spectral_arrow",
    "trident",
    "snowball",
    "egg",
    "ender_pearl",
    "experience_bottle",
    "splash_potion",
    "lingering_potion",
    "fireball",
    "small_fireball",
    "dragon_fireball",
    "wither_skull",
    "wind_charge",
    "breeze_wind_charge",
    "shulker_bullet",
    "llama_spit",
    "fishing_bobber",
    "firework_rocket",
];

/// `RayTracing.canBeTarget` with `Jade.canBeTarget`.
pub fn can_be_target(host: &dyn ClientHost, target: EntityRef, viewer: EntityRef) -> bool {
    let id = type_id(host, target);
    let path = id.strip_prefix("minecraft:").unwrap_or_default();
    let frozen = || host.tick_rate().is_some_and(|t| t.frozen);
    if PROJECTILES.contains(&path) && target.tick_count(host).is_some_and(|t| t <= 10) && !frozen() {
        return false;
    }
    let by_player = host.local_player().is_some_and(|p| p.entity() == viewer);
    if path == "item" && by_player && crate::vanilla::breaking(host).is_some() {
        return false;
    }
    // `isRemoved`, `isSpectator`; the dragon is not pickable itself, its parts are.
    if id.is_empty() || target.spectator(host) == Some(true) || target.is_multipart(host) == Some(true) {
        return false;
    }
    if viewer.vehicle(host) == Some(target) {
        return false;
    }
    let sees_all = by_player && viewer.spectator(host) == Some(true);
    if target.is_invisible(host) == Some(true) && !sees_all && has_no_armor(host, target) {
        return false;
    }
    !hidden(|h| h.entities.contains(&id))
}

/// `blockInteractionRange` and `entityInteractionRange` of a player on the server.
pub fn reach(host: &dyn mod_api::Host, player: EntityRef) -> [f64; 2] {
    let value = |id: &str, def: f64| {
        host.living(player).and_then(|l| l.attribute_value(host, id)).unwrap_or(def)
    };
    [value("minecraft:block_interaction_range", 4.5), value("minecraft:entity_interaction_range", 3.0)]
}

/// `PriorityStore.byKey`: the default priorities with the ones set in `sort-order.json`.
pub fn saved_priorities(file: &Path, keys: Vec<(Id, i32)>) -> HashMap<Id, i32> {
    let mut out: HashMap<Id, i32> = keys.into_iter().collect();
    let j = read(file).0;
    for (k, v) in j.as_ref().and_then(J::obj).unwrap_or_default() {
        if let (Some(id), Some(v)) = (Id::parse(k), v.i32()) {
            out.insert(id, v);
        }
    }
    out
}
