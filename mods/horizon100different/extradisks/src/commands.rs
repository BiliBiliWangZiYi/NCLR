//! `/extradisks …`: the block's admin interface and the held disk's whole one.
//!
//! Upstream both are GUI wizards. The block commands move items without going
//! through the inventory, which is how the exact 1,048,576 capacity is proved;
//! the disk commands work on the held disk, which is the only way a disk's
//! storage leaves or enters it in this port (there is no Disk Drive).
//!
//! The arguments are the game's own parsers: `block_pos` resolves `~` and `^`,
//! and `item` arrives as a stack *with its components*, so a named resource can
//! be deposited and withdrawn by command as well as by right-click.

use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, FLUIDS, FluidResource, FluidStack, Hand,
    Host, HostTransaction, ITEM_FLUIDS, ItemPlace, ItemStack, LevelRef, PlayerRef, ServerHost,
    Text,
};

use crate::disk;
use crate::fluid_block;
use crate::fluid_disk;
use crate::format::grouped;
use crate::runtime::Resource;
use crate::storage_block;

/// The commands the mod adds, as one usage each.
pub fn register(commands: &mut Vec<Command>) {
    commands.push(Command::new("extradisks info <pos:block_pos>"));
    commands.push(Command::new(
        "extradisks insert <pos:block_pos> <item:item> <count:integer>",
    ));
    commands.push(Command::new(
        "extradisks extract <pos:block_pos> <item:item> <count:integer>",
    ));
    commands.push(Command::new("extradisks disk info"));
    commands.push(Command::new(
        "extradisks disk insert <item:item> <count:integer>",
    ));
    commands.push(Command::new(
        "extradisks disk extract <item:item> <count:integer>",
    ));
    commands.push(Command::new("extradisks fluid info <pos:block_pos>"));
    commands.push(Command::new(
        "extradisks fluid insert <pos:block_pos> <fluid:resource:minecraft:fluid> <count:integer>",
    ));
    commands.push(Command::new(
        "extradisks fluid extract <pos:block_pos> <fluid:resource:minecraft:fluid> <count:integer>",
    ));
    commands.push(Command::new("extradisks fluid disk info"));
    commands.push(Command::new(
        "extradisks fluid disk insert <fluid:resource:minecraft:fluid> <count:integer>",
    ));
    commands.push(Command::new(
        "extradisks fluid disk extract <fluid:resource:minecraft:fluid> <count:integer>",
    ));
}

/// Run one of the mod's parsed commands; answers whether it was ours.
pub fn run(host: &mut dyn ServerHost, command: &CommandInvocation) -> bool {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["extradisks", "info"] => info(host, command),
        ["extradisks", "insert"] => insert(host, command),
        ["extradisks", "extract"] => extract(host, command),
        ["extradisks", "disk", rest @ ..] => disk_command(host, command, rest),
        ["extradisks", "fluid", rest @ ..] => fluid_command(host, command, rest),
        _ => return false,
    }
    true
}

fn say(host: &mut dyn ServerHost, line: String) {
    let _ = host.commands().feedback(Text::literal(line));
}

fn usage(host: &mut dyn ServerHost, usage: &str) {
    say(host, format!("Usage: /{usage}"));
}

/// The execution level of a command, after `execute in`.
fn level_of(host: &dyn Host, command: &CommandInvocation) -> Option<LevelRef> {
    let id = command.dimension.id(host)?;
    host.level(&id)
}

/// The player a command acts for: told by the game as the hook's acting player.
fn acting(host: &mut dyn ServerHost) -> Option<PlayerRef> {
    host.players().acting_player()
}

