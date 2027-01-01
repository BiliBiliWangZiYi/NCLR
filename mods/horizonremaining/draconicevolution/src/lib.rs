//! Horizon port of Draconic Evolution (`draconicevolution`).
//!
//! Pure domain rules live in `rules/mod.rs` and `rules/{energy,fusion,reactor,modules,world}.rs`
//! (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon host glue (`Hooks`, `BlockPart`, `BlockEntityPart`, `ItemPart`, `ENERGY_LONG`,
//! commands, ticks, loot) lives here.

pub mod rules;
mod game;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use mod_api::*;
use rules::energy::{
    core_capacity, requires_adv_stabilizers, CrystalKind, CrystalNetwork, CrystalNode, OpStorage,
};
use rules::fusion::{find_recipe, FusionJob, FusionPhase, FUSION_RECIPES};
use rules::modules::{find_module, ALL_MODULES};
use rules::reactor::ReactorSim;
use rules::world::{
    estimate_kaboom, should_drop_soul, DislocatorState, GuardianFightState, CHAOS_SHARD_DROP_COUNT,
};
use rules::{TechLevel, DE_BLOCKS, DE_NON_BLOCK_ITEM_COUNT};

/// Server command usages registered by Draconic Evolution.
/// Uses `<name:id>` for namespaced identifiers and `<name:integer>` for integers.
pub const COMMANDS: &[&str] = &[
    "de_info",
    "de_fusion <recipe:id>",
    "de_core <tier:integer>",
    "de_reactor status",
    "de_reactor charge",
    "de_reactor activate",
    "de_reactor shutdown",
    "de_reactor step <ticks:integer>",
    "de_dislocator blink <distance:integer>",
    "de_kaboom <radius:integer>",
    "de_respawn_guardian",
];

/// Shared mod runtime state protected by a Mutex for `Send + Sync`.
pub struct State {
    pub reactor: ReactorSim,
    pub fusion_jobs: BTreeMap<[i32; 3], FusionJob>,
    pub energy_cores: BTreeMap<[i32; 3], OpStorage>,
    pub crystals: CrystalNetwork,
    pub binder_selection: BTreeMap<u128, [i32; 3]>,
    pub guardian: GuardianFightState,
    pub dislocators: BTreeMap<u128, DislocatorState>,
    pub roll_counter: u32,
    pub ticks: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            reactor: ReactorSim::default(),
            fusion_jobs: BTreeMap::new(),
            energy_cores: BTreeMap::new(),
            crystals: CrystalNetwork::default(),
            binder_selection: BTreeMap::new(),
            guardian: GuardianFightState::default(),
            dislocators: BTreeMap::new(),
            roll_counter: 1,
            ticks: 0,
        }
    }
}

impl State {
    fn next_roll(&mut self) -> u32 {
        // Simple deterministic LCG for reproducible testing and zero external deps.
        self.roll_counter = self.roll_counter.wrapping_mul(1664525).wrapping_add(1013904223);
        self.roll_counter
    }

    /// Ensure an Energy Core storage slot exists at `pos` (defaults to Tier 1 = 45.5M OP).
    pub fn energy_core_mut(&mut self, pos: [i32; 3]) -> &mut OpStorage {
        self.energy_cores
            .entry(pos)
            .or_insert_with(|| OpStorage::for_core_tier(1).unwrap())
    }

    /// Ensure an Energy Crystal node exists at `pos` (defaults to Draconium Relay).
    pub fn crystal_node_mut(&mut self, pos: [i32; 3]) -> &mut CrystalNode {
        if self.crystals.get(pos).is_none() {
            self.crystals
                .add_node(CrystalNode::new(pos, CrystalKind::Relay, TechLevel::Draconium));
        }
        self.crystals.get_mut(pos).unwrap()
    }
}

#[derive(Default)]
pub struct Draconicevolution {
    state: Arc<Mutex<State>>,
}

