//! Horizon port of Rechiseled: Chipped (`rechiseled_chipped`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, tested in `tests/logic`).
//! Horizon host glue, reload listener, and commands live here and in `game.rs`.
//!
//! Asset policy: `CLEAN_ROOM_ORIGINAL`. Standalone clean-room Rust port with zero `[[jar]]` layers;
//! runtime reload listener handles any loaded `chiseling_recipes` data packs:
//! `data/rechiseled_chipped/chiseling_recipes` (275 `rechiseled:chiseling` JSON files)
//! and `assets/rechiseled_chipped` (empty `en_us.json` `{}`).

pub mod rules;
mod game;

use game::{HostSnapshot, ReloadSnapshot, SyncSnapshot};
use mod_api::*;
use rules::{ChiselingIndex, ScrollState};
use std::sync::{Arc, Mutex, MutexGuard};

/// Server command usages registered by this mod.
pub const COMMANDS: [&str; 5] = [
    "rechiseled_chipped status",
    "rechiseled_chipped lookup <item:id>",
    "rechiseled_chipped check <from:id> <to:id>",
    "rechiseled_chipped group <group:id>",
    "rechiseled_chipped list <page:integer(1,1000)>",
];

/// Shared mod state across hooks and reload listeners.
#[derive(Default)]
pub struct State {
    reload: Mutex<ReloadSnapshot>,
    host_data: Mutex<HostSnapshot>,
    index: Mutex<ChiselingIndex>,
    sync: Mutex<SyncSnapshot>,
    scroll: Mutex<ScrollState>,
}

impl State {
    fn lock_reload(&self) -> MutexGuard<'_, ReloadSnapshot> {
        self.reload.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_host_data(&self) -> MutexGuard<'_, HostSnapshot> {
        self.host_data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_index(&self) -> MutexGuard<'_, ChiselingIndex> {
        self.index.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_sync(&self) -> MutexGuard<'_, SyncSnapshot> {
        self.sync.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_scroll(&self) -> MutexGuard<'_, ScrollState> {
        self.scroll.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Rebuild the merged index and status snapshot from both sources.
    /// Lock order is strictly `reload` -> `host_data` -> `index` -> `sync`.
    fn rebuild_merged(&self) {
        let reload_snap = self.lock_reload().clone();
        let host_snap = self.lock_host_data().clone();
        let (merged_index, merged_sync) = game::merge_sources(&reload_snap, &host_snap);
        *self.lock_index() = merged_index;
        *self.lock_sync() = merged_sync;
    }

    /// Publish newly reloaded `data/*/chiseling_recipes/*.json` data and rebuild.
    pub(crate) fn publish_reload(&self, snapshot: ReloadSnapshot) {
        *self.lock_reload() = snapshot;
        self.rebuild_merged();
    }

    /// Refresh peer-mod / `host.recipes_of_type` data without discarding reload data.
    fn refresh(&self, host: &dyn Host) {
        let host_snap = game::collect_from_host(host);
        *self.lock_host_data() = host_snap;
        self.rebuild_merged();
    }
}

/// Server reload listener consuming `data/*/chiseling_recipes/*.json` from enabled packs and `[[jar]]`.
struct ChiselingReloadListener {
    state: Arc<State>,
}

impl ServerReloadListener for ChiselingReloadListener {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        let snapshot = game::load_from_reload_context(context);
        let state = Arc::clone(&self.state);
        Ok(<dyn ReloadApply>::new(move || {
            state.publish_reload(snapshot);
        }))
    }
}

#[derive(Default)]
pub struct RechiseledChipped {
    state: Arc<State>,
}

