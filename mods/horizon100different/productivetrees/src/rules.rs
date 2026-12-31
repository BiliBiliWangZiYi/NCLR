//! Pure domain rules for Productive Trees (zero Horizon types; unit-tested in tests/logic).

pub use crate::catalog::{FruitSpec, PollinationSpec, SawmillSpec, TreeSpec, POLLINATION_RECIPES, SAWMILL_RECIPES, TREES};

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "productivetrees";

/// Custom item data component storing the source leaf block ID on `productivetrees:pollen`.
pub const POLLEN_BLOCK_COMPONENT: &str = "productivetrees:pollen_block";

/// Fruit growth constants matching `ProductiveFruitBlock` and `TreeObject.GrowthCondition.DEFAULT`.
pub const FRUIT_MAX_AGE: u8 = 7;
pub const FRUIT_MIN_LIGHT: i32 = 9;
pub const FRUIT_MAX_LIGHT: i32 = 15;

/// Machine tick & recipe timing constants matching bytecode.
pub const SAWMILL_TICK_RATE: u32 = 10;
pub const SAWMILL_RECIPE_TIME: u32 = 200;

pub const POLLEN_SIFTER_TICK_RATE: u32 = 10;
pub const POLLEN_SIFTER_RECIPE_TIME: u32 = 600;
/// Base chance (0..100) for the Pollen Sifter to produce pollen when a cycle finishes.
pub const POLLEN_SIFTER_CHANCE_PERCENT: u32 = 10;

pub const STRIPPER_TICK_RATE: u32 = 10;
pub const STRIPPER_UPGRADE_BATCH: u32 = 4;
pub const STRIPPER_UPGRADE2_BATCH: u32 = 8;

pub const WOOD_WORKER_TICK_RATE: u32 = 10;

/// Default `Config$Server.pollenChanceFromSieve` value (percentage).
pub const DEFAULT_POLLEN_SIEVE_CHANCE_PERCENT: u32 = 2;

/// Validate a namespaced or bare lowercase resource identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'))
}

/// Strip the `productivetrees:` namespace prefix when present.
pub fn strip_mod_ns(id: &str) -> &str {
    id.strip_prefix("productivetrees:").unwrap_or(id)
}

/// Find a tree specification by bare id (e.g. `"beech"`) or namespaced id (`"productivetrees:beech"`).
pub fn find_tree(id: &str) -> Option<&'static TreeSpec> {
    let bare = strip_mod_ns(id);
    TREES.binary_search_by_key(&bare, |t| t.id).ok().map(|i| &TREES[i])
}

/// Extract the tree species ID from a wood/leaf/sapling/fruit block ID if it belongs to this mod.
pub fn tree_by_block(block_id: &str) -> Option<&'static TreeSpec> {
    let path = block_id.strip_prefix("productivetrees:")?;
    for suffix in [
        "_stripped_wood",
        "_stripped_log",
        "_pressure_plate",
        "_fence_gate",
        "_trapdoor",
        "_sapling",
        "_planks",
        "_stairs",
        "_leaves",
        "_button",
        "_fruit",
        "_fence",
        "_slab",
        "_door",
        "_wood",
        "_log",
    ] {
        if let Some(stem) = path.strip_suffix(suffix)
            && let Some(spec) = find_tree(stem)
        {
            return Some(spec);
        }
    }
    None
}

/// Return the bark item dropped when stripping a given log block ID (vanilla or mod), if any.
pub fn strip_drop_for_log(block_id: &str) -> Option<&'static str> {
    let path = block_id.strip_prefix("productivetrees:")?;
    let stem = path.strip_suffix("_log").or_else(|| path.strip_suffix("_wood"))?;
    find_tree(stem)?.strip_drop
}

/// Return the stripped block ID corresponding to an unstripped log or wood block ID.
pub fn stripped_block_for(block_id: &str) -> Option<String> {
    if let Some(path) = block_id.strip_prefix("productivetrees:") {
        if let Some(stem) = path.strip_suffix("_log")
            && find_tree(stem).is_some()
        {
            return Some(format!("productivetrees:{stem}_stripped_log"));
        }
        if let Some(stem) = path.strip_suffix("_wood")
            && find_tree(stem).is_some()
        {
            return Some(format!("productivetrees:{stem}_stripped_wood"));
        }
        return None;
    }
    match block_id {
        "minecraft:oak_log" => Some("minecraft:stripped_oak_log".into()),
        "minecraft:spruce_log" => Some("minecraft:stripped_spruce_log".into()),
        "minecraft:birch_log" => Some("minecraft:stripped_birch_log".into()),
        "minecraft:jungle_log" => Some("minecraft:stripped_jungle_log".into()),
        "minecraft:acacia_log" => Some("minecraft:stripped_acacia_log".into()),
        "minecraft:dark_oak_log" => Some("minecraft:stripped_dark_oak_log".into()),
        "minecraft:mangrove_log" => Some("minecraft:stripped_mangrove_log".into()),
        "minecraft:cherry_log" => Some("minecraft:stripped_cherry_log".into()),
        "minecraft:pale_oak_log" => Some("minecraft:stripped_pale_oak_log".into()),
        "minecraft:crimson_stem" => Some("minecraft:stripped_crimson_stem".into()),
        "minecraft:warped_stem" => Some("minecraft:stripped_warped_stem".into()),
        "minecraft:bamboo_block" => Some("minecraft:stripped_bamboo_block".into()),
        _ => None,
    }
}

