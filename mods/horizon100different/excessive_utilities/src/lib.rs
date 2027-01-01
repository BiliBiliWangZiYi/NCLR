//! Horizon port of Excessive Utilities (`excessive_utilities`).
//!
//! Pure domain rules, formulas, and state machines live in `rules.rs` (zero Horizon types,
//! unit-tested in `tests/logic`). Horizon host glue, Parts, Hooks, and commands live here.
//!
//! Asset policy: `CLEAN_ROOM_ORIGINAL`. 100% standalone with zero `[[jar]]` dependencies;
//! all textures, models, blockstates, item definitions, and lang entries are original
//! clean-room assets synthesized procedurally.

pub mod rules;
mod game;

use game::lock;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Shared runtime state for all Excessive Utilities hooks and parts.
#[derive(Default)]
pub struct State {
    grid: Mutex<rules::GridNetwork>,
    rainbow: Mutex<rules::RainbowNetwork>,
    suppressors: Mutex<rules::SuppressorRegistry>,
    clocks: Mutex<HashMap<(String, [i32; 3]), rules::RedstoneClock>>,
    block_owners: Mutex<HashMap<(String, [i32; 3]), u128>>,
    manual_cranks: Mutex<HashMap<(String, [i32; 3]), u64>>,
    unstable_timers: Mutex<HashMap<(u128, i32), rules::UnstableCountdown>>,
    ring_charges: Mutex<HashMap<(u128, String), rules::RingCharge>>,
    souls: Mutex<rules::SoulRegistry>,
    cursed: Mutex<HashSet<u128>>,
    red_coal_burns: Mutex<HashMap<(String, [i32; 3]), u32>>,
    pending_steps: Mutex<Vec<(String, i32, BlockState, [i32; 3])>>,
    ticks: AtomicU64,
}

impl State {
    fn now_tick(&self) -> u64 {
        self.ticks.load(Ordering::Relaxed)
    }

    fn owner_of(&self, dim: &str, pos: [i32; 3]) -> u128 {
        lock(&self.block_owners)
            .get(&(dim.to_string(), pos))
            .copied()
            .unwrap_or(0)
    }

    fn set_owner(&self, dim: &str, pos: [i32; 3], owner: u128) {
        lock(&self.block_owners).insert((dim.to_string(), pos), owner);
    }

    fn cleanup_block(&self, dim: &str, pos: [i32; 3]) {
        let key = (dim.to_string(), pos);
        lock(&self.block_owners).remove(&key);
        lock(&self.clocks).remove(&key);
        lock(&self.manual_cranks).remove(&key);
        lock(&self.red_coal_burns).remove(&key);
        lock(&self.grid).remove_source(dim, pos);
        lock(&self.rainbow).remove_generator(dim, pos);
        lock(&self.suppressors).remove(dim, pos);
    }

    fn format_grid_status(&self, player: u128) -> String {
        let net = lock(&self.grid);
        let snap = net.snapshot_for(player);
        let sources = net.source_count_for(player);
        let members = net.group_members(player).len();
        let status = if snap.is_overloaded() {
            "OVERLOADED"
        } else {
            "OK"
        };
        format!(
            "[Excessive Utilities] GP: {:.1}/{:.1} ({:.0}% eff, {}) | Mills: {} | Group size: {}",
            snap.usage,
            snap.capacity,
            snap.efficiency() * 100.0,
            status,
            sources,
            members
        )
    }

