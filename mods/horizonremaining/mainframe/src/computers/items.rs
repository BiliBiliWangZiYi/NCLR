// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Moving items between a turtle and a player, for add-ons.

use mod_api::{HostTransaction, ItemStack, PlayerRef, ServerHost, Tag};

use crate::computers::addon::Place;
use crate::computers::machine::turtle::{Holder, Stack, Turtle, Upgrade, transfer, upgrade};
use crate::computers::turtle_world::{from_stack, to_stack};

const GONE: &str = "It isn't there now";

/// See [`crate::computers::addon::move_item`].
pub fn move_item(host: &mut dyn ServerHost, turtle: u32, player: PlayerRef, from: Place, to: Place, one: bool, keep_modem: bool) -> Result<(), String> {
    let known = |p: Place| match p {
        Place::Slot(i) => i < 16,
        Place::Player(i) => i < 36,
        Place::Left | Place::Right | Place::Processor | Place::Anchor => true,
    };
    if from == to || !known(from) || !known(to) {
        return Err("It can't go there".into());
    }
    if player.is_spectator(host) != Some(false) {
        return Err("You can't move items now".into());
    }
    let (dimension, pos, body, carrying) = crate::computers::server::with(host, |s| s.turtle(turtle)).flatten().ok_or(GONE)?;
    let level = host.level(dimension).ok_or(GONE)?;
    let entity = host.block_entity(level, pos).ok_or(GONE)?;
    // Its slots are in its block between ticks; one that just moved still has them in its body.
    if !carrying {
        let id = entity.data(host).and_then(|d| d.get(&crate::computers::NBT_ID.into()).cloned());
        if id != Some(Tag::Int(turtle as i32)) {
            return Err(GONE.into());
        }
    }
    let mut now: Turtle = body.lock().unwrap().clone();

    let read = |host: &dyn ServerHost, place: Place| -> Result<(Option<Stack>, Option<ItemStack>), String> {
        let item = match place {
            Place::Left => return Ok((now.left.clone(), None)),
            Place::Right => return Ok((now.right.clone(), None)),
            Place::Processor => return Ok((now.processor.clone(), None)),
            Place::Anchor => return Ok((now.anchor.clone(), None)),
            Place::Slot(i) if carrying => return Ok((now.slots[i].clone(), None)),
            Place::Slot(i) => entity.item_slot(host, i as u32).map_err(|_| GONE)?,
            Place::Player(i) => player.inventory_slots(host).ok_or(GONE)?.into_iter().find(|(slot, _)| *slot == i).map(|(_, s)| s),
        };
        let stack = match &item {
            Some(item) => Some(to_stack(host, item).ok_or("That can't be moved")?),
            None => None,
        };
        Ok((stack, item))
    };
    let (mut a, item_a) = read(host, from)?;
    let (mut b, item_b) = read(host, to)?;
    let was = [a.clone(), b.clone()];
    let holder = |p: Place| match p {
        Place::Left | Place::Right => Holder::Side,
        Place::Processor => Holder::Processor,
        Place::Anchor => Holder::Anchor,
        Place::Slot(_) | Place::Player(_) => Holder::Slot,
    };
    transfer(&mut a, &mut b, [holder(from), holder(to)], one)?;

    // The game's own stack where there is one, so that it's the same item to the last detail.
    let make = |host: &dyn ServerHost, stack: &Option<Stack>| -> Result<Option<ItemStack>, String> {
        let Some(stack) = stack else { return Ok(None) };
        for (old, item) in [(&was[0], &item_a), (&was[1], &item_b)] {
            if let (Some(old), Some(item)) = (old, item)
                && old.same_item(stack)
            {
                let mut item = item.clone();
                item.set_count(stack.count).map_err(|_| "That can't be moved")?;
                return Ok(Some(item));
            }
        }
        Ok(Some(from_stack(host, stack).ok_or("That can't be moved")?))
    };
    let modem = |t: &Turtle| [&t.left, &t.right].into_iter().flatten().any(|s| upgrade(&s.item) == Some(Upgrade::Modem));
    let had = modem(&now);
    let mut writes = Vec::new();
    for (place, stack) in [(from, a), (to, b)] {
        match place {
            Place::Player(_) => writes.push((place, make(host, &stack)?)),
            Place::Slot(_) if !carrying => writes.push((place, make(host, &stack)?)),
            _ => {}
        }
        match place {
            Place::Slot(i) => now.slots[i] = stack,
            Place::Left => now.left = stack,
            Place::Right => now.right = stack,
            Place::Processor => now.processor = stack,
            Place::Anchor => now.anchor = stack,
            Place::Player(_) => {}
        }
    }
    if keep_modem && had && !modem(&now) {
        return Err("It needs its modem, or it's lost".into());
    }
    host.transaction(|host, tx| -> Result<(), String> {
        for (place, item) in writes {
            match place {
                Place::Player(i) => player.set_inventory_slot(host, i, item).map_err(|e| format!("It can't be moved: {e:?}"))?,
                Place::Slot(i) => {
                    if !entity.set_item_slot(host, tx, i as u32, item).map_err(|_| GONE)? {
                        return Err(GONE.into());
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    let _ = entity.set_changed(host);
    let after = {
        let mut body = body.lock().unwrap();
        (body.left, body.right, body.processor, body.anchor, body.slots) = (now.left, now.right, now.processor, now.anchor, now.slots);
        body.clone()
    };
    crate::computers::server::with(host, |s| s.keep_turtle(turtle, &after));
    Ok(())
}
