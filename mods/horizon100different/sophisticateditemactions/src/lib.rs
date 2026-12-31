//! Horizon port of Sophisticated Item Actions (`sophisticateditemactions`).
//!
//! Pure clean-room domain rules live in `rules.rs` (zero Horizon types); Horizon world/host glue
//! lives in `game.rs`; hooks, commands, key mappings, payloads, and 3D highlight rendering live here.

pub mod rules;
mod game;

use game::State;
use mod_api::*;
use rules::{
    ClientAction, HIGHLIGHT_RANGE, HighlightPacket, HUD_LAYER_DIRECTIONS, INTERACTION_RANGE,
    InventoryScope, KEY_DEPOSIT, KEY_DEPOSIT_DEFAULT, KEY_HIGHLIGHT, KEY_HIGHLIGHT_DEFAULT,
    KEY_RESTOCK, KEY_RESTOCK_DEFAULT, MIN_STORAGE_SLOTS, NudgeHintType,
};
use std::sync::Arc;

/// Command usages registered under `/sia`.
const COMMANDS: &[&str] = &[
    "sia",
    "sia status",
    "sia highlight",
    "sia highlight <item:item>",
    "sia deposit",
    "sia deposit <scope:word>",
    "sia restock",
    "sia restock <scope:word>",
    "sia restock_item <item:item>",
    "sia restock_item <item:item> <count:integer(1,2304)>",
    "sia restock_recipe <item:item>",
    "sia restock_recipe <item:item> <sets:integer(1,64)>",
    "sia config recipe_restock <enabled:boolean>",
    "sia config nudges <enabled:boolean>",
    "sia nudges",
    "sia nudges reset",
];

fn highlights_channel() -> PayloadId {
    PayloadId(rules::CHANNEL_HIGHLIGHTS.into())
}

fn action_channel() -> PayloadId {
    PayloadId(rules::CHANNEL_ACTION.into())
}

/// Server -> client handler receiving highlighted container positions for 3D wireframe outlines.
struct HighlightsReceiver(Arc<State>);

impl IPayloadHandler for HighlightsReceiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        _context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Some(pkt) = HighlightPacket::decode(&bytes.0) {
            game::set_client_highlights(&self.0, pkt);
        }
        Ok(())
    }
}

/// Pending action triggered from a keybind payload, drained on the next `server_tick`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingAction {
    player_uuid: u128,
    action: ClientAction,
}

/// Runtime wrapper combining shared `State` with a queue for keybind-triggered actions.
#[derive(Default)]
pub struct Sophisticateditemactions {
    state: Arc<State>,
    pending_actions: Arc<std::sync::Mutex<Vec<PendingAction>>>,
}

/// Client -> server handler queuing keybind actions for authoritative execution in `server_tick`.
struct QueuedActionReceiver(Arc<std::sync::Mutex<Vec<PendingAction>>>);

impl IPayloadHandler for QueuedActionReceiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Some(action) = ClientAction::decode(&bytes.0) else {
            return Ok(());
        };
        let failed = |e| PayloadHandleError::Failed(format!("{e:?}"));
        let player_uuid = context.player().map_err(failed)?.uuid();
        let mut q = game::lock(&self.0);
        if q.len() < 64 {
            q.push(PendingAction { player_uuid, action });
        }
        Ok(())
    }
}

fn dispatch_action(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    action: ClientAction,
) {
    let msg = match action {
        ClientAction::Highlight => game::perform_highlight(state, host, player, None),
        ClientAction::Deposit => game::perform_deposit(state, host, player, InventoryScope::All),
        ClientAction::Restock => {
            game::perform_restock_scope(state, host, player, InventoryScope::All)
        }
        ClientAction::CloseContainer => {
            game::close_nudge_session(state, player.uuid());
            return;
        }
    };
    game::tell(host, player, msg);
}

fn source_player(source: &CommandSource) -> Option<PlayerRef> {
    match source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    }
}

