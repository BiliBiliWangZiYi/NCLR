//! Horizon port of Railcraft Reborn (`railcraft`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types, tested in `tests/logic`).
//! Horizon host glue (`Hooks`, `BlockPart`, `BlockEntityPart`, `ItemPart`, commands,
//! and tick loops) lives here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{
    BlastFurnaceState, BoilerPressure, CokeOvenState, CrusherState, DetectorPulses, SignalAspect,
    SignalBlinkClock, SteamBoilerState, SteamOvenState, SteamTurbineState, TrackConfig, TrackKind,
    WaterTankState,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "railcraft status",
    "railcraft machines",
    "railcraft recipes",
    "railcraft aspect <state:id>",
    "railcraft track <kind:id>",
    "railcraft boiler <pressure:id>",
    "railcraft fuel <item:id>",
    "railcraft crush <item:id>",
    "railcraft tank <width:integer> <height:integer> <depth:integer>",
];

type PosKey = (String, [i32; 3]);

/// Shared mutable runtime state for the Railcraft mod.
#[derive(Default)]
pub struct State {
    blink: Mutex<SignalBlinkClock>,
    track_configs: Mutex<BTreeMap<PosKey, TrackConfig>>,
    detectors: Mutex<DetectorPulses>,
    signals: Mutex<BTreeMap<PosKey, SignalAspect>>,
    coke_ovens: Mutex<BTreeMap<PosKey, CokeOvenState>>,
    blast_furnaces: Mutex<BTreeMap<PosKey, BlastFurnaceState>>,
    boilers: Mutex<BTreeMap<PosKey, SteamBoilerState>>,
    turbines: Mutex<BTreeMap<PosKey, SteamTurbineState>>,
    crushers: Mutex<BTreeMap<PosKey, CrusherState>>,
    steam_ovens: Mutex<BTreeMap<PosKey, SteamOvenState>>,
    water_tanks: Mutex<BTreeMap<PosKey, WaterTankState>>,
    tick_counter: Mutex<u64>,
}

impl State {
    fn track_cfg(&self, dim: &str, pos: [i32; 3]) -> TrackConfig {
        let key = (dim.to_string(), pos);
        self.track_configs
            .lock()
            .unwrap()
            .get(&key)
            .copied()
            .unwrap_or_default()
    }

    fn signal_aspect(&self, dim: &str, pos: [i32; 3]) -> SignalAspect {
        let key = (dim.to_string(), pos);
        self.signals
            .lock()
            .unwrap()
            .get(&key)
            .copied()
            .unwrap_or(SignalAspect::Green)
    }

    fn cycle_signal(&self, dim: &str, pos: [i32; 3]) -> SignalAspect {
        let key = (dim.to_string(), pos);
        let mut map = self.signals.lock().unwrap();
        let next = map.get(&key).copied().unwrap_or(SignalAspect::Green).next();
        map.insert(key, next);
        next
    }

    fn has_adjacent_mod_signal(&self, dim: &str, pos: [i32; 3]) -> bool {
        const OFFSETS: [[i32; 3]; 6] = [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 0, 1],
            [0, 0, -1],
            [0, 1, 0],
            [0, -1, 0],
        ];
        let detectors = self.detectors.lock().unwrap();
        let signals = self.signals.lock().unwrap();
        for [dx, dy, dz] in OFFSETS {
            let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
            let key = (dim.to_string(), p);
            if detectors.active.contains_key(&key) {
                return true;
            }
            if let Some(a) = signals.get(&key)
                && a.redstone_output() > 0
            {
                return true;
            }
        }
        false
    }

    fn summary_machines(&self) -> String {
        let coke = self.coke_ovens.lock().unwrap().len();
        let blast = self.blast_furnaces.lock().unwrap().len();
        let boilers = self.boilers.lock().unwrap().len();
        let turbines = self.turbines.lock().unwrap().len();
        let crushers = self.crushers.lock().unwrap().len();
        let steam_ovens = self.steam_ovens.lock().unwrap().len();
        let tanks = self.water_tanks.lock().unwrap().len();
        let signals = self.signals.lock().unwrap().len();
        let det = self.detectors.lock().unwrap().active.len();
        format!(
            "Railcraft active: coke_ovens={coke}, blast_furnaces={blast}, boilers={boilers}, turbines={turbines}, crushers={crushers}, steam_ovens={steam_ovens}, water_tanks={tanks}, signals={signals}, powered_detectors={det}"
        )
    }
}

