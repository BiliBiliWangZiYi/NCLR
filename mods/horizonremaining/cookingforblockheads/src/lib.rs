//! Horizon port of Cooking for Blockheads (`cookingforblockheads`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue (`Hooks`, `Parts`, `Registrar`, commands, ticks) lives here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    BookEdition, CfbCommand, KitchenConfig, KitchenInventory, KitchenRole, MilkJarState,
    OvenState, SinkState, SortMode, ToasterEvent, ToasterState, BOTTLE_MB, BUCKET_MB,
    DYE_COLORS, FRIDGE_SLOTS, FRUIT_BASKET_SLOTS, OVEN_TOTAL_SLOTS, SPICE_RACK_SLOTS,
    STANDALONE_ITEMS, TOOL_RACK_SLOTS,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// Registered `/cfb` command templates (Horizon `<name:id>` syntax for namespaced IDs).
const COMMANDS: &[&str] = &[
    "cfb",
    "cfb status",
    "cfb kitchen",
    "cfb recipes",
    "cfb recipes all",
    "cfb recipes all name",
    "cfb recipes all hunger",
    "cfb recipes all saturation",
    "cfb recipes all favorites",
    "cfb recipes hunger",
    "cfb recipes saturation",
    "cfb recipes name",
    "cfb recipes favorites",
    "cfb craft <recipe:id>",
    "cfb favorite <recipe:id>",
    "cfb favorites",
    "cfb milk",
    "cfb oven",
];

/// In-memory mirror of machine states & config shared between Hooks and Parts.
#[derive(Default)]
pub struct State {
    config: Mutex<KitchenConfig>,
    toasters: Mutex<HashMap<[i32; 3], ToasterState>>,
    milk_jars: Mutex<HashMap<[i32; 3], MilkJarState>>,
    sinks: Mutex<HashMap<[i32; 3], SinkState>>,
    ovens: Mutex<HashMap<[i32; 3], OvenState>>,
    upgrades: Mutex<HashMap<[i32; 3], BTreeSet<String>>>,
    favorites: Mutex<HashMap<u128, BTreeSet<String>>>,
    pending_cow_jars: Mutex<Vec<([i32; 3], u32)>>,
}

impl State {
    fn cfg(&self) -> KitchenConfig {
        game::lock(&self.config).clone()
    }

    fn has_upgrade(&self, pos: [i32; 3], upgrade: &str) -> bool {
        game::lock(&self.upgrades)
            .get(&pos)
            .is_some_and(|set| set.contains(upgrade))
    }

    fn install_upgrade(&self, pos: [i32; 3], upgrade: &str) -> bool {
        game::lock(&self.upgrades)
            .entry(pos)
            .or_default()
            .insert(upgrade.to_string())
    }

    fn toggle_favorite(&self, player: u128, recipe_id: &str) -> bool {
        let mut map = game::lock(&self.favorites);
        let set = map.entry(player).or_default();
        if set.contains(recipe_id) {
            set.remove(recipe_id);
            false
        } else {
            set.insert(recipe_id.to_string());
            true
        }
    }
}

/// Top-level Horizon mod struct.
#[derive(Default)]
pub struct Cookingforblockheads {
    s: Arc<State>,
}

// --- Shared block interaction handler ---

