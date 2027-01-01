//! Moving items between a player and a container. Each move is a transaction: all of it happens, or none.

use mod_api::{Capability, ITEMS, ItemResource, ItemStack, PlayerRef, ResourceHandler, ServerHost, run_transaction};

use super::rules::{Filter, slot};
use crate::shared::stack;

pub type Container = Capability<dyn ResourceHandler<ItemResource>>;

/// The container at a place, by the face that looks at the manager.
pub fn container(host: &mut dyn ServerHost, level: mod_api::LevelRef, at: [i32; 3], face: mod_api::Direction) -> Option<Container> {
    level.capability(host, &ITEMS, at, Some(face))
}

fn takes(host: &dyn ServerHost, filter: &Filter, item: &ItemStack) -> bool {
    filter.takes(&item.item().id(host), || stack::tags(host, item), || stack::components(item))
}

/// The page's slot as the game's, if one was asked for.
fn asked(n: Option<i32>) -> Result<Option<u32>, String> {
    n.map(|n| slot(n).ok_or_else(|| format!("No slot {n} in a player's inventory"))).transpose()
}

fn stack_in(host: &dyn ServerHost, player: PlayerRef, slot: u32) -> Option<ItemStack> {
    player.inventory_slots(host)?.into_iter().find(|(n, _)| *n == slot).map(|(_, s)| s)
}

/// Put up to all of `item` in a player's slot. How many went in.
fn put(host: &mut dyn ServerHost, player: PlayerRef, slot: u32, item: &ItemStack) -> Result<u32, String> {
    let most = host.max_stack_size(item.item()).unwrap_or(64);
    let there = stack_in(host, player, slot);
    let held = there.as_ref().map_or(0, ItemStack::count);
    if there.is_some_and(|t| !t.is_stackable_with(item)) {
        return Ok(0);
    }
    let went = item.count().min(most.saturating_sub(held));
    if went > 0 {
        let mut new = item.clone();
        new.set_count(held + went).map_err(|e| format!("{e:?}"))?;
        player.set_inventory_slot(host, slot, Some(new)).map_err(|e| format!("{e:?}"))?;
    }
    Ok(went)
}

/// Put `item` where it goes: the slot asked for, or beside the same items and then in empty slots.
fn give(host: &mut dyn ServerHost, player: PlayerRef, to: Option<u32>, mut item: ItemStack) -> Result<u32, String> {
    let slots = match to {
        Some(slot) => vec![slot],
        None => {
            let full = player.inventory_slots(host).ok_or("Player not found")?;
            let used = |n: &u32| full.iter().any(|(slot, _)| slot == n);
            (0..36).filter(used).chain((0..36).filter(|n| !used(n))).collect()
        }
    };
    let whole = item.count();
    let mut went = 0;
    for slot in slots {
        went += put(host, player, slot, &item)?;
        if went == whole {
            break;
        }
        item.set_count(whole - went).map_err(|e| format!("{e:?}"))?;
    }
    Ok(went)
}

pub fn to_player(host: &mut dyn ServerHost, from: &Container, player: PlayerRef, filter: &Filter) -> Result<u32, String> {
    let to = asked(filter.to)?;
    let mut moved = 0;
    for index in 0..from.size(host) {
        if moved >= filter.count || filter.from.is_some_and(|n| usize::try_from(n) != Ok(index)) {
            continue;
        }
        let Some(resource) = from.resource(host, index).filter(|r| takes(host, filter, r.as_stack())) else { continue };
        let want = (filter.count - moved).min(from.amount(host, index)).min(99);
        let Some(item) = resource.to_stack(want) else { continue };
        moved += run_transaction(host, |host, tx| {
            let went = give(host, player, to, item)?;
            if from.extract(host, tx, index, &resource, went) == went { Ok(went) } else { Err(String::from("The container didn't give its items")) }
        })?;
    }
    Ok(moved)
}

pub fn from_player(host: &mut dyn ServerHost, player: PlayerRef, to: &Container, filter: &Filter) -> Result<u32, String> {
    let from = asked(filter.from)?;
    let mut moved = 0;
    for (slot, item) in player.inventory_slots(host).ok_or("Player not found")? {
        // What a player wears or has in the off hand is only taken when it's asked for.
        let reached = from.map_or(slot < 36, |n| n == slot);
        if moved >= filter.count || !reached || !takes(host, filter, &item) {
            continue;
        }
        let resource = ItemResource::of(&item);
        let want = (filter.count - moved).min(item.count());
        moved += run_transaction(host, |host, tx| {
            let went = match filter.to {
                Some(index) => usize::try_from(index).ok().filter(|i| *i < to.size(host)).map_or(0, |i| to.insert(host, tx, i, &resource, want)),
                None => to.insert_any(host, tx, &resource, want),
            };
            if went > 0 {
                player.set_inventory_slot(host, slot, item.clone().shrink(went)).map_err(|e| format!("{e:?}"))?;
            }
            Ok::<_, String>(went)
        })?;
    }
    Ok(moved)
}
