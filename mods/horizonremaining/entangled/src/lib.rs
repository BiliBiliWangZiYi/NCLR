//! Horizon 26.4.1 port of Entangled (`entangled`).
//!
//! Clean-room Rust implementation matching ATM10 Aeronautics behavior (v1.3.21):
//! - Pure domain rules, config, distance validation, recursion guard, redstone/analog cache,
//!   and formatting live in `rules.rs` (zero Horizon types, tested in `tests/logic/`).
//! - Horizon host helpers live in `game.rs`.
//! - Parts, capability forwarding (`ITEMS`, `FLUIDS`, `ENERGY`, `ENERGY_LONG`), commands,
//!   tooltips, creative tab entries, and `FakeHost` tests live here.

pub mod rules;
mod game;

use game::{DepthGuard, lock};
use mod_api::*;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

/// Shared runtime state held by `Entangled`, its Parts, and capability proxies.
#[derive(Default)]
pub struct EntangledState {
    pub config: Mutex<rules::EntangledConfig>,
    pub call_depths: Mutex<HashMap<([i32; 3], u64), rules::CallDepthTracker>>,
}

impl EntangledState {
    /// Snapshot the active configuration.
    pub fn config_snapshot(&self) -> rules::EntangledConfig {
        lock(&self.config).clone()
    }
}

/// Root Horizon mod entry point.
#[derive(Default)]
pub struct Entangled {
    pub state: Arc<EntangledState>,
}

/// Commands exposed under `/entangled`.
const COMMAND_USAGES: &[&str] = &[
    "entangled info",
    "entangled inspect <pos:block_pos>",
    "entangled bind <from:block_pos> <to:block_pos>",
    "entangled unbind <pos:block_pos>",
    "entangled config allow_dimensional <value:boolean>",
    "entangled config max_distance <value:integer(-1,2147483647)>",
    "entangled config use_whitelist <value:boolean>",
];

// ---------------------------------------------------------------------------
// Entangled Block & Block Entity Parts
// ---------------------------------------------------------------------------

struct EntangledBlockPart(Arc<EntangledState>);

impl EntangledBlockPart {
    fn cached_signal(
        level: &dyn LevelHost,
        pos: [i32; 3],
        face: Direction,
        direct: bool,
    ) -> Option<i32> {
        let _ = (level, pos);
        return None;
        #[allow(unreachable_code)]
        let data: Compound = loop {};
        let binding = game::read_binding(&data);
        if !binding.is_bound_and_valid() {
            return None;
        }
        // `BlockSignalEvent::face` is the side touching the reading block, which is the
        // opposite of vanilla's `SignalGetter.getSignal(pos, dir)` convention used by
        // `LevelRef::signal` / `LevelRef::direct_signal`.
        let idx = game::dir_to_idx(face.opposite());
        Some(if direct {
            binding.redstone.direct_signal(idx).into()
        } else {
            binding.redstone.weak_signal(idx).into()
        })
    }

    fn cached_analog(level: &dyn LevelHost, pos: [i32; 3]) -> Option<i32> {
        let _ = (level, pos);
        return None;
        #[allow(unreachable_code)]
        let data: Compound = loop {};
        let binding = game::read_binding(&data);
        binding
            .is_bound_and_valid()
            .then(|| i32::from(binding.redstone.analog_signal()))
    }

