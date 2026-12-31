//! Clean-room Horizon port of Immersive Engineering (`immersiveengineering`).
//!
//! Pure domain rules live in `rules.rs`, `energy.rs`, `machines.rs`, `multiblock.rs`,
//! `minerals.rs`, and `tools.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue (`Hooks`, `Parts`, `Registrar`, `ENERGY` capability, commands, ticks)
//! lives here and in `game.rs`.

pub mod energy;
pub mod machines;
pub mod minerals;
pub mod multiblock;
pub mod rules;
pub mod tools;

mod game;

use energy::{CapacitorState, CapacitorTier, ConnectError, ConnectorKind, SideMode, WireKind, WireNetwork};
use game::{block_at, dimension_id, face_index, item_id, lock, tell};
use machines::{CoreDrillState, DieselGeneratorState};
use minerals::MineralStore;
use mod_api::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

const COMMANDS: [&str; 7] = [
    "ie status",
    "ie energy",
    "ie mineral list",
    "ie mineral get",
    "ie mineral put <mineral:id>",
    "ie mineral setdepletion <depletion:integer>",
    "ie clearshaders",
];

/// Shared mod state across hooks, parts, and capability handlers.
#[derive(Default)]
pub struct State {
    networks: Mutex<HashMap<String, WireNetwork>>,
    pending_coil: Mutex<HashMap<u128, (String, [i32; 3], WireKind)>>,
    capacitors: Mutex<HashMap<(String, [i32; 3]), CapacitorState>>,
    diesel_gens: Mutex<HashMap<(String, [i32; 3]), DieselGeneratorState>>,
    core_drills: Mutex<HashMap<(String, [i32; 3]), CoreDrillState>>,
    core_drill_results: Mutex<BTreeMap<(String, [i32; 3]), String>>,
    thermo_positions: Mutex<Vec<(String, [i32; 3])>>,
    minerals: Mutex<MineralStore>,
    faraday_by_entity: Mutex<HashMap<i32, u8>>,
    player_entity_ids: Mutex<HashMap<u128, i32>>,
    last_net_moved: Mutex<u32>,
    last_net_lost: Mutex<u32>,
    world_seed: Mutex<u64>,
}

impl State {
    fn ensure_capacitor(&self, dim: &str, pos: [i32; 3], tier: CapacitorTier) {
        let mut caps = lock(&self.capacitors);
        caps.entry((dim.to_string(), pos))
            .or_insert_with(|| CapacitorState::new(tier));
    }

    fn cap_amount(&self, dim: &str, pos: [i32; 3]) -> u32 {
        lock(&self.capacitors)
            .get(&(dim.to_string(), pos))
            .map_or(0, |c| c.stored)
    }

    fn cap_capacity(&self, dim: &str, pos: [i32; 3]) -> u32 {
        lock(&self.capacitors)
            .get(&(dim.to_string(), pos))
            .map_or(0, |c| c.capacity())
    }

    fn cap_max_io(&self, dim: &str, pos: [i32; 3]) -> u32 {
        lock(&self.capacitors)
            .get(&(dim.to_string(), pos))
            .map_or(0, |c| c.max_io())
    }

    fn cap_insert(&self, dim: &str, pos: [i32; 3], amount: u32) -> u32 {
        let mut caps = lock(&self.capacitors);
        if let Some(c) = caps.get_mut(&(dim.to_string(), pos)) {
            c.insert(amount)
        } else {
            0
        }
    }

    fn cap_extract(&self, dim: &str, pos: [i32; 3], amount: u32) -> u32 {
        let mut caps = lock(&self.capacitors);
        if let Some(c) = caps.get_mut(&(dim.to_string(), pos)) {
            c.extract(amount)
        } else {
            0
        }
    }

    /// Find the first capacitor block adjacent to `connector_pos`, if any.
    fn adjacent_capacitor(&self, dim: &str, connector_pos: [i32; 3]) -> Option<[i32; 3]> {
        let caps = lock(&self.capacitors);
        for off in rules::FACE_OFFSETS {
            let p = rules::add_pos(connector_pos, off);
            if caps.contains_key(&(dim.to_string(), p)) {
                return Some(p);
            }
        }
        None
    }

    /// Record worn Faraday piece count for an entity.
    fn set_faraday(&self, entity_id: i32, pieces: u8) {
        if pieces == 0 {
            lock(&self.faraday_by_entity).remove(&entity_id);
        } else {
            lock(&self.faraday_by_entity).insert(entity_id, pieces.min(4));
        }
    }

    /// Return the Faraday attenuation multiplier in `[0.0, 1.0]` for an entity.
    fn shock_multiplier(&self, entity_id: i32) -> f32 {
        let pieces = lock(&self.faraday_by_entity)
            .get(&entity_id)
            .copied()
            .unwrap_or(0);
        (1.0 - f32::from(pieces.min(4)) * 0.25).max(0.0)
    }

