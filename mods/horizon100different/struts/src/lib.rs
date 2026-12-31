//! Horizon port of Strut Your Stuff (`struts`).
//!
//! Pure domain rules, geometry, clipping math, cable sag curves, connection graph,
//! and packet codecs live in `rules.rs` (zero Horizon types).
//! Horizon host glue, parts, payload handlers, and commands live here.

mod game;
pub mod rules;

use mod_api::*;
use rules::{BlockPos, BreakOutcome, BreakStrutPayload, Direction, StrutGraph};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Commands registered by this mod.
pub const COMMANDS: &[&str] = &[
    "struts info",
    "struts stats",
    "struts validate <x1:integer> <y1:integer> <z1:integer> <x2:integer> <y2:integer> <z2:integer>",
    "struts validate <x1:integer> <y1:integer> <z1:integer> <x2:integer> <y2:integer> <z2:integer> <f1:word> <f2:word>",
];

/// Data component types declared by this mod (`StrutDataComponents`).
pub const COMPONENT_TYPES: &[&str] = &[
    rules::COMP_GIRDER_STRUT_FROM,
    rules::COMP_GIRDER_STRUT_FROM_FACE,
];

/// Shared server-side state across global hooks, block parts, and payload handlers.
#[derive(Default)]
pub struct StrutsState {
    /// Cached `BlockKey` for `struts:girder_strut_structure`, resolved during `register`.
    structure_key: Mutex<Option<BlockKey>>,
    /// Active strut connection graph keyed by dimension id.
    graphs: Mutex<BTreeMap<String, StrutGraph>>,
    /// Structure/anchor block removals noticed in read-only `block_changed` or piston destroy, flushed on server tick.
    pending_cleanup: Mutex<Vec<(String, BlockPos)>>,
}

impl StrutsState {
    /// Apply a `BreakOutcome` to the world level (clearing orphaned structure voxels and anchors).
    fn apply_outcome(&self, host: &mut dyn ServerHost, dim: &str, outcome: &BreakOutcome) {
        if outcome.cleared_structures.is_empty() && outcome.destroyed_anchors.is_empty() {
            return;
        }
        let Some(level) = host.level(dim) else { return };
        let structure_key = *game::lock(&self.structure_key);
        for pos in &outcome.cleared_structures {
            let arr = pos.to_array();
            if structure_key.is_some() && level.block(&*host, arr) == structure_key {
                game::clear_block(host, level, arr);
            }
        }
        for pos in &outcome.destroyed_anchors {
            game::clear_block(host, level, pos.to_array());
        }
    }

    /// Execute a `struts:break_strut` request on the server graph and level.
    pub fn handle_break_payload(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        payload: BreakStrutPayload,
        creative: bool,
    ) -> BreakOutcome {
        let outcome = {
            let mut graphs = game::lock(&self.graphs);
            graphs
                .entry(dim.to_string())
                .or_default()
                .break_strut_with_mode(payload.target, creative, payload.is_wrench)
        };
        self.apply_outcome(host, dim, &outcome);
        outcome
    }

    /// Record a direct structure block removal from `on_destroyed_by_player` or `block_changed`.
    pub fn handle_structure_removed(
        &self,
        host: &mut dyn ServerHost,
        dim: &str,
        pos: BlockPos,
        creative: bool,
    ) -> BreakOutcome {
        let outcome = {
            let mut graphs = game::lock(&self.graphs);
            graphs
                .entry(dim.to_string())
                .or_default()
                .on_structure_block_broken(pos, creative)
        };
        self.apply_outcome(host, dim, &outcome);
        outcome
    }

    /// Aggregate graph statistics across all dimensions.
    pub fn stats(&self) -> (usize, usize, usize, usize) {
        let graphs = game::lock(&self.graphs);
        let dims = graphs.len();
        let (mut anchors, mut conns, mut structs) = (0usize, 0usize, 0usize);
        for g in graphs.values() {
            anchors += g.anchor_count();
            conns += g.connection_count();
            structs += g.structure_block_count();
        }
        (dims, anchors, conns, structs)
    }

    /// Flush queued block removals during `server_tick` (only on `ServerTickEnd`).
    fn on_tick_phase(&self, host: &mut dyn ServerHost, phase: ServerTickPhase) {
        if matches!(phase, ServerTickPhase::ServerTickEnd { .. }) {
            self.flush_pending(host);
        }
    }

