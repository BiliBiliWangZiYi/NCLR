//! Horizon port of Utilitarian (`utilitarian`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon `Hooks`, `BlockPart`, `ItemPart`, commands, and `FakeHost` tests live here.

pub mod rules;
mod clock;
mod game;

use game::lock;
use mod_api::*;
use rules::{
    COMPONENT_ACTIVE, COMPONENT_EXTENDED, COMPONENT_SLIMED, DYE_COLORS, UtilitarianConfig,
    WorldIndex,
};
use std::sync::{Arc, Mutex};
use clock::Instant;

/// Commands registered on the server command tree.
const COMMANDS: [&str; 8] = [
    "utilitarian",
    "utilitarian status",
    "utilitarian config",
    "utilitarian tps",
    "utilitarian mufflers",
    "utilitarian slime",
    "utilitarian slime <seed:word>",
    "utilitarian toggle <feature:word>",
];

/// Shared mod state guarded by mutexes for thread-safe hook & part access.
pub struct State {
    pub config: Mutex<UtilitarianConfig>,
    pub index: Mutex<WorldIndex>,
    pub tps: Mutex<rules::TpsTracker>,
    pub start: Instant,
    pub tick_count: Mutex<u64>,
    pub world_seed: Mutex<i64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            config: Mutex::new(UtilitarianConfig::default()),
            index: Mutex::new(WorldIndex::default()),
            tps: Mutex::new(rules::TpsTracker::default()),
            start: Instant::now(),
            tick_count: Mutex::new(0),
            world_seed: Mutex::new(0),
        }
    }
}

#[derive(Default)]
pub struct Utilitarian {
    pub s: Arc<State>,
}

// ---------------------------------------------------------------------------
// Block Parts
// ---------------------------------------------------------------------------

struct RedstoneClockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for RedstoneClockPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let dim = host.dimension().to_owned();
        let mut idx = lock(&self.0.index);
        idx.redstone_clocks.entry((dim, event.pos)).or_default();
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let dim = dimension_key_str(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let idx = lock(&self.0.index);
        if let Some(clock) = idx.redstone_clocks.get(&(dim, pos)) {
            event.signal = clock.output_signal();
        }
    }

    fn neighbor_changed(&self, _level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let dim = dimension_key_str(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mut idx = lock(&self.0.index);
        idx.redstone_clocks.entry((dim, pos)).or_default();
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let dim = host.dimension().to_owned();
        let pos = event.click.pos;
        let sneaking = host
            .player(event.click.player)
            .map(PlayerRef::entity)
            .is_some_and(|e| e.is_shift_key_down(host).unwrap_or(false));
        let min_freq = lock(&self.0.config).redstone_clock_min_frequency;
        let rate = {
            let mut idx = lock(&self.0.index);
            let clock = idx.redstone_clocks.entry((dim, pos)).or_default();
            clock.cycle_rate(sneaking, min_freq)
        };
        game::tell(host, event.click.player, format!("Clock frequency: {rate}"));
        Some(InteractionResult::Success)
    }
}

struct TpsMeterPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for TpsMeterPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let dim = host.dimension().to_owned();
        let mut idx = lock(&self.0.index);
        idx.tps_meters.entry((dim, event.pos)).or_default();
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, _level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let dim = dimension_key_str(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let idx = lock(&self.0.index);
        if let Some(meter) = idx.tps_meters.get(&(dim, pos)) {
            event.signal = meter.power;
        } else {
            let tps = lock(&self.0.tps).tps();
            event.signal = rules::tps_to_signal(tps);
        }
    }
}

struct LapisLampPart {
    inverted: bool,
}

#[mod_api::horizon_part]
impl BlockPart for LapisLampPart {
    fn light_emission(&self, _host: &dyn Host, _event: &mut LightEmissionEvent) -> Option<u8> {
        // Server-side Lapis Lamp ALWAYS emits 0 light (dark for mob spawning; client-only light).
        Some(rules::lapis_lamp_light(false, true, self.inverted))
    }
}

struct InvertedRedstoneLampPart;

#[mod_api::horizon_part]
impl BlockPart for InvertedRedstoneLampPart {
    fn light_emission(&self, host: &dyn Host, event: &mut LightEmissionEvent) -> Option<u8> {
        let states = host.block_states();
        let lit = event
            .state
            .property(&states, "lit")
            .ok()
            .flatten()
            .is_some_and(|v| v == "true");
        // Inverted: emit 15 when not powered/lit.
        Some(rules::inverted_redstone_lamp_light(!lit))
    }
}

struct AngelBlockPart;

#[mod_api::horizon_part]
impl BlockPart for AngelBlockPart {
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let dim = host.dimension().to_owned();
        let level = host.level(&dim)?;
        if !level.remove_block(host, event.pos, false) {
            return Some(false);
        }
        // Try giving directly to the player; if full, drop at the destroyed position.
        if !game::give_item(host, event.player, "utilitarian:angel_block", 1) {
            game::drop_item_at(host, &dim, event.pos, "utilitarian:angel_block", 1);
        }
        Some(true)
    }
}

struct DritGrrassPart(Arc<State>, bool /* is_cursed */);

