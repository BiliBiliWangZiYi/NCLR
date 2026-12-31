//! MFFS machine `BlockEntityPart`s and `ForceFieldPart`.
//!
//! Live machine states live in `State` (guarded by Mutex) for lock-free
//! interaction from `use_item_on`, `RemoteController`, `FortronCapacitor`
//! transfers, and `/mffs` commands. Each machine's `block_entity_tick`
//! hydrates from `entity.nbt["mffs_state"]` on load and persists back on change.

use crate::game::{self, lock, tell};
use crate::items;
use crate::rules::{
    self, BiometricState, CoercionDeriverState, ConfiscationMode, EnergyMode, FieldPermission,
    FortronCapacitorState, FortronNode, GridDevice, InterdictionState, MachineKind, ModuleBag,
    ModuleType, Pos, ProjectedFieldMeta, ProjectorMode, ProjectorState, TransferMode,
    SAFE_FIELD_POINT_CAP,
};
use crate::State;
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const NBT_KEY: &str = "mffs_state";

/// Per-position live machine state caches, synced with BlockEntity NBT on tick.
#[derive(Default)]
pub struct MachineStore {
    pub coercions: BTreeMap<(String, Pos), CoercionDeriverState>,
    pub capacitors: BTreeMap<(String, Pos), FortronCapacitorState>,
    pub projectors: BTreeMap<(String, Pos), ProjectorState>,
    pub biometrics: BTreeMap<(String, Pos), BiometricState>,
    pub interdictions: BTreeMap<(String, Pos), InterdictionState>,
}

impl MachineStore {
    pub fn remove(&mut self, dim: &str, pos: Pos) {
        let key = (dim.to_string(), pos);
        self.coercions.remove(&key);
        self.capacitors.remove(&key);
        self.projectors.remove(&key);
        self.biometrics.remove(&key);
        self.interdictions.remove(&key);
    }

    pub fn get_fortron(&self, dim: &str, pos: Pos) -> Option<(i32, i32)> {
        let key = (dim.to_string(), pos);
        if let Some(s) = self.coercions.get(&key) {
            return Some((s.fortron_stored, s.fortron_capacity()));
        }
        if let Some(s) = self.capacitors.get(&key) {
            return Some((s.fortron_stored, s.fortron_capacity()));
        }
        if let Some(s) = self.projectors.get(&key) {
            return Some((s.fortron_stored, s.fortron_capacity()));
        }
        if let Some(s) = self.biometrics.get(&key) {
            return Some((s.fortron_stored, rules::BIOMETRIC_BASE_CAPACITY * rules::FORTRON_UNIT));
        }
        if let Some(s) = self.interdictions.get(&key) {
            return Some((s.fortron_stored, s.fortron_capacity()));
        }
        None
    }

    pub fn set_fortron(&mut self, dim: &str, pos: Pos, value: i32) {
        let key = (dim.to_string(), pos);
        if let Some(s) = self.coercions.get_mut(&key) {
            s.fortron_stored = value.clamp(0, s.fortron_capacity());
        } else if let Some(s) = self.capacitors.get_mut(&key) {
            s.fortron_stored = value.clamp(0, s.fortron_capacity());
        } else if let Some(s) = self.projectors.get_mut(&key) {
            s.fortron_stored = value.clamp(0, s.fortron_capacity());
        } else if let Some(s) = self.biometrics.get_mut(&key) {
            s.fortron_stored = value.clamp(0, rules::BIOMETRIC_BASE_CAPACITY * rules::FORTRON_UNIT);
        } else if let Some(s) = self.interdictions.get_mut(&key) {
            s.fortron_stored = value.clamp(0, s.fortron_capacity());
        }
    }
}

// ---------------------------------------------------------------------------
// NBT Serialization helpers
// ---------------------------------------------------------------------------

fn save_modules(nbt: &mut Compound, bag: &ModuleBag) {
    let mut mc = Compound::new();
    for (m, c) in &bag.counts {
        mc.insert(m.item_id().into(), Tag::Int(*c));
    }
    nbt.insert("modules".into(), Tag::Compound(mc));
}

fn load_modules(nbt: &Compound) -> ModuleBag {
    let mut bag = ModuleBag::default();
    if let Some(mc) = game::nbt_compound(nbt, "modules") {
        for (k, v) in mc.iter() {
            let key = k.to_string_lossy();
            if let (Some(m), Tag::Int(c)) = (ModuleType::from_item_id(&key), v) {
                bag.add(m, *c);
            }
        }
    }
    bag
}

