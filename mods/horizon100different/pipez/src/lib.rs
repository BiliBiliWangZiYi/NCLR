//! Horizon port of Pipez (`pipez`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue lives here and in `game.rs`.

pub mod rules;
mod game;

use game::lock;
use mod_api::*;
use rules::{
    Dir, FilterRule, PipeData, PipeKind, Upgrade, FILTER_DESTINATION_TOOL, PIPE_BLOCKS,
    UPGRADE_ITEMS,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const MAX_NETWORK_NODES: usize = 512;

/// Server-wide live state shared between global hooks and Parts.
#[derive(Default)]
pub struct State {
    /// Cached pipe records by `(dimension, pos)` -> `(block_id, PipeData)`.
    /// Authoritative persistence lives in each block entity's NBT (`pipez_data`).
    pipes: Mutex<HashMap<(String, [i32; 3]), (String, PipeData)>>,
    /// Per-player last destination selected with `pipez:filter_destination_tool`.
    destinations: Mutex<HashMap<u128, ([i32; 3], Dir)>>,
    /// Monotonic server tick counter for item speed intervals and deterministic RNG seed.
    tick: AtomicU64,
}

impl State {
    fn get_pipe(&self, dim: &str, pos: [i32; 3]) -> Option<(String, PipeData)> {
        lock(&self.pipes).get(&(dim.to_owned(), pos)).cloned()
    }

    fn set_pipe(&self, dim: &str, pos: [i32; 3], block_id: String, data: PipeData) {
        lock(&self.pipes).insert((dim.to_owned(), pos), (block_id, data));
    }

    fn pipe_counts(&self) -> (usize, usize) {
        let map = lock(&self.pipes);
        let pipes = map.len();
        let extracting = map
            .values()
            .map(|(_, d)| d.extracting.iter().filter(|&&e| e).count())
            .sum();
        (pipes, extracting)
    }
}

#[derive(Default)]
pub struct Pipez {
    state: Arc<State>,
}

/// Block interaction behavior for all 5 Pipez pipe blocks.
struct PipeBlockPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for PipeBlockPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.click.side != LogicalSide::Server {
            return None;
        }
        let stack = event.click.stack?;
        let held_id = game::stack_id(host, stack).to_owned();
        let pos = event.click.pos;
        let player_id = event.click.player;
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return None;
        };
        let block_id = game::block_id_at(host, level, pos)?;
        let face = game::dir_from_normal(event.click.hit.face);
        let sneaking = host
            .player(player_id)
            .and_then(|p| p.entity().is_shift_key_down(host))
            .unwrap_or(false);

        let mut data = load_or_init_pipe(&self.0, host, level, &dim, pos, &block_id);

        if game::is_wrench_item(host, stack.item(), &held_id) {
            let neighbor_pos = face.step(pos);
            let neighbor_block = game::block_id_at(host, level, neighbor_pos);
            let connects_pipe = neighbor_block
                .as_deref()
                .is_some_and(|nb| rules::PipeKind::blocks_can_connect(&block_id, nb));
            if let Some(tr) = rules::wrench_transition(
                sneaking,
                connects_pipe,
                data.extracting[face.index()],
                data.disconnected[face.index()],
            ) {
                data.extracting[face.index()] = tr.extracting;
                data.disconnected[face.index()] = tr.disconnected;
                save_pipe_state(&self.0, host, level, &dim, pos, &block_id, &data);
                refresh_pipe_properties(host, level, pos, &block_id, &data);
                if connects_pipe {
                    if let Some(nb_id) = neighbor_block {
                        let mut nb_data =
                            load_or_init_pipe(&self.0, host, level, &dim, neighbor_pos, &nb_id);
                        let opp = face.opposite();
                        nb_data.disconnected[opp.index()] = tr.disconnected;
                        if tr.disconnected {
                            nb_data.extracting[opp.index()] = false;
                        }
                        save_pipe_state(
                            &self.0,
                            host,
                            level,
                            &dim,
                            neighbor_pos,
                            &nb_id,
                            &nb_data,
                        );
                        refresh_pipe_properties(host, level, neighbor_pos, &nb_id, &nb_data);
                    }
                }
                let label = if tr.extracting {
                    "extracting"
                } else if tr.disconnected {
                    "disconnected"
                } else {
                    "connected"
                };
                game::tell(
                    host,
                    player_id,
                    format!("[Pipez] {} side set to {label}.", face.name()),
                );
                return Some(InteractionResult::Success);
            }
            return Some(InteractionResult::Pass);
        }

        if let Some(new_upg) = Upgrade::from_item_id(&held_id) {
            let old = data.upgrade.replace(new_upg);
            game::consume_item_if_survival(host, player_id, event.click.hand, stack);
            save_pipe_state(&self.0, host, level, &dim, pos, &block_id, &data);
            refresh_pipe_properties(host, level, pos, &block_id, &data);
            if let Some(prev) = old {
                if let Some(prev_stack) = game::make_stack(host, prev.item_id(), 1) {
                    let _ = game::give_or_drop_player(host, level, pos, player_id, prev_stack);
                }
            }
            game::tell(
                host,
                player_id,
                format!("[Pipez] Installed {} upgrade.", new_upg.name()),
            );
            return Some(InteractionResult::Success);
        }

        if held_id == FILTER_DESTINATION_TOOL {
            if let Some((dst_pos, dst_face)) = lock(&self.0.destinations).get(&player_id).copied() {
                if !Upgrade::can_change_filter(data.upgrade) {
                    game::tell(
                        host,
                        player_id,
                        "[Pipez] Requires Advanced Upgrade or higher to bind filter destination.",
                    );
                } else {
                    for cfg in &mut data.configs[face.index()] {
                        cfg.filters.push(FilterRule {
                            target: "*".into(),
                            invert: false,
                            exact_components: false,
                            destination: Some((dst_pos, dst_face)),
                        });
                    }
                    save_pipe_state(&self.0, host, level, &dim, pos, &block_id, &data);
                    game::tell(
                        host,
                        player_id,
                        format!(
                            "[Pipez] Bound destination ({},{},{}) {} to {} side.",
                            dst_pos[0],
                            dst_pos[1],
                            dst_pos[2],
                            dst_face.name(),
                            face.name()
                        ),
                    );
                }
                return Some(InteractionResult::Success);
            }
            game::tell(
                host,
                player_id,
                "[Pipez] No destination stored yet. Right-click a block face first.",
            );
            return Some(InteractionResult::Success);
        }

        None
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.click.side != LogicalSide::Server {
            return None;
        }
        let pos = event.click.pos;
        let player_id = event.click.player;
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            return None;
        };
        let block_id = game::block_id_at(host, level, pos)?;
        let face = game::dir_from_normal(event.click.hit.face);
        let data = load_or_init_pipe(&self.0, host, level, &dim, pos, &block_id);
        let ext = data.extracting[face.index()];
        let disc = data.disconnected[face.index()];
        let upg = data.upgrade.map_or("none", Upgrade::name);
        let summary = if let Some(cfg) = data.configs[face.index()].first() {
            format!(
                "rs={} dist={} filter={}({})",
                cfg.effective_redstone_mode(data.upgrade).name(),
                cfg.effective_distribution(data.upgrade).name(),
                cfg.effective_filter_mode(data.upgrade).name(),
                cfg.filters.len()
            )
        } else {
            String::new()
        };
        game::tell(
            host,
            player_id,
            format!(
                "[Pipez] {block_id} {} | ext={ext} disc={disc} upg={upg} {summary}",
                face.name()
            ),
        );
        Some(InteractionResult::Success)
    }
}