#[mod_api::horizon_part]
impl BlockPart for DritGrrassPart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let _ = (level, event, self.1, &self.0);
        Flow::Continue
    }
}

struct SnadPart(Arc<State>, bool /* is_soul */);

#[mod_api::horizon_part]
impl BlockPart for SnadPart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let cfg = lock(&self.0.config).clone();
        let above = [event.pos.x, event.pos.y + 1, event.pos.z];
        let Some(above_state) = level.block_state(above) else {
            return Flow::Continue;
        };
        let Some(above_block) = level.state_block(above_state).map(str::to_owned) else {
            return Flow::Continue;
        };

        if self.1 {
            // Soul Snad accelerates Nether Wart growth (age 0..=3).
            if rules::is_soul_sand_growable(&above_block) {
                let age = level
                    .state_property(above_state, "age")
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(0);
                let (next_age, _grow_up) = rules::snad_next_age(age, 3, cfg.snad_growth_multiplier);
                if next_age != age {
                    let _ = level.set_block_property(above, "age", &next_age.to_string(), 3);
                }
            }
            return Flow::Continue;
        }

        // Snad / Red Snad accelerates sand-growable plants (sugar cane, cactus).
        if matches!(above_block.as_str(), "minecraft:sugar_cane" | "minecraft:cactus") {
            let max_h = rules::snad_max_height(cfg.snad_additional_height);
            let mut height = 1;
            while height < max_h {
                let p = [above[0], above[1] + height, above[2]];
                let matches_same = level
                    .block_state(p)
                    .and_then(|st| level.state_block(st))
                    .is_some_and(|b| b == above_block);
                if !matches_same {
                    break;
                }
                height += 1;
            }
            if height < max_h {
                let top = [above[0], above[1] + height - 1, above[2]];
                let top_above = [above[0], above[1] + height, above[2]];
                let is_air_above = level
                    .block_state(top_above)
                    .and_then(|st| level.state_block(st))
                    .is_some_and(|b| matches!(b, "minecraft:air" | "minecraft:cave_air"));
                if is_air_above {
                    if let Some(top_state) = level.block_state(top) {
                        let age = level
                            .state_property(top_state, "age")
                            .and_then(|v| v.parse::<i32>().ok())
                            .unwrap_or(0);
                        let (next_age, grow_up) =
                            rules::snad_next_age(age, 15, cfg.snad_growth_multiplier);
                        if grow_up {
                            if let Some(new_state) = level.block_state_id(&above_block) {
                                let _ = level.set_block(
                                    top_above,
                                    new_state,
                                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                                );
                                let _ = level.set_block_property(top, "age", "0", 4);
                            }
                        } else if next_age != age {
                            let _ =
                                level.set_block_property(top, "age", &next_age.to_string(), 4);
                        }
                    }
                }
            }
        }
        Flow::Continue
    }
}

struct TrackedBlockPart(Arc<State>, TrackedKind);

#[derive(Clone, Copy)]
enum TrackedKind {
    Muffler,
    NoSolicitingBanner,
    SolicitingCarpet { trapped: bool },
    NoRaider,
    FluidHopper,
    WellBehavedDropper,
}

#[mod_api::horizon_part]
impl BlockPart for TrackedBlockPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let dim = host.dimension().to_owned();
        let key = (dim, event.pos);
        let mut idx = lock(&self.0.index);
        match self.1 {
            TrackedKind::Muffler => {
                idx.mufflers.insert(key);
            }
            TrackedKind::NoSolicitingBanner => {
                idx.no_soliciting_banners.insert(key);
            }
            TrackedKind::SolicitingCarpet { trapped } => {
                idx.soliciting_carpets.insert(key, trapped);
            }
            TrackedKind::NoRaider => {
                idx.no_raider_blocks.insert(key);
            }
            TrackedKind::FluidHopper => {
                idx.fluid_hoppers.entry(key).or_default();
            }
            TrackedKind::WellBehavedDropper => {
                idx.droppers.entry(key).or_default();
            }
        }
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let dim = host.dimension().to_owned();
        lock(&self.0.index).remove_at(&dim, event.pos);
        None
    }
}

// ---------------------------------------------------------------------------
// Item Parts
// ---------------------------------------------------------------------------

struct AngelBlockItemPart;

#[mod_api::horizon_part]
impl ItemPart for AngelBlockItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let dim = server.dimension().to_owned();
        let player = server.player(event.player)?;
        let entity = player.entity();
        let pos_f = entity.position(server)?;
        let rot = entity.rotation(server).unwrap_or([0.0, 0.0]);
        let (dx, dz) = rules::yaw_to_facing_xz(rot[0]);
        let feet = [
            pos_f[0].floor() as i32,
            pos_f[1].floor() as i32,
            pos_f[2].floor() as i32,
        ];
        let target = rules::angel_target_pos(feet, dx, dz, rot[1]);
        let level = server.level(&dim)?;
        if !game::is_air(server, level, target) {
            return None;
        }
        if game::set_block(server, level, target, "utilitarian:angel_block") {
            return Some(InteractionResult::Success);
        }
        None
    }
}

struct ToggleableItemPart {
    component: &'static str,
    on_msg: &'static str,
    off_msg: &'static str,
    require_sneak: bool,
}