/// Interactive block-entity part for DE's active machines, cores, and energy crystals.
/// Attached exclusively via `r.block_entity_part(&be_key, ...)` (never also `r.block_part`).
struct CoreBlockEntityPart {
    label: &'static str,
    state: Arc<Mutex<State>>,
}

#[mod_api::horizon_part]
impl BlockPart for CoreBlockEntityPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let player = event.click.player;
        let pos = event.click.pos;
        let msg = {
            let st = game::lock(&self.state);
            match self.label {
                "reactor_core" => format!(
                    "[DE Reactor] state={} temp={:.1}C shield={:.0}/{:.0} sat={} fuel={:.0}",
                    st.reactor.state.name(),
                    st.reactor.temperature,
                    st.reactor.shield_charge,
                    st.reactor.max_shield_charge,
                    game::fmt_energy(st.reactor.saturation),
                    st.reactor.reactable_fuel,
                ),
                "energy_core" => match st.energy_cores.get(&pos) {
                    Some(storage) => format!(
                        "[DE Energy Core] {}/{} ({:.1}%) | T1={} .. T7={} | T8=i64::MAX",
                        game::fmt_energy(storage.energy),
                        game::fmt_energy(storage.capacity),
                        storage.fill_ratio() * 100.0,
                        game::fmt_energy(core_capacity(1).unwrap_or(0)),
                        game::fmt_energy(core_capacity(7).unwrap_or(0)),
                    ),
                    None => format!(
                        "[DE Energy Core] T1={} .. T7={} | T8=i64::MAX",
                        game::fmt_energy(core_capacity(1).unwrap_or(0)),
                        game::fmt_energy(core_capacity(7).unwrap_or(0)),
                    ),
                },
                "crafting_core" => format!(
                    "[DE Fusion Core] recipes={} active_jobs={}",
                    FUSION_RECIPES.len(),
                    st.fusion_jobs.len(),
                ),
                "energy_crystal" => match st.crystals.get(pos) {
                    Some(node) => format!(
                        "[DE Crystal] tier={} energy={}/{} links={}",
                        node.tier.name(),
                        game::fmt_energy(node.storage.energy),
                        game::fmt_energy(node.storage.capacity),
                        node.links.len(),
                    ),
                    None => format!(
                        "[DE Crystal] uninitialized node (network size: {})",
                        st.crystals.node_count()
                    ),
                },
                other => format!("[DE {other}] ready"),
            }
        };
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CoreBlockEntityPart {}

/// 64-bit `LongEnergyHandler` exposing an Energy Core's `OpStorage` via `ENERGY_LONG`.
struct CoreEnergyHandler {
    pos: [i32; 3],
    state: Arc<Mutex<State>>,
}

