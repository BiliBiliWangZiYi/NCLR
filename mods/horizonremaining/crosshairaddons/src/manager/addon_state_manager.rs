//! `manager/AddonStateManager.java`.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, CrosshairTarget, EntityRef, EquipmentSlot};

use crate::config::crosshair_addons_config as config;
use crate::config::state::State;
use crate::shield_state;

const ROCKET_LIFETIME_RANDOM_MEAN: f32 = 5.5;
/// Set when the config is saved.
pub static REFRESH_ENTITIES: AtomicBool = AtomicBool::new(false);

pub struct AddonStateManager {
    hitmarker_time: i32,
    shield_break_time: i32,
    hovered_entity_time: i32,
    cache_update_tick: i32,
    /// The ids of the types in `cachedIndicatorEntities`.
    cached_indicator_entities: HashSet<String>,
    cache_filled: bool,
    rocket_active: bool,
    rocket_progress: f32,
}

impl AddonStateManager {
    pub fn new() -> AddonStateManager {
        AddonStateManager {
            hitmarker_time: 0,
            shield_break_time: 0,
            hovered_entity_time: 0,
            cache_update_tick: 0,
            cached_indicator_entities: HashSet::new(),
            cache_filled: false,
            rocket_active: false,
            rocket_progress: 0.0,
        }
    }

    /// `updateCachedEntityTypes`.
    pub fn update_cached_entity_types(&mut self, host: &dyn ClientHost) {
        self.cached_indicator_entities.clear();
        let list = config::get().entity_indicator_entity_list.clone();
        for entity_id in list {
            if let Some(id) = get_entity_type_from_string(host, Some(&entity_id)) {
                self.cached_indicator_entities.insert(id);
            }
        }
    }

    /// `onShieldBreak`: `WalksyLibEvents.SHIELD_DISABLE`.
    pub fn on_shield_break(&mut self) {
        let mut c = config::get();
        self.shield_break_time = c.shield_break_duration;
        c.shield_break_addon.reset_animation();
    }

    /// `onAttackEntity` for a living target that is a player.
    pub fn on_attack_entity(&mut self) {
        let mut c = config::get();
        if c.hitmarker_toggle_on_attack {
            self.hitmarker_time = c.hitmarker_duration;
            c.hitmarker_addon.reset_animation();
        }
    }

    pub fn on_arrow_hit(&mut self) {
        let mut c = config::get();
        self.hitmarker_time = c.hitmarker_duration;
        c.hitmarker_addon.reset_animation();
    }

    /// `onBoostingRocketTick(rocket, life)`, with the flight duration of the rocket's item.
    pub fn on_boosting_rocket_tick(&mut self, life: i32, duration: u8) {
        let flight = 1.0 + f32::from(duration);
        let lifetime = 10.0 * flight + ROCKET_LIFETIME_RANDOM_MEAN;
        let progress = ((lifetime - life as f32) / lifetime).clamp(0.0, 1.0);
        self.rocket_progress = if self.rocket_active { self.rocket_progress.max(progress) } else { progress };
        self.rocket_active = true;
    }

    pub fn get_rocket_progress(&self) -> f32 {
        if self.rocket_active { self.rocket_progress } else { 0.0 }
    }

    /// `START_CLIENT_TICK` → `tick()`.
    pub fn tick(&mut self, host: &dyn ClientHost) {
        self.rocket_active = false;
        if self.hitmarker_time > 0 {
            self.hitmarker_time -= 1;
        }
        if self.shield_break_time > 0 {
            self.shield_break_time -= 1;
        }
        self.cache_update_tick += 1;
        // `onSave` refreshes the cache at once.
        let saved = REFRESH_ENTITIES.swap(false, Ordering::AcqRel);
        if saved || self.cache_update_tick >= 100 || !self.cache_filled {
            // The entity-type registry loads with the first world; try again until it has.
            self.update_cached_entity_types(host);
            self.cache_filled = !self.cached_indicator_entities.is_empty()
                || config::get().entity_indicator_entity_list.is_empty();
            self.cache_update_tick = 0;
        }
    }

