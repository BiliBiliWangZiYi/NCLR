//! Let Me Despawn for Horizon — a port of the mod `let-me-despawn` by frikinjay
//! (github.com/frikinjay/let-me-despawn), LGPL-3.0.
//!
//! Vanilla marks a mob persistent the moment it picks up or equips an item, and
//! persistent mobs never despawn on their own — one of the largest sources of
//! entity lag. The original clears that flag in `Mob.setItemSlotAndDropWhenKilled`
//! and drops the equipment in `Mob.checkDespawn`/`remove`.
//!
//! Horizon's `MobRef::set_persistence_required` can only set the flag, never
//! clear it, and `mob_despawn` hands out a read-only host that refuses the reads
//! this needs. So the whole check runs in `entity_tick_pre`, which has a
//! writable host: a persistent mob that carries gear, has no name tag, and that
//! vanilla's own `Mob.checkDespawn` rule would discard gets its equipment
//! dropped at its feet and is removed on the next tick, so the item is not
//! taken with it.
//!
//! `entity_tick_pre` sits behind `entity_tick_listened`: a mod that hooks it
//! must hook that gate too and set `listened`, or the game tells no entity's
//! tick at all.
//!
//! Mobs with a custom name are left alone, matching the original's
//! `hasDespawnableName`.

use mod_api::{
    EntityRef, EntityTickListenedEvent, EntityTickPreEvent, EquipmentSlot, Flow, Hooks, Host,
    ItemStack, MobCategory, MobRef, ServerHost, Tag,
};
use std::collections::HashSet;
use std::sync::Mutex;

/// Mobs whose gear was dropped this tick; they are removed on the next one, so
/// the item is not taken with them.
static PENDING_REMOVE: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

fn mark_for_removal(id: u32) {
    if let Ok(mut guard) = PENDING_REMOVE.lock() {
        guard.get_or_insert_with(HashSet::new).insert(id);
    }
}

fn take_for_removal(id: u32) -> bool {
    PENDING_REMOVE
        .lock()
        .ok()
        .and_then(|mut guard| guard.as_mut().map(|set| set.remove(&id)))
        .unwrap_or(false)
}

#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// The gate `entity_tick_pre` and `entity_tick_post` sit behind: without it the game
    /// tells no entity's tick and keeps no list of them.
    fn entity_tick_listened(&self, _: &mut dyn ServerHost, event: &mut EntityTickListenedEvent) {
        event.listened = true;
    }

    /// Fires once per tick per ticking entity. A persistent mob that carries
    /// gear, has no name tag, and that vanilla's despawn rule would discard
    /// drops its equipment and is removed.
    fn entity_tick_pre(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityTickPreEvent<'_>,
    ) -> Flow {
        let id = event.entity;
        // A mob whose gear was dropped last tick leaves now, after the item.
        if take_for_removal(id) {
            if let Some(entity) = host.entity(id) {
                entity.discard(host);
            }
            return Flow::Continue;
        }

        let Some(entity) = host.entity(id) else {
            return Flow::Continue;
        };
        let Some(mob) = host.mob(entity) else {
            return Flow::Continue;
        };

        // Only mobs vanilla is keeping alive on purpose are interesting.
        if mob.persistence_required(host) != Some(true) {
            return Flow::Continue;
        }
        // Passengers, leashed mobs and species-specific reasons stay put.
        if mob.requires_custom_persistence(host) == Some(true) {
            return Flow::Continue;
        }
        // The persistence flag hides vanilla's own despawn rule; a mob the rule
        // would keep stays put, exactly as it did before this mod.
        if !vanilla_would_despawn(host, &mob, entity) {
            return Flow::Continue;
        }

        let living = mob.living();
        let mut carried: Vec<ItemStack> = Vec::new();
        for slot in EquipmentSlot::ALL {
            if let Some(stack) = living.equipment(host, slot) {
                if stack.count() > 0 {
                    carried.push(stack);
                }
            }
        }
        if carried.is_empty() {
            return Flow::Continue;
        }
        // A name tag still means "never despawn", as in the original. Reading the
        // saved data is the costly check, so it runs last.
        if has_custom_name(host, entity) {
            return Flow::Continue;
        }

        for stack in carried {
            let _ = entity.spawn_at_location(host, stack, 0.0);
        }
        mark_for_removal(id);
        Flow::Continue
    }
}

/// `Mob.checkDespawn`'s two discards, for a mob whose persistence flag hides
/// them: beyond the category's despawn distance from every player, or idle past
/// 600 ticks with the 1-in-800 roll landing and no player within 32 blocks.
fn vanilla_would_despawn(host: &dyn Host, mob: &MobRef, entity: EntityRef) -> bool {
    // `Mob.removeWhenFarAway` is false for animals, so vanilla never discards a
    // horse or a wolf this way, and taming one sets the persistence flag. The
    // mod API has no call for that predicate, and only monsters pick up gear, so
    // the check stays with them.
    if entity.classification(host) != Some(MobCategory::Monster) {
        return false;
    }
    let Some(level) = entity.level(host) else {
        return false;
    };
    let Some(players) = level.online_players(host) else {
        return false;
    };
    let mut nearest = f64::INFINITY;
    for player in players {
        if let Some(pos) = player.entity().position(host)
            && let Some(distance) = entity.distance_to_sqr(host, pos)
        {
            nearest = nearest.min(distance);
        }
    }
    if !nearest.is_finite() {
        return false;
    }

    // `MobCategory.getDespawnDistance` for MONSTER.
    if nearest > 128.0 * 128.0 {
        return true;
    }

    let idle = mob.no_action_time(host).unwrap_or(0);
    idle > 600 && nearest > 32.0 * 32.0 && idle_roll(entity.id(), idle) == 0
}

/// `this.random.nextInt(800) == 0`, drawn from the mob and how long it has been
/// idle so it changes every tick the mob stays idle.
fn idle_roll(id: u32, idle: i32) -> u32 {
    let mut x = (u64::from(id) ^ 0x9E37_79B9_7F4A_7C15)
        .wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        .wrapping_add(idle as u64);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    (x % 800) as u32
}

/// `Entity.hasCustomName`, read from the saved data: `EntityRef::name` falls
/// back to the type's name, so it cannot tell a name tag from a plain mob.
fn has_custom_name(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    entity
        .nbt(host)
        .is_some_and(|nbt| Tag::Compound(nbt).get("CustomName").is_some())
}