/// Ticking block entity behavior shared across all 5 Pipez pipe blocks.
struct PipeBlockEntityPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for PipeBlockEntityPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for PipeBlockEntityPart {
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let target = [event.pos.x, event.pos.y, event.pos.z];
        let mut map = lock(&self.0.pipes);
        map.retain(|(_, pos), _| *pos != target);
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if PIPE_BLOCKS.contains(&event.block) {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let dim = host.dimension().to_owned();
        let Some(level) = host.level(&dim) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let Some(block_id) = game::block_id_at(host, level, pos) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        if !PIPE_BLOCKS.contains(&block_id.as_str()) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }

        // Load from in-memory cache if modified by command/interaction, else restore from NBT.
        let mut data = match self.0.get_pipe(&dim, pos) {
            Some((_, cached)) => cached,
            None => game::read_pipe_nbt(&event.entity.nbt, &block_id),
        };
        let original = data.clone();

        let now = self.0.tick.load(Ordering::Relaxed);
        if now % 20 == 0 {
            refresh_pipe_properties(host, level, pos, &block_id, &data);
        }

        let powered = if data.has_any_extracting() {
            level.has_neighbor_signal(host, pos)
        } else {
            false
        };

        for side in Dir::ALL {
            if !data.extracting[side.index()] {
                continue;
            }
            let source_pos = side.step(pos);
            let source_access = side.opposite();
            let upgrade = data.upgrade;
            let kinds: Vec<PipeKind> = PipeKind::for_block(&block_id).to_vec();

            for kind in kinds {
                let speed = kind.speed(upgrade) as u64;
                if speed > 1 && now % speed != 0 {
                    continue;
                }
                let Some(cfg) = data.config(side, kind).cloned() else {
                    continue;
                };
                if !cfg.effective_redstone_mode(upgrade).should_work(powered) {
                    continue;
                }
                if !game::has_capability_for(
                    host,
                    level,
                    source_pos,
                    Some(game::to_api_dir(source_access)),
                    kind,
                ) {
                    continue;
                }

                // Collect connected pipe graph first to avoid borrowing `host` both mutably and immutably.
                let mut pipe_graph: HashMap<[i32; 3], String> = HashMap::new();
                let mut scan_q = std::collections::VecDeque::new();
                pipe_graph.insert(pos, block_id.clone());
                scan_q.push_back(pos);
                while let Some(cur) = scan_q.pop_front() {
                    if pipe_graph.len() >= MAX_NETWORK_NODES {
                        break;
                    }
                    for dir in Dir::ALL {
                        let nb = dir.step(cur);
                        if pipe_graph.contains_key(&nb) {
                            continue;
                        }
                        if let Some(nb_id) = game::block_id_at(host, level, nb) {
                            if PipeKind::block_accepts(&nb_id, kind) {
                                pipe_graph.insert(nb, nb_id);
                                scan_q.push_back(nb);
                            }
                        }
                    }
                }

                let state_ref = &self.0;
                let dim_ref = dim.as_str();
                let (dests, _) = rules::bfs_destinations(
                    pos,
                    side,
                    kind,
                    MAX_NETWORK_NODES,
                    |p| pipe_graph.get(&p).cloned(),
                    |p, d| {
                        state_ref
                            .get_pipe(dim_ref, p)
                            .is_some_and(|(_, pd)| pd.disconnected[d.index()])
                    },
                    |p, d| {
                        state_ref
                            .get_pipe(dim_ref, p)
                            .is_some_and(|(_, pd)| pd.extracting[d.index()])
                    },
                    |p, face, k| {
                        game::has_capability_for(host, level, p, Some(game::to_api_dir(face)), k)
                    },
                );
                if dests.is_empty() {
                    continue;
                }
                let dist_mode = cfg.effective_distribution(upgrade);
                let seed = now
                    .wrapping_mul(0x517C_C1B7_2722_0A95)
                    ^ (pos[0] as i64 as u64)
                    ^ ((pos[2] as i64 as u64) << 16)
                    ^ (side.index() as u64);
                let (order, next_rr) =
                    rules::order_destinations(&dests, dist_mode, cfg.rr_index, seed);
                let rate = kind.rate(upgrade);
                let fm = cfg.effective_filter_mode(upgrade);

                let (moved, resolved_rr) = match kind {
                    PipeKind::Item => game::transfer_items(
                        host,
                        level,
                        source_pos,
                        source_access,
                        rate,
                        upgrade,
                        dist_mode,
                        fm,
                        &cfg.filters,
                        &dests,
                        &order,
                        cfg.rr_index,
                    ),
                    PipeKind::Fluid => (
                        game::transfer_fluids(
                            host,
                            level,
                            source_pos,
                            source_access,
                            rate,
                            upgrade,
                            dist_mode,
                            fm,
                            &cfg.filters,
                            &dests,
                            &order,
                        ),
                        next_rr,
                    ),
                    PipeKind::Energy => (
                        game::transfer_energy(
                            host,
                            level,
                            source_pos,
                            source_access,
                            rate,
                            dist_mode,
                            &dests,
                            &order,
                        ),
                        next_rr,
                    ),
                    PipeKind::Gas => (0, cfg.rr_index),
                };

                if moved > 0 || resolved_rr != cfg.rr_index {
                    if let Some(live_cfg) = data.config_mut(side, kind) {
                        live_cfg.rr_index = resolved_rr;
                    }
                }
            }
        }