/// Check if an item ID looks like a leaf block eligible for pollination/sifting.
pub fn is_leaves_id(item_id: &str) -> bool {
    item_id.ends_with("_leaves")
}

/// Order-independent lookup across all 148 tree pollination recipes.
pub fn find_pollination(leaf_a: &str, leaf_b: &str) -> Option<&'static PollinationSpec> {
    POLLINATION_RECIPES.iter().find(|r| {
        (r.leaf_a.contains(&leaf_a) && r.leaf_b.contains(&leaf_b))
            || (r.leaf_a.contains(&leaf_b) && r.leaf_b.contains(&leaf_a))
    })
}

/// Lookup a sawmill recipe matching an input log/wood item ID (supports mod + vanilla log tags).
pub fn find_sawmill_for_item(item_id: &str) -> Option<&'static SawmillSpec> {
    let tag_guess = if let Some(path) = item_id.strip_prefix("productivetrees:") {
        let stem = path
            .strip_suffix("_stripped_wood")
            .or_else(|| path.strip_suffix("_stripped_log"))
            .or_else(|| path.strip_suffix("_wood"))
            .or_else(|| path.strip_suffix("_log"))?;
        format!("#productivetrees:{stem}_logs")
    } else if let Some(path) = item_id.strip_prefix("minecraft:") {
        let stem = path
            .strip_prefix("stripped_")
            .unwrap_or(path)
            .strip_suffix("_wood")
            .or_else(|| path.strip_prefix("stripped_").unwrap_or(path).strip_suffix("_log"))
            .or_else(|| path.strip_prefix("stripped_").unwrap_or(path).strip_suffix("_stem"))
            .or_else(|| path.strip_prefix("stripped_").unwrap_or(path).strip_suffix("_hyphae"))?;
        let plural = match stem {
            "crimson" | "warped" => "stems",
            _ => "logs",
        };
        format!("#minecraft:{stem}_{plural}")
    } else {
        return None;
    };
    SAWMILL_RECIPES.iter().find(|r| r.input == tag_guess || r.input == item_id)
}

/// Exact `ProductiveFruitBlock.randomTick` divisor formula: `(25.0 / growth_speed) as i32 + 1`.
pub fn fruit_growth_divisor(growth_speed: f32) -> i32 {
    if growth_speed <= 0.0 || !growth_speed.is_finite() {
        return i32::MAX;
    }
    ((25.0_f32 / growth_speed) as i32).saturating_add(1).max(1)
}

/// Whether a fruit block at `age` and `raw_light` is allowed to advance a stage.
pub fn can_fruit_grow(age: u8, raw_light: i32) -> bool {
    age < FRUIT_MAX_AGE && (FRUIT_MIN_LIGHT..=FRUIT_MAX_LIGHT).contains(&raw_light)
}

/// Whether a `ProductiveSaplingBlock` should mutate into its `mutation_target`.
/// Exact bytecode comparison: `chance >= rng_float`.
pub fn roll_mutation(tree: &TreeSpec, rng_0_to_1: f32) -> Option<&'static str> {
    let target = tree.mutation_target?;
    (tree.mutation_chance >= rng_0_to_1).then_some(target)
}

/// Speed multiplier shared by Sawmill and Pollen Sifter: `1 + upgrade_time + 2 * upgrade_time_2`.
pub fn machine_speed_multiplier(speed_upgrades: u32, speed2_upgrades: u32) -> u32 {
    1_u32
        .saturating_add(speed_upgrades)
        .saturating_add(speed2_upgrades.saturating_mul(2))
}

