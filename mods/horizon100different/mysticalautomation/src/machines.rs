//! Block entity, container, placement, menu, and screen glue for all 7 Mystical Automation
//! machines. Pure domain logic lives in `rules.rs`.

use crate::game;
use crate::optional_data::{OPTIONAL_MA_RECIPES, OPTIONAL_MADD_RECIPES};
use crate::rules::{
    self, BASE_FUEL_CAPACITY, EnergyBuffer, EssenceTier, FERTILIZER_SCAN_FUEL_USAGE, Facing,
    FarmerProgress, FarmerRecipeData, FarmerResult, INFUSER_INPUT_COUNT, MAX_ENERGY_RECEIVE,
    MachineConfig, MachineKind, MachineStatus, UpgradeTier,
};
use mod_api::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const FARMER_RECIPE_TYPE: &str = "mysticalautomation:farmer";

/// Soft-dependency recipe types from Mystical Agriculture (used automatically when present).
pub const MA_INFUSION_TYPE: &str = "mysticalagriculture:infusion";
pub const MA_AWAKENING_TYPE: &str = "mysticalagriculture:awakening";
pub const MA_ENCHANTER_TYPE: &str = "mysticalagriculture:enchanter";

/// Collect overlay `(path, bytes)` entries for whichever optional dependencies are present.
pub fn optional_data_pack_files(has_ma: bool, has_madd: bool) -> Vec<(String, Vec<u8>)> {
    if !has_ma {
        return Vec::new();
    }
    let mut out: Vec<(String, Vec<u8>)> = OPTIONAL_MA_RECIPES
        .iter()
        .map(|(k, s)| ((*k).to_string(), s.as_bytes().to_vec()))
        .collect();
    if has_madd {
        out.extend(
            OPTIONAL_MADD_RECIPES
                .iter()
                .map(|(k, s)| ((*k).to_string(), s.as_bytes().to_vec())),
        );
    }
    out
}

/// Shared runtime state across all machine block entities.
#[derive(Default)]
pub struct Machines {
    farmer_cache: Mutex<(Vec<usize>, Arc<[FarmerRecipeData]>)>,
    config: Mutex<MachineConfig>,
    has_ma: AtomicBool,
    has_madd: AtomicBool,
    rng: AtomicU64,
}

impl Machines {
    pub fn set_optional_deps(&self, has_ma: bool, has_madd: bool) {
        self.has_ma.store(has_ma, Ordering::Release);
        self.has_madd.store(has_madd, Ordering::Release);
    }

    pub fn optional_deps(&self) -> (bool, bool) {
        (
            self.has_ma.load(Ordering::Acquire),
            self.has_madd.load(Ordering::Acquire),
        )
    }

    pub fn set_config(&self, cfg: MachineConfig) {
        *game::lock(&self.config) = cfg;
    }

    pub fn config(&self) -> MachineConfig {
        game::lock(&self.config).clone()
    }

    pub fn is_enabled(&self, kind: MachineKind) -> bool {
        game::lock(&self.config).is_enabled(kind)
    }
    /// Cached `mysticalautomation:farmer` recipes, invalidated automatically on `/reload`.
    pub fn farmer_recipes(&self, host: &dyn Host) -> Arc<[FarmerRecipeData]> {
        let table = host.recipes_of_type(FARMER_RECIPE_TYPE);
        let key: Vec<usize> = table.iter().map(|r| Arc::as_ptr(&r.json) as usize).collect();
        let mut cache = game::lock(&self.farmer_cache);
        if cache.0 != key {
            let parsed: Vec<FarmerRecipeData> = table
                .iter()
                .filter_map(|r| parse_farmer_recipe(host, &r.json))
                .collect();
            *cache = (key, parsed.into());
        }
        cache.1.clone()
    }

    /// Number of loaded `mysticalautomation:farmer` recipes and vanilla-ready count.
    pub fn farmer_recipe_summary(&self, host: &dyn Host) -> (usize, usize) {
        let recipes = self.farmer_recipes(host);
        let total = recipes.len();
        let vanilla = recipes
            .iter()
            .filter(|r| {
                r.seeds.iter().any(|s| s.starts_with("minecraft:"))
                    && r.soil.iter().any(|s| s.starts_with("minecraft:"))
            })
            .count();
        (total, vanilla)
    }

    fn next_seed(&self) -> u64 {
        game::next_seed(&self.rng)
    }
}

