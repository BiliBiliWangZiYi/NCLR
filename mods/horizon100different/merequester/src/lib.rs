//! Horizon port of ME Requester (`merequester`).
//!
//! Pure domain rules live in [`rules`] (zero Horizon types, unit-tested in `tests/logic/`).
//! Horizon host glue lives in [`game`] and this crate root.

pub mod rules;
mod game;

use game::State;
use mod_api::*;
use rules::{
    EXPORTED_REQUESTS_COMPONENT, REQUESTER_BLOCK, REQUESTER_TERMINAL_ITEM,
    WIRELESS_REQUESTER_TERMINAL_ITEM,
};
use std::sync::Arc;

/// All command usages registered by ME Requester.
pub const COMMANDS: &[&str] = &[
    "merequester help",
    "merequester list [query:word]",
    "merequester status <pos:block_pos>",
    "merequester set <pos:block_pos> <slot:integer> <item:id> <amount:integer> <batch:integer>",
    "merequester toggle <pos:block_pos> <slot:integer> <enabled:boolean>",
    "merequester clear <pos:block_pos> <slot:integer>",
    "merequester rename <pos:block_pos> <name:text>",
    "merequester stock <item:id> <amount:integer>",
    "merequester pattern <item:id> <enabled:boolean>",
    "merequester tick",
];

fn parse_ident(id: &str) -> Option<Identifier> {
    let (ns, path) = id.split_once(':')?;
    Identifier::from_parts(ns, path).ok()
}

/// Horizon mod entrypoint for ME Requester.
#[derive(Default)]
pub struct Merequester {
    state: Arc<State>,
}

impl Merequester {
    /// Creates a new instance backed by the provided shared state (useful in tests).
    pub fn with_state(state: Arc<State>) -> Self {
        Self { state }
    }

    /// Returns a handle to the shared runtime state.
    pub fn state(&self) -> Arc<State> {
        self.state.clone()
    }
}

#[mod_api::horizon_mod]
impl Hooks for Merequester {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {}

    fn component_types(
        &self,
        _context: &RegistrationContext,
        event: &mut ComponentTypesEvent<'_>,
    ) {
        event.types.push(EXPORTED_REQUESTS_COMPONENT.to_string());
    }

    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let mods = host.mods();
        let has_ae2 = mods.get("ae2").is_some();
        let has_ae2wtlib = mods.get("ae2wtlib").is_some();
        collect_optional_data_files(has_ae2, has_ae2wtlib, event.files);
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab == "minecraft:functional_blocks" {
            for id in [
                rules::REQUESTER_ITEM,
                REQUESTER_TERMINAL_ITEM,
                WIRELESS_REQUESTER_TERMINAL_ITEM,
            ] {
                if let Some(ident) = parse_ident(id)
                    && let Some(key) = host.item_key(&ident)
                {
                    event.items.push(ItemStack::of(key));
                }
            }
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        game::load_world(&self.state, host);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        game::save_world(&self.state, host);
    }

