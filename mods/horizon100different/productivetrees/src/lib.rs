//! Horizon port of Productive Trees (`productivetrees`).
//!
//! Pure rules live in `rules.rs` + `catalog.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue (`Hooks`, `Parts`, `Registrar`, commands, block entities) lives here.

pub mod catalog;
mod game;
pub mod rules;

use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

pub const SAWMILL: &str = "productivetrees:sawmill";
pub const STRIPPER: &str = "productivetrees:stripper";
pub const POLLEN_SIFTER: &str = "productivetrees:pollen_sifter";
pub const WOOD_WORKER: &str = "productivetrees:wood_worker";
pub const POLLINATED_LEAVES: &str = "productivetrees:pollinated_leaves";
pub const ENTITY_SPAWNER: &str = "productivetrees:entity_spawner";
pub const TIME_TRAVELLER_DISPLAY: &str = "productivetrees:time_traveller_display";
pub const POLLEN: &str = "productivetrees:pollen";

const COMMANDS: [&str; 6] = [
    "ptree list",
    "ptree info <tree:id>",
    "ptree pollinate <leaf_a:id> <leaf_b:id>",
    "ptree sawmill <log:id>",
    "ptree strip <log:id>",
    "ptree pollen <leaf:id>",
];

#[derive(Clone, Debug)]
struct PollinatedRecord {
    result: String,
    count: u32,
}

#[derive(Default)]
pub struct State {
    rng: AtomicU64,
    /// Tracks cross-bred results stored in placed `pollinated_leaves` blocks (dim, pos).
    pollinated: Mutex<HashMap<(String, [i32; 3]), PollinatedRecord>>,
}

impl State {
    fn next_u32(&self, bound: u32) -> u32 {
        if bound == 0 {
            return 0;
        }
        (game::roll(&self.rng) % u64::from(bound)) as u32
    }

    fn next_bool(&self) -> bool {
        (game::roll(&self.rng) & 1) == 0
    }

    fn store_pollinated(&self, dim: &str, pos: [i32; 3], result: String, count: u32) {
        if let Ok(mut map) = self.pollinated.lock() {
            map.insert((dim.to_string(), pos), PollinatedRecord { result, count });
        }
    }

    fn take_pollinated(&self, dim: &str, pos: [i32; 3]) -> Option<PollinatedRecord> {
        self.pollinated.lock().ok()?.remove(&(dim.to_string(), pos))
    }
}

#[derive(Default)]
pub struct Productivetrees {
    s: Arc<State>,
}

/// Make a `productivetrees:pollen` stack tagged with the given leaf block ID.
pub fn make_pollen_stack(host: &dyn Host, leaf_id: &str) -> Option<ItemStack> {
    let mut stack = game::stack(host, POLLEN, 1)?;
    let mut data = Compound::new();
    game::set_text(&mut data, "leaf", leaf_id);
    game::set_component(&mut stack, rules::POLLEN_BLOCK_COMPONENT, data);
    Some(stack)
}

/// Read the leaf block ID stored on a `productivetrees:pollen` stack.
pub fn pollen_leaf_id(stack: &ItemStack) -> Option<String> {
    let data = game::component(stack, rules::POLLEN_BLOCK_COMPONENT)?;
    game::text(&data, "leaf")
}

// ---------------------------------------------------------------------------
// Block container layouts (for hopper / automation capabilities)
// ---------------------------------------------------------------------------

fn sawmill_container() -> ModContainer {
    // 0: input, 1: primary output, 2: secondary (sawdust), 3: tertiary (dye)
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| vec![0]);
    faces[0] = vec![1, 2, 3];
    ModContainer { slots: 4, faces, inputs: vec![0], outputs: vec![1, 2, 3], ..Default::default() }
}

fn stripper_container() -> ModContainer {
    // 0: input log, 1: stripped output, 2: axe, 3: bark drop
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| vec![0, 2]);
    faces[0] = vec![1, 3];
    ModContainer { slots: 4, faces, inputs: vec![0, 2], outputs: vec![1, 3], ..Default::default() }
}

fn pollen_sifter_container() -> ModContainer {
    // 0: leaves input, 1: pollen output
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| vec![0]);
    faces[0] = vec![1];
    ModContainer { slots: 2, faces, inputs: vec![0], outputs: vec![1], ..Default::default() }
}

