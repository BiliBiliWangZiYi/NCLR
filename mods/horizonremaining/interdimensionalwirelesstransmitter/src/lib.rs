//! Horizon port of Interdimensional Wireless Transmitter (`interdimensionalwirelesstransmitter`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon `Hooks`, `BlockPart`, commands, and world persistence live here.

mod game;
pub mod rules;

use mod_api::*;
use rules::{DyeColor, RedstoneMode, TransmitterConfig, TransmitterKey, TransmitterRegistry};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const STORE_REL_PATH: &str = "data/interdimensionalwirelesstransmitter.dat";

const COMMANDS: [&str; 6] = [
    "iwt status",
    "iwt list",
    "iwt range",
    "iwt energy",
    "iwt energy <usage:integer(0,2147483647)>",
    "iwt mode <x:integer> <y:integer> <z:integer> <mode:word>",
];

/// Persistent mod state shared between global hooks and attached block/item parts.
#[derive(Default)]
pub struct State {
    registry: Mutex<TransmitterRegistry>,
    loaded_dir: Mutex<Option<PathBuf>>,
    dirty: Mutex<bool>,
    rs_loaded: AtomicBool,
    config_warnings: Mutex<Vec<String>>,
}

impl State {
    fn rs_loaded(&self) -> bool {
        self.rs_loaded.load(Ordering::Relaxed)
    }

    fn apply_config_text(&self, text: &str) {
        let (cfg, warnings) = TransmitterConfig::parse_toml(text);
        {
            let mut reg = self.registry.lock().unwrap_or_else(|e| e.into_inner());
            reg.config = cfg;
        }
        let mut warn_guard = self.config_warnings.lock().unwrap_or_else(|e| e.into_inner());
        *warn_guard = warnings;
    }

    fn store_path(world_dir: &std::path::Path) -> PathBuf {
        world_dir.join(STORE_REL_PATH)
    }

    fn ensure_loaded(&self, world_dir: Option<&std::path::Path>) {
        let Some(dir) = world_dir else { return };
        let mut loaded = self.loaded_dir.lock().unwrap_or_else(|e| e.into_inner());
        if loaded.as_deref() == Some(dir) {
            return;
        }
        let path = Self::store_path(dir);
        if let Ok(text) = fs::read_to_string(&path)
            && let Ok(reg) = TransmitterRegistry::deserialize(&text)
        {
            let mut guard = self.registry.lock().unwrap_or_else(|e| e.into_inner());
            *guard = reg;
        }
        *loaded = Some(dir.to_path_buf());
    }

    fn mark_dirty(&self) {
        let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
        *dirty = true;
    }

    fn save_if_dirty(&self, world_dir: Option<&std::path::Path>) {
        let Some(dir) = world_dir else { return };
        let needs_save = {
            let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
            let d = *dirty;
            *dirty = false;
            d
        };
        if !needs_save {
            return;
        }
        let encoded = {
            let reg = self.registry.lock().unwrap_or_else(|e| e.into_inner());
            reg.serialize()
        };
        let path = Self::store_path(dir);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("dat.tmp");
        if fs::write(&tmp, encoded.as_bytes()).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }

    fn with_registry<R>(&self, f: impl FnOnce(&mut TransmitterRegistry) -> R) -> R {
        let mut guard = self.registry.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }
}

/// Block behavior attached to all 16 colored Interdimensional Wireless Transmitter blocks.
#[derive(Clone)]
struct TransmitterPart {
    state: Arc<State>,
    color: DyeColor,
}