/// Parse one `mysticalautomation:farmer` JSON recipe into `FarmerRecipeData`.
pub fn parse_farmer_recipe(host: &dyn Host, j: &serde_json::Value) -> Option<FarmerRecipeData> {
    let seeds = game::expand_ingredient(host, &j["seeds"]);
    let soil = game::expand_ingredient(host, &j["soil"]);
    if seeds.is_empty() || soil.is_empty() {
        return None;
    }
    let crux = j
        .get("crux")
        .map(|v| game::expand_ingredient(host, v))
        .unwrap_or_default();
    let stages = j["stages"].as_i64().unwrap_or(7).max(1) as i32;
    let mut results = Vec::new();
    if let Some(arr) = j["results"].as_array() {
        for entry in arr {
            let item_obj = &entry["item"];
            let id = match item_obj {
                serde_json::Value::Object(m) => m.get("id").and_then(|v| v.as_str()),
                serde_json::Value::String(s) => Some(s.as_str()),
                _ => None,
            };
            let Some(raw_id) = id else { continue };
            let count = item_obj
                .get("count")
                .and_then(|v| v.as_u64())
                .unwrap_or(1) as u32;
            let chance = entry["chance"].as_f64().unwrap_or(1.0);
            results.push(FarmerResult {
                item_id: game::normalize_id(raw_id),
                count,
                chance,
            });
        }
    }
    Some(FarmerRecipeData {
        seeds,
        soil,
        crux,
        stages,
        results,
    })
}

/// Build the sided `ModContainer` for a machine (hoppers insert inputs/fuel, extract outputs).
pub fn container(kind: MachineKind) -> ModContainer {
    let inputs = kind.input_slots().to_vec();
    let outputs = kind.output_slots().to_vec();
    let fuel = kind.fuel_slot();
    let mut side_inputs = inputs.clone();
    side_inputs.push(fuel);
    if let Some(crystal) = kind.crystal_slot() {
        side_inputs.insert(0, crystal);
    }
    // Direction index: 0=Down, 1=Up, 2..=5=North/South/West/East
    let faces: [Vec<usize>; 6] = [
        outputs.clone(),      // Down: outputs
        inputs.clone(),       // Up: inputs
        side_inputs.clone(),  // North: inputs + fuel
        side_inputs.clone(),  // South: inputs + fuel
        side_inputs.clone(),  // West: inputs + fuel
        side_inputs,          // East: inputs + fuel
    ];
    ModContainer { facing: None,
        slots: kind.slot_count(),
        faces,
        inputs: match kind.crystal_slot() {
            Some(c) => {
                let mut v = vec![c];
                v.extend_from_slice(&inputs);
                v.push(fuel);
                v
            }
            None => {
                let mut v = inputs;
                v.push(fuel);
                v
            }
        },
        outputs,
        menu: Some(kind.id().to_string()),
    }
}

/// Build the `ModEnergyBuffer` (Forge Energy capability) for a machine.
pub fn energy_buffer() -> ModEnergyBuffer {
    ModEnergyBuffer { facing: None,
        capacity: BASE_FUEL_CAPACITY,
        max_insert: MAX_ENERGY_RECEIVE,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// Block entity + block Part parameterized by `MachineKind`.
pub struct MachinePart {
    pub kind: MachineKind,
    pub state: Arc<Machines>,
}

#[mod_api::horizon_part]
impl BlockPart for MachinePart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = Facing::from_player_yaw(event.context.yaw);
        level
            .state_with_property(event.state, "facing", facing.as_str())
            .map(Some)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MachinePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        tick_machine(self.kind, &self.state, host, event.pos, &mut event.entity);
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(machine_screen(self.kind))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        draw_machine_screen(self.kind, host, event.data, &mut *event.draw, event.origin);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let [x, y] = event.at;
        match self.kind {
            MachineKind::Infuser => rules::infuser_button_hit(x, y),
            MachineKind::Enchanternator => rules::enchanternator_button_hit(x, y),
            _ => None,
        }
    }

    fn menu_button_valid(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut MenuButtonValidEvent<'_>,
    ) -> Flow {
        let id = event.context.id;
        let valid = match self.kind {
            MachineKind::Infuser => (0..=5).contains(&id),
            MachineKind::Enchanternator => {
                id == rules::ENCHANTERNATOR_BTN_DEC || id == rules::ENCHANTERNATOR_BTN_INC
            }
            _ => false,
        };
        if valid { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let id = event.context.id;
        match self.kind {
            MachineKind::Infuser if (0..=5).contains(&id) => {
                let selected = rules::clamp_infuser_index(id);
                let prog_idx = game::nbt_int_or(&event.entity.nbt, "ProgressingIndex", -1);
                game::set_nbt_int(&mut event.entity.nbt, "SelectedIndex", selected as i32);
                if (selected as i32) <= prog_idx {
                    game::set_nbt_int(&mut event.entity.nbt, "Progress", 0);
                }
                if event.entity.data.len() > 6 {
                    event.entity.data[6] = selected as i32;
                }
            }
            MachineKind::Enchanternator => {
                let cur = if event.entity.nbt.get(&"SelectedLevel".into()).is_some() {
                    rules::clamp_enchanternator_level_with_off(game::nbt_int(
                        &event.entity.nbt,
                        "SelectedLevel",
                    ))
                } else {
                    1
                };
                let next = match id {
                    rules::ENCHANTERNATOR_BTN_DEC => {
                        rules::clamp_enchanternator_level_with_off(cur - 1)
                    }
                    rules::ENCHANTERNATOR_BTN_INC => {
                        rules::clamp_enchanternator_level_with_off(cur + 1)
                    }
                    _ => return,
                };
                game::set_nbt_int(&mut event.entity.nbt, "SelectedLevel", next);
                if event.entity.data.len() > 5 {
                    event.entity.data[5] = next;
                }
            }
            _ => {}
        }
    }
}

/// MenuPart validating slot placement (upgrade slot, crystal slot, essence tiers, fuel, outputs).
pub struct MachineMenuPart {
    pub kind: MachineKind,
}

#[mod_api::horizon_part]
impl MenuPart for MachineMenuPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let slot = event.slot;
        let item_id = game::item_name(host, event.stack.item());
        if self.kind.is_output_slot(slot) {
            event.may_place = false;
            return;
        }
        if slot == self.kind.upgrade_slot() {
            event.may_place = item_id.is_empty() || UpgradeTier::from_item_id(item_id).is_some();
            event.max_stack = 1;
            return;
        }
        if Some(slot) == self.kind.crystal_slot() {
            event.may_place = item_id.is_empty() || rules::is_infusion_crystal(item_id);
            event.max_stack = 1;
            return;
        }
        if slot == self.kind.fuel_slot() {
            event.may_place = item_id.is_empty() || rules::solid_fuel_burn_time(item_id) > 0;
            return;
        }
        if self.kind == MachineKind::Infuser && self.kind.input_slots().contains(&slot) {
            let expected = EssenceTier::from_index(slot - 1);
            event.may_place = item_id.is_empty()
                || (expected.is_some() && EssenceTier::from_item_id(item_id) == expected);
            return;
        }
        if self.kind == MachineKind::Farmer && self.kind.input_slots().contains(&slot) {
            event.max_stack = 1;
            event.may_place = true;
            return;
        }
        if self.kind == MachineKind::Fertilizer && self.kind.input_slots().contains(&slot) {
            event.may_place = item_id.is_empty() || game::is_fertilizer(host, event.stack);
            return;
        }
        event.may_place = true;
    }
}