fn handle_kitchen_click(
    state_store: &State,
    host: &mut dyn ServerHost,
    state: BlockState,
    click: &BlockClick<'_>,
) -> Option<InteractionResult> {
    let block_id = game::state_block_id(&*host, state);
    if block_id.is_empty() {
        return None;
    }
    let role = rules::kitchen_role(block_id)?;
    let held_id = click.stack.map(|s| game::id(&*host, s).to_string());
    let pos = click.pos;

    // 1. In-world dyeing of any dyeable kitchen block
    if let Some(ref item) = held_id
        && let Some(new_block) = rules::recolor_block(block_id, item)
    {
        let level = host.level(click.dimension.key().id())?;
        if game::set_block(host, level, pos, &new_block) {
            let _ = game::use_one(host, click.player, click.hand);
            return Some(InteractionResult::Success);
        }
    }

    // 2. Upgrades (Heating Unit, Ice Unit, Preservation Chamber)
    if let Some(ref item) = held_id
        && rules::can_install_upgrade(role, item)
    {
        let upg = rules::strip_mod_ns(item);
        if state_store.install_upgrade(pos, upg) {
            if upg == "heating_unit" {
                let mut ovens = game::lock(&state_store.ovens);
                ovens.entry(pos).or_default().has_power_upgrade = true;
            }
            let _ = game::use_one(host, click.player, click.hand);
            game::tell(
                host,
                click.player,
                format!("Installed {} in {}.", upg.replace('_', " "), role.display_name()),
            );
            return Some(InteractionResult::Success);
        }
        game::tell(host, click.player, format!("{} already has that upgrade.", role.display_name()));
        return Some(InteractionResult::Consume);
    }

    let cfg = state_store.cfg();

    match role {
        KitchenRole::Sink => {
            if let Some(ref item) = held_id {
                // Wash dyed CFB block items back to undyed
                if let Some(cleaned) = rules::clean_dyed_item(item)
                    && let Some(cleaned_stack) = game::stack(&*host, &cleaned, 1)
                {
                    let _ = game::use_one(host, click.player, click.hand);
                    let _ = game::give(host, click.player, cleaned_stack);
                    return Some(InteractionResult::Success);
                }
                // Fill empty bucket -> water bucket
                if item == "minecraft:bucket" {
                    let ok = game::lock(&state_store.sinks).entry(pos).or_default().drain(&cfg, BUCKET_MB);
                    if ok && let Some(water) = game::stack(&*host, "minecraft:water_bucket", 1) {
                        let _ = game::use_one(host, click.player, click.hand);
                        let _ = game::give(host, click.player, water);
                        return Some(InteractionResult::Success);
                    }
                    game::tell(host, click.player, "Sink is empty.");
                    return Some(InteractionResult::Consume);
                }
                // Empty water bucket -> refill internal tank
                if item == "minecraft:water_bucket" {
                    let added = game::lock(&state_store.sinks).entry(pos).or_default().fill(BUCKET_MB);
                    if added > 0 && let Some(empty) = game::stack(&*host, "minecraft:bucket", 1) {
                        let _ = game::use_one(host, click.player, click.hand);
                        let _ = game::give(host, click.player, empty);
                        game::tell(host, click.player, format!("Refilled sink (+{added} mB)."));
                        return Some(InteractionResult::Success);
                    }
                }
                // Fill glass bottle -> water bottle
                if item == "minecraft:glass_bottle" {
                    let ok = game::lock(&state_store.sinks).entry(pos).or_default().drain(&cfg, BOTTLE_MB);
                    if ok && let Some(bottle) = game::water_bottle(&*host) {
                        let _ = game::use_one(host, click.player, click.hand);
                        let _ = game::give(host, click.player, bottle);
                        return Some(InteractionResult::Success);
                    }
                }
            }
            let status = if cfg.sink_requires_water {
                let mb = game::lock(&state_store.sinks).get(&pos).map_or(0, |s| s.water_mb);
                format!("Sink: {mb}/{} mB water", rules::SINK_CAPACITY_MB)
            } else {
                "Sink: infinite water ready".to_string()
            };
            game::tell(host, click.player, status);
            Some(InteractionResult::Success)
        }
        KitchenRole::MilkJar | KitchenRole::CowJar => {
            if let Some(ref item) = held_id {
                if item == "minecraft:milk_bucket" {
                    let ok = game::lock(&state_store.milk_jars).entry(pos).or_default().fill_bucket();
                    if ok && let Some(empty) = game::stack(&*host, "minecraft:bucket", 1) {
                        let _ = game::use_one(host, click.player, click.hand);
                        let _ = game::give(host, click.player, empty);
                        let mb = game::lock(&state_store.milk_jars).get(&pos).map_or(0, |j| j.milk_mb);
                        game::tell(
                            host,
                            click.player,
                            format!("{}: {mb}/{} mB milk", role.display_name(), rules::MILK_JAR_CAPACITY_MB),
                        );
                        return Some(InteractionResult::Success);
                    }
                    game::tell(host, click.player, "Jar is full.");
                    return Some(InteractionResult::Consume);
                }
                if item == "minecraft:bucket" {
                    let ok = game::lock(&state_store.milk_jars).entry(pos).or_default().drain_bucket();
                    if ok && let Some(milk) = game::stack(&*host, "minecraft:milk_bucket", 1) {
                        let _ = game::use_one(host, click.player, click.hand);
                        let _ = game::give(host, click.player, milk);
                        return Some(InteractionResult::Success);
                    }
                    game::tell(host, click.player, "Not enough milk for a bucket (need 1000 mB).");
                    return Some(InteractionResult::Consume);
                }
            }
            let mb = game::lock(&state_store.milk_jars).get(&pos).map_or(0, |j| j.milk_mb);
            game::tell(
                host,
                click.player,
                format!(
                    "{}: {mb}/{} mB milk ({} buckets)",
                    role.display_name(),
                    rules::MILK_JAR_CAPACITY_MB,
                    mb / BUCKET_MB
                ),
            );
            Some(InteractionResult::Success)
        }
        KitchenRole::Toaster => {
            if let Some(ref item) = held_id {
                let inserted = game::lock(&state_store.toasters)
                    .entry(pos)
                    .or_default()
                    .insert(item, cfg.allow_very_toasted_bread);
                if inserted {
                    let _ = game::use_one(host, click.player, click.hand);
                    let cnt = game::lock(&state_store.toasters).get(&pos).map_or(0, |t| t.count());
                    game::tell(host, click.player, format!("Toaster loaded ({cnt}/2). Right-click empty-handed to toast."));
                    return Some(InteractionResult::Success);
                }
            }
            let mut popped = Vec::new();
            let msg = {
                let mut map = game::lock(&state_store.toasters);
                let t = map.entry(pos).or_default();
                if t.active {
                    popped = t.pop_all();
                    let _ = host.set_block_property(pos, "active", "false");
                    "Toaster stopped and popped.".to_string()
                } else if t.start() {
                    let _ = host.set_block_property(pos, "active", "true");
                    format!("Toaster started ({} ticks).", rules::TOASTER_TOAST_TICKS)
                } else {
                    "Toaster is empty. Right-click with bread.".to_string()
                }
            };
            for item_id in popped {
                if let Some(st) = game::stack(&*host, &item_id, 1) {
                    let _ = game::give(host, click.player, st);
                }
            }
            game::tell(host, click.player, msg);
            Some(InteractionResult::Success)
        }
        KitchenRole::Oven => {
            if let Some(ref item) = held_id {
                if rules::oven_smelt_result(item).is_some() {
                    let rem = game::lock(&state_store.ovens).entry(pos).or_default().insert_input(item, 1);
                    if rem == 0 {
                        let _ = game::use_one(host, click.player, click.hand);
                        game::tell(host, click.player, format!("Queued {item} in Oven."));
                        return Some(InteractionResult::Success);
                    }
                }
                if rules::vanilla_fuel_ticks(item) > 0 {
                    let rem = game::lock(&state_store.ovens).entry(pos).or_default().insert_fuel(item, 1);
                    if rem == 0 {
                        let _ = game::use_one(host, click.player, click.hand);
                        game::tell(host, click.player, format!("Added fuel {item} to Oven."));
                        return Some(InteractionResult::Success);
                    }
                }
            }
            let outs = game::lock(&state_store.ovens).entry(pos).or_default().take_outputs();
            for out in &outs {
                if let Some(st) = game::stack(&*host, &out.id, out.count) {
                    let _ = game::give(host, click.player, st);
                }
            }
            let summary = {
                let map = game::lock(&state_store.ovens);
                let oven = map.get(&pos);
                match oven {
                    Some(o) => format!(
                        "Oven: burn={}t, proc={}/9, energy={}/{}{}",
                        o.burn_time,
                        o.processing.iter().filter(|s| s.is_some()).count(),
                        o.energy,
                        rules::OVEN_ENERGY_CAPACITY,
                        if outs.is_empty() { "" } else { " (collected outputs!)" }
                    ),
                    None => "Oven ready (right-click with food or fuel).".to_string(),
                }
            };
            game::tell(host, click.player, summary);
            Some(InteractionResult::Success)
        }
        KitchenRole::CookingTable => {
            let mb = scan_kitchen_from(state_store, host, click.dimension.key().id(), pos);
            let inv = build_inventory(state_store, host, click.player, &mb);
            let favs = game::lock(&state_store.favorites)
                .get(&click.player)
                .cloned()
                .unwrap_or_default();
            let craftable = rules::list_recipes(&inv, BookEdition::Crafting, SortMode::Hunger, &favs);
            let preview = if craftable.is_empty() {
                "none yet".to_string()
            } else {
                craftable
                    .iter()
                    .take(5)
                    .map(|r| r.display_name)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            game::tell(
                host,
                click.player,
                format!(
                    "Kitchen connected: {} blocks ({} providers, {} processors, {} slots). Craftable ({}): {}. Use /cfb craft <id>.",
                    mb.blocks.len(),
                    mb.providers,
                    mb.processors,
                    mb.storage_slots,
                    craftable.len(),
                    preview
                ),
            );
            Some(InteractionResult::Success)
        }
        KitchenRole::Fridge
        | KitchenRole::Counter
        | KitchenRole::Cabinet
        | KitchenRole::FruitBasket
        | KitchenRole::SpiceRack
        | KitchenRole::ToolRack => {
            let slots = role.storage_slots(&cfg);
            let ice = if state_store.has_upgrade(pos, "ice_unit") { " [Ice Unit]" } else { "" };
            let pres = if state_store.has_upgrade(pos, "preservation_chamber") {
                " [Preservation Chamber]"
            } else {
                ""
            };
            game::tell(
                host,
                click.player,
                format!("{}: {slots} slots{ice}{pres}", role.display_name()),
            );
            Some(InteractionResult::Success)
        }
        _ => None,
    }
}

// --- Block Entity Parts (each implements BOTH BlockPart and BlockEntityPart!) ---
// Horizon requires BlockEntityPart: BlockPart and rejects attaching a second part to the same block.

struct ToasterPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ToasterPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ToasterPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let cfg = self.0.cfg();
        let pos = event.pos;
        let (outcome, active, ticks) = {
            let mut map = game::lock(&self.0.toasters);
            let st = map.entry(pos).or_insert_with(|| ToasterState {
                slots: Default::default(),
                active: game::nbt_bool(&event.entity.nbt, "Active"),
                toast_ticks: game::nbt_i32(&event.entity.nbt, "ToastTicks").unwrap_or(0),
            });
            if !st.active {
                *event.reply = BlockEntityTickReply::Unchanged;
                return;
            }
            let outcome = st.tick(cfg.allow_very_toasted_bread);
            (outcome, st.active, st.toast_ticks)
        };
        event.entity.nbt.insert("Active".into(), Tag::Byte(active as i8));
        event.entity.nbt.insert("ToastTicks".into(), Tag::Int(ticks));

        if let ToasterEvent::Popped(items) = outcome {
            let _ = host.set_block_property(pos, "active", "false");
            let dim = host.dimension();
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.75, f64::from(pos[2]) + 0.5];
            for item_id in items {
                if let Some(st) = game::stack(&*host, &item_id, 1)
                    && let Some(item_nbt) = st.to_nbt(&*host)
                {
                    let mut nbt = Compound::new();
                    nbt.insert("Item".into(), Tag::Compound(item_nbt));
                    nbt.insert("PickupDelay".into(), Tag::Short(10));
                    let _ = host.summon(dim, "minecraft:item", at, nbt);
                }
            }
            host.block_entity_sync(pos);
        }
    }
}