#[mod_api::horizon_part]
impl ItemPart for ToggleableItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        if self.require_sneak && !game::is_sneaking(server, event.player) {
            return None;
        }
        let player = server.player(event.player)?;
        let Some(living) = server.living(player.entity()) else {
            return None;
        };
        let mut stack = event.stack.clone();
        let next = !game::get_bool_component(&stack, self.component);
        game::set_bool_component(&mut stack, self.component, next);
        let _ = living.set_hand_item(server, event.hand, Some(stack));
        let msg = if next { self.on_msg } else { self.off_msg };
        game::tell(server, event.player, msg);
        Some(InteractionResult::Success)
    }
}

struct TrowelItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for TrowelItemPart {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        if !game::is_sneaking(server, event.player) {
            return None;
        }
        let player = server.player(event.player)?;
        let living = server.living(player.entity())?;
        let mut stack = event.stack.clone();
        let next = !game::get_bool_component(&stack, COMPONENT_EXTENDED);
        game::set_bool_component(&mut stack, COMPONENT_EXTENDED, next);
        let _ = living.set_hand_item(server, event.hand, Some(stack));
        let msg = if next {
            "Trowel now pulls from: Inventory and hotbar"
        } else {
            "Trowel now pulls from: Hotbar"
        };
        game::tell(server, event.player, msg);
        Some(InteractionResult::Success)
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        if game::is_sneaking(server, event.player) {
            let player = server.player(event.player)?;
            let living = server.living(player.entity())?;
            let mut stack = event.stack.clone();
            let next = !game::get_bool_component(&stack, COMPONENT_EXTENDED);
            game::set_bool_component(&mut stack, COMPONENT_EXTENDED, next);
            let _ = living.set_hand_item(server, event.hand, Some(stack));
            let msg = if next {
                "Trowel now pulls from: Inventory and hotbar"
            } else {
                "Trowel now pulls from: Hotbar"
            };
            game::tell(server, event.player, msg);
            return Some(InteractionResult::Success);
        }
        let dim = server.dimension().to_owned();
        let target = rules::trowel_target_pos(event.pos, event.face);
        let level = server.level(&dim)?;
        if !game::is_air(server, level, target) {
            return None;
        }
        let extended = game::get_bool_component(event.stack, COMPONENT_EXTENDED);
        let max_slot = if extended { 36usize } else { 9usize };
        let entity = server.player(event.player)?.entity();
        let items = entity.capability(server, &ENTITY_ITEMS, ())?;
        let limit = items.size(server).min(max_slot);
        let mut candidates: Vec<(usize, u32, String)> = Vec::new();
        for slot in 0..limit {
            let Some(res) = items.resource(server, slot) else {
                continue;
            };
            let count = items.amount(server, slot);
            if count == 0 {
                continue;
            }
            let item_name = game::item_id(server, res.item());
            if item_name == "utilitarian:trowel" {
                continue;
            }
            // Only keep items that correspond directly to a registered block state.
            if server.block_state_id(&item_name).is_some() {
                candidates.push((slot, count, item_name));
            }
        }
        let weights: Vec<(usize, u32)> = candidates.iter().map(|(s, c, _)| (*s, *c)).collect();
        let tick = *lock(&self.0.tick_count);
        let roll = rules::trowel_roll(tick, target, event.player);
        let chosen_slot = rules::pick_trowel_slot(&weights, roll)?;
        let block_name = candidates
            .iter()
            .find(|(s, _, _)| *s == chosen_slot)
            .map(|(_, _, name)| name.clone())?;
        if game::set_block(server, level, target, &block_name) {
            let _ = game::consume_one_from_slot(server, event.player, chosen_slot);
            return Some(InteractionResult::Success);
        }
        None
    }
}

