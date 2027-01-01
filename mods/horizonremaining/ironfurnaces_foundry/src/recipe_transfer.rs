// SPDX-License-Identifier: Apache-2.0
//! Server-authoritative JEI transfer. Only input moves, and only from the player's inventory.
use crate::{
    config,
    energy_rules::MachineMode,
    inventory::{self, MachineItems},
    rules::{RecipeMode, Tier},
    state::{mode, recipe_mode, same},
};
use mod_api::{
    BlockSide, HostTransaction, ItemPlace, ItemResource, ItemStack, MenuTransferEvent,
    ModBlockEntityView, RecipeTransferResult, RecipeTransferResult::*, ResourceHandler, ServerHost,
};

pub fn transfer(host: &mut dyn ServerHost, e: &MenuTransferEvent<'_>) -> RecipeTransferResult {
    let Some((level, pos)) = host.level(host.dimension()).zip(e.pos) else {
        return NotIntoMenu;
    };
    let at = BlockSide {
        level,
        pos,
        side: None,
    };
    let Some((_, mut saved)) = inventory::snapshot(host, at) else {
        return NotIntoMenu;
    };
    let machine = ModBlockEntityView::new(&mut saved);
    let Some(tier) = Tier::from_block(machine.id()) else {
        return NotIntoMenu;
    };
    let slots: Vec<_> = match mode(host, &machine) {
        MachineMode::Furnace => vec![0],
        MachineMode::Factory => config::active_factory_lanes(tier).map(|i| i + 7).collect(),
        MachineMode::Generator => return NotIntoMenu,
    };
    let cooking = recipe_mode(host, &machine);
    let Some(recipe_id) = recipe_id(e.recipe, cooking) else {
        return NotIntoMenu;
    };
    let recipes = host.recipes_of_type(cooking.recipe_type());
    if !recipes
        .iter()
        .any(|r| r.id == recipe_id && r.ingredients.len() == 1 && r.results.len() == 1)
    {
        return NotIntoMenu;
    }
    let matches = |host: &dyn mod_api::Host, stack: &ItemStack| {
        recipes
            .iter()
            .find(|r| {
                r.ingredients.len() == 1
                    && r.results.len() == 1
                    && r.ingredients[0].test(host, stack)
            })
            .is_some_and(|r| r.id == recipe_id)
    };
    let inventory: Vec<_> = (0..36)
        .filter_map(|slot| {
            let place = ItemPlace::PlayerSlot {
                player: e.player,
                slot,
            };
            place
                .stack(host)
                .filter(|s| matches(host, s))
                .map(|s| (place, s))
        })
        .collect();

    // Prefer an already compatible lane. An occupied incompatible lane is never cleared.
    let mut room_for_recipe = false;
    let mut already_present = false;
    for slot in slots
        .iter()
        .filter(|&&i| machine.items[i].is_some())
        .chain(slots.iter().filter(|&&i| machine.items[i].is_none()))
        .copied()
    {
        let current = machine.items[slot].as_ref();
        if current.is_some_and(|s| !matches(host, s)) {
            continue;
        }
        room_for_recipe = true;
        already_present |= current.is_some();
        if !e.max && already_present {
            return Moves;
        }
        let seed = current.or_else(|| inventory.first().map(|(_, s)| s));
        let Some(seed) = seed else { continue };
        let plan = transfer_plan(host, slot, seed, current, &inventory, e.max);
        if plan.is_empty() {
            continue;
        }
        if e.dry_run {
            return Moves;
        }
        let target = MachineItems(at);
        let resource = ItemResource::of(seed);
        return commit_transfer(host, &resource, plan, |host, tx, total| {
            target.insert(host, tx, slot, &resource, total)
        });
    }
    if already_present {
        Moves
    } else if room_for_recipe {
        Missing
    } else {
        NoRoom
    }
}