        // Persist updated data into cache and NBT.
        let changed = data != original || !event.entity.nbt.contains_key(&"pipez_data".into());
        self.0.set_pipe(&dim, pos, block_id, data.clone());
        if changed {
            game::write_pipe_nbt(&mut event.entity.nbt, &data);
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Filter destination tool: records a `(block_pos, face)` when used on a block.
struct DestinationToolPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for DestinationToolPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let face = game::dir_from_normal(event.hit.face);
        let pos = event.pos;
        lock(&self.0.destinations).insert(event.player, (pos, face));
        game::tell(
            host,
            event.player,
            format!(
                "[Pipez] Destination set to ({}, {}, {}) facing {}.",
                pos[0],
                pos[1],
                pos[2],
                face.name()
            ),
        );
        Some(InteractionResult::Success)
    }
}

/// Read pipe state from cache or block entity NBT, seeding the cache on first access.
fn load_or_init_pipe(
    state: &State,
    host: &dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    block_id: &str,
) -> PipeData {
    if let Some((_, cached)) = state.get_pipe(dim, pos) {
        return cached;
    }
    let data = host
        .block_entity(level, pos)
        .and_then(|be| be.data(host))
        .map(|nbt| game::read_pipe_nbt(&nbt, block_id))
        .unwrap_or_else(|| PipeData::new_for_block(block_id));
    state.set_pipe(dim, pos, block_id.to_owned(), data.clone());
    data
}