    fn sample_mill_env(
        &self,
        host: &dyn Host,
        level: LevelRef,
        dim: &str,
        pos: [i32; 3],
    ) -> rules::MillEnv {
        let [x, y, z] = pos;
        let cardinals = [
            [x + 1, y, z],
            [x - 1, y, z],
            [x, y, z + 1],
            [x, y, z - 1],
        ];
        let mut adj_lava = 0u8;
        let mut adj_water = 0u8;
        for p in cardinals {
            match game::block_at_id(host, level, p) {
                "minecraft:lava" => adj_lava += 1,
                "minecraft:water" => adj_water += 1,
                _ => {}
            }
        }
        let below = game::block_at_id(host, level, [x, y - 1, z]);
        let above = game::block_at_id(host, level, [x, y + 1, z]);
        let crank_until = lock(&self.manual_cranks)
            .get(&(dim.to_string(), pos))
            .copied()
            .unwrap_or(0);
        rules::MillEnv {
            game_time: level.game_time(host).unwrap_or(0),
            day_time: level.day_time(host).unwrap_or(0),
            can_see_sky: level.can_see_sky(host, [x, y + 1, z]).unwrap_or(false),
            is_raining: level.is_raining(host).unwrap_or(false),
            is_thundering: level.is_thundering(host).unwrap_or(false),
            north_empty: game::is_air(host, level, [x, y, z - 1]),
            south_empty: game::is_air(host, level, [x, y, z + 1]),
            adjacent_lava_sides: adj_lava,
            fire_below: matches!(below, "minecraft:fire" | "minecraft:soul_fire"),
            adjacent_water_sides: adj_water,
            dragon_egg_above: above == "minecraft:dragon_egg",
            manual_crank_active: self.now_tick() < crank_until,
        }
    }
}

fn level_dim_id(dim: LevelDimension) -> String {
    match dim {
        LevelDimension::Overworld => "minecraft:overworld".to_string(),
        LevelDimension::Nether => "minecraft:the_nether".to_string(),
        LevelDimension::End => "minecraft:the_end".to_string(),
        LevelDimension::Custom(key) => key.to_string(),
    }
}

fn read_owner_from_be(tag: &Compound) -> Option<u128> {
    let hi = match tag.get(&"OwnerHi".into()) {
        Some(Tag::Long(v)) => *v as u64,
        _ => return None,
    };
    let lo = match tag.get(&"OwnerLo".into()) {
        Some(Tag::Long(v)) => *v as u64,
        _ => return None,
    };
    Some((u128::from(hi) << 64) | u128::from(lo))
}

fn write_owner_to_be(tag: &mut Compound, owner: u128) {
    tag.insert("OwnerHi".into(), Tag::Long((owner >> 64) as i64));
    tag.insert("OwnerLo".into(), Tag::Long(owner as i64));
}

// =========================================================================
// Block Entity Parts
// (Remember: NEVER attach the same struct via both block_part & block_entity_part.)
// =========================================================================