fn read_state(entity: &ModBlockEntityView<'_>) -> Compound {
    game::nbt_compound(&entity.nbt, NBT_KEY).unwrap_or_default()
}

fn write_state(entity: &mut ModBlockEntityView<'_>, c: Compound) {
    entity.nbt.insert(NBT_KEY.into(), Tag::Compound(c));
}

fn save_coercion(s: &CoercionDeriverState) -> Compound {
    let mut c = Compound::new();
    c.insert("active".into(), Tag::Byte(i8::from(s.active)));
    c.insert("freq".into(), Tag::Int(s.frequency));
    c.insert("energy_mode".into(), Tag::String(s.energy_mode.as_str().into()));
    c.insert("fortron".into(), Tag::Int(s.fortron_stored));
    c.insert("fe".into(), Tag::Int(s.energy_stored));
    c.insert("cat_ticks".into(), Tag::Int(s.catalyst_ticks));
    c.insert("cat_count".into(), Tag::Int(s.catalyst_count));
    save_modules(&mut c, &s.modules);
    c
}

fn load_coercion(c: &Compound) -> CoercionDeriverState {
    CoercionDeriverState {
        active: game::nbt_bool(c, "active").unwrap_or(false),
        frequency: game::nbt_i32(c, "freq").unwrap_or(0),
        energy_mode: game::nbt_str(c, "energy_mode")
            .and_then(|s| EnergyMode::parse(&s))
            .unwrap_or(EnergyMode::Derive),
        fortron_stored: game::nbt_i32(c, "fortron").unwrap_or(0),
        energy_stored: game::nbt_i32(c, "fe").unwrap_or(0),
        catalyst_ticks: game::nbt_i32(c, "cat_ticks").unwrap_or(0),
        catalyst_count: game::nbt_i32(c, "cat_count").unwrap_or(0),
        fortron_produced_last_tick: 0,
        modules: load_modules(c),
    }
}

fn save_capacitor(s: &FortronCapacitorState) -> Compound {
    let mut c = Compound::new();
    c.insert("active".into(), Tag::Byte(i8::from(s.active)));
    c.insert("freq".into(), Tag::Int(s.frequency));
    c.insert("fortron".into(), Tag::Int(s.fortron_stored));
    c.insert("transfer_mode".into(), Tag::String(s.transfer_mode.as_str().into()));
    c.insert("infinite".into(), Tag::Byte(i8::from(s.infinite_power)));
    save_modules(&mut c, &s.modules);
    c
}

fn load_capacitor(c: &Compound) -> FortronCapacitorState {
    FortronCapacitorState {
        active: game::nbt_bool(c, "active").unwrap_or(false),
        frequency: game::nbt_i32(c, "freq").unwrap_or(0),
        fortron_stored: game::nbt_i32(c, "fortron").unwrap_or(0),
        transfer_mode: game::nbt_str(c, "transfer_mode")
            .and_then(|s| TransferMode::parse(&s))
            .unwrap_or(TransferMode::Equalize),
        infinite_power: game::nbt_bool(c, "infinite").unwrap_or(false),
        modules: load_modules(c),
    }
}

fn save_projector(s: &ProjectorState) -> Compound {
    let mut c = Compound::new();
    c.insert("active".into(), Tag::Byte(i8::from(s.active)));
    c.insert("freq".into(), Tag::Int(s.frequency));
    c.insert("fortron".into(), Tag::Int(s.fortron_stored));
    c.insert("mode".into(), Tag::String(s.mode.as_str().into()));
    c.insert("scale".into(), Tag::Int(s.scale));
    c.insert("yaw".into(), Tag::Int(s.yaw_deg));
    c.insert("pitch".into(), Tag::Int(s.pitch_deg));
    save_modules(&mut c, &s.modules);
    c
}