    /// One tick of the energy network distribution across all dimensions.
    fn pump_networks(&self) {
        let dims: Vec<String> = lock(&self.networks).keys().cloned().collect();
        let mut total_moved = 0u32;
        let mut total_lost = 0u32;
        for dim in dims {
            let net = match lock(&self.networks).get(&dim).cloned() {
                Some(n) => n,
                None => continue,
            };
            let mut node_cap: BTreeMap<[i32; 3], [i32; 3]> = BTreeMap::new();
            for (pos, _k) in net.edges().iter().flat_map(|e| [(e.a, e.kind), (e.b, e.kind)]) {
                if !node_cap.contains_key(&pos)
                    && let Some(cp) = self.adjacent_capacitor(&dim, pos)
                {
                    node_cap.insert(pos, cp);
                }
            }
            let report = net.distribute(
                |pos| {
                    node_cap
                        .get(&pos)
                        .map_or(0, |&cp| self.cap_amount(&dim, cp).min(self.cap_max_io(&dim, cp)))
                },
                |pos| {
                    node_cap.get(&pos).map_or(0, |&cp| {
                        let room = self.cap_capacity(&dim, cp).saturating_sub(self.cap_amount(&dim, cp));
                        room.min(self.cap_max_io(&dim, cp))
                    })
                },
                |pos, delta| {
                    if let Some(&cp) = node_cap.get(&pos) {
                        if delta < 0 {
                            let _ = self.cap_extract(&dim, cp, (-delta) as u32);
                        } else if delta > 0 {
                            let _ = self.cap_insert(&dim, cp, delta as u32);
                        }
                    }
                },
            );
            total_moved = total_moved.saturating_add(report.total_moved);
            total_lost = total_lost.saturating_add(report.total_lost);
        }
        *lock(&self.last_net_moved) = total_moved;
        *lock(&self.last_net_lost) = total_lost;
    }
}

/// Transactional Horizon `ENERGY` capability backed by `State::capacitors`.
struct IeEnergyHandler {
    state: Arc<State>,
    dim: String,
    pos: [i32; 3],
}

impl EnergyHandler for IeEnergyHandler {
    fn amount(&self, _host: &mut dyn ServerHost) -> u32 {
        self.state.cap_amount(&self.dim, self.pos)
    }

    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        self.state.cap_capacity(&self.dim, self.pos)
    }

    fn insert(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u32) -> u32 {
        self.state.cap_insert(&self.dim, self.pos, amount)
    }

    fn extract(&self, _host: &mut dyn ServerHost, _tx: &Transaction, amount: u32) -> u32 {
        self.state.cap_extract(&self.dim, self.pos, amount)
    }
}

// ─── Block Parts ─────────────────────────────────────────────────────────────

/// Razor Wire: slows entities moving through it and deals contact damage.
struct RazorWirePart;

#[mod_api::horizon_part]
impl BlockPart for RazorWirePart {
    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        event.effects.run_before(
            InsideEffect::Freeze,
            EntityWrite::StuckIn([0.25, 0.05, 0.25]),
        );
        event.effects.run_before(
            InsideEffect::Freeze,
            EntityWrite::Hurt {
                source: None,
                amount: 2.0,
            },
        );
    }
}

// ─── BlockEntity Parts ───────────────────────────────────────────────────────

struct CapacitorPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CapacitorPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CapacitorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let dim = dimension_id(host);
        let id = block_at(host, level, event.pos);
        if let Some(tier) = CapacitorTier::from_block_id(&id) {
            self.0.ensure_capacitor(&dim, event.pos, tier);
        }
    }
}

struct ConnectorPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ConnectorPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ConnectorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let dim = dimension_id(host);
        let id = block_at(host, level, event.pos);
        if let Some(kind) = ConnectorKind::from_block_id(&id) {
            lock(&self.0.networks)
                .entry(dim)
                .or_default()
                .register_node(event.pos, kind);
        }
    }
}

struct MachinePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for MachinePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for MachinePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let dim = dimension_id(host);
        let id = block_at(host, level, event.pos);
        match id.as_str() {
            "immersiveengineering:dynamo" => {
                let mut list = lock(&self.0.thermo_positions);
                let key = (dim, event.pos);
                if !list.contains(&key) {
                    list.push(key);
                }
            }
            "immersiveengineering:diesel_generator" => {
                let generated = lock(&self.0.diesel_gens)
                    .entry((dim.clone(), event.pos))
                    .or_default()
                    .tick();
                if generated > 0 {
                    for off in rules::FACE_OFFSETS {
                        let np = rules::add_pos(event.pos, off);
                        let moved = self.0.cap_insert(&dim, np, generated);
                        if moved > 0 {
                            break;
                        }
                    }
                }
            }
            "immersiveengineering:sample_drill" => {
                let finished = lock(&self.0.core_drills)
                    .entry((dim.clone(), event.pos))
                    .or_default()
                    .tick();
                if finished {
                    let (cx, cz) = rules::chunk_of(event.pos);
                    let seed = *lock(&self.0.world_seed);
                    let (vein, depl) = lock(&self.0.minerals).get(seed, &dim, cx, cz);
                    let msg = match vein {
                        Some(v) => format!(
                            "[IE Core Sample] Chunk ({cx}, {cz}): {} (depletion {depl}/{})",
                            v.label,
                            minerals::MAX_VEIN_OPERATIONS
                        ),
                        None => format!("[IE Core Sample] Chunk ({cx}, {cz}): No mineral deposit"),
                    };
                    lock(&self.0.core_drill_results).insert((dim, event.pos), msg);
                }
            }
            _ => {}
        }
    }
}

