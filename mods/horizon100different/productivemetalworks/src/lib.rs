//! Horizon port of Productive Metalworks (`productivemetalworks`).
//!
//! Clean-room Rust rewrite matching ATM10 Aeronautics behavior:
//! - Pure domain rules & recipe tables in `rules.rs` / `recipes.rs` (zero Horizon types).
//! - Real Horizon block entities & ticking parts for Foundry Controller, Foundry Tank,
//!   Foundry Capacitor, Foundry Tap, Casting Table, and Casting Basin.
//! - Fluid model registration using 100% standalone clean-room assets bundled in `.hmod`.
//! - `/pmw` commands for inspection, unit conversion, alloy lookup, and cooling calculations.

pub mod rules;
mod game;

use game::{block_at, consume_one, give_item, item_id, lock, nbt_bool, nbt_f32, nbt_i32, nbt_str, play_sound, tell};
use mod_api::*;
use rules::recipes;
use rules::{
    CapacitorState, CastingState, CoilType, FoundryState, PmwCommand, TankState, TapState,
    CASTING_BUFFER_CAPACITY, FOUNDRY_CAPACITOR_CAPACITY, FOUNDRY_ENTITY_DAMAGE,
    FOUNDRY_ENTITY_TICK_INTERVAL, FOUNDRY_MAX_HEIGHT, FOUNDRY_MAX_VOLUME, FOUNDRY_REDETECT_INTERVAL,
    FOUNDRY_TANK_CAPACITY, FOUNDRY_TANK_TICK_RATE, FOUNDRY_TAP_RATE,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Commands registered on the server.
const COMMANDS: &[&str] = &[
    "pmw",
    "pmw info",
    "pmw alloys",
    "pmw unit <fluid:id> <amount:integer>",
    "pmw cooling <amount:integer>",
    "pmw recipe <item:id>",
    "pmw help",
];

type PosKey = (String, [i32; 3]);

/// Shared runtime mirror enabling cross-block fluid/energy transfer & right-click access,
/// synced into each block entity's `nbt` on every tick for disk persistence.
#[derive(Default)]
pub struct State {
    foundries: Mutex<HashMap<PosKey, (FoundryState, bool)>>,
    tanks: Mutex<HashMap<PosKey, (TankState, bool)>>,
    capacitors: Mutex<HashMap<PosKey, (CapacitorState, bool)>>,
    taps: Mutex<HashMap<PosKey, (TapState, bool)>>,
    castings: Mutex<HashMap<PosKey, (CastingState, bool)>>,
    /// Map drain position -> owning controller position.
    drain_owners: Mutex<HashMap<PosKey, PosKey>>,
}

impl State {
    fn save_foundry(nbt: &mut Compound, f: &FoundryState) {
        nbt.insert("pmw_formed".into(), Tag::Byte(f.formed as i8));
        nbt.insert("pmw_coil".into(), Tag::String(f.coil_type.as_str().into()));
        nbt.insert("pmw_volume".into(), Tag::Int(f.volume));
        nbt.insert("pmw_cap".into(), Tag::Int(f.tanks.capacity));
        nbt.insert("pmw_fluids".into(), Tag::String(f.encode_fluids().as_str().into()));
        nbt.insert("pmw_fuel_id".into(), Tag::String(f.fuel_fluid.as_str().into()));
        nbt.insert("pmw_fuel_amt".into(), Tag::Int(f.fuel_amount));
        nbt.insert("pmw_fuel_rem".into(), Tag::Float(f.fuel_remainder.to_bits()));
        nbt.insert("pmw_energy".into(), Tag::Int(f.energy));
        nbt.insert("pmw_energy_max".into(), Tag::Int(f.energy_max));
        nbt.insert("pmw_slots".into(), Tag::String(f.encode_slots().as_str().into()));
        nbt.insert("pmw_tick".into(), Tag::Int(f.tick_counter));
        nbt.insert("pmw_pcoil".into(), Tag::String(f.power_coil_block.as_str().into()));
    }

    fn load_foundry(nbt: &Compound) -> FoundryState {
        let mut f = FoundryState::default();
        if let Some(b) = nbt_bool(nbt, "pmw_formed") {
            f.formed = b;
        }
        if let Some(c) = nbt_str(nbt, "pmw_coil") {
            f.coil_type = CoilType::from_str_lossy(&c);
        }
        if let Some(v) = nbt_i32(nbt, "pmw_volume") {
            f.volume = v;
        }
        if let Some(c) = nbt_i32(nbt, "pmw_cap") {
            f.tanks.capacity = c;
        }
        if let Some(fl) = nbt_str(nbt, "pmw_fluids") {
            f.tanks.fluids = FoundryState::decode_fluids(&fl);
        }
        if let Some(fid) = nbt_str(nbt, "pmw_fuel_id") {
            f.fuel_fluid = fid;
        }
        if let Some(fa) = nbt_i32(nbt, "pmw_fuel_amt") {
            f.fuel_amount = fa;
        }
        if let Some(fr) = nbt_f32(nbt, "pmw_fuel_rem") {
            f.fuel_remainder = fr;
        }
        if let Some(e) = nbt_i32(nbt, "pmw_energy") {
            f.energy = e;
        }
        if let Some(em) = nbt_i32(nbt, "pmw_energy_max") {
            f.energy_max = em.max(FOUNDRY_CAPACITOR_CAPACITY);
        }
        if let Some(sl) = nbt_str(nbt, "pmw_slots") {
            f.slots = FoundryState::decode_slots(&sl);
        }
        if let Some(tc) = nbt_i32(nbt, "pmw_tick") {
            f.tick_counter = tc;
        }
        if let Some(pc) = nbt_str(nbt, "pmw_pcoil") {
            f.power_coil_block = pc;
        }
        f
    }

    fn save_tank(nbt: &mut Compound, t: &TankState) {
        nbt.insert("pmw_fluid".into(), Tag::String(t.fluid.as_str().into()));
        nbt.insert("pmw_amt".into(), Tag::Int(t.amount));
        nbt.insert("pmw_cap".into(), Tag::Int(t.capacity));
        nbt.insert("pmw_tick".into(), Tag::Int(t.tick_counter));
    }

    fn load_tank(nbt: &Compound) -> TankState {
        let mut t = TankState::default();
        if let Some(fl) = nbt_str(nbt, "pmw_fluid") {
            t.fluid = fl;
        }
        if let Some(amt) = nbt_i32(nbt, "pmw_amt") {
            t.amount = amt.clamp(0, FOUNDRY_TANK_CAPACITY);
        }
        if let Some(cap) = nbt_i32(nbt, "pmw_cap") {
            t.capacity = cap.max(1);
        }
        if let Some(tc) = nbt_i32(nbt, "pmw_tick") {
            t.tick_counter = tc;
        }
        t
    }

    fn save_capacitor(nbt: &mut Compound, c: &CapacitorState) {
        nbt.insert("pmw_energy".into(), Tag::Int(c.energy));
        nbt.insert("pmw_cap".into(), Tag::Int(c.capacity));
    }

    fn load_capacitor(nbt: &Compound) -> CapacitorState {
        let mut c = CapacitorState::default();
        if let Some(e) = nbt_i32(nbt, "pmw_energy") {
            c.energy = e.clamp(0, FOUNDRY_CAPACITOR_CAPACITY);
        }
        if let Some(cap) = nbt_i32(nbt, "pmw_cap") {
            c.capacity = cap.max(1);
        }
        c
    }

    fn save_tap(nbt: &mut Compound, t: &TapState) {
        nbt.insert("pmw_active".into(), Tag::Byte(t.is_active as i8));
        nbt.insert("pmw_fluid".into(), Tag::String(t.last_fluid.as_str().into()));
        nbt.insert("pmw_act_cnt".into(), Tag::Int(t.activation_counter));
    }

    fn load_tap(nbt: &Compound) -> TapState {
        let mut t = TapState::default();
        if let Some(a) = nbt_bool(nbt, "pmw_active") {
            t.is_active = a;
        }
        if let Some(fl) = nbt_str(nbt, "pmw_fluid") {
            t.last_fluid = fl;
        }
        if let Some(c) = nbt_i32(nbt, "pmw_act_cnt") {
            t.activation_counter = c;
        }
        t
    }

    fn save_casting(nbt: &mut Compound, c: &CastingState) {
        nbt.insert("pmw_basin".into(), Tag::Byte(c.is_basin as i8));
        nbt.insert("pmw_cast".into(), Tag::String(c.cast_item.as_str().into()));
        nbt.insert("pmw_out".into(), Tag::String(c.output_item.as_str().into()));
        nbt.insert("pmw_fluid".into(), Tag::String(c.fluid.as_str().into()));
        nbt.insert("pmw_amt".into(), Tag::Int(c.fluid_amount));
        nbt.insert("pmw_cool".into(), Tag::Int(c.cooling_time));
        nbt.insert("pmw_max_cool".into(), Tag::Int(c.max_cooling_time));
    }

    fn load_casting(nbt: &Compound, is_basin: bool) -> CastingState {
        let mut c = CastingState::new(is_basin);
        if let Some(v) = nbt_str(nbt, "pmw_cast") {
            c.cast_item = v;
        }
        if let Some(v) = nbt_str(nbt, "pmw_out") {
            c.output_item = v;
        }
        if let Some(v) = nbt_str(nbt, "pmw_fluid") {
            c.fluid = v;
        }
        if let Some(v) = nbt_i32(nbt, "pmw_amt") {
            c.fluid_amount = v.clamp(0, CASTING_BUFFER_CAPACITY);
        }
        if let Some(v) = nbt_i32(nbt, "pmw_cool") {
            c.cooling_time = v.max(0);
        }
        if let Some(v) = nbt_i32(nbt, "pmw_max_cool") {
            c.max_cooling_time = v.max(0);
        }
        c
    }

    fn detect_and_sync_foundry(&self, host: &dyn Host, dim: &str, pos: [i32; 3]) -> Result<rules::FoundryMultiblock, rules::MultiblockError> {
        let Some(level) = host.level(dim) else {
            return Err(rules::MultiblockError::NoInteriorFound);
        };
        let mb = rules::detect_multiblock(pos, |p| block_at(host, level, p))?;
        let key = (dim.to_string(), pos);
        let mut owners = lock(&self.drain_owners);
        owners.retain(|_, v| *v != key);
        for d in &mb.drains {
            owners.insert((dim.to_string(), *d), key.clone());
        }
        drop(owners);

        let mut map = lock(&self.foundries);
        let entry = map.entry(key).or_insert_with(|| (FoundryState::default(), true));
        entry.0.apply_multiblock(&mb);
        entry.1 = true;
        Ok(mb)
    }

    fn format_foundry_status(f: &FoundryState) -> String {
        if !f.formed {
            return "Foundry: unformed (build fire bricks + heating coil floor, walls, tank/capacitor, drain).".into();
        }
        let fluids = if f.tanks.fluids.is_empty() {
            "empty".to_string()
        } else {
            f.tanks
                .fluids
                .iter()
                .map(|fl| format!("{} {}", fl.fluid.strip_prefix("productivemetalworks:").unwrap_or(&fl.fluid), rules::format_fluid_units(&fl.fluid, fl.amount)))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        let fuel = match f.coil_type {
            CoilType::Fluid => format!("Fuel: {} mB ({})", f.fuel_amount, f.fuel_fluid),
            CoilType::Energy => format!("Energy: {}/{} FE", f.energy, f.energy_max),
            CoilType::Unknown => "Fuel: none".into(),
        };
        format!(
            "Foundry [vol={}, coil={}, slots={}/{}, fluid={}/{} mB] {} | Contents: {}",
            f.volume,
            f.coil_type.as_str(),
            f.slots.len(),
            f.max_slots(),
            f.tanks.total_amount(),
            f.tanks.capacity,
            fuel,
            fluids
        )
    }
}

/// Main mod hook struct.
#[derive(Default)]
pub struct Productivemetalworks {
    state: Arc<State>,
}

// --- Block Entity Parts ---

struct ControllerPart(Arc<State>);
struct TankPart(Arc<State>);
struct CapacitorPart(Arc<State>);
struct TapPart(Arc<State>);
struct FacingPart;
struct CastingPart {
    state: Arc<State>,
    is_basin: bool,
}

#[mod_api::horizon_part]
impl BlockPart for FacingPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::state_with_horizontal_facing(level, event)
    }
}