fn load_projector(c: &Compound) -> ProjectorState {
    let scale = game::nbt_i32(c, "scale").unwrap_or(4).clamp(1, 32);
    ProjectorState {
        active: game::nbt_bool(c, "active").unwrap_or(false),
        frequency: game::nbt_i32(c, "freq").unwrap_or(0),
        fortron_stored: game::nbt_i32(c, "fortron").unwrap_or(0),
        mode: game::nbt_str(c, "mode")
            .and_then(|s| ProjectorMode::parse(&s))
            .unwrap_or(ProjectorMode::Cube),
        scale,
        positive_scale: [scale, scale, scale],
        negative_scale: [scale, scale, scale],
        translation: [0, 0, 0],
        yaw_deg: game::nbt_i32(c, "yaw").unwrap_or(0),
        pitch_deg: game::nbt_i32(c, "pitch").unwrap_or(0),
        modules: load_modules(c),
        side_modules: Default::default(),
        custom_primary: None,
        custom_secondary: None,
    }
}

fn save_biometric(s: &BiometricState) -> Compound {
    let mut c = Compound::new();
    c.insert("active".into(), Tag::Byte(i8::from(s.active)));
    c.insert("freq".into(), Tag::Int(s.frequency));
    c.insert("fortron".into(), Tag::Int(s.fortron_stored));
    if let Some(m) = s.master_uuid {
        let ms = format!("{m:032x}");
        c.insert("master".into(), Tag::String(ms.as_str().into()));
    }
    let mut rights = Compound::new();
    for (u, mask) in &s.rights {
        let us = format!("{u:032x}");
        rights.insert(us.as_str().into(), Tag::Byte(*mask as i8));
    }
    c.insert("rights".into(), Tag::Compound(rights));
    c
}

fn load_biometric(c: &Compound) -> BiometricState {
    let master_uuid = game::nbt_str(c, "master").and_then(|s| u128::from_str_radix(&s, 16).ok());
    let mut rights = BTreeMap::new();
    if let Some(rc) = game::nbt_compound(c, "rights") {
        for (k, v) in rc.iter() {
            let ks = k.to_string_lossy();
            if let (Ok(u), Tag::Byte(mask)) = (u128::from_str_radix(&ks, 16), v) {
                rights.insert(u, *mask as u8);
            }
        }
    }
    BiometricState {
        active: game::nbt_bool(c, "active").unwrap_or(false),
        frequency: game::nbt_i32(c, "freq").unwrap_or(0),
        fortron_stored: game::nbt_i32(c, "fortron").unwrap_or(0),
        master_uuid,
        rights,
    }
}

fn save_interdiction(s: &InterdictionState) -> Compound {
    let mut c = Compound::new();
    c.insert("active".into(), Tag::Byte(i8::from(s.active)));
    c.insert("freq".into(), Tag::Int(s.frequency));
    c.insert("fortron".into(), Tag::Int(s.fortron_stored));
    c.insert(
        "confiscation_mode".into(),
        Tag::String(s.confiscation_mode.as_str().into()),
    );
    let mut banned = Compound::new();
    for item in &s.banned_items {
        banned.insert(item.as_str().into(), Tag::Byte(1));
    }
    c.insert("banned".into(), Tag::Compound(banned));
    save_modules(&mut c, &s.modules);
    c
}

fn load_interdiction(c: &Compound) -> InterdictionState {
    let mut banned_items = BTreeSet::new();
    if let Some(bc) = game::nbt_compound(c, "banned") {
        for (k, _) in bc.iter() {
            banned_items.insert(k.to_string_lossy());
        }
    }
    InterdictionState {
        active: game::nbt_bool(c, "active").unwrap_or(false),
        frequency: game::nbt_i32(c, "freq").unwrap_or(0),
        fortron_stored: game::nbt_i32(c, "fortron").unwrap_or(0),
        confiscation_mode: game::nbt_str(c, "confiscation_mode")
            .and_then(|s| ConfiscationMode::parse(&s))
            .unwrap_or(ConfiscationMode::Blacklist),
        banned_items,
        modules: load_modules(c),
    }
}

// ---------------------------------------------------------------------------
// Force Field placement/teardown helpers
// ---------------------------------------------------------------------------

pub fn clear_projector_field(state: &State, host: &mut dyn ServerHost, dim: &str, origin: Pos) {
    let positions: Vec<Pos> = {
        let mut grid = lock(&state.grid);
        let list: Vec<Pos> = grid
            .fields
            .iter()
            .filter(|((d, _), m)| d == dim && m.projector_pos == origin)
            .map(|((_, p), _)| *p)
            .collect();
        grid.fields
            .retain(|(d, _), m| !(d == dim && m.projector_pos == origin));
        list
    };
    if let Some(level) = host.level(dim) {
        for pos in positions {
            let cur = game::block_name(&*host, level.block(&*host, pos));
            if cur == "mffs:force_field" {
                let _ = game::set_block(host, level, pos, "minecraft:air");
            }
        }
    }
}