/// Save pipe state to cache and write into block entity NBT (if present).
fn save_pipe_state(
    state: &State,
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    block_id: &str,
    data: &PipeData,
) {
    state.set_pipe(dim, pos, block_id.to_owned(), data.clone());
    if let Some(be) = host.block_entity(level, pos) {
        let mut nbt = Compound::new();
        game::write_pipe_nbt(&mut nbt, data);
        let _ = be.merge_data(host, nbt);
    }
}

/// Recompute and apply the 6 arm booleans + `has_data` blockstate properties.
fn refresh_pipe_properties(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    block_id: &str,
    data: &PipeData,
) {
    let mut neighbor_connects = [false; 6];
    for dir in Dir::ALL {
        let npos = dir.step(pos);
        let connects_pipe = game::block_id_at(host, level, npos)
            .is_some_and(|nb| PipeKind::blocks_can_connect(block_id, &nb));
        let connects_cap = if connects_pipe {
            false
        } else {
            game::neighbor_has_any_cap(host, level, npos, dir.opposite(), block_id)
        };
        neighbor_connects[dir.index()] = connects_pipe || connects_cap;
    }
    let mask = rules::connection_mask(neighbor_connects, data.disconnected);
    for dir in Dir::ALL {
        game::set_bool_prop(host, pos, dir.name(), mask[dir.index()]);
    }
    game::set_bool_prop(host, pos, "has_data", data.has_data());
}