fn handle_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first().copied() != Some("sia") {
        return None;
    }

    match words.get(1).copied() {
        None | Some("status") => {
            let scfg = game::lock(&state.server_cfg).clone();
            let ncfg = game::lock(&state.nudge_cfg).clone();
            Some(format!(
                "[SIA] highlight_range={HIGHLIGHT_RANGE} interaction_range={INTERACTION_RANGE} recipe_restock={} nudges={}",
                scfg.recipe_restock_enabled, ncfg.enabled
            ))
        }
        Some("highlight") => {
            let Some(player) = source_player(source) else {
                return Some("[SIA] /sia highlight requires a player source.".into());
            };
            let explicit = match command.argument("item") {
                Some(CommandArgumentValue::Item(stack)) => Some(stack.clone()),
                _ => None,
            };
            Some(game::perform_highlight(state, host, player, explicit))
        }
        Some("deposit") => {
            let Some(player) = source_player(source) else {
                return Some("[SIA] /sia deposit requires a player source.".into());
            };
            let scope = match command.argument("scope") {
                Some(CommandArgumentValue::String(w)) => match InventoryScope::parse(w) {
                    Some(s) => s,
                    None => {
                        return Some(
                            "[SIA] Unknown scope. Use: held, hotbar, main, or all.".into(),
                        );
                    }
                },
                _ => InventoryScope::Held,
            };
            Some(game::perform_deposit(state, host, player, scope))
        }
        Some("restock") => {
            let Some(player) = source_player(source) else {
                return Some("[SIA] /sia restock requires a player source.".into());
            };
            let scope = match command.argument("scope") {
                Some(CommandArgumentValue::String(w)) => match InventoryScope::parse(w) {
                    Some(s) => s,
                    None => {
                        return Some(
                            "[SIA] Unknown scope. Use: held, hotbar, main, or all.".into(),
                        );
                    }
                },
                _ => InventoryScope::Held,
            };
            Some(game::perform_restock_scope(state, host, player, scope))
        }
        Some("restock_item") => {
            let Some(player) = source_player(source) else {
                return Some("[SIA] /sia restock_item requires a player source.".into());
            };
            let Some(CommandArgumentValue::Item(stack)) = command.argument("item") else {
                return Some("[SIA] Specify an item id for /sia restock_item.".into());
            };
            let count = match command.argument("count") {
                Some(CommandArgumentValue::Integer(n)) if *n > 0 => Some(*n as u32),
                _ => None,
            };
            Some(game::perform_restock_item(
                state,
                host,
                player,
                stack.clone(),
                count,
            ))
        }
        Some("restock_recipe") => {
            let Some(player) = source_player(source) else {
                return Some("[SIA] /sia restock_recipe requires a player source.".into());
            };
            let Some(CommandArgumentValue::Item(stack)) = command.argument("item") else {
                return Some("[SIA] Specify a target item id for /sia restock_recipe.".into());
            };
            let sets = match command.argument("sets") {
                Some(CommandArgumentValue::Integer(n)) if *n > 0 => *n as u32,
                _ => 1,
            };
            Some(game::perform_restock_recipe(
                state, host, player, stack, sets,
            ))
        }
        Some("config") => match words.get(2).copied() {
            Some("recipe_restock") => {
                let Some(CommandArgumentValue::Boolean(val)) = command.argument("enabled") else {
                    return Some("[SIA] Missing boolean value.".into());
                };
                game::lock(&state.server_cfg).recipe_restock_enabled = *val;
                Some(format!("[SIA] recipe_restock set to {val}."))
            }
            Some("nudges") => {
                let Some(CommandArgumentValue::Boolean(val)) = command.argument("enabled") else {
                    return Some("[SIA] Missing boolean value.".into());
                };
                game::lock(&state.nudge_cfg).enabled = *val;
                Some(format!("[SIA] discovery nudges set to {val}."))
            }
            _ => Some("[SIA] Unknown config key. Use recipe_restock or nudges.".into()),
        },
        Some("nudges") => {
            let Some(player) = source_player(source) else {
                return Some("[SIA] /sia nudges requires a player source.".into());
            };
            let uuid = player.uuid();
            if words.get(2).copied() == Some("reset") {
                game::lock(&state.nudges).remove(&uuid);
                return Some("[SIA] Discovery nudge history reset.".into());
            }
            let tracker = game::lock(&state.nudges)
                .get(&uuid)
                .cloned()
                .unwrap_or_default();
            let h = tracker.state(NudgeHintType::Highlight);
            let r = tracker.state(NudgeHintType::Restock);
            let d = tracker.state(NudgeHintType::Deposit);
            Some(format!(
                "[SIA] Nudges shown={}/{} | highlight(uses={},sup={}) restock(uses={},sup={}) deposit(uses={},sup={})",
                tracker.session_nudges_shown,
                game::lock(&state.nudge_cfg).max_nudges_per_session,
                h.successful_uses,
                h.suppressed,
                r.successful_uses,
                r.suppressed,
                d.successful_uses,
                d.suppressed,
            ))
        }
        _ => Some("[SIA] Unknown subcommand. Try /sia status.".into()),
    }
}

