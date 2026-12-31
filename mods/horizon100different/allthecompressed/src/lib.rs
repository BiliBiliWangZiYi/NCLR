//! Horizon port of AllTheCompressed (`allthecompressed`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.
//! All 1,794 blocks, items, item definitions, loot tables, tags, creative tab entries, and
//! 1,714 vanilla/self recipes + advancements are generated declaratively by `tools/build_content.py`.
//! Cross-mod recipes & advancements (1,874 each across 16 parent mods) live inline in
//! `optional_data.rs` and activate via `Hooks::data_pack_files` when their parent mod is loaded.
//!
//! Native hooks implement:
//! - `data_pack_files`: injects cross-mod recipes/advancements gated on `host.mods()`.
//! - `item_tooltip`: `OverlayBlock.appendHoverText` showing `Total blocks: <9^tier>`.
//! - `register_commands` / `run_mod_command`: `/atc info <target:id>` inspection helper.

mod game;
pub mod optional_data;
pub mod rules;

use std::collections::HashSet;
use std::sync::Mutex;

use mod_api::*;

/// ARGB gray matching vanilla tooltip metadata lines.
const TOOLTIP_COLOR_GRAY: u32 = 0xFFAAAAAA;

/// Commands registered by AllTheCompressed.
const COMMANDS: &[&str] = &["atc info <target:id>"];

#[derive(Default)]
pub struct Allthecompressed {
    /// Mod namespaces discovered during `register`, used to gate `optional_data` safely.
    loaded_mods: Mutex<HashSet<String>>,
}

impl Allthecompressed {
    /// Extract the target argument text from either `Id` or `String` values.
    fn command_target(command: &CommandInvocation) -> String {
        match command.argument("target") {
            Some(CommandArgumentValue::Id(id)) => id.to_string(),
            Some(CommandArgumentValue::String(s)) => s.clone(),
            _ => String::new(),
        }
    }

    /// Resolve a target identifier, retrying bare `minecraft:<path>` values under `allthecompressed:`.
    fn lookup_summary(raw_target: &str) -> Option<String> {
        if let Some(summary) = rules::compression_summary(raw_target) {
            return Some(summary);
        }
        if let Some(path) = raw_target.strip_prefix("minecraft:") {
            let scoped = format!("{}:{path}", rules::MOD_ID);
            return rules::compression_summary(&scoped);
        }
        None
    }

    /// Handle `/atc` command invocations. Returns `Some(reply)` when handled.
    fn handle_command(command: &CommandInvocation) -> Option<Text> {
        let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"atc") {
            return None;
        }
        let reply = match words.as_slice() {
            ["atc", "info"] => {
                let target = Self::command_target(command);
                match Self::lookup_summary(&target) {
                    Some(summary) => Text::literal(summary),
                    None => Text::literal(format!("Unknown AllTheCompressed block: {target}")),
                }
            }
            _ => Text::literal("Usage: /atc info <block_id>"),
        };
        Some(reply)
    }

    /// Build the tooltip line for an item id, if it is a compressed block (`_1x`..`_9x`).
    fn tooltip_for_id(id: &str) -> Option<(Text, u32)> {
        let parsed = rules::parse_compressed_id(id)?;
        let formatted = rules::formatted_quantity(parsed.tier)?;
        Some((
            game::translate(rules::QUANTITY_TOOLTIP_KEY, &[&formatted]),
            TOOLTIP_COLOR_GRAY,
        ))
    }
}

#[mod_api::horizon_mod]
impl Hooks for Allthecompressed {
    fn register(&self, _r: &mut dyn Registrar, ctx: &RegistrationContext) {
        let ids: HashSet<String> = ctx.mods().ids().map(str::to_owned).collect();
        if let Ok(mut guard) = self.loaded_mods.lock() {
            *guard = ids;
        }
    }