struct CowJarPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CowJarPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CowJarPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let cfg = self.0.cfg();
        let pos = event.pos;
        let (delta, milk_mb, compressed) = {
            let mut map = game::lock(&self.0.milk_jars);
            let jar = map.entry(pos).or_insert_with(|| MilkJarState {
                milk_mb: game::nbt_i32(&event.entity.nbt, "MilkMb").unwrap_or(0),
                compressed_cow: game::nbt_bool(&event.entity.nbt, "CompressedCow"),
            });
            let delta = jar.tick_cow_jar(&cfg);
            (delta, jar.milk_mb, jar.compressed_cow)
        };
        if delta == 0 {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        event.entity.nbt.insert("MilkMb".into(), Tag::Int(milk_mb));
        event.entity.nbt.insert("CompressedCow".into(), Tag::Byte(compressed as i8));
        if milk_mb % rules::COW_JAR_UPDATE_INTERVAL == 0 {
            host.block_entity_sync(pos);
        }
    }
}

struct MilkJarPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for MilkJarPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MilkJarPart {}

struct OvenPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for OvenPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for OvenPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let cfg = self.0.cfg();
        let pos = event.pos;
        let has_power = self.0.has_upgrade(pos, "heating_unit");
        let (was_burning, is_burning, burn_time, energy, has_pwr, completed) = {
            let mut map = game::lock(&self.0.ovens);
            let oven = map.entry(pos).or_insert_with(|| OvenState {
                burn_time: game::nbt_i32(&event.entity.nbt, "BurnTime").unwrap_or(0),
                energy: game::nbt_i32(&event.entity.nbt, "Energy").unwrap_or(0),
                has_power_upgrade: game::nbt_bool(&event.entity.nbt, "HasPowerUpgrade"),
                ..Default::default()
            });
            oven.has_power_upgrade |= has_power;
            let was = oven.is_burning();
            if !was && !oven.has_work() {
                *event.reply = BlockEntityTickReply::Unchanged;
                return;
            }
            let done = oven.tick(&cfg);
            (was, oven.is_burning(), oven.burn_time, oven.energy, oven.has_power_upgrade, done)
        };
        event.entity.nbt.insert("BurnTime".into(), Tag::Int(burn_time));
        event.entity.nbt.insert("Energy".into(), Tag::Int(energy));
        event.entity.nbt.insert("HasPowerUpgrade".into(), Tag::Byte(has_pwr as i8));
        if was_burning != is_burning {
            let _ = host.set_block_property(pos, "active", if is_burning { "true" } else { "false" });
            host.block_entity_sync(pos);
        }
        if !completed.is_empty() {
            host.block_entity_sync(pos);
        }
    }
}

