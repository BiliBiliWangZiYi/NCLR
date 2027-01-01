//! Horizon 26.4.1 clean-room port of Forbidden Arcanus (`forbidden_arcanus`).
//!
//! - Pure-Rust domain rules live in [`rules`] (zero Horizon types, unit-tested in `tests/logic/`).
//! - Complete clean-room block/item catalog lives in [`catalog`].
//! - Horizon host glue lives here and in `game.rs`.
//! - Asset policy: `CLEAN_ROOM_ORIGINAL` — 100% clean-room original assets bundled in `assets/`.

pub mod catalog;
pub mod rules;
mod game;

use mod_api::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

// Custom data component IDs registered via `component_types`.
pub const COMP_AUREAL: &str = "forbidden_arcanus:aureal";
pub const COMP_AUREAL_CAPACITY: &str = "forbidden_arcanus:aureal_capacity";
pub const COMP_BLOOD: &str = "forbidden_arcanus:blood";
pub const COMP_MODIFIER: &str = "forbidden_arcanus:item_modifier";
pub const COMP_STORED_ENTITY: &str = "forbidden_arcanus:stored_entity";
pub const COMP_STELLA_USES: &str = "forbidden_arcanus:stella_uses";
pub const COMP_TOGGLE: &str = "forbidden_arcanus:toggle_state";
pub const COMP_FORGE_DATA: &str = "forbidden_arcanus:forge_data";

pub const COMPONENTS: &[&str] = &[
    COMP_AUREAL,
    COMP_AUREAL_CAPACITY,
    COMP_BLOOD,
    COMP_MODIFIER,
    COMP_STORED_ENTITY,
    COMP_STELLA_USES,
    COMP_TOGGLE,
    COMP_FORGE_DATA,
];

/// Position key across dimensions.
pub type WorldPos = (String, [i32; 3]);

/// Active Clibano slot state plus pure smelting state machine.
#[derive(Clone, Debug)]
pub struct ClibanoRuntime {
    pub state: rules::ClibanoState,
    pub first_input: Option<String>,
    pub second_input: Option<String>,
}

impl ClibanoRuntime {
    pub fn new(seed: u64) -> Self {
        Self {
            state: rules::ClibanoState::new(seed),
            first_input: None,
            second_input: None,
        }
    }
}

/// Shared mutable runtime state for Forbidden Arcanus.
#[derive(Default)]
pub struct RuntimeState {
    pub aureal: Mutex<BTreeMap<u128, rules::PlayerAureal>>,
    pub forges: Mutex<BTreeMap<WorldPos, rules::ForgeState>>,
    pub pedestals: Mutex<BTreeMap<WorldPos, String>>,
    pub clibanos: Mutex<BTreeMap<WorldPos, ClibanoRuntime>>,
    pub black_holes: Mutex<BTreeMap<WorldPos, rules::BlackHoleState>>,
    pub soulbound_pending: Mutex<BTreeMap<u128, Vec<ItemStack>>>,
    pub tick_counter: Mutex<u64>,
    pub rng_seed: Mutex<u64>,
}

impl RuntimeState {
    pub fn next_rng(&self) -> rules::DeterministicRng {
        let mut s = game::lock(&self.rng_seed);
        *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        rules::DeterministicRng::new(*s)
    }

    pub fn with_player_aureal<R>(&self, player: u128, f: impl FnOnce(&mut rules::PlayerAureal) -> R) -> R {
        let mut map = game::lock(&self.aureal);
        f(map.entry(player).or_default())
    }

    /// Collect pedestal item IDs around a Hephaestus Forge center.
    pub fn pedestal_items_around(&self, dimension: &str, center: [i32; 3]) -> Vec<String> {
        let peds = game::lock(&self.pedestals);
        let mut out = Vec::new();
        for off in rules::PEDESTAL_OFFSETS {
            let pos = [center[0] + off[0], center[1] + off[1], center[2] + off[2]];
            if let Some(item) = peds.get(&(dimension.to_string(), pos)) {
                out.push(item.clone());
            }
        }
        out
    }

    /// Consume ritual input items from pedestals around `center`.
    pub fn consume_pedestal_inputs(&self, dimension: &str, center: [i32; 3], inputs: &[(&str, u32)]) {
        let mut peds = game::lock(&self.pedestals);
        for &(item_id, need) in inputs {
            let mut left = need;
            for off in rules::PEDESTAL_OFFSETS {
                if left == 0 {
                    break;
                }
                let key = (dimension.to_string(), [center[0] + off[0], center[1] + off[1], center[2] + off[2]]);
                if peds.get(&key).map(String::as_str) == Some(item_id) {
                    peds.remove(&key);
                    left -= 1;
                }
            }
        }
    }

    /// Advance all active Hephaestus Forges by one tick; returns completed `(pos, result)`.
    pub fn tick_forges(&self) -> Vec<(WorldPos, rules::RitualResult)> {
        let mut done = Vec::new();
        let mut forges = game::lock(&self.forges);
        for (pos, forge) in forges.iter_mut() {
            if let Some(res) = forge.tick() {
                done.push((pos.clone(), res));
            }
        }
        done
    }

    /// Advance all active Clibano multiblocks by one tick; returns completed `(pos, item_id, count, residue)`.
    pub fn tick_clibanos(&self) -> Vec<(WorldPos, &'static str, u32, Option<rules::ResidueType>)> {
        let mut done = Vec::new();
        let mut clibanos = game::lock(&self.clibanos);
        for (pos, rt) in clibanos.iter_mut() {
            let Some(first) = rt.first_input.clone() else { continue };
            let second = rt.second_input.clone();
            if let Some((item_id, count, res)) = rt.state.tick_smelt(&first, second.as_deref()) {
                rt.first_input = None;
                rt.second_input = None;
                done.push((pos.clone(), item_id, count, res));
            }
        }
        done
    }

    /// Advance passive Aureal tick for every tracked player.
    pub fn tick_players_aureal(&self) {
        let mut map = game::lock(&self.aureal);
        for pa in map.values_mut() {
            pa.passive_tick();
        }
    }
}

/// Registered `/fa` commands.
pub const COMMANDS: &[&str] = &[
    "fa status",
    "fa aureal",
    "fa aureal add <amount:integer>",
    "fa aureal set <amount:integer>",
    "fa aureal corrupt <amount:integer>",
    "fa forge tiers",
    "fa forge rituals",
    "fa clibano recipes",
    "fa residues",
    "fa modifier list",
    "fa modifier apply <name:word>",
];

/// Main Horizon mod entry point.
#[derive(Default)]
pub struct ForbiddenArcanus {
    state: Arc<RuntimeState>,
}