    /// Flush queued block removals during `server_tick`.
    fn flush_pending(&self, host: &mut dyn ServerHost) {
        let pending = {
            let mut q = game::lock(&self.pending_cleanup);
            std::mem::take(&mut *q)
        };
        for (dim, pos) in pending {
            let _ = self.handle_structure_removed(host, &dim, pos, false);
        }
    }
}

/// Network channel id for `struts:break_strut`.
fn break_channel() -> PayloadId {
    PayloadId(rules::BREAK_STRUT_CHANNEL.into())
}

/// Server-bound payload handler matching `com.cake.struts.network.BreakStrutPacket`.
struct BreakStrutHandler(Arc<StrutsState>);

impl IPayloadHandler for BreakStrutHandler {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Some(payload) = BreakStrutPayload::decode(&bytes.0) else {
            return Err(PayloadHandleError::Failed("invalid break_strut payload".into()));
        };
        let failed = |e| PayloadHandleError::Failed(format!("{e:?}"));
        let player = context.player().map_err(failed)?;
        let host = context.server_host().map_err(failed)?;
        let dim = host.dimension().to_string();
        let creative = player.game_mode(&*host).is_some_and(|m| matches!(m, GameMode::Creative));
        let _ = self.0.handle_break_payload(host, &dim, payload, creative);
        Ok(())
    }
}

/// Block part attached to `struts:girder_strut_structure` matching `GirderStrutStructureBlock`
/// and `StrutBlocks.GIRDER_STRUT_STRUCTURE` properties (`PushReaction.DESTROY`, `MapColor.METAL`).
struct StructureBlockPart(Arc<StrutsState>);

impl StructureBlockPart {
    fn piston_reaction(&self) -> PushReaction {
        PushReaction::Popped
    }

    fn metal_map_color(&self) -> u8 {
        rules::MAP_COLOR_METAL
    }
}

#[mod_api::horizon_part]
impl BlockPart for StructureBlockPart {
    fn piston_push_reaction(&self, _event: &mut PistonPushReactionEvent) -> Option<PushReaction> {
        Some(self.piston_reaction())
    }

    fn map_color(&self, _host: &dyn Host, event: &mut MapColorEvent) {
        event.color = self.metal_map_color();
    }

    fn on_destroyed_by_push_reaction(
        &self,
        _host: &mut dyn LevelWriteHost,
        event: &mut OnDestroyedByPushReactionEvent,
    ) {
        let pos = BlockPos::new(event.pos.x, event.pos.y, event.pos.z);
        let dim = event.dimension.key().to_string();
        game::lock(&self.0.pending_cleanup).push((dim, pos));
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let dim = host.dimension().to_string();
        let creative = host
            .player(event.player)
            .and_then(|p| p.game_mode(&*host))
            .is_some_and(|m| matches!(m, GameMode::Creative));
        let pos = BlockPos::from_array(event.pos);
        let _ = self.0.handle_structure_removed(host, &dim, pos, creative);
        None
    }
}

/// Top-level Horizon mod entrypoint.
#[derive(Default)]
pub struct Struts {
    state: Arc<StrutsState>,
}

fn int_arg(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

fn word_arg<'a>(cmd: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.as_str()),
        _ => None,
    }
}