impl CoreEnergyHandler {
    fn amount(&self, _host: &mut dyn ServerHost) -> u64 {
        let mut st = game::lock(&self.state);
        st.energy_core_mut(self.pos).energy.max(0) as u64
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u64 {
        let mut st = game::lock(&self.state);
        st.energy_core_mut(self.pos).capacity.max(0) as u64
    }

    fn insert(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u64) -> u64 {
        let req = amount.min(i64::MAX as u64) as i64;
        let mut st = game::lock(&self.state);
        st.energy_core_mut(self.pos).insert(req, false).max(0) as u64
    }

    fn extract(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u64) -> u64 {
        let req = amount.min(i64::MAX as u64) as i64;
        let mut st = game::lock(&self.state);
        st.energy_core_mut(self.pos).extract(req, false).max(0) as u64
    }
}

/// 64-bit `LongEnergyHandler` exposing a Crystal Network node's `OpStorage` via `ENERGY_LONG`.
struct CrystalEnergyHandler {
    pos: [i32; 3],
    state: Arc<Mutex<State>>,
}

impl CrystalEnergyHandler {
    fn amount(&self, _host: &mut dyn ServerHost) -> u64 {
        let mut st = game::lock(&self.state);
        st.crystal_node_mut(self.pos).storage.energy.max(0) as u64
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u64 {
        let mut st = game::lock(&self.state);
        st.crystal_node_mut(self.pos).storage.capacity.max(0) as u64
    }

    fn insert(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u64) -> u64 {
        let req = amount.min(i64::MAX as u64) as i64;
        let mut st = game::lock(&self.state);
        st.crystal_node_mut(self.pos).storage.insert(req, false).max(0) as u64
    }

    fn extract(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u64) -> u64 {
        let req = amount.min(i64::MAX as u64) as i64;
        let mut st = game::lock(&self.state);
        st.crystal_node_mut(self.pos).storage.extract(req, false).max(0) as u64
    }
}

/// 64-bit `LongEnergyHandler` exposing the Draconic Reactor:
/// `insert` feeds the containment shield field, `extract` draws saturation OP.
struct ReactorEnergyHandler {
    state: Arc<Mutex<State>>,
}

impl ReactorEnergyHandler {
    fn amount(&self, _host: &mut dyn ServerHost) -> u64 {
        let st = game::lock(&self.state);
        st.reactor.saturation.max(0) as u64
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u64 {
        let st = game::lock(&self.state);
        st.reactor.max_saturation.max(0) as u64
    }

    fn insert(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u64) -> u64 {
        let req = amount.min(i64::MAX as u64) as i64;
        let mut st = game::lock(&self.state);
        st.reactor.inject_field_energy(req).max(0) as u64
    }

    fn extract(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u64) -> u64 {
        let req = amount.min(i64::MAX as u64) as i64;
        let mut st = game::lock(&self.state);
        st.reactor.extract_energy(req).max(0) as u64
    }
}

/// Handles a crystal-binder click on a block position, creating a node if absent and
/// toggling bidirectional links on the second click.
pub fn handle_binder_click(state: &Mutex<State>, player: u128, pos: [i32; 3]) -> String {
    let mut st = game::lock(state);
    if st.crystals.get(pos).is_none() {
        st.crystals
            .add_node(CrystalNode::new(pos, CrystalKind::Relay, TechLevel::Draconium));
    }
    match st.binder_selection.remove(&player) {
        None => {
            st.binder_selection.insert(player, pos);
            format!(
                "[DE Crystal Binder] Selected node at {pos:?} (network size: {}). Click another node to link.",
                st.crystals.node_count()
            )
        }
        Some(prev) if prev == pos => {
            format!("[DE Crystal Binder] Cleared selection at {pos:?}.")
        }
        Some(prev) => match st.crystals.toggle_link(prev, pos) {
            Ok(true) => format!(
                "[DE Crystal Binder] Linked {prev:?} <-> {pos:?} (network size: {}).",
                st.crystals.node_count()
            ),
            Ok(false) => format!("[DE Crystal Binder] Unlinked {prev:?} <-> {pos:?}."),
            Err(err) => format!("[DE Crystal Binder] Link failed ({prev:?} -> {pos:?}): {err:?}."),
        },
    }
}

/// Interactive item part for `info_tablet`, `crystal_binder`, and dislocators.
struct DeItemPart {
    kind: &'static str,
    state: Arc<Mutex<State>>,
}

#[mod_api::horizon_part]
impl ItemPart for DeItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = event.player;
        let msg = match self.kind {
            "info_tablet" => format!(
                "Draconic Evolution — {} blocks, {} items ({} modules), {} fusion recipes. Try /de_info.",
                DE_BLOCKS.len(),
                DE_NON_BLOCK_ITEM_COUNT,
                ALL_MODULES.len(),
                FUSION_RECIPES.len(),
            ),
            "dislocator" | "advanced_dislocator" => {
                let mut st = game::lock(&self.state);
                let entry = st.dislocators.entry(player).or_default();
                if entry.fuel <= 0 {
                    entry.add_pearls(4);
                }
                match entry.try_blink(rules::world::DISLOCATOR_BLINK_RANGE) {
                    Some(dist) => format!(
                        "[DE Dislocator] Blink ready: range={dist}m, fuel={} remaining.",
                        entry.fuel
                    ),
                    None => format!(
                        "[DE Dislocator] Cooldown ({}t) or no fuel ({}).",
                        entry.cooldown_ticks, entry.fuel
                    ),
                }
            }
            "crystal_binder" => {
                let st = game::lock(&self.state);
                format!(
                    "[DE Crystal Binder] {} crystal nodes tracked in network.",
                    st.crystals.node_count()
                )
            }
            _ => return None,
        };
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        if self.kind != "crystal_binder" {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let msg = handle_binder_click(&self.state, event.player, event.pos);
        game::tell(host, event.player, msg);
        Some(InteractionResult::Success)
    }
}

/// Executes a registered Draconic Evolution command. Returns `None` if the command isn't ours.
pub fn run_command(state: &Mutex<State>, command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["de_info"] => {
            let st = game::lock(state);
            Some(format!(
                "Draconic Evolution: {} blocks, {} items ({} modules), {} fusion recipes, reactor={}, crystals={}, guardian_defeated={}",
                DE_BLOCKS.len(),
                DE_NON_BLOCK_ITEM_COUNT,
                ALL_MODULES.len(),
                FUSION_RECIPES.len(),
                st.reactor.state.name(),
                st.crystals.node_count(),
                st.guardian.defeated,
            ))
        }
        ["de_fusion"] => {
            let id_owned: String;
            let id = match command.argument("recipe") {
                Some(CommandArgumentValue::String(s)) => s.as_str(),
                Some(CommandArgumentValue::Id(i)) => {
                    id_owned = i.to_string();
                    id_owned.as_str()
                }
                _ => return Some("Usage: /de_fusion <recipe:id>".into()),
            };
            match find_recipe(id) {
                Some(r) => Some(format!(
                    "Fusion {}: tier={} energy={} catalyst={}x {} -> {}x {} ({} injectors)",
                    r.id,
                    r.tech_level.name(),
                    game::fmt_energy(r.total_energy),
                    r.catalyst_count,
                    r.catalyst,
                    r.result_count,
                    r.result,
                    r.total_ingredients(),
                )),
                None => Some(format!("Unknown fusion recipe: {id}")),
            }
        }
        ["de_core"] => {
            let Some(CommandArgumentValue::Integer(tier)) = command.argument("tier") else {
                return Some("Usage: /de_core <tier:integer> (1-8)".into());
            };
            if !(1..=8).contains(tier) {
                return Some(format!("Invalid Energy Core tier {tier}; must be 1..=8."));
            }
            let t = *tier as u8;
            let cap = core_capacity(t).unwrap();
            let stab = if requires_adv_stabilizers(t) {
                "advanced"
            } else {
                "basic"
            };
            Some(format!(
                "Energy Core Tier {t}: capacity={} ({} OP), stabilizers={stab} (max dist 16)",
                game::fmt_energy(cap),
                cap,
            ))
        }
        ["de_reactor", "status"] => {
            let st = game::lock(state);
            Some(format!(
                "Reactor: state={} temp={:.1}C shield={:.0}/{:.0} sat={} fuel={:.1}/{:.1} gen={:.0} OP/t",
                st.reactor.state.name(),
                st.reactor.temperature,
                st.reactor.shield_charge,
                st.reactor.max_shield_charge,
                game::fmt_energy(st.reactor.saturation),
                st.reactor.reactable_fuel,
                st.reactor.converted_fuel,
                st.reactor.generation_rate,
            ))
        }
        ["de_reactor", "charge"] => {
            let mut st = game::lock(state);
            let ok = st.reactor.charge();
            Some(if ok {
                "Reactor entering warming_up state.".into()
            } else {
                format!("Cannot charge reactor from state '{}'.", st.reactor.state.name())
            })
        }
        ["de_reactor", "activate"] => {
            let mut st = game::lock(state);
            let ok = st.reactor.activate();
            Some(if ok {
                "Reactor activated (running).".into()
            } else {
                format!(
                    "Cannot activate reactor (state={}, temp={:.1}C, shield={:.0}/{:.0}).",
                    st.reactor.state.name(),
                    st.reactor.temperature,
                    st.reactor.shield_charge,
                    st.reactor.max_shield_charge,
                )
            })
        }
        ["de_reactor", "shutdown"] => {
            let mut st = game::lock(state);
            let ok = st.reactor.shutdown();
            Some(if ok {
                "Reactor entering stopping state.".into()
            } else {
                format!("Cannot shut down reactor from state '{}'.", st.reactor.state.name())
            })
        }
        ["de_reactor", "step"] => {
            let Some(CommandArgumentValue::Integer(ticks)) = command.argument("ticks") else {
                return Some("Usage: /de_reactor step <ticks:integer>".into());
            };
            let n = (*ticks).clamp(1, 2000);
            let mut st = game::lock(state);
            for _ in 0..n {
                st.reactor.tick();
            }
            Some(format!(
                "Stepped reactor {n} ticks -> state={} temp={:.1}C sat={}",
                st.reactor.state.name(),
                st.reactor.temperature,
                game::fmt_energy(st.reactor.saturation),
            ))
        }
        ["de_dislocator", "blink"] => {
            let Some(CommandArgumentValue::Integer(distance)) = command.argument("distance") else {
                return Some("Usage: /de_dislocator blink <distance:integer>".into());
            };
            let clamped = (*distance).clamp(1, rules::world::DISLOCATOR_BLINK_RANGE);
            Some(format!(
                "Dislocator blink requested={distance} clamped={clamped}m (max={}m, cooldown={}t, {} blinks/pearl)",
                rules::world::DISLOCATOR_BLINK_RANGE,
                rules::world::DISLOCATOR_BLINK_COOLDOWN,
                rules::world::DISLOCATOR_BLINKS_PER_PEARL,
            ))
        }
        ["de_kaboom"] => {
            let Some(CommandArgumentValue::Integer(radius)) = command.argument("radius") else {
                return Some("Usage: /de_kaboom <radius:integer>".into());
            };
            let est = estimate_kaboom(*radius);
            Some(format!(
                "DE Kaboom estimate: radius={} approx_blocks={} equiv_energy={} OP (simulation only; terrain unchanged)",
                est.clamped_radius, est.approx_blocks, est.equivalent_fe,
            ))
        }
        ["de_respawn_guardian"] => {
            let mut st = game::lock(state);
            st.guardian.respawn();
            Some(format!(
                "Chaos Guardian arena reset at {:?} (crystals={}, shield={:.0}, health={:.0}).",
                st.guardian.arena_origin,
                st.guardian.active_crystals,
                st.guardian.guardian_shield,
                st.guardian.guardian_health,
            ))
        }
        _ => None,
    }
}

/// Advances all server-side Draconic Evolution simulations by one tick.
pub fn tick_state(state: &Mutex<State>) {
    let mut st = game::lock(state);
    st.ticks = st.ticks.wrapping_add(1);
    st.reactor.tick();
    st.guardian.tick();
    st.crystals.tick_balance();
    for dis in st.dislocators.values_mut() {
        dis.tick();
    }
    let completed: Vec<[i32; 3]> = st
        .fusion_jobs
        .iter_mut()
        .filter_map(|(&pos, job)| {
            let phase = job.tick(100_000);
            if phase == FusionPhase::Complete {
                Some(pos)
            } else {
                None
            }
        })
        .collect();
    for pos in completed {
        st.fusion_jobs.remove(&pos);
    }
}

#[mod_api::horizon_mod]
impl Hooks for Draconicevolution {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Register block entity types for DE's active machines/cores/crystals.
        let crafting_core = r
            .block_entity_type("crafting_core")
            .blocks(&["draconicevolution:crafting_core"])
            .build();
        let energy_core = r
            .block_entity_type("energy_core")
            .blocks(&["draconicevolution:energy_core"])
            .build();
        let reactor_core = r
            .block_entity_type("reactor_core")
            .blocks(&["draconicevolution:reactor_core"])
            .build();
        let flux_gate = r
            .block_entity_type("flux_gate")
            .blocks(&["draconicevolution:flux_gate"])
            .build();
        let fluid_gate = r
            .block_entity_type("fluid_gate")
            .blocks(&["draconicevolution:fluid_gate"])
            .build();
        let _grinder = r
            .block_entity_type("grinder")
            .blocks(&["draconicevolution:grinder"])
            .build();
        let _celestial = r
            .block_entity_type("celestial_manipulator")
            .blocks(&["draconicevolution:celestial_manipulator"])
            .build();
        let _disenchanter = r
            .block_entity_type("disenchanter")
            .blocks(&["draconicevolution:disenchanter"])
            .build();
        let creative_cap = r
            .block_entity_type("creative_op_capacitor")
            .blocks(&["draconicevolution:creative_op_capacitor"])
            .build();
        let energy_crystal = r
            .block_entity_type("energy_crystal")
            .blocks(&[
                "draconicevolution:basic_io_crystal",
                "draconicevolution:basic_relay_crystal",
                "draconicevolution:basic_wireless_crystal",
                "draconicevolution:wyvern_io_crystal",
                "draconicevolution:wyvern_relay_crystal",
                "draconicevolution:wyvern_wireless_crystal",
                "draconicevolution:draconic_io_crystal",
                "draconicevolution:draconic_relay_crystal",
                "draconicevolution:draconic_wireless_crystal",
            ])
            .build();