fn wood_worker_container() -> ModContainer {
    // 0: input, 1: output, 2: axe
    let mut faces: [Vec<usize>; 6] = std::array::from_fn(|_| vec![0, 2]);
    faces[0] = vec![1];
    ModContainer { slots: 3, faces, inputs: vec![0, 2], outputs: vec![1], ..Default::default() }
}

fn display_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: vec![0],
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Machine & special block entity Parts
// ---------------------------------------------------------------------------

struct SawmillPart;

#[mod_api::horizon_part]
impl BlockPart for SawmillPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for SawmillPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let entity = &mut event.entity;
        if entity.items.len() < 4 {
            entity.items.resize(4, None);
        }
        let mut machine = rules::SawmillState {
            tick_counter: game::int(&entity.nbt, "tick_counter").max(0) as u32,
            progress: game::int(&entity.nbt, "progress").max(0) as u32,
            buffer: game::text(&entity.nbt, "buf_item").map(|item| {
                rules::Stack::new(item, game::int(&entity.nbt, "buf_count").max(1) as u32)
            }),
        };
        let mut slot_in = game::to_rule_stack(&*host, &entity.items[0]);
        let mut slot_out = game::to_rule_stack(&*host, &entity.items[1]);
        let mut slot_sec = game::to_rule_stack(&*host, &entity.items[2]);
        let mut slot_tert = game::to_rule_stack(&*host, &entity.items[3]);
        let max_stack = slot_in
            .as_ref()
            .and_then(|s| rules::find_sawmill_for_item(&s.item))
            .and_then(|rec| game::item_key(&*host, rec.output))
            .and_then(|k| host.max_stack_size(k))
            .unwrap_or(64);
        let outcome = machine.tick(&mut slot_in, &mut slot_out, &mut slot_sec, &mut slot_tert, 0, 0, max_stack);
        game::set_int(&mut entity.nbt, "tick_counter", machine.tick_counter as i32);
        game::set_int(&mut entity.nbt, "progress", machine.progress as i32);
        if let Some(buf) = &machine.buffer {
            game::set_text(&mut entity.nbt, "buf_item", &buf.item);
            game::set_int(&mut entity.nbt, "buf_count", buf.count as i32);
        } else {
            entity.nbt.remove(&"buf_item".into());
            entity.nbt.remove(&"buf_count".into());
        }
        if outcome.is_some() {
            game::sync_rule_stack(&*host, &mut entity.items[0], &slot_in);
            game::sync_rule_stack(&*host, &mut entity.items[1], &slot_out);
            game::sync_rule_stack(&*host, &mut entity.items[2], &slot_sec);
            game::sync_rule_stack(&*host, &mut entity.items[3], &slot_tert);
        }
    }
}

struct StripperPart;

#[mod_api::horizon_part]
impl BlockPart for StripperPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for StripperPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let entity = &mut event.entity;
        if entity.items.len() < 4 {
            entity.items.resize(4, None);
        }
        let mut machine = rules::StripperState {
            tick_counter: game::int(&entity.nbt, "tick_counter").max(0) as u32,
        };
        let has_axe = entity.items[2].as_ref().is_some_and(|s| game::id(&*host, s).ends_with("_axe"));
        let mut slot_in = game::to_rule_stack(&*host, &entity.items[0]);
        let mut slot_out = game::to_rule_stack(&*host, &entity.items[1]);
        let mut slot_bark = game::to_rule_stack(&*host, &entity.items[3]);
        let outcome = machine.tick(&mut slot_in, &mut slot_out, &mut slot_bark, has_axe, 0, 0, 64);
        game::set_int(&mut entity.nbt, "tick_counter", machine.tick_counter as i32);
        if let Some(out) = outcome {
            game::sync_rule_stack(&*host, &mut entity.items[0], &slot_in);
            game::sync_rule_stack(&*host, &mut entity.items[1], &slot_out);
            game::sync_rule_stack(&*host, &mut entity.items[3], &slot_bark);
            // Apply durability wear to the axe when present.
            let max_dmg = entity.items[2]
                .as_ref()
                .and_then(|s| host.max_damage(s.item()))
                .unwrap_or(0);
            if max_dmg > 0
                && let Some(axe) = entity.items[2].as_mut()
            {
                let next = axe.damage().saturating_add(out.count);
                if next >= max_dmg {
                    entity.items[2] = None;
                } else {
                    axe.set_damage(next);
                }
            }
        }
    }
}