    /// `checkTarget` (END_CLIENT_TICK).
    pub fn check_target(&mut self, host: &dyn ClientHost) {
        if host.local_player().is_none() {
            return;
        }
        match crosshair_entity(host) {
            Some(entity) => {
                self.hovered_entity_time += 1;
                if self.hovered_entity_time == 1 {
                    let mut c = config::get();
                    c.entity_indicator_addon.reset_animation();
                    if is_player(host, entity) && is_using_shield(host, entity) {
                        c.shield_indicator_addon.reset_animation();
                    }
                }
            }
            None => self.hovered_entity_time = 0,
        }
    }

    /// `get(State)`.
    pub fn get(&self, host: &dyn ClientHost, state: State) -> bool {
        if host.local_player().is_none() {
            return false;
        }
        let c = config::get();
        match state {
            State::Elytra => c.elytra_addon_enabled && wears_elytra(host),
            State::Rocket => c.rocket_addon_enabled && self.rocket_active,
            State::Hitmarker => {
                c.hitmarker_addon_enabled
                    && ((!c.hitmarker_stop_on_animation_end && self.hitmarker_time > 0)
                        || (c.hitmarker_stop_on_animation_end && !c.hitmarker_addon.has_played_once()))
            }
            State::ShieldBreak => {
                c.shield_break_addon_enabled
                    && ((!c.shield_break_stop_on_animation_end && self.shield_break_time > 0)
                        || (c.shield_break_stop_on_animation_end && !c.shield_break_addon.has_played_once()))
            }
            State::ShieldIndicator => {
                if !c.shield_indicator_enabled {
                    return false;
                }
                match crosshair_entity(host) {
                    Some(target) if is_player(host, target) => is_using_shield(host, target),
                    _ => false,
                }
            }
            State::Indicator => {
                if !c.entity_indicator_addon_enabled {
                    return false;
                }
                let Some(target) = crosshair_entity(host) else {
                    return false;
                };
                if c.entity_indicator_show_all {
                    return true;
                }
                target
                    .kind(host)
                    .is_some_and(|kind| self.cached_indicator_entities.contains(&kind.id(host)))
            }
        }
    }
}

/// `client.crosshairPickEntity`.
pub fn crosshair_entity(host: &dyn ClientHost) -> Option<EntityRef> {
    match host.crosshair_target() {
        Some(CrosshairTarget::Entity { entity, .. }) => Some(entity),
        _ => None,
    }
}

pub fn wears_elytra(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else {
        return false;
    };
    host.living(player.entity())
        .and_then(|living| living.equipment(host, EquipmentSlot::Chest))
        .is_some_and(|stack| stack.item().id(host) == "minecraft:elytra")
}

pub fn is_player(host: &dyn ClientHost, entity: EntityRef) -> bool {
    entity.kind(host).is_some_and(|k| k.id(host) == "minecraft:player")
}

/// `WalksyLib.getShieldStateData().isUsingShield(player)`.
fn is_using_shield(host: &dyn ClientHost, entity: EntityRef) -> bool {
    shield_state::is_using_shield(host, entity.id())
}

/// `CrosshairAddons.getEntityTypeFromString`: the id of the type a configured name stands for.
pub fn get_entity_type_from_string(host: &dyn ClientHost, name: Option<&str>) -> Option<String> {
    let name = name?;
    if name.trim().is_empty() {
        return None;
    }
    let normalized = name.trim().to_lowercase().replace(' ', "_");
    let id = if normalized.contains(':') { normalized.clone() } else { format!("minecraft:{normalized}") };
    // The registry's own keys: `entity_type_exists` answers false for vanilla's types.
    let keys: Vec<String> = host.entity_type_keys().into_iter().map(|key| key.id(host)).collect();
    if keys.contains(&id) {
        return Some(id);
    }
    keys.into_iter().find(|full| full.split_once(':').map_or(full.as_str(), |(_, p)| p).contains(&normalized))
}