/// Detect the installed upgrade tier from the machine's upgrade slot.
fn current_upgrade_tier(host: &dyn Host, kind: MachineKind, items: &[Option<ItemStack>]) -> UpgradeTier {
    items
        .get(kind.upgrade_slot())
        .and_then(Option::as_ref)
        .and_then(|s| UpgradeTier::from_item_id(game::stack_id(host, s)))
        .unwrap_or(UpgradeTier::None)
}

/// Read the machine block's current `facing` property from the world (defaults to `North`).
fn block_facing(host: &dyn ServerHost, pos: [i32; 3]) -> Facing {
    let Some(level) = host.level(host.dimension()) else {
        return Facing::North;
    };
    let Some(state) = level.block_state(host, pos) else {
        return Facing::North;
    };
    state
        .property(&host.block_states(), "facing")
        .ok()
        .flatten()
        .and_then(Facing::parse)
        .unwrap_or(Facing::North)
}

/// Execute one server tick for any of the 7 Mystical Automation machines.
fn tick_machine(
    kind: MachineKind,
    machines: &Machines,
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    entity: &mut ModBlockEntityView<'_>,
) {
    let needed = kind.slot_count();
    if entity.items.len() < needed {
        entity.items.resize(needed, None);
    }

    let tier = current_upgrade_tier(&*host, kind, &entity.items);
    let op_time = kind.operation_time(tier);
    let fuel_usage = kind.fuel_usage(tier);
    let max_energy = kind.fuel_capacity(tier);

    let mut energy = EnergyBuffer {
        energy: game::read_energy_nbt(&entity.nbt),
        max_energy,
        fuel_left: game::nbt_int(&entity.nbt, "FuelLeft"),
        fuel_item_value: game::nbt_int(&entity.nbt, "FuelItemValue"),
    };
    energy.set_capacity(max_energy);

    if !machines.is_enabled(kind) {
        let was_running = game::nbt_bool(&entity.nbt, "Running");
        game::set_nbt_bool(&mut entity.nbt, "Running", false);
        let data = vec![
            energy.energy_permille(),
            energy.fuel_permille(),
            MachineStatus::Disabled as i32,
            0,
        ];
        if entity.data != data {
            entity.data = data;
        }
        if was_running {
            let _ = host.set_block_property(pos, "running", "false");
        }
        return;
    }

    // Solid fuel burning step (shared across all 7 machines).
    let fuel_slot = kind.fuel_slot();
    let available_burn = entity.items[fuel_slot]
        .as_ref()
        .map(|s| rules::solid_fuel_burn_time(game::stack_id(&*host, s)))
        .unwrap_or(0);
    if energy.charge_from_fuel(available_burn, fuel_usage) {
        game::shrink_slot(&mut entity.items, fuel_slot, 1);
    }

    let was_running = game::nbt_bool(&entity.nbt, "Running");
    let (is_running, status, extra_data) = match kind {
        MachineKind::Infuser => tick_infuser(host, entity, &mut energy, op_time, fuel_usage),
        MachineKind::Farmer => {
            tick_farmer(machines, host, entity, &mut energy, op_time, fuel_usage)
        }
        MachineKind::Fertilizer => {
            let facing = block_facing(&*host, pos);
            tick_fertilizer(host, pos, facing, tier, entity, &mut energy, op_time, fuel_usage)
        }
        MachineKind::Crafter => tick_crafter(host, entity, &mut energy, op_time, fuel_usage),
        MachineKind::Enchanternator => {
            tick_enchanternator(host, entity, &mut energy, op_time, fuel_usage)
        }
        MachineKind::InfusionAltarnator => {
            tick_altarnator(host, entity, &mut energy, op_time, fuel_usage, MA_INFUSION_TYPE)
        }
        MachineKind::AwakeningAltarnator => {
            tick_altarnator(host, entity, &mut energy, op_time, fuel_usage, MA_AWAKENING_TYPE)
        }
    };

    // Persist shared energy/fuel/running fields using upstream "Energy" NBT key.
    game::write_energy_nbt(&mut entity.nbt, energy.energy);
    game::set_nbt_int(&mut entity.nbt, "FuelLeft", energy.fuel_left);
    game::set_nbt_int(&mut entity.nbt, "FuelItemValue", energy.fuel_item_value);
    game::set_nbt_bool(&mut entity.nbt, "Running", is_running);

    // Sync menu data slots (all machines share indices 0..=3).
    let mut data = vec![
        energy.energy_permille(),
        energy.fuel_permille(),
        status as i32,
        i32::from(is_running),
    ];
    data.extend(extra_data);
    data.truncate(kind.data_slot_count());
    if entity.data != data {
        entity.data = data;
    }

    // Update blockstate `running` property only on transitions.
    if is_running != was_running {
        let _ = host.set_block_property(pos, "running", if is_running { "true" } else { "false" });
    }
}