// ─── Item Parts ──────────────────────────────────────────────────────────────

/// Engineer's Glider: enables elytra-style gliding when worn.
struct GliderPart;

#[mod_api::horizon_part]
impl ItemPart for GliderPart {
    fn item_can_glide(&self, _host: &dyn Host, event: &mut ItemCanGlideEvent<'_>) -> Option<bool> {
        Some(event.can_glide || event.entity.is_some())
    }
}

/// Engineer's Hammer: forms IE multiblocks (Coke Oven, Blast Furnace, Alloy Kiln).
struct HammerPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for HammerPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let formed = multiblock::try_form_multiblock(event.pos, |p| block_at(host, level, p));
        if let Some(mb) = formed {
            let _ = game::set_block(host, level, mb.origin, mb.kind.id());
            tell(
                host,
                event.player,
                format!(
                    "[IE] Formed {} at ({}, {}, {})",
                    mb.kind.label(),
                    mb.origin[0],
                    mb.origin[1],
                    mb.origin[2]
                ),
            );
            return Some(InteractionResult::SuccessServer);
        }
        // On a capacitor, hammer cycles side I/O mode just like IE.
        let dim = dimension_id(host);
        let id = block_at(host, level, event.pos);
        if let Some(tier) = CapacitorTier::from_block_id(&id) {
            self.0.ensure_capacitor(&dim, event.pos, tier);
            let f = face_index(event.face);
            let next = lock(&self.0.capacitors)
                .get_mut(&(dim, event.pos))
                .map(|c| c.cycle_side(f))
                .unwrap_or(SideMode::None);
            tell(
                host,
                event.player,
                format!("[IE] {} side set to {}", rules::face_name(f), next.label()),
            );
            return Some(InteractionResult::SuccessServer);
        }
        if id == "immersiveengineering:sample_drill" {
            if let Some(msg) = lock(&self.0.core_drill_results)
                .get(&(dim.clone(), event.pos))
                .cloned()
            {
                tell(host, event.player, msg);
            } else {
                let (cx, cz) = rules::chunk_of(event.pos);
                let progress = lock(&self.0.core_drills)
                    .get(&(dim, event.pos))
                    .map_or(0, |d| d.progress);
                tell(
                    host,
                    event.player,
                    format!(
                        "[IE Core Sample] Chunk ({cx}, {cz}): sampling {progress}/{}",
                        machines::CORE_DRILL_TIME_TICKS
                    ),
                );
            }
            return Some(InteractionResult::SuccessServer);
        }
        None
    }
}

/// Wire Coils: two-click linking between compatible connectors/relays.
struct WireCoilPart {
    state: Arc<State>,
    kind: WireKind,
}

#[mod_api::horizon_part]
impl ItemPart for WireCoilPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let id = block_at(host, level, event.pos);
        let Some(conn_kind) = ConnectorKind::from_block_id(&id) else {
            return None;
        };
        let dim = dimension_id(host);
        lock(&self.state.networks)
            .entry(dim.clone())
            .or_default()
            .register_node(event.pos, conn_kind);

        let pending = lock(&self.state.pending_coil).remove(&event.player);
        match pending {
            Some((pdim, start, pkind)) if pdim == dim && pkind == self.kind => {
                let res = {
                    let mut nets = lock(&self.state.networks);
                    nets.entry(dim.clone())
                        .or_default()
                        .connect(start, event.pos, self.kind)
                        .cloned()
                };
                match res {
                    Ok(edge) => {
                        let dist = edge.length();
                        let (_, lost) = energy::apply_wire_loss(1000, self.kind, dist);
                        tell(
                            host,
                            event.player,
                            format!(
                                "[IE] Linked {} ({:.1}m, {:.1}% loss/1k IF)",
                                self.kind.label(),
                                dist,
                                f64::from(lost) / 10.0
                            ),
                        );
                    }
                    Err(err) => {
                        let msg = match err {
                            ConnectError::SamePosition => "Cannot connect a connector to itself.",
                            ConnectError::TooFar { distance, max_length } => {
                                tell(
                                    host,
                                    event.player,
                                    format!("[IE] Wire too long ({distance}m > {max_length}m max)."),
                                );
                                return Some(InteractionResult::Fail);
                            }
                            ConnectError::CategoryMismatch => "Incompatible connector voltage tier.",
                            ConnectError::AlreadyConnected => "These connectors are already linked.",
                            ConnectError::SourceFull { .. } | ConnectError::TargetFull { .. } => {
                                "Connector has reached its maximum wire connections."
                            }
                        };
                        tell(host, event.player, format!("[IE] {msg}"));
                        return Some(InteractionResult::Fail);
                    }
                }
            }
            _ => {
                lock(&self.state.pending_coil)
                    .insert(event.player, (dim, event.pos, self.kind));
                tell(
                    host,
                    event.player,
                    format!(
                        "[IE] Selected start node ({}, {}, {}) for {}",
                        event.pos[0], event.pos[1], event.pos[2], self.kind.label()
                    ),
                );
            }
        }
        Some(InteractionResult::SuccessServer)
    }
}