const COMMANDS: [&str; 9] = [
    "pipez status",
    "pipez rates <kind:word>",
    "pipez inspect <x:integer> <y:integer> <z:integer>",
    "pipez extract <x:integer> <y:integer> <z:integer> <side:word> <enabled:boolean>",
    "pipez upgrade <x:integer> <y:integer> <z:integer> <tier:word>",
    "pipez mode <x:integer> <y:integer> <z:integer> <side:word> <setting:word> <value:word>",
    "pipez filter_add <x:integer> <y:integer> <z:integer> <side:word> <item:id>",
    "pipez filter_tag <x:integer> <y:integer> <z:integer> <side:word> <tag:id>",
    "pipez filter_clear <x:integer> <y:integer> <z:integer> <side:word>",
];

fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name) {
        Some(CommandArgumentValue::Integer(v)) => Some(*v),
        _ => None,
    }
}

fn arg_str(cmd: &CommandInvocation, name: &str) -> Option<String> {
    match cmd.argument(name) {
        Some(CommandArgumentValue::String(s)) => Some(s.clone()),
        Some(CommandArgumentValue::Id(id)) => Some(id.to_string()),
        _ => None,
    }
}

fn arg_bool(cmd: &CommandInvocation, name: &str) -> Option<bool> {
    match cmd.argument(name) {
        Some(CommandArgumentValue::Boolean(b)) => Some(*b),
        _ => None,
    }
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"pipez") {
        return None;
    }
    let msg = match words.as_slice() {
        ["pipez", "status"] => {
            let (pipes, extracting) = state.pipe_counts();
            format!(
                "[Pipez] Loaded: {} blocks, {} items, {} tracked pipes ({} extracting sides).",
                PIPE_BLOCKS.len(),
                UPGRADE_ITEMS.len() + 2,
                pipes,
                extracting
            )
        }
        ["pipez", "rates"] => {
            let kind_str = arg_str(command, "kind").unwrap_or_else(|| "item".to_owned());
            match PipeKind::parse(&kind_str) {
                Some(kind) => rules::format_rates(kind),
                None => format!(
                    "[Pipez] Unknown pipe kind '{kind_str}'. Use item, fluid, energy, or gas."
                ),
            }
        }
        ["pipez", "inspect"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z)) =
                (arg_int(command, "x"), arg_int(command, "y"), arg_int(command, "z"))
            else {
                return Some("[Pipez] Invalid coordinates.".into());
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            let kind = PipeKind::for_block(&block_id)[0];
            let (_, net_size) = rules::bfs_destinations(
                pos,
                Dir::Down,
                kind,
                MAX_NETWORK_NODES,
                |p| {
                    game::block_id_at(host, level, p)
                        .filter(|id| PipeKind::block_accepts(id, kind))
                },
                |p, d| {
                    state
                        .get_pipe(&dim, p)
                        .is_some_and(|(_, pd)| pd.disconnected[d.index()])
                },
                |p, d| {
                    state
                        .get_pipe(&dim, p)
                        .is_some_and(|(_, pd)| pd.extracting[d.index()])
                },
                |_, _, _| false,
            );
            rules::format_inspect(pos, &block_id, &data, net_size)
        }
        ["pipez", "extract"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z), Some(side_s), Some(enabled)) = (
                arg_int(command, "x"),
                arg_int(command, "y"),
                arg_int(command, "z"),
                arg_str(command, "side"),
                arg_bool(command, "enabled"),
            ) else {
                return Some("[Pipez] Invalid arguments.".into());
            };
            let Some(side) = Dir::parse(&side_s) else {
                return Some(format!("[Pipez] Unknown side '{side_s}'."));
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let mut data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            data.extracting[side.index()] = enabled;
            if enabled {
                data.disconnected[side.index()] = false;
            }
            save_pipe_state(state, host, level, &dim, pos, &block_id, &data);
            refresh_pipe_properties(host, level, pos, &block_id, &data);
            format!(
                "[Pipez] ({x},{y},{z}) {} extracting={enabled}.",
                side.name()
            )
        }
        ["pipez", "upgrade"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z), Some(tier_s)) = (
                arg_int(command, "x"),
                arg_int(command, "y"),
                arg_int(command, "z"),
                arg_str(command, "tier"),
            ) else {
                return Some("[Pipez] Invalid arguments.".into());
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let new_upg = if tier_s.eq_ignore_ascii_case("none") {
                None
            } else {
                match Upgrade::parse(&tier_s) {
                    Some(u) => Some(u),
                    None => return Some(format!("[Pipez] Unknown upgrade tier '{tier_s}'.")),
                }
            };
            let mut data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            data.upgrade = new_upg;
            save_pipe_state(state, host, level, &dim, pos, &block_id, &data);
            refresh_pipe_properties(host, level, pos, &block_id, &data);
            format!(
                "[Pipez] ({x},{y},{z}) upgrade={}.",
                new_upg.map_or("none", Upgrade::name)
            )
        }
        ["pipez", "mode"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z), Some(side_s), Some(setting), Some(value)) = (
                arg_int(command, "x"),
                arg_int(command, "y"),
                arg_int(command, "z"),
                arg_str(command, "side"),
                arg_str(command, "setting"),
                arg_str(command, "value"),
            ) else {
                return Some("[Pipez] Invalid arguments.".into());
            };
            let Some(side) = Dir::parse(&side_s) else {
                return Some(format!("[Pipez] Unknown side '{side_s}'."));
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let mut data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            match game::apply_mode_setting(&mut data, side, &setting, &value) {
                Ok(ok_msg) => {
                    save_pipe_state(state, host, level, &dim, pos, &block_id, &data);
                    format!("[Pipez] {ok_msg}")
                }
                Err(err) => format!("[Pipez] {err}"),
            }
        }
        ["pipez", "filter_add"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z), Some(side_s), Some(item_id)) = (
                arg_int(command, "x"),
                arg_int(command, "y"),
                arg_int(command, "z"),
                arg_str(command, "side"),
                arg_str(command, "item"),
            ) else {
                return Some("[Pipez] Invalid arguments.".into());
            };
            let Some(side) = Dir::parse(&side_s) else {
                return Some(format!("[Pipez] Unknown side '{side_s}'."));
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let mut data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            if !Upgrade::can_change_filter(data.upgrade) {
                return Some("[Pipez] Requires Advanced Upgrade or higher to edit filters.".into());
            }
            for cfg in &mut data.configs[side.index()] {
                cfg.filters.push(FilterRule::item(item_id.clone()));
            }
            save_pipe_state(state, host, level, &dim, pos, &block_id, &data);
            format!("[Pipez] Added filter '{item_id}' on {} side.", side.name())
        }
        ["pipez", "filter_tag"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z), Some(side_s), Some(raw_tag)) = (
                arg_int(command, "x"),
                arg_int(command, "y"),
                arg_int(command, "z"),
                arg_str(command, "side"),
                arg_str(command, "tag"),
            ) else {
                return Some("[Pipez] Invalid arguments.".into());
            };
            let Some(side) = Dir::parse(&side_s) else {
                return Some(format!("[Pipez] Unknown side '{side_s}'."));
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let mut data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            if !Upgrade::can_change_filter(data.upgrade) {
                return Some("[Pipez] Requires Advanced Upgrade or higher to edit filters.".into());
            }
            let tag = if raw_tag.starts_with('#') {
                raw_tag
            } else {
                format!("#{raw_tag}")
            };
            for cfg in &mut data.configs[side.index()] {
                cfg.filters.push(FilterRule::item(tag.clone()));
            }
            save_pipe_state(state, host, level, &dim, pos, &block_id, &data);
            format!("[Pipez] Added tag filter '{tag}' on {} side.", side.name())
        }
        ["pipez", "filter_clear"] => {
            let dim = host.dimension().to_owned();
            let (Some(x), Some(y), Some(z), Some(side_s)) = (
                arg_int(command, "x"),
                arg_int(command, "y"),
                arg_int(command, "z"),
                arg_str(command, "side"),
            ) else {
                return Some("[Pipez] Invalid arguments.".into());
            };
            let Some(side) = Dir::parse(&side_s) else {
                return Some(format!("[Pipez] Unknown side '{side_s}'."));
            };
            let pos = [x, y, z];
            let Some(level) = host.level(&dim) else {
                return Some("[Pipez] Level unavailable.".into());
            };
            let Some(block_id) =
                game::block_id_at(host, level, pos).filter(|id| PIPE_BLOCKS.contains(&id.as_str()))
            else {
                return Some(format!("[Pipez] No pipe block at ({x},{y},{z})."));
            };
            let mut data = load_or_init_pipe(state, host, level, &dim, pos, &block_id);
            for cfg in &mut data.configs[side.index()] {
                cfg.filters.clear();
            }
            save_pipe_state(state, host, level, &dim, pos, &block_id, &data);
            format!("[Pipez] Cleared filters on {} side.", side.name())
        }
        _ => return None,
    };
    Some(msg)
}