fn tick_infuser(
    host: &dyn ServerHost,
    entity: &mut ModBlockEntityView<'_>,
    energy: &mut EnergyBuffer,
    op_time: i32,
    fuel_usage: i32,
) -> (bool, MachineStatus, Vec<i32>) {
    let mut progress = game::nbt_int(&entity.nbt, "Progress");
    let raw_prog_idx = game::nbt_int(&entity.nbt, "ProgressingIndex");
    let mut prog_idx = if raw_prog_idx >= 0 {
        Some(raw_prog_idx as usize)
    } else {
        None
    };
    let selected = if entity.nbt.get(&"SelectedIndex".into()).is_some() {
        rules::clamp_infuser_index(game::nbt_int(&entity.nbt, "SelectedIndex"))
    } else {
        5 // Default: Insanium (infuse all available tiers upward)
    };

    let crystal_slot = 0usize;
    let crystal_id = entity.items[crystal_slot]
        .as_ref()
        .map(|s| game::stack_id(host, s))
        .unwrap_or("");
    let has_crystal = rules::is_infusion_crystal(crystal_id);
    if !has_crystal {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        game::set_nbt_int(&mut entity.nbt, "ProgressingIndex", -1);
        return (
            false,
            MachineStatus::NoCrystal,
            vec![0, op_time, selected as i32],
        );
    }

    let mut counts = [0u32; 6];
    for (i, slot) in MachineKind::Infuser.input_slots().iter().enumerate() {
        if let Some(stack) = entity.items.get(*slot).and_then(Option::as_ref)
            && EssenceTier::from_item_id(game::stack_id(host, stack)) == EssenceTier::from_index(i)
        {
            counts[i] = stack.count();
        }
    }

    let (next_idx, reset) = rules::infuser_next_index(selected, prog_idx, progress, counts);
    if reset {
        progress = 0;
    }
    prog_idx = next_idx;

    let Some(idx) = prog_idx else {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        game::set_nbt_int(&mut entity.nbt, "ProgressingIndex", -1);
        return (false, MachineStatus::Idle, vec![0, op_time, selected as i32]);
    };

    let Some(out_tier) = EssenceTier::from_index(idx).and_then(EssenceTier::next) else {
        return (false, MachineStatus::Idle, vec![0, op_time, selected as i32]);
    };
    // Exact upstream routing: chain intermediate tiers into the next essence input slot,
    // and route only the selected target tier to output slot 8.
    let target_slot = rules::infuser_output_slot(idx, selected);
    let out_slots = [target_slot];
    if !game::can_fit_in_slots(host, &entity.items, &out_slots, out_tier.item_id(), 1) {
        return (
            false,
            MachineStatus::OutputFull,
            vec![progress, op_time, selected as i32],
        );
    }

    if !energy.consume(fuel_usage) {
        return (
            false,
            MachineStatus::NoFuel,
            vec![progress, op_time, selected as i32],
        );
    }

    progress += 1;
    if progress >= op_time {
        progress = 0;
        let in_slot = MachineKind::Infuser.input_slots()[idx];
        game::shrink_slot(&mut entity.items, in_slot, INFUSER_INPUT_COUNT);
        game::insert_into_slots(host, &mut entity.items, &out_slots, out_tier.item_id(), 1);
        // Wear non-reusable infusion crystal if present.
        if !rules::is_reusable_crystal(crystal_id)
            && let Some(crystal) = entity.items[crystal_slot].as_mut()
        {
            let max_dmg = host.max_damage(crystal.item()).unwrap_or(1000);
            let next_dmg = crystal.damage() + 1;
            if next_dmg >= max_dmg {
                entity.items[crystal_slot] = None;
            } else {
                crystal.set_damage(next_dmg);
            }
        }
    }

    game::set_nbt_int(&mut entity.nbt, "Progress", progress);
    game::set_nbt_int(&mut entity.nbt, "ProgressingIndex", prog_idx.map(|v| v as i32).unwrap_or(-1));
    game::set_nbt_int(&mut entity.nbt, "SelectedIndex", selected as i32);
    (
        true,
        MachineStatus::Running,
        vec![progress, op_time, selected as i32],
    )
}