struct MillPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for MillPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let dim = host.dimension().to_string();
        let id = game::state_block_name(&*host, event.state);
        let Some(kind) = rules::MillKind::from_block_id(&id) else {
            return None;
        };
        if self.0.owner_of(&dim, pos) == 0 {
            self.0.set_owner(&dim, pos, player);
        }
        if kind == rules::MillKind::Manual {
            let until = self
                .0
                .now_tick()
                .saturating_add(rules::MANUAL_MILL_CRANK_TICKS);
            lock(&self.0.manual_cranks).insert((dim.clone(), pos), until);
            lock(&self.0.grid).set_source(
                &dim,
                pos,
                self.0.owner_of(&dim, pos),
                rules::MANUAL_MILL_GP,
            );
            game::tell(
                host,
                player,
                format!(
                    "[Manual Mill] Cranking for {:.1} GP ({:.1}s).",
                    rules::MANUAL_MILL_GP,
                    rules::MANUAL_MILL_CRANK_TICKS as f32 / 20.0
                ),
            );
            return Some(InteractionResult::Success);
        }
        let level = host.level(&dim);
        let gp = level
            .map(|l| {
                let env = self.0.sample_mill_env(&*host, l, &dim, pos);
                kind.compute_gp(&env)
            })
            .unwrap_or(0.0);
        game::tell(
            host,
            player,
            format!(
                "[{}] Generating {:.2} GP. {}",
                kind.display_name(),
                gp,
                self.0.format_grid_status(player)
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for MillPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        tag.insert("Kind".into(), Tag::String(event.block.into()));
        Some(tag)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = rules::MillKind::from_block_id(event.block).is_some();
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let id = game::block_at_id(&*host, level, pos);
        let Some(kind) = rules::MillKind::from_block_id(id) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let mut owner = self.0.owner_of(&dim, pos);
        if owner == 0 {
            if let Some(saved) = read_owner_from_be(&event.entity.nbt) {
                owner = saved;
                self.0.set_owner(&dim, pos, owner);
            }
        }
        if read_owner_from_be(&event.entity.nbt).is_none() && owner != 0 {
            write_owner_to_be(&mut event.entity.nbt, owner);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
        let env = self.0.sample_mill_env(&*host, level, &dim, pos);
        let gp = kind.compute_gp(&env);
        lock(&self.0.grid).set_source(&dim, pos, owner, gp);
    }
}

struct GeneratorPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for GeneratorPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let dim = host.dimension().to_string();
        let id = game::state_block_name(&*host, event.state);
        let Some(kind) = rules::GeneratorType::from_block_id(&id) else {
            return None;
        };
        if self.0.owner_of(&dim, pos) == 0 {
            self.0.set_owner(&dim, pos, player);
        }
        let owner = self.0.owner_of(&dim, pos);
        let active_count = lock(&self.0.rainbow).active_non_rainbow_types(owner).len();
        let msg = if kind == rules::GeneratorType::Rainbow {
            let out = lock(&self.0.rainbow).rainbow_output_fe_per_tick(owner);
            format!(
                "[Rainbow Generator] Active types: {}/16 | Output: {} FE/t",
                active_count, out
            )
        } else {
            format!(
                "[{:?} Generator] Base output: {} FE/t | Rainbow network: {}/16 active",
                kind,
                kind.base_fe_per_tick(),
                active_count
            )
        };
        game::tell(host, player, msg);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for GeneratorPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        tag.insert("Kind".into(), Tag::String(event.block.into()));
        tag.insert("Active".into(), Tag::Byte(0));
        Some(tag)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = rules::GeneratorType::from_block_id(event.block).is_some();
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(&dim) else { return };
        let id = game::block_at_id(&*host, level, pos);
        let Some(kind) = rules::GeneratorType::from_block_id(id) else {
            return;
        };
        let owner = self.0.owner_of(&dim, pos);
        let active = match event.entity.nbt.get(&"Active".into()) {
            Some(Tag::Byte(b)) => *b != 0,
            _ => false,
        } || level.best_neighbor_signal(&*host, pos).unwrap_or(0) > 0;
        lock(&self.0.rainbow).set_generator(&dim, pos, owner, kind, active);
    }
}

struct RedstoneClockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for RedstoneClockPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let key = (
            level_dim_id(event.dimension),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        let signal = lock(&self.0.clocks)
            .get(&key)
            .map(rules::RedstoneClock::signal)
            .unwrap_or(0);
        event.signal = signal.clamp(0, 15);
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let player = event.click.player;
        let dim = host.dimension().to_string();
        let enabled = lock(&self.0.clocks)
            .entry((dim.clone(), pos))
            .or_default()
            .toggle();
        if let Some(level) = host.level(&dim) {
            let _ = level.update_neighbors(host, pos, event.state, NeighbourUpdate::Neighbours);
        }
        game::tell(
            host,
            player,
            format!(
                "[Redstone Clock] {}",
                if enabled { "Enabled" } else { "Disabled" }
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for RedstoneClockPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = Compound::new();
        tag.insert("Enabled".into(), Tag::Byte(1));
        Some(tag)
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = event.block == "excessive_utilities:redstone_clock";
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_string();
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(&dim) else { return };
        let powered_ext = level.best_neighbor_signal(&*host, pos).unwrap_or(0) > 0;
        let (_signal, changed) = lock(&self.0.clocks)
            .entry((dim.clone(), pos))
            .or_default()
            .tick(powered_ext);
        if changed {
            if let Some(state) = host.block_state_id("excessive_utilities:redstone_clock") {
                let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
            }
        }
    }
}

struct TrashCanPart;

#[mod_api::horizon_part]
impl BlockPart for TrashCanPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let player = event.click.player;
        let id = game::state_block_name(&*host, event.state);
        game::tell(
            host,
            player,
            format!(
                "[{}] Ready to void incoming items/fluids/energy.",
                id.replace("excessive_utilities:", "")
            ),
        );
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TrashCanPart {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = rules::TRASH_CAN_BLOCKS.contains(&event.block);
    }

    fn block_entity_tick(&self, _host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut voided = false;
        for slot in event.entity.items.iter_mut() {
            if slot.is_some() {
                *slot = None;
                voided = true;
            }
        }
        if matches!(event.entity.nbt.get(&"Items".into()), Some(Tag::List(l)) if !l.is_empty()) {
            event.entity.nbt.insert("Items".into(), Tag::List(Vec::new()));
            voided = true;
        }
        *event.reply = if voided {
            BlockEntityTickReply::Changed
        } else {
            BlockEntityTickReply::Unchanged
        };
    }
}

