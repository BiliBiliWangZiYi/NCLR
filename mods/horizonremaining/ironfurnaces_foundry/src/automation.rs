// SPDX-License-Identifier: Apache-2.0
//! Optional processing-time API for native storage/crafting networks.
//! Items still move through Horizon's standard transactional ITEMS capability.
use crate::{
    config,
    energy_rules::MachineMode,
    inventory,
    rules::{self, Tier},
    state::{efficiency, encode_items, item, maximum, mode, number, recipe_mode, same, string},
};
use mod_api::{BlockSide, Host, ItemStack, LevelRef, ModBlockEntityView};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessingTime {
    pub ticks_per_batch: u32,
    pub inputs_per_lane_per_batch: u32,
    pub parallel_lanes: u32,
    /// Ideal unloaded-machine latency. Does not include existing unrelated
    /// work, fuel/power availability, or an output destination's backpressure.
    pub nominal_ticks: u64,
    /// Paid ticks already in the most advanced matching input lane, if any.
    pub progress_ticks: u32,
}

/// Estimates one processing pattern's timing from the live machine and its
/// current recipe table. The stack count is not the pattern size; pass that
/// separately in `count`. Return None for generators, heaters, unloaded
/// blocks, or inputs the installed augment cannot process.
pub fn processing_time(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    input: &ItemStack,
    count: u32,
) -> Option<ProcessingTime> {
    if count == 0 {
        return None;
    }
    let at = BlockSide {
        level,
        pos,
        side: None,
    };
    let (_, mut saved) = inventory::snapshot(host, at)?;
    let machine = ModBlockEntityView::new(&mut saved);
    let tier = Tier::from_block(machine.id())?;
    let machine_mode = mode(host, &machine);
    if machine_mode == MachineMode::Generator {
        return None;
    }
    let recipes = host.recipes_of_type(recipe_mode(host, &machine).recipe_type());
    let recipe = recipes.iter().find(|r| {
        r.ingredients.len() == 1 && r.results.len() == 1 && r.ingredients[0].test(host, input)
    })?;
    let result = &recipe.results[0];
    if result.count() == 0 {
        return None;
    }
    let batch = config::batch_limit(tier)
        .min(maximum(host, input))
        .min(maximum(host, result) / result.count());
    if batch == 0 {
        return None;
    }
    let ticks = config::cook_ticks(
        tier,
        recipe.cooking_time.unwrap_or(200),
        efficiency(host, &machine),
    );
    let (parallel_lanes, progress) = match machine_mode {
        MachineMode::Furnace => (
            1,
            ready_progress(host, &machine, 0, 2, "", "CookTime", input, &recipe.id, result, tier),
        ),
        MachineMode::Factory => {
            let lanes = config::active_factory_lanes(tier);
            let parallel = if number(&machine.nbt, "AutoSplit") != 0 {
                lanes.len() as u32
            } else {
                1
            };
            let progress = lanes
                .map(|i| {
                    ready_progress(
                        host,
                        &machine,
                        i + 7,
                        i + 13,
                        &format!("Lane{i}"),
                        &format!("LaneProgress{i}"),
                        input,
                        &recipe.id,
                        result,
                        tier,
                    )
                })
                .max()
                .unwrap_or(0);
            (parallel, progress)
        }
        MachineMode::Generator => return None,
    };
    Some(ProcessingTime {
        ticks_per_batch: ticks,
        inputs_per_lane_per_batch: batch,
        parallel_lanes,
        nominal_ticks: nominal_ticks(count, batch, parallel_lanes, ticks),
        progress_ticks: progress.min(ticks),
    })
}

// Cooking discards paid progress on a blocked output rather than pausing
// that batch. Do not advertise soon-to-be-invalid progress to a network
// between an external inventory change and the next machine tick.
fn ready_progress(
    host: &dyn Host,
    entity: &ModBlockEntityView<'_>,
    slot: usize,
    output: usize,
    prefix: &str,
    progress_key: &str,
    input: &ItemStack,
    recipe_id: &str,
    result: &ItemStack,
    tier: Tier,
) -> u32 {
    let Some(destination) = entity.items.get(output) else {
        return 0;
    };
    if destination.as_ref().is_some_and(|s| !same(s, result)) {
        return 0;
    }
    let available = rules::batch_count(
        config::batch_limit(tier),
        entity.items.get(slot).and_then(Option::as_ref).map_or(0, ItemStack::count),
        destination.as_ref().map_or(0, ItemStack::count),
        result.count(),
        maximum(host, result),
    );
    if available == 0 {
        return 0;
    }
    progress_for(host, entity, slot, prefix, progress_key, input, recipe_id)
}