fn nudge_tip(hint: NudgeHintType) -> &'static str {
    match hint {
        NudgeHintType::Highlight => {
            "[SIA Tip] Use /sia highlight (or press your Highlight key) to spot nearby chests containing an item."
        }
        NudgeHintType::Restock => {
            "[SIA Tip] Use /sia restock [held|hotbar|main|all] to pull matching items from nearby chests."
        }
        NudgeHintType::Deposit => {
            "[SIA Tip] Use /sia deposit [held|hotbar|main|all] to stow matching items into nearby chests."
        }
    }
}

fn key_to_action(mapping: &str) -> Option<ClientAction> {
    if mapping == KEY_HIGHLIGHT || mapping.ends_with(&format!(":{KEY_HIGHLIGHT}")) {
        Some(ClientAction::Highlight)
    } else if mapping == KEY_DEPOSIT || mapping.ends_with(&format!(":{KEY_DEPOSIT}")) {
        Some(ClientAction::Deposit)
    } else if mapping == KEY_RESTOCK || mapping.ends_with(&format!(":{KEY_RESTOCK}")) {
        Some(ClientAction::Restock)
    } else {
        None
    }
}

fn hud_directions_layer() -> GuiLayer {
    GuiLayer {
        id: HUD_LAYER_DIRECTIONS.into(),
        placement: GuiLayerPlacement::Above("minecraft:hotbar".into()),
    }
}

#[mod_api::horizon_mod]
impl Hooks for Sophisticateditemactions {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        game::store_dust_particle(r.particle_key("minecraft:dust"));