/// Wirecutters: disconnect all wires attached to a connector or relay.
struct WirecutterPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for WirecutterPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let id = block_at(host, level, event.pos);
        if ConnectorKind::from_block_id(&id).is_none() {
            return None;
        }
        let dim = dimension_id(host);
        let removed = lock(&self.0.networks)
            .entry(dim)
            .or_default()
            .disconnect_all(event.pos);
        tell(
            host,
            event.player,
            format!("[IE Wirecutters] Removed {removed} wire(s)."),
        );
        Some(InteractionResult::SuccessServer)
    }
}

/// Engineer's Voltmeter: report stored IF, capacity, and attached wire count.
struct VoltmeterPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for VoltmeterPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let dim = dimension_id(host);
        let id = block_at(host, level, event.pos);
        if let Some(tier) = CapacitorTier::from_block_id(&id) {
            self.0.ensure_capacitor(&dim, event.pos, tier);
            let stored = self.0.cap_amount(&dim, event.pos);
            let cap = self.0.cap_capacity(&dim, event.pos);
            let msg = tools::format_voltmeter_readout(&id, stored, cap, 0);
            tell(host, event.player, msg);
            return Some(InteractionResult::SuccessServer);
        }
        if ConnectorKind::from_block_id(&id).is_some() {
            let wires = lock(&self.0.networks)
                .get(&dim)
                .map_or(0, |n| n.degree(event.pos));
            let (stored, cap) = self
                .0
                .adjacent_capacitor(&dim, event.pos)
                .map(|cp| (self.0.cap_amount(&dim, cp), self.0.cap_capacity(&dim, cp)))
                .unwrap_or((0, 0));
            let msg = tools::format_voltmeter_readout(&id, stored, cap, wires);
            tell(host, event.player, msg);
            return Some(InteractionResult::SuccessServer);
        }
        None
    }
}

/// Screwdriver: cycle capacitor side I/O configuration.
struct ScrewdriverPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for ScrewdriverPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        let dim = dimension_id(host);
        let id = block_at(host, level, event.pos);
        let tier = CapacitorTier::from_block_id(&id)?;
        self.0.ensure_capacitor(&dim, event.pos, tier);
        let f = face_index(event.face);
        let next = lock(&self.0.capacitors)
            .get_mut(&(dim, event.pos))
            .map(|c| c.cycle_side(f))
            .unwrap_or(SideMode::None);
        tell(
            host,
            event.player,
            format!("[IE Screwdriver] {} face -> {}", rules::face_name(f), next.label()),
        );
        Some(InteractionResult::SuccessServer)
    }
}

fn machine_container(slots: usize) -> ModContainer {
    let inputs: Vec<usize> = (0..slots.saturating_sub(1)).collect();
    let outputs: Vec<usize> = if slots > 0 { vec![slots - 1] } else { vec![] };
    let faces: [Vec<usize>; 6] = std::array::from_fn(|i| {
        if i == 0 {
            outputs.clone()
        } else {
            inputs.clone()
        }
    });
    ModContainer {
        slots,
        faces,
        inputs,
        outputs,
        menu: None,
        ..Default::default()
    }
}

fn apply_faraday_attenuation(state: &State, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    if !tools::is_shock_damage_type(event.source.damage_type) {
        return Flow::Continue;
    }
    let mult = state.shock_multiplier(event.entity);
    if mult <= 0.0 {
        event.container.set_new_damage(0.0);
        return Flow::Cancel;
    }
    if mult < 1.0 {
        let _ = event.container.scale_original(mult);
    }
    Flow::Continue
}

// ─── Main Mod Hooks ──────────────────────────────────────────────────────────