impl ForbiddenArcanus {
    pub fn state(&self) -> Arc<RuntimeState> {
        self.state.clone()
    }

    fn build_blocks() -> Vec<Block> {
        catalog::BLOCKS
            .iter()
            .map(|spec| {
                let mut b = Block::new(format!("{}:{}", rules::MOD_ID, spec.id), spec.template)
                    .with_item(spec.has_item);
                b.properties.hardness = Some(spec.hardness);
                b.properties.explosion_resistance = Some(spec.explosion_resistance);
                if spec.light > 0 {
                    b.properties.light = Some(spec.light);
                }
                b.properties.requires_tool = Some(spec.requires_tool);
                b.properties.sounds = Some(spec.sounds.to_string());
                if !spec.occludes {
                    b.properties.occludes = Some(false);
                }
                if matches!(spec.id, "black_hole" | "whirlwind" | "upwind") {
                    b.properties.render_shape = Some(RenderShape::Invisible);
                }
                b
            })
            .collect()
    }

    fn build_items() -> Vec<Item> {
        catalog::ITEMS
            .iter()
            .map(|spec| {
                let mut it = Item::new(format!("{}:{}", rules::MOD_ID, spec.id), spec.template);
                it.max_stack_size = Some(spec.max_stack_size);
                it.rarity = Some(Self::map_rarity(spec.rarity));
                it
            })
            .collect()
    }

    fn map_rarity(r: catalog::ItemRarity) -> Rarity {
        match r {
            catalog::ItemRarity::Common => Rarity::Common,
            catalog::ItemRarity::Uncommon => Rarity::Uncommon,
            catalog::ItemRarity::Rare => Rarity::Rare,
            catalog::ItemRarity::Epic => Rarity::Epic,
        }
    }