fn block_pos(command: &CommandInvocation) -> Option<[i32; 3]> {
    match command.argument("pos")? {
        CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

fn item(command: &CommandInvocation) -> Option<ItemStack> {
    match command.argument("item")? {
        CommandArgumentValue::Item(stack) => Some(stack.clone()),
        _ => None,
    }
}

fn count(command: &CommandInvocation) -> Option<u64> {
    match command.argument("count")? {
        CommandArgumentValue::Integer(count) => u64::try_from(*count).ok(),
        _ => None,
    }
}

/// `extradisks info <pos>`: what the block at `pos` holds.
fn info(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(level)) = (block_pos(command), level_of(host, command)) else {
        return usage(host, "extradisks info <x> <y> <z>");
    };
    let Some(rung) = storage_block::rung_at(host, level, pos) else {
        return say(host, "No Extra Disks storage block there.".to_owned());
    };
    let storage = storage_block::read(host, level, pos, rung);
    say(host, disk::block_line(rung, pos, &storage));
}

/// `extradisks insert <pos> <item> <count>`: what fits of `count` goes in.
fn insert(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(level), Some(stack), Some(count)) = (
        block_pos(command),
        level_of(host, command),
        item(command),
        count(command),
    ) else {
        return usage(host, "extradisks insert <x> <y> <z> <item> <count>");
    };
    let Some(rung) = storage_block::rung_at(host, level, pos) else {
        return say(host, "No Extra Disks storage block there.".to_owned());
    };
    let resource = storage_block::resource_of(host, &stack);
    let mut storage = storage_block::read(host, level, pos, rung);
    let took = storage.insert(resource, count);
    storage_block::write(host, level, pos, &storage);
    let name = stack.item().id(host);
    let line = if took == 0 {
        format!("Refused: {name} does not fit (the storage takes no more).")
    } else {
        format!(
            "Inserted {} x {name} (refused {}).",
            grouped(took),
            grouped(count - took)
        )
    };
    say(
        host,
        format!("{line}{}", storage_block::free_note(&storage)),
    );
}

/// `extradisks extract <pos> <item> <count>`: up to `count` goes to the player.
fn extract(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(level), Some(stack), Some(count)) = (
        block_pos(command),
        level_of(host, command),
        item(command),
        count(command),
    ) else {
        return usage(host, "extradisks extract <x> <y> <z> <item> <count>");
    };
    let Some(rung) = storage_block::rung_at(host, level, pos) else {
        return say(host, "No Extra Disks storage block there.".to_owned());
    };
    let Some(player) = acting(host) else {
        return say(
            host,
            "Only a player can take items out of a storage block.".to_owned(),
        );
    };
    let resource = storage_block::resource_of(host, &stack);
    let mut storage = storage_block::read(host, level, pos, rung);
    let took = storage.extract(&resource, count);
    let given = storage_block::give(host, player, &resource, took);
    if given < took {
        // What could not be handed over stays in the storage.
        storage.insert(resource.clone(), took - given);
    }
    storage_block::write(host, level, pos, &storage);
    let name = stack.item().id(host);
    say(
        host,
        format!(
            "Extracted {} x {name} (the storage had {}, {} stayed).{}",
            grouped(given),
            grouped(took),
            grouped(took - given),
            storage_block::free_note(&storage)
        ),
    );
}

/// The held stack and the slot it is in.
fn held(host: &dyn Host, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let slot = u32::try_from(player.selected_slot(host)?).ok()?;
    player
        .inventory_slots(host)?
        .into_iter()
        .find(|(index, _)| *index == slot)
}