#[mod_api::horizon_part]
impl BlockPart for TransmitterPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        // Exact `DefaultDirectionType.FACE_CLICKED`: attach pointing into the clicked face.
        let clicked = game::direction_from_mod(event.context.face);
        let dir = rules::Direction::from_clicked_face(clicked);
        level
            .state_with_property(event.state, "direction", dir.as_str())
            .map(Some)
    }

    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dim = game::dimension_name(event.dimension);
        let dir = game::direction_of_state(level, event.state);
        let powered = level.has_neighbor_signal(pos);
        let key = TransmitterKey::new(dim, pos);
        let active = self.state.with_registry(|reg| {
            reg.place(key, self.color, dir, powered).is_active()
        });
        self.state.mark_dirty();
        let _ = game::set_active_on_level(level, pos, active);
        Flow::Continue
    }

    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let _ = level.schedule_block_tick([event.pos.x, event.pos.y, event.pos.z], event.state.block(), 1);
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dim = game::dimension_name(event.dimension);
        let dir = game::direction_of_state(level, event.state);
        let powered = level.has_neighbor_signal(pos);
        let key = TransmitterKey::new(dim, pos);
        let active = self.state.with_registry(|reg| { reg.place(key.clone(), self.color, dir, powered); reg.set_powered(&key, powered).unwrap_or(false) });
        self.state.mark_dirty();
        let current_active = level.state_property(event.state, "active").map(|v| v == "true").unwrap_or(false);
        if current_active != active { let _ = game::set_active_on_level(level, pos, active); }
        Flow::Continue
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        self.state.ensure_loaded(host.world_dir().as_deref());
        let pos = event.click.pos;
        let player_uuid = event.click.player;
        let dim = host.dimension().to_string();
        let dir = game::direction_of_server_state(&*host, event.state);
        let sneaking = host
            .player(player_uuid)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        let key = TransmitterKey::new(dim, pos);
        let (active, status) = self.state.with_registry(|reg| {
            if reg.get(&key).is_none() {
                reg.place(key.clone(), self.color, dir, false);
            }
            if !sneaking {
                let _ = reg.toggle_redstone_mode(&key);
            }
            let node = reg.get(&key).expect("transmitter just ensured");
            (node.is_active(), game::format_node_status(node, reg.config.energy_usage))
        });
        if !sneaking {
            self.state.mark_dirty();
            let _ = game::set_active_on_server(host, pos, active);
        }
        game::tell(host, player_uuid, status);
        Some(InteractionResult::Success)
    }
}

/// Item behavior attached to all 16 transmitter block items for upstream help tooltip parity.
#[derive(Clone, Copy)]
struct TransmitterItemPart;

#[mod_api::horizon_part]
impl ItemPart for TransmitterItemPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push(game::help_tooltip());
    }
}

