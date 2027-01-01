//! Horizon port of Luminax (`luminax`).
//!
//! All 192 Luminax blocks (16 dye colors × 2 brightness tiers × 6 stone-based shapes) and the
//! `luminax:luminax` creative tab are declared in `data/luminax/horizon/` so Horizon validates
//! them alongside vanilla registries, recipes, loot tables, tags, and `no_shade_*` fullbright
//! models (`neoforge_data`).
//!
//! Pure rules live in [`rules`] (zero Horizon types, unit-tested in `tests/logic`). This crate
//! wires Horizon hooks, `/luminax` inspection commands, and `FakeHost` integration tests.

pub mod rules;
mod game;

use mod_api::*;

/// Registered `/luminax` command usages.
///
/// Uses `<id:text>` (greedy string) for `luminax block` because Brigadier's `word` kind rejects
/// `:` in namespaced identifiers like `luminax:white_luminax_block`.
const COMMANDS: [&str; 4] = [
    "luminax info",
    "luminax list",
    "luminax list <color:word>",
    "luminax block <id:text>",
];

#[derive(Default)]
pub struct Luminax;

impl Luminax {
    fn execute_command(cmd: rules::LuminaxCommand, is_registered: impl Fn(&str) -> bool) -> Text {
        let msg = match cmd {
            rules::LuminaxCommand::Info => {
                let loaded = rules::all_blocks()
                    .into_iter()
                    .filter(|b| is_registered(&b.full_id()))
                    .count();
                rules::info_summary(loaded)
            }
            rules::LuminaxCommand::ListAll => {
                format!(
                    "Luminax colors ({}): {}",
                    rules::COLOR_COUNT,
                    rules::COLORS.join(", ")
                )
            }
            rules::LuminaxCommand::ListColor(color) => match rules::list_color_blocks(&color) {
                Some(ids) => format!("Luminax {color} ({}): {}", ids.len(), ids.join(", ")),
                None => format!(
                    "Unknown Luminax color '{color}'. Valid: {}",
                    rules::COLORS.join(", ")
                ),
            },
            rules::LuminaxCommand::Block(raw_id) => match rules::parse_block_id(&raw_id) {
                Some(block) => {
                    let full = block.full_id();
                    let present = is_registered(&full);
                    rules::format_block_info(block, present)
                }
                None => format!("Not a Luminax block id: '{raw_id}'"),
            },
        };
        Text::literal(msg)
    }
}