    /// Inject cross-mod compressed recipes and advancements only when each parent mod is loaded.
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let loaded: HashSet<String> = self
            .loaded_mods
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        event
            .files
            .extend(optional_data::collect_for_mods(|id| loaded.contains(id)));
    }

    /// Mirrors `OverlayBlock.appendHoverText`: appends the translated total base-block count
    /// (`9^tier`, comma-formatted) for compressed blocks (`_1x`..`_9x`).
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = event.stack.item().id(host);
        if let Some(line) = Self::tooltip_for_id(&id) {
            event.lines.push(line);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match Self::handle_command(event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(line);
                Flow::Cancel
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn make_cmd(literals: &[&str], args: Vec<CommandArgument>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args,
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "allthecompressed",
            Box::new(Allthecompressed::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("allthecompressed"));
            assert_eq!(rules::total_blocks(9), Some(387_420_489));
        });
    }

    #[test]
    fn registers_atc_command_on_fake_host() {
        let mut host = FakeHost::new();
        let mut commands = Vec::new();
        let mut event = RegisterCommandsEvent {
            commands: &mut commands,
        };
        Allthecompressed::default().register_commands(&mut host, &mut event);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].usage, "atc info <target:id>");
    }

    #[test]
    fn data_pack_files_gates_on_registered_mods_on_fake_host() {
        let mut host = FakeHost::new();
        let mut files = Vec::new();
        let mut event = DataPackFilesEvent { files: &mut files };
        Allthecompressed::default().data_pack_files(&mut host, &mut event);
        assert!(files.is_empty());

        let m = Allthecompressed::default();
        m.loaded_mods
            .lock()
            .unwrap()
            .insert("mekanism".to_owned());
        let mut gated = Vec::new();
        let mut gated_event = DataPackFilesEvent { files: &mut gated };
        m.data_pack_files(&mut host, &mut gated_event);
        assert_eq!(gated.len(), 4);
    }

    #[test]
    fn optional_data_gates_all_1874_recipes_and_advancements() {
        assert_eq!(optional_data::GATED_ENTRIES.len(), 105);
        assert!(optional_data::collect_for_mods(|_| false).is_empty());

        let mek = optional_data::collect_for_mods(|id| id == "mekanism");
        assert_eq!(mek.len(), 4); // 1 compress + 1 decompress + 2 advancements

        let atm = optional_data::collect_for_mods(|id| id == "allthemodium");
        // 12 allthemodium families x 9 tiers x 4 files = 432
        assert_eq!(atm.len(), 432);

        let all = optional_data::collect_for_mods(|_| true);
        // 1,874 recipes + 1,874 advancements = 3,748
        assert_eq!(all.len(), 3_748);

        for (path, bytes) in &all {
            let text = std::str::from_utf8(bytes).expect("utf-8 json");
            assert!(
                !text.contains("neoforge:conditions"),
                "unexpected neoforge:conditions in {path}"
            );
            if path.contains("/advancement/") {
                assert!(
                    text.contains("\"recipes\":[\"allthecompressed:"),
                    "advancement missing plural recipes in {path}: {text}"
                );
                assert!(
                    !text.contains("\"recipe\":"),
                    "advancement has singular recipe in {path}: {text}"
                );
            } else if path.contains("/recipe/") {
                assert!(
                    !text.contains("{\"item\":"),
                    "recipe has legacy item object in {path}: {text}"
                );
            }
        }
    }

    #[test]
    fn tooltip_for_compressed_vs_base_and_vanilla() {
        let (line, color) =
            Allthecompressed::tooltip_for_id("allthecompressed:cobblestone_9x").expect("9x line");
        assert_eq!(color, TOOLTIP_COLOR_GRAY);
        let rendered = format!("{line:?}");
        assert!(
            rendered.contains("tooltip.allthecompressed.quantity"),
            "got: {rendered}"
        );
        assert!(rendered.contains("387,420,489"), "got: {rendered}");

        assert!(Allthecompressed::tooltip_for_id("allthecompressed:flint_block").is_none());
        assert!(Allthecompressed::tooltip_for_id("minecraft:cobblestone").is_none());
        assert!(Allthecompressed::tooltip_for_id("allthecompressed:blaze_rod_block_1x").is_some());
    }

    #[test]
    fn handle_command_accepts_id_and_string_arguments() {
        let id_cmd = make_cmd(
            &["atc", "info"],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::Id(
                    Identifier::parse_namespaced("allthecompressed:cobblestone_9x").unwrap(),
                ),
            )],
        );
        let id_reply = format!("{:?}", Allthecompressed::handle_command(&id_cmd));
        assert!(id_reply.contains("387,420,489"), "got: {id_reply}");

        // Horizon parses bare ids like `cobblestone_9x` as `minecraft:cobblestone_9x`.
        let bare_id_cmd = make_cmd(
            &["atc", "info"],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::Id(
                    Identifier::parse_namespaced("minecraft:cobblestone_9x").unwrap(),
                ),
            )],
        );
        let bare_reply = format!("{:?}", Allthecompressed::handle_command(&bare_id_cmd));
        assert!(bare_reply.contains("387,420,489"), "got: {bare_reply}");

        let str_cmd = make_cmd(
            &["atc", "info"],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::String("blaze_rod_block_5x".into()),
            )],
        );
        let str_reply = format!("{:?}", Allthecompressed::handle_command(&str_cmd));
        assert!(str_reply.contains("59,049"), "got: {str_reply}");
        assert!(str_reply.contains("1,417,176,000"), "got: {str_reply}");
    }

    #[test]
    fn handle_command_handles_base_and_unknown_blocks() {
        let base_cmd = make_cmd(
            &["atc", "info"],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::String("flint_block".into()),
            )],
        );
        let base_reply = format!("{:?}", Allthecompressed::handle_command(&base_cmd));
        assert!(base_reply.contains("base block"), "got: {base_reply}");
        assert!(base_reply.contains("flint_block_1x"), "got: {base_reply}");

        let unknown_cmd = make_cmd(
            &["atc", "info"],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::Id(Identifier::parse_namespaced("minecraft:stone").unwrap()),
            )],
        );
        let unknown_reply = format!("{:?}", Allthecompressed::handle_command(&unknown_cmd));
        assert!(
            unknown_reply.contains("Unknown AllTheCompressed block: minecraft:stone"),
            "got: {unknown_reply}"
        );
    }

    #[test]
    fn handle_command_ignores_other_roots() {
        let other = make_cmd(&["other", "info"], vec![]);
        assert!(Allthecompressed::handle_command(&other).is_none());
    }
}