// --- Non-BE Kitchen Block Part (covers all 121 remaining kitchen blocks) ---

struct KitchenBlockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for KitchenBlockPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        handle_kitchen_click(&self.0, host, event.state, event.click)
    }
}

// --- Recipe Book Item Part ---

struct RecipeBookPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for RecipeBookPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let item_id = game::id(&*host, event.stack);
        let edition = BookEdition::from_item(item_id)?;
        let mb = find_nearby_kitchen(&self.0, host, event.player);
        let inv = build_inventory(&self.0, host, event.player, &mb);
        let favs = game::lock(&self.0.favorites)
            .get(&event.player)
            .cloned()
            .unwrap_or_default();
        let list = rules::list_recipes(&inv, edition, SortMode::Hunger, &favs);
        let label = match edition {
            BookEdition::NoFilter => "No Filter Edition",
            BookEdition::Recipe => "Cooking for Blockheads",
            BookEdition::Crafting => "Cooking for Blockheads (Crafting)",
        };
        let names = if list.is_empty() {
            "none (gather ingredients or stand near a kitchen)".to_string()
        } else {
            list.iter().take(6).map(|r| r.display_name).collect::<Vec<_>>().join(", ")
        };
        game::tell(host, event.player, format!("{label}: {} recipes — {names}", list.len()));
        Some(InteractionResult::Success)
    }
}

// --- Multiblock & inventory helpers ---