/// `/extradisks disk …`: the held storage disk.
fn disk_command(host: &mut dyn ServerHost, command: &CommandInvocation, words: &[&str]) {
    let Some(player) = acting(host) else {
        return say(host, "Hold an Extra Disks storage disk first.".to_owned());
    };
    let Some((slot, held)) = held(host, player) else {
        return say(host, "Hold an Extra Disks storage disk first.".to_owned());
    };
    let Some(rung) = disk::rung_of(host, &held) else {
        let name = held.item().id(host);
        return say(
            host,
            format!("Hold an Extra Disks storage disk first (this is {name})."),
        );
    };
    match words {
        ["info"] => say(host, disk::describe(rung, &disk::read(&held, rung))),
        ["insert"] => {
            let (Some(stack), Some(count)) = (item(command), count(command)) else {
                return usage(host, "extradisks disk insert <item> <count>");
            };
            let resource = storage_block::resource_of(host, &stack);
            let mut storage = disk::read(&held, rung);
            let took = storage.insert(resource, count);
            let mut updated = held.clone();
            disk::write(&mut updated, &storage);
            let _ = player.set_inventory_slot(host, slot, Some(updated));
            let name = stack.item().id(host);
            if took == 0 {
                say(
                    host,
                    format!("Refused: {name} does not fit (the disk takes no more)."),
                );
            } else {
                say(
                    host,
                    format!(
                        "Inserted {} x {name} (refused {}). {}",
                        grouped(took),
                        grouped(count - took),
                        disk::describe(rung, &storage)
                    ),
                );
            }
        }
        ["extract"] => {
            let (Some(stack), Some(count)) = (item(command), count(command)) else {
                return usage(host, "extradisks disk extract <item> <count>");
            };
            let resource = storage_block::resource_of(host, &stack);
            let mut storage = disk::read(&held, rung);
            let took = storage.extract(&resource, count);
            let given = storage_block::give(host, player, &resource, took);
            if given < took {
                // What could not be handed over stays on the disk.
                storage.insert(resource.clone(), took - given);
            }
            let mut updated = held.clone();
            disk::write(&mut updated, &storage);
            let shown = disk::read(&updated, rung);
            let _ = player.set_inventory_slot(host, slot, Some(updated));
            let name = stack.item().id(host);
            let line = if given < took {
                format!(
                    "Extracted {given} x {name}; the inventory held no more ({} stayed on the disk).",
                    grouped(took - given)
                )
            } else {
                format!(
                    "Extracted {} x {name}. {}",
                    grouped(given),
                    disk::describe(rung, &shown)
                )
            };
            say(host, line);
        }
        _ => say(
            host,
            "Usage: /extradisks disk info|insert <item> <count>|extract <item> <count>".to_owned(),
        ),
    }
}

/// A `fluid` registry argument as the id and the resource it names.
fn fluid(command: &CommandInvocation, host: &dyn Host) -> Option<(String, FluidResource)> {
    let CommandArgumentValue::Id(id) = command.argument("fluid")? else {
        return None;
    };
    let id = format!("{}:{}", id.namespace(), id.path());
    let key = host.fluid_key(&id)?;
    Some((id, FluidResource::of(&FluidStack::new(key, 1))))
}

/// The `count` argument as an amount of millibuckets.
fn fluid_count(command: &CommandInvocation) -> Option<u32> {
    match command.argument("count")? {
        CommandArgumentValue::Integer(count) => u32::try_from(*count).ok(),
        _ => None,
    }
}

/// The first empty bucket in the player's inventory (the hotbar and the main
/// inventory, the slots `ItemPlace::PlayerSlot` numbers the same way), as the
/// place it lives in.
fn free_bucket(host: &mut dyn ServerHost, player: PlayerRef) -> Option<ItemPlace> {
    let slots = player.inventory_slots(&*host)?;
    let (slot, _) = slots
        .into_iter()
        .find(|(slot, stack)| *slot < 36 && stack.item().id(&*host) == "minecraft:bucket")?;
    Some(ItemPlace::PlayerSlot {
        player: player.uuid(),
        slot: i32::try_from(slot).ok()?,
    })
}

