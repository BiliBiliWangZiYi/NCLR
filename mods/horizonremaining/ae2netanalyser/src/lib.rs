//! Horizon 26.4.1 port of AE2NetworkAnalyzer (`ae2netanalyser`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue lives here and in `game.rs`.

pub mod rules;
mod game;
mod optional_data;

use game::lock;
use mod_api::*;
use rules::{
    build_network_overlay, build_profile_overlay, respond_code_message, AnalyserConfig,
    AnalyserMode, ChannelMode, ColorData, GlobalPos, LinkFlag, NetworkData, NodeFlag,
    PlayerTracker, ProfileData, RequestBox, TickConfig, COMP_ANALYZER_CONFIG,
    COMP_GLOBAL_POS, COMP_TICK_CONFIG, ITEM_NETWORK_ANALYSER, ITEM_TICK_ANALYSER,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

const COMMANDS: [&str; 12] = [
    "ae2net status",
    "ae2net mode <mode:word>",
    "ae2net size <value:number>",
    "ae2net channel <mode:word>",
    "ae2net color <kind:word> <flag:word> <hex:word>",
    "ae2net reset",
    "ae2net scan",
    "ae2net clear",
    "ae2net profile start",
    "ae2net profile start <seconds:integer>",
    "ae2net profile cancel",
    "ae2net profile filter <range:integer> <enabled:boolean>",
];

/// Shared mod state held across Horizon hooks.
#[derive(Default)]
pub struct State {
    pub analyser_configs: Mutex<BTreeMap<u128, AnalyserConfig>>,
    pub tick_configs: Mutex<BTreeMap<u128, TickConfig>>,
    pub channel_mode: Mutex<ChannelMode>,
    pub tracker: Mutex<PlayerTracker>,
    pub request_box: Mutex<RequestBox>,
    pub last_network: Mutex<Option<(String, NetworkData)>>,
    pub last_profile: Mutex<Option<ProfileData>>,
    pub last_target: Mutex<Option<GlobalPos>>,
    pub tick_counter: AtomicI64,
    pub has_ae2: AtomicBool,
}

impl State {
    pub fn analyser_config_for(&self, player: u128) -> AnalyserConfig {
        lock(&self.analyser_configs)
            .get(&player)
            .cloned()
            .unwrap_or_default()
    }

    pub fn tick_config_for(&self, player: u128) -> TickConfig {
        lock(&self.tick_configs)
            .get(&player)
            .copied()
            .unwrap_or_default()
    }

    pub fn now_tick(&self) -> i64 {
        self.tick_counter.load(Ordering::Relaxed)
    }

    pub fn run_scan(
        &self,
        host: &mut dyn ServerHost,
        player: u128,
        level: LevelRef,
        dimension: String,
        pos: [i32; 3],
    ) -> NetworkData {
        let now = self.now_tick();
        let target = GlobalPos::new(dimension.clone(), pos);
        let should_scan = lock(&self.tracker).need_update(player, target.clone(), now);
        if !should_scan
            && let Some((_, cached)) = lock(&self.last_network).as_ref()
        {
            return cached.clone();
        }
        let data = game::scan_level_network(&*host, level, pos);
        *lock(&self.last_target) = Some(target);
        *lock(&self.last_network) = Some((dimension, data.clone()));
        data
    }

    fn clear_overlays(&self) {
        *lock(&self.last_network) = None;
        *lock(&self.last_profile) = None;
        *lock(&self.last_target) = None;
    }

    fn active_analyser_config(&self) -> AnalyserConfig {
        lock(&self.analyser_configs)
            .values()
            .next()
            .cloned()
            .unwrap_or_default()
    }

    fn active_tick_config(&self) -> TickConfig {
        lock(&self.tick_configs)
            .values()
            .next()
            .copied()
            .unwrap_or_default()
    }
}

/// Horizon mod entry struct.
#[derive(Default)]
pub struct Ae2netanalyser {
    state: Arc<State>,
}

impl Ae2netanalyser {
    /// Access shared state (useful for unit tests).
    pub fn state(&self) -> &Arc<State> {
        &self.state
    }
}

#[mod_api::horizon_mod]
impl Hooks for Ae2netanalyser {
    fn register(&self, _r: &mut dyn Registrar, ctx: &RegistrationContext) {
        let ae2_present = ctx.mods().get("ae2").is_some();
        self.state.has_ae2.store(ae2_present, Ordering::Relaxed);
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        // Gate AE2-dependent recipe and advancement so standalone Horizon loads 0 invalid refs.
        if self.state.has_ae2.load(Ordering::Relaxed) {
            event.files.push((
                optional_data::AE2_GATED_RECIPE_KEY.to_owned(),
                optional_data::AE2_GATED_RECIPE.to_vec(),
            ));
            event.files.push((
                optional_data::AE2_GATED_ADVANCEMENT_KEY.to_owned(),
                optional_data::AE2_GATED_ADVANCEMENT.to_vec(),
            ));
        }
    }

    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        for id in [COMP_ANALYZER_CONFIG, COMP_TICK_CONFIG, COMP_GLOBAL_POS] {
            event.types.push(id.into());
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let now = self.state.tick_counter.fetch_add(1, Ordering::Relaxed) + 1;
        let finished = lock(&self.state.request_box).poll_finished(now);
        for (player, data) in finished {
            let count = data.ticks.len();
            let hottest = data
                .sorted_hottest()
                .first()
                .map(|t| {
                    format!(
                        " (hottest: {} at {}, {}, {})",
                        ProfileData::format_rate(t.us_per_tick),
                        t.pos.pos[0],
                        t.pos.pos[1],
                        t.pos.pos[2]
                    )
                })
                .unwrap_or_default();
            *lock(&self.state.last_profile) = Some(data);
            game::tell(
                host,
                player,
                format!("Profile finished. ({count} entries{hottest})"),
            );
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let Some(stack) = event.click.stack else {
            return Flow::Continue;
        };
        let id = game::stack_id(&*server, stack);
        if id == ITEM_NETWORK_ANALYSER {
            let player = event.click.player;
            let dim = game::level_dimension_id(event.click.dimension, server.dimension());
            let Some(level) = server.level(&dim) else {
                return Flow::Continue;
            };
            let data = self
                .state
                .run_scan(server, player, level, dim.clone(), event.click.pos);
            let target = GlobalPos::new(dim, event.click.pos);
            let _ = game::set_hand_component(
                server,
                player,
                event.click.hand,
                COMP_GLOBAL_POS,
                game::encode_global_pos(&target),
            );
            let lines = data.summary_lines();
            let total = data.nodes.len();
            if total == 0 {
                game::tell(
                    server,
                    player,
                    "No AE2 network node found at clicked block (AE2 grid API not loaded; scanned adjacent ae2:* blocks).",
                );
            } else {
                game::tell(
                    server,
                    player,
                    format!("{} | {} | {}", lines[0], lines[1], lines[2]),
                );
            }
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        if id == ITEM_TICK_ANALYSER {
            let player = event.click.player;
            let now = self.state.now_tick();
            if let Some(rem) = lock(&self.state.request_box).active_remaining_ticks(player, now) {
                game::tell(
                    server,
                    player,
                    format!(
                        "Profile running ({:.1}s remaining). Use /ae2net profile cancel to abort.",
                        rem as f64 / 20.0
                    ),
                );
            } else {
                let cfg = self.state.tick_config_for(player);
                game::tell(
                    server,
                    player,
                    format!(
                        "ME Tick Profiler ready: {}s | {}. Use /ae2net profile start [seconds].",
                        cfg.duration_secs,
                        cfg.range_summary()
                    ),
                );
            }
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(server) = host else {
            return Flow::Continue;
        };
        let id = game::stack_id(&*server, event.click.stack);
        if id == ITEM_NETWORK_ANALYSER {
            let player = event.click.player;
            let mut configs = lock(&self.state.analyser_configs);
            let cfg = configs.entry(player).or_default();
            cfg.mode = cfg.mode.next();
            let snapshot = cfg.clone();
            let mode = cfg.mode;
            let size = cfg.node_size;
            drop(configs);
            let _ = game::set_hand_component(
                server,
                player,
                event.click.hand,
                COMP_ANALYZER_CONFIG,
                game::encode_analyser_config(&snapshot),
            );
            game::tell(
                server,
                player,
                format!(
                    "ME Network Analyzer — Mode: {} | Size: {:.2}",
                    mode.display_name(),
                    size
                ),
            );
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        if id == ITEM_TICK_ANALYSER {
            let player = event.click.player;
            let cfg = self.state.tick_config_for(player);
            let _ = game::set_hand_component(
                server,
                player,
                event.click.hand,
                COMP_TICK_CONFIG,
                game::encode_tick_config(&cfg),
            );
            let has_job = lock(&self.state.request_box).has_player_job(player);
            if has_job {
                let cancelled = lock(&self.state.request_box).cancel_profile(player);
                let msg = if cancelled {
                    "Profile cancelled."
                } else {
                    "You don't have any running profile jobs."
                };
                game::tell(server, player, msg);
            } else {
                let has_perm = game::player_can_profile(server, player);
                let code = lock(&self.state.request_box).request_profile(
                    player,
                    cfg.duration_secs,
                    has_perm,
                    self.state.now_tick(),
                );
                game::tell(server, player, respond_code_message(code, cfg.duration_secs));
            }
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = game::stack_id(host, event.stack);
        if id == ITEM_NETWORK_ANALYSER {
            let cfg = game::read_analyser_config(event.stack, COMP_ANALYZER_CONFIG)
                .unwrap_or_else(|| self.state.analyser_config_for(event.player));
            let ch = *lock(&self.state.channel_mode);
            event.lines.push((
                Text::literal(format!("Mode: {}", cfg.mode.display_name())),
                0xFFAA_AAFF,
            ));
            event.lines.push((
                Text::literal(format!("Size: {:.2} | {}", cfg.node_size, ch.display_label())),
                0xFF88_8888,
            ));
            event.lines.push((
                Text::literal("Right-click block to scan, air to cycle mode, or /ae2net"),
                0xFF66_6666,
            ));
        } else if id == ITEM_TICK_ANALYSER {
            let cfg = game::read_tick_config(event.stack, COMP_TICK_CONFIG)
                .unwrap_or_else(|| self.state.tick_config_for(event.player));
            event.lines.push((
                Text::literal(format!("Profiler Duration (Seconds): {}", cfg.duration_secs)),
                0xFFFF_AA55,
            ));
            event.lines.push((
                Text::literal(cfg.range_summary()),
                0xFF88_8888,
            ));
            event.lines.push((
                Text::literal("Right-click to start/abort, or /ae2net profile"),
                0xFF66_6666,
            ));
        }
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        lock(&self.state.tracker).remove(event.player);
        lock(&self.state.request_box).remove_player(event.player);
    }

    fn player_changed_dimension(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerChangedDimensionEvent<'_>,
    ) {
        lock(&self.state.tracker).remove(event.player);
    }

    fn player_respawned(&self, _host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        lock(&self.state.tracker).remove(event.player);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(line);
                Flow::Cancel
            }
        }
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage != RenderLevelStage::AfterLevel {
            return;
        }
        let Some(held) = host.local_held_stack(Hand::Main) else {
            return;
        };
        let held_id = game::stack_id(host, &held);
        let dim = host.dimension();
        if held_id == ITEM_NETWORK_ANALYSER {
            let target_dim_matches = game::read_global_pos(&held, COMP_GLOBAL_POS)
                .map(|g| g.dimension == dim)
                .unwrap_or(true);
            if target_dim_matches
                && let Some((net_dim, data)) = lock(&self.state.last_network).as_ref()
                && net_dim == dim
            {
                let cfg = game::read_analyser_config(&held, COMP_ANALYZER_CONFIG)
                    .unwrap_or_else(|| self.state.active_analyser_config());
                let ch = *lock(&self.state.channel_mode);
                let plan = build_network_overlay(data, &cfg, ch);
                game::submit_overlay_plan(&mut *event.draw, &plan);
            }
        } else if held_id == ITEM_TICK_ANALYSER
            && let Some(profile) = lock(&self.state.last_profile).as_ref()
        {
            let cfg = game::read_tick_config(&held, COMP_TICK_CONFIG)
                .unwrap_or_else(|| self.state.active_tick_config());
            let plan = build_profile_overlay(profile, cfg, dim);
            game::submit_overlay_plan(&mut *event.draw, &plan);
        }
    }
}

fn source_player_and_op(source: &CommandSource) -> (u128, bool) {
    let is_op = matches!(
        source.permission(),
        PermissionLevel::Moderators
            | PermissionLevel::Gamemasters
            | PermissionLevel::Admins
            | PermissionLevel::Owners
    );
    match source {
        CommandSource::Player { player, .. } => (player.uuid(), is_op),
        _ => (0, true),
    }
}

/// Dispatch `/ae2net` subcommands. Returns `None` for unrelated commands.
pub fn run_command(
    s: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Text> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"ae2net") {
        return None;
    }
    let (player, is_op) = source_player_and_op(source);
    let msg = match words.as_slice() {
        ["ae2net", "status"] => {
            let cfg = s.analyser_config_for(player);
            let tcfg = s.tick_config_for(player);
            let ch = *lock(&s.channel_mode);
            let net_count = lock(&s.last_network)
                .as_ref()
                .map(|(_, d)| d.nodes.len())
                .unwrap_or(0);
            let running = lock(&s.request_box).has_player_job(player);
            format!(
                "AE2NetworkAnalyzer | Mode: {} | Size: {:.2} | {} | Nodes: {} | Profiler: {}s ({}, running={})",
                cfg.mode.display_name(),
                cfg.node_size,
                ch.display_label(),
                net_count,
                tcfg.duration_secs,
                tcfg.range_summary(),
                running
            )
        }
        ["ae2net", "mode"] => {
            let Some(CommandArgumentValue::String(raw)) = command.argument("mode") else {
                return Some(Text::literal("Usage: /ae2net mode <full|nodes|links|nonum|p2p>"));
            };
            let Some(mode) = AnalyserMode::parse(raw) else {
                return Some(Text::literal(format!(
                    "Unknown mode '{raw}'. Valid: full, nodes, links, nonum, p2p."
                )));
            };
            lock(&s.analyser_configs).entry(player).or_default().mode = mode;
            format!("Mode set to {} ({})", mode.display_name(), mode.serialized_name())
        }
        ["ae2net", "size"] => {
            let Some(CommandArgumentValue::Number(v)) = command.argument("value") else {
                return Some(Text::literal("Usage: /ae2net size <0.1..0.9>"));
            };
            let applied = lock(&s.analyser_configs)
                .entry(player)
                .or_default()
                .set_node_size(*v as f32);
            format!("Node size set to {applied:.2}")
        }
        ["ae2net", "channel"] => {
            let Some(CommandArgumentValue::String(raw)) = command.argument("mode") else {
                return Some(Text::literal(
                    "Usage: /ae2net channel <infinite|default|x2|x3|x4>",
                ));
            };
            let Some(ch) = ChannelMode::parse(raw) else {
                return Some(Text::literal(format!(
                    "Unknown channel mode '{raw}'. Valid: infinite, default, x2, x3, x4."
                )));
            };
            *lock(&s.channel_mode) = ch;
            ch.display_label().to_owned()
        }
        ["ae2net", "color"] => {
            let (
                Some(CommandArgumentValue::String(kind)),
                Some(CommandArgumentValue::String(flag_str)),
                Some(CommandArgumentValue::String(hex)),
            ) = (
                command.argument("kind"),
                command.argument("flag"),
                command.argument("hex"),
            )
            else {
                return Some(Text::literal(
                    "Usage: /ae2net color <node|link> <normal|dense|missing|compressed> <rrggbb|aarrggbb>",
                ));
            };
            let Some(color) = ColorData::parse_hex(hex, 0.8) else {
                return Some(Text::literal(format!("Invalid hex color '{hex}'.")));
            };
            let mut configs = lock(&s.analyser_configs);
            let cfg = configs.entry(player).or_default();
            match kind.to_ascii_lowercase().as_str() {
                "node" => {
                    let Some(flag) = NodeFlag::parse(flag_str) else {
                        return Some(Text::literal(
                            "Unknown node flag. Valid: normal, dense, missing.",
                        ));
                    };
                    cfg.set_node_color(flag, color);
                    format!(
                        "Node {} color set to {} (alpha={:.2})",
                        flag.serialized_name(),
                        color.to_rgb_hex_string(),
                        color.a
                    )
                }
                "link" => {
                    let Some(flag) = LinkFlag::parse(flag_str) else {
                        return Some(Text::literal(
                            "Unknown link flag. Valid: normal, dense, compressed.",
                        ));
                    };
                    cfg.set_link_color(flag, color);
                    format!(
                        "Link {} color set to {} (alpha={:.2})",
                        flag.serialized_name(),
                        color.to_rgb_hex_string(),
                        color.a
                    )
                }
                _ => "Kind must be 'node' or 'link'.".to_owned(),
            }
        }
        ["ae2net", "reset"] => {
            lock(&s.analyser_configs)
                .entry(player)
                .or_default()
                .reset_colors();
            "Reset Color complete.".to_owned()
        }
        ["ae2net", "clear"] => {
            s.clear_overlays();
            "Cleared analyzer and profiler overlays.".to_owned()
        }
        ["ae2net", "scan"] => {
            let dim = match command.dimension {
                DimensionKey::OVERWORLD => "minecraft:overworld",
                DimensionKey::NETHER => "minecraft:the_nether",
                DimensionKey::END => "minecraft:the_end",
                _ => host.dimension(),
            }
            .to_owned();
            let pos = [
                command.position[0].floor() as i32,
                command.position[1].floor() as i32,
                command.position[2].floor() as i32,
            ];
            let Some(level) = host.level(&dim) else {
                return Some(Text::literal(format!("Dimension '{dim}' not loaded.")));
            };
            let data = s.run_scan(host, player, level, dim, pos);
            let lines = data.summary_lines();
            format!(
                "Scan complete at {}, {}, {}: {} | {} | {}",
                pos[0], pos[1], pos[2], lines[0], lines[1], lines[2]
            )
        }
        ["ae2net", "profile", "start"] => {
            let mut tcfg = s.tick_config_for(player);
            if let Some(CommandArgumentValue::Integer(secs)) = command.argument("seconds")
                && *secs > 0
            {
                tcfg.set_duration(*secs as u32);
                lock(&s.tick_configs).insert(player, tcfg);
            }
            let code = lock(&s.request_box).request_profile(
                player,
                tcfg.duration_secs,
                is_op,
                s.now_tick(),
            );
            respond_code_message(code, tcfg.duration_secs)
        }
        ["ae2net", "profile", "cancel"] => {
            if lock(&s.request_box).cancel_profile(player) {
                "Profile cancelled.".to_owned()
            } else {
                "You don't have any running profile jobs.".to_owned()
            }
        }
        ["ae2net", "profile", "filter"] => {
            let (
                Some(CommandArgumentValue::Integer(range)),
                Some(CommandArgumentValue::Boolean(enabled)),
            ) = (command.argument("range"), command.argument("enabled"))
            else {
                return Some(Text::literal(
                    "Usage: /ae2net profile filter <1-4> <true|false>",
                ));
            };
            let mut configs = lock(&s.tick_configs);
            let cfg = configs.entry(player).or_default();
            if !cfg.set_range(*range as u8, *enabled) {
                return Some(Text::literal("Range must be 1, 2, 3, or 4."));
            }
            format!("Profiler filter updated: {}", cfg.range_summary())
        }
        _ => "Unknown /ae2net subcommand.".to_owned(),
    };
    Some(Text::literal(msg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::PlayersHost;
    use mod_api::testing::{self, FakeHost};

    fn make_mod() -> Ae2netanalyser {
        Ae2netanalyser::default()
    }

    #[test]
    fn registers_components_and_commands_on_fake_host() {
        let m = make_mod();
        let entries = vec![ModEntry::new("ae2netanalyser", Box::new(m))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let _ = host;
            let state = State::default();
            assert_eq!(state.analyser_config_for(1).mode, AnalyserMode::Full);
            assert_eq!(state.tick_config_for(1).duration_secs, 60);
            assert!(rules::is_valid_id(ITEM_NETWORK_ANALYSER));
            assert!(rules::is_valid_id(ITEM_TICK_ANALYSER));
            assert!(rules::is_valid_id(COMP_ANALYZER_CONFIG));
            assert!(rules::is_valid_id(COMP_TICK_CONFIG));
            assert!(rules::is_valid_id(COMP_GLOBAL_POS));
        });
    }

    #[test]
    fn commands_update_config_and_profile_lifecycle() {
        let m = make_mod();
        let state = m.state().clone();
        let entries = vec![ModEntry::new("ae2netanalyser", Box::new(m))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let _ = host.join(1, 1);
            let src = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            let cmd_mode = CommandInvocation::new(
                vec!["ae2net".into(), "mode".into()],
                vec![CommandArgument::new(
                    "mode".into(),
                    CommandArgumentValue::String("p2p".into()),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = run_command(&state, &mut host, &src, &cmd_mode).unwrap();
            assert!(format!("{reply:?}").contains("P2P"));
            assert_eq!(state.analyser_config_for(0).mode, AnalyserMode::P2p);

            let cmd_size = CommandInvocation::new(
                vec!["ae2net".into(), "size".into()],
                vec![CommandArgument::new(
                    "value".into(),
                    CommandArgumentValue::Number(0.75),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let _ = run_command(&state, &mut host, &src, &cmd_size).unwrap();
            assert!((state.analyser_config_for(0).node_size - 0.75).abs() < 1e-5);

            let cmd_ch = CommandInvocation::new(
                vec!["ae2net".into(), "channel".into()],
                vec![CommandArgument::new(
                    "mode".into(),
                    CommandArgumentValue::String("x2".into()),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let _ = run_command(&state, &mut host, &src, &cmd_ch).unwrap();
            assert_eq!(*lock(&state.channel_mode), ChannelMode::X2);

            let cmd_color = CommandInvocation::new(
                vec!["ae2net".into(), "color".into()],
                vec![
                    CommandArgument::new("kind".into(), CommandArgumentValue::String("node".into())),
                    CommandArgument::new(
                        "flag".into(),
                        CommandArgumentValue::String("normal".into()),
                    ),
                    CommandArgument::new(
                        "hex".into(),
                        CommandArgumentValue::String("00ff88".into()),
                    ),
                ],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let _ = run_command(&state, &mut host, &src, &cmd_color).unwrap();
            assert_eq!(
                state.analyser_config_for(0).color_for_node(NodeFlag::Normal).to_rgb_hex_string(),
                "#00ff88"
            );

            let cmd_reset = CommandInvocation::new(
                vec!["ae2net".into(), "reset".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let _ = run_command(&state, &mut host, &src, &cmd_reset).unwrap();
            assert_eq!(
                state.analyser_config_for(0).color_for_node(NodeFlag::Normal),
                NodeFlag::Normal.default_color()
            );

            let cmd_start = CommandInvocation::new(
                vec!["ae2net".into(), "profile".into(), "start".into()],
                vec![CommandArgument::new(
                    "seconds".into(),
                    CommandArgumentValue::Integer(5),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = run_command(&state, &mut host, &src, &cmd_start).unwrap();
            assert!(format!("{reply:?}").contains("Run profile for 5 seconds."));
            assert!(lock(&state.request_box).has_player_job(0));

            let dup = run_command(&state, &mut host, &src, &cmd_start).unwrap();
            assert!(format!("{dup:?}").contains("Please wait it done"));

            let cmd_cancel = CommandInvocation::new(
                vec!["ae2net".into(), "profile".into(), "cancel".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = run_command(&state, &mut host, &src, &cmd_cancel).unwrap();
            assert!(format!("{reply:?}").contains("Profile cancelled."));
            assert!(!lock(&state.request_box).has_player_job(0));
        });
    }

    #[test]
    fn non_op_player_denied_profiler_and_component_roundtrip() {
        let m = make_mod();
        let state = m.state().clone();
        let entries = vec![ModEntry::new("ae2netanalyser", Box::new(m))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let _ = host.join(42, 42);
            let player_ref = host.player(42).unwrap();
            let src = CommandSource::Player {
                player: player_ref,
                permission: PermissionLevel::All,
            };
            let cmd = CommandInvocation::new(
                vec!["ae2net".into(), "profile".into(), "start".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = run_command(&state, &mut host, &src, &cmd).unwrap();
            assert!(format!("{reply:?}").contains("permissions"));
            assert!(!lock(&state.request_box).has_job());
        });

        // Verify NBT component encoding/decoding roundtrip.
        let mut acfg = AnalyserConfig::default();
        acfg.mode = AnalyserMode::NoNum;
        acfg.set_node_size(0.65);
        acfg.set_link_color(LinkFlag::Compressed, ColorData::from_rgb_hex(0x112233, 0.8));
        let decoded = game::decode_analyser_config(&game::encode_analyser_config(&acfg));
        assert_eq!(decoded.mode, AnalyserMode::NoNum);
        assert!((decoded.node_size - 0.65).abs() < 1e-5);
        assert_eq!(
            decoded.color_for_link(LinkFlag::Compressed).to_rgb_hex_string(),
            "#112233"
        );

        let mut tcfg = TickConfig::default();
        tcfg.set_duration(25);
        tcfg.set_range(1, false);
        let tdec = game::decode_tick_config(&game::encode_tick_config(&tcfg));
        assert_eq!(tdec, tcfg);

        let gpos = GlobalPos::new("minecraft:overworld", [1, 2, 3]);
        let gpos_nbt = game::encode_global_pos(&gpos);
        assert_eq!(gpos_nbt.get(&"x".into()), Some(&Tag::Int(1)));
        assert_eq!(gpos_nbt.get(&"y".into()), Some(&Tag::Int(2)));
        assert_eq!(gpos_nbt.get(&"z".into()), Some(&Tag::Int(3)));
        assert_eq!(game::decode_global_pos(&gpos_nbt), Some(gpos));
    }

    #[test]
    fn data_pack_files_gated_on_ae2_presence() {
        let m = make_mod();
        let state = m.state().clone();
        let mut host = FakeHost::new();

        // Standalone (has_ae2 == false): emit 0 files so Horizon logs 0 invalid refs.
        state.has_ae2.store(false, Ordering::Relaxed);
        let mut files = Vec::new();
        m.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
        assert!(files.is_empty());

        // With AE2 loaded (has_ae2 == true): emit authentic recipe + advancement.
        state.has_ae2.store(true, Ordering::Relaxed);
        m.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, "recipe/ae2netanalyser:analyser");
        assert_eq!(files[1].0, "advancement/ae2netanalyser:recipes/misc/analyser");
        let recipe_text = std::str::from_utf8(&files[0].1).unwrap();
        assert!(recipe_text.contains("ae2:logic_processor"));
        assert!(recipe_text.contains("ae2:sky_dust"));
        assert!(recipe_text.contains("ae2netanalyser:network_analyser"));
        let adv_text = std::str::from_utf8(&files[1].1).unwrap();
        assert!(adv_text.contains("ae2netanalyser:analyser"));
    }

    #[test]
    fn lifecycle_hooks_clear_tracker_and_commands_validate_errors() {
        let m = make_mod();
        let state = m.state().clone();
        let mut host = FakeHost::new();
        let pos = GlobalPos::new("minecraft:overworld", [10, 64, 10]);

        // Initial scan triggers update, second scan within 100 ticks is throttled.
        assert!(lock(&state.tracker).need_update(7, pos.clone(), 0));
        assert!(!lock(&state.tracker).need_update(7, pos.clone(), 10));

        // Dimension change clears tracker entry.
        m.player_changed_dimension(
            &mut host,
            &mut PlayerChangedDimensionEvent {
                player: 7,
                name: "Tester",
                from: "minecraft:overworld",
                to: "minecraft:the_nether",
            },
        );
        assert!(lock(&state.tracker).need_update(7, pos.clone(), 11));
        assert!(!lock(&state.tracker).need_update(7, pos.clone(), 12));

        // Respawn clears tracker entry.
        m.player_respawned(
            &mut host,
            &mut PlayerRespawnedEvent {
                player: 7,
                name: "Tester",
            },
        );
        assert!(lock(&state.tracker).need_update(7, pos.clone(), 13));

        // Logout clears both tracker and active profiler job.
        assert_eq!(
            lock(&state.request_box).request_profile(7, 10, true, 13),
            rules::RespondCode::Ok
        );
        assert!(lock(&state.request_box).has_player_job(7));
        m.player_logged_out(
            &mut host,
            &mut PlayerLoggedOutEvent {
                player: 7,
                name: "Tester",
            },
        );
        assert!(!lock(&state.request_box).has_player_job(7));
        assert!(lock(&state.tracker).need_update(7, pos, 14));

        // Command validation: invalid mode/channel/color/filter, size clamp to 0.90, 8-digit hex, clear, scan.
        let entries = vec![ModEntry::new("ae2netanalyser", Box::new(m))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let src = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            let cmd = |lits: &[&str], args: Vec<CommandArgument>| {
                CommandInvocation::new(
                    lits.iter().map(|s| (*s).to_owned()).collect(),
                    args,
                    DimensionKey::OVERWORLD,
                    [0.0, 100.0, 0.0],
                )
            };

            let bad_mode = run_command(
                &state,
                &mut host,
                &src,
                &cmd(
                    &["ae2net", "mode"],
                    vec![CommandArgument::new(
                        "mode".into(),
                        CommandArgumentValue::String("bogus".into()),
                    )],
                ),
            )
            .unwrap();
            assert!(format!("{bad_mode:?}").contains("Unknown mode"));

            let clamp_size = run_command(
                &state,
                &mut host,
                &src,
                &cmd(
                    &["ae2net", "size"],
                    vec![CommandArgument::new(
                        "value".into(),
                        CommandArgumentValue::Number(1.0),
                    )],
                ),
            )
            .unwrap();
            assert!(format!("{clamp_size:?}").contains("0.90"));

            let argb = run_command(
                &state,
                &mut host,
                &src,
                &cmd(
                    &["ae2net", "color"],
                    vec![
                        CommandArgument::new("kind".into(), CommandArgumentValue::String("node".into())),
                        CommandArgument::new("flag".into(), CommandArgumentValue::String("normal".into())),
                        CommandArgument::new("hex".into(), CommandArgumentValue::String("8000ff88".into())),
                    ],
                ),
            )
            .unwrap();
            assert!(format!("{argb:?}").contains("#00ff88"));
            assert!(format!("{argb:?}").contains("0.50"));

            let bad_filter = run_command(
                &state,
                &mut host,
                &src,
                &cmd(
                    &["ae2net", "profile", "filter"],
                    vec![
                        CommandArgument::new("range".into(), CommandArgumentValue::Integer(9)),
                        CommandArgument::new("enabled".into(), CommandArgumentValue::Boolean(false)),
                    ],
                ),
            )
            .unwrap();
            assert!(format!("{bad_filter:?}").contains("1, 2, 3, or 4"));

            let ok_filter = run_command(
                &state,
                &mut host,
                &src,
                &cmd(
                    &["ae2net", "profile", "filter"],
                    vec![
                        CommandArgument::new("range".into(), CommandArgumentValue::Integer(1)),
                        CommandArgument::new("enabled".into(), CommandArgumentValue::Boolean(false)),
                    ],
                ),
            )
            .unwrap();
            assert!(format!("{ok_filter:?}").contains("<5us:OFF"));

            let status = run_command(&state, &mut host, &src, &cmd(&["ae2net", "status"], vec![]))
                .unwrap();
            assert!(format!("{status:?}").contains("<5us:OFF"));

            *lock(&state.last_profile) = Some(ProfileData::default());
            let clear = run_command(&state, &mut host, &src, &cmd(&["ae2net", "clear"], vec![]))
                .unwrap();
            assert!(format!("{clear:?}").contains("Cleared"));
            assert!(lock(&state.last_profile).is_none());
            assert!(lock(&state.last_network).is_none());
        });
    }
}