#[derive(Default)]
pub struct Immersiveengineering {
    state: Arc<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Immersiveengineering {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Register all IE custom recipe types as raw JSON serializers so datapack recipes parse cleanly.
        for kind in rules::RECIPE_TYPES {
            r.register_recipe_type(kind);
            r.register_raw_recipe_serializer(kind, kind);
        }

        // Block entity types.
        let cap_key = r
            .block_entity_type("capacitor")
            .blocks(rules::CAPACITORS)
            .build();
        let conn_key = r
            .block_entity_type("connector")
            .blocks(rules::CONNECTORS)
            .build();
        let machine_key = r
            .block_entity_type("machine")
            .blocks(rules::MACHINES)
            .build();

        let _ = r.block_entity_part(&cap_key, CapacitorPart(s.clone()));
        let _ = r.block_entity_part(&conn_key, ConnectorPart(s.clone()));
        let _ = r.block_entity_part(&machine_key, MachinePart(s.clone()));

        // Razor Wire block part (non-BE block, safe to attach BlockPart directly).
        let razor_key = r.block_key(rules::BLOCK_RAZOR_WIRE);
        let _ = r.block_part(razor_key, RazorWirePart);

        // Expose Horizon's transactional ENERGY capability on all IE capacitors.
        let state_cap = s.clone();
        r.block_entity_capability(&ENERGY, &cap_key, move |host, at| {
            let dim = dimension_id(host);
            Some(Box::new(IeEnergyHandler {
                state: state_cap.clone(),
                dim,
                pos: at.pos,
            }))
        });

        // Register containers for hopper/automation compatibility on core machines.
        for (block, slots) in [
            ("immersiveengineering:coke_oven", 2),
            ("immersiveengineering:blast_furnace", 3),
            ("immersiveengineering:advanced_blast_furnace", 3),
            ("immersiveengineering:alloy_smelter", 3),
            ("immersiveengineering:crusher", 2),
            ("immersiveengineering:metal_press", 2),
            ("immersiveengineering:sample_drill", 1),
            ("immersiveengineering:sawmill", 3),
            ("immersiveengineering:bottling_machine", 2),
            ("immersiveengineering:silo", 1),
            ("immersiveengineering:excavator", 1),
        ] {
            let bk = r.block_key(block);
            r.block_container(&bk, machine_container(slots));
        }

        // Attach interactive ItemParts for core IE tools, glider, and all 8 wire coils.
        let hammer_key = r.item_key(rules::TOOL_HAMMER);
        let _ = r.item_part(hammer_key, HammerPart(s.clone()));
        let wirecutter_key = r.item_key(rules::TOOL_WIRECUTTER);
        let _ = r.item_part(wirecutter_key, WirecutterPart(s.clone()));
        let voltmeter_key = r.item_key(rules::TOOL_VOLTMETER);
        let _ = r.item_part(voltmeter_key, VoltmeterPart(s.clone()));
        let screwdriver_key = r.item_key(rules::TOOL_SCREWDRIVER);
        let _ = r.item_part(screwdriver_key, ScrewdriverPart(s.clone()));
        let glider_key = r.item_key(rules::ITEM_GLIDER);
        let _ = r.item_part(glider_key, GliderPart);

        for kind in WireKind::ALL {
            let coil_key = r.item_key(kind.id());
            let _ = r.item_part(
                coil_key,
                WireCoilPart {
                    state: s.clone(),
                    kind,
                },
            );
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let Some(reply) = run_ie_command(&self.state, host, event.source, event.command) else {
            return Flow::Continue;
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }

    fn tab_complete(&self, _host: &mut dyn ServerHost, event: &mut TabCompleteEvent<'_>) {
        suggest_ie_completions(event.command, event.range, event.suggestions);
    }

    fn player_inventory_changed(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerInventoryChangedEvent<'_>,
    ) {
        let Some(entity_id) = host
            .player(event.player)
            .and_then(|p| i32::try_from(p.entity().id()).ok())
        else {
            return;
        };
        lock(&self.state.player_entity_ids).insert(event.player, entity_id);
        let armor_ids: Vec<&'static str> = event
            .stacks
            .iter()
            .skip(36)
            .take(4)
            .filter_map(|opt| opt.as_ref().map(|stack| item_id(host, stack)))
            .filter(|id| !id.is_empty())
            .collect();
        self.state
            .set_faraday(entity_id, tools::count_faraday_pieces(&armor_ids));
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        if let Some(eid) = lock(&self.state.player_entity_ids).remove(&event.player) {
            lock(&self.state.faraday_by_entity).remove(&eid);
        }
        lock(&self.state.pending_coil).remove(&event.player);
    }

    fn living_incoming_damage(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        apply_faraday_attenuation(&self.state, event)
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let thermos: Vec<(String, [i32; 3])> = lock(&self.state.thermo_positions).clone();
        if let Some(level) = host.level(host.dimension()) {
            let cur_dim = dimension_id(host);
            for (dim, pos) in thermos {
                if dim != cur_dim {
                    continue;
                }
                let faces = [
                    block_at(host, level, rules::add_pos(pos, rules::FACE_OFFSETS[2])),
                    block_at(host, level, rules::add_pos(pos, rules::FACE_OFFSETS[3])),
                    block_at(host, level, rules::add_pos(pos, rules::FACE_OFFSETS[4])),
                    block_at(host, level, rules::add_pos(pos, rules::FACE_OFFSETS[5])),
                ];
                let out = machines::thermoelectric_total_output([
                    faces[0].as_str(),
                    faces[1].as_str(),
                    faces[2].as_str(),
                    faces[3].as_str(),
                ]);
                if out > 0 {
                    for off in [rules::FACE_OFFSETS[0], rules::FACE_OFFSETS[1]] {
                        if self.state.cap_insert(&dim, rules::add_pos(pos, off), out) > 0 {
                            break;
                        }
                    }
                }
            }
        }
        self.state.pump_networks();
    }
}

fn suggest_ie_completions(command: &str, range: [usize; 2], suggestions: &mut Vec<Suggestion>) {
    let trimmed = command.strip_prefix('/').unwrap_or(command);
    let Some(rest) = trimmed.strip_prefix("ie mineral put ") else {
        return;
    };
    let prefix = rest.trim_start();
    for vein in minerals::MINERAL_VEINS {
        let short = vein.id.strip_prefix("immersiveengineering:").unwrap_or(vein.id);
        if prefix.is_empty() || vein.id.starts_with(prefix) || short.starts_with(prefix) {
            suggestions.push(Suggestion::new((range[0], range[1]), vein.id));
        }
    }
}

fn command_chunk(host: &dyn ServerHost, command: &CommandInvocation) -> (String, i32, i32) {
    let dim = match command.dimension {
        DimensionKey::OVERWORLD => "minecraft:overworld".to_string(),
        DimensionKey::NETHER => "minecraft:the_nether".to_string(),
        DimensionKey::END => "minecraft:the_end".to_string(),
        _ => dimension_id(host),
    };
    let cx = (command.position[0].floor() as i32).div_euclid(16);
    let cz = (command.position[2].floor() as i32).div_euclid(16);
    (dim, cx, cz)
}

fn run_ie_command(
    s: &State,
    host: &mut dyn ServerHost,
    _source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"ie") {
        return None;
    }
    let reply = match words.as_slice() {
        ["ie", "status"] => format!(
            "[IE] Immersive Engineering Horizon Port | {} multiblocks | {} mineral veins | {} damage types | {} recipe types",
            multiblock::MultiblockKind::ALL.len(),
            minerals::MINERAL_VEINS.len(),
            tools::DAMAGE_TYPES.len(),
            rules::RECIPE_TYPES.len(),
        ),
        ["ie", "energy"] => {
            let (dim, _, _) = command_chunk(host, command);
            let (nodes, edges) = lock(&s.networks)
                .get(&dim)
                .map_or((0, 0), |n| (n.node_count(), n.edge_count()));
            let caps = lock(&s.capacitors)
                .keys()
                .filter(|(d, _)| d == &dim)
                .count();
            let moved = *lock(&s.last_net_moved);
            let lost = *lock(&s.last_net_lost);
            format!("[IE Energy] Dim {dim}: {nodes} nodes, {edges} wires, {caps} capacitors | last tick moved {moved} IF (loss {lost} IF)")
        }
        ["ie", "mineral", "list"] => {
            let names: Vec<&str> = minerals::MINERAL_VEINS.iter().map(|v| v.id).collect();
            format!("[IE Minerals] {} veins: {}", names.len(), names.join(", "))
        }
        ["ie", "mineral", "get"] => {
            let (dim, cx, cz) = command_chunk(host, command);
            let seed = *lock(&s.world_seed);
            let (vein, depl) = lock(&s.minerals).get(seed, &dim, cx, cz);
            match vein {
                Some(v) => format!(
                    "[IE Mineral] Chunk ({cx}, {cz}): {} ({}) | depletion {depl}/{}",
                    v.label,
                    v.id,
                    minerals::MAX_VEIN_OPERATIONS
                ),
                None => format!("[IE Mineral] Chunk ({cx}, {cz}): No mineral deposit"),
            }
        }
        ["ie", "mineral", "put"] => {
            let Some(CommandArgumentValue::String(id)) = command.argument("mineral") else {
                return Some("[IE Mineral] Missing mineral id argument.".to_string());
            };
            let (dim, cx, cz) = command_chunk(host, command);
            match lock(&s.minerals).put(&dim, cx, cz, id) {
                Ok(v) => format!("[IE Mineral] Set chunk ({cx}, {cz}) to {} ({})", v.label, v.id),
                Err(e) => format!("[IE Mineral] Error: {e}"),
            }
        }
        ["ie", "mineral", "setdepletion"] => {
            let Some(CommandArgumentValue::Integer(depl)) = command.argument("depletion") else {
                return Some("[IE Mineral] Missing integer depletion argument.".to_string());
            };
            let (dim, cx, cz) = command_chunk(host, command);
            let clamped = (*depl).max(0) as u32;
            lock(&s.minerals).set_depletion(&dim, cx, cz, clamped);
            format!("[IE Mineral] Set chunk ({cx}, {cz}) depletion to {clamped}")
        }
        ["ie", "clearshaders"] => {
            "[IE] Shaders cleared (note: IE shader rendering is not enabled in standalone clean-room mode).".to_string()
        }
        _ => return None,
    };
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "immersiveengineering",
            Box::new(Immersiveengineering::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(COMMANDS.len(), 7);
        });
    }

    #[test]
    fn capacitor_energy_state_and_network_pump_work() {
        let entries = vec![ModEntry::new(
            "immersiveengineering",
            Box::new(Immersiveengineering::default()),
        )];
        testing::with_mods(entries.into(), || {
            let state = Arc::new(State::default());
            let dim = "minecraft:overworld";
            let cap_a = [0, 64, 0];
            let conn_a = [0, 65, 0];
            let conn_b = [8, 65, 0];
            let cap_b = [8, 64, 0];
            state.ensure_capacitor(dim, cap_a, CapacitorTier::Lv);
            state.ensure_capacitor(dim, cap_b, CapacitorTier::Lv);
            assert_eq!(state.cap_insert(dim, cap_a, 256), 256);
            assert_eq!(state.cap_amount(dim, cap_a), 256);
            assert_eq!(state.cap_amount(dim, cap_b), 0);

            {
                let mut nets = lock(&state.networks);
                let net = nets.entry(dim.to_string()).or_default();
                net.register_node(conn_a, ConnectorKind::LvConnector);
                net.register_node(conn_b, ConnectorKind::LvConnector);
                assert!(net.connect(conn_a, conn_b, WireKind::Copper).is_ok());
            }

            state.pump_networks();
            assert_eq!(state.cap_amount(dim, cap_a), 0);
            // 8 blocks * 0.0125 = 10% loss => 256 -> 230 delivered, 26 lost.
            assert_eq!(state.cap_amount(dim, cap_b), 230);
            assert_eq!(*lock(&state.last_net_moved), 230);
            assert_eq!(*lock(&state.last_net_lost), 26);
        });
    }

    #[test]
    fn ie_energy_handler_enforces_capacitor_tier_limits() {
        let state = Arc::new(State::default());
        let dim = "minecraft:overworld";
        let pos = [1, 64, 1];
        state.ensure_capacitor(dim, pos, CapacitorTier::Lv);
        let handler = IeEnergyHandler {
            state: state.clone(),
            dim: dim.to_string(),
            pos,
        };
        let mut host = FakeHost::new();
        let res: Result<(), ()> = host.transaction(|host, tx| {
            assert_eq!(handler.capacity(host), 100_000);
            // LV max I/O per transfer is 256 IF.
            assert_eq!(handler.insert(host, tx, 1000), 256);
            assert_eq!(handler.amount(host), 256);
            assert_eq!(handler.extract(host, tx, 100), 100);
            assert_eq!(handler.amount(host), 156);
            Ok(())
        });
        assert!(res.is_ok());
    }

    #[test]
    fn ie_commands_return_honest_diagnostics() {
        let entries = vec![ModEntry::new(
            "immersiveengineering",
            Box::new(Immersiveengineering::default()),
        )];
        testing::with_mods(entries.into(), || {
            let state = Arc::new(State::default());
            let mut host = FakeHost::new();
            let source = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let dim = DimensionKey::OVERWORLD;

            let cmd = CommandInvocation::new(
                vec!["ie".into(), "status".into()],
                Vec::new(),
                dim,
                [0.0, 64.0, 0.0],
            );
            let reply = run_ie_command(&state, &mut host, &source, &cmd).unwrap();
            assert!(reply.contains("17 multiblocks"));
            assert!(reply.contains("23 mineral veins"));

            let cmd_list = CommandInvocation::new(
                vec!["ie".into(), "mineral".into(), "list".into()],
                Vec::new(),
                dim,
                [0.0, 64.0, 0.0],
            );
            let list_reply = run_ie_command(&state, &mut host, &source, &cmd_list).unwrap();
            assert!(list_reply.contains("immersiveengineering:banded_iron"));
            assert!(list_reply.contains("immersiveengineering:laterite"));

            let cmd_put = CommandInvocation::new(
                vec!["ie".into(), "mineral".into(), "put".into()],
                vec![CommandArgument::new(
                    "mineral".to_string(),
                    CommandArgumentValue::String("immersiveengineering:laterite".to_string()),
                )],
                dim,
                [0.0, 64.0, 0.0],
            );
            let put_reply = run_ie_command(&state, &mut host, &source, &cmd_put).unwrap();
            assert!(put_reply.contains("Laterite"));

            let cmd_get = CommandInvocation::new(
                vec!["ie".into(), "mineral".into(), "get".into()],
                Vec::new(),
                dim,
                [0.0, 64.0, 0.0],
            );
            let get_reply = run_ie_command(&state, &mut host, &source, &cmd_get).unwrap();
            assert!(get_reply.contains("Laterite"));
        });
    }

    #[test]
    fn ie_mineral_command_handles_minecraft_prefix() {
        let state = Arc::new(State::default());
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let cmd_put = CommandInvocation::new(
            vec!["ie".into(), "mineral".into(), "put".into()],
            vec![CommandArgument::new(
                "mineral".to_string(),
                CommandArgumentValue::String("minecraft:galena".to_string()),
            )],
            DimensionKey::OVERWORLD,
            [32.0, 64.0, -16.0],
        );
        let reply = run_ie_command(&state, &mut host, &source, &cmd_put).unwrap();
        assert!(reply.contains("Galena"));
        assert!(reply.contains("(2, -1)"));
    }

    #[test]
    fn ie_tab_complete_suggests_minerals() {
        let mut out = Vec::new();
        suggest_ie_completions("/ie mineral put ", [16, 16], &mut out);
        assert_eq!(out.len(), 23);

        let mut filtered = Vec::new();
        suggest_ie_completions("ie mineral put lat", [15, 18], &mut filtered);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].text, "immersiveengineering:laterite");
    }

    #[test]
    fn faraday_damage_attenuation_scales_with_pieces() {
        let state = State::default();
        let source = HurtSource {
            damage_type: "immersiveengineering:wire_shock",
            causing: 0,
            direct: 0,
            position: None,
        };
        let victim = Victim {
            position: [0.0, 64.0, 0.0],
            view: [0.0, 0.0, 1.0],
        };

        // 0 pieces => full 8.0 damage
        let mut c0 = DamageContainer::new(8.0);
        let mut ev0 = LivingIncomingDamageEvent {
            entity: 7,
            kind: "minecraft:player",
            source: &source,
            victim: &victim,
            weapon: None,
            container: &mut c0,
            cancelled: false,
        };
        assert_eq!(apply_faraday_attenuation(&state, &mut ev0), Flow::Continue);
        assert!((ev0.container.new_damage() - 8.0).abs() < 1e-6);

        // 2 pieces => 50% reduction (4.0 damage)
        state.set_faraday(7, 2);
        let mut c2 = DamageContainer::new(8.0);
        let mut ev2 = LivingIncomingDamageEvent {
            entity: 7,
            kind: "minecraft:player",
            source: &source,
            victim: &victim,
            weapon: None,
            container: &mut c2,
            cancelled: false,
        };
        assert_eq!(apply_faraday_attenuation(&state, &mut ev2), Flow::Continue);
        assert!((ev2.container.new_damage() - 4.0).abs() < 1e-6);

        // 4 pieces => full immunity (cancelled, 0.0 damage)
        state.set_faraday(7, 4);
        let mut c4 = DamageContainer::new(8.0);
        let mut ev4 = LivingIncomingDamageEvent {
            entity: 7,
            kind: "minecraft:player",
            source: &source,
            victim: &victim,
            weapon: None,
            container: &mut c4,
            cancelled: false,
        };
        assert_eq!(apply_faraday_attenuation(&state, &mut ev4), Flow::Cancel);
        assert_eq!(ev4.container.new_damage(), 0.0);

        // Non-IE damage is untouched even with full Faraday suit.
        let fall = HurtSource {
            damage_type: "minecraft:fall",
            causing: 0,
            direct: 0,
            position: None,
        };
        let mut cf = DamageContainer::new(6.0);
        let mut evf = LivingIncomingDamageEvent {
            entity: 7,
            kind: "minecraft:player",
            source: &fall,
            victim: &victim,
            weapon: None,
            container: &mut cf,
            cancelled: false,
        };
        assert_eq!(apply_faraday_attenuation(&state, &mut evf), Flow::Continue);
        assert!((evf.container.new_damage() - 6.0).abs() < 1e-6);
    }

    #[test]
    fn ie_energy_command_filters_capacitors_by_dimension() {
        let state = Arc::new(State::default());
        state.ensure_capacitor("minecraft:overworld", [0, 64, 0], CapacitorTier::Lv);
        state.ensure_capacitor("minecraft:the_nether", [0, 64, 0], CapacitorTier::Hv);
        state.ensure_capacitor("minecraft:the_nether", [1, 64, 0], CapacitorTier::Mv);

        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let cmd_ow = CommandInvocation::new(
            vec!["ie".into(), "energy".into()],
            Vec::new(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let reply_ow = run_ie_command(&state, &mut host, &source, &cmd_ow).unwrap();
        assert!(
            reply_ow.contains("1 capacitors"),
            "expected only overworld capacitor count, got: {reply_ow}"
        );

        let cmd_nether = CommandInvocation::new(
            vec!["ie".into(), "energy".into()],
            Vec::new(),
            DimensionKey::NETHER,
            [0.0, 64.0, 0.0],
        );
        let reply_nether = run_ie_command(&state, &mut host, &source, &cmd_nether).unwrap();
        assert!(
            reply_nether.contains("2 capacitors"),
            "expected only nether capacitor count, got: {reply_nether}"
        );
    }
}