// A stale source or a partial destination write must abort the whole transfer,
// including any earlier source extractions and any partial destination insertion.
fn commit_transfer(
    host: &mut dyn ServerHost,
    resource: &ItemResource,
    plan: Vec<(&ItemPlace, u32)>,
    insert: impl FnOnce(&mut dyn ServerHost, &mod_api::Transaction, u32) -> u32,
) -> RecipeTransferResult {
    host.transaction(|host, tx| {
        let mut total = 0u32;
        for (place, n) in plan {
            if place.extract(host, tx, resource, n) != n {
                return Err(());
            }
            total = total.checked_add(n).ok_or(())?;
        }
        if insert(host, tx, total) != total {
            return Err(());
        }
        Ok(())
    })
    .map_or(NoRoom, |_| Moves)
}

// Shared by the dry-run and committed paths: never mix component variants,
// overfill a destination, or schedule zero-item extractions.
fn transfer_plan<'a, P>(
    host: &dyn mod_api::Host,
    slot: usize,
    seed: &ItemStack,
    current: Option<&ItemStack>,
    inventory: &'a [(P, ItemStack)],
    max: bool,
) -> Vec<(&'a P, u32)> {
    let room = inventory::limit(host, slot, seed)
        .saturating_sub(current.map_or(0, ItemStack::count));
    let mut left = if max { room } else { room.min(1) };
    let mut plan = Vec::new();
    for (place, stack) in inventory {
        if left != 0 && same(seed, stack) {
            let n = left.min(stack.count());
            if n != 0 {
                left -= n;
                plan.push((place, n));
            }
        }
    }
    plan
}