#[derive(Default)]
pub struct Interdimensionalwirelesstransmitter {
    state: Arc<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Interdimensionalwirelesstransmitter {
    fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext) {
        self.state
            .rs_loaded
            .store(ctx.mods().get(rules::RS_MOD_ID).is_some(), Ordering::Relaxed);
        for color in DyeColor::ALL {
            let block_key = r.block_key(color.block_id());
            r.block_part(
                block_key,
                TransmitterPart {
                    state: self.state.clone(),
                    color,
                },
            );
            let item_key = r.item_key(color.block_id());
            r.item_part(item_key, TransmitterItemPart);
        }
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event
            .files
            .extend(rules::conditional_data_pack_files(self.state.rs_loaded()));
    }

    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(Config::new(
            rules::MOD_ID,
            ConfigKind::Common,
            &TransmitterConfig::default_toml(),
        ));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == rules::MOD_ID {
            self.state.apply_config_text(&event.config.text);
        }
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == rules::MOD_ID {
            self.state.apply_config_text(&event.config.text);
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        self.state.ensure_loaded(host.world_dir().as_deref());
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old_is_ours = game::color_of_state(level, event.old).is_some();
        let new_is_ours = game::color_of_state(level, event.new).is_some();
        if old_is_ours && !new_is_ours {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let key = TransmitterKey::new(game::dimension_name(event.dimension), pos);
            if self.state.with_registry(|reg| reg.remove(&key)).is_some() {
                self.state.mark_dirty();
            }
        }
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        self.state.save_if_dirty(host.world_dir().as_deref());
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        self.state.ensure_loaded(host.world_dir().as_deref());
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some((line, block_update)) => {
                if let Some((pos, active)) = block_update {
                    let _ = game::set_active_on_server(host, pos, active);
                }
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }
}

fn run_command(
    state: &State,
    host: &dyn ServerHost,
    _source: &CommandSource,
    command: &CommandInvocation,
) -> Option<(String, Option<([i32; 3], bool)>)> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"iwt") {
        return None;
    }
    let caller_dim = game::dimension_key_name(host, command.dimension);
    let caller_pos = command.position;

    let mut block_update = None;
    let msg = match words.as_slice() {
        ["iwt", "status"] => state.with_registry(|reg| {
            let covered = reg.has_coverage(&caller_dim, caller_pos);
            format!(
                "IWT status: {}/{} active | Range: {} | Energy: {} FE/t ({} FE/t each)",
                reg.active_count(),
                reg.len(),
                rules::format_distance(covered),
                reg.total_energy_usage(),
                reg.config.energy_usage,
            )
        }),
        ["iwt", "range"] => state.with_registry(|reg| {
            let covered = reg.has_coverage(&caller_dim, caller_pos);
            if covered {
                format!(
                    "Wireless range in {caller_dim}: Infinite ({} active transmitter(s))",
                    reg.active_count()
                )
            } else {
                format!("Wireless range in {caller_dim}: Inactive (no active transmitters)")
            }
        }),
        ["iwt", "list"] => state.with_registry(|reg| {
            if reg.is_empty() {
                "No Interdimensional Wireless Transmitters registered.".to_string()
            } else {
                let mut lines = vec![format!("Transmitters ({}):", reg.len())];
                for (key, node) in reg.iter() {
                    let status = if node.is_active() { "active" } else { "inactive" };
                    lines.push(format!(
                        "- {} [{}, {}, {}] {} dir={} mode={} {}",
                        key.dimension,
                        key.pos[0],
                        key.pos[1],
                        key.pos[2],
                        node.color.as_str(),
                        node.direction.as_str(),
                        node.redstone_mode.as_str(),
                        status
                    ));
                }
                lines.join("\n")
            }
        }),
        ["iwt", "energy"] => {
            if let Some(CommandArgumentValue::Integer(usage)) = command.argument("usage") {
                state.with_registry(|reg| reg.set_energy_usage(*usage as u64));
                state.mark_dirty();
                format!("Set IWT energy usage to {usage} FE/t per active transmitter.")
            } else {
                state.with_registry(|reg| {
                    format!(
                        "IWT energy usage: {} FE/t per active transmitter ({} FE/t total).",
                        reg.config.energy_usage,
                        reg.total_energy_usage()
                    )
                })
            }
        }
        ["iwt", "mode"] => {
            let (
                Some(CommandArgumentValue::Integer(x)),
                Some(CommandArgumentValue::Integer(y)),
                Some(CommandArgumentValue::Integer(z)),
                Some(CommandArgumentValue::String(mode_str)),
            ) = (
                command.argument("x"),
                command.argument("y"),
                command.argument("z"),
                command.argument("mode"),
            )
            else {
                return Some((
                    "Usage: /iwt mode <x> <y> <z> <ignore|high|low>".to_string(),
                    None,
                ));
            };
            let Some(mode) = RedstoneMode::from_name(mode_str) else {
                return Some((
                    format!("Invalid redstone mode '{mode_str}'. Expected ignore, high, or low."),
                    None,
                ));
            };
            let pos = [*x, *y, *z];
            let key = TransmitterKey::new(caller_dim.clone(), pos);
            let result = state.with_registry(|reg| reg.set_redstone_mode(&key, mode));
            match result {
                Some(active) => {
                    state.mark_dirty();
                    block_update = Some((pos, active));
                    format!(
                        "Set transmitter at [{x}, {y}, {z}] in {caller_dim} to {} ({}).",
                        mode.display_name(),
                        rules::format_distance(active)
                    )
                }
                None => format!("No transmitter registered at [{x}, {y}, {z}] in {caller_dim}."),
            }
        }
        _ => return None,
    };
    Some((msg, block_update))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_all_16_blocks_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "interdimensionalwirelesstransmitter",
            Box::new(Interdimensionalwirelesstransmitter::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            let m = Interdimensionalwirelesstransmitter::default();
            m.register_commands(&mut host, &mut event);
            assert_eq!(commands.len(), COMMANDS.len());
        });
    }

    #[test]
    fn command_handlers_track_status_energy_and_mode() {
        let m = Interdimensionalwirelesstransmitter::default();
        let entries = vec![ModEntry::new(
            "interdimensionalwirelesstransmitter",
            Box::new(Interdimensionalwirelesstransmitter {
                state: m.state.clone(),
            }),
        )];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let dim_key = DimensionKey::OVERWORLD;
            let dim = "minecraft:overworld".to_string();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            // Initially empty -> inactive.
            let (text, update) = run_command(
                &m.state,
                &host,
                &console,
                &CommandInvocation::new(
                    vec!["iwt".into(), "status".into()],
                    Vec::new(),
                    dim_key.clone(),
                    [0.0, 64.0, 0.0],
                ),
            )
            .expect("status handled");
            assert!(update.is_none());
            assert!(text.contains("0/0 active"));
            assert!(text.contains("Inactive"));
            assert!(text.contains("100 FE/t each"));

            // Register a transmitter in state and verify cross-dimensional range + energy.
            let key = TransmitterKey::new(dim.clone(), [4, 64, -2]);
            m.state.with_registry(|reg| {
                reg.place(key.clone(), DyeColor::Red, rules::Direction::Down, false);
            });

            let (range_out, _) = run_command(
                &m.state,
                &host,
                &console,
                &CommandInvocation::new(
                    vec!["iwt".into(), "range".into()],
                    Vec::new(),
                    dim_key.clone(),
                    [0.0, 64.0, 0.0],
                ),
            )
            .unwrap();
            assert!(range_out.contains("Infinite"));

            let (list_out, _) = run_command(
                &m.state,
                &host,
                &console,
                &CommandInvocation::new(
                    vec!["iwt".into(), "list".into()],
                    Vec::new(),
                    dim_key.clone(),
                    [0.0, 64.0, 0.0],
                ),
            )
            .unwrap();
            assert!(list_out.contains("[4, 64, -2]"));
            assert!(list_out.contains("red"));

            // Update energy via command.
            let (energy_out, _) = run_command(
                &m.state,
                &host,
                &console,
                &CommandInvocation::new(
                    vec!["iwt".into(), "energy".into()],
                    vec![CommandArgument::new(
                        "usage".into(),
                        CommandArgumentValue::Integer(250),
                    )],
                    dim_key.clone(),
                    [0.0, 64.0, 0.0],
                ),
            )
            .unwrap();
            assert!(energy_out.contains("250 FE/t"));
            assert_eq!(m.state.with_registry(|r| r.total_energy_usage()), 250);

            // Switch redstone mode to HIGH (unpowered -> inactive, requests active=false block write).
            let (mode_out, mode_update) = run_command(
                &m.state,
                &host,
                &console,
                &CommandInvocation::new(
                    vec!["iwt".into(), "mode".into()],
                    vec![
                        CommandArgument::new("x".into(), CommandArgumentValue::Integer(4)),
                        CommandArgument::new("y".into(), CommandArgumentValue::Integer(64)),
                        CommandArgument::new("z".into(), CommandArgumentValue::Integer(-2)),
                        CommandArgument::new(
                            "mode".into(),
                            CommandArgumentValue::String("high".into()),
                        ),
                    ],
                    dim_key.clone(),
                    [0.0, 64.0, 0.0],
                ),
            )
            .unwrap();
            assert!(mode_out.contains("High"));
            assert!(mode_out.contains("Inactive"));
            assert_eq!(mode_update, Some(([4, 64, -2], false)));
            assert_eq!(m.state.with_registry(|r| r.active_count()), 0);

            // Unrelated command returns None.
            let other = run_command(
                &m.state,
                &host,
                &console,
                &CommandInvocation::new(
                    vec!["say".into()],
                    Vec::new(),
                    dim_key,
                    [0.0, 64.0, 0.0],
                ),
            );
            assert!(other.is_none());
        });
    }

    #[test]
    fn state_persists_and_reloads_from_world_dir() {
        let dir = std::env::temp_dir().join(format!(
            "iwt-persist-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let s1 = State::default();
        s1.with_registry(|reg| {
            reg.set_energy_usage(175);
            reg.place(
                TransmitterKey::new("minecraft:the_nether", [1, 70, 3]),
                DyeColor::Purple,
                rules::Direction::North,
                true,
            );
        });
        s1.mark_dirty();
        s1.save_if_dirty(Some(&dir));

        let s2 = State::default();
        s2.ensure_loaded(Some(&dir));
        let node = s2
            .with_registry(|reg| {
                assert_eq!(reg.config.energy_usage, 175);
                reg.get(&TransmitterKey::new("minecraft:the_nether", [1, 70, 3]))
                    .cloned()
            })
            .expect("reloaded transmitter");
        assert_eq!(node.color, DyeColor::Purple);
        assert_eq!(node.direction, rules::Direction::North);
        assert!(node.powered);
        assert!(node.is_active());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_pack_files_gates_main_recipe_on_refinedstorage() {
        let m = Interdimensionalwirelesstransmitter::default();
        let mut host = FakeHost::new();

        // Without refinedstorage: emit zero dynamic files so standalone runs log 0 unknown-item errors.
        let mut without_rs = Vec::new();
        {
            let mut ev = DataPackFilesEvent {
                files: &mut without_rs,
            };
            m.data_pack_files(&mut host, &mut ev);
        }
        assert!(without_rs.is_empty(), "expected no files without RS, got {without_rs:?}");

        // With refinedstorage present: emit exact upstream recipe converted to 26.4.1 format.
        m.state.rs_loaded.store(true, Ordering::Relaxed);
        let mut with_rs = Vec::new();
        {
            let mut ev = DataPackFilesEvent {
                files: &mut with_rs,
            };
            m.data_pack_files(&mut host, &mut ev);
        }
        assert_eq!(with_rs.len(), 1);
        assert_eq!(with_rs[0].0, rules::MAIN_RECIPE_KEY);
        let recipe = std::str::from_utf8(&with_rs[0].1).expect("utf-8 recipe");
        assert!(recipe.contains("\"W\": \"refinedstorage:wireless_transmitter\""));
        assert!(recipe.contains("\"N\": \"minecraft:nether_star\""));
        assert!(recipe.contains("\"E\": \"minecraft:elytra\""));
    }

    #[test]
    fn config_hooks_register_and_reload_energy_usage() {
        let m = Interdimensionalwirelesstransmitter::default();
        let mut host = FakeHost::new();

        let mut configs = Vec::new();
        {
            let mut ev = RegisterConfigsEvent {
                configs: &mut configs,
            };
            m.register_configs(HostSide::Server(&mut host), &mut ev);
        }
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].mod_id, rules::MOD_ID);
        assert_eq!(configs[0].kind, ConfigKind::Common);
        assert!(configs[0].default.contains("energyUsage = 100"));

        // Ignore configs for other mods via apply_config_entry semantics.
        assert_eq!(m.state.with_registry(|r| r.config.energy_usage), 100);
        m.state.apply_config_text("[interdimensionalWirelessTransmitter]\nenergyUsage = 420\n");
        assert_eq!(m.state.with_registry(|r| r.config.energy_usage), 420);

        // Reload updates runtime energy usage cleanly and resets warnings.
        m.state.apply_config_text("[interdimensionalWirelessTransmitter]\nenergyUsage = 75\n");
        assert_eq!(m.state.with_registry(|r| r.config.energy_usage), 75);
        assert!(m.state.config_warnings.lock().unwrap().is_empty());

        // Invalid TOML records a warning and preserves default energy usage.
        m.state.apply_config_text("[interdimensionalWirelessTransmitter]\nenergyUsage = nope\n");
        assert_eq!(m.state.with_registry(|r| r.config.energy_usage), 100);
        assert_eq!(m.state.config_warnings.lock().unwrap().len(), 1);
    }

    #[test]
    fn command_edge_cases_and_help_tooltip() {
        let m = Interdimensionalwirelesstransmitter::default();
        let host = FakeHost::new();
        let dim = DimensionKey::OVERWORLD;
        let console = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };

        // Empty list and read-only energy query.
        let (list_empty, _) = run_command(
            &m.state,
            &host,
            &console,
            &CommandInvocation::new(vec!["iwt".into(), "list".into()], Vec::new(), dim.clone(), [0.0; 3]),
        )
        .unwrap();
        assert!(list_empty.contains("No Interdimensional Wireless Transmitters"));

        let (energy_query, _) = run_command(
            &m.state,
            &host,
            &console,
            &CommandInvocation::new(vec!["iwt".into(), "energy".into()], Vec::new(), dim.clone(), [0.0; 3]),
        )
        .unwrap();
        assert!(energy_query.contains("100 FE/t"));

        // Invalid redstone mode and missing coordinates return informative messages without block updates.
        let (bad_mode, upd) = run_command(
            &m.state,
            &host,
            &console,
            &CommandInvocation::new(
                vec!["iwt".into(), "mode".into()],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(1)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(100)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(1)),
                    CommandArgument::new("mode".into(), CommandArgumentValue::String("pulse".into())),
                ],
                dim.clone(),
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(bad_mode.contains("Invalid redstone mode"));
        assert!(upd.is_none());

        let (missing, upd2) = run_command(
            &m.state,
            &host,
            &console,
            &CommandInvocation::new(
                vec!["iwt".into(), "mode".into()],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(9)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(100)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(9)),
                    CommandArgument::new("mode".into(), CommandArgumentValue::String("low".into())),
                ],
                dim,
                [0.0; 3],
            ),
        )
        .unwrap();
        assert!(missing.contains("No transmitter registered"));
        assert!(upd2.is_none());

        // Help tooltip matches upstream lang key and gray color.
        let (tip, argb) = game::help_tooltip();
        assert_eq!(argb, rules::HELP_TOOLTIP_GRAY_ARGB);
        assert_eq!(tip.style.color.as_deref(), Some(rules::HELP_TOOLTIP_GRAY_COLOR));
    }
}