#[mod_api::horizon_part]
impl BlockPart for ControllerPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = game::placement_facing(event.context);
        let s = level.state_with_property(event.state, "facing", facing)?;
        let s = level.state_with_property(s, "attached", "false").unwrap_or(s);
        Some(Some(s))
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let dim = host.dimension().to_string();
        let pos = event.click.pos;
        let player = event.click.player;
        let Some(stack) = event.click.stack else {
            return Some(InteractionResult::TryWithEmptyHand);
        };
        let iid = item_id(host, stack);

        // Filled bucket adds fuel (lava) or molten fluid directly into the foundry
        if let Some(fluid) = recipes::bucket_to_fluid(&iid) {
            let key = (dim.clone(), pos);
            let mut f_map = lock(&self.0.foundries);
            let entry = f_map.entry(key).or_insert_with(|| (FoundryState::default(), true));
            let accepted = if fluid == "minecraft:lava" || fluid == "allthemodium:soul_lava" {
                entry.0.fuel_fluid = fluid.to_string();
                entry.0.fuel_amount += 1000;
                1000
            } else {
                entry.0.tanks.fill(fluid, 1000)
            };
            entry.1 = true;
            drop(f_map);
            if accepted > 0 {
                if consume_one(host, player, event.click.hand) {
                    let _ = give_item(host, player, "minecraft:bucket", 1);
                }
                tell(host, player, format!("Added {accepted} mB of {fluid} to foundry."));
                return Some(InteractionResult::Success);
            }
            tell(host, player, "Foundry cannot accept that fluid right now.");
            return Some(InteractionResult::Success);
        }

        // Meltable item insertion
        if recipes::MELTING_RECIPES.iter().any(|r| r.item == iid) {
            let _ = self.0.detect_and_sync_foundry(host, &dim, pos);
            let key = (dim, pos);
            let mut map = lock(&self.0.foundries);
            let entry = map.entry(key).or_insert_with(|| (FoundryState::default(), true));
            if entry.0.formed && entry.0.insert_item(&iid) {
                entry.1 = true;
                drop(map);
                consume_one(host, player, event.click.hand);
                tell(host, player, format!("Queued {iid} for melting."));
            } else {
                let msg = if entry.0.formed {
                    "Foundry melting slots are full."
                } else {
                    "Foundry is not formed yet."
                };
                drop(map);
                tell(host, player, msg);
            }
            return Some(InteractionResult::Success);
        }

        Some(InteractionResult::TryWithEmptyHand)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let dim = host.dimension().to_string();
        let pos = event.click.pos;
        let player = event.click.player;
        match self.0.detect_and_sync_foundry(host, &dim, pos) {
            Ok(_) => {
                let key = (dim, pos);
                let map = lock(&self.0.foundries);
                let line = map
                    .get(&key)
                    .map(|(f, _)| State::format_foundry_status(f))
                    .unwrap_or_else(|| "Foundry: ready.".into());
                drop(map);
                tell(host, player, line);
            }
            Err(err) => {
                let key = (dim, pos);
                let mut map = lock(&self.0.foundries);
                if let Some((f, dirty)) = map.get_mut(&key) {
                    f.clear_multiblock();
                    *dirty = true;
                }
                drop(map);
                tell(host, player, format!("Foundry invalid: {}", err.message()));
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ControllerPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let key = (dim.clone(), pos);

        let mut f = {
            let mut map = lock(&self.0.foundries);
            if let Some((existing, dirty)) = map.get_mut(&key) {
                let out = existing.clone();
                let was_dirty = *dirty;
                *dirty = false;
                (out, was_dirty)
            } else {
                let loaded = State::load_foundry(&event.entity.nbt);
                map.insert(key.clone(), (loaded.clone(), false));
                (loaded, false)
            }
        };

        let mut changed = f.1;

        // Re-detect structure periodically
        if f.0.tick_counter == 0 {
            match self.0.detect_and_sync_foundry(host, &dim, pos) {
                Ok(mb) => {
                    let prev_formed = f.0.formed;
                    f.0.apply_multiblock(&mb);
                    if !prev_formed {
                        let _ = game::set_block_prop(host, pos, "attached", "true");
                        let fy = mb.min_interior[1] - 1;
                        for fx in mb.min_interior[0]..=mb.max_interior[0] {
                            for fz in mb.min_interior[2]..=mb.max_interior[2] {
                                let _ = game::set_block_prop(host, [fx, fy, fz], "attached", "true");
                            }
                        }
                        changed = true;
                    }
                    // Pull fuel from attached tanks (for liquid coils) or energy from capacitors
                    if f.0.coil_type == CoilType::Fluid && f.0.fuel_amount < 1000 {
                        let mut tmap = lock(&self.0.tanks);
                        for tp in &mb.tanks {
                            if let Some((tank, tdirty)) = tmap.get_mut(&(dim.clone(), *tp))
                                && recipes::liquid_fuel_spec(&tank.fluid).is_some()
                                && let Some(drained) = tank.drain(1000)
                            {
                                f.0.fuel_fluid = drained.fluid;
                                f.0.fuel_amount += drained.amount;
                                *tdirty = true;
                                changed = true;
                                break;
                            }
                        }
                    }
                    if f.0.coil_type == CoilType::Energy && f.0.energy < f.0.energy_max {
                        let mut cmap = lock(&self.0.capacitors);
                        for cp in &mb.capacitors {
                            if let Some((cap, cdirty)) = cmap.get_mut(&(dim.clone(), *cp)) {
                                let take = cap.extract(f.0.energy_max - f.0.energy);
                                if take > 0 {
                                    f.0.energy += take;
                                    *cdirty = true;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                Err(_) => {
                    if f.0.formed {
                        f.0.clear_multiblock();
                        let _ = game::set_block_prop(host, pos, "attached", "false");
                        changed = true;
                    }
                }
            }
        }

        // Entity damage / meat melting inside active foundry cavity
        if f.0.formed && f.0.tick_counter % FOUNDRY_ENTITY_TICK_INTERVAL == 0 && f.0.active_fuel().is_some() {
            if let Some(level) = host.level(&dim) {
                let min = [
                    f64::from(pos[0] - 1),
                    f64::from(pos[1]),
                    f64::from(pos[2] - 1),
                ];
                let max = [
                    f64::from(pos[0] + 2),
                    f64::from(pos[1] + FOUNDRY_MAX_HEIGHT),
                    f64::from(pos[2] + 2),
                ];
                if let Some(entities) = level.entities_in(host, min, max) {
                    for ent in entities {
                        if let Some(etype) = ent.kind(host).map(|k| k.id(host))
                            && let Some(yield_fluid) = recipes::entity_melting_fluid(&etype)
                        {
                            let _ = ent.hurt(host, "minecraft:lava", FOUNDRY_ENTITY_DAMAGE, None, None);
                            f.0.tanks.fill(yield_fluid.fluid, yield_fluid.amount);
                            changed = true;
                        }
                    }
                }
            }
        }

        if f.0.tick() {
            changed = true;
        }

        if changed {
            State::save_foundry(&mut event.entity.nbt, &f.0);
            lock(&self.0.foundries).insert(key, (f.0, false));
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            // Ensure counter stays in sync in the mirror even on quiet ticks
            if f.0.tick_counter % FOUNDRY_REDETECT_INTERVAL == 0
                || f.0.tick_counter % FOUNDRY_TANK_TICK_RATE == 0
            {
                State::save_foundry(&mut event.entity.nbt, &f.0);
                lock(&self.0.foundries).insert(key, (f.0, false));
                *event.reply = BlockEntityTickReply::Changed;
            } else {
                lock(&self.0.foundries).insert(key, (f.0, false));
                *event.reply = BlockEntityTickReply::Unchanged;
            }
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for TankPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::state_with_horizontal_facing(level, event)
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let dim = host.dimension().to_string();
        let pos = event.click.pos;
        let player = event.click.player;
        let Some(stack) = event.click.stack else {
            return Some(InteractionResult::TryWithEmptyHand);
        };
        let iid = item_id(host, stack);
        let key = (dim, pos);

        if let Some(fluid) = recipes::bucket_to_fluid(&iid) {
            let mut map = lock(&self.0.tanks);
            let entry = map.entry(key).or_insert_with(|| (TankState::default(), true));
            let added = entry.0.fill(fluid, 1000);
            if added > 0 {
                entry.1 = true;
                let now = entry.0.amount;
                drop(map);
                consume_one(host, player, event.click.hand);
                let _ = give_item(host, player, "minecraft:bucket", 1);
                tell(host, player, format!("Tank filled: {fluid} ({now}/{FOUNDRY_TANK_CAPACITY} mB)"));
            } else {
                drop(map);
                tell(host, player, "Tank is full or holds a different fluid.");
            }
            return Some(InteractionResult::Success);
        }

        if iid == "minecraft:bucket" {
            let mut map = lock(&self.0.tanks);
            if let Some((tank, dirty)) = map.get_mut(&key)
                && tank.amount >= 1000
                && let Some(bucket_id) = recipes::fluid_to_bucket(&tank.fluid)
                && let Some(drained) = tank.drain(1000)
            {
                *dirty = true;
                drop(map);
                consume_one(host, player, event.click.hand);
                let _ = give_item(host, player, &bucket_id, 1);
                tell(host, player, format!("Drained 1000 mB of {}.", drained.fluid));
                return Some(InteractionResult::Success);
            }
        }

        Some(InteractionResult::TryWithEmptyHand)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let key = (host.dimension().to_string(), event.click.pos);
        let map = lock(&self.0.tanks);
        let msg = map
            .get(&key)
            .filter(|(t, _)| t.amount > 0)
            .map(|(t, _)| format!("Tank: {} {}", t.fluid, rules::format_fluid_units(&t.fluid, t.amount)))
            .unwrap_or_else(|| format!("Tank: empty (0/{FOUNDRY_TANK_CAPACITY} mB)"));
        drop(map);
        tell(host, event.click.player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TankPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let key = (dim.clone(), pos);
        let below_key = (dim, [pos[0], pos[1] - 1, pos[2]]);

        let (mut tank, mut dirty) = {
            let mut map = lock(&self.0.tanks);
            if let Some((t, d)) = map.get_mut(&key) {
                let out = (t.clone(), *d);
                *d = false;
                out
            } else {
                let loaded = State::load_tank(&event.entity.nbt);
                map.insert(key.clone(), (loaded.clone(), false));
                (loaded, false)
            }
        };

        tank.tick_counter = (tank.tick_counter + 1) % FOUNDRY_TANK_TICK_RATE;
        if tank.tick_counter == 0 && tank.amount > 0 {
            let mut map = lock(&self.0.tanks);
            if let Some((below, bdirty)) = map.get_mut(&below_key) {
                let moved = tank.drain_into(below);
                if moved > 0 {
                    *bdirty = true;
                    dirty = true;
                }
            }
            map.insert(key.clone(), (tank.clone(), false));
        } else {
            lock(&self.0.tanks).insert(key.clone(), (tank.clone(), false));
        }

        if dirty {
            State::save_tank(&mut event.entity.nbt, &tank);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for CapacitorPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::state_with_horizontal_facing(level, event)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let key = (host.dimension().to_string(), event.click.pos);
        let map = lock(&self.0.capacitors);
        let (e, cap) = map
            .get(&key)
            .map(|(c, _)| (c.energy, c.capacity))
            .unwrap_or((0, FOUNDRY_CAPACITOR_CAPACITY));
        drop(map);
        tell(host, event.click.player, format!("Foundry Capacitor: {e}/{cap} FE"));
        Some(InteractionResult::Success)
    }

    fn use_item_on(&self, _host: &mut dyn ServerHost, _event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::TryWithEmptyHand)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CapacitorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut map = lock(&self.0.capacitors);
        let entry = map.entry(key).or_insert_with(|| (State::load_capacitor(&event.entity.nbt), false));
        if entry.1 {
            State::save_capacitor(&mut event.entity.nbt, &entry.0);
            entry.1 = false;
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for TapPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::state_with_horizontal_facing(level, event)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let key = (host.dimension().to_string(), event.click.pos);
        let mut map = lock(&self.0.taps);
        let entry = map.entry(key).or_insert_with(|| (TapState::default(), true));
        entry.0.toggle();
        entry.1 = true;
        let active = entry.0.is_active;
        drop(map);
        tell(
            host,
            event.click.player,
            if active { "Foundry Tap: pouring" } else { "Foundry Tap: closed" },
        );
        Some(InteractionResult::Success)
    }

    fn use_item_on(&self, _host: &mut dyn ServerHost, _event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        Some(InteractionResult::TryWithEmptyHand)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TapPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let key = (dim.clone(), pos);

        let (mut tap, mut dirty) = {
            let mut map = lock(&self.0.taps);
            if let Some((t, d)) = map.get_mut(&key) {
                let out = (t.clone(), *d);
                *d = false;
                out
            } else {
                let loaded = State::load_tap(&event.entity.nbt);
                map.insert(key.clone(), (loaded.clone(), false));
                (loaded, false)
            }
        };

        let Some(level) = host.level(&dim) else {
            return;
        };
        if !tap.is_active {
            // Check redstone neighbors periodically
            let powered = [
                Direction::North,
                Direction::South,
                Direction::East,
                Direction::West,
                Direction::Up,
                Direction::Down,
            ]
            .into_iter()
            .any(|d| level.signal(host, pos, d).unwrap_or(0) > 0);
            if tap.poll_redstone(powered) {
                dirty = true;
            }
        }

        if tap.is_active {
            let facing = game::facing_property(host, level, pos);
            let back = rules::opposite_facing_offset(&facing);
            let src_pos = [pos[0] + back[0], pos[1] + back[1], pos[2] + back[2]];
            let dst_pos = [pos[0], pos[1] - 1, pos[2]];
            let src_key = (dim.clone(), src_pos);
            let dst_key = (dim.clone(), dst_pos);

            // Resolve drain -> controller if the tap sits on a foundry drain
            let ctrl_key = lock(&self.0.drain_owners).get(&src_key).cloned().unwrap_or(src_key.clone());

            let mut transferred = 0;
            let mut poured_fluid = String::new();

            // Check if below is a Casting Table/Basin
            let mut cmap = lock(&self.0.castings);
            if let Some((casting, cdirty)) = cmap.get_mut(&dst_key) {
                let mut fmap = lock(&self.0.foundries);
                if let Some((foundry, fdirty)) = fmap.get_mut(&ctrl_key) {
                    if let Some(first) = foundry.tanks.fluids.first() {
                        let fluid_id = first.fluid.clone();
                        let want = FOUNDRY_TAP_RATE.min(first.amount);
                        let accepted = casting.fill(&fluid_id, want);
                        if accepted > 0 {
                            foundry.tanks.drain_fluid(&fluid_id, accepted);
                            *fdirty = true;
                            *cdirty = true;
                            transferred = accepted;
                            poured_fluid = fluid_id;
                        }
                    }
                }
                drop(fmap);
                if transferred == 0 {
                    let mut tmap = lock(&self.0.tanks);
                    if let Some((tank, tdirty)) = tmap.get_mut(&src_key)
                        && tank.amount > 0
                    {
                        let accepted = casting.fill(&tank.fluid, FOUNDRY_TAP_RATE.min(tank.amount));
                        if accepted > 0 {
                            let drained = tank.drain(accepted);
                            *tdirty = true;
                            *cdirty = true;
                            transferred = accepted;
                            poured_fluid = drained.map(|d| d.fluid).unwrap_or_default();
                        }
                    }
                }
            }
            drop(cmap);

            if transferred > 0 {
                tap.last_fluid = poured_fluid;
                dirty = true;
            } else {
                tap.is_active = false;
                dirty = true;
            }
        }

        lock(&self.0.taps).insert(key, (tap.clone(), false));
        if dirty {
            State::save_tap(&mut event.entity.nbt, &tap);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for CastingPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        game::state_with_horizontal_facing(level, event)
    }

    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let dim = host.dimension().to_string();
        let pos = event.click.pos;
        let player = event.click.player;
        let Some(stack) = event.click.stack else {
            return Some(InteractionResult::TryWithEmptyHand);
        };
        let iid = item_id(host, stack);
        let key = (dim, pos);

        // Filled bucket pours into the casting buffer
        if let Some(fluid) = recipes::bucket_to_fluid(&iid) {
            let mut map = lock(&self.state.castings);
            let entry = map
                .entry(key)
                .or_insert_with(|| (CastingState::new(self.is_basin), true));
            let accepted = entry.0.fill(fluid, 1000);
            if accepted > 0 {
                entry.1 = true;
                drop(map);
                consume_one(host, player, event.click.hand);
                let _ = give_item(host, player, "minecraft:bucket", 1);
                tell(host, player, format!("Poured {accepted} mB of {fluid} into casting block."));
            } else {
                drop(map);
                tell(host, player, "Casting block is busy or full.");
            }
            return Some(InteractionResult::Success);
        }

        // Otherwise place held item as a cast if empty
        let mut map = lock(&self.state.castings);
        let entry = map
            .entry(key)
            .or_insert_with(|| (CastingState::new(self.is_basin), true));
        if entry.0.can_accept_cast() {
            entry.0.cast_item = iid.clone();
            entry.1 = true;
            drop(map);
            consume_one(host, player, event.click.hand);
            tell(host, player, format!("Placed cast: {iid}"));
            return Some(InteractionResult::Success);
        }
        drop(map);
        Some(InteractionResult::TryWithEmptyHand)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let key = (host.dimension().to_string(), event.click.pos);
        let player = event.click.player;
        let mut map = lock(&self.state.castings);
        let entry = map
            .entry(key)
            .or_insert_with(|| (CastingState::new(self.is_basin), true));
        if let Some(out) = entry.0.take_output() {
            entry.1 = true;
            drop(map);
            let _ = give_item(host, player, &out, 1);
            tell(host, player, format!("Collected: {out}"));
            return Some(InteractionResult::Success);
        }
        if !entry.0.cast_item.is_empty() && entry.0.fluid_amount == 0 && !entry.0.is_cooling() {
            let cast = std::mem::take(&mut entry.0.cast_item);
            entry.1 = true;
            drop(map);
            let _ = give_item(host, player, &cast, 1);
            tell(host, player, format!("Removed cast: {cast}"));
            return Some(InteractionResult::Success);
        }
        let msg = if entry.0.is_cooling() {
            format!(
                "Casting: cooling {}/{} ticks ({} {} mB)",
                entry.0.max_cooling_time - entry.0.cooling_time,
                entry.0.max_cooling_time,
                entry.0.fluid,
                entry.0.fluid_amount
            )
        } else if entry.0.fluid_amount > 0 {
            format!("Casting: {} {} mB (waiting for recipe)", entry.0.fluid, entry.0.fluid_amount)
        } else if !entry.0.cast_item.is_empty() {
            format!("Casting: holding cast {}", entry.0.cast_item)
        } else {
            if self.is_basin { "Casting Basin: empty".into() } else { "Casting Table: empty".into() }
        };
        drop(map);
        tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CastingPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let dim = host.dimension().to_string();
        let pos = event.pos;
        let key = (dim.clone(), pos);

        let (mut casting, mut dirty) = {
            let mut map = lock(&self.state.castings);
            if let Some((c, d)) = map.get_mut(&key) {
                let out = (c.clone(), *d);
                *d = false;
                out
            } else {
                let loaded = State::load_casting(&event.entity.nbt, self.is_basin);
                map.insert(key.clone(), (loaded.clone(), false));
                (loaded, false)
            }
        };

        let was_cooling = casting.is_cooling();
        if let Some(_finished) = casting.tick() {
            dirty = true;
            if let Some(level) = host.level(&dim) {
                play_sound(host, level, pos, "minecraft:block.lava.extinguish");
            }
        } else if was_cooling || casting.is_cooling() {
            dirty = true;
        }

        lock(&self.state.castings).insert(key, (casting.clone(), false));
        if dirty {
            State::save_casting(&mut event.entity.nbt, &casting);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

// --- Command handling ---

fn handle_parsed_command(cmd: PmwCommand) -> String {
    match cmd {
        PmwCommand::Info => format!(
            "Productive Metalworks: {} fluids, {} alloys, {} melting recipes, {} casting recipes, max foundry vol={FOUNDRY_MAX_VOLUME}, max height={FOUNDRY_MAX_HEIGHT}",
            recipes::FLUIDS.len(),
            recipes::ALLOY_RECIPES.len(),
            recipes::MELTING_RECIPES.len(),
            recipes::CASTING_RECIPES.len(),
        ),
        PmwCommand::Alloys => {
            let names: Vec<&str> = recipes::ALLOY_RECIPES.iter().map(|a| a.id).collect();
            format!("Alloys ({}): {}", names.len(), names.join(", "))
        }
        PmwCommand::Unit { fluid, amount } => {
            format!("{fluid}: {}", rules::format_fluid_units(&fluid, amount))
        }
        PmwCommand::Cooling { amount } => {
            format!("{amount} mB cools in {} ticks", rules::cooling_ticks(amount))
        }
        PmwCommand::Recipe { item } => {
            if let Some(r) = recipes::find_melting_recipe(&item, 3000) {
                let outs: Vec<String> = r
                    .results
                    .iter()
                    .map(|o| format!("{} mB {}", o.amount, o.fluid))
                    .collect();
                format!("{item} melts (>= {} C) -> {}", r.min_temp, outs.join(" + "))
            } else {
                format!("No melting recipe found for {item}")
            }
        }
        PmwCommand::Help => {
            "Usage: /pmw [info | alloys | unit <fluid:id> <amount:integer> | cooling <amount:integer> | recipe <item:id>]".into()
        }
    }
}

fn handle_invocation(inv: &CommandInvocation) -> Option<String> {
    let root = inv.literals.first()?.as_str();
    if root != "pmw" && root != "metalworks" {
        return None;
    }
    let sub = inv.literals.get(1).map(String::as_str);
    let arg_str = |name: &str| -> Option<String> {
        inv.arguments
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| match &a.value {
                CommandArgumentValue::Id(id) => Some(id.to_string()),
                CommandArgumentValue::String(s) => Some(s.clone()),
                _ => None,
            })
    };
    let arg_int = |name: &str| -> Option<i32> {
        inv.arguments
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| match &a.value {
                CommandArgumentValue::Integer(n) => Some(*n),
                _ => None,
            })
    };
    let cmd = match sub {
        None | Some("info") => PmwCommand::Info,
        Some("alloys") => PmwCommand::Alloys,
        Some("unit") => PmwCommand::Unit {
            fluid: arg_str("fluid")?,
            amount: arg_int("amount")?,
        },
        Some("cooling") => PmwCommand::Cooling {
            amount: arg_int("amount")?,
        },
        Some("recipe") => PmwCommand::Recipe {
            item: arg_str("item")?,
        },
        _ => PmwCommand::Help,
    };
    Some(handle_parsed_command(cmd))
}

#[cfg(test)]
fn handle_command(raw: &str) -> Option<String> {
    rules::parse_pmw_command(raw).map(handle_parsed_command)
}

#[mod_api::horizon_mod]
impl Hooks for Productivemetalworks {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let controller_ids = rules::colored_block_ids("foundry_controller");
        let controller_refs: Vec<&str> = controller_ids.iter().map(String::as_str).collect();
        let controller_be = r
            .block_entity_type("foundry_controller")
            .blocks(&controller_refs)
            .build();
        let _ = r.block_entity_part(&controller_be, ControllerPart(self.state.clone()));

        let tank_ids = rules::colored_block_ids("foundry_tank");
        let tank_refs: Vec<&str> = tank_ids.iter().map(String::as_str).collect();
        let tank_be = r
            .block_entity_type("foundry_tank")
            .blocks(&tank_refs)
            .build();
        let _ = r.block_entity_part(&tank_be, TankPart(self.state.clone()));

        let cap_ids = rules::colored_block_ids("foundry_capacitor");
        let cap_refs: Vec<&str> = cap_ids.iter().map(String::as_str).collect();
        let cap_be = r
            .block_entity_type("foundry_capacitor")
            .blocks(&cap_refs)
            .build();
        let _ = r.block_entity_part(&cap_be, CapacitorPart(self.state.clone()));

        let tap_be = r
            .block_entity_type("foundry_tap")
            .blocks(&["productivemetalworks:foundry_tap"])
            .build();
        let _ = r.block_entity_part(&tap_be, TapPart(self.state.clone()));

        let table_be = r
            .block_entity_type("casting_table")
            .blocks(&["productivemetalworks:casting_table"])
            .build();
        let _ = r.block_entity_part(
            &table_be,
            CastingPart {
                state: self.state.clone(),
                is_basin: false,
            },
        );

        let basin_be = r
            .block_entity_type("casting_basin")
            .blocks(&["productivemetalworks:casting_basin"])
            .build();
        let _ = r.block_entity_part(
            &basin_be,
            CastingPart {
                state: self.state.clone(),
                is_basin: true,
            },
        );

        // Horizontal facing placement for non-block-entity foundry blocks.
        for suffix in ["fire_bricks", "foundry_drain", "foundry_window"] {
            for id in rules::colored_block_ids(suffix) {
                let key = r.block_key(&id);
                r.block_part(key, FacingPart);
            }
        }
    }

    fn register_fluid_models(&self, _ctx: &RegistrationContext, event: &mut RegisterFluidModelsEvent<'_>) {
        for fluid in recipes::FLUIDS {
            let mut model = FluidModel::default();
            model.fluid = format!("{}:{}", recipes::MOD_ID, fluid.path);
            model.still = Some("productivemetalworks:block/fluid/molten_metal".into());
            model.flowing = Some("productivemetalworks:block/fluid/molten_metal_flow".into());
            event.models.push(model);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match handle_invocation(event.command) {
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
            None => Flow::Continue,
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
            "productivemetalworks",
            Box::new(Productivemetalworks::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(recipes::FLUIDS.len(), 44);
            assert_eq!(recipes::ALLOY_RECIPES.len(), 14);
        });
    }

    #[test]
    fn commands_respond_with_real_data() {
        assert!(handle_command("pmw info").unwrap().contains("44 fluids"));
        assert!(handle_command("pmw alloys").unwrap().contains("molten_brass"));
        assert_eq!(
            handle_command("pmw unit productivemetalworks:molten_iron 920").unwrap(),
            "productivemetalworks:molten_iron: 1 block, 1 ingot, 2 nugget (920 mB)"
        );
        assert_eq!(
            handle_command("pmw cooling 90").unwrap(),
            "90 mB cools in 23 ticks"
        );
        assert!(handle_command("pmw recipe minecraft:iron_ingot").unwrap().contains("molten_iron"));
        assert!(handle_command("vanilla say hi").is_none());
    }

    #[test]
    fn nbt_roundtrips_preserve_state() {
        let mut f = FoundryState::default();
        f.formed = true;
        f.coil_type = CoilType::Fluid;
        f.volume = 9;
        f.tanks.capacity = 9000;
        f.fuel_amount = 1000;
        f.tanks.fill("productivemetalworks:molten_iron", 180);
        f.insert_item("minecraft:gold_ingot");
        let mut nbt = Compound::new();
        State::save_foundry(&mut nbt, &f);
        let restored = State::load_foundry(&nbt);
        assert_eq!(restored.volume, 9);
        assert_eq!(restored.tanks.amount_of("productivemetalworks:molten_iron"), 180);
        assert_eq!(restored.slots.len(), 1);

        let mut c = CastingState::new(false);
        c.cast_item = "productivemetalworks:ingot_cast".into();
        c.fluid = "productivemetalworks:molten_iron".into();
        c.fluid_amount = 90;
        c.cooling_time = 10;
        c.max_cooling_time = 23;
        let mut cnbt = Compound::new();
        State::save_casting(&mut cnbt, &c);
        let crest = State::load_casting(&cnbt, false);
        assert_eq!(crest, c);
    }

    #[test]
    fn fluid_models_build_for_all_44_fluids() {
        let mut models = Vec::new();
        for fluid in recipes::FLUIDS {
            let mut model = FluidModel::default();
            model.fluid = format!("{}:{}", recipes::MOD_ID, fluid.path);
            model.still = Some("productivemetalworks:block/fluid/molten_metal".into());
            model.flowing = Some("productivemetalworks:block/fluid/molten_metal_flow".into());
            models.push(model);
        }
        assert_eq!(models.len(), 44);
        assert!(models.iter().any(|fm| fm.fluid == "productivemetalworks:molten_iron"));
    }

    #[test]
    fn command_handlers_cover_all_subcommands() {
        assert_eq!(
            handle_parsed_command(PmwCommand::Unit {
                fluid: "productivemetalworks:molten_gold".into(),
                amount: 810,
            }),
            "productivemetalworks:molten_gold: 1 block (810 mB)"
        );
        assert!(handle_parsed_command(PmwCommand::Help).contains("Usage: /pmw"));
        assert!(handle_parsed_command(PmwCommand::Recipe {
            item: "minecraft:diamond_block".into(),
        })
        .contains("molten_diamond"));
        assert!(handle_parsed_command(PmwCommand::Recipe {
            item: "minecraft:dirt".into(),
        })
        .contains("No melting recipe"));
    }

    #[test]
    fn fake_host_exercises_state_and_registration() {
        let entries = vec![ModEntry::new(
            "productivemetalworks",
            Box::new(Productivemetalworks::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let dim = "minecraft:overworld";
            let state = State::default();
            let mut fmap = lock(&state.foundries);
            let mut f = FoundryState::default();
            f.formed = true;
            f.coil_type = CoilType::Fluid;
            f.volume = 12;
            f.tanks.capacity = 12_000;
            f.fuel_amount = 500;
            f.tanks.fill("productivemetalworks:molten_copper", 90);
            fmap.insert((dim.into(), [0, 64, 0]), (f, true));
            let line = State::format_foundry_status(&fmap[&(dim.into(), [0, 64, 0])].0);
            assert!(line.contains("vol=12"));
            assert!(line.contains("coil=fluid"));
            assert!(line.contains("molten_copper"));

            // Also check tank, capacitor, and tap NBT roundtrips
            let mut tank = TankState::default();
            tank.fill("minecraft:lava", 2000);
            let mut tnbt = Compound::new();
            State::save_tank(&mut tnbt, &tank);
            assert_eq!(State::load_tank(&tnbt), tank);

            let mut cap = CapacitorState::default();
            cap.receive(15_000);
            let mut cap_nbt = Compound::new();
            State::save_capacitor(&mut cap_nbt, &cap);
            assert_eq!(State::load_capacitor(&cap_nbt), cap);

            let mut tap = TapState::default();
            tap.toggle();
            tap.last_fluid = "productivemetalworks:molten_iron".into();
            let mut tap_nbt = Compound::new();
            State::save_tap(&mut tap_nbt, &tap);
            assert_eq!(State::load_tap(&tap_nbt), tap);
        });
    }

    #[test]
    fn placement_facing_maps_yaw_toward_player() {
        let mut ctx = PlacementContext::new(BlockPos::new(0, 100, 0), Direction::Up, None);
        for (yaw, expected) in [
            (0.0, "north"),
            (90.0, "east"),
            (180.0, "south"),
            (270.0, "west"),
            (-90.0, "west"),
            (359.0, "north"),
        ] {
            ctx.yaw = yaw;
            assert_eq!(game::placement_facing(&ctx), expected, "yaw={yaw}");
        }
    }
}