fn project_field_step(
    state: &State,
    host: &mut dyn ServerHost,
    dim: &str,
    origin: Pos,
    proj: &mut ProjectorState,
) {
    let points = proj.calculate_field_positions(origin, SAFE_FIELD_POINT_CAP);
    let cost = proj.fortron_cost(points.len());
    if proj.fortron_stored < cost {
        return;
    }
    let Some(level) = host.level(dim) else {
        return;
    };
    let speed = proj.projection_speed().max(1) as usize;
    let mut placed = 0usize;
    let is_sponge = proj.is_sponge();
    let is_disintegrate = proj.is_disintegration();
    let is_fusion = proj.is_fusion();

    for pos in points {
        if placed >= speed {
            break;
        }
        let cur = game::block_name(&*host, level.block(&*host, pos));
        if cur == "mffs:force_field" {
            continue;
        }
        if is_fusion && lock(&state.grid).has_overlapping_fusion(dim, pos, proj.frequency, origin) {
            continue;
        }
        if is_sponge && game::is_fluid_block(cur) {
            if game::set_block(host, level, pos, "minecraft:air") {
                placed += 1;
            }
            continue;
        }
        if is_disintegrate && !game::is_replaceable_for_field(cur) && !game::is_unbreakable(cur) {
            let _ = level.destroy_block(host, pos, true, None, false);
            placed += 1;
            continue;
        }
        if game::is_replaceable_for_field(cur)
            && game::set_block(host, level, pos, "mffs:force_field")
        {
            lock(&state.grid).fields.insert(
                (dim.to_string(), pos),
                ProjectedFieldMeta {
                    dimension: dim.to_string(),
                    projector_pos: origin,
                    frequency: proj.frequency,
                    shock_damage: proj.shock_damage(),
                    glow: proj.is_glow(),
                    reinforced: proj.is_reinforced(),
                },
            );
            placed += 1;
        }
    }
    if placed > 0 {
        proj.fortron_stored = (proj.fortron_stored - cost).max(0);
    }
}

// ---------------------------------------------------------------------------
// Shared helper for card/remote click interactions
// ---------------------------------------------------------------------------

fn handle_common_item_click(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    dim: &str,
    pos: Pos,
    machine_freq: &mut i32,
    kind: MachineKind,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    let id = game::stack_id(&*host, stack);
    let uuid = click.player;
    let player = host.player(uuid)?;
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

    if id == "mffs:frequency_card" {
        let card_freq = items::read_card_frequency(stack);
        if card_freq == 0 && *machine_freq != 0 {
            let updated = items::make_freq_stack(stack, *machine_freq);
            game::set_player_hand_item(host, uuid, click.hand, Some(updated));
            tell(
                host,
                uuid,
                format!(
                    "[MFFS] Copied frequency #{} from {} onto card.",
                    *machine_freq,
                    kind.label()
                ),
            );
        } else if card_freq != 0 {
            *machine_freq = card_freq;
            tell(
                host,
                uuid,
                format!("[MFFS] {} linked to frequency #{card_freq}", kind.label()),
            );
        } else {
            let freq_gen = rules::generate_frequency(
                (pos[0] as u64).wrapping_mul(73_856_093)
                    ^ (pos[1] as u64).wrapping_mul(19_349_663)
                    ^ (pos[2] as u64).wrapping_mul(83_492_791),
            );
            *machine_freq = freq_gen;
            let updated = items::make_freq_stack(stack, freq_gen);
            game::set_player_hand_item(host, uuid, click.hand, Some(updated));
            tell(
                host,
                uuid,
                format!("[MFFS] {} assigned frequency #{freq_gen}", kind.label()),
            );
        }
        return Some(InteractionResult::SuccessServer);
    }
    if id == "mffs:remote_controller" && sneaking {
        let linked = items::make_linked_remote(stack, dim, pos);
        game::set_player_hand_item(host, uuid, click.hand, Some(linked));
        tell(
            host,
            uuid,
            format!(
                "[MFFS] Remote Controller linked to {} at ({}, {}, {}) in {dim}",
                kind.label(),
                pos[0],
                pos[1],
                pos[2]
            ),
        );
        return Some(InteractionResult::SuccessServer);
    }
    None
}