/// `/extradisks fluid …`: the 16384b fluid storage block, its disk, and the
/// bucket route both share.
fn fluid_command(host: &mut dyn ServerHost, command: &CommandInvocation, words: &[&str]) {
    match words {
        ["info"] => {
            let (Some(pos), Some(level)) = (block_pos(command), level_of(host, command)) else {
                return usage(host, "extradisks fluid info <x> <y> <z>");
            };
            let Some(rung) = fluid_block::rung_at(host, level, pos) else {
                return say(host, "No Extra Disks fluid storage block there.".to_owned());
            };
            let line =
                fluid_block::block_line(rung, pos, &fluid_block::read(host, level, pos, rung));
            say(host, line);
        }
        ["insert"] => {
            let (Some(pos), Some(level), Some((name, resource)), Some(count)) = (
                block_pos(command),
                level_of(host, command),
                fluid(command, host),
                fluid_count(command),
            ) else {
                return usage(host, "extradisks fluid insert <x> <y> <z> <fluid> <count>");
            };
            let Some(handler) = level.capability(host, &FLUIDS, pos, None) else {
                return say(host, "No Extra Disks fluid storage block there.".to_owned());
            };
            let took = host
                .transaction(|host, tx| {
                    Ok::<u32, ()>(handler.insert_any(host, tx, &resource, count))
                })
                .unwrap_or(0);
            let line = if took == 0 {
                format!("Refused: {name} does not fit (the storage takes no more).")
            } else {
                format!(
                    "Inserted {} x {name} (refused {}).",
                    grouped(u64::from(took)),
                    grouped(u64::from(count - took))
                )
            };
            let free = fluid_block::rung_at(host, level, pos)
                .map(|rung| fluid_block::free_note(&fluid_block::read(host, level, pos, rung)))
                .unwrap_or_default();
            say(host, format!("{line}{free}"));
        }
        ["extract"] => {
            let (Some(pos), Some(level), Some((name, resource)), Some(count)) = (
                block_pos(command),
                level_of(host, command),
                fluid(command, host),
                fluid_count(command),
            ) else {
                return usage(host, "extradisks fluid extract <x> <y> <z> <fluid> <count>");
            };
            let Some(player) = acting(host) else {
                return say(
                    host,
                    "Only a player can take fluid out of a storage block.".to_owned(),
                );
            };
            let Some(rung) = fluid_block::rung_at(host, level, pos) else {
                return say(host, "No Extra Disks fluid storage block there.".to_owned());
            };
            let Some(place) = free_bucket(host, player) else {
                return say(
                    host,
                    "Hold an empty bucket somewhere in your inventory to take fluid out."
                        .to_owned(),
                );
            };
            let Some(container) = place.capability(host, &ITEM_FLUIDS) else {
                return say(host, "That container takes no fluid.".to_owned());
            };
            let had =
                fluid_block::read(host, level, pos, rung).amount(&Resource::new(name.clone()));
            let gave = host
                .transaction(|host, tx| {
                    let mut storage = fluid_block::read(&*host, level, pos, rung);
                    let want = count.min(u32::try_from(had).unwrap_or(u32::MAX));
                    let gave = container.insert_any(host, tx, &resource, want);
                    if gave > 0 {
                        storage.extract(&Resource::new(name.clone()), u64::from(gave));
                        fluid_block::write(host, level, pos, &storage);
                    }
                    Ok::<u32, ()>(gave)
                })
                .unwrap_or(0);
            let free = fluid_block::free_note(&fluid_block::read(host, level, pos, rung));
            say(host, extract_line(&name, gave, had, &free));
        }
        ["disk", rest @ ..] => fluid_disk_command(host, command, rest),
        _ => say(
            host,
            "Usage: /extradisks fluid info|insert|extract <x> <y> <z> <fluid> <count>|disk …"
                .to_owned(),
        ),
    }
}

/// What an extract command says: what left, what stayed, and where it went.
fn extract_line(name: &str, gave: u32, had: u64, free: &str) -> String {
    if gave == 0 {
        format!(
            "Refused: nothing took {name} (the storage had {}).{free}",
            grouped(had)
        )
    } else {
        format!(
            "Extracted {} x {name} into your bucket (the storage had {}, {} stayed).{free}",
            grouped(u64::from(gave)),
            grouped(had),
            grouped(had.saturating_sub(u64::from(gave)))
        )
    }
}