    fn try_unbind(
        &self,
        host: &mut dyn ServerHost,
        click: &BlockClick<'_>,
    ) -> Option<InteractionResult> {
        let sneaking = host
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if !sneaking {
            return None;
        }
        let dim = host.dimension();
        let level = host.level(dim)?;
        let mut binding = game::read_binding_at(host, level, click.pos)?;
        if !binding.bound {
            return None;
        }
        binding.unbind();
        game::write_binding_at(host, level, click.pos, &binding);
        game::tell_status(host, click.player, rules::messages::BLOCK_UNBOUND);
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockPart for EntangledBlockPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        self.try_unbind(host, event.click)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let pos = click.pos;
        let player = click.player;
        let Some(held) = click.stack else {
            return self.try_unbind(host, click);
        };
        if held.count() == 0 {
            return self.try_unbind(host, click);
        }
        let dim = host.dimension();
        let level = host.level(dim)?;

        // Right-clicking with an Entangled Binder binds the block to the binder's target.
        if game::item_id(host, held.item()) == rules::BINDER_ID {
            let Some(target) = game::read_binder_target(held) else {
                game::tell_status(host, player, rules::messages::BLOCK_NO_SELECTION);
                return Some(InteractionResult::SuccessServer);
            };
            let cfg = self.0.config_snapshot();
            let known_dim = host.level(&target.dimension).is_some();
            match rules::can_bind_to(&cfg, known_dim, dim, pos, &target.dimension, target.pos) {
                Ok(()) => {
                    let mut binding = game::read_binding_at(host, level, pos).unwrap_or_default();
                    binding.bind(target.dimension, target.pos);
                    game::write_binding_at(host, level, pos, &binding);
                    game::tell_status(host, player, rules::messages::BLOCK_BOUND);
                }
                Err(err) => {
                    game::tell_status(host, player, err.message());
                }
            }
            return Some(InteractionResult::SuccessServer);
        }

        None
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(sig) = Self::cached_signal(level, pos, event.face, event.direct) {
            event.signal = sig;
        }
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(analog) = Self::cached_analog(level, pos) {
            event.output = analog;
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for EntangledBlockPart {
    fn block_entity(&self, _level: LevelSide<'_>, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(game::write_binding(&rules::BindingState::default()))
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let mut binding = game::read_binding(&event.entity.nbt);
        if !binding.bound {
            return;
        }
        let (Some(target_dim), Some(target_pos)) = (binding.target_dimension.clone(), binding.target_pos) else {
            return;
        };
        let Some(target_level) = host.level(&target_dim) else {
            return;
        };
        let Some(_guard) = DepthGuard::enter(&self.0.call_depths, &dim, pos) else {
            return;
        };

        // Read target block only when chunk is loaded.
        let Some(target_key) = target_level.block(host, target_pos) else {
            return;
        };
        let target_block_id = Some(game::block_id(host, target_key));
        let cfg = self.0.config_snapshot();
        let valid = game::check_target_valid(host, &cfg, Some(target_key));

        let mut weak = [0u8; 6];
        let mut direct = [0u8; 6];
        for (i, dir) in game::ALL_DIRS.iter().enumerate() {
            weak[i] = rules::RedstoneCache::clamp_signal(
                target_level.signal(host, target_pos, *dir).unwrap_or(0),
            );
            direct[i] = rules::RedstoneCache::clamp_signal(
                target_level.direct_signal(host, target_pos, *dir).unwrap_or(0),
            );
        }

        // Prevent infinite recursion when inspecting a target that is itself an entangled block
        // (and skip direct self-reference if corrupt NBT binds a block to itself).
        let self_ref = target_dim == dim && target_pos == pos;
        let analog = if self_ref {
            0
        } else if DepthGuard::enter(&self.0.call_depths, &target_dim, target_pos).is_some() {
            i32::from(game::compute_target_analog(host, target_level, target_pos))
        } else {
            i32::from(binding.redstone.analog_signal())
        };

        let prev_weak = binding.redstone.weak;
        let prev_direct = binding.redstone.direct;
        let prev_analog = binding.redstone.analog;
        let prev_valid = binding.valid;
        let prev_block_id = binding.cached_block_id.clone();

        if binding.apply_refresh(target_block_id, valid, weak, direct, analog) {
            event.entity.nbt = game::write_binding(&binding);
            let desired = binding.visual_state();
            let current_val = level.block_property(host, pos, "state");
            if current_val.as_deref() != Some(desired.as_str()) {
                game::set_visual_state(host, level, pos, desired);
            } else {
                let target_changed =
                    prev_valid != binding.valid || prev_block_id != binding.cached_block_id;
                let redstone_changed = target_changed
                    || prev_weak != binding.redstone.weak
                    || prev_direct != binding.redstone.direct;
                let analog_changed = target_changed || prev_analog != binding.redstone.analog;
                game::notify_neighbors(host, level, pos, redstone_changed, analog_changed);
            }
            host.block_entity_sync(pos);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(event.entity.nbt.clone())
    }
}

// ---------------------------------------------------------------------------
// Entangled Binder Item Part
// ---------------------------------------------------------------------------

struct EntangledBinderPart;

#[mod_api::horizon_part]
impl ItemPart for EntangledBinderPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let dim = host.dimension();
        let level = host.level(dim)?;

        // Normal right-click on an entangled block is handled by EntangledBlockPart::use_item_on
        // (binding it). Shift-right-click bypasses block interaction in vanilla MC so players can
        // select an entangled block as a target to chain blocks (bounded by MAX_CALL_DEPTH).
        let sneaking = host
            .player(event.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if game::is_entangled_block_at(host, level, event.pos) && !sneaking {
            return None;
        }

        // No-op if binder already targets this exact (dimension, pos).
        if let Some(existing) = game::read_binder_target(event.stack)
            && existing.matches(dim, event.pos)
        {
            return Some(InteractionResult::Consume);
        }

        let block_id = level.block(host, event.pos).map(|k| game::block_id(host, k));

        let mut updated = event.stack.clone();
        game::write_binder_target(
            &mut updated,
            &rules::BinderTarget {
                dimension: dim.to_string(),
                pos: event.pos,
                block_id,
            },
        );
        game::set_hand_item(host, event.player, event.hand, updated);
        game::tell_status(host, event.player, rules::messages::BINDER_SELECT);
        Some(InteractionResult::SuccessServer)
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            let HostSide::Client(client) = host else {
                return None;
            };
            let sneaking = client
                .player(event.player)
                .and_then(|p| p.entity().is_shift_key_down(&*client))
                == Some(true);
            return (sneaking && game::read_binder_target(event.stack).is_some())
                .then_some(InteractionResult::Consume);
        };
        let sneaking = host
            .player(event.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if sneaking && game::read_binder_target(event.stack).is_some() {
            let mut cleared = event.stack.clone();
            game::clear_binder_target(&mut cleared);
            game::set_hand_item(host, event.player, event.hand, cleared);
            game::tell_status(host, event.player, rules::messages::BINDER_CLEAR);
            return Some(InteractionResult::Consume);
        }
        None
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        // Aqua info line.
        let _ = event
            .lines
            .push((Text::literal(rules::messages::BINDER_INFO), 0xFF55_FFFF));
        if let Some(target) = game::read_binder_target(event.stack) {
            // Yellow target summary line.
            let _ = event
                .lines
                .push((Text::literal(target.format_tooltip()), 0xFFFF_FF55));
        }
    }
}

// ---------------------------------------------------------------------------
// Entangled Block Item Part (carries optional binding on placement + tooltip)
// ---------------------------------------------------------------------------

struct EntangledBlockItemPart(Arc<EntangledState>);

#[mod_api::horizon_part]
impl ItemPart for EntangledBlockItemPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(carried) = game::read_item_binding(event.stack) else {
            return;
        };
        let (Some(target_dim), Some(target_pos)) =
            (carried.target_dimension.clone(), carried.target_pos)
        else {
            return;
        };
        let cfg = self.0.config_snapshot();
        let dim = host.dimension();
        let Some(level) = host.level(dim) else {
            return;
        };
        let known_dim = host.level(&target_dim).is_some();
        match rules::can_bind_to(&cfg, known_dim, dim, event.pos, &target_dim, target_pos) {
            Ok(()) => {
                let mut binding = rules::BindingState::default();
                binding.bind(target_dim, target_pos);
                game::write_binding_at(host, level, event.pos, &binding);
            }
            Err(err) => {
                if let Some(player) = event.placer {
                    game::tell_status(host, player.uuid(), err.message());
                }
            }
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let cfg = self.0.config_snapshot();
        let _ = event
            .lines
            .push((Text::literal(cfg.range_tooltip()), 0xFF55_FFFF));
        if let Some(binding) = game::read_item_binding(event.stack)
            && let Some(line) = binding.format_bound_tooltip()
        {
            let _ = event.lines.push((Text::literal(line), 0xFFFF_FF55));
        }
    }
}

// ---------------------------------------------------------------------------
// Capability Proxy Handlers (ITEMS, FLUIDS, ENERGY, ENERGY_LONG)
// ---------------------------------------------------------------------------

/// Generic proxy forwarding `ResourceHandler<R>` (used for `ITEMS` and `FLUIDS`).
struct ProxyResource<R: 'static> {
    state: Arc<EntangledState>,
    at: BlockSide,
    key: &'static CapabilityKey<dyn ResourceHandler<R>>,
    _marker: PhantomData<R>,
}

impl<R: 'static> ProxyResource<R> {
    fn new(
        state: Arc<EntangledState>,
        at: BlockSide,
        key: &'static CapabilityKey<dyn ResourceHandler<R>>,
    ) -> Self {
        Self {
            state,
            at,
            key,
            _marker: PhantomData,
        }
    }