/// Execute `/struts ...` commands, returning `Some(line)` if handled.
fn run_struts_command(state: &StrutsState, cmd: &CommandInvocation) -> Option<String> {
    if cmd.literals.first().map(String::as_str) != Some("struts") {
        return None;
    }
    match cmd.literals.get(1).map(String::as_str) {
        Some("info") => Some(format!(
            "Strut Your Stuff (struts) v0.1.0-alpha.1 | max_span={} | max_angle={}° | surface_offset={} | block={}",
            rules::MAX_SPAN,
            rules::MAX_ANGLE_DEGREES as i32,
            rules::SURFACE_OFFSET,
            rules::STRUCTURE_BLOCK
        )),
        Some("stats") => {
            let (dims, anchors, conns, structs) = state.stats();
            Some(format!(
                "struts stats: dimensions={} anchors={} connections={} structure_blocks={}",
                dims, anchors, conns, structs
            ))
        }
        Some("validate") => {
            let (x1, y1, z1, x2, y2, z2) = (
                int_arg(cmd, "x1")?,
                int_arg(cmd, "y1")?,
                int_arg(cmd, "z1")?,
                int_arg(cmd, "x2")?,
                int_arg(cmd, "y2")?,
                int_arg(cmd, "z2")?,
            );
            let p1 = BlockPos::new(x1, y1, z1);
            let p2 = BlockPos::new(x2, y2, z2);
            let (f1, f2) = match (word_arg(cmd, "f1"), word_arg(cmd, "f2")) {
                (Some(a), Some(b)) => {
                    let Some(da) = Direction::parse(a) else {
                        return Some(format!("struts validate: invalid face '{a}'"));
                    };
                    let Some(db) = Direction::parse(b) else {
                        return Some(format!("struts validate: invalid face '{b}'"));
                    };
                    (da, db)
                }
                _ => {
                    // Infer axis-facing normals toward the peer so the 6-arg form works intuitively.
                    let dx = x2 - x1;
                    let dz = z2 - z1;
                    if dx.abs() >= dz.abs() {
                        if dx >= 0 { (Direction::East, Direction::West) } else { (Direction::West, Direction::East) }
                    } else if dz >= 0 {
                        (Direction::South, Direction::North)
                    } else {
                        (Direction::North, Direction::South)
                    }
                }
            };
            match rules::validate_connection(p1, f1, p2, f2) {
                Ok(()) => {
                    let dist = p1.dist(p2);
                    let steps = rules::straight_line(p1, p2).len();
                    Some(format!(
                        "struts validate: VALID dist={:.2} faces={}->{} intermediates={}",
                        dist,
                        f1.as_str(),
                        f2.as_str(),
                        steps
                    ))
                }
                Err(err) => Some(format!("struts validate: INVALID ({err:?})")),
            }
        }
        _ => None,
    }
}