    fn handle_command(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        cmd: &CommandInvocation,
    ) -> Option<String> {
        let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"fa") {
            return None;
        }
        let player_uuid = match source {
            CommandSource::Player { player, .. } => Some(player.uuid()),
            _ => None,
        };
        let msg = match words.as_slice() {
            ["fa", "status"] => {
                let forges = game::lock(&self.state.forges).len();
                let clibanos = game::lock(&self.state.clibanos).len();
                if let Some(uuid) = player_uuid {
                    self.state.with_player_aureal(uuid, |pa| {
                        format!(
                            "Forbidden Arcanus: Aureal {}/{} | Corruption {}/{} (stage {}) | Amulet {} | Forges: {} | Clibanos: {}",
                            pa.aureal,
                            pa.max_aureal,
                            pa.corruption,
                            rules::PLAYER_CORRUPTION_MAX,
                            pa.corruption_stage(),
                            if pa.amulet_active { "ON" } else { "OFF" },
                            forges,
                            clibanos
                        )
                    })
                } else {
                    format!("Forbidden Arcanus: Forges: {forges} | Clibanos: {clibanos}")
                }
            }
            ["fa", "aureal"] => {
                let Some(uuid) = player_uuid else {
                    return Some("Command requires a player".to_string());
                };
                self.state.with_player_aureal(uuid, |pa| {
                    format!("Aureal: {}/{} | Corruption: {}/{}", pa.aureal, pa.max_aureal, pa.corruption, rules::PLAYER_CORRUPTION_MAX)
                })
            }
            ["fa", "aureal", "add"] => {
                let Some(uuid) = player_uuid else {
                    return Some("Command requires a player".to_string());
                };
                let amount = match cmd.argument("amount") {
                    Some(CommandArgumentValue::Integer(n)) => (*n).max(0) as u32,
                    _ => return Some("Usage: /fa aureal add <amount>".to_string()),
                };
                self.state.with_player_aureal(uuid, |pa| {
                    let added = pa.add_aureal(amount);
                    format!("Added {added} Aureal ({}/{})", pa.aureal, pa.max_aureal)
                })
            }
            ["fa", "aureal", "set"] => {
                let Some(uuid) = player_uuid else {
                    return Some("Command requires a player".to_string());
                };
                let amount = match cmd.argument("amount") {
                    Some(CommandArgumentValue::Integer(n)) => (*n).max(0) as u32,
                    _ => return Some("Usage: /fa aureal set <amount>".to_string()),
                };
                self.state.with_player_aureal(uuid, |pa| {
                    pa.aureal = amount.min(pa.max_aureal);
                    format!("Set Aureal to {}/{}", pa.aureal, pa.max_aureal)
                })
            }
            ["fa", "aureal", "corrupt"] => {
                let Some(uuid) = player_uuid else {
                    return Some("Command requires a player".to_string());
                };
                let amount = match cmd.argument("amount") {
                    Some(CommandArgumentValue::Integer(n)) => (*n).max(0) as u32,
                    _ => return Some("Usage: /fa aureal corrupt <amount>".to_string()),
                };
                self.state.with_player_aureal(uuid, |pa| {
                    pa.add_corruption(amount);
                    format!("Corruption: {}/{} (stage {})", pa.corruption, rules::PLAYER_CORRUPTION_MAX, pa.corruption_stage())
                })
            }
            ["fa", "forge", "tiers"] => {
                let mut parts = Vec::new();
                for t in 1u8..=5 {
                    let tier = rules::ForgeTier::from_u8(t).unwrap();
                    let cap = tier.max_essences();
                    parts.push(format!("T{t}(A:{},S:{},B:{},XP:{})", cap.aureal, cap.souls, cap.blood, cap.experience));
                }
                format!("Hephaestus Forge caps: {}", parts.join(" | "))
            }
            ["fa", "forge", "rituals"] => {
                let ids: Vec<&str> = rules::RITUALS.iter().map(|r| r.id).collect();
                format!("Hephaestus Forge rituals ({}): {}", ids.len(), ids.join(", "))
            }
            ["fa", "clibano", "recipes"] => {
                let names: Vec<&str> = rules::CLIBANO_RECIPES.iter().map(|r| r.result_item).collect();
                format!("Clibano recipes ({}): {}", names.len(), names.join(", "))
            }
            ["fa", "residues"] => {
                let list: Vec<String> = rules::ResidueType::ALL
                    .iter()
                    .map(|r| {
                        let (req, out, cnt) = r.combine_info();
                        format!("{}:{req}->{}x{out}", r.id(), cnt)
                    })
                    .collect();
                format!("Clibano residues ({}): {}", list.len(), list.join(", "))
            }
            ["fa", "modifier", "list"] => {
                let list: Vec<&str> = rules::ItemModifier::ALL.iter().map(|m| m.as_str()).collect();
                format!("Item modifiers ({}): {}", list.len(), list.join(", "))
            }
            ["fa", "modifier", "apply"] => {
                let Some(uuid) = player_uuid else {
                    return Some("Command requires a player".to_string());
                };
                let name = match cmd.argument("name") {
                    Some(CommandArgumentValue::String(s)) => s.clone(),
                    _ => return Some("Usage: /fa modifier apply <name>".to_string()),
                };
                let Some(modifier) = rules::ItemModifier::parse(&name) else {
                    return Some(format!("Unknown modifier '{name}'"));
                };
                let Some(living) = host.player(uuid).and_then(|p| host.living(p.entity())) else {
                    return Some("Player entity unavailable".to_string());
                };
                let Some(mut held) = living.hand_item(host, Hand::Main) else {
                    return Some("Hold an item in your main hand".to_string());
                };
                let item_id = game::id(&*host, &held);
                if !modifier.applies_to(&item_id) {
                    return Some(format!("Modifier '{}' cannot be applied to {item_id}", modifier.as_str()));
                }
                game::set_str_component(&mut held, COMP_MODIFIER, modifier.as_str());
                let _ = living.set_hand_item(host, Hand::Main, Some(held));
                format!("Applied modifier '{}' to {item_id}", modifier.as_str())
            }
            _ => return None,
        };
        Some(msg)
    }

    fn handle_mundabitur(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        dimension: &str,
        pos: [i32; 3],
        player: u128,
        hand: Hand,
    ) -> bool {
        let action = rules::resolve_mundabitur(pos, |p| game::block_id_at(&*host, level, p));
        let Some(action) = action else { return false };
        match action {
            rules::MundabiturAction::CreateHephaestusForge => {
                if game::set_block(host, level, pos, rules::ForgeTier::One.block_id()) {
                    game::lock(&self.state.forges)
                        .insert((dimension.to_string(), pos), rules::ForgeState::new(rules::ForgeTier::One));
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, "Formed Hephaestus Forge (Tier 1)!");
                    return true;
                }
            }
            rules::MundabiturAction::CreateObelisk { base_pos } => {
                let [x, y, z] = base_pos;
                let ok1 = game::set_block(host, level, [x, y, z], "forbidden_arcanus:arcane_crystal_obelisk");
                let ok2 = game::set_block(host, level, [x, y + 1, z], "forbidden_arcanus:arcane_crystal_obelisk");
                let ok3 = game::set_block(host, level, [x, y + 2, z], "forbidden_arcanus:arcane_crystal_obelisk");
                if ok1 && ok2 && ok3 {
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, "Formed Arcane Crystal Obelisk!");
                    return true;
                }
            }
            rules::MundabiturAction::CreateClibano { core_pos } => {
                let [cx, cy, cz] = core_pos;
                // Transform outer 3x3x3 frame blocks to Clibano parts
                for dy in -2i32..=0 {
                    for dz in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let target = [cx + dx, cy + dy, cz + dz];
                            let block = if dx == 0 && dz == 0 && dy == -1 {
                                "forbidden_arcanus:clibano_main_part"
                            } else if dx.abs() == 1 && dz.abs() == 1 && (dy == -2 || dy == 0) {
                                "forbidden_arcanus:clibano_corner"
                            } else if dx == 0 && dz == 0 {
                                "forbidden_arcanus:clibano_center"
                            } else if dy == -1 {
                                "forbidden_arcanus:clibano_side_vertical"
                            } else {
                                "forbidden_arcanus:clibano_side_horizontal"
                            };
                            let _ = game::set_block(host, level, target, block);
                        }
                    }
                }
                let seed = (cx as u64).wrapping_mul(73856093) ^ (cy as u64).wrapping_mul(19349663) ^ (cz as u64).wrapping_mul(83492791);
                game::lock(&self.state.clibanos)
                    .insert((dimension.to_string(), core_pos), ClibanoRuntime::new(seed));
                let _ = game::consume_one(host, player, hand);
                game::tell(host, player, "Formed Clibano Combustion Multiblock!");
                return true;
            }
        }
        false
    }

    fn handle_clibano_click(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        dimension: &str,
        pos: [i32; 3],
        player: u128,
        hand: Hand,
        held_id: Option<&str>,
    ) -> bool {
        let key = (dimension.to_string(), pos);
        let seed = (pos[0] as u64).wrapping_mul(73856093)
            ^ (pos[1] as u64).wrapping_mul(19349663)
            ^ (pos[2] as u64).wrapping_mul(83492791);
        if let Some(item_id) = held_id {
            if let Some(enh) = rules::Enhancer::from_item_id(item_id) {
                let installed = {
                    let mut clibanos = game::lock(&self.state.clibanos);
                    let rt = clibanos.entry(key.clone()).or_insert_with(|| ClibanoRuntime::new(seed));
                    if rt.state.enhancer.is_none() {
                        rt.state.enhancer = Some(enh);
                        true
                    } else {
                        false
                    }
                };
                if installed {
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, format!("Installed Clibano enhancer {item_id}"));
                    return true;
                }
            }
            if let Some(fire) = rules::clibano_fire_upgrade(item_id) {
                let upgraded = {
                    let mut clibanos = game::lock(&self.state.clibanos);
                    let rt = clibanos.entry(key.clone()).or_insert_with(|| ClibanoRuntime::new(seed));
                    if rt.state.fire_type != fire {
                        rt.state.fire_type = fire;
                        true
                    } else {
                        false
                    }
                };
                if upgraded {
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, format!("Clibano fire upgraded to {} ({:.1}x speed)", fire.as_str(), fire.speed_multiplier()));
                    return true;
                }
            }
            if let Some(fuel) = rules::clibano_fuel_ticks(item_id) {
                let mult = {
                    let mut clibanos = game::lock(&self.state.clibanos);
                    let rt = clibanos.entry(key.clone()).or_insert_with(|| ClibanoRuntime::new(seed));
                    let m = rt.state.enhancer.map(rules::Enhancer::soul_duration_multiplier).unwrap_or(1.0);
                    let add = (f64::from(fuel) * m).round() as u32;
                    rt.state.fuel_ticks = rt.state.fuel_ticks.saturating_add(add);
                    add
                };
                let _ = game::consume_one(host, player, hand);
                game::tell(host, player, format!("Added +{mult} Clibano fuel ticks"));
                return true;
            }
            // Otherwise place into first or second input slot if empty
            let slot_msg = {
                let mut clibanos = game::lock(&self.state.clibanos);
                let rt = clibanos.entry(key.clone()).or_insert_with(|| ClibanoRuntime::new(seed));
                if rt.first_input.is_none() {
                    rt.first_input = Some(item_id.to_string());
                    Some(format!("Loaded {item_id} into Clibano slot 1"))
                } else if rt.second_input.is_none() {
                    rt.second_input = Some(item_id.to_string());
                    Some(format!("Loaded {item_id} into Clibano slot 2"))
                } else {
                    None
                }
            };
            if let Some(msg) = slot_msg {
                let _ = game::consume_one(host, player, hand);
                game::tell(host, player, msg);
                return true;
            }
        }

        // Empty hand: compact residues and drop outputs, or report status
        let (outputs, status) = {
            let mut clibanos = game::lock(&self.state.clibanos);
            let rt = clibanos.entry(key).or_insert_with(|| ClibanoRuntime::new(seed));
            let outputs = rt.state.residues.combine_all();
            let status = format!(
                "Clibano | Fire: {} ({:.1}x) | Fuel: {} | Slots: [{} / {}] | Progress: {:.0}",
                rt.state.fire_type.as_str(),
                rt.state.fire_type.speed_multiplier(),
                rt.state.fuel_ticks,
                rt.first_input.as_deref().unwrap_or("-"),
                rt.second_input.as_deref().unwrap_or("-"),
                rt.state.progress_ticks
            );
            (outputs, status)
        };
        if !outputs.is_empty() {
            for (item_id, count) in &outputs {
                if let Some(st) = game::stack(&*host, item_id, *count) {
                    game::spawn_item(host, level, [pos[0] as f64 + 0.5, pos[1] as f64 + 1.1, pos[2] as f64 + 0.5], st);
                }
            }
            game::tell(host, player, format!("Compacted {} residue batch(es)", outputs.len()));
        } else {
            game::tell(host, player, status);
        }
        true
    }

    fn handle_forge_click(
        &self,
        host: &mut dyn ServerHost,
        dimension: &str,
        pos: [i32; 3],
        player: u128,
        hand: Hand,
        block_id: &str,
        held_id: Option<&str>,
        day_time: u64,
    ) -> bool {
        let tier = match block_id {
            "forbidden_arcanus:hephaestus_forge_tier_1" => rules::ForgeTier::One,
            "forbidden_arcanus:hephaestus_forge_tier_2" => rules::ForgeTier::Two,
            "forbidden_arcanus:hephaestus_forge_tier_3" => rules::ForgeTier::Three,
            "forbidden_arcanus:hephaestus_forge_tier_4" => rules::ForgeTier::Four,
            "forbidden_arcanus:hephaestus_forge_tier_5" => rules::ForgeTier::Five,
            _ => return false,
        };
        let key = (dimension.to_string(), pos);

        // Handle essence / enhancer / main-item insertion outside the mutex lock for host calls
        if let Some(item_id) = held_id {
            if let Some(enh) = rules::Enhancer::from_item_id(item_id) {
                let added = {
                    let mut forges = game::lock(&self.state.forges);
                    let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                    if !f.enhancers.contains(&enh) && f.enhancers.len() < 4 {
                        f.enhancers.push(enh);
                        true
                    } else {
                        false
                    }
                };
                if added {
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, format!("Installed enhancer {item_id} in Hephaestus Forge"));
                    return true;
                }
            }
            if item_id == "forbidden_arcanus:aureal_bottle" {
                let added = {
                    let mut forges = game::lock(&self.state.forges);
                    let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                    f.add_essence(rules::EssenceType::Aureal, rules::AUREAL_BOTTLE_RESTORE)
                };
                if added > 0 {
                    let _ = game::consume_one(host, player, hand);
                    if let Some(bottle) = game::stack(&*host, "minecraft:glass_bottle", 1) {
                        let _ = game::give(host, player, bottle);
                    }
                    game::tell(host, player, format!("Infused +{added} Aureal into Hephaestus Forge"));
                    return true;
                }
            }
            if item_id == "forbidden_arcanus:blood_test_tube" {
                let blood = host
                    .player(player)
                    .and_then(|p| host.living(p.entity()))
                    .and_then(|l| l.hand_item(host, hand))
                    .and_then(|s| game::get_int_component(&s, COMP_BLOOD))
                    .unwrap_or(0)
                    .max(0) as u32;
                if blood > 0 {
                    let added = {
                        let mut forges = game::lock(&self.state.forges);
                        let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                        f.add_essence(rules::EssenceType::Blood, blood)
                    };
                    if added > 0 {
                        if let Some(living) = host.player(player).and_then(|p| host.living(p.entity()))
                            && let Some(mut s) = living.hand_item(host, hand)
                        {
                            game::set_int_component(&mut s, COMP_BLOOD, (blood - added) as i32);
                            let _ = living.set_hand_item(host, hand, Some(s));
                        }
                        game::tell(host, player, format!("Infused +{added} Blood into Hephaestus Forge"));
                        return true;
                    }
                }
            }
            let soul_val = match item_id {
                "forbidden_arcanus:soul" => Some(rules::SoulKind::Soul.forge_essence_value()),
                "forbidden_arcanus:corrupt_soul" => Some(rules::SoulKind::CorruptSoul.forge_essence_value()),
                "forbidden_arcanus:enchanted_soul" => Some(rules::SoulKind::EnchantedSoul.forge_essence_value()),
                _ => None,
            };
            if let Some(sv) = soul_val {
                let added = {
                    let mut forges = game::lock(&self.state.forges);
                    let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                    f.add_essence(rules::EssenceType::Souls, sv)
                };
                if added > 0 {
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, format!("Infused +{added} Soul(s) into Hephaestus Forge"));
                    return true;
                }
            }
            if item_id == "forbidden_arcanus:xpetrified_orb" {
                let added = {
                    let mut forges = game::lock(&self.state.forges);
                    let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                    f.add_essence(rules::EssenceType::Experience, 50)
                };
                if added > 0 {
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, format!("Infused +{added} Experience into Hephaestus Forge"));
                    return true;
                }
            }
            if item_id == "forbidden_arcanus:mundabitur_dust" {
                let peds = self.state.pedestal_items_around(dimension, pos);
                let started = {
                    let mut forges = game::lock(&self.state.forges);
                    let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                    f.try_start_ritual(&peds, day_time)
                };
                if let Some(r) = started {
                    self.state.consume_pedestal_inputs(dimension, pos, r.inputs);
                    let _ = game::consume_one(host, player, hand);
                    game::tell(host, player, format!("Started Hephaestus Forge ritual: {}", r.id));
                    return true;
                }
            }
            // Otherwise set main item if empty
            let placed = {
                let mut forges = game::lock(&self.state.forges);
                let f = forges.entry(key.clone()).or_insert_with(|| rules::ForgeState::new(tier));
                if f.main_item.is_none() && f.active.is_none() {
                    f.main_item = Some(item_id.to_string());
                    true
                } else {
                    false
                }
            };
            if placed {
                let _ = game::consume_one(host, player, hand);
                game::tell(host, player, format!("Placed {item_id} on Hephaestus Forge"));
                return true;
            }
        }

        // Empty hand: retrieve main item or report live status
        let (taken, status) = {
            let mut forges = game::lock(&self.state.forges);
            let f = forges.entry(key).or_insert_with(|| rules::ForgeState::new(tier));
            let taken = if f.active.is_none() { f.main_item.take() } else { None };
            let cap = f.tier.max_essences();
            let active_txt = f
                .active
                .as_ref()
                .map(|a| format!(" | Ritual: {} ({}/{})", a.ritual_id, a.progress, a.duration))
                .unwrap_or_default();
            let status = format!(
                "Hephaestus Forge T{} | A:{}/{} S:{}/{} B:{}/{} XP:{}/{}{}",
                f.tier.as_u8(),
                f.essences.aureal,
                cap.aureal,
                f.essences.souls,
                cap.souls,
                f.essences.blood,
                cap.blood,
                f.essences.experience,
                cap.experience,
                active_txt
            );
            (taken, status)
        };
        if let Some(item_id) = taken {
            if let Some(st) = game::stack(&*host, &item_id, 1) {
                let _ = game::give(host, player, st);
            }
            game::tell(host, player, format!("Retrieved {item_id} from Hephaestus Forge"));
        } else {
            game::tell(host, player, status);
        }
        true
    }
}