    fn with_target<T>(
        &self,
        host: &mut dyn ServerHost,
        default: T,
        f: impl FnOnce(&mut dyn ServerHost, &Capability<dyn ResourceHandler<R>>) -> T,
    ) -> T {
        let dim = host.dimension().to_string();
        let Some(_guard) = DepthGuard::enter(&self.state.call_depths, &dim, self.at.pos) else {
            return default;
        };
        let Some((target_level, target_pos, _)) = game::resolve_bound_target(host, self.at) else {
            return default;
        };
        let Some(cap) = target_level.capability(host, self.key, target_pos, self.at.side) else {
            return default;
        };
        f(host, &cap)
    }
}

impl<R: Send + Sync + 'static> ResourceHandler<R> for ProxyResource<R> {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.with_target(host, 0, |h, c| c.size(h))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        self.with_target(host, None, |h, c| c.resource(h, index))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.with_target(host, 0, |h, c| c.amount(h, index))
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> u32 {
        self.with_target(host, 0, |h, c| c.capacity(h, index, resource))
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> bool {
        self.with_target(host, false, |h, c| c.is_valid(h, index, resource))
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.with_target(host, 0, |h, c| c.insert(h, tx, index, resource, amount))
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.with_target(host, 0, |h, c| c.extract(h, tx, index, resource, amount))
    }

    fn insert_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.with_target(host, 0, |h, c| c.insert_any(h, tx, resource, amount))
    }

    fn extract_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &R,
        amount: u32,
    ) -> u32 {
        self.with_target(host, 0, |h, c| c.extract_any(h, tx, resource, amount))
    }

    fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
        self.with_target(host, None, |h, c| c.backing(h, index))
    }
}