        // Attach BlockEntityPart ONLY (never also r.block_part for the same struct).
        for (be_key, label) in [
            (&crafting_core, "crafting_core"),
            (&energy_core, "energy_core"),
            (&reactor_core, "reactor_core"),
            (&flux_gate, "flux_gate"),
            (&fluid_gate, "fluid_gate"),
            (&energy_crystal, "energy_crystal"),
        ] {
            let _ = r.block_entity_part(
                be_key,
                CoreBlockEntityPart {
                    label,
                    state: self.state.clone(),
                },
            );
        }

        // Attach interactive ItemParts to key gadgets.
        for kind in ["info_tablet", "crystal_binder", "dislocator", "advanced_dislocator"] {
            let key = r.item_key(&format!("draconicevolution:{kind}"));
            r.item_part(
                key,
                DeItemPart {
                    kind,
                    state: self.state.clone(),
                },
            );
        }

        // Sanity-check module catalog on startup.
        for m in ALL_MODULES {
            let _ = find_module(m.id);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        tick_state(&self.state);
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        // Dragon Heart drop when an Ender Dragon dies.
        if let Some((_, kind)) = event.context.entity {
            if kind == "minecraft:ender_dragon" {
                if let Some(heart) = game::item_key(&*host, "draconicevolution:dragon_heart")
                    && let Some(stack) = ItemStack::new(heart, 1)
                {
                    event.drops.push(stack);
                }
            } else if event.context.weapon.is_some() {
                // Simplified Reaper mob soul drop roll when a weapon kills a mob.
                let roll = game::lock(&self.state).next_roll();
                let passive = matches!(
                    kind,
                    "minecraft:pig" | "minecraft:cow" | "minecraft:sheep" | "minecraft:chicken"
                );
                if should_drop_soul(1, passive, roll)
                    && let Some(soul) = game::item_key(&*host, "draconicevolution:mob_soul")
                    && let Some(stack) = ItemStack::new(soul, 1)
                {
                    event.drops.push(stack);
                }
            }
        }
        // Chaos Shard drops when breaking a Chaos Crystal.
        if let Some((_, block_state)) = event.context.block
            && game::block_name(&*host, Some(block_state.block()))
                == "draconicevolution:chaos_crystal"
            && let Some(shard) = game::item_key(&*host, "draconicevolution:chaos_shard")
            && let Some(stack) = ItemStack::new(shard, CHAOS_SHARD_DROP_COUNT)
        {
            event.drops.push(stack);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn cmd(literals: &[&str], args: &[(&str, CommandArgumentValue)]) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args.iter()
                .map(|(k, v)| CommandArgument::new((*k).to_owned(), v.clone()))
                .collect(),
            DimensionKey::OVERWORLD,
            [0.0; 3],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "draconicevolution",
            Box::new(Draconicevolution::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("draconicevolution"));
            assert_eq!(DE_BLOCKS.len(), 51);
            assert_eq!(ALL_MODULES.len(), 71);
            assert_eq!(FUSION_RECIPES.len(), 39);
        });
    }