#[mod_api::horizon_mod]
impl Hooks for Luminax {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {}

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&rules::MOD_ID) {
            return Flow::Continue;
        }
        let arg = match words.as_slice() {
            ["luminax", "list"] => match event.command.argument("color") {
                Some(CommandArgumentValue::String(s)) => Some(s.as_str()),
                _ => None,
            },
            ["luminax", "block"] => match event.command.argument("id") {
                Some(CommandArgumentValue::String(s)) => Some(s.as_str()),
                _ => None,
            },
            _ => None,
        };
        let Some(cmd) = rules::parse_command(&words, arg) else {
            return Flow::Continue;
        };
        let line = Self::execute_command(cmd, |id| game::is_block_registered(&*host, id));
        let _ = host.commands().feedback(line);
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::__private::{ModPhase, PhaseOwner};
    use mod_api::testing::{self, FakeHost};

    fn with_world<R>(f: impl FnOnce(FakeHost) -> R) -> R {
        let entries = vec![ModEntry::new("luminax", Box::new(Luminax::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = PhaseOwner::scope(ModPhase::World);
            f(FakeHost::new())
        })
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        with_world(|_host| {
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::all_blocks().len(), rules::TOTAL_BLOCKS);
        });
    }

    #[test]
    fn registers_four_luminax_commands() {
        with_world(|mut host| {
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            Luminax::default().register_commands(&mut host, &mut event);
            assert_eq!(commands.len(), COMMANDS.len());
            assert!(COMMANDS.contains(&"luminax block <id:text>"));
            assert!(!COMMANDS.iter().any(|u| u.contains("<id:word>")));
        });
    }

    #[test]
    fn run_mod_command_dispatches_and_ignores_foreign_commands() {
        with_world(|mut host| {
            let source = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let overworld = DimensionKey::OVERWORLD;
            let foreign = CommandInvocation::new(
                vec!["minecraft".into(), "help".into()],
                Vec::new(),
                overworld,
                [0.0; 3],
            );
            let mut ev = RunModCommandEvent {
                source: &source,
                command: &foreign,
                cancelled: false,
            };
            assert_eq!(
                Luminax::default().run_mod_command(&mut host, &mut ev),
                Flow::Continue
            );
            assert!(host.commands.feedback.is_empty());

            let unknown_sub = CommandInvocation::new(
                vec!["luminax".into(), "bogus".into()],
                Vec::new(),
                overworld,
                [0.0; 3],
            );
            let mut ev = RunModCommandEvent {
                source: &source,
                command: &unknown_sub,
                cancelled: false,
            };
            assert_eq!(
                Luminax::default().run_mod_command(&mut host, &mut ev),
                Flow::Continue
            );
            assert!(host.commands.feedback.is_empty());

            let missing_block_arg = CommandInvocation::new(
                vec!["luminax".into(), "block".into()],
                Vec::new(),
                overworld,
                [0.0; 3],
            );
            let mut ev = RunModCommandEvent {
                source: &source,
                command: &missing_block_arg,
                cancelled: false,
            };
            assert_eq!(
                Luminax::default().run_mod_command(&mut host, &mut ev),
                Flow::Continue
            );
            assert!(host.commands.feedback.is_empty());

            let list_all = CommandInvocation::new(
                vec!["luminax".into(), "list".into()],
                Vec::new(),
                overworld,
                [0.0; 3],
            );
            let mut ev = RunModCommandEvent {
                source: &source,
                command: &list_all,
                cancelled: false,
            };
            assert_eq!(
                Luminax::default().run_mod_command(&mut host, &mut ev),
                Flow::Cancel
            );
            assert_eq!(host.commands.feedback.len(), 1);
            assert!(format!("{:?}", host.commands.feedback[0]).contains("Luminax colors (16)"));

            let list_cyan = CommandInvocation::new(
                vec!["luminax".into(), "list".into()],
                vec![CommandArgument::new(
                    "color".into(),
                    CommandArgumentValue::String("cyan".into()),
                )],
                overworld,
                [0.0; 3],
            );
            let mut ev = RunModCommandEvent {
                source: &source,
                command: &list_cyan,
                cancelled: false,
            };
            assert_eq!(
                Luminax::default().run_mod_command(&mut host, &mut ev),
                Flow::Cancel
            );
            let out = format!("{:?}", host.commands.feedback[1]);
            assert!(out.contains("luminax:cyan_luminax_block"));
            assert!(out.contains("luminax:dim_cyan_luminax_button"));
            assert!(out.contains("(12)"));

            let list_bad = CommandInvocation::new(
                vec!["luminax".into(), "list".into()],
                vec![CommandArgument::new(
                    "color".into(),
                    CommandArgumentValue::String("ultraviolet".into()),
                )],
                overworld,
                [0.0; 3],
            );
            let mut ev = RunModCommandEvent {
                source: &source,
                command: &list_bad,
                cancelled: false,
            };
            assert_eq!(
                Luminax::default().run_mod_command(&mut host, &mut ev),
                Flow::Cancel
            );
            assert!(
                format!("{:?}", host.commands.feedback[2])
                    .contains("Unknown Luminax color 'ultraviolet'")
            );
        });
    }

    #[test]
    fn command_block_handles_all_six_kinds_and_invalid_ids() {
        let cases = [
            (
                "luminax:white_luminax_block",
                true,
                "template=minecraft:stone",
                "light=15",
                "pickaxe=yes",
                "tag=luminax:blocks",
            ),
            (
                "luminax:orange_luminax_slab",
                true,
                "template=minecraft:stone_slab",
                "light=15",
                "pickaxe=yes",
                "tag=luminax:slabs",
            ),
            (
                "luminax:dim_blue_luminax_stairs",
                true,
                "template=minecraft:stone_stairs",
                "light=0",
                "pickaxe=yes",
                "tag=luminax:dim_stairs",
            ),
            (
                "luminax:lime_luminax_wall",
                true,
                "template=minecraft:stone_brick_wall",
                "light=15",
                "pickaxe=yes",
                "tag=luminax:walls",
            ),
            (
                "luminax:dim_purple_luminax_pressure_plate",
                true,
                "template=minecraft:stone_pressure_plate",
                "light=0",
                "pickaxe=yes",
                "tag=luminax:dim_pressure_plates",
            ),
            (
                "dim_yellow_luminax_button",
                false,
                "template=minecraft:stone_button",
                "light=0",
                "pickaxe=no",
                "tag=luminax:dim_buttons",
            ),
        ];
        for (raw, present, tpl, light, pickaxe, tag) in cases {
            let out = format!(
                "{:?}",
                Luminax::execute_command(rules::LuminaxCommand::Block(raw.into()), |_| present)
            );
            let status = if present { "[registered]" } else { "[missing]" };
            assert!(out.contains(status), "{raw}: {out}");
            assert!(out.contains(tpl), "{raw}: {out}");
            assert!(out.contains(light), "{raw}: {out}");
            assert!(out.contains(pickaxe), "{raw}: {out}");
            assert!(out.contains(tag), "{raw}: {out}");
            assert!(out.contains("fullbright_model=true"), "{raw}: {out}");
        }
    }

    #[test]
    fn command_info_and_list_format_correctly() {
        let info = Luminax::execute_command(rules::LuminaxCommand::Info, |id| {
            id.starts_with("luminax:")
        });
        assert!(format!("{info:?}").contains("loaded=192/192"));

        let partial = Luminax::execute_command(rules::LuminaxCommand::Info, |id| {
            id.contains("white")
        });
        assert!(format!("{partial:?}").contains("loaded=12/192"));

        let bad_color = Luminax::execute_command(
            rules::LuminaxCommand::ListColor("ultraviolet".into()),
            |_| false,
        );
        assert!(format!("{bad_color:?}").contains("Unknown Luminax color"));
    }

    #[test]
    fn command_block_reports_bright_and_dim_metadata() {
        let bright = Luminax::execute_command(
            rules::LuminaxCommand::Block("luminax:white_luminax_block".into()),
            |_| true,
        );
        let sb = format!("{bright:?}");
        assert!(sb.contains("[registered]"));
        assert!(sb.contains("light=15"));
        assert!(sb.contains("template=minecraft:stone"));
        assert!(sb.contains("pickaxe=yes"));
        assert!(sb.contains("fullbright_model=true"));

        let dim_btn = Luminax::execute_command(
            rules::LuminaxCommand::Block("dim_blue_luminax_button".into()),
            |_| false,
        );
        let sd = format!("{dim_btn:?}");
        assert!(sd.contains("[missing]"));
        assert!(sd.contains("light=0"));
        assert!(sd.contains("template=minecraft:stone_button"));
        assert!(sd.contains("pickaxe=no"));
        assert!(sd.contains("tag=luminax:dim_buttons"));

        let unknown = Luminax::execute_command(
            rules::LuminaxCommand::Block("minecraft:stone".into()),
            |_| true,
        );
        assert!(format!("{unknown:?}").contains("Not a Luminax block id"));
    }
}