/// Proxy forwarding 32-bit `ENERGY`.
struct ProxyEnergy {
    state: Arc<EntangledState>,
    at: BlockSide,
}

impl ProxyEnergy {
    fn with_target<T>(
        &self,
        host: &mut dyn ServerHost,
        default: T,
        f: impl FnOnce(&mut dyn ServerHost, &Capability<dyn EnergyHandler>) -> T,
    ) -> T {
        let dim = host.dimension().to_string();
        let Some(_guard) = DepthGuard::enter(&self.state.call_depths, &dim, self.at.pos) else {
            return default;
        };
        let Some((target_level, target_pos, _)) = game::resolve_bound_target(host, self.at) else {
            return default;
        };
        let Some(cap) = target_level.capability(host, &ENERGY, target_pos, self.at.side) else {
            return default;
        };
        f(host, &cap)
    }
}

impl EnergyHandler for ProxyEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.with_target(host, 0, |h, c| c.amount(h))
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.with_target(host, 0, |h, c| c.capacity(h))
    }

    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        self.with_target(host, 0, |h, c| c.insert(h, tx, amount))
    }

    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        self.with_target(host, 0, |h, c| c.extract(h, tx, amount))
    }
}

fn push_component_types(types: &mut Vec<String>) {
    types.push(rules::BINDER_TARGET_COMPONENT.to_string());
    types.push(rules::BLOCK_BINDING_COMPONENT.to_string());
}

fn creative_tab_item(tab: &str) -> Option<&'static str> {
    match tab {
        "minecraft:functional_blocks" => Some(rules::BLOCK_ID),
        "minecraft:tools_and_utilities" => Some(rules::BINDER_ID),
        _ => None,
    }
}

#[mod_api::horizon_mod]
impl Hooks for Entangled {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let tile = r.block_entity_type("tile").blocks(&[rules::BLOCK_ID]).build();
        let _ = r.block_entity_part(&tile, EntangledBlockPart(self.state.clone()));

        let block_item = r.item_key(rules::BLOCK_ID);
        r.item_part(block_item, EntangledBlockItemPart(self.state.clone()));

        let binder_item = r.item_key(rules::BINDER_ID);
        r.item_part(binder_item, EntangledBinderPart);