fn progress_for(
    host: &dyn Host,
    entity: &ModBlockEntityView<'_>,
    slot: usize,
    prefix: &str,
    progress_key: &str,
    input: &ItemStack,
    recipe_id: &str,
) -> u32 {
    // The runtime resets paid work on the next tick if any installed augment
    // differs from its last-tick signature. A query between an inventory
    // change and that tick must not advertise progress that will be discarded.
    // As in runtime::tick, a legacy entity with no signature is not reset.
    if entity.nbt.contains_key(&"AugmentMachine".into())
        && ["AugmentRecipe", "AugmentEfficiency", "AugmentMachine"]
            .iter()
            .enumerate()
            .any(|(i, key)| string(&entity.nbt, key).unwrap_or_default() != item(host, entity, 3 + i))
    {
        return 0;
    }
    let Some(current) = entity.items.get(slot).and_then(Option::as_ref) else {
        return 0;
    };
    if !same(current, input)
        || string(&entity.nbt, &format!("{prefix}Recipe")).as_deref() != Some(recipe_id)
    {
        return 0;
    }
    // An external insert/replace may have changed the input since the last
    // machine tick. Match the same count-independent saved fingerprint that
    // cooking uses, without mutating the live machine or its snapshot.
    let mut normalized = current.clone();
    if normalized.set_count(1).is_err() {
        return 0;
    }
    let Some(expected) = encode_items(host, &[Some(normalized)]) else {
        return 0;
    };
    if entity.nbt.get(&(format!("{prefix}Input").as_str().into())) != Some(&expected) {
        return 0;
    }
    number(&entity.nbt, progress_key).max(0) as u32
}