// =========================================================================
// Item Parts
// =========================================================================

struct UnstableIngotPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for UnstableIngotPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(player) = host.players().server_players().into_iter().next() else {
            return;
        };
        let key = (player.uuid(), event.slot);
        let (expired, ticks_left) = {
            let mut timers = lock(&self.0.unstable_timers);
            let timer = timers.entry(key).or_default();
            let exp = timer.tick();
            let left = timer.ticks_left;
            if exp {
                timers.remove(&key);
            }
            (exp, left)
        };
        if matches!(ticks_left, 100 | 60 | 40 | 20) {
            game::tell(
                host,
                player.uuid(),
                format!("Unstable Ingot detonating in {}s!", ticks_left / 20),
            );
        }
        if expired {
            let entity = EntityRef::from(player);
            if let (Some(at), Some(level)) = (entity.position(&*host), player.level(&*host)) {
                let _ = level.explode(
                    host,
                    None,
                    at,
                    rules::UNSTABLE_EXPLOSION_RADIUS,
                    false,
                    ExplosionInteraction::Tnt,
                    ExplosionSettings::default(),
                );
            }
            game::tell(host, player.uuid(), "Your Unstable Ingot exploded!");
        }
    }
}

struct RingPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for RingPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let id = game::item_id(&*host, event.stack);
        let Some(cost) = rules::ring_gp_cost(id) else {
            return;
        };
        let Some(player) = host.players().server_players().into_iter().next() else {
            return;
        };
        let uuid = player.uuid();
        lock(&self.0.grid).set_consumer(uuid, &format!("ring:{id}"), cost);

        let snap = lock(&self.0.grid).snapshot_for(uuid);
        if snap.is_overloaded() {
            return;
        }
        let entity = EntityRef::from(player);
        // Chicken Wing Ring: slow-fall clamp (0.1 blocks/tick max descent).
        // Ring of the Flying Squid: gentle upward hover assist while selected.
        if id == "excessive_utilities:chicken_wing_ring" && event.selected {
            let active = {
                let mut charge_map = lock(&self.0.ring_charges);
                charge_map
                    .entry((uuid, id.to_string()))
                    .or_insert_with(rules::RingCharge::chicken_wing)
                    .tick(true)
            };
            if active
                && let Some(vel) = entity.velocity(&*host)
                && vel[1] < -rules::CHICKEN_WING_FALL_SPEED
            {
                let _ = entity.set_velocity(host, [vel[0], -rules::CHICKEN_WING_FALL_SPEED, vel[2]]);
            }
        } else if id == "excessive_utilities:ring_of_the_flying_squid" && event.selected {
            let active = {
                let mut charge_map = lock(&self.0.ring_charges);
                charge_map
                    .entry((uuid, id.to_string()))
                    .or_insert_with(rules::RingCharge::flying_squid)
                    .tick(true)
            };
            if active && let Some(vel) = entity.velocity(&*host) {
                let ny = (vel[1] + 0.08 * rules::FLYING_SQUID_THRUST_MULT)
                    .min(rules::FLYING_SQUID_MAX_UPWARD_SPEED);
                let _ = entity.set_velocity(host, [vel[0], ny, vel[2]]);
            }
        }
    }
}