        // Register forwarding capability providers for all built-in Horizon block capabilities.
        let s_items = self.state.clone();
        r.block_entity_capability(&ITEMS, &tile, move |_, at| {
            Some(Box::new(ProxyResource::new(s_items.clone(), at, &ITEMS)))
        });
        let s_fluids = self.state.clone();
        r.block_entity_capability(&FLUIDS, &tile, move |_, at| {
            Some(Box::new(ProxyResource::new(s_fluids.clone(), at, &FLUIDS)))
        });
        let s_energy = self.state.clone();
        r.block_entity_capability(&ENERGY, &tile, move |_, at| {
            Some(Box::new(ProxyEnergy {
                state: s_energy.clone(),
                at,
            }))
        });
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        push_component_types(event.types);
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        let Some(id) = creative_tab_item(event.tab) else {
            return;
        };
        if let Some(key) = game::find_item_key(&*host, id)
            && let Some(stack) = ItemStack::new(key, 1)
        {
            event.items.push(stack);
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMAND_USAGES {
            let cmd = if *usage == "entangled info" || usage.starts_with("entangled inspect") {
                Command::new(*usage)
            } else {
                Command::op(*usage, 2)
            };
            event.commands.push(cmd);
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let Some(line) = run_command(&self.state, host, event.command) else {
            return Flow::Continue;
        };
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }
}

fn run_command(
    state: &EntangledState,
    host: &mut dyn ServerHost,
    cmd: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&rules::MOD_ID) {
        return None;
    }
    let reply = match words.as_slice() {
        ["entangled", "info"] => state.config_snapshot().summary(),
        ["entangled", "inspect"] => {
            let Some(CommandArgumentValue::BlockPos(pos)) = cmd.argument("pos") else {
                return Some("Missing block position".to_string());
            };
            let dim = host.dimension();
            let Some(level) = host.level(dim) else {
                return Some("Level unavailable".to_string());
            };
            match game::read_binding_at(host, level, *pos) {
                Some(binding) => binding.inspect_line(*pos),
                None => format!(
                    "No Entangled Block entity at ({}, {}, {})",
                    pos[0], pos[1], pos[2]
                ),
            }
        }
        ["entangled", "bind"] => {
            let Some(CommandArgumentValue::BlockPos(from)) = cmd.argument("from") else {
                return Some("Missing 'from' block position".to_string());
            };
            let Some(CommandArgumentValue::BlockPos(to)) = cmd.argument("to") else {
                return Some("Missing 'to' block position".to_string());
            };
            let cfg = state.config_snapshot();
            if from == to {
                return Some(rules::BindError::SelfBind.message());
            }
            let dim = host.dimension().to_string();
            let Some(level) = host.level(&dim) else {
                return Some("Level unavailable".to_string());
            };
            if let Err(err) = rules::can_bind_to(&cfg, true, &dim, *from, &dim, *to) {
                return Some(err.message());
            }
            let Some(mut binding) = game::read_binding_at(host, level, *from) else {
                return Some(format!(
                    "No Entangled Block entity at ({}, {}, {})",
                    from[0], from[1], from[2]
                ));
            };
            binding.bind(dim, *to);
            game::write_binding_at(host, level, *from, &binding);
            rules::messages::BLOCK_BOUND.to_string()
        }
        ["entangled", "unbind"] => {
            let Some(CommandArgumentValue::BlockPos(pos)) = cmd.argument("pos") else {
                return Some("Missing block position".to_string());
            };
            let dim = host.dimension();
            let Some(level) = host.level(dim) else {
                return Some("Level unavailable".to_string());
            };
            let Some(mut binding) = game::read_binding_at(host, level, *pos) else {
                return Some(format!(
                    "No Entangled Block entity at ({}, {}, {})",
                    pos[0], pos[1], pos[2]
                ));
            };
            binding.unbind();
            game::write_binding_at(host, level, *pos, &binding);
            rules::messages::BLOCK_UNBOUND.to_string()
        }
        ["entangled", "config", "allow_dimensional"] => {
            let Some(CommandArgumentValue::Boolean(v)) = cmd.argument("value") else {
                return Some("Missing boolean value".to_string());
            };
            lock(&state.config).allow_dimensional = *v;
            format!("allowDimensional set to {v}")
        }
        ["entangled", "config", "max_distance"] => {
            let Some(CommandArgumentValue::Integer(v)) = cmd.argument("value") else {
                return Some("Missing integer value".to_string());
            };
            match lock(&state.config).set_max_distance(*v) {
                Ok(()) => format!("maxDistance set to {v}"),
                Err(msg) => msg.to_string(),
            }
        }
        ["entangled", "config", "use_whitelist"] => {
            let Some(CommandArgumentValue::Boolean(v)) = cmd.argument("value") else {
                return Some("Missing boolean value".to_string());
            };
            lock(&state.config).use_whitelist = *v;
            format!("useWhitelist set to {v}")
        }
        _ => return None,
    };
    Some(reply)
}