    #[test]
    fn command_handlers_report_accurate_data() {
        let state = Mutex::new(State::default());

        let info = cmd(&["de_info"], &[]);
        let out = run_command(&state, &info).expect("de_info should handle");
        assert!(out.contains("51 blocks"));
        assert!(out.contains("39 fusion recipes"));

        let core = cmd(&["de_core"], &[("tier", CommandArgumentValue::Integer(7))]);
        let core_out = run_command(&state, &core).expect("de_core should handle");
        assert!(core_out.contains("2.14T OP"));
        assert!(core_out.contains("advanced"));

        let bad_core = cmd(&["de_core"], &[("tier", CommandArgumentValue::Integer(9))]);
        assert!(run_command(&state, &bad_core).unwrap().contains("Invalid"));

        let fusion = cmd(
            &["de_fusion"],
            &[(
                "recipe",
                CommandArgumentValue::String("draconicevolution:awakened_draconium_block".into()),
            )],
        );
        let fusion_out = run_command(&state, &fusion).expect("de_fusion should handle");
        assert!(fusion_out.contains("50.00M OP"));
        assert!(fusion_out.contains("wyvern"));

        let fusion_unqual = cmd(
            &["de_fusion"],
            &[(
                "recipe",
                CommandArgumentValue::String("minecraft:awakened_core".into()),
            )],
        );
        let fusion_unqual_out = run_command(&state, &fusion_unqual).expect("de_fusion should strip minecraft:");
        assert!(fusion_unqual_out.contains("1.00M OP"));
        assert!(fusion_unqual_out.contains("wyvern"));

        let bad_fusion = cmd(
            &["de_fusion"],
            &[(
                "recipe",
                CommandArgumentValue::String("draconicevolution:nonexistent".into()),
            )],
        );
        assert!(run_command(&state, &bad_fusion)
            .unwrap()
            .contains("Unknown fusion recipe"));
    }