fn nominal_ticks(count: u32, per_lane: u32, lanes: u32, ticks: u32) -> u64 {
    u64::from(count).div_ceil(u64::from(per_lane) * u64::from(lanes)) * u64::from(ticks)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nominal_time_rounds_up_parallel_batches_without_overflowing() {
        assert_eq!(nominal_ticks(1, 1, 1, 160), 160);
        assert_eq!(nominal_ticks(65, 64, 1, 20), 40);
        assert_eq!(nominal_ticks(13, 1, 6, 80), 240);
        assert_eq!(
            nominal_ticks(u32::MAX, 1, 1, u32::MAX),
            u64::from(u32::MAX).pow(2)
        );
    }

    #[test]
    fn processing_progress_matches_paid_input_fingerprint_not_only_recipe() {
        use crate::state::{fingerprint, initialize, put, stack};
        use mod_api::{Identifier, ModBlockEntity, testing::FakeHost};

        let mut host = FakeHost::new();
        host.registries.resolve_items([
            "minecraft:iron_ore",
            "minecraft:deepslate_iron_ore",
        ].map(|id| Identifier::parse(id).unwrap())).unwrap();
        let original = stack(&host, "minecraft:iron_ore", 1).unwrap();
        let other = stack(&host, "minecraft:deepslate_iron_ore", 1).unwrap();
        let mut saved = ModBlockEntity::new("ironfurnaces:iron_furnace".into(), Default::default());
        let mut e = ModBlockEntityView::new(&mut saved);
        initialize(&host, &mut e);
        // A modded recipe can accept both items. Replacing the input must
        // invalidate paid progress even though the recipe identifier is unchanged.
        let recipe = "test:shared_iron_recipe";
        for (slot, prefix, key) in [(0, "", "CookTime"), (9, "Lane2", "LaneProgress2")] {
            e.items[slot] = Some(original.clone());
            assert!(!fingerprint(&host, &mut e, slot, prefix, recipe));
            put(&mut e.nbt, key, 42);
            assert_eq!(progress_for(&host, &e, slot, prefix, key, &original, recipe), 42);
            let mut more = original.clone();
            more.set_count(8).unwrap();
            e.items[slot] = Some(more);
            assert_eq!(progress_for(&host, &e, slot, prefix, key, &original, recipe), 42);
            e.items[slot] = Some(other.clone());
            assert_eq!(progress_for(&host, &e, slot, prefix, key, &other, recipe), 0);
            assert_eq!(number(&e.nbt, key), 42, "query must not mutate paid state");
            assert!(!fingerprint(&host, &mut e, slot, prefix, recipe));
            put(&mut e.nbt, key, 0);
            assert_eq!(progress_for(&host, &e, slot, prefix, key, &other, recipe), 0);
        }
    }

    #[test]
    fn processing_progress_rejects_pending_augment_resets() {
        use crate::state::{fingerprint, initialize, put, stack};
        use mod_api::{Identifier, ModBlockEntity, Tag, testing::FakeHost};

        let mut host = FakeHost::new();
        host.registries.resolve_items([
            "minecraft:iron_ore",
            "ironfurnaces:augment_speed",
            "ironfurnaces:augment_blasting",
            "ironfurnaces:augment_factory",
        ].map(|id| Identifier::parse(id).unwrap())).unwrap();
        let original = stack(&host, "minecraft:iron_ore", 1).unwrap();
        let mut saved = ModBlockEntity::new("ironfurnaces:iron_furnace".into(), Default::default());
        let mut e = ModBlockEntityView::new(&mut saved);
        initialize(&host, &mut e);
        let recipe = "test:shared_iron_recipe";
        for (slot, prefix, key) in [(0, "", "CookTime"), (9, "Lane2", "LaneProgress2")] {
            e.items[slot] = Some(original.clone());
            fingerprint(&host, &mut e, slot, prefix, recipe);
            put(&mut e.nbt, key, 42);
        }
        // Match the signature written by the last runtime tick.
        for key in ["AugmentRecipe", "AugmentEfficiency", "AugmentMachine"] {
            e.nbt.insert(key.into(), Tag::String("".into()));
        }
        let progress = |e: &ModBlockEntityView<'_>| {
            (
                progress_for(&host, e, 0, "", "CookTime", &original, recipe),
                progress_for(&host, e, 9, "Lane2", "LaneProgress2", &original, recipe),
            )
        };
        assert_eq!(progress(&e), (42, 42));
        // Changing any augment before the next tick invalidates both
        // progress paths, even if the input and recipe ID still match.
        for (slot, id) in [
            (3, "ironfurnaces:augment_blasting"),
            (4, "ironfurnaces:augment_speed"),
            (5, "ironfurnaces:augment_factory"),
        ] {
            e.items[slot] = stack(&host, id, 1);
            assert_eq!(progress(&e), (0, 0), "{id}");
            assert_eq!(number(&e.nbt, "CookTime"), 42);
            assert_eq!(number(&e.nbt, "LaneProgress2"), 42);
            e.items[slot] = None;
            assert_eq!(progress(&e), (42, 42));
        }
    }

    #[test]
    fn processing_progress_rejects_blocked_output_before_next_tick() {
        use crate::state::{fingerprint, initialize, put, stack};
        use mod_api::{Identifier, ModBlockEntity, testing::FakeHost};

        let mut host = FakeHost::new();
        host.registries.resolve_items([
            "minecraft:iron_ore",
            "minecraft:iron_ingot",
            "minecraft:gold_ingot",
        ].map(|id| Identifier::parse(id).unwrap())).unwrap();
        let input = stack(&host, "minecraft:iron_ore", 4).unwrap();
        let result = stack(&host, "minecraft:iron_ingot", 2).unwrap();
        let mut saved = ModBlockEntity::new("ironfurnaces:iron_furnace".into(), Default::default());
        let mut e = ModBlockEntityView::new(&mut saved);
        initialize(&host, &mut e);
        let recipe = "test:double_iron";
        for (slot, output, prefix, key) in [
            (0, 2, "", "CookTime"),
            (9, 15, "Lane2", "LaneProgress2"),
        ] {
            e.items[slot] = Some(input.clone());
            fingerprint(&host, &mut e, slot, prefix, recipe);
            put(&mut e.nbt, key, 42);
            let query = |e: &ModBlockEntityView<'_>| ready_progress(
                &host, e, slot, output, prefix, key, &input, recipe, &result, Tier::Iron,
            );
            assert_eq!(query(&e), 42);
            e.items[output] = stack(&host, "minecraft:iron_ingot", 62);
            assert_eq!(query(&e), 42, "one complete result still fits");
            e.items[output] = stack(&host, "minecraft:iron_ingot", 63);
            assert_eq!(query(&e), 0, "partial result cannot fit");
            e.items[output] = stack(&host, "minecraft:iron_ingot", 64);
            assert_eq!(query(&e), 0, "full output");
            e.items[output] = stack(&host, "minecraft:gold_ingot", 1);
            assert_eq!(query(&e), 0, "incompatible output");
            assert_eq!(number(&e.nbt, key), 42, "query must not mutate saved work");
            e.items[output] = None;
            assert_eq!(query(&e), 42, "unblocked before tick retains progress");
        }
    }
}