/// Batch size for Stripper: `max(1, 4 * speed_upgrades + 8 * speed2_upgrades)`.
pub fn stripper_batch_size(speed_upgrades: u32, speed2_upgrades: u32) -> u32 {
    speed_upgrades
        .saturating_mul(STRIPPER_UPGRADE_BATCH)
        .saturating_add(speed2_upgrades.saturating_mul(STRIPPER_UPGRADE2_BATCH))
        .max(1)
}

/// Resolve the result item of pollinating `leaf_a` with `leaf_b`.
/// If a matching recipe exists, returns its sapling result and chance.
/// Otherwise falls back 50/50 to either parent leaf block (matching `PollenItem.useOn`).
pub fn resolve_pollination(leaf_a: &str, leaf_b: &str, pick_a_on_fallback: bool) -> (String, u8, f32, bool) {
    if let Some(recipe) = find_pollination(leaf_a, leaf_b) {
        return (recipe.result.to_string(), recipe.count, recipe.chance, true);
    }
    let fallback = if pick_a_on_fallback { leaf_a } else { leaf_b };
    (fallback.to_string(), 1, 1.0, false)
}

/// Simple pure-Rust stack descriptor used by machine state machines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stack {
    pub item: String,
    pub count: u32,
}

impl Stack {
    pub fn new(item: impl Into<String>, count: u32) -> Self {
        Self { item: item.into(), count }
    }
}

/// Pure state machine for `SawmillBlockEntity` (tickRate=10, recipeTime=200).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SawmillState {
    pub tick_counter: u32,
    pub progress: u32,
    pub buffer: Option<Stack>,
}

/// Output produced when a Sawmill cycle completes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SawmillOutcome {
    pub primary: Stack,
    pub secondary: Option<Stack>,
    pub tertiary: Option<Stack>,
    pub buffered: bool,
}

impl SawmillState {
    /// Advance the Sawmill by one server tick. Returns `Some(outcome)` when a recipe completes.
    pub fn tick(
        &mut self,
        input: &mut Option<Stack>,
        output: &mut Option<Stack>,
        secondary: &mut Option<Stack>,
        tertiary: &mut Option<Stack>,
        speed_upgrades: u32,
        speed2_upgrades: u32,
        max_stack: u32,
    ) -> Option<SawmillOutcome> {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        if self.tick_counter % SAWMILL_TICK_RATE != 0 {
            return None;
        }
        // Flush any buffered primary output first.
        if let Some(buf) = self.buffer.clone()
            && can_insert(output, &buf.item, buf.count, max_stack)
        {
            insert_stack(output, &buf.item, buf.count);
            self.buffer = None;
        }
        let Some(in_stack) = input.as_ref() else {
            self.progress = 0;
            return None;
        };
        if in_stack.count == 0 {
            *input = None;
            self.progress = 0;
            return None;
        }
        let Some(recipe) = find_sawmill_for_item(&in_stack.item) else {
            self.progress = 0;
            return None;
        };
        // Only run if primary output has room for the recipe output.
        if !can_insert(output, recipe.output, u32::from(recipe.output_count), max_stack) || self.buffer.is_some() {
            return None;
        }
        let speed = machine_speed_multiplier(speed_upgrades, speed2_upgrades);
        self.progress = self.progress.saturating_add(SAWMILL_TICK_RATE.saturating_mul(speed));
        if self.progress < SAWMILL_RECIPE_TIME {
            return None;
        }
        self.progress = 0;
        let primary = Stack::new(recipe.output, u32::from(recipe.output_count));
        let mut buffered = false;
        if can_insert(output, &primary.item, primary.count, max_stack) {
            insert_stack(output, &primary.item, primary.count);
        } else {
            self.buffer = Some(primary.clone());
            buffered = true;
        }
        let sec_out = if let Some(sec_id) = recipe.secondary {
            let cnt = u32::from(recipe.secondary_count);
            if can_insert(secondary, sec_id, cnt, max_stack) {
                insert_stack(secondary, sec_id, cnt);
            }
            Some(Stack::new(sec_id, cnt))
        } else {
            None
        };
        let tert_out = if let Some(tert_id) = recipe.tertiary {
            let cnt = u32::from(recipe.tertiary_count);
            if can_insert(tertiary, tert_id, cnt, max_stack) {
                insert_stack(tertiary, tert_id, cnt);
            }
            Some(Stack::new(tert_id, cnt))
        } else {
            None
        };
        consume_one(input);
        Some(SawmillOutcome { primary, secondary: sec_out, tertiary: tert_out, buffered })
    }
}

/// Pure state machine for `PollenSifterBlockEntity` (tickRate=10, recipeTime=600, 10% chance).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PollenSifterState {
    pub tick_counter: u32,
    pub progress: u32,
}