// ---------------------------------------------------------------------------
// 1. Coercion Deriver
// ---------------------------------------------------------------------------

pub struct CoercionDeriverPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for CoercionDeriverPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let item_id = click.stack.map(|s| game::stack_id(&*host, s)).unwrap_or("");
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).coercions.get(&key).cloned().unwrap_or_default();
        if let Some(res) = handle_common_item_click(host, click, dim, pos, &mut st.frequency, MachineKind::CoercionDeriver) {
            lock(&self.0.machines).coercions.insert(key, st);
            return Some(res);
        }
        if rules::is_fortron_fuel(item_id) {
            st.catalyst_count += 1;
            tell(host, click.player, format!("[MFFS] Loaded catalyst ({} queued).", st.catalyst_count));
        } else if let Some(m) = ModuleType::from_item_id(item_id) {
            st.modules.add(m, 1);
            tell(host, click.player, format!("[MFFS] Installed {:?} module (x{}).", m, st.modules.count(m)));
        } else if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            tell(host, click.player, format!("[MFFS] Coercion Deriver: {}", if st.active { "ACTIVE" } else { "IDLE" }));
        } else {
            st.energy_mode = st.energy_mode.next();
            tell(host, click.player, format!("[MFFS] Coercion Deriver mode: {}", st.energy_mode.as_str()));
        }
        lock(&self.0.machines).coercions.insert(key, st);
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).coercions.get(&key).cloned().unwrap_or_default();
        if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            lock(&self.0.machines).coercions.insert(key, st.clone());
        }
        tell(
            host,
            click.player,
            format!(
                "[MFFS] Coercion Deriver | {} | mode={} | freq=#{} | fortron={}/{} mB | cat={} | last={}/t",
                if st.active { "ACTIVE" } else { "IDLE" },
                st.energy_mode.as_str(),
                st.frequency,
                st.fortron_stored,
                st.fortron_capacity(),
                st.catalyst_count,
                st.fortron_produced_last_tick
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CoercionDeriverPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let key = (dim.clone(), pos);
        let cfg = lock(&self.0.grid).config.clone();
        let mut st = {
            let mut ms = lock(&self.0.machines);
            ms.coercions
                .entry(key.clone())
                .or_insert_with(|| load_coercion(&read_state(&event.entity)))
                .clone()
        };
        st.tick(&cfg);
        write_state(&mut event.entity, save_coercion(&st));
        let active = st.active;
        let freq = st.frequency;
        lock(&self.0.machines).coercions.insert(key, st);
        lock(&self.0.grid).upsert_device(GridDevice {
            kind: MachineKind::CoercionDeriver,
            dimension: dim,
            pos,
            frequency: freq,
            active,
            range: 0,
            has_anti_spawn: false,
            has_block_access: false,
            has_block_alter: false,
        });
    }
}

// ---------------------------------------------------------------------------
// 2. Fortron Capacitor
// ---------------------------------------------------------------------------