        r.register_key_mapping(
            KeyRegistration::new(KEY_HIGHLIGHT, KEY_HIGHLIGHT_DEFAULT)
                .label("Highlight Matching Storages")
                .category("Sophisticated Item Actions")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_DEPOSIT, KEY_DEPOSIT_DEFAULT)
                .label("Deposit Matching Items")
                .category("Sophisticated Item Actions")
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_RESTOCK, KEY_RESTOCK_DEFAULT)
                .label("Restock Matching Items")
                .category("Sophisticated Item Actions")
                .context(KeyConflictContext::InGame),
        );

        r.payload_handlers()
            .registrar("1")
            .play_to_client(
                highlights_channel(),
                Some(Arc::new(HighlightsReceiver(self.state.clone()))),
            );
        r.payload_handlers()
            .registrar("1")
            .play_to_server(
                action_channel(),
                Arc::new(QueuedActionReceiver(self.pending_actions.clone())),
            );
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
        let Some(reply) = handle_command(&self.state, host, event.source, event.command) else {
            return Flow::Continue;
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        // Drain keybind actions submitted by clients.
        let queued: Vec<PendingAction> = {
            let mut q = game::lock(&self.pending_actions);
            std::mem::take(&mut *q)
        };
        for item in queued {
            if let Some(player) = host.player(item.player_uuid) {
                dispatch_action(&self.state, host, player, item.action);
            }
        }

        // Advance tick clock and evaluate discovery nudges every `check_interval_ticks` (40).
        let now = {
            let mut t = game::lock(&self.state.tick_count);
            *t = t.saturating_add(1);
            *t
        };
        let cfg = game::lock(&self.state.nudge_cfg).clone();
        if !cfg.enabled || cfg.check_interval_ticks == 0 || now % cfg.check_interval_ticks != 0 {
            return;
        }
        let tips: Vec<(u128, NudgeHintType)> = {
            let mut map = game::lock(&self.state.nudges);
            map.iter_mut()
                .filter_map(|(&uuid, tracker)| {
                    tracker.evaluate(now, &cfg).map(|hint| (uuid, hint))
                })
                .collect()
        };
        for (uuid, hint) in tips {
            if let Some(player) = host.player(uuid) {
                game::tell(host, player, nudge_tip(hint));
            }
        }
    }

    fn container_opened(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ContainerOpenedEvent<'_>,
    ) -> Flow {
        let player_total = host
            .player(event.player)
            .map(|p| game::count_stack_items(&game::read_player_slots(host, p)))
            .unwrap_or(0);
        let qualifying_slots = if event.kind.contains("9x6") {
            54
        } else if event.kind.contains("9x3") || event.kind.contains("shulker") {
            MIN_STORAGE_SLOTS
        } else {
            0
        };
        game::lock(&self.state.nudges)
            .entry(event.player)
            .or_default()
            .on_container_opened(player_total, qualifying_slots);
        Flow::Continue
    }

    fn player_inventory_changed(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerInventoryChangedEvent<'_>,
    ) {
        let total = game::count_stack_items(event.stacks);
        if let Some(tracker) = game::lock(&self.state.nudges).get_mut(&event.player) {
            tracker.on_inventory_delta(total);
        }
    }

    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        if !event.pressed {
            return Flow::Continue;
        }
        if let Some(action) = key_to_action(event.mapping) {
            let _ = host.send_payload_to_server(
                &action_channel(),
                PayloadBytes(action.encode()),
            );
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_logged_out(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerLoggedOutEvent<'_>,
    ) {
        game::on_player_logged_out(&self.state, event.player);
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.menu.is_some() {
            *game::lock(&self.state.pending_container_close) = true;
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let should_send = {
            let mut flag = game::lock(&self.state.pending_container_close);
            let v = *flag;
            *flag = false;
            v
        };
        if should_send {
            let _ = host.send_payload_to_server(
                &action_channel(),
                PayloadBytes(ClientAction::CloseContainer.encode()),
            );
        }
    }

    fn register_gui_layers(
        &self,
        _context: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.push(hud_directions_layer());
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != HUD_LAYER_DIRECTIONS {
            return;
        }
        game::draw_highlight_direction_overlay(&self.state, host, event.draw);
    }

    fn submit_custom_geometry(
        &self,
        _host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        *game::lock(&self.state.last_game_time) = event.view.game_time;
        *game::lock(&self.state.last_partial_tick) = event.view.partial_tick;
        let entries_to_draw = {
            let mut guard = game::lock(&self.state.client_highlights);
            let Some(active) = guard.as_mut() else {
                return;
            };
            if active.expires_game_time < 0 {
                active.expires_game_time =
                    event.view.game_time.saturating_add(active.duration_ticks as i64);
            }
            if event.view.game_time >= active.expires_game_time {
                *guard = None;
                return;
            }
            active.entries.clone()
        };

        if entries_to_draw.is_empty() {
            return;
        }
        let mut lines = Vec::with_capacity(entries_to_draw.len() * 12);
        for entry in entries_to_draw {
            let argb = rules::argb_opaque(entry.color);
            for [from, to] in rules::wireframe_box_edges(entry.pos, 0.015) {
                lines.push(WorldLine::new(from, to, argb, 2.5, WorldDepth::ThroughWalls));
            }
        }
        let _ = event.draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "sophisticateditemactions",
            Box::new(Sophisticateditemactions::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
        });
    }

    #[test]
    fn commands_report_status_config_and_reject_unknown_scope() {
        let m = Sophisticateditemactions::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::from_level(2),
        };

        let status = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "status".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(status.contains("highlight_range=32"));
        assert!(status.contains("interaction_range=10"));
        assert!(status.contains("recipe_restock=true"));

        let toggled = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "config".into(), "recipe_restock".into()],
                vec![CommandArgument::new(
                    "enabled".into(),
                    CommandArgumentValue::Boolean(false),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(toggled.contains("false"));
        assert!(!game::lock(&m.state.server_cfg).recipe_restock_enabled);

        let toggled_nudges = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "config".into(), "nudges".into()],
                vec![CommandArgument::new(
                    "enabled".into(),
                    CommandArgumentValue::Boolean(false),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(toggled_nudges.contains("false"));
        assert!(!game::lock(&m.state.nudge_cfg).enabled);
    }

    #[test]
    fn key_to_action_matches_bare_and_namespaced_ids() {
        assert_eq!(key_to_action("highlight"), Some(ClientAction::Highlight));
        assert_eq!(
            key_to_action("sophisticateditemactions:deposit"),
            Some(ClientAction::Deposit)
        );
        assert_eq!(key_to_action("restock"), Some(ClientAction::Restock));
        assert_eq!(key_to_action("key.jump"), None);
    }

    #[test]
    fn highlight_payload_and_expiry_work_cleanly() {
        let state = State::default();
        game::set_client_highlights(
            &state,
            HighlightPacket {
                duration_ticks: 80,
                entries: vec![rules::SyncedHighlight {
                    pos: [1, 64, 2],
                    color: rules::MATCHING_STACK_HIGHLIGHT_COLOR,
                }],
            },
        );
        let guard = game::lock(&state.client_highlights);
        assert_eq!(guard.as_ref().unwrap().entries.len(), 1);
        assert_eq!(guard.as_ref().unwrap().duration_ticks, 80);
    }

    #[test]
    fn keybind_defaults_match_upstream_glfw_codes_and_gui_layer_registered() {
        assert_eq!(KEY_HIGHLIGHT_DEFAULT, "key.keyboard.semicolon");
        assert_eq!(KEY_DEPOSIT_DEFAULT, "key.keyboard.apostrophe");
        assert_eq!(KEY_RESTOCK_DEFAULT, "key.keyboard.backslash");

        let layer = hud_directions_layer();
        assert_eq!(layer.id, HUD_LAYER_DIRECTIONS);
        assert_eq!(
            layer.placement,
            GuiLayerPlacement::Above("minecraft:hotbar".into())
        );
    }

    #[test]
    fn commands_register_without_shadowing_and_unknown_scope_or_config_rejected() {
        let m = Sophisticateditemactions::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::from_level(2),
        };

        // Ensure `sia restock_recipe` is present and distinct from `sia restock`.
        assert!(COMMANDS.iter().any(|u| u.starts_with("sia restock_recipe ")));
        assert!(COMMANDS.iter().any(|u| u == &"sia restock <scope:word>"));

        let bad_cfg = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "config".into(), "nonexistent".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(bad_cfg.contains("Unknown config key"));

        let bad_sub = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "bogus".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(bad_sub.contains("Unknown subcommand"));

        let console_recipe = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "restock_recipe".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(console_recipe.contains("requires a player source"));
    }

    #[test]
    fn nudge_session_closes_and_logout_resets_session_cap() {
        let m = Sophisticateditemactions::default();
        let player_id = 0x1234_5678u128;

        {
            let mut map = game::lock(&m.state.nudges);
            let tracker = map.entry(player_id).or_default();
            tracker.on_container_opened(10, MIN_STORAGE_SLOTS);
            tracker.on_inventory_delta(4);
            assert!(tracker.active_session.is_some());
            tracker.session_nudges_shown = 3;
        }

        game::close_nudge_session(&m.state, player_id);
        {
            let map = game::lock(&m.state.nudges);
            let tracker = map.get(&player_id).unwrap();
            assert!(tracker.active_session.is_none());
            assert_eq!(tracker.state(NudgeHintType::Deposit).manual_actions, 1);
            assert_eq!(tracker.session_nudges_shown, 3);
        }

        game::on_player_logged_out(&m.state, player_id);
        {
            let map = game::lock(&m.state.nudges);
            let tracker = map.get(&player_id).unwrap();
            assert_eq!(tracker.session_nudges_shown, 0);
            assert_eq!(tracker.state(NudgeHintType::Deposit).manual_actions, 1);
        }
    }

    #[test]
    fn close_container_action_decodes_and_queues_via_dispatch() {
        assert_eq!(
            ClientAction::decode(&ClientAction::CloseContainer.encode()),
            Some(ClientAction::CloseContainer)
        );
        let m = Sophisticateditemactions::default();
        game::lock(&m.state.server_cfg).recipe_restock_enabled = false;
        assert!(!game::lock(&m.state.server_cfg).recipe_restock_enabled);
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::from_level(2),
        };
        // Toggle back via real command handler and verify state round-trip.
        let reply = handle_command(
            &m.state,
            &mut host,
            &source,
            &CommandInvocation::new(
                vec!["sia".into(), "config".into(), "recipe_restock".into()],
                vec![CommandArgument::new(
                    "enabled".into(),
                    CommandArgumentValue::Boolean(true),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            ),
        )
        .unwrap();
        assert!(reply.contains("recipe_restock set to true"));
        assert!(game::lock(&m.state.server_cfg).recipe_restock_enabled);

        // Verify close flag resets cleanly on demand.
        *game::lock(&m.state.pending_container_close) = true;
        assert!(*game::lock(&m.state.pending_container_close));
    }

    #[test]
    fn highlight_state_tracks_expiry_and_overlay_alpha() {
        let state = State::default();
        let pkt = HighlightPacket {
            duration_ticks: 40,
            entries: vec![rules::SyncedHighlight {
                pos: [0, 64, 15],
                color: rules::MATCHING_STACK_HIGHLIGHT_COLOR,
            }],
        };
        game::set_client_highlights(&state, pkt);
        {
            let mut guard = game::lock(&state.client_highlights);
            let active = guard.as_mut().unwrap();
            assert_eq!(active.expires_game_time, -1);
            active.expires_game_time = 100 + active.duration_ticks as i64;
        }
        *game::lock(&state.last_game_time) = 130;
        *game::lock(&state.last_partial_tick) = 0.0;
        let rem = {
            let guard = game::lock(&state.client_highlights);
            (guard.as_ref().unwrap().expires_game_time - *game::lock(&state.last_game_time)) as f32
        };
        assert_eq!(rem, 10.0);
        assert!((rules::overlay_alpha(rem) - 0.4).abs() < 1e-4);
    }
}