impl PollenSifterState {
    /// Advance by one tick. `roll_0_to_99` is drawn from the host RNG when progress hits `recipeTime`.
    /// Returns `Some(pollen_leaf_id)` if pollen was produced this tick.
    pub fn tick(
        &mut self,
        input: &mut Option<Stack>,
        output: &mut Option<Stack>,
        speed_upgrades: u32,
        speed2_upgrades: u32,
        max_stack: u32,
        roll_0_to_99: u32,
    ) -> Option<String> {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        if self.tick_counter % POLLEN_SIFTER_TICK_RATE != 0 {
            return None;
        }
        let Some(in_stack) = input.as_ref() else {
            self.progress = 0;
            return None;
        };
        if in_stack.count == 0 || !is_leaves_id(&in_stack.item) {
            self.progress = 0;
            return None;
        }
        let leaf_id = in_stack.item.clone();
        if !can_insert(output, "productivetrees:pollen", 1, max_stack) {
            return None;
        }
        let speed = machine_speed_multiplier(speed_upgrades, speed2_upgrades);
        self.progress = self.progress.saturating_add(POLLEN_SIFTER_TICK_RATE.saturating_mul(speed));
        if self.progress < POLLEN_SIFTER_RECIPE_TIME {
            return None;
        }
        self.progress = 0;
        consume_one(input);
        if roll_0_to_99 < POLLEN_SIFTER_CHANCE_PERCENT {
            insert_stack(output, "productivetrees:pollen", 1);
            Some(leaf_id)
        } else {
            None
        }
    }
}

/// Pure state machine for `StripperBlockEntity` (ticks every 10 ticks).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StripperState {
    pub tick_counter: u32,
}

/// Outcome of one Stripper batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripperOutcome {
    pub stripped_item: String,
    pub count: u32,
    pub bark_drop: Option<Stack>,
}

impl StripperState {
    /// Advance the Stripper by one tick. Damages axe by `count` (caller handles durability).
    pub fn tick(
        &mut self,
        input: &mut Option<Stack>,
        output: &mut Option<Stack>,
        bark: &mut Option<Stack>,
        has_axe: bool,
        speed_upgrades: u32,
        speed2_upgrades: u32,
        max_stack: u32,
    ) -> Option<StripperOutcome> {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        if self.tick_counter % STRIPPER_TICK_RATE != 0 || !has_axe {
            return None;
        }
        let in_stack = input.as_ref()?;
        if in_stack.count == 0 {
            *input = None;
            return None;
        }
        let stripped_id = stripped_block_for(&in_stack.item)?;
        let out_room = output_room(output, &stripped_id, max_stack);
        if out_room == 0 {
            return None;
        }
        let batch = stripper_batch_size(speed_upgrades, speed2_upgrades)
            .min(in_stack.count)
            .min(out_room);
        if batch == 0 {
            return None;
        }
        let orig_item = in_stack.item.clone();
        insert_stack(output, &stripped_id, batch);
        let bark_drop = strip_drop_for_log(&orig_item).map(|b| {
            if can_insert(bark, b, batch, max_stack) {
                insert_stack(bark, b, batch);
            }
            Stack::new(b, batch)
        });
        consume_n(input, batch);
        Some(StripperOutcome { stripped_item: stripped_id, count: batch, bark_drop })
    }
}

/// Pure state machine mirroring upstream `WoodWorkerBlockEntity` (10-tick idle loop, no recipe logic upstream yet).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WoodWorkerState {
    pub tick_counter: u32,
}

impl WoodWorkerState {
    pub fn tick(&mut self) -> bool {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        self.tick_counter % WOOD_WORKER_TICK_RATE == 0
    }
}

fn output_room(slot: &Option<Stack>, item: &str, max_stack: u32) -> u32 {
    match slot {
        None => max_stack,
        Some(s) if s.item == item && s.count < max_stack => max_stack - s.count,
        _ => 0,
    }
}

fn can_insert(slot: &Option<Stack>, item: &str, count: u32, max_stack: u32) -> bool {
    output_room(slot, item, max_stack) >= count
}

fn insert_stack(slot: &mut Option<Stack>, item: &str, count: u32) {
    match slot {
        Some(s) if s.item == item => s.count = s.count.saturating_add(count),
        _ => *slot = Some(Stack::new(item, count)),
    }
}

fn consume_one(slot: &mut Option<Stack>) {
    consume_n(slot, 1);
}

fn consume_n(slot: &mut Option<Stack>, n: u32) {
    if let Some(s) = slot.as_mut() {
        s.count = s.count.saturating_sub(n);
        if s.count == 0 {
            *slot = None;
        }
    }
}