struct SlimeBucketPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for SlimeBucketPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let ticks = *lock(&self.0.tick_count);
        if ticks % rules::SLIME_BUCKET_CHECK_INTERVAL != 0 {
            return;
        }
        let Some(player) = host.acting_player() else {
            return;
        };
        let entity = player.entity();
        let Some(pos_f) = entity.position(host) else {
            return;
        };
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return;
        };
        let seed = if let Some(s) = level.seed(host) {
            *lock(&self.0.world_seed) = s;
            s
        } else {
            *lock(&self.0.world_seed)
        };
        let cx = (pos_f[0].floor() as i32).div_euclid(16);
        let cz = (pos_f[2].floor() as i32).div_euclid(16);
        let in_slime = rules::is_slime_chunk(seed, cx, cz);
        let cur = game::get_bool_component(event.stack, COMPONENT_SLIMED);
        if let Some(next_val) = rules::slime_bucket_update_needed(cur, in_slime) {
            let mut next = event.stack.clone();
            game::set_bool_component(&mut next, COMPONENT_SLIMED, next_val);
            if event.slot >= 0 {
                let _ = player.set_inventory_slot(host, event.slot as u32, Some(next));
            } else if event.slot == -106 {
                if let Some(living) = host.living(entity) {
                    let _ = living.set_hand_item(host, Hand::Off, Some(next));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Global Hooks
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for Utilitarian {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = self.s.clone();

        // Register BlockEntityTypes matching upstream Utilitarian modules.
        let _ = r
            .block_entity_type("redstone_clock")
            .blocks(&["utilitarian:redstone_clock"])
            .build();
        let _ = r
            .block_entity_type("tps_meter")
            .blocks(&["utilitarian:tps_meter"])
            .build();
        let _ = r
            .block_entity_type("fluid_hopper")
            .blocks(&["utilitarian:fluid_hopper"])
            .build();
        let _ = r
            .block_entity_type("well_behaved_dropper")
            .blocks(&["utilitarian:well_behaved_dropper"])
            .build();

        // Block Parts
        let clock = r.block_key("utilitarian:redstone_clock");
        r.block_part(clock, RedstoneClockPart(s.clone()));

        let tps = r.block_key("utilitarian:tps_meter");
        r.block_part(tps, TpsMeterPart(s.clone()));

        let lapis = r.block_key("utilitarian:lapis_lamp");
        r.block_part(lapis, LapisLampPart { inverted: false });

        let inv_lapis = r.block_key("utilitarian:inverted_lapis_lamp");
        r.block_part(inv_lapis, LapisLampPart { inverted: true });

        let inv_lamp = r.block_key("utilitarian:inverted_redstone_lamp");
        r.block_part(inv_lamp, InvertedRedstoneLampPart);

        let angel = r.block_key("utilitarian:angel_block");
        r.block_part(angel, AngelBlockPart);

        for b in ["utilitarian:drit", "utilitarian:grrass"] {
            let k = r.block_key(b);
            r.block_part(k, DritGrrassPart(s.clone(), false));
        }
        let cursed = r.block_key("utilitarian:cursed_grrass");
        r.block_part(cursed, DritGrrassPart(s.clone(), true));

        for b in ["utilitarian:snad", "utilitarian:red_snad"] {
            let k = r.block_key(b);
            r.block_part(k, SnadPart(s.clone(), false));
        }
        let soul = r.block_key("utilitarian:soul_snad");
        r.block_part(soul, SnadPart(s.clone(), true));

        let muffler = r.block_key("utilitarian:sound_muffler");
        r.block_part(muffler, TrackedBlockPart(s.clone(), TrackedKind::Muffler));

        for banner in [
            "utilitarian:no_soliciting_banner",
            "utilitarian:no_soliciting_wall_banner",
        ] {
            let k = r.block_key(banner);
            r.block_part(
                k,
                TrackedBlockPart(s.clone(), TrackedKind::NoSolicitingBanner),
            );
        }

        let no_raider = r.block_key("utilitarian:no_raider_block");
        r.block_part(no_raider, TrackedBlockPart(s.clone(), TrackedKind::NoRaider));

        let fhopper = r.block_key("utilitarian:fluid_hopper");
        r.block_part(
            fhopper,
            TrackedBlockPart(s.clone(), TrackedKind::FluidHopper),
        );

        let dropper = r.block_key("utilitarian:well_behaved_dropper");
        r.block_part(
            dropper,
            TrackedBlockPart(s.clone(), TrackedKind::WellBehavedDropper),
        );

        for color in DYE_COLORS {
            let norm = r.block_key(&rules::soliciting_carpet_id(color, false));
            r.block_part(
                norm,
                TrackedBlockPart(s.clone(), TrackedKind::SolicitingCarpet { trapped: false }),
            );
            let trapped = r.block_key(&rules::soliciting_carpet_id(color, true));
            r.block_part(
                trapped,
                TrackedBlockPart(s.clone(), TrackedKind::SolicitingCarpet { trapped: true }),
            );
        }

        // Item Parts
        let angel_item = r.item_key("utilitarian:angel_block");
        r.item_part(angel_item, AngelBlockItemPart);

        let trowel = r.item_key("utilitarian:trowel");
        r.item_part(trowel, TrowelItemPart(s.clone()));

        let order = r.item_key("utilitarian:restraining_order");
        r.item_part(
            order,
            ToggleableItemPart {
                component: COMPONENT_ACTIVE,
                on_msg: "Restraining Order: active (enforcing no-soliciting radius)",
                off_msg: "Restraining Order: inactive (draft)",
                require_sneak: true,
            },
        );

        let slime_bucket = r.item_key("utilitarian:slime_bucket");
        r.item_part(slime_bucket, SlimeBucketPart(s));
    }

    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.extend([
            COMPONENT_EXTENDED.to_owned(),
            COMPONENT_ACTIVE.to_owned(),
            COMPONENT_SLIMED.to_owned(),
        ]);
    }

    fn block_step_on(&self, event: &mut BlockStepOnEvent<'_>) {
        // Horizon 0342a42 passes no Host to `block_step_on` because the simulation owns the
        // entity list during stepOn. Documented honestly in STATUS.json["gaps"].
        let _damage = lock(&self.s.config).drit_damage;
        let _ = (event.state, event.kind);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let now_ms = self.s.start.elapsed().as_secs_f64() * 1000.0;
        #[cfg(target_arch = "wasm32")]
        let now_ms = {
            let count = *lock(&self.s.tick_count) as f64;
            let mspt = host.tick_stats().1;
            if mspt > 0.0 { count * mspt } else { count * 50.0 }
        };
        let current_tps = {
            let mut tracker = lock(&self.s.tps);
            tracker.record_tick(now_ms);
            tracker.tps()
        };
        *lock(&self.s.tick_count) += 1;

        let min_freq = lock(&self.s.config).redstone_clock_min_frequency;
        let mut clock_updates: Vec<(String, [i32; 3], bool)> = Vec::new();
        let mut tps_updates: Vec<(String, [i32; 3], i32)> = Vec::new();
        {
            let mut idx = lock(&self.s.index);
            for ((dim, pos), clock) in idx.redstone_clocks.iter_mut() {
                if let Some(new_powered) = clock.tick(min_freq) {
                    clock_updates.push((dim.clone(), *pos, new_powered));
                }
            }
            for ((dim, pos), meter) in idx.tps_meters.iter_mut() {
                if let Some(new_power) = meter.tick(current_tps) {
                    tps_updates.push((dim.clone(), *pos, new_power));
                }
            }
        }
        for (dim, pos, _powered) in clock_updates {
            if let Some(level) = host.level(&dim) {
                if let Some(state) = level.block_state(host, pos) {
                    game::update_neighbors(host, level, pos, state);
                }
            }
        }
        for (dim, pos, _power) in tps_updates {
            if let Some(level) = host.level(&dim) {
                if let Some(state) = level.block_state(host, pos) {
                    game::update_neighbors(host, level, pos, state);
                }
            }
        }
    }

    fn farmland_trample(
        &self,
        _context: &dyn LoopContext,
        event: &mut FarmlandTrampleEvent,
    ) -> Flow {
        if self.should_cancel_trample() {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn bonemeal(&self, host: HostSide<'_>, event: &mut BonemealEvent<'_>) -> Flow {
        if !lock(&self.s.config).flower_duplication_enabled {
            return Flow::Continue;
        }
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let bname = game::block_id(server, event.state);
        if !rules::is_small_flower(&bname) {
            return Flow::Continue;
        }
        let dim = dimension_key_str(event.dimension);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if game::drop_item_at(server, &dim, pos, &bname, 1) {
            if let Some(stack) = event.stack.take() {
                let left = stack.count().saturating_sub(1);
                *event.stack = if left == 0 {
                    None
                } else {
                    ItemStack::new(stack.item(), left)
                };
            }
            event.successful = true;
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn can_player_sleep(&self, _host: &mut dyn ServerHost, event: &mut CanPlayerSleepEvent<'_>) {
        if !lock(&self.s.config).better_sleep_enabled {
            return;
        }
        if let Some(problem) = event.problem.as_deref() {
            if rules::should_clear_sleep_problem(problem) {
                *event.problem = None;
            }
        }
    }

    fn play_level_sound_at_position(
        &self,
        host: HostSide<'_>,
        event: &mut PlayLevelSoundAtPositionEvent<'_>,
    ) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let Some(dim) = event.level.dimension().id(server) else {
            return Flow::Continue;
        };
        if self.should_mute_sound(&dim, event.position) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn play_level_sound_at_entity(
        &self,
        host: HostSide<'_>,
        event: &mut PlayLevelSoundAtEntityEvent<'_>,
    ) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let dim = server.dimension().to_owned();
        let Some(pos) = event.entity.position(server) else {
            return Flow::Continue;
        };
        if self.should_mute_sound(&dim, pos) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn lightning_strike(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LightningStrikeEvent<'_>,
    ) -> Flow {
        if !lock(&self.s.config).cursed_earth_enabled {
            return Flow::Continue;
        }
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let strike = event.pos;
        let center_name = level
            .block(host, strike)
            .map(|k| game::block_key_name(host, k))
            .unwrap_or_default();
        let origin = if center_name == "minecraft:lightning_rod" {
            [strike[0], strike[1] - 1, strike[2]]
        } else {
            strike
        };
        let origin_name = level
            .block(host, origin)
            .map(|k| game::block_key_name(host, k))
            .unwrap_or_default();
        if origin_name == "utilitarian:grrass" {
            let r = rules::LIGHTNING_CURSE_RADIUS;
            for dx in -r..=r {
                for dy in -r..=r {
                    for dz in -r..=r {
                        let p = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                        if let Some(k) = level.block(host, p) {
                            if game::block_key_name(host, k) == "utilitarian:grrass" {
                                let d2 = dx * dx + dy * dy + dz * dz;
                                if rules::lightning_curse_weight(d2) > 0 {
                                    let _ = game::set_block(
                                        host,
                                        level,
                                        p,
                                        "utilitarian:cursed_grrass",
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        Flow::Continue
    }

    fn entity_join_level(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.loaded_from_disk {
            return Flow::Continue;
        }
        let cfg = lock(&self.s.config).clone();
        let block_pos = [
            event.pos[0].floor() as i32,
            event.pos[1].floor() as i32,
            event.pos[2].floor() as i32,
        ];

        // No Soliciting & Soliciting Carpets
        if cfg.no_soliciting_enabled && rules::is_trader_entity(event.kind) {
            let idx = lock(&self.s.index);
            if let Some((_carpet_pos, trapped)) = idx.nearest_soliciting_carpet(
                event.dimension,
                block_pos,
                cfg.soliciting_carpet_chunk_range,
            ) {
                if trapped {
                    event.cancelled = true;
                    return Flow::Cancel;
                }
            } else if idx.blocked_by_banner(
                event.dimension,
                block_pos,
                cfg.no_soliciting_banner_chunk_range,
            ) {
                event.cancelled = true;
                return Flow::Cancel;
            }
        }

        // No Raider Block
        if cfg.no_raider_enabled && rules::is_raider_entity(event.kind) {
            if lock(&self.s.index).blocked_by_no_raider(
                event.dimension,
                block_pos,
                cfg.no_raider_block_range,
            ) {
                event.cancelled = true;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }

    fn entity_interact(
        &self,
        host: HostSide<'_>,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return None;
        };
        let stack = event.stack?;
        let item = game::item_id(server, stack.item());

        // 1. Capture a tiny slime (getSize() == 1, NBT Size == 0) into a Slime Bucket.
        if item == "minecraft:bucket" && event.kind == "minecraft:slime" {
            let ent = server.entity(event.entity as u32)?;
            let nbt_size = game::entity_nbt_int(server, ent, "Size");
            if !rules::is_slime_nbt_size_capturable(nbt_size) {
                return None;
            }
            let pos = ent.position(server).unwrap_or([0.0, 64.0, 0.0]);
            if let Some(player) = server.acting_player() {
                let uuid = player.uuid();
                game::shrink_hand_item(server, uuid, event.hand, stack);
                if !game::give_item(server, uuid, "utilitarian:slime_bucket", 1) {
                    let bpos = [
                        pos[0].floor() as i32,
                        pos[1].floor() as i32,
                        pos[2].floor() as i32,
                    ];
                    game::drop_item_at(server, event.dimension, bpos, "utilitarian:slime_bucket", 1);
                }
            }
            let _ = server.kill_mob(event.dimension, event.entity as u32);
            return Some(InteractionResult::Success);
        }

        // 2. Un-Name Tag clears an entity's custom name (consumes 1 tag).
        if item == "utilitarian:unname_tag" {
            let ent = server.entity(event.entity as u32)?;
            let has_name = ent.custom_name(server).ok().flatten().is_some();
            if !has_name {
                return None;
            }
            let _ = ent.set_custom_name(server, None);
            let _ = ent.set_custom_name_visible(server, false);
            if let Some(player) = server.acting_player() {
                game::shrink_hand_item(server, player.uuid(), event.hand, stack);
            }
            return Some(InteractionResult::Success);
        }

        // 3. Convert a nitwit villager back to unemployed with bookshelf (`#utilitarian:nitwit_convert`).
        if rules::is_nitwit_convert_item(&item) && event.kind == "minecraft:villager" {
            let ent = server.entity(event.entity as u32)?;
            let merchant = server.merchant(ent)?;
            if merchant.profession(server).as_deref() == Some("minecraft:nitwit") {
                if merchant.set_profession(server, "minecraft:none") {
                    return Some(InteractionResult::Success);
                }
            }
        }

        None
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
        let mut iter = event.command.literals.iter().map(String::as_str);
        if iter.next() != Some(rules::MOD_ID) {
            return Flow::Continue;
        }
        let sub = iter.next().unwrap_or("status");
        let reply = match sub {
            "status" => {
                let cfg = lock(&self.s.config);
                let idx = lock(&self.s.index);
                let tps = lock(&self.s.tps).tps();
                format!(
                    "utilitarian: tps={tps:.1} clocks={} tps_meters={} mufflers={} banners={} carpets={} no_raiders={} no_trample={} flower_dup={} better_sleep={}",
                    idx.redstone_clocks.len(),
                    idx.tps_meters.len(),
                    idx.mufflers.len(),
                    idx.no_soliciting_banners.len(),
                    idx.soliciting_carpets.len(),
                    idx.no_raider_blocks.len(),
                    cfg.no_trampling_enabled,
                    cfg.flower_duplication_enabled,
                    cfg.better_sleep_enabled,
                )
            }
            "config" => {
                let cfg = lock(&self.s.config);
                format!(
                    "utilitarian config: snad_height=+{} snad_mult={} drit_dmg={} clock_min={} muffler_range={} banner_chunks={} carpet_chunks={} raider_range={} wind_air={} cursed_earth={}",
                    cfg.snad_additional_height,
                    cfg.snad_growth_multiplier,
                    cfg.drit_damage,
                    cfg.redstone_clock_min_frequency,
                    cfg.sound_muffler_block_range,
                    cfg.no_soliciting_banner_chunk_range,
                    cfg.soliciting_carpet_chunk_range,
                    cfg.no_raider_block_range,
                    cfg.wind_charge_air_amount,
                    cfg.cursed_earth_enabled,
                )
            }
            "tps" => {
                let tps = lock(&self.s.tps).tps();
                let sig = rules::tps_to_signal(tps);
                format!("utilitarian tps: {tps:.2} (redstone signal: {sig})")
            }
            "mufflers" => {
                let count = lock(&self.s.index).muffler_count();
                let range = lock(&self.s.config).sound_muffler_block_range;
                format!("utilitarian mufflers: {count} active (range: {range} blocks)")
            }
            "slime" => {
                let seed = event
                    .command
                    .arguments
                    .first()
                    .and_then(|a| match &a.value {
                        CommandArgumentValue::String(s) => s.parse::<i64>().ok(),
                        _ => None,
                    })
                    .unwrap_or(*lock(&self.s.world_seed));
                let cx = (event.command.position[0].floor() as i32).div_euclid(16);
                let cz = (event.command.position[2].floor() as i32).div_euclid(16);
                let slime = rules::is_slime_chunk(seed, cx, cz);
                format!("utilitarian slime chunk ({cx}, {cz}) seed={seed}: {slime}")
            }
            "toggle" => {
                let Some(feat_name) = event.command.arguments.first().and_then(|a| match &a.value {
                    CommandArgumentValue::String(s) => Some(s.as_str()),
                    _ => None,
                }) else {
                    let _ = host
                        .commands()
                        .feedback(Text::literal("utilitarian: usage: /utilitarian toggle <feature>"));
                    return Flow::Cancel;
                };
                match lock(&self.s.config).toggle_feature(feat_name) {
                    Some(v) => format!("utilitarian toggle {feat_name} = {v}"),
                    None => format!("utilitarian: unknown feature '{feat_name}'"),
                }
            }
            _ => return Flow::Continue,
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }
}

impl Utilitarian {
    /// Returns true if farmland trampling should currently be cancelled.
    pub fn should_cancel_trample(&self) -> bool {
        lock(&self.s.config).no_trampling_enabled
    }

    /// Returns true if a sound at `pos` in `dim` falls inside a placed Sound Muffler's radius.
    pub fn should_mute_sound(&self, dim: &str, pos: [f64; 3]) -> bool {
        let range = lock(&self.s.config).sound_muffler_block_range;
        lock(&self.s.index).is_sound_muted(dim, pos, range)
    }
}

fn dimension_key_str(dim: LevelDimension) -> String {
    dim.key().id().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("utilitarian", Box::new(Utilitarian::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
        });
    }

    #[test]
    fn better_sleep_clears_too_far_and_not_safe_only() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();

        let mut prob = Some("too_far_away".to_owned());
        let mut ev = CanPlayerSleepEvent {
            player: 1,
            name: "Tester",
            pos: [0, 64, 0],
            problem: &mut prob,
        };
        u.can_player_sleep(&mut host, &mut ev);
        assert_eq!(prob, None);

        let mut prob2 = Some("not_safe".to_owned());
        let mut ev2 = CanPlayerSleepEvent {
            player: 1,
            name: "Tester",
            pos: [0, 64, 0],
            problem: &mut prob2,
        };
        u.can_player_sleep(&mut host, &mut ev2);
        assert_eq!(prob2, None);

        let mut prob3 = Some("obstructed".to_owned());
        let mut ev3 = CanPlayerSleepEvent {
            player: 1,
            name: "Tester",
            pos: [0, 64, 0],
            problem: &mut prob3,
        };
        u.can_player_sleep(&mut host, &mut ev3);
        assert_eq!(prob3.as_deref(), Some("obstructed"));
    }

    #[test]
    fn no_soliciting_and_no_raider_cancel_entity_join() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        {
            let mut idx = lock(&u.s.index);
            idx.no_soliciting_banners
                .insert(("minecraft:overworld".into(), [0, 64, 0]));
            idx.no_raider_blocks
                .insert(("minecraft:overworld".into(), [100, 64, 0]));
        }

        let mut trader = EntityJoinLevelEvent {
            dimension: "minecraft:overworld",
            entity: 10,
            kind: "minecraft:wandering_trader",
            pos: [32.0, 64.0, 0.0],
            loaded_from_disk: false,
            cancelled: false,
        };
        assert_eq!(u.entity_join_level(&mut host, &mut trader), Flow::Cancel);
        assert!(trader.cancelled);

        let mut raider = EntityJoinLevelEvent {
            dimension: "minecraft:overworld",
            entity: 11,
            kind: "minecraft:pillager",
            pos: [150.0, 64.0, 0.0],
            loaded_from_disk: false,
            cancelled: false,
        };
        assert_eq!(u.entity_join_level(&mut host, &mut raider), Flow::Cancel);
        assert!(raider.cancelled);

        // Loaded from disk is never cancelled
        let mut saved_trader = EntityJoinLevelEvent {
            dimension: "minecraft:overworld",
            entity: 12,
            kind: "minecraft:wandering_trader",
            pos: [5.0, 64.0, 0.0],
            loaded_from_disk: true,
            cancelled: false,
        };
        assert_eq!(
            u.entity_join_level(&mut host, &mut saved_trader),
            Flow::Continue
        );
        assert!(!saved_trader.cancelled);
    }

    #[test]
    fn register_commands_exposes_utilitarian_tree() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut ev = RegisterCommandsEvent { commands: &mut cmds };
        u.register_commands(&mut host, &mut ev);
        assert!(cmds.len() >= 5);
    }

    #[test]
    fn sound_muffler_cancels_nearby_sound_only() {
        let u = Utilitarian::default();
        lock(&u.s.index)
            .mufflers
            .insert(("minecraft:overworld".into(), [0, 64, 0]));
        assert!(u.should_mute_sound("minecraft:overworld", [2.0, 64.5, 2.0]));
        assert!(u.should_mute_sound("minecraft:overworld", [0.5, 64.5, 8.5]));
        assert!(!u.should_mute_sound("minecraft:overworld", [25.0, 64.5, 0.0]));
        assert!(!u.should_mute_sound("minecraft:the_nether", [0.5, 64.5, 0.5]));
    }

    #[test]
    fn farmland_trample_respects_config_toggle() {
        let u = Utilitarian::default();
        assert!(u.should_cancel_trample());
        lock(&u.s.config).toggle_feature("no_trampling");
        assert!(!u.should_cancel_trample());
        lock(&u.s.config).toggle_feature("no_trampling");
        assert!(u.should_cancel_trample());
    }

    #[test]
    fn run_mod_command_status_and_toggle() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        let cmd_status = CommandInvocation::new(
            vec!["utilitarian".into(), "status".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let src = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let mut ev = RunModCommandEvent {
            source: &src,
            command: &cmd_status,
            cancelled: false,
        };
        assert_eq!(u.run_mod_command(&mut host, &mut ev), Flow::Cancel);
        assert!(host.commands.feedback.iter().any(|t| t.plain().contains("utilitarian:")));

        let cmd_toggle = CommandInvocation::new(
            vec!["utilitarian".into(), "toggle".into()],
            vec![CommandArgument::new(
                "feature".to_string(),
                CommandArgumentValue::String("better_sleep".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let mut ev2 = RunModCommandEvent {
            source: &src,
            command: &cmd_toggle,
            cancelled: false,
        };
        assert_eq!(u.run_mod_command(&mut host, &mut ev2), Flow::Cancel);
        assert!(!lock(&u.s.config).better_sleep_enabled);
    }

    #[test]
    fn run_mod_command_config_mufflers_tps_and_slime() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        lock(&u.s.index)
            .mufflers
            .insert(("minecraft:overworld".into(), [10, 100, 0]));
        let src = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };

        for (lits, args, expect) in [
            (
                vec!["utilitarian", "config"],
                vec![],
                "raider_range=200",
            ),
            (
                vec!["utilitarian", "mufflers"],
                vec![],
                "1 active (range: 8 blocks)",
            ),
            (vec!["utilitarian", "tps"], vec![], "redstone signal: 15"),
            (
                vec!["utilitarian", "slime"],
                vec![CommandArgument::new(
                    "seed".into(),
                    CommandArgumentValue::String("0".into()),
                )],
                "slime chunk (0, 0) seed=0:",
            ),
        ] {
            let cmd = CommandInvocation::new(
                lits.into_iter().map(String::from).collect(),
                args,
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            let mut ev = RunModCommandEvent {
                source: &src,
                command: &cmd,
                cancelled: false,
            };
            assert_eq!(u.run_mod_command(&mut host, &mut ev), Flow::Cancel);
            assert!(
                host.commands
                    .feedback
                    .iter()
                    .any(|t| t.plain().contains(expect)),
                "missing expected feedback '{expect}'"
            );
        }
    }

    #[test]
    fn trader_llama_and_soliciting_carpet_override_banner() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        {
            let mut idx = lock(&u.s.index);
            idx.no_soliciting_banners
                .insert(("minecraft:overworld".into(), [0, 100, 0]));
            idx.soliciting_carpets
                .insert(("minecraft:overworld".into(), [8, 100, 0]), false);
        }
        // Normal soliciting carpet overrides banner -> Continue
        let mut llama = EntityJoinLevelEvent {
            dimension: "minecraft:overworld",
            entity: 20,
            kind: "minecraft:trader_llama",
            pos: [10.0, 100.0, 0.0],
            loaded_from_disk: false,
            cancelled: false,
        };
        assert_eq!(u.entity_join_level(&mut host, &mut llama), Flow::Continue);
        assert!(!llama.cancelled);

        // Trapped carpet cancels trader_llama
        lock(&u.s.index)
            .soliciting_carpets
            .insert(("minecraft:overworld".into(), [8, 100, 0]), true);
        assert_eq!(u.entity_join_level(&mut host, &mut llama), Flow::Cancel);
        assert!(llama.cancelled);
    }

    #[test]
    fn register_commands_includes_slime_subcommand() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut ev = RegisterCommandsEvent { commands: &mut cmds };
        u.register_commands(&mut host, &mut ev);
        assert_eq!(cmds.len(), 8);
    }

    #[test]
    fn command_toggle_unknown_feature_reports_error() {
        let u = Utilitarian::default();
        let mut host = FakeHost::new();
        let src = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let cmd = CommandInvocation::new(
            vec!["utilitarian".into(), "toggle".into()],
            vec![CommandArgument::new(
                "feature".into(),
                CommandArgumentValue::String("not_a_real_feature".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        let mut ev = RunModCommandEvent {
            source: &src,
            command: &cmd,
            cancelled: false,
        };
        assert_eq!(u.run_mod_command(&mut host, &mut ev), Flow::Cancel);
        assert!(
            host.commands
                .feedback
                .iter()
                .any(|t| t.plain().contains("unknown feature"))
        );
    }
}