struct DropOfEvilPart;

#[mod_api::horizon_part]
impl ItemPart for DropOfEvilPart {
    fn on_item_use_first(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let pos = event.click.pos;
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            return None;
        };
        let target = game::block_at_id(&*host, level, pos);
        if matches!(target, "minecraft:dirt" | "minecraft:grass_block")
            && game::set_block(host, level, pos, "excessive_utilities:cursed_earth")
        {
            game::tell(
                host,
                event.click.player,
                "[Drop of Evil] Converted soil to Cursed Earth.",
            );
            return Some(InteractionResult::Success);
        }
        None
    }
}

struct AngelBlockItemPart;

#[mod_api::horizon_part]
impl ItemPart for AngelBlockItemPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let Some(player) = host.player(event.player) else {
            return None;
        };
        let entity = EntityRef::from(player);
        let (Some(at), Some(level)) = (entity.block_position(&*host), player.level(&*host)) else {
            return None;
        };
        let target = [at[0], at[1] + 1, at[2]];
        if game::is_air(&*host, level, target)
            && game::set_block(host, level, target, "excessive_utilities:angel_block")
        {
            return Some(InteractionResult::Success);
        }
        None
    }
}

struct PowerManagerPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for PowerManagerPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let status = self.0.format_grid_status(event.player);
        game::tell(host, event.player, status);
        Some(InteractionResult::Success)
    }
}

struct SoulFragmentPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for SoulFragmentPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let (bal, delta) = {
            let mut souls = lock(&self.0.souls);
            let b = souls.add_fragment(event.player, 1);
            (b, souls.health_delta(event.player))
        };
        game::tell(
            host,
            event.player,
            format!(
                "[Soul Fragment] Balance: {} ({:+.1} max health delta)",
                bal, delta
            ),
        );
        Some(InteractionResult::Success)
    }
}

struct OwnerPlacementPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for OwnerPlacementPart {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let dim = host.dimension().to_string();
        let pos = event.pos;
        if let Some(placer) = event.placer {
            self.0.set_owner(&dim, pos, placer.uuid());
        }
        let id = game::state_block_name(&*host, event.state);
        if let Some(kind) = rules::SuppressorKind::from_block_id(&id) {
            lock(&self.0.suppressors).insert(&dim, pos, kind);
        }
    }
}

// =========================================================================
// Main Mod Hooks
// =========================================================================

#[derive(Default)]
pub struct ExcessiveUtilities {
    state: Arc<State>,
}

const COMMANDS: [&str; 9] = [
    "excessive-utilities",
    "excessive-utilities info",
    "excessive-utilities grid",
    "excessive-utilities grid info",
    "excessive-utilities grid invite <player:player>",
    "excessive-utilities grid accept",
    "excessive-utilities grid leave",
    "excessive-utilities set-cursed",
    "excessive-utilities set-cursed <value:boolean>",
];

