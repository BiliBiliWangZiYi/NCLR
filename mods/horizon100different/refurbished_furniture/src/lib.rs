//! Horizon port of MrCrayfish's Furniture Mod: Refurbished (`refurbished_furniture`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic/`).
//! Generated block catalog lives in `generated_blocks.rs` (from `tools/build_content.py`).
//! Horizon `Hooks`, `Parts`, `Registrar`, commands, and ticks live here.

pub mod rules;
mod game;
mod generated_blocks;
mod recipes;

use game::{lock, tell};
use mod_api::*;
use rules::{
    CuttingBoardState, ElectricityNetwork, FluidTank, LinkError, MailSystem, NodeKind, Pos,
    ProcessingSlot, RecycleBinState, SeatingRegistry, TelevisionState,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Registered commands (using Horizon typed `<name:integer>` / `<name:id>` parameters).
pub const COMMANDS: &[&str] = &[
    "rf status",
    "rf power",
    "rf link <x:integer> <y:integer> <z:integer> <tx:integer> <ty:integer> <tz:integer>",
    "rf recipes <kind:id>",
    "rf craft <recipe:id>",
    "rf mail",
    "rf recycle",
    "rf fluid",
];

type Place = (String, Pos);

/// Shared mutable state across all hooks and attached Parts.
#[derive(Default)]
pub struct State {
    pub network: Mutex<ElectricityNetwork>,
    pub mail: Mutex<MailSystem>,
    pub seating: Mutex<SeatingRegistry>,
    pub cutting_boards: Mutex<BTreeMap<Place, CuttingBoardState>>,
    pub recycling: Mutex<BTreeMap<Place, RecycleBinState>>,
    pub processing: Mutex<BTreeMap<Place, Vec<ProcessingSlot>>>,
    pub fluids: Mutex<BTreeMap<Place, FluidTank>>,
    pub tvs: Mutex<BTreeMap<Place, TelevisionState>>,
    pub wrench_pending: Mutex<BTreeMap<u128, Place>>,
    pub doorbell_names: Mutex<BTreeMap<Place, String>>,
    pub recipes: Mutex<recipes::RecipeCache>,
    pub active_dims: Mutex<std::collections::BTreeSet<String>>,
}

impl State {
    pub fn ensure_dim(&self, dim: &str) {
        lock(&self.active_dims).insert(dim.to_string());
    }
}

#[derive(Default)]
pub struct RefurbishedFurniture {
    pub state: Arc<State>,
}

// ---------------------------------------------------------------------------
// Block Entity Parts (NOTE: call ONLY r.block_entity_part, NEVER also r.block_part)
// ---------------------------------------------------------------------------

struct GeneratorPart(Arc<State>);
struct AppliancePart(Arc<State>);
struct StoragePart;
struct MailboxPart(Arc<State>);
struct DevicePart(Arc<State>);
struct FluidPart(Arc<State>);
/// Non-BE decorative/interactive furniture (chairs, sofas, stools, trampolines, tables, fences, hedges).
struct FurniturePart(Arc<State>);

/// Tool/item Parts
struct WrenchPart(Arc<State>);
struct KnifePart(Arc<State>);
struct SpatulaPart(Arc<State>);
struct RemotePart(Arc<State>);
struct PackagePart;

fn ensure_node_for_block(state: &State, dim: &str, pos: Pos, block_id: &str) -> Option<NodeKind> {
    let kind = if rules::is_generator(block_id) {
        NodeKind::Source
    } else if rules::is_lightswitch(block_id) {
        NodeKind::Switch
    } else if rules::is_electricity_node(block_id) {
        NodeKind::Module
    } else {
        return None;
    };
    state.ensure_dim(dim);
    lock(&state.network).ensure_node(dim, pos, kind);
    Some(kind)
}

#[mod_api::horizon_part]
impl BlockPart for GeneratorPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        self.0.ensure_dim(dim);
        lock(&self.0.network).ensure_node(dim, pos, NodeKind::Source);

        // Holding wrench lets WrenchPart handle linking.
        if let Some(stack) = click.stack
            && game::stack_id(&*host, stack) == "refurbished_furniture:wrench"
        {
            return None;
        }
        // Sneak-click toggles generator on/off.
        let sneaking = host
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if sneaking {
            let enabled = lock(&self.0.network).toggle_enabled(dim, pos).unwrap_or(false);
            let powered = lock(&self.0.network).is_powered(dim, pos);
            game::set_bool_prop(host, pos, "powered", powered);
            game::play_sound(host, dim, "minecraft:block.lever.click", pos, 0.5, 1.0);
            tell(host, click.player, format!("[RF] Generator {}", if enabled { "enabled" } else { "disabled" }));
            return Some(InteractionResult::SuccessServer);
        }
        // Try inserting furnace fuel from the player's hand.
        if let Some(stack) = click.stack {
            let iid = game::stack_id(&*host, stack);
            let burn = rules::vanilla_fuel_burn_ticks(iid);
            if burn > 0 {
                let added = lock(&self.0.network).add_fuel(dim, pos, burn);
                game::use_one(host, click.player, click.hand);
                if iid == "minecraft:lava_bucket" {
                    game::give_or_drop(host, click.player, "minecraft:bucket", 1);
                }
                let powered = lock(&self.0.network).is_powered(dim, pos);
                game::set_bool_prop(host, pos, "powered", powered);
                tell(host, click.player, format!("[RF] Added fuel (+{added} energy ticks)."));
                return Some(InteractionResult::SuccessServer);
            }
        }
        // Otherwise report generator telemetry.
        if let Some(node) = lock(&self.0.network).get(dim, pos).cloned() {
            tell(
                host,
                click.player,
                format!(
                    "[RF] Generator | powered={} enabled={} energy={} nodes={}/{} overloaded={} links={}/{}",
                    node.powered,
                    node.enabled,
                    node.energy,
                    node.node_count,
                    rules::MAX_NODES_IN_NETWORK,
                    node.overloaded,
                    node.links.len(),
                    rules::MAX_LINKS_PER_GENERATOR
                ),
            );
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for GeneratorPart {
    fn block_entity_on_load(&self, host: HostSide<'_>, event: &mut BlockEntityOnLoadEvent) {
        if let HostSide::Server(host) = host
            && let Some(pos) = event.entity.position(&*host) {
            self.0.ensure_dim(host.dimension());
            lock(&self.0.network).ensure_node(host.dimension(), pos, NodeKind::Source);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for AppliancePart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let block_id = game::block_name(&*host, Some(event.state.block()));
        ensure_node_for_block(&self.0, dim, pos, block_id);
        lock(&self.0.recipes).ensure_loaded(&*host);

        if let Some(stack) = click.stack
            && matches!(
                game::stack_id(&*host, stack),
                "refurbished_furniture:wrench" | "refurbished_furniture:knife" | "refurbished_furniture:spatula"
            )
        {
            return None;
        }

        // --- Cutting Board: push/pop items or combine ---
        if rules::is_cutting_board(block_id) {
            let place = (dim.to_string(), pos);
            if let Some(stack) = click.stack {
                let iid = game::stack_id(&*host, stack);
                let ok = lock(&self.0.cutting_boards).entry(place.clone()).or_default().push(iid);
                if ok {
                    game::use_one(host, click.player, click.hand);
                    let combined = {
                        let recipes = lock(&self.0.recipes);
                        lock(&self.0.cutting_boards).entry(place).or_default().try_combine(&recipes.cutting_combine)
                    };
                    if let Some((out_id, out_count)) = combined {
                        game::give_or_drop(host, click.player, &out_id, out_count);
                        tell(host, click.player, format!("[RF] Combined into {out_count}x {out_id}!"));
                    } else {
                        tell(host, click.player, format!("[RF] Placed {iid} on cutting board."));
                    }
                    return Some(InteractionResult::SuccessServer);
                }
                tell(host, click.player, "[RF] Cutting board is full (5/5).");
                return Some(InteractionResult::Fail);
            } else if let Some(popped) = lock(&self.0.cutting_boards).entry(place).or_default().pop() {
                game::give_or_drop(host, click.player, &popped, 1);
                return Some(InteractionResult::SuccessServer);
            }
            return Some(InteractionResult::SuccessServer);
        }

        // --- Recycle Bin: queue item or withdraw XP ---
        if rules::is_recycle_bin(block_id) {
            let place = (dim.to_string(), pos);
            if let Some(stack) = click.stack {
                let iid = game::stack_id(&*host, stack);
                lock(&self.0.recycling).entry(place).or_default().insert(iid);
                game::use_one(host, click.player, click.hand);
                let powered = lock(&self.0.network).is_powered(dim, pos);
                tell(
                    host,
                    click.player,
                    format!("[RF] Queued {iid} for recycling ({}).", if powered { "powered" } else { "needs power" }),
                );
                return Some(InteractionResult::SuccessServer);
            }
            let (xp, recycled, queued) = {
                let mut map = lock(&self.0.recycling);
                let bin = map.entry(place).or_default();
                let xp = bin.withdraw_xp();
                (xp, bin.recycled_count, bin.queue.len())
            };
            if xp > 0 {
                if let Some(p) = host.player(click.player) {
                    let _ = p.give_experience_points(host, xp);
                }
                tell(host, click.player, format!("[RF] Withdrew {xp} XP from recycle bin."));
            } else {
                tell(host, click.player, format!("[RF] Recycle bin: recycled={recycled}, queued={queued}."));
            }
            return Some(InteractionResult::SuccessServer);
        }

        // --- Workbench: status / quick hint ---
        if rules::is_workbench(block_id) {
            let powered = lock(&self.0.network).is_powered(dim, pos);
            let count = lock(&self.0.recipes).workbench.len();
            tell(
                host,
                click.player,
                format!(
                    "[RF] Workbench ({count} recipes, {}). Use /rf craft <recipe:id>.",
                    if powered { "powered" } else { "unpowered" }
                ),
            );
            return Some(InteractionResult::SuccessServer);
        }

        // --- Processing appliances: Stove / Microwave / Toaster / Freezer / Frying Pan / Grill ---
        let recipe_match: Option<(&'static str, String, u32, u32, bool)> = click.stack.and_then(|stack| {
            let iid = game::stack_id(&*host, stack);
            let recipes = lock(&self.0.recipes);
            if rules::is_stove(block_id) {
                recipes.oven.iter().find(|r| r.ingredient == iid).map(|r| (iid, r.result_id.clone(), r.result_count, r.time, true))
            } else if rules::is_microwave(block_id) {
                recipes.microwave.iter().find(|r| r.ingredient == iid).map(|r| (iid, r.result_id.clone(), r.result_count, r.time, true))
            } else if rules::is_toaster(block_id) {
                recipes.toaster.iter().find(|r| r.ingredient == iid).map(|r| (iid, r.result_id.clone(), r.result_count, r.time, true))
            } else if rules::is_freezer(block_id) {
                recipes.freezer.iter().find(|r| r.ingredient == iid).map(|r| (iid, r.result_id.clone(), r.result_count, r.time, true))
            } else if rules::is_frying_pan(block_id) || rules::is_grill(block_id) {
                recipes.frying_pan.iter().find(|r| r.ingredient == iid).map(|r| (iid, r.result_id.clone(), r.result_count, r.time, false))
            } else {
                None
            }
        });

        if let Some((in_id, out_id, out_count, time, needs_power)) = recipe_match {
            if needs_power && !lock(&self.0.network).is_powered(dim, pos) {
                tell(host, click.player, "[RF] This appliance needs electricity! Link it to a generator with a Wrench.");
                return Some(InteractionResult::Fail);
            }
            if rules::is_frying_pan(block_id) {
                let below = host
                    .level(dim)
                    .map(|l| game::block_name(&*host, l.block(&*host, [pos[0], pos[1] - 1, pos[2]])))
                    .unwrap_or("");
                if !rules::is_heat_source(below) {
                    tell(host, click.player, "[RF] Place the frying pan on a stove, campfire, or magma block.");
                    return Some(InteractionResult::Fail);
                }
            }
            let max_slots = if rules::is_stove(block_id) { 3 } else if rules::is_toaster(block_id) { 2 } else if rules::is_grill(block_id) { 4 } else { 1 };
            let place = (dim.to_string(), pos);
            let mut proc = lock(&self.0.processing);
            let slots = proc.entry(place).or_default();
            if slots.len() >= max_slots {
                tell(host, click.player, "[RF] Appliance slots are full.");
                return Some(InteractionResult::Fail);
            }
            slots.push(ProcessingSlot::new(in_id, out_id.clone(), out_count, time));
            game::use_one(host, click.player, click.hand);
            if let Some(prop) = rules::active_state_property(block_id) {
                game::set_bool_prop(host, pos, prop, true);
            }
            tell(host, click.player, format!("[RF] Processing {in_id} -> {out_id} ({time} ticks)."));
            return Some(InteractionResult::SuccessServer);
        }

        // Report generic appliance status.
        let powered = lock(&self.0.network).is_powered(dim, pos);
        let active = lock(&self.0.processing)
            .get(&(dim.to_string(), pos))
            .map(|v| v.len())
            .unwrap_or(0);
        tell(
            host,
            click.player,
            format!("[RF] {block_id} | powered={powered} active_slots={active}"),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for AppliancePart {
    fn block_entity_on_load(&self, host: HostSide<'_>, event: &mut BlockEntityOnLoadEvent) {
        if let HostSide::Server(host) = host
            && let Some(pos) = event.entity.position(&*host)
            && let Some(level) = host.level(host.dimension())
        {
            let block_id = game::block_name(&*host, level.block(&*host, pos));
            ensure_node_for_block(&self.0, host.dimension(), pos, block_id);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for StoragePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for StoragePart {}

#[mod_api::horizon_part]
impl BlockPart for MailboxPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let block_id = game::block_name(&*host, Some(event.state.block()));
        if rules::is_post_box(block_id) {
            let count = lock(&self.0.mail).list_all().len();
            tell(host, click.player, format!("[RF] Post Box ({count} registered mailboxes). Use /rf mail to list."));
            return Some(InteractionResult::SuccessServer);
        }
        // Mailbox: collect pending packages or register owner mailbox.
        let pending = lock(&self.0.mail).take_next(dim, pos);
        if let Some(pkg) = pending {
            for (iid, cnt) in pkg.items {
                game::give_or_drop(host, click.player, &iid, cnt);
            }
            tell(host, click.player, format!("[RF] Collected package from {}.", pkg.sender_name));
            return Some(InteractionResult::SuccessServer);
        }
        let name = host
            .player(click.player)
            .and_then(|p| p.name(&*host))
            .unwrap_or_else(|| "Player".to_string());
        let res = lock(&self.0.mail).register_mailbox(click.player, format!("{name}'s Box"), dim, pos);
        match res {
            Ok(()) => tell(host, click.player, format!("[RF] Registered mailbox for {name}.")),
            Err(e) => tell(host, click.player, format!("[RF] Mailbox error: {e:?}")),
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MailboxPart {}

#[mod_api::horizon_part]
impl BlockPart for DevicePart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let block_id = game::block_name(&*host, Some(event.state.block()));
        ensure_node_for_block(&self.0, dim, pos, block_id);

        if let Some(stack) = click.stack
            && matches!(
                game::stack_id(&*host, stack),
                "refurbished_furniture:wrench" | "refurbished_furniture:television_remote"
            )
        {
            return None;
        }

        if rules::is_lightswitch(block_id) {
            let enabled = lock(&self.0.network).toggle_enabled(dim, pos).unwrap_or(false);
            let powered = lock(&self.0.network).is_powered(dim, pos);
            game::set_bool_prop(host, pos, "enabled", enabled);
            game::set_bool_prop(host, pos, "powered", powered);
            game::play_sound(host, dim, "minecraft:block.lever.click", pos, 0.5, 1.0);
            tell(host, click.player, format!("[RF] Lightswitch {}", if enabled { "ON" } else { "OFF" }));
            return Some(InteractionResult::SuccessServer);
        }

        if rules::is_doorbell(block_id) {
            let powered = lock(&self.0.network).is_powered(dim, pos);
            let label = lock(&self.0.doorbell_names)
                .get(&(dim.to_string(), pos))
                .cloned()
                .unwrap_or_else(|| "Doorbell".to_string());
            game::play_sound(host, dim, "minecraft:block.bell.use", pos, 0.8, 1.4);
            tell(host, click.player, format!("[RF] *Ding-Dong!* ({label}, powered={powered})"));
            return Some(InteractionResult::SuccessServer);
        }

        if rules::is_television(block_id) {
            let powered = lock(&self.0.network).is_powered(dim, pos);
            if !powered {
                tell(host, click.player, "[RF] Television has no power.");
                return Some(InteractionResult::Fail);
            }
            let ch = lock(&self.0.tvs).entry((dim.to_string(), pos)).or_default().next_channel();
            tell(host, click.player, format!("[RF] Television channel: {ch}"));
            return Some(InteractionResult::SuccessServer);
        }

        if rules::is_lamp(block_id) || rules::is_ceiling_light(block_id) {
            let powered = lock(&self.0.network).is_powered(dim, pos);
            game::set_bool_prop(host, pos, "powered", powered);
            tell(host, click.player, format!("[RF] {} | powered={powered}", rules::short_id(block_id)));
            return Some(InteractionResult::SuccessServer);
        }

        let powered = lock(&self.0.network).is_powered(dim, pos);
        tell(host, click.player, format!("[RF] {} | powered={powered}", rules::short_id(block_id)));
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for DevicePart {
    fn block_entity_on_load(&self, host: HostSide<'_>, event: &mut BlockEntityOnLoadEvent) {
        if let HostSide::Server(host) = host
            && let Some(pos) = event.entity.position(&*host)
            && let Some(level) = host.level(host.dimension())
        {
            let block_id = game::block_name(&*host, level.block(&*host, pos));
            ensure_node_for_block(&self.0, host.dimension(), pos, block_id);
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for FluidPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let block_id = game::block_name(&*host, Some(event.state.block()));
        let cap = rules::fluid_capacity_mb(block_id).unwrap_or(rules::BASIN_CAPACITY_MB);
        let place = (dim.to_string(), pos);

        if let Some(stack) = click.stack {
            let iid = game::stack_id(&*host, stack);
            if iid == "minecraft:water_bucket" {
                let filled = lock(&self.0.fluids).entry(place.clone()).or_insert_with(|| FluidTank::new(cap)).fill_bucket();
                if filled {
                    game::use_one(host, click.player, click.hand);
                    game::give_or_drop(host, click.player, "minecraft:bucket", 1);
                    let mb = lock(&self.0.fluids)[&place].water_mb;
                    tell(host, click.player, format!("[RF] Filled fixture ({mb}/{cap} mB)."));
                    return Some(InteractionResult::SuccessServer);
                }
                tell(host, click.player, format!("[RF] Fixture is full ({cap}/{cap} mB)."));
                return Some(InteractionResult::Fail);
            }
            if iid == "minecraft:bucket" {
                let drained = lock(&self.0.fluids).entry(place.clone()).or_insert_with(|| FluidTank::new(cap)).drain_bucket();
                if drained {
                    game::use_one(host, click.player, click.hand);
                    game::give_or_drop(host, click.player, "minecraft:water_bucket", 1);
                    let mb = lock(&self.0.fluids)[&place].water_mb;
                    tell(host, click.player, format!("[RF] Drained 1 bucket ({mb}/{cap} mB)."));
                    return Some(InteractionResult::SuccessServer);
                }
            }
        }
        let mb = lock(&self.0.fluids).entry(place).or_insert_with(|| FluidTank::new(cap)).water_mb;
        tell(host, click.player, format!("[RF] {} water: {mb}/{cap} mB.", rules::short_id(block_id)));
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FluidPart {}

#[mod_api::horizon_part]
impl BlockPart for FurniturePart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let block_id = game::block_name(&*host, Some(event.state.block()));
        if rules::is_sittable(block_id) {
            let y_off = rules::seat_y_offset(block_id).unwrap_or(0.5);
            let seated = lock(&self.0.seating).sit(dim, pos, click.player);
            if seated {
                if let Some(p) = host.player(click.player) {
                    let target = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + y_off, f64::from(pos[2]) + 0.5];
                    p.entity().teleport_to(host, target, None);
                }
                tell(host, click.player, format!("[RF] Sat on {}.", rules::short_id(block_id)));
                return Some(InteractionResult::SuccessServer);
            }
            if lock(&self.0.seating).occupant(dim, pos) == Some(click.player) {
                lock(&self.0.seating).vacate_pos(dim, pos);
                tell(host, click.player, "[RF] Stood up.");
                return Some(InteractionResult::SuccessServer);
            }
            tell(host, click.player, "[RF] Seat is already occupied.");
            return Some(InteractionResult::Fail);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Item Parts (Wrench, Knife, Spatula, Television Remote, Package)
// ---------------------------------------------------------------------------

#[mod_api::horizon_part]
impl ItemPart for WrenchPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let block_id = host
            .level(&dim)
            .map(|l| game::block_name(&*host, l.block(&*host, pos)))
            .unwrap_or("");
        let Some(kind) = ensure_node_for_block(&self.0, &dim, pos, block_id) else {
            return None;
        };
        let pending = lock(&self.0.wrench_pending).remove(&event.player);
        if let Some((src_dim, src_pos)) = pending {
            if src_dim != dim || src_pos == pos {
                tell(host, event.player, "[RF] Wrench link cancelled.");
                return Some(InteractionResult::SuccessServer);
            }
            match lock(&self.0.network).toggle_link(&dim, src_pos, pos) {
                Ok(true) => tell(host, event.player, format!("[RF] Linked {src_pos:?} <-> {pos:?}.")),
                Ok(false) => tell(host, event.player, format!("[RF] Unlinked {src_pos:?} <-> {pos:?}.")),
                Err(err) => tell(host, event.player, format!("[RF] Cannot link: {err:?}")),
            }
            game::play_sound(host, &dim, "minecraft:block.lever.click", pos, 0.5, 1.0);
            return Some(InteractionResult::SuccessServer);
        }
        lock(&self.0.wrench_pending).insert(event.player, (dim, pos));
        tell(host, event.player, format!("[RF] Wrench selected {kind:?} at {pos:?}. Click another node to link."));
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl ItemPart for KnifePart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let block_id = host
            .level(&dim)
            .map(|l| game::block_name(&*host, l.block(&*host, pos)))
            .unwrap_or("");
        if !rules::is_cutting_board(block_id) {
            return None;
        }
        lock(&self.0.recipes).ensure_loaded(&*host);
        let sliced = {
            let recipes = lock(&self.0.recipes);
            lock(&self.0.cutting_boards)
                .entry((dim, pos))
                .or_default()
                .try_slice(&recipes.cutting_slice)
        };
        if let Some((out_id, out_count)) = sliced {
            game::give_or_drop(host, event.player, &out_id, out_count);
            tell(host, event.player, format!("[RF] Sliced into {out_count}x {out_id}."));
            return Some(InteractionResult::SuccessServer);
        }
        tell(host, event.player, "[RF] No slicing recipe for item on cutting board.");
        Some(InteractionResult::Fail)
    }
}

#[mod_api::horizon_part]
impl ItemPart for SpatulaPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let block_id = host
            .level(&dim)
            .map(|l| game::block_name(&*host, l.block(&*host, pos)))
            .unwrap_or("");
        if !rules::is_frying_pan(block_id) && !rules::is_grill(block_id) {
            return None;
        }
        let flipped = {
            let mut proc = lock(&self.0.processing);
            if let Some(slots) = proc.get_mut(&(dim, pos))
                && let Some(first) = slots.first_mut()
            {
                first.progress = first.progress.saturating_add(10);
                true
            } else {
                false
            }
        };
        if flipped {
            tell(host, event.player, "[RF] *Sizzle!* Flipped cooking food.");
            return Some(InteractionResult::SuccessServer);
        }
        None
    }
}

#[mod_api::horizon_part]
impl ItemPart for RemotePart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let block_id = host
            .level(&dim)
            .map(|l| game::block_name(&*host, l.block(&*host, pos)))
            .unwrap_or("");
        if !rules::is_television(block_id) {
            return None;
        }
        let ch = lock(&self.0.tvs).entry((dim, pos)).or_default().next_channel();
        tell(host, event.player, format!("[RF] Remote -> channel: {ch}"));
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl ItemPart for PackagePart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        game::use_one(host, event.player, event.hand);
        tell(host, event.player, "[RF] Opened empty package.");
        Some(InteractionResult::SuccessServer)
    }
}

// ---------------------------------------------------------------------------
// Command Dispatch
// ---------------------------------------------------------------------------

fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    cmd.arguments.iter().find_map(|a| {
        if a.name == name {
            if let CommandArgumentValue::Integer(v) = a.value {
                return Some(v);
            }
        }
        None
    })
}

fn arg_id(cmd: &CommandInvocation, name: &str) -> Option<String> {
    cmd.arguments.iter().find_map(|a| {
        if a.name == name {
            if let CommandArgumentValue::Id(ref id) = a.value {
                return Some(id.to_string());
            }
            if let CommandArgumentValue::String(ref s) = a.value {
                return Some(s.clone());
            }
        }
        None
    })
}

fn source_player_uuid(host: &dyn ServerHost, source: &CommandSource) -> Option<u128> {
    match source {
        CommandSource::Player { player, .. } => {
            host.players().server_players().into_iter().find(|p| *p == *player).map(PlayerRef::uuid)
        }
        _ => None,
    }
}

fn exec_link(state: &State, dim: &str, cmd: &CommandInvocation) -> String {
    let (Some(x), Some(y), Some(z), Some(tx), Some(ty), Some(tz)) = (
        arg_int(cmd, "x"),
        arg_int(cmd, "y"),
        arg_int(cmd, "z"),
        arg_int(cmd, "tx"),
        arg_int(cmd, "ty"),
        arg_int(cmd, "tz"),
    ) else {
        return "Usage: /rf link <x> <y> <z> <tx> <ty> <tz>".to_string();
    };
    let a = [x, y, z];
    let b = [tx, ty, tz];
    let res: Result<(), LinkError> = lock(&state.network).link(dim, a, b);
    match res {
        Ok(()) => format!("Linked {a:?} <-> {b:?}"),
        Err(e) => format!("Link failed: {e:?}"),
    }
}

pub fn run_command(state: &State, host: &mut dyn ServerHost, source: &CommandSource, cmd: &CommandInvocation) -> Option<String> {
    if cmd.literals.first().map(String::as_str) != Some("rf") {
        return None;
    }
    if matches!(cmd.literals.get(1).map(String::as_str), Some("status" | "recipes" | "craft")) {
        lock(&state.recipes).ensure_loaded(&*host);
    }
    match cmd.literals.get(1).map(String::as_str) {
        Some("status") => {
            let net = lock(&state.network);
            let rcount = lock(&state.recipes).total();
            let mailboxes = lock(&state.mail).list_all().len();
            Some(format!(
                "refurbished_furniture: {} blocks, {} items | nodes={} generators={} links={} powered={} | recipes={} mailboxes={}",
                generated_blocks::TOTAL_BLOCKS,
                generated_blocks::TOTAL_STANDALONE_ITEMS,
                net.node_count(),
                net.generator_count(),
                net.link_count(),
                net.powered_count(),
                rcount,
                mailboxes
            ))
        }
        Some("power") => {
            let net = lock(&state.network);
            Some(format!(
                "Electricity: nodes={} generators={} links={} powered={} radius={} max_nodes={}",
                net.node_count(),
                net.generator_count(),
                net.link_count(),
                net.powered_count(),
                net.powerable_radius,
                net.max_nodes_in_network
            ))
        }
        Some("link") => Some(exec_link(state, host.dimension(), cmd)),
        Some("recipes") => {
            let Some(kind) = arg_id(cmd, "kind") else {
                return Some("Usage: /rf recipes <kind:id>".to_string());
            };
            let count = lock(&state.recipes).count_of(&kind);
            Some(format!("Recipes for {kind}: {count}"))
        }
        Some("craft") => {
            let Some(recipe_id) = arg_id(cmd, "recipe") else {
                return Some("Usage: /rf craft <recipe:id>".to_string());
            };
            let Some(player) = source_player_uuid(&*host, source) else {
                return Some("Must be run by a player.".to_string());
            };
            let found = lock(&state.recipes)
                .workbench
                .iter()
                .find(|r| r.id == recipe_id)
                .cloned();
            let Some(recipe) = found else {
                return Some(format!("Unknown workbench recipe: {recipe_id}"));
            };
            let inv = game::snapshot_inventory(&*host, player);
            let Some(deductions) = rules::plan_workbench_craft(&recipe, &inv, |tag| game::tag_items(&*host, tag)) else {
                return Some(format!("Missing materials for {recipe_id}."));
            };
            for (item_id, count) in deductions {
                game::consume_player_item(host, player, &item_id, count);
            }
            game::give_or_drop(host, player, &recipe.result_id, recipe.result_count);
            Some(format!("Crafted {}x {}!", recipe.result_count, recipe.result_id))
        }
        Some("mail") => {
            let list = lock(&state.mail);
            let all = list.list_all();
            if all.is_empty() {
                Some("No mailboxes registered.".to_string())
            } else {
                let names: Vec<String> = all.iter().map(|m| format!("{} ({} queued)", m.name, m.queue.len())).collect();
                Some(format!("Mailboxes: {}", names.join(", ")))
            }
        }
        Some("recycle") => {
            let mut total_xp = 0u32;
            for bin in lock(&state.recycling).values_mut() {
                total_xp += bin.withdraw_xp();
            }
            if let Some(player) = source_player_uuid(&*host, source)
                && total_xp > 0
                && let Some(p) = host.player(player)
            {
                let _ = p.give_experience_points(host, total_xp);
            }
            Some(format!("Withdrew {total_xp} XP from recycle bins."))
        }
        Some("fluid") => {
            let count = lock(&state.fluids).len();
            Some(format!("Tracked fluid fixtures: {count}"))
        }
        _ => Some("Usage: /rf <status|power|link|recipes|craft|mail|recycle|fluid>".to_string()),
    }
}

// ---------------------------------------------------------------------------
// Horizon Hooks Impl
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for RefurbishedFurniture {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // 1. Register all 8 machine recipe types + raw serializers
        for kind in rules::MACHINE_RECIPE_TYPES {
            r.register_recipe_type(kind);
            r.register_raw_recipe_serializer(kind, kind);
        }
        // 2. Register door mat copy special crafting serializer
        let door_mat_copy = recipes::DoorMatCopyKind::new(r);
        r.register_crafting_recipe_serializer(rules::RECIPE_DOOR_MAT_COPY, door_mat_copy);

        // 3. Register BlockEntity types & attach BlockEntityPart ONLY (never also block_part)
        let s = &self.state;
        let be_gen = r.block_entity_type("electricity_generator").blocks(generated_blocks::GENERATOR_BLOCKS).build();
        let _ = r.block_entity_part(&be_gen, GeneratorPart(s.clone()));

        let be_app = r.block_entity_type("appliance").blocks(generated_blocks::APPLIANCE_BLOCKS).build();
        let _ = r.block_entity_part(&be_app, AppliancePart(s.clone()));

        let be_store = r.block_entity_type("storage_container").blocks(generated_blocks::STORAGE_BLOCKS).build();
        let _ = r.block_entity_part(&be_store, StoragePart);
        for block in generated_blocks::STORAGE_BLOCKS {
            let key = r.block_key(block);
            let slots = rules::container_slot_count(block).unwrap_or(27);
            let all: Vec<usize> = (0..slots).collect();
            r.block_container(&key, ModContainer { facing: None,
                slots,
                faces: [all.clone(), all.clone(), all.clone(), all.clone(), all.clone(), all.clone()],
                inputs: all.clone(),
                outputs: all,
                menu: None,
            });
        }

        let be_mail = r.block_entity_type("mailbox").blocks(generated_blocks::MAILBOX_BLOCKS).build();
        let _ = r.block_entity_part(&be_mail, MailboxPart(s.clone()));

        let be_dev = r.block_entity_type("electricity_device").blocks(generated_blocks::DEVICE_BLOCKS).build();
        let _ = r.block_entity_part(&be_dev, DevicePart(s.clone()));

        let be_fluid = r.block_entity_type("fluid_fixture").blocks(generated_blocks::FLUID_BLOCKS).build();
        let _ = r.block_entity_part(&be_fluid, FluidPart(s.clone()));

        // 4. Register non-BE blocks (chairs, sofas, stools, trampolines, tables, fences, hedges)
        for block in generated_blocks::NON_BE_BLOCKS {
            let key = r.block_key(block);
            r.block_part(key, FurniturePart(s.clone()));
        }

        // 5. Register interactive item parts
        let wrench = r.item_key("refurbished_furniture:wrench");
        r.item_part(wrench, WrenchPart(s.clone()));
        let knife = r.item_key("refurbished_furniture:knife");
        r.item_part(knife, KnifePart(s.clone()));
        let spatula = r.item_key("refurbished_furniture:spatula");
        r.item_part(spatula, SpatulaPart(s.clone()));
        let remote = r.item_key("refurbished_furniture:television_remote");
        r.item_part(remote, RemotePart(s.clone()));
        let pkg = r.item_key("refurbished_furniture:package");
        r.item_part(pkg, PackagePart);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let dims: Vec<String> = lock(&self.state.active_dims).iter().cloned().collect();
        for dim in dims {
            let changes = lock(&self.state.network).tick_dim(&dim);
            if dim == host.dimension() {
                for (pos, powered) in changes {
                    let prop = host
                        .level(&dim)
                        .map(|l| game::block_name(&*host, l.block(&*host, pos)))
                        .and_then(rules::active_state_property)
                        .unwrap_or("powered");
                    game::set_bool_prop(host, pos, prop, powered);
                }
            }
        }
        // Tick active appliances
        let mut finished: Vec<(String, Pos, String, u32, bool)> = Vec::new();
        {
            let mut proc = lock(&self.state.processing);
            let mut empty_keys = Vec::new();
            for ((dim, pos), slots) in proc.iter_mut() {
                let mut i = 0;
                while i < slots.len() {
                    if let Some((out_id, out_count)) = slots[i].tick() {
                        slots.remove(i);
                        finished.push((dim.clone(), *pos, out_id, out_count, slots.is_empty()));
                    } else {
                        i += 1;
                    }
                }
                if slots.is_empty() {
                    empty_keys.push((dim.clone(), *pos));
                }
            }
            for k in empty_keys {
                proc.remove(&k);
            }
        }
        for (dim, pos, out_id, out_count, now_idle) in finished {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 0.5];
            game::drop_at(host, &dim, at, &out_id, out_count);
            if now_idle && dim == host.dimension() {
                let prop = host
                    .level(&dim)
                    .map(|l| game::block_name(&*host, l.block(&*host, pos)))
                    .and_then(rules::active_state_property);
                if let Some(prop) = prop {
                    let keep_on = prop == "powered" && lock(&self.state.network).is_powered(&dim, pos);
                    game::set_bool_prop(host, pos, prop, keep_on);
                }
            }
        }
        // Tick recycle bins
        let bin_keys: Vec<Place> = lock(&self.state.recycling).keys().cloned().collect();
        for (dim, pos) in bin_keys {
            let powered = lock(&self.state.network).is_powered(&dim, pos);
            lock(&self.state.recycling)
                .entry((dim, pos))
                .or_default()
                .tick(powered);
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let dim = host.dimension();
        let pos = event.pos;
        let place = (dim.to_string(), pos);
        lock(&self.state.network).remove_node(dim, pos);
        lock(&self.state.seating).vacate_pos(dim, pos);
        lock(&self.state.mail).remove_mailbox(dim, pos);
        lock(&self.state.fluids).remove(&place);
        lock(&self.state.tvs).remove(&place);
        lock(&self.state.doorbell_names).remove(&place);
        lock(&self.state.processing).remove(&place);
        lock(&self.state.recycling).remove(&place);
        if let Some(board) = lock(&self.state.cutting_boards).remove(&place) {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
            for item in board.stack {
                game::drop_at(host, dim, at, &item, 1);
            }
        }
        Flow::Continue
    }
}

// ---------------------------------------------------------------------------
// FakeHost SDK Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn console_source() -> CommandSource {
        CommandSource::Console { permission: PermissionLevel::Owners }
    }

    fn invoke(literals: &[&str], args: Vec<CommandArgument>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| s.to_string()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_all_blocks_recipes_and_parts_without_double_attach() {
        let entries = vec![ModEntry::new("refurbished_furniture", Box::new(RefurbishedFurniture::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert_eq!(generated_blocks::TOTAL_BLOCKS, 449);
            assert_eq!(generated_blocks::TOTAL_STANDALONE_ITEMS, 23);
            let sum = generated_blocks::GENERATOR_BLOCKS.len()
                + generated_blocks::APPLIANCE_BLOCKS.len()
                + generated_blocks::STORAGE_BLOCKS.len()
                + generated_blocks::MAILBOX_BLOCKS.len()
                + generated_blocks::DEVICE_BLOCKS.len()
                + generated_blocks::FLUID_BLOCKS.len()
                + generated_blocks::NON_BE_BLOCKS.len();
            assert_eq!(sum, 449);
        });
    }

    #[test]
    fn rf_status_and_power_commands_report_real_state() {
        let entries = vec![ModEntry::new("refurbished_furniture", Box::new(RefurbishedFurniture::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            lock(&state.recipes).mark_loaded_for_test();
            lock(&state.network).ensure_node("minecraft:overworld", [0, 64, 0], NodeKind::Source);
            lock(&state.network).ensure_node("minecraft:overworld", [3, 64, 0], NodeKind::Module);
            lock(&state.network).add_fuel("minecraft:overworld", [0, 64, 0], 1600);
            lock(&state.network).link("minecraft:overworld", [0, 64, 0], [3, 64, 0]).unwrap();

            let src = console_source();
            let msg = run_command(&state, &mut host, &src, &invoke(&["rf", "status"], vec![])).unwrap();
            assert!(msg.contains("449 blocks"));
            assert!(msg.contains("nodes=2"));
            assert!(msg.contains("powered=2"));

            let pwr = run_command(&state, &mut host, &src, &invoke(&["rf", "power"], vec![])).unwrap();
            assert!(pwr.contains("links=1"));
            assert!(pwr.contains("radius=80"));
        });
    }

    #[test]
    fn rf_link_command_validates_and_links_nodes() {
        let entries = vec![ModEntry::new("refurbished_furniture", Box::new(RefurbishedFurniture::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let state = State::default();
            lock(&state.network).ensure_node("minecraft:overworld", [1, 64, 1], NodeKind::Source);
            lock(&state.network).ensure_node("minecraft:overworld", [5, 64, 1], NodeKind::Module);
            let args = vec![
                CommandArgument::new("x".into(), CommandArgumentValue::Integer(1)),
                CommandArgument::new("y".into(), CommandArgumentValue::Integer(64)),
                CommandArgument::new("z".into(), CommandArgumentValue::Integer(1)),
                CommandArgument::new("tx".into(), CommandArgumentValue::Integer(5)),
                CommandArgument::new("ty".into(), CommandArgumentValue::Integer(64)),
                CommandArgument::new("tz".into(), CommandArgumentValue::Integer(1)),
            ];
            let cmd = invoke(&["rf", "link"], args);
            let out = exec_link(&state, "minecraft:overworld", &cmd);
            assert!(out.contains("Linked"));
            assert_eq!(lock(&state.network).link_count(), 1);
            let dup = exec_link(&state, "minecraft:overworld", &cmd);
            assert!(dup.contains("AlreadyLinked"));
        });
    }

    #[test]
    fn no_block_appears_in_multiple_groups() {
        let mut seen = std::collections::BTreeSet::new();
        for group in [
            generated_blocks::GENERATOR_BLOCKS,
            generated_blocks::APPLIANCE_BLOCKS,
            generated_blocks::STORAGE_BLOCKS,
            generated_blocks::MAILBOX_BLOCKS,
            generated_blocks::DEVICE_BLOCKS,
            generated_blocks::FLUID_BLOCKS,
            generated_blocks::NON_BE_BLOCKS,
        ] {
            for id in group {
                assert!(seen.insert(*id), "duplicate block registration: {id}");
            }
        }
    }

    #[test]
    fn mailbox_and_recycle_commands_work() {
        let entries = vec![ModEntry::new("refurbished_furniture", Box::new(RefurbishedFurniture::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            lock(&state.recipes).mark_loaded_for_test();
            let src = console_source();
            assert_eq!(
                run_command(&state, &mut host, &src, &invoke(&["rf", "mail"], vec![])).unwrap(),
                "No mailboxes registered."
            );
            lock(&state.mail).register_mailbox(1, "DawnBox", "minecraft:overworld", [2, 64, 2]).unwrap();
            let list = run_command(&state, &mut host, &src, &invoke(&["rf", "mail"], vec![])).unwrap();
            assert!(list.contains("DawnBox"));
            assert!(run_command(&state, &mut host, &src, &invoke(&["rf", "fluid"], vec![])).unwrap().contains("0"));
            assert!(run_command(&state, &mut host, &src, &invoke(&["rf", "recycle"], vec![])).unwrap().contains("0 XP"));
        });
    }

    #[test]
    fn rf_commands_handle_errors_and_have_no_shadowing() {
        // Ensure no command usage string's literal prefix is shadowed by an earlier literal-only command.
        let mut seen_lit_only = std::collections::BTreeSet::new();
        for usage in COMMANDS {
            let lits: Vec<&str> = usage.split_whitespace().take_while(|t| !t.starts_with('<')).collect();
            let has_args = usage.split_whitespace().any(|t| t.starts_with('<'));
            if has_args {
                assert!(
                    !seen_lit_only.contains(&lits),
                    "command `{usage}` shadowed by literal-only command `{lits:?}`"
                );
            } else {
                seen_lit_only.insert(lits);
            }
        }
        let entries = vec![ModEntry::new("refurbished_furniture", Box::new(RefurbishedFurniture::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            lock(&state.recipes).mark_loaded_for_test();
            let src = console_source();

            let craft_console = run_command(
                &state,
                &mut host,
                &src,
                &invoke(
                    &["rf", "craft"],
                    vec![CommandArgument::new("recipe".into(), CommandArgumentValue::String("refurbished_furniture:oak_chair".into()))],
                ),
            )
            .unwrap();
            assert!(craft_console.contains("Must be run by a player"));

            let rec_missing = run_command(
                &state,
                &mut host,
                &src,
                &invoke(
                    &["rf", "recipes"],
                    vec![CommandArgument::new("kind".into(), CommandArgumentValue::String("refurbished_furniture:unknown".into()))],
                ),
            )
            .unwrap();
            assert!(rec_missing.contains(": 0"));

            let link_bad = exec_link(
                &state,
                "minecraft:overworld",
                &invoke(
                    &["rf", "link"],
                    vec![
                        CommandArgument::new("x".into(), CommandArgumentValue::Integer(0)),
                        CommandArgument::new("y".into(), CommandArgumentValue::Integer(100)),
                        CommandArgument::new("z".into(), CommandArgumentValue::Integer(0)),
                        CommandArgument::new("tx".into(), CommandArgumentValue::Integer(0)),
                        CommandArgument::new("ty".into(), CommandArgumentValue::Integer(100)),
                        CommandArgument::new("tz".into(), CommandArgumentValue::Integer(0)),
                    ],
                ),
            );
            assert!(link_bad.contains("SamePosition"));

            assert!(run_command(&state, &mut host, &src, &invoke(&["other"], vec![])).is_none());
            assert!(run_command(&state, &mut host, &src, &invoke(&["rf", "bogus"], vec![])).unwrap().contains("Usage:"));
        });
    }

    #[test]
    fn block_active_property_helper_covers_all_device_families() {
        for id in generated_blocks::GENERATOR_BLOCKS {
            assert_eq!(rules::active_state_property(id), Some("powered"), "{id}");
        }
        assert_eq!(rules::active_state_property("refurbished_furniture:frying_pan"), Some("lit"));
        assert_eq!(rules::active_state_property("refurbished_furniture:dark_toaster"), Some("powered"));
        assert_eq!(rules::active_state_property("refurbished_furniture:white_lamp"), Some("powered"));
        assert_eq!(rules::active_state_property("refurbished_furniture:dark_stove"), None);
    }
}