fn tick_farmer(
    machines: &Machines,
    host: &dyn ServerHost,
    entity: &mut ModBlockEntityView<'_>,
    energy: &mut EnergyBuffer,
    op_time: i32,
    fuel_usage: i32,
) -> (bool, MachineStatus, Vec<i32>) {
    let seed_id = entity.items[0]
        .as_ref()
        .map(|s| game::stack_id(host, s))
        .unwrap_or("");
    let soil_id = entity.items[1]
        .as_ref()
        .map(|s| game::stack_id(host, s))
        .unwrap_or("");
    let crux_id = entity.items[2].as_ref().map(|s| game::stack_id(host, s));

    let mut prog = FarmerProgress {
        progress: game::nbt_int(&entity.nbt, "Progress"),
        stage_progress: game::nbt_int(&entity.nbt, "StageProgress"),
        stages: game::nbt_int(&entity.nbt, "Stages"),
    };

    if seed_id.is_empty() || soil_id.is_empty() {
        prog.reset();
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        game::set_nbt_int(&mut entity.nbt, "StageProgress", 0);
        game::set_nbt_int(&mut entity.nbt, "Stages", 0);
        return (false, MachineStatus::Idle, vec![0, 0, 0]);
    }

    let recipes = machines.farmer_recipes(host);
    let Some(recipe) = rules::find_farmer_recipe(&recipes, seed_id, soil_id, crux_id) else {
        prog.reset();
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        game::set_nbt_int(&mut entity.nbt, "StageProgress", 0);
        game::set_nbt_int(&mut entity.nbt, "Stages", 0);
        return (false, MachineStatus::NoRecipe, vec![0, 0, 0]);
    };

    let out_slots = MachineKind::Farmer.output_slots();
    // Ensure guaranteed drops have room before burning energy.
    let can_fit = recipe.results.iter().all(|r| {
        r.chance < 1.0 || game::can_fit_in_slots(host, &entity.items, out_slots, &r.item_id, r.count)
    });
    if !can_fit {
        return (
            false,
            MachineStatus::OutputFull,
            vec![
                prog.progress,
                op_time.saturating_mul(recipe.stages.max(1)),
                prog.current_stage(op_time),
            ],
        );
    }

    if !energy.consume(fuel_usage) {
        return (
            false,
            MachineStatus::NoFuel,
            vec![prog.progress, op_time * recipe.stages.max(1), prog.current_stage(op_time)],
        );
    }

    let done = prog.tick(op_time, recipe.stages);
    if done {
        let mut rng_state = machines.next_seed();
        for (item_id, count) in recipe.roll_results(&mut rng_state) {
            game::insert_into_slots(host, &mut entity.items, out_slots, &item_id, count);
        }
    }

    game::set_nbt_int(&mut entity.nbt, "Progress", prog.progress);
    game::set_nbt_int(&mut entity.nbt, "StageProgress", prog.stage_progress);
    game::set_nbt_int(&mut entity.nbt, "Stages", prog.stages);
    let total = op_time.saturating_mul(prog.stages.max(1));
    let stage = prog.current_stage(op_time);
    (true, MachineStatus::Running, vec![prog.progress, total, stage])
}