// JEI gives each category its own index key even when it shares a vanilla
// recipe. Do not let a foreign category or the wrong augment reuse that key.
fn recipe_id(request: &str, mode: RecipeMode) -> Option<&str> {
    let Some((category, id)) = request.split_once('#') else {
        return Some(request);
    };
    let expected = match mode {
        RecipeMode::Smelting => "ironfurnaces:smelting",
        RecipeMode::Blasting => "ironfurnaces:blasting",
        RecipeMode::Smoking => "ironfurnaces:smoking",
    };
    (category == expected && !id.is_empty() && !id.contains('#')).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_real_jei_machine_keys_only_for_the_installed_augment() {
        let id = "minecraft:iron_ingot_from_blasting_iron_ore";
        assert_eq!(recipe_id(id, RecipeMode::Blasting), Some(id));
        let from_jei = format!("ironfurnaces:blasting#{id}");
        assert_eq!(recipe_id(&from_jei, RecipeMode::Blasting), Some(id));
        assert_eq!(recipe_id(&from_jei, RecipeMode::Smelting), None);
        assert_eq!(
            recipe_id("other:oven#minecraft:iron_ingot", RecipeMode::Smelting),
            None
        );
        assert_eq!(
            recipe_id("ironfurnaces:smelting#", RecipeMode::Smelting),
            None
        );
    }

    #[test]
    fn ingredient_transfer_plan_respects_components_and_partial_slot_capacity() {
        use crate::state::stack;
        use mod_api::{Compound, Identifier, Tag, testing::FakeHost};
        let mut host = FakeHost::new();
        host.registries
            .resolve_items(["minecraft:iron_ore", "minecraft:bucket"]
                .map(|id| Identifier::parse(id).unwrap()))
            .unwrap();
        let make = |count, limit| {
            let mut s = stack(&host, "minecraft:iron_ore", count).unwrap();
            let mut patch = Compound::new();
            patch.insert("minecraft:max_stack_size".into(), Tag::Int(limit));
            s.set_components(patch).unwrap();
            s
        };
        let seed = make(1, 16);
        let sources = [(0, make(8, 32)), (1, make(2, 16)), (2, make(12, 16))];
        assert_eq!(transfer_plan(&host, 0, &seed, None, &sources, false), vec![(&1, 1)]);
        assert_eq!(transfer_plan(&host, 0, &seed, None, &sources, true), vec![(&1, 2), (&2, 12)]);
        let partial = make(13, 16);
        assert_eq!(transfer_plan(&host, 0, &partial, Some(&partial), &sources, true),
            vec![(&1, 2), (&2, 1)]);
        let full = make(16, 16);
        assert!(transfer_plan(&host, 0, &full, Some(&full), &sources, true).is_empty());
        assert!(transfer_plan(&host, 0, &seed, None, &sources[..1], true).is_empty());

        // A slot-specific cap can be stricter than the registry stack limit.
        let bucket = stack(&host, "minecraft:bucket", 1).unwrap();
        let buckets = [(3, stack(&host, "minecraft:bucket", 8).unwrap())];
        assert_eq!(transfer_plan(&host, 0, &bucket, None, &buckets, true), vec![(&3, 1)]);
        assert!(transfer_plan(&host, 0, &bucket, Some(&bucket), &buckets, true).is_empty());
    }

    #[test]
    fn committed_transfer_rolls_back_stale_sources_and_partial_destination() {
        use crate::state::stack;
        use mod_api::{Compound, Identifier, Tag, ITEMS, testing::FakeHost};

        let mut host = FakeHost::new();
        host.registries
            .resolve_items([Identifier::parse("minecraft:iron_ore").unwrap()])
            .unwrap();
        let make = |count| {
            let mut s = stack(&host, "minecraft:iron_ore", count).unwrap();
            let mut patch = Compound::new();
            patch.insert("minecraft:max_stack_size".into(), Tag::Int(16));
            s.set_components(patch).unwrap();
            s
        };
        let (first, second, occupied) = (make(2), make(3), make(15));
        let resource = ItemResource::of(&first);
        let player = host.join(1, 1);
        player.slots.insert(0, first);
        player.slots.insert(1, second);
        let pos = [0, 64, 0];
        let level = host.level.level();
        host.level.block_entity(pos).with_items(1);
        host.level.block_entity(pos).items.as_mut().unwrap().slots[0] = Some(occupied);
        let source_a = ItemPlace::PlayerSlot { player: 1, slot: 0 };
        let source_b = ItemPlace::PlayerSlot { player: 1, slot: 1 };
        let run = |host: &mut FakeHost, plan| {
            let server: &mut dyn ServerHost = host;
            let target = level.capability(server, &ITEMS, pos, None).unwrap();
            commit_transfer(server, &resource, plan, |host, tx, total| {
                target.insert(host, tx, 0, &resource, total)
            })
        };
        let counts = |host: &mut FakeHost| {
            (
                source_a.stack(host).map_or(0, |s| s.count()),
                source_b.stack(host).map_or(0, |s| s.count()),
                host.level.block_entity_at(pos).unwrap().items.as_ref().unwrap()
                    .slots[0].as_ref().map_or(0, ItemStack::count),
            )
        };

        // First extraction succeeds, second can only supply three of four.
        assert!(matches!(run(&mut host, vec![(&source_a, 2), (&source_b, 4)]), NoRoom));
        assert_eq!(counts(&mut host), (2, 3, 15));

        // Both sources succeed, but the destination accepts only one of five.
        assert!(matches!(run(&mut host, vec![(&source_a, 2), (&source_b, 3)]), NoRoom));
        assert_eq!(counts(&mut host), (2, 3, 15));

        // The same plan succeeds after capacity is restored, exactly once.
        host.level.block_entity(pos).items.as_mut().unwrap().slots[0] = None;
        assert!(matches!(run(&mut host, vec![(&source_a, 2), (&source_b, 3)]), Moves));
        assert_eq!(counts(&mut host), (0, 0, 5));
        let saved = host.level.block_entity_at(pos).unwrap().items.as_ref().unwrap();
        assert!(resource.matches(saved.slots[0].as_ref().unwrap()));
        assert!(matches!(run(&mut host, vec![(&source_a, 2), (&source_b, 3)]), NoRoom));
        assert_eq!(counts(&mut host), (0, 0, 5));
    }
}
