//! Horizon 26.4.1 clean-room Rust port of Mama's Herbs and Harvest (`herbsandharvest`).
//!
//! Architecture follows Occultism:
//! - Pure-Rust domain rules & state machines live in `rules.rs` and `catalog.rs` (zero Horizon types).
//! - Thin host helpers live in `game.rs`.
//! - Horizon `Hooks`, `BlockPart`, `BlockEntityPart`, commands, cauldron interactions,
//!   milking, salt-basin shoveling, and block/item declarations live here.

pub mod catalog;
pub mod rules;
mod game;

use mod_api::*;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "herbsandharvest status",
    "herbsandharvest guide",
    "herbsandharvest starter",
    "herbsandharvest cheese <name:id>",
];

fn command_name_arg(value: Option<&CommandArgumentValue>) -> Option<String> {
    match value {
        Some(CommandArgumentValue::Id(id)) => Some(id.to_string()),
        Some(CommandArgumentValue::String(s)) => Some(s.clone()),
        _ => None,
    }
}

#[derive(Default)]
pub struct State {
    greeted_players: Mutex<HashSet<u128>>,
    pending_salt_drops: Mutex<Vec<[i32; 3]>>,
    cauldron_key: Mutex<Option<BlockKey>>,
    milk_keys: Mutex<Vec<(rules::MilkType, ItemKey)>>,
}

#[derive(Default)]
pub struct Herbsandharvest {
    state: Arc<State>,
}

// ---------------------------------------------------------------------------
// Cauldron Interaction: vanilla cauldron + milk bucket -> cheese_cauldron
// ---------------------------------------------------------------------------

struct MilkIntoCauldron(rules::MilkType);

impl Interaction for MilkIntoCauldron {
    fn decide(&self, host: &dyn Host, input: &CauldronUse) -> CauldronDecision {
        let state_str = host.block_state_string(input.state).unwrap_or_default();
        if !state_str.starts_with("minecraft:cauldron") {
            return CauldronDecision::Pass;
        }
        let target = format!(
            "herbsandharvest:cheese_cauldron[heated=false,milk={},stage=milk]",
            self.0.as_str()
        );
        let Some(block_state) = host.block_state_id(&target) else {
            return CauldronDecision::Pass;
        };
        let empty_bucket = game::make_stack(host, "minecraft:bucket", 1);
        CauldronDecision::Success(CauldronPlan {
            block: Some(block_state),
            exchange: empty_bucket,
            sound: game::ident("minecraft:item.bucket.fill"),
            ..CauldronPlan::default()
        })
    }

    fn fire(&self, host: &mut dyn ServerHost, input: &CauldronUse, _plan: &CauldronPlan) -> CauldronFire {
        if let Some(level) = game::current_level(host) {
            let heated = game::is_heated_at(host, level, input.pos);
            let st = rules::CauldronState::with_milk(self.0, heated);
            if heated {
                let _ = game::set_block(host, level, input.pos, &game::cauldron_state_str(st));
            }
            if let Some(be) = host.block_entity(level, input.pos) {
                let mut nbt = be.data(host).unwrap_or_default();
                game::save_cauldron(&mut nbt, st);
                game::write_be_nbt(host, be, nbt);
            }
        }
        CauldronFire::Applied
    }
}

// ---------------------------------------------------------------------------
// Cheese Cauldron BlockEntityPart
// ---------------------------------------------------------------------------

struct CheeseCauldronPart;