#[allow(clippy::too_many_arguments)]
fn tick_fertilizer(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    facing: Facing,
    tier: UpgradeTier,
    entity: &mut ModBlockEntityView<'_>,
    energy: &mut EnergyBuffer,
    op_time: i32,
    fuel_usage: i32,
) -> (bool, MachineStatus, Vec<i32>) {
    let range_side = rules::fertilizer_area_side(tier);
    let mut progress = game::nbt_int(&entity.nbt, "Progress");
    // Upstream FertilizerTileEntity initializes lastScanIndex = -1 so scan index 0 runs first.
    let mut scan_idx = game::nbt_int_or(&entity.nbt, "LastScanIndex", -1);

    // Upstream checks energy >= getFuelUsage() and !level.hasNeighborSignal(pos).
    if energy.energy < fuel_usage {
        return (false, MachineStatus::NoFuel, vec![progress, range_side]);
    }
    if let Some(level) = host.level(host.dimension())
        && level.has_neighbor_signal(&*host, pos)
    {
        return (false, MachineStatus::RedstonePaused, vec![progress, range_side]);
    }

    let fert_slot = MachineKind::Fertilizer
        .input_slots()
        .iter()
        .copied()
        .find(|&s| {
            entity.items[s]
                .as_ref()
                .is_some_and(|st| game::is_fertilizer(&*host, st))
        });

    let Some(slot) = fert_slot else {
        if progress > 0 {
            game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        }
        return (false, MachineStatus::Idle, vec![0, range_side]);
    };

    // Upstream advances progress silently until progress >= op_time, then scans one tile.
    progress += 1;
    if progress < op_time {
        game::set_nbt_int(&mut entity.nbt, "Progress", progress);
        return (true, MachineStatus::Scanning, vec![progress, range_side]);
    }

    let (next_idx, target) = rules::fertilizer_next_position(pos, facing, tier, scan_idx);
    scan_idx = next_idx;
    game::set_nbt_int(&mut entity.nbt, "LastScanIndex", scan_idx);
    game::set_nbt_int(&mut entity.nbt, "Progress", 0);

    let mut did_grow = false;
    if let Some(level) = host.level(host.dimension())
        && let Some(state) = level.block_state(&*host, target)
    {
        let is_bonemealable = host
            .block_states()
            .is_bonemealable(state)
            .unwrap_or(false);
        if is_bonemealable && level.bone_meal(host, target) {
            energy.consume(fuel_usage);
            game::shrink_slot(&mut entity.items, slot, 1);
            did_grow = true;
        } else if !is_bonemealable
            && let Some(level) = host.level(host.dimension())
            && let Some(block_key) = level.block(&*host, target)
            && let Some(max_age) = rules::vanilla_crop_max_age(game::block_name(&*host, block_key))
            && let Ok(Some(age_str)) = state.property(&host.block_states(), "age")
            && let Ok(age) = age_str.parse::<i32>()
            && age < max_age
        {
            let next_age = (age + 1).min(max_age).to_string();
            if host.set_block_property(target, "age", &next_age) {
                energy.consume(fuel_usage);
                game::shrink_slot(&mut entity.items, slot, 1);
                did_grow = true;
            } else {
                energy.consume(FERTILIZER_SCAN_FUEL_USAGE);
            }
        } else {
            energy.consume(FERTILIZER_SCAN_FUEL_USAGE);
        }
    } else {
        energy.consume(FERTILIZER_SCAN_FUEL_USAGE);
    }

    let status = if did_grow {
        MachineStatus::Running
    } else {
        MachineStatus::Scanning
    };
    (true, status, vec![0, range_side])
}

fn tick_crafter(
    host: &dyn ServerHost,
    entity: &mut ModBlockEntityView<'_>,
    energy: &mut EnergyBuffer,
    op_time: i32,
    fuel_usage: i32,
) -> (bool, MachineStatus, Vec<i32>) {
    let mut progress = game::nbt_int(&entity.nbt, "Progress");
    let grid: Vec<Option<ItemStack>> = (0..9).map(|i| entity.items[i].clone()).collect();
    if grid.iter().all(Option::is_none) {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::Idle, vec![0]);
    }

    let Some(level) = host.level(host.dimension()) else {
        return (false, MachineStatus::Idle, vec![0]);
    };
    let input = RecipeInput::Crafting {
        width: 3,
        height: 3,
        slots: grid,
    };
    let Ok(crafting_id) = Identifier::parse("minecraft:crafting") else {
        return (false, MachineStatus::NoRecipe, vec![0]);
    };
    let Ok(Some(matched)) = level.recipe_for(host, &crafting_id, &input) else {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::NoRecipe, vec![0]);
    };

    let result = matched.output;
    let out_id = game::stack_id(host, &result);
    let out_slots = MachineKind::Crafter.output_slots();
    if !game::can_fit_in_slots(host, &entity.items, out_slots, out_id, result.count()) {
        return (false, MachineStatus::OutputFull, vec![progress]);
    }
    if !energy.consume(fuel_usage) {
        return (false, MachineStatus::NoFuel, vec![progress]);
    }

    progress += 1;
    if progress >= op_time {
        progress = 0;
        let mut remainders = matched.remainders.into_iter();
        for i in 0..9 {
            let rem = remainders.next().flatten();
            game::shrink_slot_with_remainder(&mut entity.items, i, rem);
        }
        game::insert_into_slots(host, &mut entity.items, out_slots, out_id, result.count());
    }

    game::set_nbt_int(&mut entity.nbt, "Progress", progress);
    (true, MachineStatus::Running, vec![progress])
}