#[mod_api::horizon_mod]
impl Hooks for Struts {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        r.payload_handlers()
            .registrar(rules::PROTOCOL_VERSION)
            .play_to_server(break_channel(), Arc::new(BreakStrutHandler(self.state.clone())));
        let structure_key = r.block_key(rules::STRUCTURE_BLOCK);
        *game::lock(&self.state.structure_key) = Some(structure_key);
        r.block_part(structure_key, StructureBlockPart(self.state.clone()));
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.extend(COMPONENT_TYPES.iter().map(|s| (*s).to_string()));
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        // Matches GirderStrutStructureBlock.onRemove: only clear connections when replaced with air,
        // not when a replaceable structure voxel is overwritten by another block.
        if game::is_block(level, event.old, rules::STRUCTURE_BLOCK)
            && game::is_block(level, event.new, "minecraft:air")
        {
            let pos = BlockPos::new(event.pos.x, event.pos.y, event.pos.z);
            let dim = event.dimension.key().to_string();
            game::lock(&self.state.pending_cleanup).push((dim, pos));
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        self.state.on_tick_phase(host, event.phase);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_struts_command(&self.state, event.command) {
            None => Flow::Continue,
            Some(line) => {
                game::reply(host, line);
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_payload_block_part_and_components() {
        let struts = Struts::default();
        let entries = vec![ModEntry::new("struts", Box::new(struts))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds_vec = Vec::new();
            let mut cmds = RegisterCommandsEvent { commands: &mut cmds_vec };
            Struts::default().register_commands(&mut host, &mut cmds);
            assert_eq!(cmds.commands.len(), COMMANDS.len());
            assert!(cmds.commands.iter().all(|c| c.usage.starts_with("struts ")));
            assert!(COMPONENT_TYPES.contains(&rules::COMP_GIRDER_STRUT_FROM));
            assert!(COMPONENT_TYPES.contains(&rules::COMP_GIRDER_STRUT_FROM_FACE));
        });
    }

    #[test]
    fn commands_info_stats_and_validate() {
        let state = StrutsState::default();
        let dim = DimensionKey::OVERWORLD;

        let info_cmd = CommandInvocation::new(
            vec!["struts".into(), "info".into()],
            vec![],
            dim.clone(),
            [0.0; 3],
        );
        let info = run_struts_command(&state, &info_cmd).unwrap();
        assert!(info.contains("max_span=30"));
        assert!(info.contains("struts:girder_strut_structure"));

        let stats_cmd = CommandInvocation::new(
            vec!["struts".into(), "stats".into()],
            vec![],
            dim.clone(),
            [0.0; 3],
        );
        let stats = run_struts_command(&state, &stats_cmd).unwrap();
        assert!(stats.contains("anchors=0 connections=0 structure_blocks=0"));

        let valid_cmd = CommandInvocation::new(
            vec!["struts".into(), "validate".into()],
            vec![
                CommandArgument::new("x1".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("y1".into(), CommandArgumentValue::Integer(64)),
                CommandArgument::new("z1".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("x2".into(), CommandArgumentValue::Integer(10)),
                CommandArgument::new("y2".into(), CommandArgumentValue::Integer(64)),
                CommandArgument::new("z2".into(), CommandArgumentValue::Integer(0)),
            ],
            dim.clone(),
            [0.0; 3],
        );
        let valid = run_struts_command(&state, &valid_cmd).unwrap();
        assert!(valid.contains("VALID"), "unexpected: {valid}");
        assert!(valid.contains("intermediates=9"), "unexpected: {valid}");

        let vertical_cmd = CommandInvocation::new(
            vec!["struts".into(), "validate".into()],
            vec![
                CommandArgument::new("x1".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("y1".into(), CommandArgumentValue::Integer(64)),
                CommandArgument::new("z1".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("x2".into(), CommandArgumentValue::Integer(0)),
                CommandArgument::new("y2".into(), CommandArgumentValue::Integer(70)),
                CommandArgument::new("z2".into(), CommandArgumentValue::Integer(0)),
            ],
            dim,
            [0.0; 3],
        );
        let vertical = run_struts_command(&state, &vertical_cmd).unwrap();
        assert!(vertical.contains("INVALID (PurelyVertical)"), "unexpected: {vertical}");
    }

    #[test]
    fn state_break_payload_and_structure_cleanup() {
        let state = StrutsState::default();
        let mut host = FakeHost::new();
        // Use an unloaded dimension key so unit test exercises graph mutation + payload codec
        // without requiring ModPhase::World inside FakeHost's Packages default phase.
        let dim = "struts:test_dim";
        let a = BlockPos::new(0, 64, 0);
        let b = BlockPos::new(6, 64, 0);

        {
            let mut graphs = game::lock(&state.graphs);
            graphs
                .entry(dim.to_string())
                .or_default()
                .connect(a, Direction::East, b, Direction::West)
                .unwrap();
        }
        assert_eq!(state.stats(), (1, 2, 1, 5));

        let payload = BreakStrutPayload {
            target: rules::ConnectionKey::new(b, a),
            is_wrench: true,
        };
        let encoded = payload.encode();
        let decoded = BreakStrutPayload::decode(&encoded).unwrap();
        let outcome = state.handle_break_payload(&mut host, dim, decoded, false);
        assert_eq!(outcome.removed_connections.len(), 1);
        assert_eq!(outcome.destroyed_anchors.len(), 2);
        assert_eq!(outcome.cleared_structures.len(), 5);
        assert_eq!(outcome.drop_count, 2);
        assert!(outcome.deliver_to_inventory, "wrench breaks deliver drops to inventory first");
        assert_eq!(state.stats(), (1, 0, 0, 0));

        // Non-wrench survival break drops at midpoint instead of inventory.
        {
            let mut graphs = game::lock(&state.graphs);
            graphs
                .entry(dim.to_string())
                .or_default()
                .connect(a, Direction::East, b, Direction::West)
                .unwrap();
        }
        let non_wrench = BreakStrutPayload {
            target: rules::ConnectionKey::new(a, b),
            is_wrench: false,
        };
        let nw_out = state.handle_break_payload(&mut host, dim, non_wrench, false);
        assert_eq!(nw_out.drop_count, 2);
        assert!(!nw_out.deliver_to_inventory);
        assert_eq!(nw_out.drop_pos, Some(BlockPos::new(3, 64, 0)));

        // Creative break yields zero drops even with wrench.
        {
            let mut graphs = game::lock(&state.graphs);
            graphs
                .entry(dim.to_string())
                .or_default()
                .connect(a, Direction::East, b, Direction::West)
                .unwrap();
        }
        let cr_out = state.handle_break_payload(&mut host, dim, payload, true);
        assert_eq!(cr_out.drop_count, 0);
        assert!(!cr_out.deliver_to_inventory);

        // Now connect two crossing struts through (3, 64, 0) and break the shared structure block.
        let c = BlockPos::new(3, 64, -3);
        let d = BlockPos::new(3, 64, 3);
        {
            let mut graphs = game::lock(&state.graphs);
            let g = graphs.entry(dim.to_string()).or_default();
            g.connect(a, Direction::East, b, Direction::West).unwrap();
            g.connect(c, Direction::South, d, Direction::North).unwrap();
        }
        assert_eq!(state.stats(), (1, 4, 2, 9));
        let cascade = state.handle_structure_removed(&mut host, dim, BlockPos::new(3, 64, 0), false);
        assert_eq!(cascade.removed_connections.len(), 2);
        assert_eq!(cascade.destroyed_anchors.len(), 4);
        assert_eq!(state.stats(), (1, 0, 0, 0));
    }

    #[test]
    fn structure_part_properties_and_pending_cleanup_flush() {
        let state = Arc::new(StrutsState::default());
        let part = StructureBlockPart(state.clone());
        let mut host = FakeHost::new();

        // Piston push reaction matches PushReaction.DESTROY -> PushReaction::Popped.
        assert_eq!(part.piston_reaction(), PushReaction::Popped);
        // Map color matches MapColor.METAL (6).
        assert_eq!(part.metal_map_color(), 6);

        // Queued cleanup flushes only on ServerTickEnd.
        let dim = "struts:test_dim";
        let a = BlockPos::new(0, 100, 0);
        let b = BlockPos::new(4, 100, 0);
        {
            let mut graphs = game::lock(&state.graphs);
            graphs
                .entry(dim.to_string())
                .or_default()
                .connect(a, Direction::East, b, Direction::West)
                .unwrap();
        }
        game::lock(&state.pending_cleanup).push((dim.to_string(), BlockPos::new(2, 100, 0)));

        state.on_tick_phase(&mut host, ServerTickPhase::ServerTickStart { world_running: true });
        assert_eq!(state.stats().2, 1, "start phase must not flush pending cleanup");

        state.on_tick_phase(&mut host, ServerTickPhase::ServerTickEnd { world_running: true });
        assert_eq!(state.stats().2, 0, "end phase must flush pending cleanup");
    }

    #[test]
    fn commands_validate_eight_arg_and_flow_routing() {
        let state = StrutsState::default();
        let dim = DimensionKey::OVERWORLD;
        let mk_validate = |x1, y1, z1, x2, y2, z2, f1: &str, f2: &str| {
            CommandInvocation::new(
                vec!["struts".into(), "validate".into()],
                vec![
                    CommandArgument::new("x1".into(), CommandArgumentValue::Integer(x1)),
                    CommandArgument::new("y1".into(), CommandArgumentValue::Integer(y1)),
                    CommandArgument::new("z1".into(), CommandArgumentValue::Integer(z1)),
                    CommandArgument::new("x2".into(), CommandArgumentValue::Integer(x2)),
                    CommandArgument::new("y2".into(), CommandArgumentValue::Integer(y2)),
                    CommandArgument::new("z2".into(), CommandArgumentValue::Integer(z2)),
                    CommandArgument::new("f1".into(), CommandArgumentValue::String(f1.into())),
                    CommandArgument::new("f2".into(), CommandArgumentValue::String(f2.into())),
                ],
                dim.clone(),
                [0.0; 3],
            )
        };
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 18, 124, 0, "east", "west")).unwrap().contains("dist=30.00"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 5, 100, 0, "west", "west")).unwrap().contains("FromAngleExceeded"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 5, 100, 0, "east", "east")).unwrap().contains("ToAngleExceeded"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 3, 103, 3, "east", "west")).unwrap().contains("ThreeAxisDiagonal"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 31, 100, 0, "east", "west")).unwrap().contains("ExceedsMaxSpan"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 0, 100, 0, "east", "west")).unwrap().contains("SamePosition"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 5, 100, 0, "bad", "west")).unwrap().contains("invalid face 'bad'"));
        assert!(run_struts_command(&state, &mk_validate(0, 100, 0, 5, 100, 0, "east", "bad")).unwrap().contains("invalid face 'bad'"));

        // Non-struts commands must return None so run_mod_command returns Flow::Continue.
        let other = CommandInvocation::new(vec!["help".into()], vec![], dim, [0.0; 3]);
        assert!(run_struts_command(&state, &other).is_none());
    }
}