    fn world_lifecycle(&self, host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent<'_>) {
        if matches!(event.phase, WorldPhase::WorldCloseFinal) {
            game::save_world(&self.state, host);
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            let _ = game::step_all(&self.state, host, false);
        }
    }

    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        let block = event.state.block().id(host);
        if block != REQUESTER_BLOCK {
            return Flow::Continue;
        }
        let dim = host.dimension().to_string();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mut req = rules::Requester::new(&dim, pos, &self.state.config);
        let (facing, spin) = game::orientation_at(host, &dim, pos);
        req.set_orientation(facing, spin);
        game::lock(&self.state.registry).insert(req);
        Flow::Continue
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let block = event.state.block().id(host);
        if block == REQUESTER_BLOCK {
            let dim = host.dimension().to_string();
            let drops = game::lock(&self.state.registry)
                .remove(&dim, event.pos)
                .map(|r| r.drain_drops())
                .unwrap_or_default();
            game::lock(&self.state.pending_jobs)
                .retain(|_, job| !(job.dimension == dim && job.pos == event.pos));
            if let Some(level) = host.level(&dim) {
                for (item_id, mut remaining) in drops {
                    if let Some(ident) = parse_ident(&item_id)
                        && let Some(key) = host.item_key(&ident)
                    {
                        let max_stack = i64::from(host.max_stack_size(key).unwrap_or(64).max(1));
                        while remaining > 0 {
                            let count = remaining.min(max_stack) as u32;
                            if let Some(stack) = ItemStack::new(key, count) {
                                let _ = level.pop_resource(host, event.pos, stack);
                            }
                            remaining -= i64::from(count);
                        }
                    }
                }
            }
        }
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let dim = click.dimension.key().id();
        let is_req = match &host {
            HostSide::Server(h) => game::is_requester_block(&**h, dim, click.pos),
            HostSide::Client(h) => game::is_requester_block(&**h, dim, click.pos),
        };
        if !is_req {
            return Flow::Continue;
        }
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let sneaking = host
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if sneaking && click.stack.is_some() {
            return Flow::Continue;
        }
        *event.use_item = TriState::False;
        if click.hand == Hand::Main {
            let _ = game::ensure_requester(&self.state, &*host, dim, click.pos);
            let msg = game::lock(&self.state.registry)
                .get(dim, click.pos)
                .map(game::format_requester_detail)
                .unwrap_or_else(|| "ME Requester: not registered.".to_string());
            game::tell(host, click.player, msg);
        }
        *event.cancellation_result = InteractionResult::SuccessServer;
        Flow::Cancel
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let id = game::item_id(&*host, event.click.stack);
        if id != REQUESTER_TERMINAL_ITEM && id != WIRELESS_REQUESTER_TERMINAL_ITEM {
            return Flow::Continue;
        }
        if event.click.hand == Hand::Main {
            let listing = game::format_terminal_listing(&self.state, "");
            game::tell(host, event.click.player, listing);
        }
        *event.cancellation_result = InteractionResult::SuccessServer;
        Flow::Cancel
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
        match run_command(&self.state, host, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }
}

/// Collects optional cross-mod recipes and recipe advancements (MC 26.4.1 schema) gated on
/// whether `ae2` and `ae2wtlib` are actually loaded.
pub fn collect_optional_data_files(
    has_ae2: bool,
    has_ae2wtlib: bool,
    out: &mut Vec<(String, Vec<u8>)>,
) {
    if !has_ae2 {
        return;
    }
    const AE2_FILES: &[(&str, &str)] = &[
        (
            "recipe/merequester:requester",
            r##"{"type":"minecraft:crafting_shaped","pattern":["eie","apa","csc"],"key":{"e":"#c:ingots/iron","i":"#ae2:interface","a":"ae2:crafting_accelerator","p":"ae2:engineering_processor","c":"#c:ingots/copper","s":"minecraft:amethyst_shard"},"result":{"id":"merequester:requester"}}"##,
        ),
        (
            "recipe/merequester:requester_terminal",
            r##"{"type":"minecraft:crafting_shapeless","ingredients":["#ae2:illuminated_panel","ae2:logic_processor","merequester:requester"],"result":{"id":"merequester:requester_terminal"}}"##,
        ),
        (
            "advancement/merequester:recipes/requester",
            r#"{"parent":"minecraft:recipes/root","rewards":{"recipes":["merequester:requester"]},"criteria":{"has_item":{"trigger":"minecraft:inventory_changed","conditions":{"items":[{"items":"ae2:engineering_processor"}]}},"has_the_recipe":{"trigger":"minecraft:recipe_unlocked","conditions":{"recipes":"merequester:requester"}}},"requirements":[["has_item","has_the_recipe"]]}"#,
        ),
        (
            "advancement/merequester:recipes/requester_terminal",
            r#"{"parent":"minecraft:recipes/root","rewards":{"recipes":["merequester:requester_terminal"]},"criteria":{"has_item":{"trigger":"minecraft:inventory_changed","conditions":{"items":[{"items":"merequester:requester"}]}},"has_the_recipe":{"trigger":"minecraft:recipe_unlocked","conditions":{"recipes":"merequester:requester_terminal"}}},"requirements":[["has_item","has_the_recipe"]]}"#,
        ),
    ];
    for (path, json) in AE2_FILES {
        out.push(((*path).to_string(), json.as_bytes().to_vec()));
    }
    if has_ae2wtlib {
        const WTLIB_FILES: &[(&str, &str)] = &[
            (
                "recipe/merequester:wireless/wireless_requester_terminal",
                r#"{"type":"minecraft:crafting_shaped","pattern":["a","b","c"],"key":{"a":"ae2:wireless_receiver","b":"merequester:requester_terminal","c":"ae2:dense_energy_cell"},"result":{"id":"merequester:wireless_requester_terminal"}}"#,
            ),
            (
                "advancement/merequester:recipes/wireless_requester_terminal",
                r#"{"parent":"minecraft:recipes/root","rewards":{"recipes":["merequester:wireless/wireless_requester_terminal"]},"criteria":{"has_item":{"trigger":"minecraft:inventory_changed","conditions":{"items":[{"items":"merequester:requester_terminal"}]}},"has_the_recipe":{"trigger":"minecraft:recipe_unlocked","conditions":{"recipes":"merequester:wireless/wireless_requester_terminal"}}},"requirements":[["has_item","has_the_recipe"]]}"#,
            ),
        ];
        for (path, json) in WTLIB_FILES {
            out.push(((*path).to_string(), json.as_bytes().to_vec()));
        }
    }
}