fn tick_enchanternator(
    host: &dyn ServerHost,
    entity: &mut ModBlockEntityView<'_>,
    energy: &mut EnergyBuffer,
    op_time: i32,
    fuel_usage: i32,
) -> (bool, MachineStatus, Vec<i32>) {
    let mut progress = game::nbt_int(&entity.nbt, "Progress");
    let level = if entity.nbt.get(&"SelectedLevel".into()).is_some() {
        rules::clamp_enchanternator_level_with_off(game::nbt_int(&entity.nbt, "SelectedLevel"))
    } else {
        1
    };
    game::set_nbt_int(&mut entity.nbt, "SelectedLevel", level);

    // Upstream Enchanternator pauses when selectedLevel == 0.
    if level <= 0 {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::Idle, vec![0, 0]);
    }

    // Soft-dependency lookup: if Mystical Agriculture's enchanter recipes aren't installed, stay idle.
    let recipes = host.recipes_of_type(MA_ENCHANTER_TYPE);
    if recipes.is_empty() {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::NoRecipe, vec![0, level]);
    }

    if entity.items[0].is_none() || entity.items[1].is_none() || entity.items[2].is_none() {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::Idle, vec![0, level]);
    }

    if !energy.consume(fuel_usage) {
        return (false, MachineStatus::NoFuel, vec![progress, level]);
    }
    progress += 1;
    if progress >= op_time {
        progress = 0;
    }
    game::set_nbt_int(&mut entity.nbt, "Progress", progress);
    (true, MachineStatus::Running, vec![progress, level])
}

fn tick_altarnator(
    host: &dyn ServerHost,
    entity: &mut ModBlockEntityView<'_>,
    energy: &mut EnergyBuffer,
    op_time: i32,
    fuel_usage: i32,
    recipe_type: &str,
) -> (bool, MachineStatus, Vec<i32>) {
    let mut progress = game::nbt_int(&entity.nbt, "Progress");
    let recipes = host.recipes_of_type(recipe_type);
    if recipes.is_empty() {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::NoRecipe, vec![0]);
    }
    if (0..9).all(|i| entity.items[i].is_none()) {
        game::set_nbt_int(&mut entity.nbt, "Progress", 0);
        return (false, MachineStatus::Idle, vec![0]);
    }
    if !energy.consume(fuel_usage) {
        return (false, MachineStatus::NoFuel, vec![progress]);
    }
    progress += 1;
    if progress >= op_time {
        progress = 0;
    }
    game::set_nbt_int(&mut entity.nbt, "Progress", progress);
    (true, MachineStatus::Running, vec![progress])
}

/// Build the client menu screen slot layout for each machine.
pub fn machine_screen(kind: MachineKind) -> Screen {
    let mut slots = vec![None; kind.slot_count()];
    // Place upgrade slot in the top-right corner of every machine screen.
    slots[kind.upgrade_slot()] = Some([152.0, 8.0]);
    match kind {
        MachineKind::Infuser => {
            slots[0] = Some([26.0, 17.0]); // crystal
            for i in 0..6 {
                slots[1 + i] = Some([26.0 + (i as f32) * 18.0, 53.0]);
            }
            slots[7] = Some([8.0, 53.0]);  // fuel
            slots[8] = Some([134.0, 26.0]); // output
        }
        MachineKind::Farmer => {
            slots[0] = Some([30.0, 17.0]); // seeds
            slots[1] = Some([30.0, 35.0]); // soil
            slots[2] = Some([30.0, 53.0]); // crux
            slots[3] = Some([8.0, 53.0]);  // fuel
            for n in 0..9 {
                slots[4 + n] = Some([98.0 + (n % 3) as f32 * 18.0, 17.0 + (n / 3) as f32 * 18.0]);
            }
        }
        MachineKind::Fertilizer => {
            for n in 0..8 {
                slots[n] = Some([44.0 + (n % 4) as f32 * 18.0, 26.0 + (n / 4) as f32 * 18.0]);
            }
            slots[8] = Some([8.0, 53.0]); // fuel
        }
        MachineKind::Crafter
        | MachineKind::InfusionAltarnator
        | MachineKind::AwakeningAltarnator => {
            for n in 0..9 {
                slots[n] = Some([30.0 + (n % 3) as f32 * 18.0, 17.0 + (n / 3) as f32 * 18.0]);
            }
            slots[9] = Some([8.0, 53.0]);   // fuel
            slots[10] = Some([124.0, 35.0]); // output
        }
        MachineKind::Enchanternator => {
            slots[0] = Some([30.0, 35.0]);
            slots[1] = Some([48.0, 35.0]);
            slots[2] = Some([66.0, 35.0]);
            slots[3] = Some([8.0, 53.0]);   // fuel
            slots[4] = Some([124.0, 35.0]); // output
        }
    }
    Screen {
        width: 176.0,
        height: 166.0,
        slots: slots.into_iter().map(|slot| slot.map(|position| mod_api::ScreenSlot { position, no_item_icon: None })).collect(),
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
        ..Default::default()
    }
}