/// Whether `out_stack` can accept pollen produced from `leaf_id`.
/// Prevents consuming leaves and silently dropping pollen when output already holds a different leaf tag.
fn pollen_sifter_output_compatible(host: &dyn Host, in_stack: Option<&ItemStack>, out_stack: Option<&ItemStack>) -> bool {
    let (Some(in_s), Some(out_s)) = (in_stack, out_stack) else {
        return true;
    };
    if game::id(host, out_s) != POLLEN {
        return false;
    }
    let in_id = game::id(host, in_s);
    pollen_leaf_id(out_s).as_deref() == Some(in_id.as_str())
}

struct PollenSifterPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for PollenSifterPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for PollenSifterPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let entity = &mut event.entity;
        if entity.items.len() < 2 {
            entity.items.resize(2, None);
        }
        if !pollen_sifter_output_compatible(&*host, entity.items[0].as_ref(), entity.items[1].as_ref()) {
            return;
        }
        let mut machine = rules::PollenSifterState {
            tick_counter: game::int(&entity.nbt, "tick_counter").max(0) as u32,
            progress: game::int(&entity.nbt, "progress").max(0) as u32,
        };
        let mut slot_in = game::to_rule_stack(&*host, &entity.items[0]);
        let mut slot_out = game::to_rule_stack(&*host, &entity.items[1]);
        let roll = self.0.next_u32(100);
        let produced = machine.tick(&mut slot_in, &mut slot_out, 0, 0, 64, roll);
        game::set_int(&mut entity.nbt, "tick_counter", machine.tick_counter as i32);
        game::set_int(&mut entity.nbt, "progress", machine.progress as i32);
        game::sync_rule_stack(&*host, &mut entity.items[0], &slot_in);
        if let Some(leaf_id) = produced {
            if let Some(existing) = entity.items[1].as_mut()
                && game::id(&*host, existing) == POLLEN
                && pollen_leaf_id(existing).as_deref() == Some(leaf_id.as_str())
            {
                let _ = existing.grow(1);
            } else if entity.items[1].is_none() {
                entity.items[1] = make_pollen_stack(&*host, &leaf_id);
            }
        }
    }
}

struct WoodWorkerPart;

#[mod_api::horizon_part]
impl BlockPart for WoodWorkerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for WoodWorkerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut ww = rules::WoodWorkerState {
            tick_counter: game::int(&event.entity.nbt, "tick_counter").max(0) as u32,
        };
        let _ = ww.tick();
        game::set_int(&mut event.entity.nbt, "tick_counter", ww.tick_counter as i32);
    }
}

struct PollinatedLeavesPart;

#[mod_api::horizon_part]
impl BlockPart for PollinatedLeavesPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for PollinatedLeavesPart {}

struct DisplayPart;

#[mod_api::horizon_part]
impl BlockPart for DisplayPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for DisplayPart {}

struct SpawnerPart;

#[mod_api::horizon_part]
impl BlockPart for SpawnerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for SpawnerPart {}

// ---------------------------------------------------------------------------
// Fruit block part (growth on random tick + right-click harvest at age 7)
// ---------------------------------------------------------------------------

struct FruitBlockPart {
    state: Arc<State>,
    tree: &'static rules::TreeSpec,
}

#[mod_api::horizon_part]
impl BlockPart for FruitBlockPart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let Some(fruit) = self.tree.fruit else {
            return Flow::Continue;
        };
        let age = level
            .state_property(event.state, "age")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let light = level.raw_brightness(pos, 0);
        if !rules::can_fruit_grow(age, light) {
            return Flow::Continue;
        }
        let divisor = rules::fruit_growth_divisor(fruit.growth_speed) as u32;
        if self.state.next_u32(divisor) != 0 {
            return Flow::Continue;
        }
        let next_age = (age + 1).to_string();
        let _ = level.set_block_property(pos, "age", &next_age, 2);
        Flow::Continue
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let fruit = self.tree.fruit?;
        let age = game::state_property(&*host, event.state, "age")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        if age < rules::FRUIT_MAX_AGE {
            return None;
        }
        if let Some(stack) = game::stack(&*host, fruit.item, u32::from(fruit.count)) {
            let _ = game::give(host, event.click.player, stack);
        }
        let _ = host.set_block_property(event.click.pos, "age", "0");
        Some(InteractionResult::Success)
    }
}

