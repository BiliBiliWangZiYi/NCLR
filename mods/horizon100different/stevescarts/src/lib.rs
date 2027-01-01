//! Horizon port of StevesCarts2 (`stevescarts`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon 26.4.1 host glue (BlockEntityParts, rail BlockParts, ItemParts, commands, ticks)
//! lives here and in `game.rs`.

pub mod rules;
mod game;

use game::{lock, tell};
use mod_api::*;
use rules::{
    aggregate_upgrades, block_to_chunk, find_hull, find_module, find_upgrade, fuel_value,
    module_assembling_time, strip_module_prefix, strip_ns, total_assembling_time, validate_cart,
    ActivatorConfig, AssemblerState, CartSpec, DetectorLatches, ManagerMode, ModuleType,
    ToggleAction, BLOCK_ACTIVATOR, BLOCK_ADV_DETECTOR, BLOCK_CARGO_MANAGER, BLOCK_CART_ASSEMBLER,
    BLOCK_DISTRIBUTOR, BLOCK_JUNCTION, BLOCK_LIQUID_MANAGER, CARGO_MANAGER_SLOTS,
    CART_DATA_COMPONENT, HULLS, LIQUID_MANAGER_SLOTS, LIQUID_MANAGER_TANK_CAPACITY_MB,
    LIQUID_MANAGER_TANK_COUNT, MODULAR_CART_ITEM, MODULES, UPGRADES, UPGRADE_BLOCK_IDS,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

const NEIGHBORS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Runtime state shared across hooks and parts.
#[derive(Default)]
pub struct State {
    detectors: Mutex<DetectorLatches>,
    /// Positions of placed activators and their live configs (kept in sync with block entities).
    activators: Mutex<BTreeMap<[i32; 3], ActivatorConfig>>,
    /// Active modular carts tracked by entity id (populated on deploy).
    active_carts: Mutex<HashMap<u32, CartSpec>>,
    /// Last known position of each tracked cart (used to match `vehicle_destroy`).
    cart_positions: Mutex<HashMap<u32, [f64; 3]>>,
    /// Cached summary of ticking assemblers seen.
    assembler_positions: Mutex<BTreeMap<[i32; 3], String>>,
    /// Last toggle tick cooldown per (cart_entity_id, activator_pos).
    toggle_cooldowns: Mutex<HashMap<(u32, [i32; 3]), u32>>,
    /// Registered chunk loader ticket controller for `module_chunk_loader` carts.
    chunk_loader_controller: Mutex<Option<TicketController>>,
    /// Forced chunk currently held per tracked cart entity id.
    cart_tickets: Mutex<HashMap<u32, [i32; 2]>>,
    tick_counter: Mutex<u32>,
}

#[derive(Default)]
pub struct Stevescarts {
    state: Arc<State>,
}

// ---------------------------------------------------------------------------
// Assembler NBT helpers
// ---------------------------------------------------------------------------

fn load_assembler(nbt: &Compound) -> AssemblerState {
    let mut a = AssemblerState::default();
    if let Some(h) = game::nbt_str(nbt, "Hull") {
        if !h.is_empty() {
            a.hull = Some(h);
        }
    }
    if let Some(raw_mods) = game::nbt_str(nbt, "Modules") {
        a.modules = raw_mods
            .split(',')
            .filter(|s| !s.is_empty() && find_module(s).is_some())
            .map(|s| strip_module_prefix(s).to_string())
            .collect();
    }
    a.fuel = game::nbt_f32(nbt, "Fuel").unwrap_or(0.0);
    a.max_assembling_time = game::nbt_i32(nbt, "MaxTime").unwrap_or(0);
    a.current_assembling_time = game::nbt_f32(nbt, "CurTime").unwrap_or(0.0);
    a.is_assembling = game::nbt_i32(nbt, "Assembling").unwrap_or(0) != 0;
    if let Some(out) = game::nbt_str(nbt, "OutputCart") {
        if !out.is_empty() {
            a.output_ready = CartSpec::decode(&out);
        }
    }
    a
}

fn save_assembler(nbt: &mut Compound, a: &AssemblerState) {
    nbt.insert("Hull".into(), Tag::String(a.hull.as_deref().unwrap_or("").into()));
    nbt.insert("Modules".into(), Tag::String(a.modules.join(",").as_str().into()));
    nbt.insert("Fuel".into(), Tag::Float(a.fuel.to_bits()));
    nbt.insert("MaxTime".into(), Tag::Int(a.max_assembling_time));
    nbt.insert("CurTime".into(), Tag::Float(a.current_assembling_time.to_bits()));
    nbt.insert("Assembling".into(), Tag::Byte(if a.is_assembling { 1 } else { 0 }));
    let out = a.output_ready.as_ref().map(CartSpec::encode).unwrap_or_default();
    nbt.insert("OutputCart".into(), Tag::String(out.as_str().into()));
}

fn scan_adjacent_upgrades(host: &dyn Host, pos: [i32; 3]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for d in NEIGHBORS {
        let p = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        let name = game::block_name_at(host, p);
        if let Some(up) = find_upgrade(name) {
            found.push(up.id);
        }
    }
    found
}

fn make_cart_stack(host: &dyn Host, spec: &CartSpec) -> Option<ItemStack> {
    let mut stack = game::make_stack(host, MODULAR_CART_ITEM, 1)?;
    game::set_str_component(&mut stack, CART_DATA_COMPONENT, spec.encode());
    Some(stack)
}

fn format_cart_summary(spec: &CartSpec) -> String {
    let cap = spec.hull_def().map(|h| h.capacity).unwrap_or(0);
    let mods = if spec.modules.is_empty() {
        "none".to_string()
    } else {
        spec.modules
            .iter()
            .map(|m| {
                if spec.disabled_modules.contains(m) {
                    format!("{m}[off]")
                } else {
                    m.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "Cart[hull={}, cost={}/{}, fuel={}, speed={:.2}x, modules={}]",
        spec.hull,
        spec.total_cost(),
        cap,
        spec.fuel,
        spec.speed_multiplier(),
        mods
    )
}

fn set_cart_chunk_ticket(
    state: &State,
    host: &mut dyn ServerHost,
    eid: u32,
    new_chunk: Option<[i32; 2]>,
) {
    let Some(ctrl) = *lock(&state.chunk_loader_controller) else {
        return;
    };
    let Some(level) = game::current_level(&*host) else {
        return;
    };
    let prev = lock(&state.cart_tickets).get(&eid).copied();
    if prev == new_chunk {
        return;
    }
    let owner = TicketOwner::Entity(u128::from(eid));
    if let Some(old_c) = prev {
        if let Some(chunk_ref) = host.chunk(level, old_c) {
            let _ = chunk_ref.set_mod_forced(host, ctrl, owner, false, false);
        }
        lock(&state.cart_tickets).remove(&eid);
    }
    if let Some(nc) = new_chunk {
        if let Some(chunk_ref) = host.chunk(level, nc) {
            if chunk_ref.set_mod_forced(host, ctrl, owner, true, false) {
                lock(&state.cart_tickets).insert(eid, nc);
            }
        }
    }
}

fn make_container(slots: usize) -> ModContainer {
    ModContainer { facing: None,
        slots,
        faces: std::array::from_fn(|_| (0..slots).collect()),
        inputs: (0..slots).collect(),
        outputs: (0..slots).collect(),
        menu: None,
    }
}

fn make_liquid_tanks() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![LIQUID_MANAGER_TANK_CAPACITY_MB; LIQUID_MANAGER_TANK_COUNT];
    tanks.faces = std::array::from_fn(|_| (0..LIQUID_MANAGER_TANK_COUNT).collect());
    tanks.inputs = (0..LIQUID_MANAGER_TANK_COUNT).collect();
    tanks.outputs = (0..LIQUID_MANAGER_TANK_COUNT).collect();
    tanks
}

// ---------------------------------------------------------------------------
// BlockEntityParts (attach ONLY via r.block_entity_part — never also block_part!)
// ---------------------------------------------------------------------------

struct CartAssemblerPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CartAssemblerPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let hand = event.click.hand;
        let held = game::living(&*host, player)?.hand_item(&*host, hand)?;
        let item_id = game::stack_id(&*host, &held);
        let upgrades_list = scan_adjacent_upgrades(&*host, pos);
        let upgrades = aggregate_upgrades(upgrades_list.iter().copied());
        let mut nbt = game::read_be_nbt(&*host, pos).unwrap_or_default();
        let mut state = load_assembler(&nbt);

        if let Some(hull) = find_hull(item_id) {
            if state.hull.is_none() && !state.is_assembling && state.output_ready.is_none() {
                state.hull = Some(hull.id.into());
                save_assembler(&mut nbt, &state);
                let _ = game::write_be_nbt(host, pos, nbt);
                game::consume_one(host, player, hand);
                tell(host, player, format!("Loaded hull {} into Cart Assembler.", hull.id));
                return Some(InteractionResult::Success);
            }
            tell(host, player, "Cart Assembler already has a hull or finished cart.");
            return Some(InteractionResult::Consume);
        }

        if let Some(mdef) = find_module(item_id) {
            if state.hull.is_none() {
                tell(host, player, "Insert a cart hull first.");
                return Some(InteractionResult::Consume);
            }
            if state.is_assembling {
                tell(host, player, "Cannot add modules while assembling.");
                return Some(InteractionResult::Consume);
            }
            let mut next_mods = state.modules.clone();
            next_mods.push(mdef.id.into());
            match validate_cart(state.hull.as_deref().unwrap_or(""), &next_mods) {
                Ok(_) => {
                    state.modules = next_mods;
                    save_assembler(&mut nbt, &state);
                    let _ = game::write_be_nbt(host, pos, nbt);
                    game::consume_one(host, player, hand);
                    tell(host, player, format!("Added module {} (cost {}).", mdef.id, mdef.cost));
                    return Some(InteractionResult::Success);
                }
                Err(errs) => {
                    let msg = errs.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
                    tell(host, player, format!("Invalid module: {msg}"));
                    return Some(InteractionResult::Consume);
                }
            }
        }

        let fv = fuel_value(item_id, upgrades.allows_combustion, upgrades.allows_thermal);
        if fv > 0 {
            let added = state.add_fuel(fv, &upgrades);
            if added > 0 {
                save_assembler(&mut nbt, &state);
                let _ = game::write_be_nbt(host, pos, nbt);
                game::consume_one(host, player, hand);
                tell(
                    host,
                    player,
                    format!(
                        "Fueled Cart Assembler (+{added}, now {:.0}/{}).",
                        state.fuel, upgrades.max_fuel_level
                    ),
                );
                return Some(InteractionResult::Success);
            }
            tell(host, player, "Cart Assembler fuel tank is full.");
            return Some(InteractionResult::Consume);
        }

        None
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let upgrades_list = scan_adjacent_upgrades(&*host, pos);
        let upgrades = aggregate_upgrades(upgrades_list.iter().copied());
        let mut nbt = game::read_be_nbt(&*host, pos).unwrap_or_default();
        let mut state = load_assembler(&nbt);

        if let Some(spec) = state.output_ready.take() {
            if let Some(stack) = make_cart_stack(&*host, &spec) {
                let _ = game::give(host, player, stack);
            }
            save_assembler(&mut nbt, &state);
            let _ = game::write_be_nbt(host, pos, nbt);
            tell(host, player, format!("Collected {}", format_cart_summary(&spec)));
            return Some(InteractionResult::Success);
        }

        if state.hull.is_some() && !state.is_assembling {
            match state.start_assembly(&upgrades) {
                Ok(ticks) => {
                    save_assembler(&mut nbt, &state);
                    let _ = game::write_be_nbt(host, pos, nbt);
                    tell(
                        host,
                        player,
                        format!(
                            "Started assembling ({ticks} ticks, eff {:.2}x, fuel/t {:.2}, upgrades={}).",
                            upgrades.efficiency,
                            upgrades.fuel_cost,
                            upgrades_list.len()
                        ),
                    );
                    return Some(InteractionResult::Success);
                }
                Err(errs) => {
                    let msg = errs.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
                    tell(host, player, format!("Cannot assemble: {msg}"));
                    return Some(InteractionResult::Consume);
                }
            }
        }

        tell(
            host,
            player,
            format!(
                "Cart Assembler [hull={}, mods={}, fuel={:.0}/{}, progress={:.0}%, upgrades={}]",
                state.hull.as_deref().unwrap_or("none"),
                state.modules.len(),
                state.fuel,
                upgrades.max_fuel_level,
                state.progress_pct(),
                upgrades_list.len()
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CartAssemblerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let upgrades_list = scan_adjacent_upgrades(&*host, pos);
        let upgrades = aggregate_upgrades(upgrades_list.iter().copied());
        let mut state = load_assembler(&event.entity.nbt);
        let was_assembling = state.is_assembling;
        let has_solar_gain = upgrades.has_solar && state.fuel < upgrades.max_fuel_level as f32;
        if !was_assembling && !has_solar_gain {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let daytime_sky = game::is_day(&*host);
        let _completed = state.tick(&upgrades, daytime_sky);
        save_assembler(&mut event.entity.nbt, &state);
        let summary = format!(
            "hull={} mods={} fuel={:.0}/{} prog={:.0}%{}",
            state.hull.as_deref().unwrap_or("none"),
            state.modules.len(),
            state.fuel,
            upgrades.max_fuel_level,
            state.progress_pct(),
            if state.output_ready.is_some() { " READY" } else { "" }
        );
        lock(&self.0.assembler_positions).insert(pos, summary);
    }
}

struct CargoManagerPart;

#[mod_api::horizon_part]
impl BlockPart for CargoManagerPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let mut nbt = game::read_be_nbt(&*host, pos).unwrap_or_default();
        let mode = ManagerMode::parse(&game::nbt_str(&nbt, "Mode").unwrap_or_default()).next();
        nbt.insert("Mode".into(), Tag::String(mode.as_str().into()));
        let _ = game::write_be_nbt(host, pos, nbt);
        tell(
            host,
            event.click.player,
            format!("Cargo Manager mode: {} ({} slots)", mode.as_str(), CARGO_MANAGER_SLOTS),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CargoManagerPart {}

struct LiquidManagerPart;

#[mod_api::horizon_part]
impl BlockPart for LiquidManagerPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let mut nbt = game::read_be_nbt(&*host, pos).unwrap_or_default();
        let mode = ManagerMode::parse(&game::nbt_str(&nbt, "Mode").unwrap_or_default()).next();
        nbt.insert("Mode".into(), Tag::String(mode.as_str().into()));
        let _ = game::write_be_nbt(host, pos, nbt);
        tell(
            host,
            event.click.player,
            format!(
                "Liquid Manager mode: {} ({}x{} mB tanks, {} slots)",
                mode.as_str(),
                LIQUID_MANAGER_TANK_COUNT,
                LIQUID_MANAGER_TANK_CAPACITY_MB,
                LIQUID_MANAGER_SLOTS
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for LiquidManagerPart {}

struct DistributorPart;

#[mod_api::horizon_part]
impl BlockPart for DistributorPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let mut nbt = game::read_be_nbt(&*host, pos).unwrap_or_default();
        let mode = ManagerMode::parse(&game::nbt_str(&nbt, "Mode").unwrap_or_default()).next();
        nbt.insert("Mode".into(), Tag::String(mode.as_str().into()));
        let _ = game::write_be_nbt(host, pos, nbt);
        tell(host, event.click.player, format!("External Distributor mode: {}", mode.as_str()));
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for DistributorPart {}

struct ActivatorPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ActivatorPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let mut nbt = game::read_be_nbt(&*host, pos).unwrap_or_default();
        let mut cfg = ActivatorConfig {
            category: game::nbt_str(&nbt, "Category")
                .and_then(|s| ModuleType::parse(&s))
                .unwrap_or(ModuleType::Tool),
            action: ToggleAction::parse(&game::nbt_str(&nbt, "Action").unwrap_or_default()),
        };
        if game::is_sneaking(&*host, player) {
            cfg.cycle_action();
        } else {
            cfg.cycle_category();
        }
        nbt.insert("Category".into(), Tag::String(cfg.category.as_str().into()));
        nbt.insert("Action".into(), Tag::String(cfg.action.as_str().into()));
        let _ = game::write_be_nbt(host, pos, nbt);
        lock(&self.0.activators).insert(pos, cfg);
        tell(
            host,
            player,
            format!(
                "Module Toggler: {} -> {} (sneak-click to change action)",
                cfg.category.as_str(),
                cfg.action.as_str()
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ActivatorPart {}

struct UpgradePart;

#[mod_api::horizon_part]
impl BlockPart for UpgradePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let name = game::block_name_at(&*host, pos);
        if let Some(u) = find_upgrade(name) {
            tell(
                host,
                event.click.player,
                format!(
                    "Upgrade {} [fuel_cap={:+}, eff={:+.2}, fuel_cost={:+.2}, time={:+}, removed={:+}]",
                    u.id, u.fuel_capacity, u.work_efficiency, u.fuel_cost, u.time_flat, u.time_flat_removed
                ),
            );
            return Some(InteractionResult::Success);
        }
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for UpgradePart {}

// ---------------------------------------------------------------------------
// Rail BlockParts (Junction Rail & Advanced Detector Rail)
// ---------------------------------------------------------------------------

struct JunctionRailPart;

#[mod_api::horizon_part]
impl BlockPart for JunctionRailPart {
    fn rail_flexible(&self, _level: &dyn LevelHost, event: &mut RailFlexibleEvent) {
        event.flexible = false;
    }

    fn rail_can_make_slopes(&self, _level: &dyn LevelHost, event: &mut RailCanMakeSlopesEvent) {
        event.can = false;
    }

    fn rail_valid_shape(&self, _level: &dyn LevelHost, event: &mut RailValidShapeEvent) {
        event.valid = matches!(event.shape, RailShape::NorthSouth | RailShape::EastWest);
    }

    fn rail_direction(&self, _host: LevelSide<'_>, event: &mut RailDirectionEvent<'_>) {
        // Note: Horizon 0342a42 passes `LevelSide` (`&dyn LevelHost`) rather than `&dyn Host`,
        // so `event.cart.velocity(...)` / `position(...)` cannot be read inside `rail_direction`.
        // Keep the stored straight-axis shape (see `rules::junction_axis` & STATUS.json gaps).
        let _ = event.shape;
    }
}

struct AdvDetectorRailPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for AdvDetectorRailPart {
    fn rail_flexible(&self, _level: &dyn LevelHost, event: &mut RailFlexibleEvent) {
        event.flexible = false;
    }

    fn rail_can_make_slopes(&self, _level: &dyn LevelHost, event: &mut RailCanMakeSlopesEvent) {
        event.can = false;
    }

    fn rail_valid_shape(&self, _level: &dyn LevelHost, event: &mut RailValidShapeEvent) {
        event.valid = matches!(event.shape, RailShape::NorthSouth | RailShape::EastWest);
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn minecart_pass(&self, host: &mut dyn ServerHost, event: &mut MinecartPassEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let newly = lock(&self.0.detectors).trigger(pos);
        if newly {
            game::update_neighbors(host, pos);
        }
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.signal = lock(&self.0.detectors).signal(pos);
    }
}

// ---------------------------------------------------------------------------
// Modular Cart ItemPart
// ---------------------------------------------------------------------------

struct ModularCartItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for ModularCartItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let pos = event.pos;
        let block = game::block_name_at(&*host, pos);
        let is_rail = matches!(
            block,
            "minecraft:rail"
                | "minecraft:powered_rail"
                | "minecraft:detector_rail"
                | "minecraft:activator_rail"
                | BLOCK_JUNCTION
                | BLOCK_ADV_DETECTOR
        );
        let spec = game::get_str_component(event.stack, CART_DATA_COMPONENT)
            .and_then(|s| CartSpec::decode(&s))
            .unwrap_or_else(|| CartSpec::empty("standard_hull").expect("standard_hull exists"));

        if !is_rail {
            tell(host, event.player, format_cart_summary(&spec));
            return Some(InteractionResult::Consume);
        }

        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.1, f64::from(pos[2]) + 0.5];
        let dim = host.dimension();
        if let Some(eid) = host.summon(dim, "minecraft:minecart", at, Compound::new()) {
            let has_loader = spec.has_chunk_loader();
            lock(&self.0.active_carts).insert(eid, spec.clone());
            lock(&self.0.cart_positions).insert(eid, at);
            if has_loader {
                set_cart_chunk_ticket(&self.0, host, eid, Some(block_to_chunk(pos[0], pos[2])));
            }
            game::consume_one(host, event.player, event.hand);
            tell(host, event.player, format!("Deployed {}", format_cart_summary(&spec)));
            return Some(InteractionResult::Success);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

const COMMANDS: &[&str] = &[
    "stevescarts status",
    "stevescarts modules",
    "stevescarts upgrades",
    "stevescarts cart give <hull:id>",
    "stevescarts cart inspect",
    "stevescarts cart add <module:id>",
    "stevescarts cart remove <module:id>",
    "stevescarts assembler status",
    "stevescarts sim <hull:id> <upgrades:integer>",
];

fn arg_id(cmd: &CommandInvocation, name: &str) -> Option<String> {
    cmd.arguments.iter().find(|a| a.name == name).and_then(|a| match &a.value {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    })
}

fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    cmd.arguments.iter().find(|a| a.name == name).and_then(|a| match a.value {
        CommandArgumentValue::Integer(v) => Some(v),
        _ => None,
    })
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"stevescarts") {
        return None;
    }
    let player_uuid = match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    };

    let msg = match words.as_slice() {
        ["stevescarts", "status"] => {
            let det = lock(&state.detectors).active_count();
            let carts = lock(&state.active_carts).len();
            let asms = lock(&state.assembler_positions).len();
            let tickets = lock(&state.cart_tickets).len();
            format!(
                "StevesCarts2 active: {} hulls, {} modules, {} upgrades | assemblers={asms}, carts={carts}, active_detectors={det}, chunk_tickets={tickets}",
                HULLS.len(),
                MODULES.len(),
                UPGRADES.len()
            )
        }
        ["stevescarts", "modules"] => {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for m in MODULES {
                *counts.entry(m.kind.as_str()).or_default() += 1;
            }
            let summary = counts
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("Modules ({}): {summary}", MODULES.len())
        }
        ["stevescarts", "upgrades"] => {
            let ids = UPGRADES.iter().map(|u| strip_ns(u.id)).collect::<Vec<_>>().join(", ");
            format!("Upgrades ({}): {ids}", UPGRADES.len())
        }
        ["stevescarts", "assembler", "status"] => {
            let map = lock(&state.assembler_positions);
            if map.is_empty() {
                "No active Cart Assemblers tracked yet.".to_string()
            } else {
                let lines = map
                    .iter()
                    .map(|(p, s)| format!("({}, {}, {}): {s}", p[0], p[1], p[2]))
                    .collect::<Vec<_>>()
                    .join(" | ");
                format!("Assemblers ({}): {lines}", map.len())
            }
        }
        ["stevescarts", "sim"] => {
            let hull_raw = arg_id(cmd, "hull").unwrap_or_else(|| "standard_hull".into());
            let count = arg_int(cmd, "upgrades").unwrap_or(0).clamp(0, 16) as usize;
            let Some(hull) = find_hull(&hull_raw) else {
                return Some(format!("Unknown hull: {hull_raw}"));
            };
            let up_ids: Vec<&str> = (0..count).map(|_| "upgrade_batteries").collect();
            let totals = aggregate_upgrades(up_ids);
            let sample_time = total_assembling_time(&[15, 10], &[], &totals);
            format!(
                "Sim hull={} cap={} max_fuel={} eff={:.2}x fuel_cost={:.2} sample_time={sample_time}t (cost10={}t)",
                hull.id,
                hull.capacity,
                totals.max_fuel_level,
                totals.efficiency,
                totals.fuel_cost,
                module_assembling_time(10, totals.time_decreased_kept)
            )
        }
        ["stevescarts", "cart", "give"] => {
            let Some(uuid) = player_uuid else {
                return Some("Player required for cart give.".into());
            };
            let hull_raw = arg_id(cmd, "hull").unwrap_or_else(|| "standard_hull".into());
            let spec = match CartSpec::empty(&hull_raw) {
                Ok(s) => s,
                Err(e) => return Some(format!("Invalid hull: {e}")),
            };
            if let Some(stack) = make_cart_stack(&*host, &spec) {
                let _ = game::give(host, uuid, stack);
                format!("Gave {}", format_cart_summary(&spec))
            } else {
                "Failed to create modularcart item.".into()
            }
        }
        ["stevescarts", "cart", "inspect"] => {
            let Some(uuid) = player_uuid else {
                return Some("Player required for cart inspect.".into());
            };
            let Some(liv) = game::living(&*host, uuid) else {
                return Some("No player entity.".into());
            };
            let Some(held) = liv.hand_item(&*host, Hand::Main) else {
                return Some("Hold a modularcart in your main hand.".into());
            };
            if game::stack_id(&*host, &held) != MODULAR_CART_ITEM {
                return Some("Hold a stevescarts:modularcart in your main hand.".into());
            }
            let spec = game::get_str_component(&held, CART_DATA_COMPONENT)
                .and_then(|s| CartSpec::decode(&s))
                .unwrap_or_else(|| CartSpec::empty("standard_hull").expect("standard_hull"));
            format_cart_summary(&spec)
        }
        ["stevescarts", "cart", "add"] => {
            let Some(uuid) = player_uuid else {
                return Some("Player required for cart add.".into());
            };
            let Some(mod_raw) = arg_id(cmd, "module") else {
                return Some("Missing module id.".into());
            };
            let Some(liv) = game::living(&*host, uuid) else {
                return Some("No player entity.".into());
            };
            let Some(mut held) = liv.hand_item(&*host, Hand::Main) else {
                return Some("Hold a modularcart in your main hand.".into());
            };
            if game::stack_id(&*host, &held) != MODULAR_CART_ITEM {
                return Some("Hold a stevescarts:modularcart in your main hand.".into());
            }
            let mut spec = game::get_str_component(&held, CART_DATA_COMPONENT)
                .and_then(|s| CartSpec::decode(&s))
                .unwrap_or_else(|| CartSpec::empty("standard_hull").expect("standard_hull"));
            let mut next = spec.modules.clone();
            next.push(strip_module_prefix(&mod_raw).to_string());
            match validate_cart(&spec.hull, &next) {
                Ok(validated) => {
                    spec.modules = validated.modules;
                    game::set_str_component(&mut held, CART_DATA_COMPONENT, spec.encode());
                    let _ = liv.set_hand_item(host, Hand::Main, Some(held));
                    format!("Updated {}", format_cart_summary(&spec))
                }
                Err(errs) => {
                    let msg = errs.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
                    format!("Cannot add module: {msg}")
                }
            }
        }
        ["stevescarts", "cart", "remove"] => {
            let Some(uuid) = player_uuid else {
                return Some("Player required for cart remove.".into());
            };
            let Some(mod_raw) = arg_id(cmd, "module") else {
                return Some("Missing module id.".into());
            };
            let bare = strip_module_prefix(&mod_raw);
            let Some(liv) = game::living(&*host, uuid) else {
                return Some("No player entity.".into());
            };
            let Some(mut held) = liv.hand_item(&*host, Hand::Main) else {
                return Some("Hold a modularcart in your main hand.".into());
            };
            if game::stack_id(&*host, &held) != MODULAR_CART_ITEM {
                return Some("Hold a stevescarts:modularcart in your main hand.".into());
            }
            let mut spec = game::get_str_component(&held, CART_DATA_COMPONENT)
                .and_then(|s| CartSpec::decode(&s))
                .unwrap_or_else(|| CartSpec::empty("standard_hull").expect("standard_hull"));
            let before = spec.modules.len();
            spec.modules.retain(|m| m != bare);
            spec.disabled_modules.remove(bare);
            if spec.modules.len() == before {
                format!("Module {bare} is not installed on this cart.")
            } else {
                game::set_str_component(&mut held, CART_DATA_COMPONENT, spec.encode());
                let _ = liv.set_hand_item(host, Hand::Main, Some(held));
                format!("Removed {bare}. {}", format_cart_summary(&spec))
            }
        }
        _ => return None,
    };

    Some(msg)
}

// ---------------------------------------------------------------------------
// Horizon Hooks
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for Stevescarts {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Chunk-loader ticket controller for carts carrying `module_chunk_loader`.
        let ctrl = r.register_ticket_controller("chunk_loader", true);
        *lock(&s.chunk_loader_controller) = Some(ctrl);

        // Block entities (attach BlockEntityPart ONLY — never also block_part with the same struct).
        let asm = r.block_entity_type("cart_assembler").blocks(&[BLOCK_CART_ASSEMBLER]).build();
        let cargo = r.block_entity_type("cargo_manager").blocks(&[BLOCK_CARGO_MANAGER]).build();
        let liquid = r.block_entity_type("liquid_manager").blocks(&[BLOCK_LIQUID_MANAGER]).build();
        let dist = r.block_entity_type("external_distributor").blocks(&[BLOCK_DISTRIBUTOR]).build();
        let act = r.block_entity_type("module_toggler").blocks(&[BLOCK_ACTIVATOR]).build();
        let upg = r.block_entity_type("upgrade").blocks(UPGRADE_BLOCK_IDS).build();

        let _ = r.block_entity_part(&asm, CartAssemblerPart(s.clone()));
        let _ = r.block_entity_part(&cargo, CargoManagerPart);
        let _ = r.block_entity_part(&liquid, LiquidManagerPart);
        let _ = r.block_entity_part(&dist, DistributorPart);
        let _ = r.block_entity_part(&act, ActivatorPart(s.clone()));
        let _ = r.block_entity_part(&upg, UpgradePart);

        // Upstream-accurate container & fluid capabilities.
        let cargo_block = r.block_key(BLOCK_CARGO_MANAGER);
        r.block_container(&cargo_block, make_container(CARGO_MANAGER_SLOTS));

        let liquid_block = r.block_key(BLOCK_LIQUID_MANAGER);
        r.block_container(&liquid_block, make_container(LIQUID_MANAGER_SLOTS));
        r.block_fluids(&liquid_block, make_liquid_tanks());

        // Rails (no block entities -> block_part directly).
        let junction = r.block_key(BLOCK_JUNCTION);
        r.block_part(junction, JunctionRailPart);
        let detector = r.block_key(BLOCK_ADV_DETECTOR);
        r.block_part(detector, AdvDetectorRailPart(s.clone()));

        // Modular cart item.
        let cart_item = r.item_key(MODULAR_CART_ITEM);
        r.item_part(cart_item, ModularCartItemPart(s.clone()));
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(CART_DATA_COMPONENT.into());
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let tick = {
            let mut t = lock(&self.state.tick_counter);
            *t = t.wrapping_add(1);
            *t
        };

        let expired = lock(&self.state.detectors).tick();
        for pos in expired {
            game::update_neighbors(host, pos);
        }

        // Periodic cart solar recharge & fuel drain (once per second).
        if tick % 20 == 0 {
            let day = game::is_day(&*host);
            let mut carts = lock(&self.state.active_carts);
            for spec in carts.values_mut() {
                if day {
                    let solar = spec.solar_output();
                    if solar > 0 {
                        spec.fuel = spec.fuel.saturating_add(solar).min(200_000);
                    }
                }
                let drain = spec.engine_fuel_drain_per_tick();
                if drain > 0 {
                    spec.fuel = spec.fuel.saturating_sub(drain);
                }
            }
        }
    }

    fn vehicle_moved(&self, host: &mut dyn ServerHost, event: &mut VehicleMovedEvent<'_>) {
        if !event.kind.contains("minecart") {
            return;
        }
        let rail_pos = [
            event.to[0].floor() as i32,
            event.to[1].floor() as i32,
            event.to[2].floor() as i32,
        ];
        // Note: Horizon 0342a42 VehicleMovedEvent does not carry the entity id,
        // so we match tracked carts by proximity to `event.from` / `event.to`.
        let matched_eid = {
            let positions = lock(&self.state.cart_positions);
            positions
                .iter()
                .find(|(_, p)| {
                    let dx = p[0] - event.from[0];
                    let dy = p[1] - event.from[1];
                    let dz = p[2] - event.from[2];
                    dx * dx + dy * dy + dz * dz < 4.0
                })
                .map(|(&eid, _)| eid)
        };
        if let Some(eid) = matched_eid {
            lock(&self.state.cart_positions).insert(eid, event.to);
            let wants_chunk = {
                let carts = lock(&self.state.active_carts);
                carts.get(&eid).is_some_and(CartSpec::has_chunk_loader)
            };
            let new_chunk = if wants_chunk {
                Some(block_to_chunk(rail_pos[0], rail_pos[2]))
            } else {
                None
            };
            set_cart_chunk_ticket(&self.state, host, eid, new_chunk);
        }

        // Apply adjacent Module Toggler rules when a tracked modular cart moves past.
        let tick = *lock(&self.state.tick_counter);
        let activators: Vec<([i32; 3], ActivatorConfig)> = {
            let acts = lock(&self.state.activators);
            NEIGHBORS
                .iter()
                .filter_map(|d| {
                    let p = [rail_pos[0] + d[0], rail_pos[1] + d[1], rail_pos[2] + d[2]];
                    acts.get(&p).copied().map(|cfg| (p, cfg))
                })
                .collect()
        };
        if activators.is_empty() {
            return;
        }
        let mut carts = lock(&self.state.active_carts);
        let mut cd = lock(&self.state.toggle_cooldowns);
        let mut ticket_updates = Vec::new();
        for (&eid, spec) in carts.iter_mut() {
            if matched_eid.is_some_and(|m| m != eid) {
                continue;
            }
            for &(apos, cfg) in &activators {
                let key = (eid, apos);
                if cd.get(&key).copied().is_some_and(|last| tick.wrapping_sub(last) < 40) {
                    continue;
                }
                if spec.apply_toggle(cfg.category, cfg.action) > 0 {
                    cd.insert(key, tick);
                    let chunk = if spec.has_chunk_loader() {
                        Some(block_to_chunk(rail_pos[0], rail_pos[2]))
                    } else {
                        None
                    };
                    ticket_updates.push((eid, chunk));
                }
            }
        }
        drop(carts);
        drop(cd);
        for (eid, chunk) in ticket_updates {
            set_cart_chunk_ticket(&self.state, host, eid, chunk);
        }
    }

    fn vehicle_destroy(&self, host: &mut dyn ServerHost, event: &mut VehicleDestroyEvent<'_>) {
        if !event.kind.contains("minecart") {
            return;
        }
        // Match tracked cart nearest `event.pos` (VehicleDestroyEvent has no entity id in 0342a42).
        let removed_eid = {
            let positions = lock(&self.state.cart_positions);
            positions
                .iter()
                .filter_map(|(&eid, p)| {
                    let dx = p[0] - event.pos[0];
                    let dy = p[1] - event.pos[1];
                    let dz = p[2] - event.pos[2];
                    let d2 = dx * dx + dy * dy + dz * dz;
                    (d2 < 2.25).then_some((eid, d2))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(eid, _)| eid)
        };
        if let Some(eid) = removed_eid {
            lock(&self.state.active_carts).remove(&eid);
            lock(&self.state.cart_positions).remove(&eid);
            lock(&self.state.toggle_cooldowns).retain(|(id, _), _| *id != eid);
            set_cart_chunk_ticket(&self.state, host, eid, None);
        }
    }

    fn validate_tickets(&self, _host: &mut dyn ServerHost, event: &mut ValidateTicketsEvent<'_>) {
        // Release stale entity tickets for carts not currently tracked in memory after reload.
        let active = lock(&self.state.active_carts);
        for (uuid, _set) in event.validation.entity_tickets() {
            let eid = uuid as u32;
            if !active.contains_key(&eid) {
                event.validation.remove_entity_tickets(uuid);
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.state, host, event.source, event.command) {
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
        let entries = vec![ModEntry::new("stevescarts", Box::new(Stevescarts::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_inst = Stevescarts::default();
            let mut cmds = Vec::new();
            let mut ev = RegisterCommandsEvent { commands: &mut cmds };
            mod_inst.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), COMMANDS.len());
            assert!(rules::is_valid_id("stevescarts"));
        });
    }

    #[test]
    fn container_and_fluid_specs_match_upstream() {
        let cargo = make_container(CARGO_MANAGER_SLOTS);
        assert_eq!(cargo.slots, 60);
        assert_eq!(cargo.inputs.len(), 60);
        assert_eq!(cargo.outputs.len(), 60);

        let liquid_items = make_container(LIQUID_MANAGER_SLOTS);
        assert_eq!(liquid_items.slots, 12);

        let liquid_tanks = make_liquid_tanks();
        assert_eq!(liquid_tanks.tanks, vec![32_000, 32_000, 32_000, 32_000]);
        assert_eq!(liquid_tanks.inputs, vec![0, 1, 2, 3]);
        assert_eq!(liquid_tanks.outputs, vec![0, 1, 2, 3]);
    }

    #[test]
    fn commands_report_real_counts_and_sim_math() {
        let mod_inst = Stevescarts::default();
        let mut host = FakeHost::new();
        let src = CommandSource::Console { permission: PermissionLevel::Owners };
        let dim = DimensionKey::OVERWORLD;
        let origin = [0.0, 64.0, 0.0];

        let status_cmd = CommandInvocation::new(
            vec!["stevescarts".into(), "status".into()],
            vec![],
            dim.clone(),
            origin,
        );
        let out = run_command(&mod_inst.state, &mut host, &src, &status_cmd).unwrap();
        assert!(out.contains("7 hulls"));
        assert!(out.contains("76 modules"));
        assert!(out.contains("20 upgrades"));

        let mods_cmd = CommandInvocation::new(
            vec!["stevescarts".into(), "modules".into()],
            vec![],
            dim.clone(),
            origin,
        );
        let out = run_command(&mod_inst.state, &mut host, &src, &mods_cmd).unwrap();
        assert!(out.contains("Modules (76):"));

        let up_cmd = CommandInvocation::new(
            vec!["stevescarts".into(), "upgrades".into()],
            vec![],
            dim.clone(),
            origin,
        );
        let out = run_command(&mod_inst.state, &mut host, &src, &up_cmd).unwrap();
        assert!(out.contains("Upgrades (20):"));
        assert!(out.contains("upgrade_batteries") || out.contains("batteries") || out.contains("upgrade_solar_panel"));

        let sim_cmd = CommandInvocation::new(
            vec!["stevescarts".into(), "sim".into()],
            vec![
                CommandArgument::new("hull".into(), CommandArgumentValue::String("standard_hull".into())),
                CommandArgument::new("upgrades".into(), CommandArgumentValue::Integer(2)),
            ],
            dim.clone(),
            origin,
        );
        let out = run_command(&mod_inst.state, &mut host, &src, &sim_cmd).unwrap();
        assert!(out.contains("hull=standard_hull"));
        assert!(out.contains("max_fuel=14000"));
        assert!(out.contains("cost10=792t"));

        let unknown = CommandInvocation::new(
            vec!["other".into(), "cmd".into()],
            vec![],
            dim,
            origin,
        );
        assert!(run_command(&mod_inst.state, &mut host, &src, &unknown).is_none());
    }

    #[test]
    fn assembler_nbt_roundtrip_preserves_state() {
        let mut a = AssemblerState::default();
        a.hull = Some("reinforced_hull".into());
        a.modules = vec!["coal_engine".into(), "basic_drill".into()];
        a.fuel = 1234.5;
        a.max_assembling_time = 900;
        a.current_assembling_time = 450.0;
        a.is_assembling = true;

        let mut nbt = Compound::new();
        save_assembler(&mut nbt, &a);
        let b = load_assembler(&nbt);
        assert_eq!(a, b);
    }

    #[test]
    fn vehicle_destroy_cleans_up_tracked_cart() {
        let mod_inst = Stevescarts::default();
        let mut host = FakeHost::new();
        let spec = CartSpec::empty("standard_hull").unwrap();
        lock(&mod_inst.state.active_carts).insert(42, spec);
        lock(&mod_inst.state.cart_positions).insert(42, [10.5, 64.1, -5.5]);
        lock(&mod_inst.state.toggle_cooldowns).insert((42, [10, 64, -5]), 100);

        let mut ev = VehicleDestroyEvent {
            kind: "minecraft:minecart",
            pos: [10.6, 64.0, -5.4],
        };
        mod_inst.vehicle_destroy(&mut host, &mut ev);
        assert!(lock(&mod_inst.state.active_carts).is_empty());
        assert!(lock(&mod_inst.state.cart_positions).is_empty());
        assert!(lock(&mod_inst.state.toggle_cooldowns).is_empty());
    }
}