fn scan_kitchen_from(
    state: &State,
    host: &dyn ServerHost,
    dim_id: &str,
    start: [i32; 3],
) -> rules::KitchenMultiblock {
    let cfg = state.cfg();
    let Some(level) = host.level(dim_id) else {
        return rules::KitchenMultiblock::default();
    };
    rules::discover_kitchen(start, &cfg, |pos| {
        let id = game::block_id_at(host, level, pos);
        rules::kitchen_role(id)
    })
}

fn find_nearby_kitchen(
    state: &State,
    host: &dyn ServerHost,
    player: u128,
) -> rules::KitchenMultiblock {
    let Some(p) = host.player(player) else {
        return rules::KitchenMultiblock::default();
    };
    let Some(pos) = p.entity().block_position(host) else {
        return rules::KitchenMultiblock::default();
    };
    let dim_id = p
        .dimension(host)
        .map_or_else(|| "minecraft:overworld".to_string(), |d| d.to_string());
    let Some(level) = host.level(&dim_id) else {
        return rules::KitchenMultiblock::default();
    };
    for dy in -2..=2 {
        for dx in -4..=4 {
            for dz in -4..=4 {
                let probe = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if rules::kitchen_role(game::block_id_at(host, level, probe)).is_some() {
                    return scan_kitchen_from(state, host, &dim_id, probe);
                }
            }
        }
    }
    rules::KitchenMultiblock::default()
}

fn build_inventory(
    state: &State,
    host: &dyn ServerHost,
    player: u128,
    mb: &rules::KitchenMultiblock,
) -> KitchenInventory {
    let mut inv = KitchenInventory {
        has_oven: mb.has_oven,
        has_sink_water: mb.has_sink && !state.cfg().sink_requires_water,
        ..Default::default()
    };
    if let Some(p) = host.player(player)
        && let Some(stacks) = p.inventory(host)
    {
        for st in stacks {
            let item_id = game::id(host, &st);
            if !item_id.is_empty() {
                inv.add(item_id, st.count());
            }
        }
    }
    // Virtual milk buckets from connected Milk Jars / Cow Jars
    let jars = game::lock(&state.milk_jars);
    for (pos, role) in &mb.blocks {
        if matches!(role, KitchenRole::MilkJar | KitchenRole::CowJar)
            && let Some(j) = jars.get(pos)
        {
            inv.milk_buckets_virtual += (j.buckets()).max(0) as u32;
        }
        if *role == KitchenRole::Fridge && state.has_upgrade(*pos, "ice_unit") {
            inv.has_ice_unit = true;
        }
    }
    inv
}

fn container_slots(slots: usize) -> ModContainer {
    let all: Vec<usize> = (0..slots).collect();
    ModContainer {
        slots,
        faces: std::array::from_fn(|_| all.clone()),
        inputs: all.clone(),
        outputs: all,
        menu: None,
        ..Default::default()
    }
}

fn has_block_entity_part(path: &str) -> bool {
    matches!(path, "toaster" | "cow_jar" | "milk_jar") || path.ends_with("_oven")
}

fn non_be_kitchen_block_ids() -> Vec<String> {
    rules::all_block_paths()
        .into_iter()
        .filter(|p| !has_block_entity_part(p))
        .map(|p| format!("{}:{p}", rules::MOD_ID))
        .collect()
}

fn decode_command(cmd: &CommandInvocation) -> Option<CfbCommand> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["cfb"] | ["cfb", "status"] => Some(CfbCommand::Status),
        ["cfb", "kitchen"] => Some(CfbCommand::Kitchen),
        ["cfb", "recipes"] => Some(CfbCommand::Recipes {
            all: false,
            sort: SortMode::Name,
        }),
        ["cfb", "recipes", "all"] => Some(CfbCommand::Recipes {
            all: true,
            sort: SortMode::Name,
        }),
        ["cfb", "recipes", "all", sort] => Some(CfbCommand::Recipes {
            all: true,
            sort: SortMode::from_arg(sort)?,
        }),
        ["cfb", "recipes", sort] => Some(CfbCommand::Recipes {
            all: false,
            sort: SortMode::from_arg(sort)?,
        }),
        ["cfb", "craft"] => match cmd.argument("recipe") {
            Some(CommandArgumentValue::String(id)) => Some(CfbCommand::Craft(id.clone())),
            Some(CommandArgumentValue::Id(id)) => Some(CfbCommand::Craft(id.to_string())),
            _ => None,
        },
        ["cfb", "favorite"] => match cmd.argument("recipe") {
            Some(CommandArgumentValue::String(id)) => Some(CfbCommand::Favorite(id.clone())),
            Some(CommandArgumentValue::Id(id)) => Some(CfbCommand::Favorite(id.to_string())),
            _ => None,
        },
        ["cfb", "favorites"] => Some(CfbCommand::Favorites),
        ["cfb", "milk"] => Some(CfbCommand::Milk),
        ["cfb", "oven"] => Some(CfbCommand::Oven),
        _ => None,
    }
}

