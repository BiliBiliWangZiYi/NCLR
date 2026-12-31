//! Thin helpers bridging `rules` and Horizon host traits.

use crate::rules::{self, CommandKind, StructureEntry, WitsReport};
use mod_api::*;

/// Command usages registered by Wits on the server command tree.
pub fn command_specs() -> Vec<Command> {
    vec![
        Command::new(rules::USAGE_WITS),
        Command::op(rules::USAGE_WITSOP, rules::WITSOP_PERMISSION_LEVEL),
    ]
}

/// Build a styled copy-on-click gold component matching `§6` + `ComponentUtils.copyOnClickText(id)`.
pub fn copy_on_click_gold_text(id: &str) -> Text {
    let mut style = text::TextStyle::default();
    style.color = Some(rules::ENTRY_COLOR.to_owned());
    style.click = Some(text::TextClick::CopyToClipboard(id.to_owned()));
    style.hover = Some(TextHover::Text(Box::new(Text::translate_with_fallback(
        rules::COPY_CLICK_TRANSLATION_KEY,
        rules::COPY_CLICK_FALLBACK,
        Vec::new(),
    ))));
    style.insertion = Some(id.to_owned());
    Text::literal(id).with_style(style)
}

/// Build the exact `Text` component tree matching vanilla `WITSCommand.listStructuresAtSpot`.
pub fn build_report_text(report: &WitsReport) -> Text {
    match report {
        WitsReport::Empty { .. } | WitsReport::Unavailable { .. } => {
            Text::literal(report.format_plain())
        }
        WitsReport::Found {
            caller_position,
            pos,
            structures,
        } => {
            let mut root = Text::literal("");
            if *caller_position {
                root = root.append(Text::literal(rules::MSG_HEADER_SELF));
            } else {
                root = root
                    .append(Text::literal(rules::MSG_HEADER_AT_PREFIX))
                    .append(Text::translate_with_fallback(
                        rules::COORDS_TRANSLATION_KEY,
                        rules::COORDS_FALLBACK,
                        vec![
                            Text::literal(pos[0].to_string()),
                            Text::literal(pos[1].to_string()),
                            Text::literal(pos[2].to_string()),
                        ],
                    ))
                    .append(Text::literal(rules::MSG_HEADER_AT_SUFFIX));
            }
            for id in structures {
                root = root
                    .append(Text::literal(rules::MSG_ENTRY_PREFIX))
                    .append(copy_on_click_gold_text(id));
            }
            root
        }
    }
}

/// Deliver a `WitsReport` using Horizon command feedback/failure routing.
pub fn send_report(host: &mut dyn ServerHost, report: &WitsReport, caller_is_player: bool) {
    let text = build_report_text(report);
    if report.is_failure() {
        let _ = host.mod_command_fail(text);
    } else if rules::should_broadcast(caller_is_player) {
        let _ = host.commands().feedback_broadcast(text);
    } else {
        let _ = host.commands().feedback(text);
    }
}

/// Find the loaded server `LevelRef` matching a `DimensionKey`.
pub fn resolve_level(host: &dyn ServerHost, dimension: DimensionKey) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.dimension() == dimension)
}

/// Query structures at `pos` in `level` without loading chunks or generating starts.
pub fn query_structures_report(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    caller_position: bool,
) -> WitsReport {
    let Some(found) = level.structures_at(host, pos) else {
        return WitsReport::Unavailable {
            caller_position,
            pos,
        };
    };
    let entries: Vec<StructureEntry> = found
        .into_iter()
        .map(|s| StructureEntry {
            id: s.structure,
            in_box: s.in_box,
            in_piece: s.in_piece,
        })
        .collect();
    rules::build_report(&entries, pos, caller_position)
}

/// Execute `/wits` or `/witsop`. Returns `Flow::Continue` for unrelated commands.
pub fn handle_command(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Flow {
    // Match vanilla `CommandSourceStack.isPlayer()` / `getPlayer()` (executor after `execute as`, not origin).
    let executor_player = command.player();
    let caller_is_player = executor_player.is_some();
    match rules::classify_command(&command.literals) {
        CommandKind::Other => Flow::Continue,
        CommandKind::Wits => {
            let Some(level) = resolve_level(host, command.dimension) else {
                let _ = host.mod_command_fail(Text::literal(rules::MSG_LEVEL_UNAVAILABLE));
                return Flow::Cancel;
            };
            let pos = rules::resolve_wits_pos(
                executor_player.and_then(|player| player.entity().block_position(host)),
                command.position,
                caller_is_player,
            );
            let Some(pos) = pos else {
                let _ = host.mod_command_fail(Text::literal(rules::MSG_INVALID_COORDS));
                return Flow::Cancel;
            };
            let report = query_structures_report(host, level, pos, true);
            send_report(host, &report, caller_is_player);
            Flow::Cancel
        }
        CommandKind::WitsOp => {
            if !rules::has_witsop_permission(source.permission().level()) {
                let _ = host.mod_command_fail(Text::literal(rules::MSG_NO_PERMISSION));
                return Flow::Cancel;
            }
            let Some(CommandArgumentValue::Dimension(level)) =
                command.argument(rules::ARG_DIMENSION)
            else {
                let _ = host.mod_command_fail(Text::literal(rules::MSG_LEVEL_UNAVAILABLE));
                return Flow::Cancel;
            };
            let Some(CommandArgumentValue::Vec3(coords)) = command.argument(rules::ARG_LOCATION)
            else {
                let _ = host.mod_command_fail(Text::literal(rules::MSG_INVALID_COORDS));
                return Flow::Cancel;
            };
            let Some(pos) = rules::block_pos_from_vec3(*coords) else {
                let _ = host.mod_command_fail(Text::literal(rules::MSG_INVALID_COORDS));
                return Flow::Cancel;
            };
            let level = *level;
            let report = query_structures_report(host, level, pos, false);
            send_report(host, &report, caller_is_player);
            Flow::Cancel
        }
    }
}