#[derive(Default)]
pub struct Railcraft {
    pub state: Arc<State>,
}

// ---------------------------------------------------------------------------
// Track Part (`BlockPart` — attached only to track blocks without block entities)
// ---------------------------------------------------------------------------

struct TrackPart {
    s: Arc<State>,
    spec: rules::TrackSpec,
}

#[mod_api::horizon_part]
impl BlockPart for TrackPart {
    fn minecart_pass(&self, host: &mut dyn ServerHost, event: &mut MinecartPassEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dim = host.dimension().to_string();
        let Some(vel) = event.entity.velocity(&*host) else { return };
        let level = host.level(&dim);
        let powered = level
            .map(|l| l.has_neighbor_signal(&*host, pos))
            .unwrap_or(false);
        let shape_prop = level
            .and_then(|l| l.block_property(&*host, pos, "shape"))
            .unwrap_or_default();
        let on_slope = shape_prop.starts_with("ascending_");
        let cfg = self.s.track_cfg(&dim, pos);

        let outcome = rules::compute_track_pass(self.spec, cfg, vel, powered, on_slope);
        let _ = event.entity.set_velocity(host, outcome.velocity);

        if outcome.trigger_detector {
            let became_powered = self.s.detectors.lock().unwrap().trigger(&dim, pos);
            if became_powered {
                game::notify_neighbors(host, &dim, pos, event.state);
            }
        }
        if outcome.play_whistle {
            game::play_whistle(host, &dim, pos);
        }
    }

    fn rail_can_make_slopes(&self, _level: &dyn LevelHost, event: &mut RailCanMakeSlopesEvent) {
        if !self.spec.kind.can_make_slopes() {
            event.can = false;
        }
    }

    fn rail_flexible(&self, _level: &dyn LevelHost, event: &mut RailFlexibleEvent) {
        if !self.spec.kind.is_flexible() {
            event.flexible = false;
        }
    }