fn run_cfb_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Option<String> {
    let parsed = decode_command(cmd)?;
    let player = match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    };

    match parsed {
        CfbCommand::Status => {
            let cfg = state.cfg();
            Some(format!(
                "Cooking for Blockheads v0.1.0-alpha.1 | 140 blocks, {} items | cow_jar={} ({} mB/t) | oven_fuel={}x | sink_requires_water={}",
                STANDALONE_ITEMS.len(),
                cfg.cow_jar_enabled,
                cfg.cow_jar_milk_per_tick,
                cfg.oven_fuel_time_multiplier,
                cfg.sink_requires_water
            ))
        }
        CfbCommand::Kitchen => {
            let Some(pid) = player else {
                return Some("No player context for kitchen scan.".into());
            };
            let mb = find_nearby_kitchen(state, host, pid);
            if mb.blocks.is_empty() {
                Some("No kitchen blocks found nearby (within 4 blocks).".into())
            } else {
                Some(format!(
                    "Kitchen: {} blocks | providers={} processors={} slots={} | sink={} milk={} oven={} toaster={} double_fridge={}",
                    mb.blocks.len(),
                    mb.providers,
                    mb.processors,
                    mb.storage_slots,
                    mb.has_sink,
                    mb.has_milk_source,
                    mb.has_oven,
                    mb.has_toaster,
                    mb.has_double_fridge
                ))
            }
        }
        CfbCommand::Recipes { all, sort } => {
            let mb = player.map(|p| find_nearby_kitchen(state, host, p)).unwrap_or_default();
            let inv = player.map(|p| build_inventory(state, host, p, &mb)).unwrap_or_default();
            let favs = player
                .and_then(|p| game::lock(&state.favorites).get(&p).cloned())
                .unwrap_or_default();
            let ed = if all { BookEdition::NoFilter } else { BookEdition::Recipe };
            let list = rules::list_recipes(&inv, ed, sort, &favs);
            let names: Vec<&str> = list.iter().take(10).map(|r| r.display_name).collect();
            if names.is_empty() {
                Some("No craftable food recipes with current inventory.".into())
            } else {
                Some(format!("Recipes ({}): {}", list.len(), names.join(", ")))
            }
        }
        CfbCommand::Craft(recipe_id) => {
            let Some(pid) = player else {
                return Some("No player context for crafting.".into());
            };
            let Some(recipe) = rules::find_recipe(&recipe_id) else {
                return Some(format!("Unknown kitchen recipe: {recipe_id}"));
            };
            let mb = find_nearby_kitchen(state, host, pid);
            let mut inv = build_inventory(state, host, pid, &mb);
            if !inv.can_craft(recipe) {
                return Some(format!("Missing ingredients or oven for {}.", recipe.display_name));
            }
            let Some((out, rems)) = inv.consume_for(recipe) else {
                return Some(format!("Could not craft {}.", recipe.display_name));
            };
            // Deduct consumed physical ingredients from player inventory
            for ing in recipe.ingredients {
                let is_virtual = (ing.item_id == "minecraft:water_bucket"
                    && mb.has_sink
                    && !state.cfg().sink_requires_water)
                    || ((ing.item_id == "minecraft:ice" || ing.item_id == "minecraft:snowball")
                        && inv.has_ice_unit);
                if is_virtual {
                    continue;
                }
                let mut left = ing.count;
                if ing.item_id == "minecraft:milk_bucket" {
                    let mut jars = game::lock(&state.milk_jars);
                    for (pos, role) in &mb.blocks {
                        if left == 0 {
                            break;
                        }
                        if matches!(role, KitchenRole::MilkJar | KitchenRole::CowJar)
                            && let Some(j) = jars.get_mut(pos)
                        {
                            while left > 0 && j.drain_bucket() {
                                left -= 1;
                            }
                        }
                    }
                }
                if left > 0 {
                    let _ = game::take_item(host, pid, ing.item_id, left);
                }
            }
            if let Some(st) = game::stack(&*host, &out.id, out.count) {
                let _ = game::give(host, pid, st);
            }
            for r in rems {
                if let Some(st) = game::stack(&*host, &r.id, r.count) {
                    let _ = game::give(host, pid, st);
                }
            }
            Some(format!("Crafted {}x {}.", out.count, recipe.display_name))
        }
        CfbCommand::Favorite(recipe_id) => {
            let Some(pid) = player else {
                return Some("No player context for favorites.".into());
            };
            let Some(recipe) = rules::find_recipe(&recipe_id) else {
                return Some(format!("Unknown kitchen recipe: {recipe_id}"));
            };
            let added = state.toggle_favorite(pid, recipe.id);
            Some(if added {
                format!("Favorited {}.", recipe.display_name)
            } else {
                format!("Unfavorited {}.", recipe.display_name)
            })
        }
        CfbCommand::Favorites => {
            let Some(pid) = player else {
                return Some("No player context for favorites.".into());
            };
            let favs = game::lock(&state.favorites)
                .get(&pid)
                .cloned()
                .unwrap_or_default();
            if favs.is_empty() {
                Some("No favorite recipes yet. Use /cfb favorite <id>.".into())
            } else {
                let names: Vec<&str> = favs.iter().map(String::as_str).collect();
                Some(format!("Favorites ({}): {}", names.len(), names.join(", ")))
            }
        }
        CfbCommand::Milk => {
            let jars = game::lock(&state.milk_jars);
            let total_mb: i32 = jars.values().map(|j| j.milk_mb).sum();
            Some(format!("Tracked milk jars: {} ({total_mb} mB total)", jars.len()))
        }
        CfbCommand::Oven => {
            let ovens = game::lock(&state.ovens);
            let burning = ovens.values().filter(|o| o.is_burning()).count();
            Some(format!("Tracked ovens: {} ({burning} burning)", ovens.len()))
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Cookingforblockheads {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.s;

        let ovens: Vec<String> = DYE_COLORS.iter().map(|c| format!("{}:{c}_oven", rules::MOD_ID)).collect();
        let oven_refs: Vec<&str> = ovens.iter().map(String::as_str).collect();
        let fridges: Vec<String> = DYE_COLORS.iter().map(|c| format!("{}:{c}_fridge", rules::MOD_ID)).collect();
        let counters: Vec<String> = std::iter::once(format!("{}:counter", rules::MOD_ID))
            .chain(DYE_COLORS.iter().map(|c| format!("{}:{c}_counter", rules::MOD_ID)))
            .collect();
        let cabinets: Vec<String> = std::iter::once(format!("{}:cabinet", rules::MOD_ID))
            .chain(DYE_COLORS.iter().map(|c| format!("{}:{c}_cabinet", rules::MOD_ID)))
            .collect();

        // Block entities & combined BlockPart+BlockEntityPart (never double-attached!)
        let toaster_be = r.block_entity_type("toaster").blocks(&["cookingforblockheads:toaster"]).build();
        let _ = r.block_entity_part(&toaster_be, ToasterPart(s.clone()));

        let cow_jar_be = r.block_entity_type("cow_jar").blocks(&["cookingforblockheads:cow_jar"]).build();
        let _ = r.block_entity_part(&cow_jar_be, CowJarPart(s.clone()));

        let milk_jar_be = r.block_entity_type("milk_jar").blocks(&["cookingforblockheads:milk_jar"]).build();
        let _ = r.block_entity_part(&milk_jar_be, MilkJarPart(s.clone()));

        let oven_be = r.block_entity_type("oven").blocks(&oven_refs).build();
        let _ = r.block_entity_part(&oven_be, OvenPart(s.clone()));

        // Storage containers for hopper/automation compatibility
        for b in &ovens {
            let k = r.block_key(b);
            r.block_container(&k, container_slots(OVEN_TOTAL_SLOTS));
        }
        for b in &fridges {
            let k = r.block_key(b);
            r.block_container(&k, container_slots(FRIDGE_SLOTS));
        }
        for b in &counters {
            let k = r.block_key(b);
            r.block_container(&k, container_slots(s.cfg().counter_slots()));
        }
        for b in &cabinets {
            let k = r.block_key(b);
            r.block_container(&k, container_slots(s.cfg().counter_slots()));
        }
        for (b, slots) in [
            ("cookingforblockheads:fruit_basket", FRUIT_BASKET_SLOTS),
            ("cookingforblockheads:spice_rack", SPICE_RACK_SLOTS),
            ("cookingforblockheads:tool_rack", TOOL_RACK_SLOTS),
            ("cookingforblockheads:toaster", rules::TOASTER_SLOTS),
        ] {
            let k = r.block_key(b);
            r.block_container(&k, container_slots(slots));
        }

        // Attach BlockPart for interactions to all non-BE kitchen blocks (121 blocks)
        for b in non_be_kitchen_block_ids() {
            let k = r.block_key(&b);
            r.block_part(k, KitchenBlockPart(s.clone()));
        }

        // Attach ItemPart to all 3 recipe book editions
        for book in ["no_filter_edition", "recipe_book", "crafting_book"] {
            let k = r.item_key(&format!("{}:{book}", rules::MOD_ID));
            r.item_part(k, RecipeBookPart(s.clone()));
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_cfb_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn living_damage_pre(&self, _level: &mut dyn LevelRandomHost, _event: &mut LivingDamagePreEvent<'_>) {
        // The pinned SDK's LevelRandomHost cannot resolve the damaged entity position.
    }


    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let pending: Vec<([i32; 3], u32)> = {
            let mut q = game::lock(&self.s.pending_cow_jars);
            std::mem::take(&mut *q)
        };
        if pending.is_empty() {
            return;
        }
        let dims = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"];
        for (jar_pos, cow_id) in pending {
            for dim_id in dims {
                let Some(level) = host.level(dim_id) else {
                    continue;
                };
                if game::block_id_at(host, level, jar_pos) != "cookingforblockheads:milk_jar" {
                    continue;
                }
                if game::set_block(host, level, jar_pos, "cookingforblockheads:cow_jar") {
                    game::lock(&self.s.milk_jars).entry(jar_pos).or_default();
                    if let Some(ent) = host.entity(cow_id) {
                        let _ = ent.discard(host);
                    }
                    break;
                }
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
        let entries = vec![ModEntry::new(
            "cookingforblockheads",
            Box::new(Cookingforblockheads::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut event = RegisterCommandsEvent { commands: &mut cmds };
            let m = Cookingforblockheads::default();
            m.register_commands(&mut host, &mut event);
            assert_eq!(cmds.len(), COMMANDS.len());
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::all_block_paths().len(), 140);
        });
    }

    #[test]
    fn no_block_receives_both_be_and_plain_part() {
        let all = rules::all_block_paths();
        let be_count = all.iter().filter(|p| has_block_entity_part(p)).count();
        let non_be = non_be_kitchen_block_ids();
        assert_eq!(be_count, 19); // toaster, cow_jar, milk_jar + 16 ovens
        assert_eq!(non_be.len(), 121);
        assert_eq!(be_count + non_be.len(), all.len());
        for b in &non_be {
            let path = rules::strip_mod_ns(b);
            assert!(!has_block_entity_part(path), "block {b} duplicated in non_be list");
        }
    }

    #[test]
    fn state_upgrades_and_favorites_work() {
        let s = State::default();
        assert!(!s.has_upgrade([1, 64, 1], "heating_unit"));
        assert!(s.install_upgrade([1, 64, 1], "heating_unit"));
        assert!(s.has_upgrade([1, 64, 1], "heating_unit"));
        assert!(!s.install_upgrade([1, 64, 1], "heating_unit"));

        assert!(s.toggle_favorite(42, "minecraft:cake"));
        assert!(!s.toggle_favorite(42, "minecraft:cake"));
    }

    #[test]
    fn commands_list_uses_valid_horizon_syntax() {
        for c in COMMANDS {
            assert!(c.starts_with("cfb"));
            assert!(!c.contains(":int>"), "invalid int arg in {c}");
            assert!(!c.contains(":word>"), "invalid word arg in {c}");
        }
    }

    #[test]
    fn decode_and_run_console_commands_on_fake_host() {
        let state = State::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };

        let status_cmd = CommandInvocation::new(
            vec!["cfb".into(), "status".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let out = run_cfb_command(&state, &mut host, &source, &status_cmd).unwrap();
        assert!(out.contains("Cooking for Blockheads"));
        assert!(out.contains("140 blocks"));

        let recipes_all = CommandInvocation::new(
            vec!["cfb".into(), "recipes".into(), "all".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let out = run_cfb_command(&state, &mut host, &source, &recipes_all).unwrap();
        assert!(out.contains("Recipes (18):"));

        let milk_cmd = CommandInvocation::new(
            vec!["cfb".into(), "milk".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert!(run_cfb_command(&state, &mut host, &source, &milk_cmd).unwrap().contains("0 mB total"));

        let oven_cmd = CommandInvocation::new(
            vec!["cfb".into(), "oven".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert!(run_cfb_command(&state, &mut host, &source, &oven_cmd).unwrap().contains("0 burning"));
    }

    #[test]
    fn decode_command_accepts_both_id_and_string_recipe_args() {
        let craft_str = CommandInvocation::new(
            vec!["cfb".into(), "craft".into()],
            vec![CommandArgument::new(
                "recipe".into(),
                CommandArgumentValue::String("minecraft:bread".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(decode_command(&craft_str), Some(CfbCommand::Craft("minecraft:bread".into())));

        let craft_id = CommandInvocation::new(
            vec!["cfb".into(), "craft".into()],
            vec![CommandArgument::new(
                "recipe".into(),
                CommandArgumentValue::Id(Identifier::from_parts("minecraft", "cake").unwrap()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(decode_command(&craft_id), Some(CfbCommand::Craft("minecraft:cake".into())));

        let fav_id = CommandInvocation::new(
            vec!["cfb".into(), "favorite".into()],
            vec![CommandArgument::new(
                "recipe".into(),
                CommandArgumentValue::Id(Identifier::from_parts("minecraft", "cookie").unwrap()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(decode_command(&fav_id), Some(CfbCommand::Favorite("minecraft:cookie".into())));

        let recipes_all_hunger = CommandInvocation::new(
            vec!["cfb".into(), "recipes".into(), "all".into(), "hunger".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(
            decode_command(&recipes_all_hunger),
            Some(CfbCommand::Recipes {
                all: true,
                sort: SortMode::Hunger,
            })
        );
    }

    #[test]
    fn water_bottle_components_sets_minecraft_water_potion() {
        let patch = game::water_bottle_components();
        let contents = match patch.get(&"minecraft:potion_contents".into()) {
            Some(Tag::Compound(c)) => c,
            other => panic!("expected potion_contents compound, got {other:?}"),
        };
        assert_eq!(
            contents.get(&"potion".into()),
            Some(&Tag::String("minecraft:water".into()))
        );
    }
}