pub struct FortronCapacitorPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for FortronCapacitorPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let item_id = click.stack.map(|s| game::stack_id(&*host, s)).unwrap_or("");
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).capacitors.get(&key).cloned().unwrap_or_default();
        if let Some(res) = handle_common_item_click(host, click, dim, pos, &mut st.frequency, MachineKind::FortronCapacitor) {
            lock(&self.0.machines).capacitors.insert(key, st);
            return Some(res);
        }
        if item_id == "mffs:infinite_power_card" {
            st.infinite_power = !st.infinite_power;
            if st.infinite_power {
                st.fortron_stored = st.fortron_capacity();
            }
            tell(host, click.player, format!("[MFFS] Capacitor Infinite Power: {}", if st.infinite_power { "ON" } else { "OFF" }));
        } else if let Some(m) = ModuleType::from_item_id(item_id) {
            st.modules.add(m, 1);
            tell(host, click.player, format!("[MFFS] Installed {:?} module (x{}).", m, st.modules.count(m)));
        } else if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            tell(host, click.player, format!("[MFFS] Fortron Capacitor: {}", if st.active { "ACTIVE" } else { "IDLE" }));
        } else {
            st.transfer_mode = st.transfer_mode.next();
            tell(host, click.player, format!("[MFFS] Capacitor transfer mode: {}", st.transfer_mode.as_str()));
        }
        lock(&self.0.machines).capacitors.insert(key, st);
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).capacitors.get(&key).cloned().unwrap_or_default();
        if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            lock(&self.0.machines).capacitors.insert(key, st.clone());
        }
        tell(
            host,
            click.player,
            format!(
                "[MFFS] Fortron Capacitor | {} | transfer={} | freq=#{} | fortron={}/{} mB | range={} | rate={}",
                if st.active { "ACTIVE" } else { "IDLE" },
                st.transfer_mode.as_str(),
                st.frequency,
                st.fortron_stored,
                st.fortron_capacity(),
                st.transmission_range(),
                st.transmission_rate()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for FortronCapacitorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let key = (dim.clone(), pos);
        let mut st = {
            let mut ms = lock(&self.0.machines);
            ms.capacitors
                .entry(key.clone())
                .or_insert_with(|| load_capacitor(&read_state(&event.entity)))
                .clone()
        };
        if st.infinite_power {
            st.fortron_stored = st.fortron_capacity();
        }
        let tick = self.0.tick_counter.load(Ordering::Relaxed);
        if st.active && st.frequency != 0 && tick % 10 == 0 {
            let peer_positions: Vec<Pos> = {
                let grid = lock(&self.0.grid);
                grid.devices_on_frequency(&dim, pos, st.transmission_range(), st.frequency)
                    .into_iter()
                    .filter(|d| d.pos != pos)
                    .map(|d| d.pos)
                    .collect()
            };
            if !peer_positions.is_empty() {
                let mut src = FortronNode {
                    pos,
                    stored: st.fortron_stored,
                    capacity: st.fortron_capacity(),
                };
                let mut ms = lock(&self.0.machines);
                let mut peers: Vec<FortronNode> = peer_positions
                    .iter()
                    .filter_map(|ppos| {
                        let (stored, capacity) = ms.get_fortron(&dim, *ppos)?;
                        Some(FortronNode {
                            pos: *ppos,
                            stored,
                            capacity,
                        })
                    })
                    .collect();
                if !peers.is_empty() {
                    let _ = rules::transfer_fortron(&mut src, &mut peers, st.transfer_mode, st.transmission_rate());
                    st.fortron_stored = src.stored;
                    for peer in peers {
                        ms.set_fortron(&dim, peer.pos, peer.stored);
                    }
                }
            }
        }
        write_state(&mut event.entity, save_capacitor(&st));
        let (active, freq, range) = (st.active, st.frequency, st.transmission_range());
        lock(&self.0.machines).capacitors.insert(key, st);
        lock(&self.0.grid).upsert_device(GridDevice {
            kind: MachineKind::FortronCapacitor,
            dimension: dim,
            pos,
            frequency: freq,
            active,
            range,
            has_anti_spawn: false,
            has_block_access: false,
            has_block_alter: false,
        });
    }
}

// ---------------------------------------------------------------------------
// 3. Force Field Projector
// ---------------------------------------------------------------------------