fn handle_command(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"excessive-utilities") {
        return None;
    }
    let player_uuid = match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    };
    let tail = &words[1..];
    match tail {
        [] | ["info"] => Some(format!(
            "[Excessive Utilities] Active | Mills: {} | Generators: {} | Spikes: {} | Drums: {} | GP Red Coal: {:.1} | Rainbow: {} FE/t",
            rules::MILL_BLOCKS.len(),
            rules::GENERATOR_BLOCKS.len(),
            rules::SPIKE_BLOCKS.len(),
            rules::DRUM_BLOCKS.len(),
            rules::RED_COAL_GP_COST,
            rules::RAINBOW_GEN_FE_PER_TICK
        )),
        ["grid"] | ["grid", "info"] => {
            let uuid = player_uuid.unwrap_or(0);
            Some(s.format_grid_status(uuid))
        }
        ["grid", "invite"] => {
            let Some(inviter) = player_uuid else {
                return Some("[Excessive Utilities] Only players can invite to a GP grid.".into());
            };
            let Some(CommandArgumentValue::Player(target)) = command.argument("player") else {
                return Some("[Excessive Utilities] Missing target player.".into());
            };
            let target_name = target.name(&*host).unwrap_or_default().to_string();
            let status = lock(&s.grid).invite(inviter, target.uuid());
            Some(match status {
                rules::GridGroupStatus::Ok => format!("[GP Grid] Invited {target_name}."),
                rules::GridGroupStatus::SelfInvite => "[GP Grid] Cannot invite yourself.".into(),
                rules::GridGroupStatus::AlreadyMember => {
                    "[GP Grid] Player is already in your grid.".into()
                }
                rules::GridGroupStatus::TargetGrouped => {
                    "[GP Grid] Target is already in another grid.".into()
                }
                rules::GridGroupStatus::NotOwner => {
                    "[GP Grid] Only the grid owner can invite.".into()
                }
                _ => "[GP Grid] Invite failed.".into(),
            })
        }
        ["grid", "accept"] => {
            let Some(uuid) = player_uuid else {
                return Some("[Excessive Utilities] Only players can accept invites.".into());
            };
            let status = lock(&s.grid).accept_invite(uuid);
            Some(match status {
                rules::GridGroupStatus::Ok => "[GP Grid] Joined grid group.".into(),
                rules::GridGroupStatus::NoInvite => "[GP Grid] No pending invite.".into(),
                rules::GridGroupStatus::TargetGrouped => {
                    "[GP Grid] Leave your current grid first.".into()
                }
                _ => "[GP Grid] Could not accept invite.".into(),
            })
        }
        ["grid", "leave"] => {
            let Some(uuid) = player_uuid else {
                return Some("[Excessive Utilities] Only players can leave a grid.".into());
            };
            let status = lock(&s.grid).leave_group(uuid);
            Some(match status {
                rules::GridGroupStatus::Ok => "[GP Grid] Left grid group.".into(),
                rules::GridGroupStatus::NotInGroup => "[GP Grid] You are not in a group.".into(),
                _ => "[GP Grid] Could not leave group.".into(),
            })
        }
        ["set-cursed"] => {
            if let Some(CommandArgumentValue::Boolean(val)) = command.argument("value") {
                let Some(uuid) = player_uuid else {
                    return Some("[Excessive Utilities] Specify player context.".into());
                };
                let mut cursed = lock(&s.cursed);
                if *val {
                    cursed.insert(uuid);
                } else {
                    cursed.remove(&uuid);
                }
                return Some(format!("[Excessive Utilities] Cursed state set to {val}"));
            }
            let Some(uuid) = player_uuid else {
                return Some("[Excessive Utilities] Specify player context.".into());
            };
            let mut cursed = lock(&s.cursed);
            let now = if cursed.remove(&uuid) {
                false
            } else {
                cursed.insert(uuid);
                true
            };
            Some(format!("[Excessive Utilities] Cursed state: {now}"))
        }
        _ => None,
    }
}

#[mod_api::horizon_mod]
impl Hooks for ExcessiveUtilities {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Block entity types: attach ONLY via block_entity_part (never duplicate block_part!)
        let mill_be = r.block_entity_type("mill").blocks(rules::MILL_BLOCKS).build();
        let gen_be = r
            .block_entity_type("generator")
            .blocks(rules::GENERATOR_BLOCKS)
            .build();
        let clock_be = r
            .block_entity_type("redstone_clock")
            .blocks(&["excessive_utilities:redstone_clock"])
            .build();
        let trash_be = r
            .block_entity_type("trash_can")
            .blocks(rules::TRASH_CAN_BLOCKS)
            .build();

        let _ = r.block_entity_part(&mill_be, MillPart(s.clone()));
        let _ = r.block_entity_part(&gen_be, GeneratorPart(s.clone()));
        let _ = r.block_entity_part(&clock_be, RedstoneClockPart(s.clone()));
        let _ = r.block_entity_part(&trash_be, TrashCanPart);