    #[test]
    fn reactor_commands_drive_state_machine() {
        let state = Mutex::new(State::default());

        assert!(run_command(&state, &cmd(&["de_reactor", "charge"], &[]))
            .unwrap()
            .contains("warming_up"));

        let step_out = run_command(
            &state,
            &cmd(&["de_reactor", "step"], &[("ticks", CommandArgumentValue::Integer(250))]),
        )
        .unwrap();
        assert!(step_out.contains("2000.0C"));

        assert!(run_command(&state, &cmd(&["de_reactor", "activate"], &[]))
            .unwrap()
            .contains("running"));

        assert!(run_command(&state, &cmd(&["de_reactor", "shutdown"], &[]))
            .unwrap()
            .contains("stopping"));
    }

    #[test]
    fn kaboom_and_guardian_commands_work() {
        let state = Mutex::new(State::default());

        let out = run_command(
            &state,
            &cmd(&["de_kaboom"], &[("radius", CommandArgumentValue::Integer(5))]),
        )
        .unwrap();
        assert!(out.contains("radius=10")); // clamped to min 10

        {
            let mut st = game::lock(&state);
            st.guardian.active_crystals = 0;
            st.guardian.damage_guardian(20_000.0, true);
            assert!(st.guardian.defeated);
        }
        let r_out = run_command(&state, &cmd(&["de_respawn_guardian"], &[])).unwrap();
        assert!(r_out.contains("crystals=14"));
        assert!(!game::lock(&state).guardian.defeated);
    }