pub struct ProjectorPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ProjectorPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let item_id = click.stack.map(|s| game::stack_id(&*host, s)).unwrap_or("");
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).projectors.get(&key).cloned().unwrap_or_default();
        if let Some(res) = handle_common_item_click(host, click, dim, pos, &mut st.frequency, MachineKind::Projector) {
            lock(&self.0.machines).projectors.insert(key, st);
            return Some(res);
        }
        if let Some(mode) = ProjectorMode::parse(item_id) {
            st.mode = mode;
            tell(host, click.player, format!("[MFFS] Projector mode set to {}", mode.as_str()));
        } else if let Some(m) = ModuleType::from_item_id(item_id) {
            st.modules.add(m, 1);
            tell(host, click.player, format!("[MFFS] Installed {:?} module (x{}).", m, st.modules.count(m)));
        } else if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            if !st.active {
                clear_projector_field(&self.0, host, dim, pos);
            }
            tell(host, click.player, format!("[MFFS] Projector: {}", if st.active { "ACTIVE" } else { "IDLE" }));
        }
        lock(&self.0.machines).projectors.insert(key, st);
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).projectors.get(&key).cloned().unwrap_or_default();
        if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            if !st.active {
                clear_projector_field(&self.0, host, dim, pos);
            }
            lock(&self.0.machines).projectors.insert(key, st.clone());
        }
        let (neg, pos_s) = st.effective_bounds();
        tell(
            host,
            click.player,
            format!(
                "[MFFS] Projector | {} | mode={} | freq=#{} | fortron={}/{} mB | bounds=-{:?}/+{:?} | speed={}/t",
                if st.active { "ACTIVE" } else { "IDLE" },
                st.mode.as_str(),
                st.frequency,
                st.fortron_stored,
                st.fortron_capacity(),
                neg,
                pos_s,
                st.projection_speed()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ProjectorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let key = (dim.clone(), pos);
        let mut st = {
            let mut ms = lock(&self.0.machines);
            ms.projectors
                .entry(key.clone())
                .or_insert_with(|| load_projector(&read_state(&event.entity)))
                .clone()
        };
        let tick = self.0.tick_counter.load(Ordering::Relaxed);
        if st.active && tick % 10 == 0 {
            project_field_step(&self.0, host, &dim, pos, &mut st);
        }
        write_state(&mut event.entity, save_projector(&st));
        let (_, pos_b) = st.effective_bounds();
        let (active, freq) = (st.active, st.frequency);
        lock(&self.0.machines).projectors.insert(key, st);
        lock(&self.0.grid).upsert_device(GridDevice {
            kind: MachineKind::Projector,
            dimension: dim,
            pos,
            frequency: freq,
            active,
            range: pos_b[0].max(pos_b[1]).max(pos_b[2]),
            has_anti_spawn: false,
            has_block_access: false,
            has_block_alter: false,
        });
    }
}

// ---------------------------------------------------------------------------
// 4. Biometric Identifier
// ---------------------------------------------------------------------------

pub struct BiometricIdentifierPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for BiometricIdentifierPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let stack = click.stack;
        let item_id = stack.map(|s| game::stack_id(&*host, s)).unwrap_or("");
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).biometrics.get(&key).cloned().unwrap_or_default();
        if let Some(res) = handle_common_item_click(host, click, dim, pos, &mut st.frequency, MachineKind::BiometricIdentifier) {
            lock(&self.0.machines).biometrics.insert(key.clone(), st.clone());
            lock(&self.0.grid).biometrics.insert(key, st);
            return Some(res);
        }
        if item_id == "mffs:id_card" {
            let target = stack
                .and_then(items::read_id_card_owner)
                .unwrap_or_else(|| (click.player, format!("{:x}", click.player)));
            if st.master_uuid.is_none() {
                st.master_uuid = Some(target.0);
                st.grant_all(target.0);
                tell(host, click.player, format!("[MFFS] Biometric master set to {}", target.1));
            } else {
                st.grant_all(target.0);
                tell(host, click.player, format!("[MFFS] Granted full permissions to {}", target.1));
            }
        } else if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            tell(host, click.player, format!("[MFFS] Biometric Identifier: {}", if st.active { "ACTIVE" } else { "IDLE" }));
        }
        lock(&self.0.machines).biometrics.insert(key.clone(), st.clone());
        lock(&self.0.grid).biometrics.insert(key, st);
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).biometrics.get(&key).cloned().unwrap_or_default();
        if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            lock(&self.0.machines).biometrics.insert(key.clone(), st.clone());
            lock(&self.0.grid).biometrics.insert(key, st.clone());
        }
        tell(
            host,
            click.player,
            format!(
                "[MFFS] Biometric Identifier | {} | freq=#{} | authorized_players={} | master={}",
                if st.active { "ACTIVE" } else { "IDLE" },
                st.frequency,
                st.rights.len(),
                if st.master_uuid.is_some() { "set" } else { "none" }
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for BiometricIdentifierPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let key = (dim.clone(), pos);
        let st = {
            let mut ms = lock(&self.0.machines);
            ms.biometrics
                .entry(key.clone())
                .or_insert_with(|| load_biometric(&read_state(&event.entity)))
                .clone()
        };
        write_state(&mut event.entity, save_biometric(&st));
        let mut grid = lock(&self.0.grid);
        grid.upsert_device(GridDevice {
            kind: MachineKind::BiometricIdentifier,
            dimension: dim,
            pos,
            frequency: st.frequency,
            active: st.active,
            range: 0,
            has_anti_spawn: false,
            has_block_access: false,
            has_block_alter: false,
        });
        grid.biometrics.insert(key, st);
    }
}

// ---------------------------------------------------------------------------
// 5. Interdiction Matrix
// ---------------------------------------------------------------------------