#[mod_api::horizon_mod]
impl Hooks for Pipez {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let pipe_be = r.block_entity_type("pipe").blocks(&PIPE_BLOCKS).build();
        let _ = r.block_entity_part(&pipe_be, PipeBlockEntityPart(self.state.clone()));

        for block_id in PIPE_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, PipeBlockPart(self.state.clone()));
        }

        let tool_key = r.item_key(FILTER_DESTINATION_TOOL);
        r.item_part(tool_key, DestinationToolPart(self.state.clone()));
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            self.state.tick.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, host, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        lock(&self.state.pipes).clear();
        lock(&self.state.destinations).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};
    use rules::FilterMode;

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("pipez", Box::new(Pipez::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(PIPE_BLOCKS.len(), 5);
            assert_eq!(UPGRADE_ITEMS.len(), 5);
        });
    }

    #[test]
    fn commands_report_status_and_rates() {
        let pipez = Pipez::default();
        let mut host = FakeHost::new();
        let status_cmd = CommandInvocation::new(
            vec!["pipez".into(), "status".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 0.0, 0.0],
        );
        let msg = run_command(&pipez.state, &mut host, &status_cmd).unwrap();
        assert!(msg.contains("5 blocks"));
        assert!(msg.contains("7 items"));

        let rates_cmd = CommandInvocation::new(
            vec!["pipez".into(), "rates".into()],
            vec![CommandArgument::new(
                "kind".into(),
                CommandArgumentValue::String("energy".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 0.0, 0.0],
        );
        let msg = run_command(&pipez.state, &mut host, &rates_cmd).unwrap();
        assert!(msg.contains("256 FE/t"));
        assert!(msg.contains("131072 FE/t"));
    }

    #[test]
    fn mode_setting_respects_upgrade_gating() {
        let mut data = PipeData::new_for_block(rules::ITEM_PIPE);
        assert!(game::apply_mode_setting(&mut data, Dir::North, "redstone", "on_when_powered").is_err());
        assert!(game::apply_mode_setting(&mut data, Dir::North, "distribution", "round_robin").is_err());
        assert!(game::apply_mode_setting(&mut data, Dir::North, "filter_mode", "blacklist").is_err());

        data.upgrade = Some(Upgrade::Basic);
        assert!(game::apply_mode_setting(&mut data, Dir::North, "redstone", "on_when_powered").is_ok());
        assert!(game::apply_mode_setting(&mut data, Dir::North, "distribution", "round_robin").is_err());

        data.upgrade = Some(Upgrade::Improved);
        assert!(game::apply_mode_setting(&mut data, Dir::North, "distribution", "round_robin").is_ok());
        assert!(game::apply_mode_setting(&mut data, Dir::North, "filter_mode", "blacklist").is_err());

        data.upgrade = Some(Upgrade::Advanced);
        assert!(game::apply_mode_setting(&mut data, Dir::North, "filter_mode", "blacklist").is_ok());
        let cfg = data.config(Dir::North, PipeKind::Item).unwrap();
        assert_eq!(cfg.filter_mode, FilterMode::Blacklist);
    }

    #[test]
    fn pipe_nbt_round_trips_completely() {
        let mut data = PipeData::new_for_block(rules::UNIVERSAL_PIPE);
        data.extracting[Dir::Up.index()] = true;
        data.disconnected[Dir::West.index()] = true;
        data.upgrade = Some(Upgrade::Ultimate);
        let cfg = data.config_mut(Dir::Up, PipeKind::Item).unwrap();
        cfg.filter_mode = FilterMode::Blacklist;
        cfg.filters.push(FilterRule {
            target: "minecraft:cobblestone".into(),
            invert: false,
            exact_components: true,
            destination: Some(([10, 64, -5], Dir::Down)),
        });

        let mut nbt = Compound::new();
        game::write_pipe_nbt(&mut nbt, &data);
        let restored = game::read_pipe_nbt(&nbt, rules::UNIVERSAL_PIPE);
        assert_eq!(restored, data);
    }

    #[test]
    fn commands_use_typed_placeholders_and_accept_id_args() {
        for cmd in COMMANDS {
            let mut rest = cmd;
            while let Some(start) = rest.find('<') {
                let end = rest[start..].find('>').expect("unclosed command placeholder");
                let inner = &rest[start + 1..start + end];
                assert!(
                    inner.contains(':'),
                    "placeholder <{inner}> in '{cmd}' must be typed as <name:kind>"
                );
                rest = &rest[start + end + 1..];
            }
        }

        let id = Identifier::parse("minecraft:diamond").unwrap();
        let inv = CommandInvocation::new(
            vec!["pipez".into(), "filter_add".into()],
            vec![CommandArgument::new("item".into(), CommandArgumentValue::Id(id))],
            DimensionKey::OVERWORLD,
            [0.0, 0.0, 0.0],
        );
        assert_eq!(arg_str(&inv, "item").as_deref(), Some("minecraft:diamond"));

        let str_inv = CommandInvocation::new(
            vec!["pipez".into(), "filter_add".into()],
            vec![CommandArgument::new(
                "item".into(),
                CommandArgumentValue::String("minecraft:iron_ingot".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 0.0, 0.0],
        );
        assert_eq!(
            arg_str(&str_inv, "item").as_deref(),
            Some("minecraft:iron_ingot")
        );
    }

    #[test]
    fn rate_commands_cover_all_kinds_and_reject_unknown() {
        let pipez = Pipez::default();
        let mut host = FakeHost::new();
        for (kind, needle) in [
            ("item", "4 items/20t"),
            ("fluid", "10000 mB/t"),
            ("energy", "32768 FE/t"),
            ("gas", "40000 mB gas/t"),
        ] {
            let cmd = CommandInvocation::new(
                vec!["pipez".into(), "rates".into()],
                vec![CommandArgument::new(
                    "kind".into(),
                    CommandArgumentValue::String(kind.into()),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 0.0, 0.0],
            );
            let msg = run_command(&pipez.state, &mut host, &cmd).unwrap();
            assert!(msg.contains(needle), "expected '{needle}' in '{msg}'");
        }
        let bad = CommandInvocation::new(
            vec!["pipez".into(), "rates".into()],
            vec![CommandArgument::new(
                "kind".into(),
                CommandArgumentValue::String("plasma".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 0.0, 0.0],
        );
        assert!(run_command(&pipez.state, &mut host, &bad)
            .unwrap()
            .contains("Unknown pipe kind"));
    }

    #[test]
    fn server_stopped_clears_cached_pipes_and_destinations() {
        let pipez = Pipez::default();
        pipez.state.set_pipe(
            "minecraft:overworld",
            [1, 100, 2],
            rules::ITEM_PIPE.to_owned(),
            PipeData::new_for_block(rules::ITEM_PIPE),
        );
        lock(&pipez.state.destinations).insert(42, ([3, 100, 4], Dir::East));
        assert_eq!(pipez.state.pipe_counts().0, 1);

        let mut host = FakeHost::new();
        let mut ev = ServerStoppedEvent { dedicated: false };
        pipez.server_stopped(&mut host, &mut ev);
        assert_eq!(pipez.state.pipe_counts().0, 0);
        assert!(lock(&pipez.state.destinations).is_empty());
    }
}