    #[test]
    fn crystal_binder_two_click_linking_and_unlinking() {
        let state = Mutex::new(State::default());
        let p = 42u128;

        let s1 = handle_binder_click(&state, p, [0, 64, 0]);
        assert!(s1.contains("Selected node"));
        let s2 = handle_binder_click(&state, p, [10, 64, 0]);
        assert!(s2.contains("Linked"));
        assert_eq!(
            game::lock(&state).crystals.get([0, 64, 0]).unwrap().links,
            vec![[10, 64, 0]]
        );

        let _ = handle_binder_click(&state, p, [0, 64, 0]);
        let s4 = handle_binder_click(&state, p, [10, 64, 0]);
        assert!(s4.contains("Unlinked"));
        assert!(game::lock(&state)
            .crystals
            .get([0, 64, 0])
            .unwrap()
            .links
            .is_empty());

        let _ = handle_binder_click(&state, p, [0, 64, 0]);
        let s_far = handle_binder_click(&state, p, [100, 64, 0]);
        assert!(s_far.contains("Link failed"));
    }

    #[test]
    fn energy_long_handlers_handle_64bit_op_amounts() {
        let state = Arc::new(Mutex::new(State::default()));
        game::lock(&state)
            .energy_cores
            .insert([1, 2, 3], OpStorage::for_core_tier(7).unwrap());

        let mut host = FakeHost::new();
        let handler = CoreEnergyHandler {
            pos: [1, 2, 3],
            state: state.clone(),
        };
        assert_eq!(handler.capacity(&mut host), 2_140_000_000_000);
        let moved = host.transaction(|h, tx| {
            let inserted = handler.insert(h, tx, 1_500_000_000_000);
            let extracted = handler.extract(h, tx, 500_000_000_000);
            Ok::<(u64, u64), ()>((inserted, extracted))
        });
        assert_eq!(moved, Ok((1_500_000_000_000, 500_000_000_000)));
        assert_eq!(handler.amount(&mut host), 1_000_000_000_000);

        let r_handler = ReactorEnergyHandler {
            state: state.clone(),
        };
        let field_in = host.transaction(|h, tx| Ok::<u64, ()>(r_handler.insert(h, tx, 100_000)));
        assert_eq!(field_in, Ok(100_000));
    }