impl RechiseledChipped {
    /// Execute a parsed command invocation, returning `Some(line)` if handled.
    pub fn handle_command(
        &self,
        host: &dyn Host,
        command: &CommandInvocation,
    ) -> Option<String> {
        let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["rechiseled_chipped", "status"] => {
                let snap = self.state.lock_sync().clone();
                Some(game::format_status(&snap))
            }
            ["rechiseled_chipped", "lookup"] => {
                let Some(id) = command
                    .argument("item")
                    .and_then(|v| game::id_arg_str(host, v))
                else {
                    return Some("rechiseled_chipped: invalid or missing <item> argument".into());
                };
                let idx = self.state.lock_index();
                Some(game::format_lookup(&id, &idx))
            }
            ["rechiseled_chipped", "check"] => {
                let (Some(from_id), Some(to_id)) = (
                    command
                        .argument("from")
                        .and_then(|v| game::id_arg_str(host, v)),
                    command
                        .argument("to")
                        .and_then(|v| game::id_arg_str(host, v)),
                ) else {
                    return Some(
                        "rechiseled_chipped: invalid or missing <from> or <to> argument".into(),
                    );
                };
                let idx = self.state.lock_index();
                Some(game::format_check(&from_id, &to_id, &idx))
            }
            ["rechiseled_chipped", "group"] => {
                let Some(group_id) = command
                    .argument("group")
                    .and_then(|v| game::id_arg_str(host, v))
                else {
                    return Some("rechiseled_chipped: invalid or missing <group> argument".into());
                };
                let idx = self.state.lock_index();
                Some(game::format_group(&group_id, &idx))
            }
            ["rechiseled_chipped", "list"] => {
                let page = match command.argument("page") {
                    Some(CommandArgumentValue::Integer(p)) if *p >= 1 => *p as usize,
                    _ => 1,
                };
                let idx = self.state.lock_index();
                Some(game::format_list(page, &idx))
            }
            _ => None,
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for RechiseledChipped {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Intentionally does NOT register `rechiseled:chiseling` because that recipe type
        // belongs to the `rechiseled` namespace. We read `data/*/chiseling_recipes/*.json`
        // via `ServerReloadListener` and also merge any `rechiseled:chiseling` recipes
        // published through `host.recipes_of_type`.
        let mut scroll = self.state.lock_scroll();
        *scroll = ScrollState::new(9, 4, 0);
    }

    fn add_server_reload_listeners(
        &self,
        _host: &dyn Host,
        event: &mut AddServerReloadListenersEvent<'_>,
    ) {
        let (Ok(id), Ok(converter)) = (
            Identifier::from_parts(rules::MOD_ID, "chiseling_recipes"),
            FileToIdConverter::json("chiseling_recipes"),
        ) else {
            return;
        };
        let listener = Arc::new(ChiselingReloadListener {
            state: Arc::clone(&self.state),
        });
        let _ = event.listeners.add_listener(id, converter, listener);
    }

    fn level_load(&self, host: &mut dyn ServerHost, _event: &mut LevelLoadEvent<'_>) {
        self.state.refresh(&*host);
    }

    fn tags_updated(&self, host: HostSide, _event: &mut TagsUpdatedEvent) {
        if let HostSide::Server(server) = host {
            self.state.refresh(&*server);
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
        let Some(line) = self.handle_command(&*host, event.command) else {
            return Flow::Continue;
        };
        game::feedback(host, line);
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        // Track clean-room scroll offset passively; never swallow events on other screens
        // because Horizon does not expose Rechiseled's client widget tree for cross-mod injection.
        let dy = event.scroll[1];
        if dy != 0.0 {
            let step = if dy > 0.0 { -1 } else { 1 };
            self.state.lock_scroll().scroll_by(step);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::{self, FakeHost};

    struct MockListeners {
        registered: Vec<(Identifier, (String, String))>,
    }

    impl ServerReloadListeners for MockListeners {
        fn add_listener(
            &mut self,
            id: Identifier,
            converter: FileToIdConverter,
            _listener: Arc<dyn ServerReloadListener>,
        ) -> Result<(), ReloadOrderError> {
            self.registered.push((id, (&converter).into()));
            Ok(())
        }
        fn add_retained(
            &mut self,
            id: Identifier,
            converter: FileToIdConverter,
            _listener: Arc<dyn ServerReloadListener>,
            _retained: Arc<dyn std::any::Any + Send + Sync>,
        ) -> Result<(), ReloadOrderError> {
            self.registered.push((id, (&converter).into()));
            Ok(())
        }
        fn add_dependency(
            &mut self,
            _first: Identifier,
            _second: Identifier,
        ) -> Result<(), ReloadOrderError> {
            Ok(())
        }
        fn get_registry(&self) -> Vec<Identifier> {
            self.registered.iter().map(|(id, _)| id.clone()).collect()
        }
        fn get_graph(&self) -> Vec<(Identifier, Identifier)> {
            Vec::new()
        }
        fn get_last_vanilla_listener(&self) -> Identifier {
            VanillaServerListeners::functions()
        }
    }

    fn console_source() -> CommandSource {
        CommandSource::Console {
            permission: PermissionLevel::Admins,
        }
    }

    fn make_invocation(literals: &[&str], arguments: Vec<CommandArgument>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            arguments,
            DimensionKey::OVERWORLD,
            [0.0; 3],
        )
    }

    fn run_cmd(mod_impl: &RechiseledChipped, host: &mut FakeHost, inv: &CommandInvocation) -> (Flow, String) {
        let src = console_source();
        let mut ev = RunModCommandEvent {
            source: &src,
            command: inv,
            cancelled: false,
        };
        let flow = mod_impl.run_mod_command(host, &mut ev);
        let msg = host
            .commands
            .feedback
            .last()
            .map(|t| format!("{t:?}"))
            .unwrap_or_default();
        (flow, msg)
    }

    fn sample_reload_snapshot() -> ReloadSnapshot {
        let acacia = rules::parse_chiseling_recipe_json(
            "rechiseled_chipped:acacia_planks",
            r#"{"type":"rechiseled:chiseling","entries":[{"item":"minecraft:acacia_planks"},{"item":"chipped:boxed_acacia_planks"}],"overwrite":false}"#,
        )
        .unwrap();
        let torch = rules::parse_chiseling_recipe_json(
            "rechiseled_chipped:torch",
            r#"{"type":"rechiseled:chiseling","entries":[{"item":"minecraft:torch"},{"item":"chipped:acacia_torch"}],"overwrite":false}"#,
        )
        .unwrap();
        let wall_torch = rules::parse_chiseling_recipe_json(
            "rechiseled_chipped:wall_torch",
            r#"{"type":"rechiseled:chiseling","entries":[{"item":"minecraft:torch"},{"item":"chipped:acacia_torch"}],"overwrite":false}"#,
        )
        .unwrap();
        ReloadSnapshot {
            applied: true,
            seen: 4,
            invalid: 1,
            recipes: vec![acacia, torch, wall_torch],
        }
    }

    #[test]
    fn registers_cleanly_and_pushes_all_commands() {
        let entries = vec![ModEntry::new(
            "rechiseled_chipped",
            Box::new(RechiseledChipped::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mod_impl = RechiseledChipped::default();
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut event = RegisterCommandsEvent { commands: &mut cmds };
            mod_impl.register_commands(&mut host, &mut event);
            let usages: Vec<&str> = cmds.iter().map(|c| c.usage.as_str()).collect();
            assert_eq!(usages, COMMANDS);
        });
    }

    #[test]
    fn registers_chiseling_recipes_server_reload_listener() {
        let entries = vec![ModEntry::new(
            "rechiseled_chipped",
            Box::new(RechiseledChipped::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mod_impl = RechiseledChipped::default();
            let host = FakeHost::new();
            let mut listeners = MockListeners {
                registered: Vec::new(),
            };
            let mut event = AddServerReloadListenersEvent {
                listeners: &mut listeners,
            };
            mod_impl.add_server_reload_listeners(&host, &mut event);
            assert_eq!(listeners.registered.len(), 1);
            assert_eq!(
                listeners.registered[0].0.to_string(),
                "rechiseled_chipped:chiseling_recipes"
            );
            assert_eq!(
                listeners.registered[0].1,
                ("chiseling_recipes".to_owned(), ".json".to_owned())
            );
        });
    }

    #[test]
    fn status_command_reports_reload_and_host_metrics() {
        let entries = vec![ModEntry::new(
            "rechiseled_chipped",
            Box::new(RechiseledChipped::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mod_impl = RechiseledChipped::default();
            let mut host = FakeHost::new();

            // Before reload applies
            let inv = make_invocation(&["rechiseled_chipped", "status"], Vec::new());
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("reload_applied=no"), "msg={msg}");
            assert!(msg.contains("275"), "msg={msg}");
            assert!(msg.contains("6865"), "msg={msg}");

            // After reload applies + host refresh merges, reload data is preserved
            mod_impl.state.publish_reload(sample_reload_snapshot());
            let host_recipe = rules::parse_chiseling_recipe_json(
                "rechiseled:acacia_planks",
                r#"{"type":"rechiseled:chiseling","entries":[{"block":"minecraft:acacia_planks"},{"block":"rechiseled:acacia_planks_beams"}],"overwrite":false}"#,
            )
            .unwrap();
            *mod_impl.state.lock_host_data() = HostSnapshot {
                chipped_loaded: true,
                rechiseled_loaded: true,
                recipes_seen: 1,
                recipes_invalid: 0,
                chipped_items_registered: 6865,
                recipes: vec![host_recipe],
            };
            mod_impl.state.rebuild_merged();

            let (flow, msg) = run_cmd(&mod_impl, &mut host, &inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("reload_applied=yes"), "msg={msg}");
            assert!(msg.contains("reload_seen=4"), "msg={msg}");
            assert!(msg.contains("reload_invalid=1"), "msg={msg}");
            assert!(msg.contains("chipped=yes (6865 items)"), "msg={msg}");
            assert!(msg.contains("rechiseled=yes"), "msg={msg}");
            assert!(msg.contains("loaded_groups=4"), "msg={msg}");
            assert!(msg.contains("unique_bases=2"), "msg={msg}");
            assert!(msg.contains("unique_items=5"), "msg={msg}");

            // Subsequent empty host refresh must NOT wipe reload-listener recipes
            *mod_impl.state.lock_host_data() = HostSnapshot::default();
            mod_impl.state.rebuild_merged();
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("loaded_groups=3"), "msg={msg}");
            assert!(msg.contains("unique_items=4"), "msg={msg}");
        });
    }

    #[test]
    fn lookup_check_group_and_list_commands_accept_id_and_item_args() {
        let entries = vec![ModEntry::new(
            "rechiseled_chipped",
            Box::new(RechiseledChipped::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mod_impl = RechiseledChipped::default();
            let mut host = FakeHost::new();
            host.registries
                .resolve_items([Identifier::parse("minecraft:acacia_planks").unwrap()])
                .unwrap();

            mod_impl.state.publish_reload(sample_reload_snapshot());

            // lookup via <item:id> (String)
            let lookup_str = make_invocation(
                &["rechiseled_chipped", "lookup"],
                vec![CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::String("minecraft:acacia_planks".into()),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &lookup_str);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("chipped:boxed_acacia_planks"), "msg={msg}");
            assert!(msg.contains("rechiseled_chipped:acacia_planks"), "msg={msg}");

            // lookup via Item fallback
            let acacia = host
                .item_key(&Identifier::parse("minecraft:acacia_planks").unwrap())
                .unwrap();
            let lookup_item = make_invocation(
                &["rechiseled_chipped", "lookup"],
                vec![CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::Item(ItemStack::new(acacia, 1).unwrap()),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &lookup_item);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("chipped:boxed_acacia_planks"), "msg={msg}");

            // check OK across torch/wall_torch reports both shared groups
            let ok_inv = make_invocation(
                &["rechiseled_chipped", "check"],
                vec![
                    CommandArgument::new(
                        "from".into(),
                        CommandArgumentValue::String("minecraft:torch".into()),
                    ),
                    CommandArgument::new(
                        "to".into(),
                        CommandArgumentValue::String("chipped:acacia_torch".into()),
                    ),
                ],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &ok_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("OK"), "msg={msg}");
            assert!(msg.contains("rechiseled_chipped:torch"), "msg={msg}");
            assert!(msg.contains("rechiseled_chipped:wall_torch"), "msg={msg}");

            // check NO
            let no_inv = make_invocation(
                &["rechiseled_chipped", "check"],
                vec![
                    CommandArgument::new(
                        "from".into(),
                        CommandArgumentValue::String("minecraft:acacia_planks".into()),
                    ),
                    CommandArgument::new(
                        "to".into(),
                        CommandArgumentValue::String("minecraft:stone".into()),
                    ),
                ],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &no_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("NO shared"), "msg={msg}");

            // check invalid id argument
            let bad_inv = make_invocation(
                &["rechiseled_chipped", "lookup"],
                vec![CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::String("Bad:ID".into()),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &bad_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("invalid or missing"), "msg={msg}");

            // group hit and miss
            let group_inv = make_invocation(
                &["rechiseled_chipped", "group"],
                vec![CommandArgument::new(
                    "group".into(),
                    CommandArgumentValue::String("rechiseled_chipped:wall_torch".into()),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &group_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("base=minecraft:torch"), "msg={msg}");
            assert!(msg.contains("2 entries"), "msg={msg}");

            let missing_group_inv = make_invocation(
                &["rechiseled_chipped", "group"],
                vec![CommandArgument::new(
                    "group".into(),
                    CommandArgumentValue::String("rechiseled_chipped:nonexistent".into()),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &missing_group_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("not indexed"), "msg={msg}");

            // list page 1 and empty page 99
            let list_inv = make_invocation(
                &["rechiseled_chipped", "list"],
                vec![CommandArgument::new(
                    "page".into(),
                    CommandArgumentValue::Integer(1),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &list_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("page 1/1 (3 total)"), "msg={msg}");
            assert!(msg.contains("rechiseled_chipped:acacia_planks"), "msg={msg}");

            let empty_list_inv = make_invocation(
                &["rechiseled_chipped", "list"],
                vec![CommandArgument::new(
                    "page".into(),
                    CommandArgumentValue::Integer(99),
                )],
            );
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &empty_list_inv);
            assert_eq!(flow, Flow::Cancel);
            assert!(msg.contains("page 99 empty"), "msg={msg}");
        });
    }

    #[test]
    fn unrelated_command_returns_continue() {
        let entries = vec![ModEntry::new(
            "rechiseled_chipped",
            Box::new(RechiseledChipped::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mod_impl = RechiseledChipped::default();
            let mut host = FakeHost::new();
            let inv = make_invocation(&["other_mod", "ping"], Vec::new());
            let (flow, msg) = run_cmd(&mod_impl, &mut host, &inv);
            assert_eq!(flow, Flow::Continue);
            assert!(msg.is_empty());
        });
    }
}