#[mod_api::horizon_mod]
impl Hooks for ForbiddenArcanus {
    fn blocks(&self, _ctx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        event.blocks.extend(Self::build_blocks());
    }

    fn items(&self, _ctx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        event.items.extend(Self::build_items());
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.extend(COMPONENTS.iter().map(|id| (*id).to_string()));
    }

    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {}

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match self.handle_command(host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let click = event.click;
        let dim = click.dimension.key().id();
        let Some(level) = host.level(dim) else { return Flow::Continue };
        let block_id = game::block_id_at(&*host, level, click.pos);
        let held_id = click.stack.map(|s| game::id(&*host, s));

        // 1. Mundabitur Dust multiblock creation
        if held_id.as_deref() == Some("forbidden_arcanus:mundabitur_dust")
            && self.handle_mundabitur(host, level, dim, click.pos, click.player, click.hand)
        {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }

        // 2. Soul Extractor on Soul Sand / Soul Soil
        if held_id.as_deref() == Some("forbidden_arcanus:soul_extractor") {
            let mut rng = self.state.next_rng();
            if let Some(soul) = rules::soul_extractor_result(&block_id, &mut rng) {
                let _ = game::set_block(host, level, click.pos, "forbidden_arcanus:soulless_sand");
                if let Some(st) = game::stack(&*host, soul.item_id(), 1) {
                    let _ = game::give(host, click.player, st);
                }
                game::tell(host, click.player, format!("Extracted {}", soul.item_id()));
                *event.cancellation_result = InteractionResult::SuccessServer;
                return Flow::Cancel;
            }
        }

        // 3. Darkstone Pedestal / Magnetized Darkstone Pedestal item placement/removal
        if matches!(
            block_id.as_str(),
            "forbidden_arcanus:darkstone_pedestal" | "forbidden_arcanus:magnetized_darkstone_pedestal"
        ) {
            let key = (dim.to_string(), click.pos);
            let existing = game::lock(&self.state.pedestals).get(&key).cloned();
            if let Some(prev) = existing {
                game::lock(&self.state.pedestals).remove(&key);
                if let Some(st) = game::stack(&*host, &prev, 1) {
                    let _ = game::give(host, click.player, st);
                }
                game::tell(host, click.player, format!("Removed {prev} from pedestal"));
                *event.cancellation_result = InteractionResult::SuccessServer;
                return Flow::Cancel;
            } else if let Some(item) = held_id.as_deref() {
                game::lock(&self.state.pedestals).insert(key, item.to_string());
                let _ = game::consume_one(host, click.player, click.hand);
                game::tell(host, click.player, format!("Placed {item} on pedestal"));
                *event.cancellation_result = InteractionResult::SuccessServer;
                return Flow::Cancel;
            }
        }

        // 4. Quantum Catcher release if carrying a stored entity
        if let Some(item_id) = held_id.as_deref()
            && rules::is_quantum_catcher(item_id)
            && let Some(stack) = click.stack
            && let Some(stored) = game::get_str_component(stack, COMP_STORED_ENTITY)
            && !stored.is_empty()
        {
            let spawn_pos = [
                click.pos[0] as f64 + 0.5,
                click.pos[1] as f64 + 1.0,
                click.pos[2] as f64 + 0.5,
            ];
            if level.spawn_mob(host, &stored, spawn_pos, SpawnReason::SpawnItemUse).is_some() {
                if let Some(living) = host.player(click.player).and_then(|p| host.living(p.entity()))
                    && let Some(mut held) = living.hand_item(host, click.hand)
                {
                    game::set_str_component(&mut held, COMP_STORED_ENTITY, "");
                    let _ = living.set_hand_item(host, click.hand, Some(held));
                }
                game::tell(host, click.player, format!("Released {stored} from Quantum Catcher"));
                *event.cancellation_result = InteractionResult::SuccessServer;
                return Flow::Cancel;
            }
        }

        // 5. Clibano Combustion Multiblock interaction
        if matches!(
            block_id.as_str(),
            "forbidden_arcanus:clibano_main_part" | "forbidden_arcanus:clibano_core"
        ) && self.handle_clibano_click(host, level, dim, click.pos, click.player, click.hand, held_id.as_deref())
        {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }

        // 6. Hephaestus Forge interaction
        let day_time = level.day_time(host).unwrap_or(6000).rem_euclid(24000) as u64;
        if self.handle_forge_click(host, dim, click.pos, click.player, click.hand, &block_id, held_id.as_deref(), day_time) {
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }

        Flow::Continue
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let click = event.click;
        let item_id = game::id(&*host, click.stack);

        match item_id.as_str() {
            "forbidden_arcanus:aureal_bottle" | "forbidden_arcanus:splash_aureal_bottle" => {
                let added = self
                    .state
                    .with_player_aureal(click.player, |pa| pa.add_aureal(rules::AUREAL_BOTTLE_RESTORE));
                let _ = game::consume_one(host, click.player, click.hand);
                if item_id == "forbidden_arcanus:aureal_bottle"
                    && let Some(bottle) = game::stack(&*host, "minecraft:glass_bottle", 1)
                {
                    let _ = game::give(host, click.player, bottle);
                }
                game::tell(host, click.player, format!("Restored +{added} Aureal"));
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "forbidden_arcanus:spectral_eye_amulet" => {
                let on = self.state.with_player_aureal(click.player, |pa| {
                    pa.amulet_active = !pa.amulet_active;
                    pa.amulet_active
                });
                game::tell(host, click.player, format!("Spectral Eye Amulet: {}", if on { "ON" } else { "OFF" }));
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "forbidden_arcanus:aureal_wardstone" => {
                let on = self.state.with_player_aureal(click.player, |pa| {
                    pa.wardstone_active = !pa.wardstone_active;
                    pa.wardstone_active
                });
                game::tell(host, click.player, format!("Aureal Wardstone: {}", if on { "ON" } else { "OFF" }));
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            "forbidden_arcanus:eternal_stella" => {
                let uses = game::get_int_component(click.stack, COMP_STELLA_USES)
                    .map(|v| v.clamp(0, 255) as u8)
                    .unwrap_or(rules::ETERNAL_STELLA_USES);
                if let Some(left) = rules::use_eternal_stella(uses) {
                    if let Some(living) = host.player(click.player).and_then(|p| host.living(p.entity())) {
                        // Repair offhand item if present
                        if let Some(mut off) = living.hand_item(host, Hand::Off)
                            && off.damage() > 0
                        {
                            off.set_damage(0);
                            let _ = living.set_hand_item(host, Hand::Off, Some(off));
                        }
                        if left == 0 {
                            let _ = living.set_hand_item(host, click.hand, None);
                        } else if let Some(mut st) = living.hand_item(host, click.hand) {
                            game::set_int_component(&mut st, COMP_STELLA_USES, i32::from(left));
                            let _ = living.set_hand_item(host, click.hand, Some(st));
                        }
                    }
                    game::tell(host, click.player, format!("Eternal Stella triggered ({left} uses left)"));
                } else {
                    game::tell(host, click.player, "Eternal Stella has no charges left");
                }
                *event.cancellation_result = InteractionResult::SuccessServer;
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn mob_killed(&self, host: &mut dyn ServerHost, event: &mut MobKilledEvent<'_>) {
        let blood_gain = rules::mob_blood_yield(event.kind);
        if blood_gain > 0
            && let Some(living) = host.player(event.player).and_then(|p| host.living(p.entity()))
        {
            for hand in [Hand::Off, Hand::Main] {
                if let Some(mut st) = living.hand_item(host, hand)
                    && game::id(&*host, &st) == "forbidden_arcanus:blood_test_tube"
                {
                    let cur = game::get_int_component(&st, COMP_BLOOD).unwrap_or(0).max(0) as u32;
                    let mut tube = rules::BloodTestTube::new(cur);
                    let added = tube.add(blood_gain);
                    if added > 0 {
                        game::set_int_component(&mut st, COMP_BLOOD, tube.blood as i32);
                        let _ = living.set_hand_item(host, hand, Some(st));
                        game::tell(host, event.player, format!("Collected +{added} Blood ({}/{})", tube.blood, rules::BLOOD_TEST_TUBE_MAX));
                        break;
                    }
                }
            }
        }
        // Small deterministic chance for Corrupt Soul drop
        let mut rng = self.state.next_rng();
        if rng.roll(0.10)
            && let Some(st) = game::stack(&*host, rules::SoulKind::CorruptSoul.item_id(), 1)
        {
            let _ = game::give(host, event.player, st);
        }
    }

    fn living_drops(&self, _host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        let Some(player_uuid) = event.player else { return Flow::Continue };
        if event.kind != "minecraft:player" {
            return Flow::Continue;
        }
        let mut saved = Vec::new();
        event.drops.retain(|drop| {
            let is_soulbound =
                game::get_str_component(&drop.stack, COMP_MODIFIER).as_deref() == Some("soulbound");
            if is_soulbound {
                saved.push(drop.stack.clone());
                false
            } else {
                true
            }
        });
        if !saved.is_empty() {
            game::lock(&self.state.soulbound_pending)
                .entry(player_uuid)
                .or_default()
                .extend(saved);
        }
        Flow::Continue
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        let saved = game::lock(&self.state.soulbound_pending).remove(&event.player);
        if let Some(items) = saved {
            let count = items.len();
            for st in items {
                let _ = game::give(host, event.player, st);
            }
            game::tell(host, event.player, format!("Soulbound restored {count} item(s)"));
        }
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        let has_fiery = event.context.player.and_then(|p| {
            let living = host.player(p).and_then(|pr| host.living(pr.entity()))?;
            let held = living.hand_item(host, Hand::Main)?;
            (game::get_str_component(&held, COMP_MODIFIER).as_deref() == Some("fiery")).then_some(())
        });
        if has_fiery.is_some() {
            let mut replacements = Vec::new();
            for (idx, drop) in event.drops.iter().enumerate() {
                let id = game::id(&*host, drop);
                if let Some(smelted) = rules::fiery_smelt_drop(&id) {
                    replacements.push((idx, smelted, drop.count()));
                }
            }
            for (idx, smelted_id, count) in replacements {
                if let Some(st) = game::stack(&*host, smelted_id, count) {
                    event.drops[idx] = st;
                }
            }
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let tick = {
            let mut tc = game::lock(&self.state.tick_counter);
            *tc += 1;
            *tc
        };

        // Advance active Hephaestus Forge rituals
        for ((dim, pos), result) in self.state.tick_forges() {
            if let Some(level) = host.level(&dim) {
                match result {
                    rules::RitualResult::UpgradeTier { target_tier } => {
                        let _ = game::set_block(host, level, pos, target_tier.block_id());
                    }
                    rules::RitualResult::CreateItem { item_id, count } => {
                        if let Some(st) = game::stack(&*host, item_id, count) {
                            game::spawn_item(
                                host,
                                level,
                                [pos[0] as f64 + 0.5, pos[1] as f64 + 1.1, pos[2] as f64 + 0.5],
                                st,
                            );
                        }
                    }
                    rules::RitualResult::TransmuteInput { item_id } => {
                        if let Some(st) = game::stack(&*host, item_id, 1) {
                            game::spawn_item(
                                host,
                                level,
                                [pos[0] as f64 + 0.5, pos[1] as f64 + 1.1, pos[2] as f64 + 0.5],
                                st,
                            );
                        }
                    }
                }
            }
        }

        // Advance active Clibano combustion multiblocks
        for ((dim, pos), item_id, count, _res) in self.state.tick_clibanos() {
            if let Some(level) = host.level(&dim)
                && let Some(st) = game::stack(&*host, item_id, count)
            {
                game::spawn_item(
                    host,
                    level,
                    [pos[0] as f64 + 0.5, pos[1] as f64 + 1.1, pos[2] as f64 + 0.5],
                    st,
                );
            }
        }

        // Black Hole item consumption & XP orb emission every 10 ticks
        if tick % 10 == 0 {
            let positions: Vec<WorldPos> = game::lock(&self.state.black_holes).keys().cloned().collect();
            for (dim, pos) in positions {
                let Some(level) = host.level(&dim) else { continue };
                let cx = pos[0] as f64 + 0.5;
                let cy = pos[1] as f64 + 0.5;
                let cz = pos[2] as f64 + 0.5;
                let min = [cx - 3.0, cy - 3.0, cz - 3.0];
                let max = [cx + 3.0, cy + 3.0, cz + 3.0];
                let Some(entities) = level.entities_in(&*host, min, max) else { continue };
                let mut eaten = 0u32;
                for ent in entities {
                    if let Some(kind) = ent.kind(&*host)
                        && kind.id(&*host) == "minecraft:item"
                        && ent.remove(host, RemovalReason::Discarded)
                    {
                        eaten += 1;
                    }
                }
                if eaten > 0 {
                    let orbs = game::lock(&self.state.black_holes)
                        .entry((dim, pos))
                        .or_default()
                        .consume_items(eaten);
                    if orbs > 0
                        && let Some(st) = game::stack(&*host, "forbidden_arcanus:xpetrified_orb", orbs)
                    {
                        game::spawn_item(host, level, [cx, cy + 0.6, cz], st);
                    }
                }
            }
        }

        // Passive Aureal recovery / Wardstone purification every 200 ticks (10s)
        if tick % 200 == 0 {
            self.state.tick_players_aureal();
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else { return };
        let uuid = event.player.uuid();
        let Some(living) = host.living(event.player.entity()) else { return };

        // Spectral Eye Amulet -> Night Vision
        let active = self.state.with_player_aureal(uuid, |pa| pa.amulet_active);
        if active && let Some(nv) = host.effect_key("minecraft:night_vision") {
            let eff = ActiveEffect::new(nv, 220, 0, false, false, false);
            living.add_effect(host, &eff);
        }

        // Aquatic helmet modifier -> Water Breathing
        if let Some(helm) = living.equipment(&*host, EquipmentSlot::Head)
            && game::get_str_component(&helm, COMP_MODIFIER).as_deref() == Some("aquatic")
            && let Some(wb) = host.effect_key("minecraft:water_breathing")
        {
            let eff = ActiveEffect::new(wb, 220, 0, false, false, false);
            living.add_effect(host, &eff);
        }

        // Eternal modifier -> keep main hand, off hand, and equipped armor undamaged
        for hand in [Hand::Main, Hand::Off] {
            if let Some(mut st) = living.hand_item(&*host, hand)
                && st.damage() > 0
                && game::get_str_component(&st, COMP_MODIFIER).as_deref() == Some("eternal")
            {
                st.set_damage(0);
                let _ = living.set_hand_item(host, hand, Some(st));
            }
        }
        for slot in [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet] {
            if let Some(mut st) = living.equipment(&*host, slot)
                && st.damage() > 0
                && game::get_str_component(&st, COMP_MODIFIER).as_deref() == Some("eternal")
            {
                st.set_damage(0);
                let _ = living.set_equipment(host, slot, Some(st));
            }
        }

        // Obsidian Skull passive Fire Resistance (scanned every 20 ticks to stay cheap)
        let tick = *game::lock(&self.state.tick_counter);
        if tick % 20 == 0
            && let Some(items) = event.player.entity().capability(host, &ENTITY_ITEMS, ())
        {
            let count = items.size(host);
            let has_skull = (0..count).any(|i| {
                items.resource(host, i).is_some_and(|res| {
                    let item_id = game::item_name(&*host, res.item());
                    rules::is_obsidian_skull(&item_id)
                })
            });
            if has_skull && let Some(fr) = host.effect_key("minecraft:fire_resistance") {
                let eff = ActiveEffect::new(fr, 260, 0, false, false, true);
                living.add_effect(host, &eff);
            }
        }

        // Magnetized boots modifier -> pull nearby dropped items toward the player
        if let Some(boots) = living.equipment(&*host, EquipmentSlot::Feet)
            && game::get_str_component(&boots, COMP_MODIFIER).as_deref() == Some("magnetized")
            && let Some(dim) = event.player.dimension(&*host)
            && let Some(level) = host.level(&dim.to_string())
            && let Some(ppos) = event.player.entity().position(&*host)
        {
            let min = [ppos[0] - 5.0, ppos[1] - 3.0, ppos[2] - 5.0];
            let max = [ppos[0] + 5.0, ppos[1] + 3.0, ppos[2] + 5.0];
            if let Some(entities) = level.entities_in(&*host, min, max) {
                for ent in entities {
                    let is_item = ent.kind(&*host).is_some_and(|k| k.id(&*host) == "minecraft:item");
                    if !is_item {
                        continue;
                    }
                    if let Some(epos) = ent.position(&*host) {
                        let dx = ppos[0] - epos[0];
                        let dy = ppos[1] + 0.5 - epos[1];
                        let dz = ppos[2] - epos[2];
                        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                        if dist > 0.35 && dist < 5.5 {
                            let scale = 0.25 / dist;
                            ent.set_velocity(host, [dx * scale, dy * scale, dz * scale]);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};
    use std::collections::HashSet;

    #[test]
    fn registers_all_blocks_and_items_without_sound_group_bugs() {
        let blocks = ForbiddenArcanus::build_blocks();
        let items = ForbiddenArcanus::build_items();
        let comps = COMPONENTS;

        assert_eq!(blocks.len(), 146);
        assert_eq!(items.len(), 113);
        assert_eq!(comps.len(), 8);

        let mut seen_blocks = HashSet::new();
        for b in &blocks {
            assert!(b.id.starts_with("forbidden_arcanus:"), "bad block id: {}", b.id);
            assert!(seen_blocks.insert(b.id.clone()), "duplicate block id: {}", b.id);
            assert_ne!(b.template, "minecraft:air", "air cannot be a block template");
            assert!(
                !matches!(b.template.as_str(), "minecraft:deepslate") || b.id == "arcane_polished_darkstone_pillar",
                "non-axis block {} should not inherit axis-bearing minecraft:deepslate",
                b.id
            );
            if let Some(snd) = &b.properties.sounds {
                assert!(
                    snd.starts_with("minecraft:"),
                    "sounds must be a vanilla block id, got {} on {}",
                    snd,
                    b.id
                );
            }
        }
        let mut seen_items = HashSet::new();
        for it in &items {
            assert!(it.id.starts_with("forbidden_arcanus:"), "bad item id: {}", it.id);
            assert!(seen_items.insert(it.id.clone()), "duplicate item id: {}", it.id);
        }
    }

    #[test]
    fn registers_cleanly_on_fake_host_and_runs_commands() {
        let mod_impl = ForbiddenArcanus::default();
        let state = mod_impl.state();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        mod_impl.register_commands(&mut host, &mut RegisterCommandsEvent { commands: &mut cmds });

        assert_eq!(cmds.len(), COMMANDS.len());
        assert!(cmds.iter().any(|c| c.usage == "fa status"));
        assert!(cmds.iter().any(|c| c.usage == "fa aureal add <amount:integer>"));
        assert!(cmds.iter().any(|c| c.usage == "fa aureal set <amount:integer>"));
        assert!(cmds.iter().any(|c| c.usage == "fa aureal corrupt <amount:integer>"));
        assert!(cmds.iter().all(|c| !c.usage.contains(":int>")), "must use :integer, never :int");

        let entries = vec![ModEntry::new("forbidden_arcanus", Box::new(mod_impl))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut dispatched = Vec::new();
            mod_api::dispatch_register_commands(&mut host, &mut dispatched);
            assert_eq!(dispatched.len(), COMMANDS.len());

            state.with_player_aureal(42, |pa| {
                pa.aureal = 30;
                pa.add_corruption(40);
            });
            let p = state.with_player_aureal(42, |pa| (pa.aureal, pa.corruption, pa.corruption_stage()));
            assert_eq!(p, (30, 40, 1));
        });
    }

    #[test]
    fn command_handler_reports_real_mod_data() {
        let mod_impl = ForbiddenArcanus::default();
        let mut host = FakeHost::new();
        let console = CommandSource::Console { permission: PermissionLevel::Owners };

        let mk = |lits: &[&str]| {
            CommandInvocation::new(
                lits.iter().map(|s| (*s).to_string()).collect(),
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            )
        };

        let tiers = mod_impl.handle_command(&mut host, &console, &mk(&["fa", "forge", "tiers"])).unwrap();
        assert!(tiers.contains("T1(A:1000,S:10,B:10000,XP:900)"));
        assert!(tiers.contains("T5(A:20000,S:1000,B:100000,XP:7500)"));

        let rituals = mod_impl.handle_command(&mut host, &console, &mk(&["fa", "forge", "rituals"])).unwrap();
        assert!(rituals.contains("(22)"));
        assert!(rituals.contains("eternal_stella"));
        assert!(rituals.contains("upgrade_tier_5"));

        let clibano = mod_impl.handle_command(&mut host, &console, &mk(&["fa", "clibano", "recipes"])).unwrap();
        assert!(clibano.contains("(15)"));
        assert!(clibano.contains("obsidiansteel_ingot"));

        let res = mod_impl.handle_command(&mut host, &console, &mk(&["fa", "residues"])).unwrap();
        assert!(res.contains("(11)"));
        assert!(res.contains("deorum:1->2xforbidden_arcanus:deorum_nugget"));

        let mods = mod_impl.handle_command(&mut host, &console, &mk(&["fa", "modifier", "list"])).unwrap();
        assert!(mods.contains("(6)"));
        assert!(mods.contains("soulbound"));
    }

    #[test]
    fn forge_ritual_ticks_to_completion_in_runtime_state() {
        let mod_impl = ForbiddenArcanus::default();
        let state = mod_impl.state();
        let key = ("minecraft:overworld".to_string(), [0, 64, 0]);
        {
            let mut forges = game::lock(&state.forges);
            let mut f = rules::ForgeState::new(rules::ForgeTier::Three);
            f.add_essence(rules::EssenceType::Aureal, 100);
            f.add_essence(rules::EssenceType::Blood, 1000);
            f.add_essence(rules::EssenceType::Souls, 1);
            f.main_item = Some("minecraft:diamond_block".to_string());
            forges.insert(key.clone(), f);
        }
        {
            let mut peds = game::lock(&state.pedestals);
            for off in rules::PEDESTAL_OFFSETS.iter().take(3) {
                peds.insert(("minecraft:overworld".to_string(), [off[0], 64 + off[1], off[2]]), "forbidden_arcanus:xpetrified_orb".to_string());
            }
            let off3 = rules::PEDESTAL_OFFSETS[3];
            peds.insert(("minecraft:overworld".to_string(), [off3[0], 64 + off3[1], off3[2]]), "forbidden_arcanus:stellarite_piece".to_string());
        }
        let peds_around = state.pedestal_items_around("minecraft:overworld", [0, 64, 0]);
        assert_eq!(peds_around.len(), 4);
        let started = {
            let mut forges = game::lock(&state.forges);
            forges.get_mut(&key).unwrap().try_start_ritual(&peds_around, 6000)
        };
        assert_eq!(started.map(|r| r.id), Some("eternal_stella"));
        state.consume_pedestal_inputs("minecraft:overworld", [0, 64, 0], started.unwrap().inputs);
        assert!(state.pedestal_items_around("minecraft:overworld", [0, 64, 0]).is_empty());

        let mut completed = Vec::new();
        for _ in 0..rules::RITUAL_LIGHTNING_THRESHOLD {
            completed.extend(state.tick_forges());
        }
        assert_eq!(
            completed,
            vec![(key, rules::RitualResult::CreateItem { item_id: "forbidden_arcanus:eternal_stella", count: 1 })]
        );
    }

    #[test]
    fn clibano_runtime_smelts_dual_input_and_compacts_residues() {
        let mod_impl = ForbiddenArcanus::default();
        let state = mod_impl.state();
        let key = ("minecraft:overworld".to_string(), [10, 65, -4]);
        {
            let mut clibanos = game::lock(&state.clibanos);
            let mut rt = ClibanoRuntime::new(1234);
            rt.state.enhancer = Some(rules::Enhancer::ArtisanRelic);
            rt.state.fire_type = rules::ClibanoFireType::EnchantedFire;
            rt.state.fuel_ticks = 500;
            rt.first_input = Some("minecraft:obsidian".to_string());
            rt.second_input = Some("minecraft:raw_iron".to_string());
            clibanos.insert(key.clone(), rt);
        }
        let mut results = Vec::new();
        for _ in 0..45 {
            results.extend(state.tick_clibanos());
        }
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, key);
        assert_eq!(results[0].1, "forbidden_arcanus:obsidiansteel_ingot");
        assert_eq!(results[0].2, 1);

        // Verify residue compaction
        let compacted = {
            let mut clibanos = game::lock(&state.clibanos);
            let rt = clibanos.get_mut(&key).unwrap();
            rt.state.residues.add(rules::ResidueType::Deorum, 3);
            rt.state.residues.add(rules::ResidueType::Iron, 9);
            rt.state.residues.combine_all()
        };
        assert_eq!(
            compacted,
            vec![
                ("forbidden_arcanus:deorum_nugget", 6),
                ("minecraft:iron_block", 1),
            ]
        );
    }

}