    fn rail_direction(&self, level: LevelSide<'_>, event: &mut RailDirectionEvent<'_>) {
        if matches!(self.spec.kind, TrackKind::Turnout | TrackKind::Wye) && event.cart.is_some() {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dim = event.dimension.key().id();
            let host = match level {
                LevelSide::Server(h) | LevelSide::Client(h) => h,
            };
            let powered = game::level_has_adjacent_power(host, pos)
                || self.s.has_adjacent_mod_signal(dim, pos);
            if powered {
                *event.shape = match *event.shape {
                    RailShape::NorthSouth => RailShape::SouthEast,
                    RailShape::EastWest => RailShape::SouthWest,
                    other => other,
                };
            }
        }
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        if self.spec.kind == TrackKind::Detector {
            event.source = true;
        }
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if self.spec.kind == TrackKind::Detector {
            let dim = event.dimension.key().id();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            if self.s.detectors.lock().unwrap().is_powered(dim, pos) {
                event.signal = 15;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Block Entity Parts (registered ONLY via `r.block_entity_part`!)
// `BlockEntityPart: BlockPart`, so each struct implements both traits.
// ---------------------------------------------------------------------------

struct CokeOvenPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CokeOvenPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let key = (dim, event.click.pos);
        let msg = {
            let mut ovens = self.0.coke_ovens.lock().unwrap();
            let oven = ovens.entry(key).or_default();
            if oven.current_input.is_none() {
                oven.current_input = Some("minecraft:coal".into());
                format!(
                    "Coke Oven: started coking coal ({} ticks -> coal_coke + 500 mB creosote). Creosote={} mB, crafted={}",
                    1800, oven.creosote_mb, oven.total_crafted
                )
            } else {
                format!(
                    "Coke Oven: progress={}/1800, creosote={}/{} mB, crafted={}",
                    oven.progress, oven.creosote_mb, oven.creosote_capacity_mb, oven.total_crafted
                )
            }
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CokeOvenPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut ovens = self.0.coke_ovens.lock().unwrap();
        let oven = ovens.entry(key).or_default();
        if oven.tick().is_some() {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct BlastFurnacePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for BlastFurnacePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (event.click.dimension.key().id().to_string(), event.click.pos);
        let msg = {
            let mut furnaces = self.0.blast_furnaces.lock().unwrap();
            let f = furnaces.entry(key).or_default();
            format!(
                "Blast Furnace: burn={}, progress={}, steel={}, slag={}",
                f.burn_time, f.progress, f.total_steel, f.total_slag
            )
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for BlastFurnacePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut furnaces = self.0.blast_furnaces.lock().unwrap();
        let f = furnaces.entry(key).or_default();
        if f.tick().is_some() {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct SteamBoilerPart {
    s: Arc<State>,
    pressure: BoilerPressure,
}

#[mod_api::horizon_part]
impl BlockPart for SteamBoilerPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (event.click.dimension.key().id().to_string(), event.click.pos);
        let msg = {
            let mut boilers = self.s.boilers.lock().unwrap();
            let b = boilers
                .entry(key)
                .or_insert_with(|| SteamBoilerState::new(self.pressure, 1));
            format!(
                "Steam Boiler ({}): temp={:.1}/{} C, water={}/{} mB, steam={}/{} mB",
                b.pressure.name(),
                b.temperature,
                b.pressure.max_temperature(),
                b.water_mb,
                b.water_capacity_mb,
                b.steam_mb,
                b.steam_capacity_mb
            )
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SteamBoilerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut boilers = self.s.boilers.lock().unwrap();
        let b = boilers
            .entry(key)
            .or_insert_with(|| SteamBoilerState::new(self.pressure, 1));
        if b.tick() > 0 {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct SteamTurbinePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SteamTurbinePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (event.click.dimension.key().id().to_string(), event.click.pos);
        let msg = {
            let mut turbines = self.0.turbines.lock().unwrap();
            let t = turbines.entry(key).or_default();
            format!(
                "Steam Turbine: steam={} mB, rotor={}/1000, ratio={:.0}%, charge={}",
                t.steam_mb,
                t.rotor_durability,
                t.operating_ratio * 100.0,
                t.charge_buffer
            )
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SteamTurbinePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let roll = *self.0.tick_counter.lock().unwrap() as u32;
        let mut turbines = self.0.turbines.lock().unwrap();
        let t = turbines.entry(key).or_default();
        if t.tick(roll) > 0 {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct CrusherPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CrusherPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (event.click.dimension.key().id().to_string(), event.click.pos);
        let msg = {
            let mut crushers = self.0.crushers.lock().unwrap();
            let c = crushers.entry(key).or_insert_with(CrusherState::new);
            format!(
                "Crusher: energy={}/{} ({}/{} step), crushed={}",
                c.energy, c.energy_capacity, c.step_energy, rules::CRUSHER_COST_PER_STEP, c.total_crushed
            )
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CrusherPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut crushers = self.0.crushers.lock().unwrap();
        let c = crushers.entry(key).or_insert_with(CrusherState::new);
        if c.tick(false) {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct SteamOvenPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SteamOvenPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (event.click.dimension.key().id().to_string(), event.click.pos);
        let msg = {
            let mut ovens = self.0.steam_ovens.lock().unwrap();
            let o = ovens.entry(key).or_default();
            format!(
                "Steam Oven: steam={}/{} mB, progress={}/{}, queued={}, smelted={}",
                o.steam_mb,
                o.steam_capacity_mb,
                o.progress,
                rules::STEAM_OVEN_TOTAL_COOK_TIME,
                o.queued_items,
                o.total_smelted
            )
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SteamOvenPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut ovens = self.0.steam_ovens.lock().unwrap();
        let o = ovens.entry(key).or_default();
        if o.tick() > 0 {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct WaterTankPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for WaterTankPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let key = (event.click.dimension.key().id().to_string(), event.click.pos);
        let msg = {
            let mut tanks = self.0.water_tanks.lock().unwrap();
            let tank = tanks.entry(key).or_default();
            format!(
                "Water Tank Siding: {}/{} mB (sky_blocks={})",
                tank.water_mb, tank.capacity_mb, tank.sky_blocks
            )
        };
        if event.click.hand == Hand::Main {
            game::tell(host, event.click.player, msg);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for WaterTankPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_string();
        let is_raining = host
            .level(&dim)
            .and_then(|l| l.is_raining(&*host))
            .unwrap_or(false);
        let key = (dim, event.pos);
        let mut tanks = self.0.water_tanks.lock().unwrap();
        let tank = tanks.entry(key).or_default();
        if tank.tick(is_raining, false) > 0 {
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

struct SignalPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for SignalPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.signal = self.0.signal_aspect(dim, pos).redstone_output();
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let dim = event.click.dimension.key().id().to_string();
        let aspect = self.0.cycle_signal(&dim, event.click.pos);
        game::notify_neighbors(host, &dim, event.click.pos, event.state);
        if event.click.hand == Hand::Main {
            game::tell(
                host,
                event.click.player,
                format!(
                    "Signal aspect: {} (light={}, redstone={})",
                    aspect.name(),
                    aspect.block_light(),
                    aspect.redstone_output()
                ),
            );
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SignalPart {}

// ---------------------------------------------------------------------------
// Tool Item Parts (`Crowbar`, `SignalTuner`, `ChargeMeter`)
// ---------------------------------------------------------------------------

struct CrowbarPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for CrowbarPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else { return None };
        let block_id = game::block_name(&*host, level.block(&*host, event.pos));

        if let Some(spec) = rules::find_track_spec(&block_id) {
            let key = (dim.clone(), event.pos);
            let mut cfgs = self.0.track_configs.lock().unwrap();
            let cfg = cfgs.entry(key).or_default();
            let msg = match spec.kind {
                TrackKind::Throttle => {
                    cfg.cycle_throttle();
                    format!("Throttle Track set to {}%", cfg.throttle_percent)
                }
                TrackKind::Launcher => {
                    cfg.cycle_launch_force();
                    format!("Launcher Track force set to {}", cfg.launch_force)
                }
                _ => {
                    cfg.cycle_facing();
                    format!("{} facing set to {}", spec.id, cfg.facing.name())
                }
            };
            game::tell(host, event.player, msg);
            return Some(InteractionResult::Success);
        }

        if rules::SIGNAL_BLOCKS.contains(&block_id.as_str()) {
            let state = level.block_state(&*host, event.pos);
            let aspect = self.0.cycle_signal(&dim, event.pos);
            if let Some(st) = state {
                game::notify_neighbors(host, &dim, event.pos, st);
            }
            game::tell(
                host,
                event.player,
                format!("Crowbar cycled signal to {} (redstone={})", aspect.name(), aspect.redstone_output()),
            );
            return Some(InteractionResult::Success);
        }

        None
    }
}

struct SignalTunerPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for SignalTunerPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let dim = host.dimension().to_string();
        let aspect = self.0.signal_aspect(&dim, event.pos);
        game::tell(
            host,
            event.player,
            format!(
                "Signal Tuner: aspect={}, light={}, redstone={}, color=#{:06X}",
                aspect.name(),
                aspect.block_light(),
                aspect.redstone_output(),
                aspect.color_rgb()
            ),
        );
        Some(InteractionResult::Success)
    }
}

struct ChargeMeterPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for ChargeMeterPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        game::tell(host, event.player, self.0.summary_machines());
        Some(InteractionResult::Success)
    }
}

// ---------------------------------------------------------------------------
// Hooks Implementation
// ---------------------------------------------------------------------------

impl Railcraft {
    fn tick_end(&self, host: &mut dyn ServerHost) {
        {
            let mut ticks = self.state.tick_counter.lock().unwrap();
            *ticks = ticks.wrapping_add(1);
        }
        let _ = self.state.blink.lock().unwrap().tick();

        let expired = self.state.detectors.lock().unwrap().tick();
        for (dim, pos) in expired {
            if let Some(state) = host.level(&dim).and_then(|l| l.block_state(&*host, pos)) {
                game::notify_neighbors(host, &dim, pos, state);
            }
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Railcraft {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // 1. Register track BlockParts (no block entities on tracks).
        for spec in rules::TRACK_SPECS {
            let key = r.block_key(spec.id);
            r.block_part(key, TrackPart { s: s.clone(), spec: *spec });
        }

        // 2. Register BlockEntity types and attach ONLY via block_entity_part.
        let coke_be = r
            .block_entity_type("coke_oven")
            .blocks(&["railcraft:coke_oven_bricks"])
            .build();
        let _ = r.block_entity_part(&coke_be, CokeOvenPart(s.clone()));

        let blast_be = r
            .block_entity_type("blast_furnace")
            .blocks(&["railcraft:blast_furnace_bricks"])
            .build();
        let _ = r.block_entity_part(&blast_be, BlastFurnacePart(s.clone()));

        let lp_boiler_be = r
            .block_entity_type("lp_steam_boiler")
            .blocks(&["railcraft:low_pressure_steam_boiler_tank"])
            .build();
        let _ = r.block_entity_part(
            &lp_boiler_be,
            SteamBoilerPart {
                s: s.clone(),
                pressure: BoilerPressure::Low,
            },
        );

        let hp_boiler_be = r
            .block_entity_type("hp_steam_boiler")
            .blocks(&["railcraft:high_pressure_steam_boiler_tank"])
            .build();
        let _ = r.block_entity_part(
            &hp_boiler_be,
            SteamBoilerPart {
                s: s.clone(),
                pressure: BoilerPressure::High,
            },
        );

        let turbine_be = r
            .block_entity_type("steam_turbine")
            .blocks(&["railcraft:steam_turbine"])
            .build();
        let _ = r.block_entity_part(&turbine_be, SteamTurbinePart(s.clone()));

        let crusher_be = r
            .block_entity_type("crusher")
            .blocks(&["railcraft:crusher"])
            .build();
        let _ = r.block_entity_part(&crusher_be, CrusherPart(s.clone()));

        let steam_oven_be = r
            .block_entity_type("steam_oven")
            .blocks(&["railcraft:steam_oven"])
            .build();
        let _ = r.block_entity_part(&steam_oven_be, SteamOvenPart(s.clone()));

        let water_tank_be = r
            .block_entity_type("water_tank_siding")
            .blocks(&["railcraft:water_tank_siding"])
            .build();
        let _ = r.block_entity_part(&water_tank_be, WaterTankPart(s.clone()));

        let signal_be = r
            .block_entity_type("signal_block")
            .blocks(rules::SIGNAL_BLOCKS)
            .build();
        let _ = r.block_entity_part(&signal_be, SignalPart(s.clone()));

        // 3. Register crowbar & instrument ItemParts.
        for item_id in rules::CROWBAR_ITEMS {
            let key = r.item_key(item_id);
            r.item_part(key, CrowbarPart(s.clone()));
        }
        let tuner_key = r.item_key("railcraft:signal_tuner");
        r.item_part(tuner_key, SignalTunerPart(s.clone()));
        let meter_key = r.item_key("railcraft:charge_meter");
        r.item_part(meter_key, ChargeMeterPart(s.clone()));
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        self.tick_end(host);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, event.command) {
            None => Flow::Continue,
            Some(msg) => {
                let _ = host.commands().feedback(Text::literal(msg));
                Flow::Cancel
            }
        }
    }
}

fn run_command(s: &State, command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"railcraft") {
        return None;
    }

    let msg = match words.as_slice() {
        ["railcraft", "status"] => {
            let blink = s.blink.lock().unwrap();
            format!(
                "Railcraft Reborn {} (target {}): {} track types, {} signal blocks, blink={}",
                rules::PORT_VERSION,
                rules::UPSTREAM_VERSION,
                rules::TRACK_SPECS.len(),
                rules::SIGNAL_BLOCKS.len(),
                if blink.blink_state { "on" } else { "off" }
            )
        }
        ["railcraft", "machines"] => s.summary_machines(),
        ["railcraft", "recipes"] => format!(
            "Railcraft recipes: coking={}, blasting={}, crushing={}",
            rules::COKE_RECIPES.len(),
            rules::BLAST_RECIPES.len(),
            rules::CRUSHER_RECIPES.len()
        ),
        ["railcraft", "aspect"] => {
            let state = arg_string(command, "state").unwrap_or_default();
            let bare = state.strip_prefix("minecraft:").unwrap_or(&state);
            match SignalAspect::from_name(rules::strip_ns(bare)) {
                Some(a) => format!(
                    "Aspect {}: light={}, redstone={}, blink={}, color=#{:06X}",
                    a.name(),
                    a.block_light(),
                    a.redstone_output(),
                    a.is_blink(),
                    a.color_rgb()
                ),
                None => format!("Unknown signal aspect: {state}"),
            }
        }
        ["railcraft", "track"] => {
            let kind = arg_string(command, "kind").unwrap_or_default();
            let bare = kind.strip_prefix("minecraft:").unwrap_or(&kind);
            if let Some(spec) = rules::find_track_spec(&kind)
                .or_else(|| rules::find_track_spec(bare))
                .or_else(|| rules::find_track_spec(&format!("railcraft:{}", rules::strip_ns(bare))))
            {
                format!(
                    "Track {}: family={}, max_speed={:.2}, slopes={}, flexible={}",
                    spec.id,
                    spec.family.name(),
                    spec.family.max_speed(),
                    spec.kind.can_make_slopes(),
                    spec.kind.is_flexible()
                )
            } else if let Some(fam) = rules::TrackFamily::from_name(bare) {
                format!(
                    "Track family {}: max_speed={:.2}, high_speed={}, reinforced={}",
                    fam.name(),
                    fam.max_speed(),
                    fam.is_high_speed_capable(),
                    fam.is_reinforced()
                )
            } else {
                format!("Unknown track: {kind}")
            }
        }
        ["railcraft", "boiler"] => {
            let pressure = arg_string(command, "pressure").unwrap_or_default();
            let bare = pressure.strip_prefix("minecraft:").unwrap_or(&pressure);
            match BoilerPressure::from_name(rules::strip_ns(bare)) {
                Some(p) => format!(
                    "Boiler {}: max_temp={} C, ticks_per_cycle={}, steam_per_cycle={} mB, transfer_rate={} mB/t",
                    p.name(),
                    p.max_temperature(),
                    p.ticks_per_cycle(),
                    p.steam_per_cycle(),
                    rules::BOILER_TRANSFER_RATE
                ),
                None => format!("Unknown boiler pressure: {pressure}"),
            }
        }
        ["railcraft", "fuel"] => {
            let item = arg_string(command, "item").unwrap_or_default();
            let bare = item.strip_prefix("minecraft:").unwrap_or(&item);
            let display = if item.starts_with("railcraft:") {
                item.clone()
            } else {
                format!("railcraft:{}", rules::strip_ns(bare))
            };
            match rules::furnace_burn_time(&item) {
                Some(t) => format!("Fuel {display}: burn_time={t} ticks"),
                None => format!("No Railcraft fuel entry for: {item}"),
            }
        }
        ["railcraft", "crush"] => {
            let item = arg_string(command, "item").unwrap_or_default();
            let bare = item.strip_prefix("minecraft:").unwrap_or(&item);
            let recipe = rules::lookup_crusher_recipe(&item)
                .or_else(|| rules::lookup_crusher_recipe(&format!("minecraft:{bare}")))
                .or_else(|| rules::lookup_crusher_recipe(&format!("railcraft:{}", rules::strip_ns(bare))));
            match recipe {
                Some(r) => match r.bonus_output {
                    Some((bid, bcnt, bprob)) => format!(
                        "Crush {}: {} x{} ({:.0}%), bonus={} x{} ({:.0}%)",
                        r.input,
                        r.output,
                        r.count,
                        r.probability * 100.0,
                        bid,
                        bcnt,
                        bprob * 100.0
                    ),
                    None => format!(
                        "Crush {}: {} x{} ({:.0}%)",
                        r.input,
                        r.output,
                        r.count,
                        r.probability * 100.0
                    ),
                },
                None => format!("No Railcraft crusher recipe for: {item}"),
            }
        }
        ["railcraft", "tank"] => {
            let w = arg_int(command, "width").unwrap_or(0).max(0) as u32;
            let h = arg_int(command, "height").unwrap_or(0).max(0) as u32;
            let d = arg_int(command, "depth").unwrap_or(0).max(0) as u32;
            format!(
                "Tank {w}x{h}x{d}: iron={} mB, steel={} mB",
                rules::multiblock_tank_capacity(w, h, d, false),
                rules::multiblock_tank_capacity(w, h, d, true)
            )
        }
        _ => return None,
    };
    Some(msg)
}

fn arg_string(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// FakeHost SDK Integration Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn cmd(literals: &[&str], args: Vec<(&str, CommandArgumentValue)>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_string()).collect(),
            args.into_iter()
                .map(|(k, v)| CommandArgument::new(k.to_string(), v))
                .collect(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("railcraft", Box::new(Railcraft::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("railcraft"));
            assert_eq!(rules::TRACK_SPECS.len(), 30);
            assert!(rules::find_track_spec("railcraft:iron_track").is_none());
            assert!(rules::find_track_spec("railcraft:iron_activator_track").is_some());
            assert!(rules::find_track_spec("railcraft:high_speed_electric_track").is_some());
        });
    }

    #[test]
    fn command_status_and_domain_queries() {
        let s = State::default();
        let status = run_command(&s, &cmd(&["railcraft", "status"], vec![])).unwrap();
        assert!(status.contains("Railcraft Reborn"));
        assert!(status.contains("30 track types"));

        let recipes = run_command(&s, &cmd(&["railcraft", "recipes"], vec![])).unwrap();
        assert!(recipes.contains("coking=3"));
        assert!(recipes.contains("blasting=25"));
        assert!(recipes.contains("crushing=36"));

        let machines = run_command(&s, &cmd(&["railcraft", "machines"], vec![])).unwrap();
        assert!(machines.contains("crushers=0"));
        assert!(machines.contains("steam_ovens=0"));

        let aspect = run_command(
            &s,
            &cmd(
                &["railcraft", "aspect"],
                vec![("state", CommandArgumentValue::String("red".into()))],
            ),
        )
        .unwrap();
        assert!(aspect.contains("redstone=15"));
        assert!(aspect.contains("light=12"));

        let track = run_command(
            &s,
            &cmd(
                &["railcraft", "track"],
                vec![(
                    "kind",
                    CommandArgumentValue::String("railcraft:high_speed_track".into()),
                )],
            ),
        )
        .unwrap();
        assert!(track.contains("0.60"));

        // Horizon <x:id> prepends `minecraft:` when no namespace is typed.
        let track_prefixed = run_command(
            &s,
            &cmd(
                &["railcraft", "track"],
                vec![(
                    "kind",
                    CommandArgumentValue::String("minecraft:high_speed_track".into()),
                )],
            ),
        )
        .unwrap();
        assert!(track_prefixed.contains("railcraft:high_speed_track"));
        assert!(track_prefixed.contains("0.60"));

        let hse = run_command(
            &s,
            &cmd(
                &["railcraft", "track"],
                vec![(
                    "kind",
                    CommandArgumentValue::String("railcraft:high_speed_electric_track".into()),
                )],
            ),
        )
        .unwrap();
        assert!(hse.contains("high_speed_electric"));
        assert!(hse.contains("0.60"));

        let boiler = run_command(
            &s,
            &cmd(
                &["railcraft", "boiler"],
                vec![("pressure", CommandArgumentValue::String("high".into()))],
            ),
        )
        .unwrap();
        assert!(boiler.contains("1000"));
        assert!(boiler.contains("32 mB"));

        let fuel = run_command(
            &s,
            &cmd(
                &["railcraft", "fuel"],
                vec![(
                    "item",
                    CommandArgumentValue::String("railcraft:coal_coke".into()),
                )],
            ),
        )
        .unwrap();
        assert!(fuel.contains("3200"));

        let fuel_prefixed = run_command(
            &s,
            &cmd(
                &["railcraft", "fuel"],
                vec![(
                    "item",
                    CommandArgumentValue::String("minecraft:coal_coke".into()),
                )],
            ),
        )
        .unwrap();
        assert!(fuel_prefixed.contains("railcraft:coal_coke"));
        assert!(fuel_prefixed.contains("3200"));

        let crush = run_command(
            &s,
            &cmd(
                &["railcraft", "crush"],
                vec![(
                    "item",
                    CommandArgumentValue::String("minecraft:obsidian".into()),
                )],
            ),
        )
        .unwrap();
        assert!(crush.contains("railcraft:crushed_obsidian x1"));
        assert!(crush.contains("railcraft:obsidian_dust x1 (25%)"));

        let tank = run_command(
            &s,
            &cmd(
                &["railcraft", "tank"],
                vec![
                    ("width", CommandArgumentValue::Integer(3)),
                    ("height", CommandArgumentValue::Integer(4)),
                    ("depth", CommandArgumentValue::Integer(3)),
                ],
            ),
        )
        .unwrap();
        assert!(tank.contains("576000 mB"));
        assert!(tank.contains("1152000 mB"));
    }

    #[test]
    fn register_commands_uses_valid_typed_placeholders() {
        let mut host = FakeHost::new();
        let rc = Railcraft::default();
        let mut commands = Vec::new();
        let mut ev = RegisterCommandsEvent { commands: &mut commands };
        rc.register_commands(&mut host, &mut ev);
        assert_eq!(commands.len(), COMMANDS.len());
    }

    #[test]
    fn signal_and_track_state_transitions() {
        let s = State::default();
        assert_eq!(
            s.signal_aspect("minecraft:overworld", [0, 64, 0]),
            SignalAspect::Green
        );
        assert_eq!(
            s.cycle_signal("minecraft:overworld", [0, 64, 0]),
            SignalAspect::BlinkYellow
        );
        assert_eq!(
            s.signal_aspect("minecraft:overworld", [0, 64, 0]),
            SignalAspect::BlinkYellow
        );
        assert!(s.has_adjacent_mod_signal("minecraft:overworld", [1, 64, 0]));
        assert!(!s.has_adjacent_mod_signal("minecraft:overworld", [10, 64, 10]));

        let mut host = FakeHost::new();
        let rc = Railcraft::default();
        for _ in 0..rules::SIGNAL_BLINK_DELAY_TICKS {
            rc.tick_end(&mut host);
        }
        assert!(rc.state.blink.lock().unwrap().blink_state);
    }

    #[test]
    fn detector_pulse_decays_via_server_tick() {
        let mut host = FakeHost::new();
        let rc = Railcraft::default();
        assert!(
            rc.state
                .detectors
                .lock()
                .unwrap()
                .trigger("minecraft:overworld", [5, 64, 5])
        );
        assert!(
            rc.state
                .detectors
                .lock()
                .unwrap()
                .is_powered("minecraft:overworld", [5, 64, 5])
        );

        for _ in 0..rules::DETECTOR_PULSE_TICKS {
            rc.tick_end(&mut host);
        }
        assert!(
            !rc.state
                .detectors
                .lock()
                .unwrap()
                .is_powered("minecraft:overworld", [5, 64, 5])
        );
    }
}