        // Item parts
        let unstable_key = r.item_key("excessive_utilities:unstable_ingot");
        r.item_part(unstable_key, UnstableIngotPart(s.clone()));

        let drop_key = r.item_key("excessive_utilities:drop_of_evil");
        r.item_part(drop_key, DropOfEvilPart);

        let angel_block_item = r.item_key("excessive_utilities:angel_block");
        r.item_part(angel_block_item, AngelBlockItemPart);

        let power_mgr = r.item_key("excessive_utilities:power_manager");
        r.item_part(power_mgr, PowerManagerPart(s.clone()));

        let soul_frag = r.item_key("excessive_utilities:soul_fragment");
        r.item_part(soul_frag, SoulFragmentPart(s.clone()));

        for ring_id in rules::ALL_RING_ITEMS {
            let key = r.item_key(ring_id);
            r.item_part(key, RingPart(s.clone()));
        }

        // Track block owner UUID & suppressor placements on all mills, generators, clocks, suppressors
        for block_id in rules::MILL_BLOCKS
            .iter()
            .chain(rules::GENERATOR_BLOCKS.iter())
            .chain(rules::SUPPRESSOR_BLOCKS.iter())
            .chain(["excessive_utilities:redstone_clock"].iter())
        {
            let key = r.item_key(block_id);
            r.item_part(key, OwnerPlacementPart(s.clone()));
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match handle_command(&self.state, host, event.source, event.command) {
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
        let tick = self.state.ticks.fetch_add(1, Ordering::Relaxed) + 1;

        // Tick active Red Coal furnace GP draws (4.0 GP each).
        {
            let mut burns = lock(&self.state.red_coal_burns);
            let mut expired = Vec::new();
            for ((dim, pos), left) in burns.iter_mut() {
                if *left <= 1 {
                    expired.push((dim.clone(), *pos));
                } else {
                    *left -= 1;
                }
            }
            let mut grid = lock(&self.state.grid);
            for (dim, pos) in expired {
                burns.remove(&(dim.clone(), pos));
                grid.set_consumer(
                    0,
                    &format!("red_coal:{dim}:{},{},{}", pos[0], pos[1], pos[2]),
                    0.0,
                );
            }
        }

        // Apply queued step-on effects (Spikes and Conveyor Belts), deduplicated per (dim, pos)
        // so events accumulated over the 10-tick window never double-hit or double-push.
        let steps: Vec<_> = lock(&self.state.pending_steps).drain(..).collect();
        if !steps.is_empty() && tick % 10 == 0 {
            let mut seen_pos = HashSet::new();
            for (dim, _entity_id, state, pos) in steps {
                if !seen_pos.insert((dim.clone(), pos)) {
                    continue;
                }
                let block_id = game::state_block_name(&*host, state);
                let Some(level) = host.level(&dim) else { continue };
                let min = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
                let max = [
                    f64::from(pos[0]) + 1.0,
                    f64::from(pos[1]) + 1.5,
                    f64::from(pos[2]) + 1.0,
                ];
                let Some(entities) = level.entities_in(&*host, min, max) else {
                    continue;
                };
                if let Some(spike) = rules::SpikeSpec::from_block_id(&block_id) {
                    for e in entities {
                        let hp = LivingRef::new(e).health(&*host).unwrap_or(0.0);
                        let (dmg, _lethal) = spike.compute_damage(hp);
                        if dmg > 0.0 {
                            let dmg_type = if spike.kills_as_player {
                                "minecraft:player_attack"
                            } else {
                                "minecraft:generic"
                            };
                            let _ = e.hurt(host, dmg_type, dmg, None, None);
                        }
                    }
                } else if block_id == "excessive_utilities:conveyor_belt" {
                    for e in entities {
                        if let Some(vel) = e.velocity(&*host) {
                            let _ = e.set_velocity(
                                host,
                                [vel[0] + rules::CONVEYOR_BELT_SPEED, vel[1], vel[2]],
                            );
                        }
                    }
                }
            }
        } else if steps.len() <= 256 {
            lock(&self.state.pending_steps).extend(steps);
        }
    }

    fn block_step_on(&self, event: &mut BlockStepOnEvent<'_>) {
        if event.position[1] < -2048 {
            return;
        }
        let mut q = lock(&self.state.pending_steps);
        if q.len() < 128 {
            q.push((
                event.dimension.to_string(),
                event.entity,
                event.state,
                event.position,
            ));
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let dim = host.dimension().to_string();
        self.state.cleanup_block(&dim, event.pos);
        Flow::Continue
    }

    fn mob_spawn_placement_check(
        &self,
        _host: &dyn Host,
        event: &mut MobSpawnPlacementCheckEvent<'_>,
    ) {
        if event.reason != SpawnReason::Natural {
            return;
        }
        if !rules::is_hostile_mob_id(event.kind) {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if lock(&self.state.suppressors).is_spawn_blocked(event.dimension, pos) {
            *event.result = SpawnCheck::Fail;
        }
    }

    fn furnace_burn(&self, host: &mut dyn ServerHost, event: &mut FurnaceBurnEvent<'_>) {
        if event.fuel == "excessive_utilities:red_coal" {
            let dim = host.dimension().to_string();
            let pos = event.pos;
            lock(&self.state.red_coal_burns)
                .insert((dim.clone(), pos), rules::red_coal_burn_ticks());
            lock(&self.state.grid).set_consumer(
                0,
                &format!("red_coal:{dim}:{},{},{}", pos[0], pos[1], pos[2]),
                rules::RED_COAL_GP_COST,
            );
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
            "excessive_utilities",
            Box::new(ExcessiveUtilities::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::MILL_BLOCKS.len(), 9);
            assert_eq!(rules::GENERATOR_BLOCKS.len(), 17);
            assert_eq!(rules::SPIKE_BLOCKS.len(), 7);
        });
    }

    #[test]
    fn state_grid_rainbow_and_suppressor_integration() {
        let s = State::default();
        s.set_owner("minecraft:overworld", [0, 64, 0], 7);
        assert_eq!(s.owner_of("minecraft:overworld", [0, 64, 0]), 7);

        lock(&s.grid).set_source("minecraft:overworld", [0, 64, 0], 7, rules::DRAGON_EGG_MILL_GP);
        lock(&s.grid).set_consumer(7, "ring:angel_ring", rules::ANGEL_RING_GP);
        let status = s.format_grid_status(7);
        assert!(status.contains("64.0/500.0"));
        assert!(status.contains("OK"));

        lock(&s.suppressors).insert(
            "minecraft:overworld",
            [10, 64, 10],
            rules::SuppressorKind::MagnumTorch,
        );
        assert!(lock(&s.suppressors).is_spawn_blocked("minecraft:overworld", [40, 64, 10]));

        s.cleanup_block("minecraft:overworld", [0, 64, 0]);
        assert_eq!(lock(&s.grid).snapshot_for(7).capacity, 0.0);
        assert!(s.format_grid_status(7).contains("OVERLOADED"));
    }

    #[test]
    fn redstone_clock_state_toggles_cleanly() {
        let s = State::default();
        let key = ("minecraft:overworld".to_string(), [5, 64, 5]);
        let (sig, changed) = lock(&s.clocks).entry(key.clone()).or_default().tick(false);
        assert_eq!((sig, changed), (15, true));
        assert!(!lock(&s.clocks).get_mut(&key).unwrap().toggle());
        assert_eq!(lock(&s.clocks).get(&key).unwrap().signal(), 0);
    }

    #[test]
    fn commands_registered_are_valid_syntax() {
        for usage in COMMANDS {
            assert!(usage.starts_with("excessive-utilities"));
            assert!(!usage.contains("<name>"));
            assert!(!usage.contains(":int>"));
        }
        assert_eq!(COMMANDS.len(), 9);
    }
}