/// Dispatches `/merequester ...` commands. Returns `None` for unrelated commands.
pub fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    command: &CommandInvocation,
) -> Option<String> {
    let dim = command
        .dimension
        .id(host)
        .unwrap_or_else(|| host.dimension().to_string());
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    run_command_parts(state, host, &dim, &words, |name| command.argument(name))
}

/// Core command dispatcher testable without constructing `#[non_exhaustive]` `CommandInvocation`.
pub fn run_command_parts<'a>(
    state: &State,
    host: &mut dyn ServerHost,
    dim: &str,
    words: &[&str],
    arg: impl Fn(&str) -> Option<&'a CommandArgumentValue>,
) -> Option<String> {
    if words.first() != Some(&"merequester") {
        return None;
    }
    let dim = dim.to_string();

    let reply = match words {
        ["merequester", "help"] => [
            "ME Requester commands:",
            "  /merequester list [query]",
            "  /merequester status <x y z>",
            "  /merequester set <x y z> <slot> <item:id> <amount> <batch>",
            "  /merequester toggle <x y z> <slot> <true|false>",
            "  /merequester clear <x y z> <slot>",
            "  /merequester rename <x y z> <name>",
            "  /merequester stock <item:id> <amount>",
            "  /merequester pattern <item:id> <true|false>",
            "  /merequester tick",
        ]
        .join("\n"),

        ["merequester", "list"] => {
            let query = match arg("query") {
                Some(CommandArgumentValue::String(s)) => s.as_str(),
                _ => "",
            };
            game::format_terminal_listing(state, query)
        }

        ["merequester", "status"] => {
            let Some(CommandArgumentValue::BlockPos(pos)) = arg("pos") else {
                return Some("Usage: /merequester status <x y z>".to_string());
            };
            let pos = *pos;
            if !game::ensure_requester(state, &*host, &dim, pos) {
                return Some(format!(
                    "No ME Requester registered or placed at ({}, {}, {}) in {}.",
                    pos[0], pos[1], pos[2], dim
                ));
            }
            game::lock(&state.registry)
                .get(&dim, pos)
                .map(game::format_requester_detail)
                .unwrap_or_else(|| "ME Requester not found.".to_string())
        }

        ["merequester", "set"] => {
            let (
                Some(CommandArgumentValue::BlockPos(pos)),
                Some(CommandArgumentValue::Integer(slot)),
                Some(CommandArgumentValue::String(item)),
                Some(CommandArgumentValue::Integer(amount)),
                Some(CommandArgumentValue::Integer(batch)),
            ) = (
                arg("pos"),
                arg("slot"),
                arg("item"),
                arg("amount"),
                arg("batch"),
            )
            else {
                return Some(
                    "Usage: /merequester set <x y z> <slot> <item:id> <amount> <batch>"
                        .to_string(),
                );
            };
            let pos = *pos;
            let Ok(slot_idx) = usize::try_from(*slot) else {
                return Some(format!("Invalid slot index: {slot}"));
            };
            if !game::ensure_requester(state, &*host, &dim, pos) {
                return Some(format!(
                    "No ME Requester at ({}, {}, {}) in {}.",
                    pos[0], pos[1], pos[2], dim
                ));
            }
            let res = game::lock(&state.registry)
                .get_mut(&dim, pos)
                .map(|r| {
                    r.configure_slot(
                        slot_idx,
                        true,
                        Some(item.clone()),
                        i64::from(*amount),
                        i64::from(*batch),
                    )
                });
            match res {
                Some(Ok(())) => format!(
                    "Configured slot {} @ ({}, {}, {}) -> {} (target={}, batch={}).",
                    slot_idx, pos[0], pos[1], pos[2], item, amount, batch
                ),
                Some(Err(err)) => format!("Failed to configure slot {slot_idx}: {err:?}"),
                None => "ME Requester not found.".to_string(),
            }
        }

        ["merequester", "toggle"] => {
            let (
                Some(CommandArgumentValue::BlockPos(pos)),
                Some(CommandArgumentValue::Integer(slot)),
                Some(CommandArgumentValue::Boolean(enabled)),
            ) = (arg("pos"), arg("slot"), arg("enabled"))
            else {
                return Some("Usage: /merequester toggle <x y z> <slot> <enabled>".to_string());
            };
            let pos = *pos;
            let Ok(slot_idx) = usize::try_from(*slot) else {
                return Some(format!("Invalid slot index: {slot}"));
            };
            if !game::ensure_requester(state, &*host, &dim, pos) {
                return Some(format!(
                    "No ME Requester at ({}, {}, {}) in {}.",
                    pos[0], pos[1], pos[2], dim
                ));
            }
            match game::lock(&state.registry)
                .get_mut(&dim, pos)
                .map(|r| r.toggle_slot(slot_idx, *enabled))
            {
                Some(Ok(())) => format!(
                    "Slot {} @ ({}, {}, {}) set to {}.",
                    slot_idx,
                    pos[0],
                    pos[1],
                    pos[2],
                    if *enabled { "enabled" } else { "disabled" }
                ),
                Some(Err(err)) => format!("Failed to toggle slot {slot_idx}: {err:?}"),
                None => "ME Requester not found.".to_string(),
            }
        }

        ["merequester", "clear"] => {
            let (
                Some(CommandArgumentValue::BlockPos(pos)),
                Some(CommandArgumentValue::Integer(slot)),
            ) = (arg("pos"), arg("slot"))
            else {
                return Some("Usage: /merequester clear <x y z> <slot>".to_string());
            };
            let pos = *pos;
            let Ok(slot_idx) = usize::try_from(*slot) else {
                return Some(format!("Invalid slot index: {slot}"));
            };
            if !game::ensure_requester(state, &*host, &dim, pos) {
                return Some(format!(
                    "No ME Requester at ({}, {}, {}) in {}.",
                    pos[0], pos[1], pos[2], dim
                ));
            }
            match game::lock(&state.registry)
                .get_mut(&dim, pos)
                .map(|r| r.clear_slot(slot_idx))
            {
                Some(Ok(())) => format!(
                    "Cleared slot {} @ ({}, {}, {}).",
                    slot_idx, pos[0], pos[1], pos[2]
                ),
                Some(Err(err)) => format!("Failed to clear slot {slot_idx}: {err:?}"),
                None => "ME Requester not found.".to_string(),
            }
        }

        ["merequester", "rename"] => {
            let (
                Some(CommandArgumentValue::BlockPos(pos)),
                Some(CommandArgumentValue::String(name)),
            ) = (arg("pos"), arg("name"))
            else {
                return Some("Usage: /merequester rename <x y z> <name>".to_string());
            };
            let pos = *pos;
            if !game::ensure_requester(state, &*host, &dim, pos) {
                return Some(format!(
                    "No ME Requester at ({}, {}, {}) in {}.",
                    pos[0], pos[1], pos[2], dim
                ));
            }
            let trimmed = name.trim();
            if let Some(r) = game::lock(&state.registry).get_mut(&dim, pos) {
                r.custom_name = (!trimmed.is_empty()).then(|| trimmed.to_string());
            }
            format!(
                "Renamed ME Requester @ ({}, {}, {}) to '{}'.",
                pos[0],
                pos[1],
                pos[2],
                if trimmed.is_empty() {
                    "ME Requester"
                } else {
                    trimmed
                }
            )
        }

        ["merequester", "stock"] => {
            let (
                Some(CommandArgumentValue::String(item)),
                Some(CommandArgumentValue::Integer(amount)),
            ) = (arg("item"), arg("amount"))
            else {
                return Some("Usage: /merequester stock <item:id> <amount>".to_string());
            };
            if !rules::is_valid_id(item) {
                return Some(format!("Invalid item id: {item}"));
            }
            let val = i64::from((*amount).max(0));
            game::lock(&state.network).stock.insert(item.clone(), val);
            format!("Standalone ME stock: {item} = {val}.")
        }

        ["merequester", "pattern"] => {
            let (
                Some(CommandArgumentValue::String(item)),
                Some(CommandArgumentValue::Boolean(enabled)),
            ) = (arg("item"), arg("enabled"))
            else {
                return Some("Usage: /merequester pattern <item:id> <true|false>".to_string());
            };
            if !rules::is_valid_id(item) {
                return Some(format!("Invalid item id: {item}"));
            }
            game::lock(&state.network)
                .patterns
                .insert(item.clone(), *enabled);
            format!(
                "Standalone pattern for {item}: {}.",
                if *enabled { "enabled" } else { "disabled" }
            )
        }

        ["merequester", "tick"] => {
            let changed = game::step_all(state, host, true);
            let total = game::lock(&state.registry).len();
            format!("ME Requester tick complete: {total} requester(s), {changed} transitioned.")
        }

        _ => return None,
    };
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::NetworkAdapter;
    use mod_api::testing::{self, FakeHost};

    fn invoke(
        state: &State,
        host: &mut dyn ServerHost,
        literals: &[&str],
        args: &[(&str, CommandArgumentValue)],
    ) -> Option<String> {
        run_command_parts(state, host, "minecraft:overworld", literals, |name| {
            args.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
        })
    }

    #[test]
    fn registers_cleanly_and_declares_component() {
        let entries = vec![ModEntry::new("merequester", Box::new(Merequester::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(COMMANDS.iter().any(|c| c.contains("<item:id>")));
            assert!(COMMANDS.iter().all(|c| !c.contains("<name>") && !c.contains(":int>")));
        });
    }

    #[test]
    fn command_workflow_configures_ticks_and_lists_requester() {
        let state = Arc::new(State::default());
        let mod_inst = Merequester::with_state(state.clone());
        let entries = vec![ModEntry::new("merequester", Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let pos = [10, 64, -5];
            let dim = "minecraft:overworld";
            game::lock(&state.registry).insert(rules::Requester::new(dim, pos, &state.config));

            let out = invoke(
                &state,
                &mut host,
                &["merequester", "set"],
                &[
                    ("pos", CommandArgumentValue::BlockPos(pos)),
                    ("slot", CommandArgumentValue::Integer(0)),
                    ("item", CommandArgumentValue::String("minecraft:glass".into())),
                    ("amount", CommandArgumentValue::Integer(64)),
                    ("batch", CommandArgumentValue::Integer(16)),
                ],
            )
            .unwrap();
            assert!(out.contains("minecraft:glass"));
            assert!(out.contains("target=64"));

            let out = invoke(
                &state,
                &mut host,
                &["merequester", "pattern"],
                &[
                    ("item", CommandArgumentValue::String("minecraft:glass".into())),
                    ("enabled", CommandArgumentValue::Boolean(true)),
                ],
            )
            .unwrap();
            assert!(out.contains("enabled"));

            // Chained ticks (target=64, batch=16):
            // tick 1: Idle -> Request -> Plan -> Link(16)
            // tick 2: job1 finishes -> Export 16 -> Request -> Plan -> Link(16)
            // tick 3: job2 finishes -> Export 16 (stock=32) -> Link(16)
            // tick 4: job3 finishes -> Export 16 (stock=48) -> Link(16)
            // tick 5: job4 finishes -> Export 16 (stock=64) -> Idle!
            let _ = invoke(&state, &mut host, &["merequester", "tick"], &[]).unwrap();
            let st1 = invoke(
                &state,
                &mut host,
                &["merequester", "status"],
                &[("pos", CommandArgumentValue::BlockPos(pos))],
            )
            .unwrap();
            assert!(st1.contains("status=link"), "expected link, got: {st1}");

            let _ = invoke(&state, &mut host, &["merequester", "tick"], &[]).unwrap();
            assert_eq!(game::lock(&state.network).stored_amount("minecraft:glass"), 16);

            let _ = invoke(&state, &mut host, &["merequester", "tick"], &[]).unwrap();
            assert_eq!(game::lock(&state.network).stored_amount("minecraft:glass"), 32);

            let _ = invoke(&state, &mut host, &["merequester", "tick"], &[]).unwrap();
            assert_eq!(game::lock(&state.network).stored_amount("minecraft:glass"), 48);

            let _ = invoke(&state, &mut host, &["merequester", "tick"], &[]).unwrap();
            assert_eq!(game::lock(&state.network).stored_amount("minecraft:glass"), 64);

            let st5 = invoke(
                &state,
                &mut host,
                &["merequester", "status"],
                &[("pos", CommandArgumentValue::BlockPos(pos))],
            )
            .unwrap();
            assert!(
                st5.contains("[0] ON minecraft:glass (stock=64, target=64, batch=16, status=idle)"),
                "expected slot 0 idle at 64/64, got: {st5}"
            );

            // toggle, stock, help, and rename-reset coverage
            let tog = invoke(
                &state,
                &mut host,
                &["merequester", "toggle"],
                &[
                    ("pos", CommandArgumentValue::BlockPos(pos)),
                    ("slot", CommandArgumentValue::Integer(0)),
                    ("enabled", CommandArgumentValue::Boolean(false)),
                ],
            )
            .unwrap();
            assert!(tog.contains("disabled"), "expected disabled, got: {tog}");

            let stk = invoke(
                &state,
                &mut host,
                &["merequester", "stock"],
                &[
                    ("item", CommandArgumentValue::String("minecraft:glass".into())),
                    ("amount", CommandArgumentValue::Integer(48)),
                ],
            )
            .unwrap();
            assert!(stk.contains("= 48"));
            assert_eq!(game::lock(&state.network).stored_amount("minecraft:glass"), 48);

            let help = invoke(&state, &mut host, &["merequester", "help"], &[]).unwrap();
            assert!(help.contains("/merequester set"));

            let out = invoke(
                &state,
                &mut host,
                &["merequester", "rename"],
                &[
                    ("pos", CommandArgumentValue::BlockPos(pos)),
                    ("name", CommandArgumentValue::String("Smelting Stock".into())),
                ],
            )
            .unwrap();
            assert!(out.contains("Smelting Stock"));

            let out = invoke(
                &state,
                &mut host,
                &["merequester", "list"],
                &[("query", CommandArgumentValue::String("smelt".into()))],
            )
            .unwrap();
            assert!(out.contains("Smelting Stock"));
            assert!(out.contains("1/5 configured"));
        });
    }

    #[test]
    fn command_ignores_foreign_root_and_rejects_bad_slot() {
        let state = Arc::new(State::default());
        let mut host = FakeHost::new();
        assert!(invoke(&state, &mut host, &["other", "status"], &[]).is_none());

        let pos = [0, 64, 0];
        let dim = "minecraft:overworld";
        game::lock(&state.registry).insert(rules::Requester::new(dim, pos, &state.config));
        let out = invoke(
            &state,
            &mut host,
            &["merequester", "clear"],
            &[
                ("pos", CommandArgumentValue::BlockPos(pos)),
                ("slot", CommandArgumentValue::Integer(99)),
            ],
        )
        .unwrap();
        assert!(out.contains("InvalidSlot"));

        let bad_item = invoke(
            &state,
            &mut host,
            &["merequester", "stock"],
            &[
                ("item", CommandArgumentValue::String("BAD ID".into())),
                ("amount", CommandArgumentValue::Integer(1)),
            ],
        )
        .unwrap();
        assert!(bad_item.contains("Invalid item id"));
    }

    #[test]
    fn optional_data_pack_files_gated_on_ae2_and_use_26_4_1_schema() {
        let mut files = Vec::new();
        collect_optional_data_files(false, false, &mut files);
        assert!(files.is_empty());

        collect_optional_data_files(false, true, &mut files);
        assert!(files.is_empty());

        collect_optional_data_files(true, false, &mut files);
        assert_eq!(files.len(), 4);
        assert!(files.iter().all(|(p, _)| !p.contains("wireless")));

        files.clear();
        collect_optional_data_files(true, true, &mut files);
        assert_eq!(files.len(), 6);
        for (path, bytes) in &files {
            assert!(
                path.starts_with("recipe/merequester:")
                    || path.starts_with("advancement/merequester:")
            );
            let txt = std::str::from_utf8(bytes).expect("utf-8 json");
            assert!(txt.starts_with('{') && txt.ends_with('}'));
            // Ensure MC 26.4.1 schema (no legacy 1.21.1 recipe object wrappers or singular recipe key)
            assert!(!txt.contains(r#"{"item":"#), "legacy item wrapper in {path}");
            assert!(!txt.contains(r#"{"tag":"#), "legacy tag wrapper in {path}");
            assert!(!txt.contains(r#""recipe":"#), "legacy singular recipe in {path}");
        }
    }

    #[test]
    fn network_encode_decode_round_trip() {
        let mut net = rules::StandaloneNetwork::new();
        net.stock.insert("minecraft:iron_ingot".into(), 128);
        net.patterns.insert("minecraft:iron_ingot".into(), true);
        net.patterns.insert("minecraft:diamond_block".into(), false);
        let decoded = game::decode_network(&game::encode_network(&net));
        assert_eq!(decoded.stock, net.stock);
        assert_eq!(decoded.patterns, net.patterns);
    }

    #[test]
    fn persistence_round_trip_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!(
            "merequester_persist_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let state = State::default();
        let mut r = rules::Requester::new("minecraft:overworld", [1, 64, 2], &state.config);
        r.custom_name = Some("Base".into());
        r.configure_slot(0, true, Some("minecraft:stone".into()), 64, 8)
            .unwrap();
        game::lock(&state.registry).insert(r);
        game::lock(&state.network)
            .stock
            .insert("minecraft:stone".into(), 32);

        let reg_txt = game::lock(&state.registry).encode();
        let net_txt = game::encode_network(&game::lock(&state.network));
        std::fs::write(dir.join("requesters.tsv"), reg_txt).unwrap();
        std::fs::write(dir.join("network.tsv"), net_txt).unwrap();

        let reloaded_reg = rules::RequesterRegistry::decode(
            &std::fs::read_to_string(dir.join("requesters.tsv")).unwrap(),
            &state.config,
        );
        let reloaded_net =
            game::decode_network(&std::fs::read_to_string(dir.join("network.tsv")).unwrap());
        let got = reloaded_reg.get("minecraft:overworld", [1, 64, 2]).unwrap();
        assert_eq!(got.terminal_name(), "Base");
        assert_eq!(got.request(0).unwrap().key(), Some("minecraft:stone"));
        assert_eq!(reloaded_net.stock.get("minecraft:stone"), Some(&32));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