/// `/extradisks fluid disk …`: the held fluid storage disk.
fn fluid_disk_command(host: &mut dyn ServerHost, command: &CommandInvocation, words: &[&str]) {
    let Some(player) = acting(host) else {
        return say(
            host,
            "Hold an Extra Disks fluid storage disk first.".to_owned(),
        );
    };
    let Some((_, held_stack)) = held(host, player) else {
        return say(
            host,
            "Hold an Extra Disks fluid storage disk first.".to_owned(),
        );
    };
    let Some(rung) = fluid_disk::rung_of(host, &held_stack) else {
        let name = held_stack.item().id(host);
        return say(
            host,
            format!("Hold an Extra Disks fluid storage disk first (this is {name})."),
        );
    };
    let place = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    match words {
        ["info"] => say(
            host,
            fluid_disk::describe(rung, &fluid_disk::read(&held_stack, rung)),
        ),
        ["insert"] => {
            let (Some((name, resource)), Some(count)) =
                (fluid(command, host), fluid_count(command))
            else {
                return usage(host, "extradisks fluid disk insert <fluid> <count>");
            };
            let Some(handler) = place.capability(host, &ITEM_FLUIDS) else {
                return say(
                    host,
                    "Hold an Extra Disks fluid storage disk first.".to_owned(),
                );
            };
            let took = host
                .transaction(|host, tx| {
                    Ok::<u32, ()>(handler.insert_any(host, tx, &resource, count))
                })
                .unwrap_or(0);
            let line = if took == 0 {
                format!("Refused: {name} does not fit (the disk takes no more).")
            } else {
                format!(
                    "Inserted {} x {name} (refused {}).",
                    grouped(u64::from(took)),
                    grouped(u64::from(count - took))
                )
            };
            let shown = held(host, player).map(|(_, stack)| fluid_disk::read(&stack, rung));
            match shown {
                Some(storage) => say(
                    host,
                    format!("{line} {}", fluid_disk::describe(rung, &storage)),
                ),
                None => say(host, line),
            }
        }
        ["extract"] => {
            let (Some((name, resource)), Some(count)) =
                (fluid(command, host), fluid_count(command))
            else {
                return usage(host, "extradisks fluid disk extract <fluid> <count>");
            };
            let Some(bucket_place) = free_bucket(host, player) else {
                return say(
                    host,
                    "Hold an empty bucket somewhere in your inventory to take fluid out."
                        .to_owned(),
                );
            };
            let Some(container) = bucket_place.capability(host, &ITEM_FLUIDS) else {
                return say(host, "That container takes no fluid.".to_owned());
            };
            let had = fluid_disk::read(&held_stack, rung).amount(&Resource::new(name.clone()));
            let gave = host
                .transaction(|host, tx| {
                    let Some(stack) = place.stack(host) else {
                        return Ok::<u32, ()>(0);
                    };
                    let mut storage = fluid_disk::read(&stack, rung);
                    let want = count.min(u32::try_from(had).unwrap_or(u32::MAX));
                    let gave = container.insert_any(host, tx, &resource, want);
                    if gave > 0 {
                        storage.extract(&Resource::new(name.clone()), u64::from(gave));
                        let _ = place.edit(host, tx, |stack| fluid_disk::write(stack, &storage));
                    }
                    Ok::<u32, ()>(gave)
                })
                .unwrap_or(0);
            let shown = held(host, player)
                .map(|(_, stack)| fluid_disk::read(&stack, rung))
                .map(|storage| format!(" {}", fluid_disk::describe(rung, &storage)))
                .unwrap_or_default();
            say(
                host,
                format!("{}{shown}", extract_line(&name, gave, had, "")),
            );
        }
        _ => say(
            host,
            "Usage: /extradisks fluid disk info|insert <fluid> <count>|extract <fluid> <count>"
                .to_owned(),
        ),
    }
}