#[mod_api::horizon_part]
impl BlockPart for CheeseCauldronPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let hand = event.click.hand;
        let stack = event.click.stack?;
        let level = game::current_level(host)?;
        let held = game::stack_id(host, stack);
        let creative = game::is_creative(host, player);

        let (be, mut nbt) = game::read_be_nbt(host, level, pos)?;
        let mut st = game::load_cauldron(&nbt);
        st.heated = game::is_heated_at(host, level, pos);

        // 1. Milk bucket -> start or mix milk
        if let Some(incoming) = rules::MilkType::from_bucket_item(&held) {
            if st.add_milk(incoming) {
                game::save_cauldron(&mut nbt, st);
                game::write_be_nbt(host, be, nbt);
                let _ = game::set_block(host, level, pos, &game::cauldron_state_str(st));
                game::consume_one_in_hand(host, player, hand, creative);
                if !creative {
                    game::give_or_drop(host, player, "minecraft:bucket", 1, pos);
                }
                game::play_sound(host, level, pos, "minecraft:item.bucket.fill");
                game::tell(host, player, format!("Cauldron milk: {} (recipe: {})", st.milk.as_str(), st.recipe.as_str()));
                return Some(InteractionResult::SuccessServer);
            }
            return Some(InteractionResult::Fail);
        }

        // 2. Lemon shortcut on camel+sheep milk -> Ricotta curdling
        if held == "herbsandharvest:lemon" && st.apply_lemon() {
            game::save_cauldron(&mut nbt, st);
            game::write_be_nbt(host, be, nbt);
            let _ = game::set_block(host, level, pos, &game::cauldron_state_str(st));
            game::consume_one_in_hand(host, player, hand, creative);
            game::play_sound(host, level, pos, "minecraft:item.bottle.empty");
            game::tell(host, player, "Lemon added: curdling into Ricotta!");
            return Some(InteractionResult::SuccessServer);
        }

        // 3. Rennet on MILK stage -> start curdling
        if held == "herbsandharvest:rennet" && st.apply_rennet() {
            game::save_cauldron(&mut nbt, st);
            game::write_be_nbt(host, be, nbt);
            let _ = game::set_block(host, level, pos, &game::cauldron_state_str(st));
            game::consume_one_in_hand(host, player, hand, creative);
            if !creative {
                game::give_or_drop(host, player, "minecraft:glass_bottle", 1, pos);
            }
            game::play_sound(host, level, pos, "minecraft:item.bottle.empty");
            game::tell(host, player, format!("Rennet added: curdling {} (400 ticks over heat).", st.recipe.as_str()));
            return Some(InteractionResult::SuccessServer);
        }

        // 4. Empty bucket on CREAM stage -> cream_bucket
        if held == "minecraft:bucket" {
            if let Some(cream_id) = st.skim_cream() {
                game::consume_one_in_hand(host, player, hand, creative);
                game::give_or_drop(host, player, cream_id, 1, pos);
                let _ = game::set_block(host, level, pos, "minecraft:cauldron");
                game::play_sound(host, level, pos, "minecraft:item.bucket.fill");
                game::tell(host, player, "Skimmed a bucket of cream!");
                return Some(InteractionResult::SuccessServer);
            }
        }

        // 5. Salt on CURDS stage -> drop cheese wheel and revert cauldron
        if held == "herbsandharvest:salt" {
            if let Some(wheel_id) = st.apply_salt() {
                game::consume_one_in_hand(host, player, hand, creative);
                game::give_or_drop(host, player, wheel_id, 1, pos);
                let _ = game::set_block(host, level, pos, "minecraft:cauldron");
                game::play_sound(host, level, pos, "minecraft:block.mud.hit");
                game::tell(host, player, format!("Cheese ready: {wheel_id}!"));
                return Some(InteractionResult::SuccessServer);
            }
        }

        None
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let level = game::current_level(host)?;
        let (_be, nbt) = game::read_be_nbt(host, level, pos)?;
        let st = game::load_cauldron(&nbt);
        game::tell(
            host,
            player,
            format!(
                "Cauldron: stage={}, milk={}, recipe={}, heated={}, progress={}",
                st.stage.as_str(),
                st.milk.as_str(),
                st.recipe.as_str(),
                st.heated,
                st.cook_time
            ),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn has_analog_output(&self, _host: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, host: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let stage = host
            .state_property(event.state, "stage")
            .map(rules::CheeseStage::from_name)
            .unwrap_or(rules::CheeseStage::Empty);
        let st = rules::CauldronState { stage, ..rules::CauldronState::default() };
        event.output = st.comparator_output();
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CheeseCauldronPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = game::current_level(host) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let heat = game::is_heated_at(host, level, event.pos);
        let mut st = game::load_cauldron(&event.entity.nbt);
        let prev_stage = st.stage;
        let prev_heated = st.heated;
        match st.tick(heat) {
            rules::CauldronTickOutcome::Unchanged => {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
            rules::CauldronTickOutcome::RevertToVanilla => {
                let _ = game::set_block(host, level, event.pos, "minecraft:cauldron");
            }
            rules::CauldronTickOutcome::Changed => {
                game::save_cauldron(&mut event.entity.nbt, st);
                if st.stage != prev_stage || st.heated != prev_heated {
                    let _ = game::set_block(host, level, event.pos, &game::cauldron_state_str(st));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Butter Churn BlockEntityPart
// ---------------------------------------------------------------------------

struct ButterChurnPart;

#[mod_api::horizon_part]
impl BlockPart for ButterChurnPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let hand = event.click.hand;
        let stack = event.click.stack?;
        let held = game::stack_id(host, stack);
        if held != "herbsandharvest:cream_bucket" {
            return None;
        }
        let level = game::current_level(host)?;
        let creative = game::is_creative(host, player);
        let (be, mut nbt) = game::read_be_nbt(host, level, pos)?;
        let mut st = game::load_churn(&nbt);
        if !st.add_cream() {
            game::tell(host, player, "Butter churn is already churning!");
            return Some(InteractionResult::Fail);
        }
        game::save_churn(&mut nbt, st);
        game::write_be_nbt(host, be, nbt);
        let _ = game::set_block(host, level, pos, "herbsandharvest:butter_churn[churning=true]");
        game::consume_one_in_hand(host, player, hand, creative);
        if !creative {
            game::give_or_drop(host, player, "minecraft:bucket", 1, pos);
        }
        game::play_sound(host, level, pos, "minecraft:item.bucket.empty");
        game::tell(host, player, "Churning cream into butter (200 ticks)...");
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let level = game::current_level(host)?;
        let (_be, nbt) = game::read_be_nbt(host, level, event.click.pos)?;
        let st = game::load_churn(&nbt);
        let pct = (st.churn_progress * 100.0).round() as i32;
        if st.is_churning {
            game::tell(host, player, format!("Butter churn: {pct}%"));
        } else {
            game::tell(host, player, "Butter churn: idle (use a Cream Bucket to churn).");
        }
        Some(InteractionResult::SuccessServer)
    }

    fn has_analog_output(&self, _host: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, host: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        event.output = if host.state_property(event.state, "churning") == Some("true") { 8 } else { 0 };
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ButterChurnPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut st = game::load_churn(&event.entity.nbt);
        let was_churning = st.is_churning;
        let produced = st.tick();
        game::save_churn(&mut event.entity.nbt, st);
        if let Some(butter_id) = produced {
            if let Some(level) = game::current_level(host) {
                if let Some(stack) = game::make_stack(host, butter_id, 1) {
                    let _ = game::drop_item(host, event.pos, &stack);
                }
                let _ = game::set_block(host, level, event.pos, "herbsandharvest:butter_churn[churning=false]");
                game::play_sound(host, level, event.pos, "minecraft:entity.item.pickup");
            }
        } else if !was_churning {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

// ---------------------------------------------------------------------------
// Cheese Shelf BlockEntityPart
// ---------------------------------------------------------------------------

struct CheeseShelfPart;

#[mod_api::horizon_part]
impl BlockPart for CheeseShelfPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let hand = event.click.hand;
        let stack = event.click.stack?;
        let held = game::stack_id(host, stack);
        if rules::ShelfCheeseType::age_item(&held).is_none() {
            return None;
        }
        let level = game::current_level(host)?;
        let creative = game::is_creative(host, player);
        let (be, mut nbt) = game::read_be_nbt(host, level, pos)?;
        let mut st = game::load_shelf(&nbt);
        if !st.insert_raw(&held) {
            game::tell(host, player, "Cheese shelf input slots are full!");
            return Some(InteractionResult::Fail);
        }
        game::save_shelf(&mut nbt, &st);
        game::write_be_nbt(host, be, nbt);
        let _ = game::set_block(host, level, pos, &game::shelf_state_str(&st));
        game::consume_one_in_hand(host, player, hand, creative);
        game::play_sound(host, level, pos, "minecraft:block.wood.place");
        game::tell(host, player, format!("Aging {held} (200 ticks)..."));
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let level = game::current_level(host)?;
        let (be, mut nbt) = game::read_be_nbt(host, level, pos)?;
        let mut st = game::load_shelf(&nbt);
        if let Some(taken) = st.take_one() {
            game::save_shelf(&mut nbt, &st);
            game::write_be_nbt(host, be, nbt);
            let _ = game::set_block(host, level, pos, &game::shelf_state_str(&st));
            game::give_or_drop(host, player, &taken, 1, pos);
            game::play_sound(host, level, pos, "minecraft:entity.item.pickup");
            game::tell(host, player, format!("Took {taken} from cheese shelf."));
        } else {
            game::tell(host, player, "Cheese shelf is empty (place raw cheddar/swiss/parmesan/gouda).");
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CheeseShelfPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut st = game::load_shelf(&event.entity.nbt);
        let was_proc = st.is_processing();
        let prev_in = st.input.clone();
        if !st.tick() {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        game::save_shelf(&mut event.entity.nbt, &st);
        if st.is_processing() != was_proc || st.input != prev_in {
            if let Some(level) = game::current_level(host) {
                let _ = game::set_block(host, level, event.pos, &game::shelf_state_str(&st));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Pantry Storage BlockEntityParts (Crop Basket, Jar, Spice Jar, Dinner Plate)
// ---------------------------------------------------------------------------

struct PantryStoragePart {
    max_items: u32,
    spices_only: bool,
    produce_only: bool,
    label: &'static str,
}

#[mod_api::horizon_part]
impl BlockPart for PantryStoragePart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let hand = event.click.hand;
        let stack = event.click.stack?;
        let held = game::stack_id(host, stack);
        if self.spices_only && !catalog::is_spice_or_herb(&held) {
            return None;
        }
        if self.produce_only && !catalog::is_produce(&held) {
            return None;
        }
        let level = game::current_level(host)?;
        let creative = game::is_creative(host, player);
        let (be, mut nbt) = game::read_be_nbt(host, level, pos)?;
        let stored_id = game::nbt_str(&nbt, "StoredItem");
        let stored_count = game::nbt_int(&nbt, "StoredCount").unwrap_or(0).max(0) as u32;
        if let Some(ref cur) = stored_id {
            if cur != &held || stored_count >= self.max_items {
                game::tell(host, player, format!("{} already holds {stored_count}x {cur}.", self.label));
                return Some(InteractionResult::Fail);
            }
        }
        nbt.insert("StoredItem".into(), Tag::String(held.as_str().into()));
        nbt.insert("StoredCount".into(), Tag::Int((stored_count + 1) as i32));
        game::write_be_nbt(host, be, nbt);
        game::consume_one_in_hand(host, player, hand, creative);
        if self.produce_only {
            let fill = rules::basket_fill_level(((stored_count + 1) as usize + 7) / 8);
            let _ = game::set_block(host, level, pos, &format!("herbsandharvest:crop_basket[fill_level={fill}]"));
        }
        game::play_sound(host, level, pos, "minecraft:entity.item.pickup");
        game::tell(host, player, format!("{}: {}x {held}", self.label, stored_count + 1));
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let level = game::current_level(host)?;
        let (be, mut nbt) = game::read_be_nbt(host, level, pos)?;
        let stored_id = game::nbt_str(&nbt, "StoredItem");
        let stored_count = game::nbt_int(&nbt, "StoredCount").unwrap_or(0).max(0) as u32;
        if let Some(cur) = stored_id.filter(|_| stored_count > 0) {
            let next = stored_count - 1;
            if next == 0 {
                nbt.remove(&"StoredItem".into());
            }
            nbt.insert("StoredCount".into(), Tag::Int(next as i32));
            game::write_be_nbt(host, be, nbt);
            game::give_or_drop(host, player, &cur, 1, pos);
            if self.produce_only {
                let fill = rules::basket_fill_level((next as usize + 7) / 8);
                let _ = game::set_block(host, level, pos, &format!("herbsandharvest:crop_basket[fill_level={fill}]"));
            }
            game::play_sound(host, level, pos, "minecraft:entity.item.pickup");
            game::tell(host, player, format!("Took 1x {cur} from {} ({next} left).", self.label));
        } else {
            game::tell(host, player, format!("{} is empty.", self.label));
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PantryStoragePart {}

// ---------------------------------------------------------------------------
// Salt Basin BlockPart (no BE)
// ---------------------------------------------------------------------------

struct SaltBasinPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SaltBasinPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let hand = event.click.hand;
        let stack = event.click.stack?;
        let level = game::current_level(host)?;
        let held = game::stack_id(host, stack);
        let creative = game::is_creative(host, player);
        let mut st = game::parse_salt_basin(host, event.state);

        if held == "minecraft:water_bucket" && st.fill() {
            let _ = game::set_block(host, level, pos, &st.blockstate_id());
            game::consume_one_in_hand(host, player, hand, creative);
            if !creative {
                game::give_or_drop(host, player, "minecraft:bucket", 1, pos);
            }
            game::play_sound(host, level, pos, "minecraft:item.bucket.empty");
            game::tell(host, player, "Salt basin filled — wait for evaporation to harvest salt.");
            return Some(InteractionResult::SuccessServer);
        }

        if held == "minecraft:bucket" && st.collect_water() {
            let _ = game::set_block(host, level, pos, &st.blockstate_id());
            game::consume_one_in_hand(host, player, hand, creative);
            if !creative {
                game::give_or_drop(host, player, "minecraft:water_bucket", 1, pos);
            }
            game::play_sound(host, level, pos, "minecraft:item.bucket.fill");
            return Some(InteractionResult::SuccessServer);
        }
        None
    }

    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let text = level.state_string(event.state).unwrap_or_default();
        let mut st = game::parse_salt_basin_text(&text);
        let prev = st;
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(_salt) = st.random_tick(false, false) {
            if let Some(next_state) = level.block_state_id(&st.blockstate_id()) {
                let _ = level.set_block(
                    pos,
                    next_state,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
            if let Ok(mut queue) = self.0.pending_salt_drops.lock() {
                queue.push(pos);
            }
            return Flow::Cancel;
        }
        if st != prev {
            if let Some(next_state) = level.block_state_id(&st.blockstate_id()) {
                let _ = level.set_block(
                    pos,
                    next_state,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

// ---------------------------------------------------------------------------
// Cheese Wheel BlockPart (no BE) — slice into 4 wedges
// ---------------------------------------------------------------------------

struct CheeseWheelPart;

#[mod_api::horizon_part]
impl BlockPart for CheeseWheelPart {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let level = game::current_level(host)?;
        let (kind, wedges) = game::parse_cheese_wheel(host, event.state);
        let (wedge_item, remaining) = rules::slice_cheese_wheel(kind, wedges);
        game::give_or_drop(host, player, wedge_item, 1, pos);
        if remaining == 0 {
            let _ = game::set_block(host, level, pos, "minecraft:air");
        } else {
            let next = format!("herbsandharvest:cheese_wheel[cheese={},wedges={remaining}]", kind.as_str());
            let _ = game::set_block(host, level, pos, &next);
        }
        game::play_sound(host, level, pos, "minecraft:entity.item.pickup");
        Some(InteractionResult::SuccessServer)
    }
}

// ---------------------------------------------------------------------------
// Helper to build Block & Item declarations from catalog.rs
// ---------------------------------------------------------------------------

fn build_block_decl(spec: &catalog::BlockSpec) -> Block {
    let mut b = Block::new(spec.name, spec.template).with_item(spec.has_item);
    b.properties.sounds = Some(spec.sounds.to_string());
    match spec.role {
        catalog::BlockRole::CheeseCauldron => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(2.0);
            b.state_properties = BTreeMap::from([
                ("milk".into(), BlockStateProperty::Enum {
                    values: rules::MilkType::ALL.iter().map(|m| m.as_str().to_string()).collect(),
                }),
                ("stage".into(), BlockStateProperty::Enum {
                    values: rules::CheeseStage::ALL.iter().map(|s| s.as_str().to_string()).collect(),
                }),
                ("heated".into(), BlockStateProperty::Boolean),
            ]);
            b.default_state = BTreeMap::from([
                ("milk".into(), "none".into()),
                ("stage".into(), "empty".into()),
                ("heated".into(), "false".into()),
            ]);
        }
        catalog::BlockRole::SaltBasin => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(0.6);
            b.properties.random_ticks = Some(RandomTicks::All(true));
            b.state_properties = BTreeMap::from([
                ("stage".into(), BlockStateProperty::Enum {
                    values: vec!["0".into(), "1".into(), "2".into(), "3".into()],
                }),
                ("drying".into(), BlockStateProperty::Boolean),
            ]);
            b.default_state = BTreeMap::from([("stage".into(), "3".into()), ("drying".into(), "false".into())]);
        }
        catalog::BlockRole::ButterChurn => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(1.5);
            b.state_properties = BTreeMap::from([("churning".into(), BlockStateProperty::Boolean)]);
            b.default_state = BTreeMap::from([("churning".into(), "false".into())]);
        }
        catalog::BlockRole::CheeseShelf => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(1.5);
            let shelf_vals = vec!["empty".into(), "cheddar".into(), "swiss".into(), "parmesan".into(), "gouda".into()];
            b.state_properties = BTreeMap::from([
                ("processing".into(), BlockStateProperty::Boolean),
                ("slot_0".into(), BlockStateProperty::Enum { values: shelf_vals.clone() }),
                ("slot_1".into(), BlockStateProperty::Enum { values: shelf_vals }),
            ]);
            b.default_state = BTreeMap::from([
                ("processing".into(), "false".into()),
                ("slot_0".into(), "empty".into()),
                ("slot_1".into(), "empty".into()),
            ]);
        }
        catalog::BlockRole::CheeseWheel => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(0.5);
            b.state_properties = BTreeMap::from([
                ("cheese".into(), BlockStateProperty::Enum {
                    values: rules::CheeseWheelType::ALL.iter().map(|c| c.as_str().to_string()).collect(),
                }),
                ("wedges".into(), BlockStateProperty::Enum {
                    values: vec!["1".into(), "2".into(), "3".into(), "4".into()],
                }),
            ]);
            b.default_state = BTreeMap::from([("cheese".into(), "cheddar".into()), ("wedges".into(), "4".into())]);
        }
        catalog::BlockRole::CropBasket => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(1.0);
            b.state_properties = BTreeMap::from([(
                "fill_level".into(),
                BlockStateProperty::Enum { values: (0..=8).map(|i| i.to_string()).collect() },
            )]);
            b.default_state = BTreeMap::from([("fill_level".into(), "0".into())]);
        }
        catalog::BlockRole::Jar | catalog::BlockRole::SpiceJar | catalog::BlockRole::DinnerPlate
        | catalog::BlockRole::ServedPlate | catalog::BlockRole::Cookware | catalog::BlockRole::Drinkware
        | catalog::BlockRole::Stand => {
            b.properties.occludes = Some(false);
            b.properties.hardness = Some(0.6);
        }
        _ => {}
    }
    b
}

// ---------------------------------------------------------------------------
// Hooks implementation
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for Herbsandharvest {
    fn blocks(&self, _ctx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        for spec in catalog::BLOCKS {
            event.blocks.push(build_block_decl(spec));
        }
    }

    fn items(&self, _ctx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        for spec in catalog::STANDALONE_ITEMS {
            let mut item = Item::new(spec.name, spec.template);
            item.max_stack_size = Some(spec.max_stack);
            event.items.push(item);
        }
    }

    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Block entity types — call ONLY r.block_entity_part (never also r.block_part!).
        let cauldron_be = r.block_entity_type("cheese_cauldron_be").blocks(&["herbsandharvest:cheese_cauldron"]).build();
        let churn_be = r.block_entity_type("butter_churn_be").blocks(&["herbsandharvest:butter_churn"]).build();
        let shelf_be = r.block_entity_type("cheese_shelf_be").blocks(&["herbsandharvest:cheese_shelf"]).build();
        let basket_be = r.block_entity_type("crop_basket_be").blocks(&["herbsandharvest:crop_basket"]).build();
        let jar_be = r.block_entity_type("jar_be").blocks(&["herbsandharvest:jar"]).build();
        let spice_jar_be = r.block_entity_type("spice_jar_be").blocks(&["herbsandharvest:spice_jar"]).build();
        let plate_be = r.block_entity_type("dinner_plate_be").blocks(&["herbsandharvest:dinner_plate"]).build();

        let _ = r.block_entity_part(&cauldron_be, CheeseCauldronPart);
        let _ = r.block_entity_part(&churn_be, ButterChurnPart);
        let _ = r.block_entity_part(&shelf_be, CheeseShelfPart);
        let _ = r.block_entity_part(&basket_be, PantryStoragePart { max_items: 512, spices_only: false, produce_only: true, label: "Crop Basket" });
        let _ = r.block_entity_part(&jar_be, PantryStoragePart { max_items: rules::JAR_MAX_COUNT, spices_only: false, produce_only: false, label: "Jar" });
        let _ = r.block_entity_part(&spice_jar_be, PantryStoragePart { max_items: rules::JAR_MAX_COUNT, spices_only: true, produce_only: false, label: "Spice Jar" });
        let _ = r.block_entity_part(&plate_be, PantryStoragePart { max_items: 1, spices_only: false, produce_only: false, label: "Dinner Plate" });

        // Non-BE interactive blocks
        let salt_basin = r.block_key("herbsandharvest:salt_basin");
        r.block_part(salt_basin, SaltBasinPart(self.state.clone()));
        let cheese_wheel = r.block_key("herbsandharvest:cheese_wheel");
        r.block_part(cheese_wheel, CheeseWheelPart);

        // Retain keys for register_cauldron_interaction.
        let cauldron_key = r.block_key("minecraft:cauldron");
        if let Ok(mut slot) = self.state.cauldron_key.lock() {
            *slot = Some(cauldron_key);
        }
        let milk_keys = vec![
            (rules::MilkType::Cow, r.item_key("minecraft:milk_bucket")),
            (rules::MilkType::Goat, r.item_key("herbsandharvest:goat_milk_bucket")),
            (rules::MilkType::Sheep, r.item_key("herbsandharvest:sheep_milk_bucket")),
            (rules::MilkType::Camel, r.item_key("herbsandharvest:camel_milk_bucket")),
        ];
        if let Ok(mut slot) = self.state.milk_keys.lock() {
            *slot = milk_keys;
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let positions: Vec<[i32; 3]> = self
            .state
            .pending_salt_drops
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        if positions.is_empty() {
            return;
        }
        if let Some(stack) = game::make_stack(host, "herbsandharvest:salt", 1) {
            for pos in positions {
                let _ = game::drop_item(host, pos, &stack);
            }
        }
    }

    fn register_cauldron_interaction(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterCauldronInteractionEvent<'_>,
    ) {
        let Some(cauldron) = self.state.cauldron_key.lock().ok().and_then(|g| *g) else {
            return;
        };
        let milk_keys = self.state.milk_keys.lock().map(|g| g.clone()).unwrap_or_default();
        for (milk, item) in milk_keys {
            let _ = event.interactions.register(cauldron, item, Arc::new(MilkIntoCauldron(milk)));
        }
    }

    fn entity_interact_specific(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityInteractSpecificEvent<'_>,
    ) -> Flow {
        let Some(stack) = event.stack else { return Flow::Continue };
        if game::stack_id(host, stack) != "minecraft:bucket" {
            return Flow::Continue;
        }
        let Some(milk_bucket_id) = rules::milk_bucket_for_entity(event.kind) else {
            return Flow::Continue;
        };
        let Some(player) = host.players().acting_player().map(PlayerRef::uuid) else {
            return Flow::Continue;
        };
        let creative = game::is_creative(host, player);
        game::consume_one_in_hand(host, player, Hand::Main, creative);
        game::give_or_drop(host, player, milk_bucket_id, 1, [0, 64, 0]);
        if let Some(level) = game::current_level(host) {
            let _ = level.play_sound(host, "minecraft:item.bucket.fill", event.location, SoundSource::Neutral, 1.0, 1.0);
        }
        Flow::Cancel
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let Some(stack) = event.click.stack else { return Flow::Continue };
        let tool_id = game::stack_id(host, stack);
        let Some(level) = game::current_level(host) else { return Flow::Continue };
        let pos = event.click.pos;
        let Some(block_id) = game::block_id_at(host, level, pos) else { return Flow::Continue };
        if !rules::SaltBasinState::can_dig_from_sand(&block_id, &tool_id) {
            return Flow::Continue;
        }
        let state_str = rules::SaltBasinState::default().blockstate_id();
        if game::set_block(host, level, pos, &state_str) {
            game::play_sound(host, level, pos, "minecraft:item.shovel.flatten");
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        let uuid = event.player;
        let mut greeted = self.state.greeted_players.lock().unwrap_or_else(|e| e.into_inner());
        if greeted.insert(uuid) {
            game::tell(
                host,
                uuid,
                "Mama's Herbs and Harvest loaded! Run /herbsandharvest guide for cheesemaking, salt, and churning tips.",
            );
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let literals = &event.command.literals;
        if literals.first().map(String::as_str) != Some("herbsandharvest") {
            return Flow::Continue;
        }
        let sub = literals.get(1).map(String::as_str).unwrap_or("");
        let arg = command_name_arg(event.command.argument("name"));
        let Some(action) = rules::parse_command(sub, arg.as_deref()) else {
            return Flow::Continue;
        };
        match action {
            rules::CommandAction::Status => {
                let msg = format!(
                    "herbsandharvest: {} blocks, {} items ({} standalone + {} block items) active.",
                    catalog::TOTAL_BLOCKS,
                    catalog::total_items(),
                    catalog::STANDALONE_ITEMS.len(),
                    catalog::BLOCKS.iter().filter(|b| b.has_item).count()
                );
                let _ = host.commands().feedback(Text::literal(msg));
            }
            rules::CommandAction::Guide => {
                for line in rules::guide_lines() {
                    let _ = host.commands().feedback(Text::literal(*line));
                }
            }
            rules::CommandAction::CheeseInfo(name) => {
                let msg = rules::cheese_info(&name)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Unknown cheese '{name}'. Try: cheddar, chevre, gouda, caravane, parmesan, swiss, feta, ricotta."));
                let _ = host.commands().feedback(Text::literal(msg));
            }
            rules::CommandAction::Starter => {
                let CommandSource::Player { player, .. } = event.source else {
                    let _ = host.commands().feedback(Text::literal("Starter kit requires a player source."));
                    return Flow::Cancel;
                };
                let uuid = player.uuid();
                for (item_id, count) in [
                    ("herbsandharvest:goat_milk_bucket", 1),
                    ("herbsandharvest:rennet", 2),
                    ("herbsandharvest:salt", 4),
                    ("herbsandharvest:cream_bucket", 1),
                    ("herbsandharvest:butter_churn", 1),
                    ("herbsandharvest:cheese_shelf", 1),
                    ("herbsandharvest:salt_basin", 1),
                ] {
                    game::give_or_drop(host, uuid, item_id, count, [0, 64, 0]);
                }
                let _ = host.commands().feedback(Text::literal("Granted Herbs and Harvest starter kit!"));
            }
        }
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("herbsandharvest", Box::new(Herbsandharvest::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(catalog::TOTAL_BLOCKS, 143);
            assert_eq!(catalog::total_items(), 389);
        });
    }

    #[test]
    fn all_block_and_item_declarations_have_valid_unique_ids() {
        let mut block_names = HashSet::new();
        let mut item_names = HashSet::new();
        for spec in catalog::BLOCKS {
            assert!(block_names.insert(spec.name), "duplicate block {}", spec.name);
            assert!(rules::is_valid_id(spec.name));
            assert!(spec.sounds.starts_with("minecraft:"), "sound must be block id: {}", spec.sounds);
            assert!(
                !matches!(spec.sounds, "minecraft:metal" | "minecraft:wood" | "minecraft:wool" | "minecraft:grass" | "minecraft:crop" | "minecraft:leaves"),
                "sound must be real block id, not sound group: {}",
                spec.sounds
            );
            let decl = build_block_decl(spec);
            assert_eq!(decl.id, spec.name);
            if spec.has_item {
                assert!(item_names.insert(spec.name), "duplicate block item {}", spec.name);
            }
        }
        for spec in catalog::STANDALONE_ITEMS {
            assert!(item_names.insert(spec.name), "duplicate item {}", spec.name);
            assert!(rules::is_valid_id(spec.name));
            assert!((1..=99).contains(&spec.max_stack));
        }
        assert_eq!(item_names.len(), 389);
    }

    #[test]
    fn command_usages_use_typed_placeholders() {
        for usage in COMMANDS {
            if usage.contains('<') {
                assert!(usage.contains(":id>") || usage.contains(":integer>"), "bad placeholder in {usage}");
            }
        }
    }

    #[test]
    fn nbt_round_trips_preserve_state() {
        let mut nbt = Compound::new();
        let c = rules::CauldronState {
            milk: rules::MilkType::MixCowGoat,
            stage: rules::CheeseStage::Curdling,
            recipe: rules::CheeseRecipeType::Parmesan,
            heated: true,
            has_rennet: true,
            cook_time: 123,
        };
        game::save_cauldron(&mut nbt, c);
        assert_eq!(game::load_cauldron(&nbt), c);

        let mut cn = Compound::new();
        let ch = rules::ChurnState { is_churning: true, churn_progress: 0.45, animation_phase: 0.25 };
        game::save_churn(&mut cn, ch);
        let ch2 = game::load_churn(&cn);
        assert!(ch2.is_churning);
        assert!((ch2.churn_progress - 0.45).abs() < 1e-5);

        let mut sn = Compound::new();
        let sh = rules::CheeseShelfState {
            input: [Some("herbsandharvest:raw_cheddar".into()), None],
            output: [None, Some("herbsandharvest:aged_gouda".into())],
            progress: [77, 0],
        };
        game::save_shelf(&mut sn, &sh);
        assert_eq!(game::load_shelf(&sn), sh);
    }

    #[test]
    fn command_name_arg_accepts_id_and_string() {
        let id = Identifier::parse("herbsandharvest:parmesan").unwrap();
        assert_eq!(
            command_name_arg(Some(&CommandArgumentValue::Id(id))),
            Some("herbsandharvest:parmesan".to_string())
        );
        assert_eq!(
            command_name_arg(Some(&CommandArgumentValue::String("ricotta".into()))),
            Some("ricotta".to_string())
        );
        assert_eq!(command_name_arg(Some(&CommandArgumentValue::Integer(42))), None);
        assert_eq!(command_name_arg(None), None);
    }

    #[test]
    fn custom_block_state_properties_and_selectors_match() {
        let check = |name: &str, expected: &[&str]| {
            let spec = catalog::find_block(name).expect("block spec");
            let decl = build_block_decl(spec);
            let keys: Vec<&str> = decl.state_properties.keys().map(String::as_str).collect();
            assert_eq!(keys, expected, "state props mismatch for {name}");
            for k in expected {
                assert!(decl.default_state.contains_key(*k), "missing default_state {k} on {name}");
            }
        };
        check("cheese_cauldron", &["heated", "milk", "stage"]);
        check("salt_basin", &["drying", "stage"]);
        check("butter_churn", &["churning"]);
        check("cheese_shelf", &["processing", "slot_0", "slot_1"]);
        check("cheese_wheel", &["cheese", "wedges"]);
        check("crop_basket", &["fill_level"]);

        let sb = game::parse_salt_basin_text("herbsandharvest:salt_basin[drying=true,stage=2]");
        assert_eq!(sb, rules::SaltBasinState { stage: 2, drying: true });
        assert_eq!(sb.blockstate_id(), "herbsandharvest:salt_basin[drying=true,stage=2]");

        let cs = rules::CauldronState::with_milk(rules::MilkType::MixCowGoat, true);
        assert_eq!(
            game::cauldron_state_str(cs),
            "herbsandharvest:cheese_cauldron[heated=true,milk=mix_cow_goat,stage=milk]"
        );

        let sh = rules::CheeseShelfState {
            input: [Some("herbsandharvest:raw_cheddar".into()), Some("herbsandharvest:raw_gouda".into())],
            output: [None, None],
            progress: [10, 20],
        };
        assert_eq!(
            game::shelf_state_str(&sh),
            "herbsandharvest:cheese_shelf[processing=true,slot_0=cheddar,slot_1=gouda]"
        );
    }
}
