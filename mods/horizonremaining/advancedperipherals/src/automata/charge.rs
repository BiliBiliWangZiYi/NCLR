//! Fuel from an item with energy.

use mod_api::{ITEM_ENERGY, ItemPlace, ServerHost, run_transaction};
use mainframe::computers::addon::{Site, from_stack, to_stack};

use super::hand::{NAME, PLAYER};
use crate::shared::scan::ENERGY_PER_FUEL;

/// Turn the selected item's energy into fuel, up to `most` points. How many.
pub fn charge(host: &mut dyn ServerHost, site: &mut Site<'_>, most: u32) -> Result<u32, String> {
    let level = site.level;
    let turtle = site.turtle.as_deref_mut().ok_or("Not a turtle")?;
    let slot = turtle.selected;
    let item = turtle.slots[slot].as_ref().and_then(|s| from_stack(host, s)).ok_or("The selected slot is empty")?;
    let room = turtle.fuel_limit.saturating_sub(turtle.fuel).min(most);
    // An item gives its energy only from a place in the game: the hand of a player who isn't there.
    let player = host.fake_player(level, PLAYER, NAME).ok_or("Nobody to do it")?;
    player.set_inventory_slot(host, 0, Some(item)).map_err(|e| format!("{e:?}"))?;
    let place = ItemPlace::PlayerSlot { player: PLAYER, slot: 0 };
    let points = match place.capability(host, &ITEM_ENERGY) {
        Some(energy) => run_transaction(host, |host, tx| {
            let points = (energy.amount(host) / ENERGY_PER_FUEL).min(room);
            let came = energy.extract(host, tx, points * ENERGY_PER_FUEL);
            if came == points * ENERGY_PER_FUEL { Ok(points) } else { Err(String::from("The item gives its energy too slowly")) }
        }),
        None => Err("The item has no energy".into()),
    };
    let left = place.stack(host);
    let _ = player.set_inventory_slot(host, 0, None);
    let points = points?;
    if points > 0 {
        turtle.slots[slot] = left.and_then(|s| to_stack(host, &s));
        turtle.fuel += points;
    }
    Ok(points)
}