pub struct InterdictionMatrixPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for InterdictionMatrixPart {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let item_id = click.stack.map(|s| game::stack_id(&*host, s)).unwrap_or("");
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).interdictions.get(&key).cloned().unwrap_or_default();
        if let Some(res) = handle_common_item_click(host, click, dim, pos, &mut st.frequency, MachineKind::InterdictionMatrix) {
            lock(&self.0.machines).interdictions.insert(key.clone(), st.clone());
            lock(&self.0.grid).interdictions.insert(key, st);
            return Some(res);
        }
        if let Some(m) = ModuleType::from_item_id(item_id) {
            st.modules.add(m, 1);
            tell(host, click.player, format!("[MFFS] Installed {:?} module (x{}).", m, st.modules.count(m)));
        } else if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            tell(host, click.player, format!("[MFFS] Interdiction Matrix: {}", if st.active { "ACTIVE" } else { "IDLE" }));
        } else {
            st.confiscation_mode = st.confiscation_mode.next();
            tell(host, click.player, format!("[MFFS] Confiscation mode: {}", st.confiscation_mode.as_str()));
        }
        lock(&self.0.machines).interdictions.insert(key.clone(), st.clone());
        lock(&self.0.grid).interdictions.insert(key, st);
        Some(InteractionResult::SuccessServer)
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id();
        let pos = click.pos;
        let key = (dim.to_string(), pos);
        let sneaking = host.player(click.player).and_then(|p| p.entity().is_shift_key_down(&*host)) == Some(true);

        let mut st = lock(&self.0.machines).interdictions.get(&key).cloned().unwrap_or_default();
        if sneaking {
            st.active = !st.active;
            game::set_active_property(host, pos, st.active);
            lock(&self.0.machines).interdictions.insert(key.clone(), st.clone());
            lock(&self.0.grid).interdictions.insert(key, st.clone());
        }
        tell(
            host,
            click.player,
            format!(
                "[MFFS] Interdiction Matrix | {} | freq=#{} | action_range={} | warn_range={} | confiscation={}",
                if st.active { "ACTIVE" } else { "IDLE" },
                st.frequency,
                st.action_range(),
                st.warning_range(),
                st.confiscation_mode.as_str()
            ),
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for InterdictionMatrixPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let key = (dim.clone(), pos);
        let st = {
            let mut ms = lock(&self.0.machines);
            ms.interdictions
                .entry(key.clone())
                .or_insert_with(|| load_interdiction(&read_state(&event.entity)))
                .clone()
        };
        write_state(&mut event.entity, save_interdiction(&st));
        let mut grid = lock(&self.0.grid);
        grid.upsert_device(GridDevice {
            kind: MachineKind::InterdictionMatrix,
            dimension: dim,
            pos,
            frequency: st.frequency,
            active: st.active,
            range: st.action_range(),
            has_anti_spawn: st.modules.has(ModuleType::AntiSpawn),
            has_block_access: st.modules.has(ModuleType::BlockAccess),
            has_block_alter: st.modules.has(ModuleType::BlockAlter),
        });
        grid.interdictions.insert(key, st);
    }
}

// ---------------------------------------------------------------------------
// 6. Force Field Block (BlockPart only — fast zero-BE runtime!)
// ---------------------------------------------------------------------------

pub struct ForceFieldPart(pub Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for ForceFieldPart {
    fn entity_inside(&self, host: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        let dim = event.dimension;
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let shock = lock(&self.0.grid)
            .fields
            .get(&(dim.to_string(), pos))
            .map(|m| m.shock_damage)
            .unwrap_or(0.0);
        if shock > 0.0 && !host.is_client_side() {
            event.effects.run_after(
                InsideEffect::Extinguish,
                EntityWrite::Hurt {
                    source: None,
                    amount: shock,
                },
            );
        }
    }
}

/// Checks whether a player action at `pos` is permitted by active Interdiction + Biometric rules.
pub fn check_player_permission(
    state: &State,
    host: &dyn ServerHost,
    dim: &str,
    pos: Pos,
    uuid: u128,
    perm: FieldPermission,
) -> bool {
    let is_op = host
        .player(uuid)
        .and_then(|p| p.permission_level(host))
        .unwrap_or(0)
        >= 2;
    lock(&state.grid).check_permission(dim, pos, uuid, perm, is_op)
}