    #[test]
    fn server_tick_and_commands_via_fake_host() {
        let entries = vec![ModEntry::new(
            "draconicevolution",
            Box::new(Draconicevolution::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut reg_ev = RegisterCommandsEvent { commands: &mut cmds };
            let m = Draconicevolution::default();
            m.register_commands(&mut host, &mut reg_ev);
            assert_eq!(cmds.len(), COMMANDS.len());

            // Ensure command syntax follows Horizon typed placeholder conventions.
            for c in &cmds {
                assert!(
                    !c.usage.contains("<tier>") && !c.usage.contains("<recipe:word>"),
                    "bad placeholder in {}",
                    c.usage
                );
            }

            // Advance server simulation state and verify fusion/crystal/dislocator/reactor ticking.
            let recipe = find_recipe("wyvern_crafting_injector").unwrap();
            let job = FusionJob::start(recipe, TechLevel::Chaotic).unwrap();
            {
                let mut st = game::lock(&m.state);
                st.fusion_jobs.insert([0, 64, 0], job);
                st.crystals.add_node(CrystalNode::new([1, 64, 0], CrystalKind::Relay, TechLevel::Draconium));
                st.crystals.add_node(CrystalNode::new([5, 64, 0], CrystalKind::Relay, TechLevel::Draconium));
                st.crystals.toggle_link([1, 64, 0], [5, 64, 0]).unwrap();
                st.crystals.get_mut([1, 64, 0]).unwrap().storage.insert(64_000, false);
                let d = st.dislocators.entry(1).or_default();
                d.add_pearls(1);
                d.try_blink(10);
            }
            tick_state(&m.state);
            {
                let st = game::lock(&m.state);
                assert_eq!(st.ticks, 1);
                assert_eq!(st.crystals.get([5, 64, 0]).unwrap().storage.energy, 32_000);
                assert_eq!(st.dislocators.get(&1).unwrap().cooldown_ticks, 4);
            }
            for _ in 0..119 {
                tick_state(&m.state);
            }
            assert!(game::lock(&m.state).fusion_jobs.is_empty());
        });
    }
}