/// Draw energy bar, fuel flame bar, status line, and machine-specific metrics.
pub fn draw_machine_screen(
    kind: MachineKind,
    host: &dyn ClientHost,
    data: &[i32],
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
) {
    let get = |i: usize| data.get(i).copied().unwrap_or(0);
    let [ox, oy] = origin;

    // Energy bar (0..=1000 permille) along left edge.
    let energy_pm = get(0).clamp(0, 1000);
    let energy_h = (energy_pm as f32 / 1000.0) * 32.0;
    draw.fill([ox + 10.0, oy + 17.0, 12.0, 32.0], 0xFF2B2B2B);
    draw.fill([ox + 10.0, oy + 49.0 - energy_h, 12.0, energy_h], 0xFF4CD964);

    // Fuel bar (0..=1000 permille) under energy bar.
    let fuel_pm = get(1).clamp(0, 1000);
    let fuel_w = (fuel_pm as f32 / 1000.0) * 16.0;
    draw.fill([ox + 8.0, oy + 72.0, 16.0, 3.0], 0xFF3A3A3A);
    draw.fill([ox + 8.0, oy + 72.0, fuel_w, 3.0], 0xFFFF9500);

    // Status label.
    let status = MachineStatus::from_code(get(2));
    let key = status.lang_key();
    let label = host.translate(key).unwrap_or_else(|| key.to_string());
    draw.text(&label, [ox + 30.0, oy + 71.0], 0xFF404040, false);

    // Machine-specific info line and interactive button widgets.
    match kind {
        MachineKind::Infuser => {
            let selected = get(6).clamp(0, 5) as usize;
            let tier_name = EssenceTier::from_index(selected)
                .map(EssenceTier::name)
                .unwrap_or("Insanium");
            draw.text(&format!("Target: {tier_name}"), [ox + 50.0, oy + 20.0], 0xFF404040, false);
            let labels = ["I", "P", "T", "Im", "S", "In"];
            for (i, lbl) in labels.iter().enumerate() {
                let bx = ox + 28.0 + (i as f32) * 18.0;
                let by = oy + 43.0;
                let bg = if i == selected { 0xFF4CD964 } else { 0xFF555555 };
                draw.fill([bx, by, 12.0, 8.0], bg);
                draw.text(lbl, [bx + 2.0, by], 0xFFFFFFFF, false);
            }
        }
        MachineKind::Farmer => {
            let (progress, total, stage) = (get(4), get(5).max(1), get(6));
            draw.fill([ox + 58.0, oy + 38.0, 32.0, 8.0], 0xFF303030);
            let w = 32.0 * (progress.clamp(0, total) as f32 / total as f32);
            draw.fill([ox + 58.0, oy + 38.0, w, 8.0], 0xFF5AC8FA);
            draw.text(&format!("Stage {stage}"), [ox + 52.0, oy + 24.0], 0xFF404040, false);
        }
        MachineKind::Fertilizer => {
            let side = get(5).max(3);
            draw.text(&format!("Area: {side}x{side}"), [ox + 44.0, oy + 14.0], 0xFF404040, false);
        }
        MachineKind::Enchanternator => {
            let lvl = rules::clamp_enchanternator_level_with_off(get(5));
            let text = if lvl == 0 {
                "Off".to_string()
            } else {
                format!("Lv {lvl}")
            };
            draw.text(&text, [ox + 92.0, oy + 39.0], 0xFF404040, false);
            draw.fill([ox + 88.0, oy + 51.0, 12.0, 11.0], 0xFF555555);
            draw.text("-", [ox + 91.0, oy + 52.0], 0xFFFFFFFF, false);
            draw.fill([ox + 104.0, oy + 51.0, 12.0, 11.0], 0xFF555555);
            draw.text("+", [ox + 107.0, oy + 52.0], 0xFFFFFFFF, false);
        }
        _ => {}
    }
}