// ---------------------------------------------------------------------------
// Pollen item part (cross-pollinate leaves into `productivetrees:pollinated_leaves`)
// ---------------------------------------------------------------------------

struct PollenItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PollenItemPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let leaf_b = pollen_leaf_id(event.stack)?;
        let target_state = game::block_state_at(&*host, event.pos)?;
        let leaf_a = game::state_block_name(&*host, target_state);
        if !rules::is_leaves_id(&leaf_a) || leaf_a == POLLINATED_LEAVES || leaf_a == leaf_b {
            return None;
        }
        let (result_id, result_count, _chance, _matched) =
            rules::resolve_pollination(&leaf_a, &leaf_b, self.0.next_bool());
        if !game::set_block_at(host, event.pos, POLLINATED_LEAVES) {
            return None;
        }
        let dim = host.dimension().to_string();
        self.0.store_pollinated(&dim, event.pos, result_id, u32::from(result_count));
        Some(InteractionResult::Success)
    }
}

// ---------------------------------------------------------------------------
// Command execution
// ---------------------------------------------------------------------------

fn run_command(state: &State, host: &mut dyn ServerHost, source: CommandSource, cmd: &str) -> Option<String> {
    let parts: Vec<&str> = cmd.split_whitespace().collect();
    if parts.first().copied() != Some("ptree") {
        return None;
    }
    match parts.get(1).copied() {
        Some("list") => {
            let fruit_count = rules::TREES.iter().filter(|t| t.fruit.is_some()).count();
            let mut_count = rules::TREES.iter().filter(|t| t.mutation_target.is_some()).count();
            let strip_count = rules::TREES.iter().filter(|t| t.strip_drop.is_some()).count();
            Some(format!(
                "Productive Trees: {} species ({} fruiting, {} mutating, {} strip-drop), {} pollination recipes, {} sawmill recipes (pollen sieve {}%)",
                rules::TREES.len(),
                fruit_count,
                mut_count,
                strip_count,
                rules::POLLINATION_RECIPES.len(),
                rules::SAWMILL_RECIPES.len(),
                rules::DEFAULT_POLLEN_SIEVE_CHANCE_PERCENT,
            ))
        }
        Some("info") => {
            let raw = parts.get(2).copied().unwrap_or("");
            let Some(tree) = rules::find_tree(raw) else {
                return Some(format!("Unknown Productive Trees species: {raw}"));
            };
            let fruit_desc = match tree.fruit {
                Some(f) => format!("{} x{} (speed {})", f.item, f.count, f.growth_speed),
                None => "none".into(),
            };
            let mut_desc = match tree.mutation_target {
                Some(m) => format!("{m} ({:.0}%)", tree.mutation_chance * 100.0),
                None => "none".into(),
            };
            let strip_desc = tree.strip_drop.unwrap_or("none");
            Some(format!(
                "Tree {}: leaf=#{:06x} log=#{:06x} plank=#{:06x} fireproof={} fruit=[{}] mutation=[{}] strip_drop={}",
                tree.id, tree.leaf_color, tree.log_color, tree.plank_color, tree.fireproof, fruit_desc, mut_desc, strip_desc
            ))
        }
        Some("pollinate") => {
            let a = parts.get(2).copied().unwrap_or("");
            let b = parts.get(3).copied().unwrap_or("");
            if !rules::is_valid_id(a) || !rules::is_valid_id(b) {
                return Some(format!("Invalid leaf id(s): {a} + {b}"));
            }
            if let Some(rec) = rules::find_pollination(a, b) {
                Some(format!(
                    "Pollination {} + {} -> {} x{} ({:.0}%)",
                    a, b, rec.result, rec.count, rec.chance * 100.0
                ))
            } else {
                let (fb, _, _, _) = rules::resolve_pollination(a, b, state.next_bool());
                Some(format!("No cross-breeding recipe for {a} + {b}; fallback -> {fb}"))
            }
        }
        Some("sawmill") => {
            let log = parts.get(2).copied().unwrap_or("");
            if let Some(rec) = rules::find_sawmill_for_item(log) {
                let sec = rec
                    .secondary
                    .map(|id| format!(" + {id} x{}", rec.secondary_count))
                    .unwrap_or_default();
                let tert = rec
                    .tertiary
                    .map(|id| format!(" + {id} x{}", rec.tertiary_count))
                    .unwrap_or_default();
                Some(format!("Sawmill {log} -> {} x{}{sec}{tert}", rec.output, rec.output_count))
            } else {
                Some(format!("No sawmill recipe for: {log}"))
            }
        }
        Some("strip") => {
            let log = parts.get(2).copied().unwrap_or("");
            let stripped = rules::stripped_block_for(log).unwrap_or_else(|| "none".into());
            let bark = rules::strip_drop_for_log(log).unwrap_or("none");
            Some(format!("Strip {log} -> {stripped} (bark: {bark})"))
        }
        Some("pollen") => {
            let leaf = parts.get(2).copied().unwrap_or("");
            if !rules::is_leaves_id(leaf) {
                return Some(format!("Not a leaf block id: {leaf}"));
            }
            let CommandSource::Player { player, .. } = source else {
                return Some(format!("Would grant pollen for {leaf} (no player source)"));
            };
            let Some(stack) = make_pollen_stack(&*host, leaf) else {
                return Some("Item productivetrees:pollen not registered".into());
            };
            let _ = game::give(host, player.uuid(), stack);
            Some(format!("Granted pollen for {leaf}"))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Horizon Hooks implementation
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for Productivetrees {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let be_sawmill = r.block_entity_type("sawmill").blocks(&[SAWMILL]).build();
        let be_stripper = r.block_entity_type("stripper").blocks(&[STRIPPER]).build();
        let be_sifter = r.block_entity_type("pollen_sifter").blocks(&[POLLEN_SIFTER]).build();
        let be_ww = r.block_entity_type("wood_worker").blocks(&[WOOD_WORKER]).build();
        let be_pollinated = r.block_entity_type("pollinated_leaves").blocks(&[POLLINATED_LEAVES]).build();
        let be_display = r.block_entity_type("time_traveller_display").blocks(&[TIME_TRAVELLER_DISPLAY]).build();
        let be_spawner = r.block_entity_type("entity_spawner").blocks(&[ENTITY_SPAWNER]).build();

        let _ = r.block_entity_part(&be_sawmill, SawmillPart);
        let _ = r.block_entity_part(&be_stripper, StripperPart);
        let _ = r.block_entity_part(&be_sifter, PollenSifterPart(self.s.clone()));
        let _ = r.block_entity_part(&be_ww, WoodWorkerPart);
        let _ = r.block_entity_part(&be_pollinated, PollinatedLeavesPart);
        let _ = r.block_entity_part(&be_display, DisplayPart);
        let _ = r.block_entity_part(&be_spawner, SpawnerPart);

        let k_sawmill = r.block_key(SAWMILL);
        let k_stripper = r.block_key(STRIPPER);
        let k_sifter = r.block_key(POLLEN_SIFTER);
        let k_ww = r.block_key(WOOD_WORKER);
        let k_display = r.block_key(TIME_TRAVELLER_DISPLAY);
        r.block_container(&k_sawmill, sawmill_container());
        r.block_container(&k_stripper, stripper_container());
        r.block_container(&k_sifter, pollen_sifter_container());
        r.block_container(&k_ww, wood_worker_container());
        r.block_container(&k_display, display_container());

        let k_pollen = r.item_key(POLLEN);
        r.item_part(k_pollen, PollenItemPart(self.s.clone()));

        for tree in rules::TREES {
            if tree.fruit.is_some() {
                let id = format!("productivetrees:{}_fruit", tree.id);
                let key = r.block_key(&id);
                r.block_part(key, FruitBlockPart { state: self.s.clone(), tree });
            }
        }
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(rules::POLLEN_BLOCK_COMPONENT.to_string());
    }

    fn use_item_on_block(&self, host: HostSide, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(stack) = event.click.stack else {
            return Flow::Continue;
        };
        if !game::id(&*host, stack).ends_with("_axe") {
            return Flow::Continue;
        }
        let Some(state) = game::block_state_at(&*host, event.click.pos) else {
            return Flow::Continue;
        };
        let bname = game::state_block_name(&*host, state);
        if !bname.starts_with("productivetrees:") {
            return Flow::Continue;
        }
        let Some(stripped_id) = rules::stripped_block_for(&bname) else {
            return Flow::Continue;
        };
        let axis = game::state_property(&*host, state, "axis").unwrap_or_else(|| "y".into());
        if !game::set_block_with_axis(host, event.click.pos, &stripped_id, &axis) {
            return Flow::Continue;
        }
        if let Some(bark_id) = rules::strip_drop_for_log(&bname)
            && let Some(bark) = game::stack(&*host, bark_id, 1)
        {
            let _ = game::give(host, event.click.player, bark);
        }
        Flow::Cancel
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let Some((pos, state)) = event.context.block else {
            return;
        };
        if game::state_block_name(&*host, state) != POLLINATED_LEAVES {
            return;
        }
        let Some(rec) = self.s.take_pollinated(event.context.dimension, pos) else {
            return;
        };
        if let Some(stack) = game::stack(&*host, &rec.result, rec.count) {
            event.drops.push(stack);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let mut parts: Vec<String> = event.command.literals.clone();
        for arg in &event.command.arguments {
            match &arg.value {
                CommandArgumentValue::String(s) => parts.push(s.clone()),
                CommandArgumentValue::Integer(i) => parts.push(i.to_string()),
                CommandArgumentValue::Long(i) => parts.push(i.to_string()),
                CommandArgumentValue::Boolean(b) => parts.push(b.to_string()),
                CommandArgumentValue::Id(id) => parts.push(id.to_string()),
                _ => {}
            }
        }
        let line_cmd = parts.join(" ");
        match run_command(&self.s, host, event.source.clone(), &line_cmd) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("productivetrees", Box::new(Productivetrees::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert_eq!(rules::TREES.len(), 163);
            assert_eq!(rules::POLLINATION_RECIPES.len(), 148);
            assert_eq!(rules::SAWMILL_RECIPES.len(), 173);
        });
    }

    #[test]
    fn commands_report_real_catalog_data() {
        let mut host = FakeHost::new();
        let state = State::default();
        let src = CommandSource::Console { permission: PermissionLevel::Owners };

        let list = run_command(&state, &mut host, src.clone(), "ptree list").expect("list handled");
        assert!(list.contains("163 species"));
        assert!(list.contains("148 pollination"));
        assert!(list.contains("173 sawmill"));

        let info = run_command(&state, &mut host, src.clone(), "ptree info beech").expect("info handled");
        assert!(info.contains("copper_beech"));
        assert!(info.contains("beechnut"));

        let poll = run_command(
            &state,
            &mut host,
            src.clone(),
            "ptree pollinate productivetrees:beech_leaves minecraft:birch_leaves",
        )
        .expect("pollinate handled");
        assert!(poll.contains("productivetrees:alder_sapling"));

        let saw = run_command(&state, &mut host, src.clone(), "ptree sawmill productivetrees:logwood_log")
            .expect("sawmill handled");
        assert!(saw.contains("logwood_planks x6"));
        assert!(saw.contains("sawdust x2"));
        assert!(saw.contains("haematoxylin x1"));

        let strip = run_command(&state, &mut host, src.clone(), "ptree strip productivetrees:cinnamon_log")
            .expect("strip handled");
        assert!(strip.contains("cinnamon_stripped_log"));
        assert!(strip.contains("productivetrees:cinnamon"));

        assert!(run_command(&state, &mut host, src, "other cmd").is_none());
    }

    #[test]
    fn pollinated_state_store_and_take_works() {
        let state = State::default();
        state.store_pollinated("minecraft:overworld", [1, 64, 2], "productivetrees:alder_sapling".into(), 1);
        let rec = state.take_pollinated("minecraft:overworld", [1, 64, 2]).expect("stored");
        assert_eq!(rec.result, "productivetrees:alder_sapling");
        assert_eq!(rec.count, 1);
        assert!(state.take_pollinated("minecraft:overworld", [1, 64, 2]).is_none());
    }

    #[test]
    fn command_syntax_uses_typed_placeholders() {
        for cmd in COMMANDS {
            for tok in cmd.split_whitespace() {
                if tok.starts_with('<') {
                    assert!(
                        tok.ends_with(":id>") || tok.ends_with(":integer>"),
                        "command placeholder must use :id or :integer: {cmd}"
                    );
                }
            }
        }
    }

    #[test]
    fn firecracker_fruit_uses_valid_firework_rocket_item() {
        let mut host = FakeHost::new();
        let state = State::default();
        let src = CommandSource::Console { permission: PermissionLevel::Owners };

        let info = run_command(&state, &mut host, src.clone(), "ptree info productivetrees:firecracker")
            .expect("firecracker info");
        assert!(info.contains("minecraft:firework_rocket"), "unexpected firecracker info: {info}");
        assert!(!info.contains("minecraft:firework "), "must not expose invalid minecraft:firework id");

        let amber = run_command(&state, &mut host, src, "ptree info brown_amber").expect("brown_amber info");
        assert!(amber.contains("fruit=[none]"), "unexpected brown_amber info: {amber}");
    }

    #[test]
    fn commands_handle_unknown_and_console_pollen_cases() {
        let mut host = FakeHost::new();
        let state = State::default();
        let src = CommandSource::Console { permission: PermissionLevel::Owners };

        let unknown = run_command(&state, &mut host, src.clone(), "ptree info nonexistent").expect("handled");
        assert!(unknown.contains("Unknown"));

        let bad_poll = run_command(&state, &mut host, src.clone(), "ptree pollinate BAD! id").expect("handled");
        assert!(bad_poll.contains("Invalid"));

        let fallback = run_command(
            &state,
            &mut host,
            src.clone(),
            "ptree pollinate minecraft:oak_leaves minecraft:oak_leaves",
        )
        .expect("handled");
        assert!(fallback.contains("fallback -> minecraft:oak_leaves"));

        let no_saw = run_command(&state, &mut host, src.clone(), "ptree sawmill minecraft:stone").expect("handled");
        assert!(no_saw.contains("No sawmill recipe"));

        let not_leaf = run_command(&state, &mut host, src.clone(), "ptree pollen minecraft:oak_log").expect("handled");
        assert!(not_leaf.contains("Not a leaf"));

        let console_pollen =
            run_command(&state, &mut host, src, "ptree pollen productivetrees:beech_leaves").expect("handled");
        assert!(console_pollen.contains("Would grant pollen"));
    }

    #[test]
    fn pollen_sifter_output_compatibility_guard() {
        use mod_api::prelude::ItemsHost;
        testing::with_parts_scope(|| {
            let mut host = FakeHost::new();
            host.registries
                .resolve_items([
                    Identifier::parse("minecraft:oak_leaves").expect("oak id"),
                    Identifier::parse("minecraft:birch_leaves").expect("birch id"),
                    Identifier::parse(POLLEN).expect("pollen id"),
                ])
                .expect("resolve items");
            let k_oak = host.item_key(&Identifier::parse("minecraft:oak_leaves").expect("oak id")).expect("oak key");
            let k_birch = host.item_key(&Identifier::parse("minecraft:birch_leaves").expect("birch id")).expect("birch key");
            let k_pollen = host.item_key(&Identifier::parse(POLLEN).expect("pollen id")).expect("pollen key");
            let oak = ItemStack::new(k_oak, 1).expect("oak");
            let birch = ItemStack::new(k_birch, 1).expect("birch");

            let mut oak_pollen = ItemStack::new(k_pollen, 1).expect("pollen");
            let mut data = Compound::new();
            game::set_text(&mut data, "leaf", "minecraft:oak_leaves");
            game::set_component(&mut oak_pollen, rules::POLLEN_BLOCK_COMPONENT, data);

            // Empty output or matching pollen leaf is compatible
            assert!(pollen_sifter_output_compatible(&host, Some(&oak), None));
            assert!(pollen_sifter_output_compatible(&host, Some(&oak), Some(&oak_pollen)));
            // Mismatched leaf tag in output blocks sifting so pollen is not silently discarded
            assert!(!pollen_sifter_output_compatible(&host, Some(&birch), Some(&oak_pollen)));
            // Non-pollen item in output blocks sifting
            assert!(!pollen_sifter_output_compatible(&host, Some(&oak), Some(&birch)));
        });
    }

    #[test]
    fn strip_command_covers_wood_and_already_stripped() {
        let mut host = FakeHost::new();
        let state = State::default();
        let src = CommandSource::Console { permission: PermissionLevel::Owners };

        let wood = run_command(&state, &mut host, src.clone(), "ptree strip productivetrees:cinnamon_wood")
            .expect("strip wood");
        assert!(wood.contains("productivetrees:cinnamon_stripped_wood"));
        assert!(wood.contains("productivetrees:cinnamon"));

        let already = run_command(&state, &mut host, src, "ptree strip productivetrees:cinnamon_stripped_log")
            .expect("strip stripped");
        assert!(already.contains("-> none"));
        assert!(already.contains("bark: none"));
    }
}