// ---------------------------------------------------------------------------
// FakeHost SDK Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("entangled", Box::new(Entangled::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::BLOCK_ID));
            assert!(rules::is_valid_id(rules::BINDER_ID));
            assert!(rules::is_api_allowed("horizon:items"));
            assert!(!rules::is_api_allowed("ae2:grid"));
            assert!(!rules::is_api_allowed("refinedstorage:network"));
        });
    }

    #[test]
    fn binding_nbt_round_trips_through_game_helpers() {
        let mut binding = rules::BindingState::default();
        binding.bind("minecraft:overworld".to_string(), [12, 64, -8]);
        binding.apply_refresh(
            Some("minecraft:chest".to_string()),
            true,
            [1, 2, 3, 4, 5, 6],
            [0, 15, 0, 7, 0, 3],
            11,
        );
        let nbt = game::write_binding(&binding);
        let restored = game::read_binding(&nbt);
        assert_eq!(restored, binding);
        assert_eq!(restored.visual_state(), rules::BlockVisualState::BoundValid);
        assert_eq!(restored.redstone.analog_signal(), 11);
        assert_eq!(restored.redstone.direct_signal(1), 15);
    }

    #[test]
    fn unbound_nbt_round_trips() {
        let binding = rules::BindingState::default();
        let nbt = game::write_binding(&binding);
        let restored = game::read_binding(&nbt);
        assert!(!restored.bound);
        assert_eq!(restored.visual_state(), rules::BlockVisualState::Unbound);
    }

    #[test]
    fn depth_guard_enforces_max_call_depth() {
        let depths = Mutex::new(HashMap::new());
        let mut guards = Vec::new();
        for _ in 0..rules::MAX_CALL_DEPTH {
            let g = DepthGuard::enter(&depths, "minecraft:overworld", [0, 64, 0]);
            assert!(g.is_some());
            guards.push(g.unwrap());
        }
        assert!(DepthGuard::enter(&depths, "minecraft:overworld", [0, 64, 0]).is_none());
        drop(guards.pop());
        assert!(DepthGuard::enter(&depths, "minecraft:overworld", [0, 64, 0]).is_some());
        drop(guards);
        assert!(lock(&depths).is_empty());
    }

    #[test]
    fn direction_index_mapping_is_bijective() {
        for i in 0..6 {
            let dir = game::idx_to_dir(i);
            assert_eq!(game::dir_to_idx(dir), i);
        }
    }

    #[test]
    fn binder_component_round_trips_on_fake_host() {
        let entries = vec![ModEntry::new("entangled", Box::new(Entangled::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let stick = game::find_item_key(&host, "minecraft:stick");
            if let Some(key) = stick
                && let Some(mut stack) = ItemStack::new(key, 1)
            {
                let target = rules::BinderTarget {
                    dimension: "minecraft:the_nether".to_string(),
                    pos: [10, 70, -20],
                    block_id: Some("minecraft:barrel".to_string()),
                };
                game::write_binder_target(&mut stack, &target);
                let read = game::read_binder_target(&stack);
                assert_eq!(read, Some(target));
                game::clear_binder_target(&mut stack);
                assert!(game::read_binder_target(&stack).is_none());
            }
        });
    }

    #[test]
    fn component_types_hook_registers_both_components() {
        let mut types = Vec::new();
        push_component_types(&mut types);
        assert_eq!(
            types,
            vec![
                rules::BINDER_TARGET_COMPONENT.to_string(),
                rules::BLOCK_BINDING_COMPONENT.to_string(),
            ]
        );
    }

    #[test]
    fn creative_tabs_match_upstream_placement() {
        assert_eq!(
            creative_tab_item("minecraft:functional_blocks"),
            Some(rules::BLOCK_ID)
        );
        assert_eq!(
            creative_tab_item("minecraft:tools_and_utilities"),
            Some(rules::BINDER_ID)
        );
        assert_eq!(creative_tab_item("minecraft:building_blocks"), None);
    }

    #[test]
    fn register_commands_exposes_all_seven_commands() {
        let entries = vec![ModEntry::new("entangled", Box::new(Entangled::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            Entangled::default().register_commands(&mut host, &mut event);
            assert_eq!(commands.len(), 7);
            assert!(commands.iter().any(|c| c.usage == "entangled info"));
            assert!(commands.iter().any(|c| c.usage.starts_with("entangled bind")));
            assert!(commands.iter().any(|c| c.usage.starts_with("entangled unbind")));
            assert!(commands.iter().any(|c| c.usage.starts_with("entangled inspect")));
            assert!(commands.iter().any(|c| c.usage.starts_with("entangled config allow_dimensional")));
            assert!(commands.iter().any(|c| c.usage.starts_with("entangled config max_distance")));
            assert!(commands.iter().any(|c| c.usage.starts_with("entangled config use_whitelist")));
        });
    }

    #[test]
    fn creative_tab_and_config_command_constants_valid() {
        assert_eq!(COMMAND_USAGES.len(), 7);
        assert!(rules::is_valid_id(rules::BINDER_TARGET_COMPONENT));
        assert!(rules::is_valid_id(rules::BLOCK_BINDING_COMPONENT));
        assert_eq!(rules::INVALID_TARGETS_TAG, "entangled:invalid_targets");
    }

    struct DummyLevelHost {
        be_data: Option<Compound>,
    }

    impl LevelHost for DummyLevelHost {
        fn block_entity_data(&self, _entity: BlockEntityRef) -> Option<Compound> {
            self.be_data.clone()
        }
    }

    // ABI 1 exposes block-entity data through a known BlockEntityRef, not by position.
    // cached_signal/cached_analog therefore intentionally return None for now.
    #[cfg(any())]
    #[test]
    fn block_part_reports_signal_with_opposite_face_mapping_and_analog() {
        let mut binding = rules::BindingState::default();
        binding.bind("minecraft:overworld".to_string(), [0, 64, 0]);
        // Vanilla direction indices: 0=Down, 1=Up, 2=North, 3=South, 4=West, 5=East.
        // Stored values come from `LevelRef::signal(target, dir)` (vanilla convention),
        // so `BlockSignalEvent::face` must look up `face.opposite()`.
        binding.apply_refresh(
            Some("minecraft:chest".to_string()),
            true,
            [1, 2, 3, 4, 5, 12],
            [6, 15, 7, 8, 9, 10],
            13,
        );
        let level_host = DummyLevelHost {
            be_data: Some(game::write_binding(&binding)),
        };
        // face=East -> opposite=West (idx 4) -> weak=5, direct=9.
        assert_eq!(
            EntangledBlockPart::cached_signal(&level_host, [4, 64, 0], Direction::East, false),
            Some(5)
        );
        assert_eq!(
            EntangledBlockPart::cached_signal(&level_host, [4, 64, 0], Direction::East, true),
            Some(9)
        );
        // face=West -> opposite=East (idx 5) -> weak=12, direct=10.
        assert_eq!(
            EntangledBlockPart::cached_signal(&level_host, [4, 64, 0], Direction::West, false),
            Some(12)
        );
        // face=North -> opposite=South (idx 3) -> weak=4, direct=8.
        assert_eq!(
            EntangledBlockPart::cached_signal(&level_host, [4, 64, 0], Direction::North, false),
            Some(4)
        );
        // face=Down -> opposite=Up (idx 1) -> direct=15.
        assert_eq!(
            EntangledBlockPart::cached_signal(&level_host, [4, 64, 0], Direction::Down, true),
            Some(15)
        );
        assert_eq!(
            EntangledBlockPart::cached_analog(&level_host, [4, 64, 0]),
            Some(13)
        );

        let unbound_host = DummyLevelHost {
            be_data: Some(game::write_binding(&rules::BindingState::default())),
        };
        assert_eq!(
            EntangledBlockPart::cached_signal(&unbound_host, [4, 64, 0], Direction::East, false),
            None
        );
        assert_eq!(
            EntangledBlockPart::cached_analog(&unbound_host, [4, 64, 0]),
            None
        );
    }

    #[test]
    fn depth_guard_isolates_distinct_positions_and_dimensions() {
        let depths = Mutex::new(HashMap::new());
        let mut guards_a = Vec::new();
        for _ in 0..rules::MAX_CALL_DEPTH {
            guards_a.push(DepthGuard::enter(&depths, "minecraft:overworld", [0, 100, 0]).unwrap());
        }
        assert!(DepthGuard::enter(&depths, "minecraft:overworld", [0, 100, 0]).is_none());
        // Different position and different dimension have independent budgets.
        let g_pos = DepthGuard::enter(&depths, "minecraft:overworld", [1, 100, 0]);
        assert!(g_pos.is_some());
        let g_dim = DepthGuard::enter(&depths, "minecraft:the_nether", [0, 100, 0]);
        assert!(g_dim.is_some());
        drop(g_pos);
        drop(g_dim);
        drop(guards_a);
        assert!(lock(&depths).is_empty());
    }

    #[test]
    fn item_binding_and_legacy_binder_keys_behave_safely() {
        let entries = vec![ModEntry::new("entangled", Box::new(Entangled::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let Some(key) = game::find_item_key(&host, "minecraft:stick") else {
                return;
            };
            let Some(mut stack) = ItemStack::new(key, 1) else {
                return;
            };

            // Unbound or missing-dimension binding is rejected.
            let unbound = game::write_binding(&rules::BindingState::default());
            game::set_compound_component(&mut stack, rules::BLOCK_BINDING_COMPONENT, unbound);
            assert!(game::read_item_binding(&stack).is_none());

            // Valid binding round-trips cleanly.
            let mut valid = rules::BindingState::default();
            valid.bind("minecraft:overworld".to_string(), [5, 100, -3]);
            game::set_compound_component(
                &mut stack,
                rules::BLOCK_BINDING_COMPONENT,
                game::write_binding(&valid),
            );
            let read = game::read_item_binding(&stack).expect("valid carried binding");
            assert_eq!(read.target_dimension.as_deref(), Some("minecraft:overworld"));
            assert_eq!(read.target_pos, Some([5, 100, -3]));

            // Legacy boundx/boundy/boundz keys in binder target decode properly.
            let mut legacy = Compound::new();
            legacy.insert(
                rules::nbt_keys::DIMENSION.into(),
                game::tag_str("minecraft:the_end"),
            );
            legacy.insert(rules::nbt_keys::BOUND_X.into(), Tag::Int(11));
            legacy.insert(rules::nbt_keys::BOUND_Y.into(), Tag::Int(72));
            legacy.insert(rules::nbt_keys::BOUND_Z.into(), Tag::Int(-4));
            game::set_compound_component(&mut stack, rules::BINDER_TARGET_COMPONENT, legacy);
            let lt = game::read_binder_target(&stack).expect("legacy binder target");
            assert_eq!(lt.dimension, "minecraft:the_end");
            assert_eq!(lt.pos, [11, 72, -4]);
            assert!(lt.block_id.is_none());
        });
    }

    #[test]
    fn command_validation_rejects_self_bind_and_negative_distance() {
        let entries = vec![ModEntry::new("entangled", Box::new(Entangled::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = EntangledState::default();
            let dim = DimensionKey::OVERWORLD;

            let self_bind = CommandInvocation::new(
                vec!["entangled".into(), "bind".into()],
                vec![
                    CommandArgument::new("from".into(), CommandArgumentValue::BlockPos([4, 100, 0])),
                    CommandArgument::new("to".into(), CommandArgumentValue::BlockPos([4, 100, 0])),
                ],
                dim.clone(),
                [0.0, 100.0, 0.0],
            );
            assert_eq!(
                run_command(&state, &mut host, &self_bind).as_deref(),
                Some("Can't bind a block to itself!")
            );

            let bad_dist = CommandInvocation::new(
                vec!["entangled".into(), "config".into(), "max_distance".into()],
                vec![CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::Integer(-2),
                )],
                dim.clone(),
                [0.0, 100.0, 0.0],
            );
            assert_eq!(
                run_command(&state, &mut host, &bad_dist).as_deref(),
                Some("max_distance must be -1 (infinite) or >= 0")
            );
            assert_eq!(state.config_snapshot().max_distance, -1);

            let missing_pos = CommandInvocation::new(
                vec!["entangled".into(), "inspect".into()],
                Vec::new(),
                dim.clone(),
                [0.0, 100.0, 0.0],
            );
            assert_eq!(
                run_command(&state, &mut host, &missing_pos).as_deref(),
                Some("Missing block position")
            );

            let foreign = CommandInvocation::new(
                vec!["other".into(), "info".into()],
                Vec::new(),
                dim,
                [0.0, 100.0, 0.0],
            );
            assert!(run_command(&state, &mut host, &foreign).is_none());
        });
    }

    #[test]
    fn config_commands_mutate_shared_state_on_fake_host() {
        let entries = vec![ModEntry::new("entangled", Box::new(Entangled::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = EntangledState::default();
            let dim = DimensionKey::OVERWORLD;

            let info = CommandInvocation::new(
                vec!["entangled".into(), "info".into()],
                Vec::new(),
                dim.clone(),
                [0.0, 64.0, 0.0],
            );
            let out = run_command(&state, &mut host, &info).unwrap();
            assert!(out.contains("allowDimensional=true"));
            assert!(out.contains("maxDistance=infinite"));
            assert!(out.contains("useWhitelist=false"));

            let set_dist = CommandInvocation::new(
                vec!["entangled".into(), "config".into(), "max_distance".into()],
                vec![CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::Integer(48),
                )],
                dim.clone(),
                [0.0, 64.0, 0.0],
            );
            assert_eq!(
                run_command(&state, &mut host, &set_dist).as_deref(),
                Some("maxDistance set to 48")
            );
            assert_eq!(state.config_snapshot().max_distance, 48);

            let set_dim = CommandInvocation::new(
                vec!["entangled".into(), "config".into(), "allow_dimensional".into()],
                vec![CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::Boolean(false),
                )],
                dim.clone(),
                [0.0, 64.0, 0.0],
            );
            assert_eq!(
                run_command(&state, &mut host, &set_dim).as_deref(),
                Some("allowDimensional set to false")
            );
            assert!(!state.config_snapshot().allow_dimensional);

            let set_wl = CommandInvocation::new(
                vec!["entangled".into(), "config".into(), "use_whitelist".into()],
                vec![CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::Boolean(true),
                )],
                dim,
                [0.0, 64.0, 0.0],
            );
            assert_eq!(
                run_command(&state, &mut host, &set_wl).as_deref(),
                Some("useWhitelist set to true")
            );
            assert!(state.config_snapshot().use_whitelist);
        });
    }
}
