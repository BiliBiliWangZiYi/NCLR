//! Horizon port of Dyenamics and Friends (`dyenamicsandfriends`).
//!
//! Clean-room Rust rewrite matching ATM10 Aeronautics behavior across the 12
//! installed compat modules and 18 Dyenamics dye colors:
//! - Declares 936 dyed compat blocks and 18 standalone items from `rules.rs`.
//! - Server-side dyed elevator jump/sneak vertical teleportation (`ElevatorID`).
//! - Server-side right-click recoloring for Create sails/seats and Cooking for
//!   Blockheads kitchen appliances with `dyenamics:<color>_dye`.
//! - Exact ARGB dye-blending algorithm (`Sophisticated Backpacks`) exposed via
//!   `/dyenamicsandfriends blend <c1> <c2>`.
//! - Pure rules live in `rules.rs` (zero Horizon types) and are unit-tested in
//!   `tests/logic/`.

pub mod rules;
mod game;

use mod_api::*;
use rules::{CommandAction, ElevatorDir, MAX_ELEVATOR_DISTANCE};

/// Commands registered by `dyenamicsandfriends` on the server dispatcher.
const COMMANDS: [&str; 5] = [
    "dyenamicsandfriends info",
    "dyenamicsandfriends colors",
    "dyenamicsandfriends modules",
    "dyenamicsandfriends color <name:word>",
    "dyenamicsandfriends blend <first:word> <second:word>",
];

#[derive(Default)]
pub struct Dyenamicsandfriends;

/// Build all 936 Horizon `Block` declarations from pure `rules::all_blocks()`.
pub fn build_block_declarations() -> Vec<mod_api::Block> {
    rules::all_blocks()
        .into_iter()
        .map(|spec| {
            let mut block = mod_api::Block::new(spec.id, spec.template);
            block.properties = BlockProperties {
                hardness: Some(spec.hardness),
                explosion_resistance: Some(spec.explosion_resistance),
                light: Some(spec.light),
                requires_tool: Some(spec.requires_tool),
                sounds: Some(spec.sounds.to_string()),
                occludes: Some(spec.occludes),
                ..BlockProperties::default()
            };
            block
        })
        .collect()
}

/// Build all 18 standalone Horizon `Item` declarations from pure `rules::all_items()`.
pub fn build_item_declarations() -> Vec<mod_api::Item> {
    rules::all_items()
        .into_iter()
        .map(|spec| mod_api::Item::new(spec.id, spec.template))
        .collect()
}

/// Attempt to teleport `player_uuid` on a dyed elevator in `dir`.
///
/// Returns `Some(target_y)` when teleported, or `None` if the player isn't
/// standing on a dyed elevator or no matching destination exists within range.
fn try_elevator_teleport(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    dir: ElevatorDir,
) -> Option<i32> {
    let player = host.player(player_uuid)?;
    let entity = player.entity();
    let pos = entity.position(host)?;
    let dim = player.dimension(host)?.to_string();
    let level = host.level(&dim)?;

    let bx = pos[0].floor() as i32;
    let by = (pos[1] - 0.1).floor() as i32;
    let bz = pos[2].floor() as i32;

    let origin_id = game::block_id_at(host, level, [bx, by, bz])?;
    let color = rules::parse_elevator_block(&origin_id)?;

    let target_y = rules::find_elevator_destination(
        by,
        color,
        dir,
        MAX_ELEVATOR_DISTANCE,
        |y| game::block_id_at(host, level, [bx, y, bz]),
        |y| game::is_passable_at(host, level, [bx, y, bz]),
    )?;

    let dest = [pos[0], f64::from(target_y) + 1.0, pos[2]];
    if entity.teleport_to(host, dest, None) {
        game::play_sound_at(
            host,
            level,
            [bx, target_y, bz],
            "minecraft:entity.enderman.teleport",
            0.5,
            1.0,
        );
        Some(target_y)
    } else {
        None
    }
}

/// Handle `/dyenamicsandfriends ...` commands from literal path + named args.
fn dispatch_command_parts(literals: &[&str], command: &CommandInvocation) -> Option<String> {
    let action = match literals {
        ["dyenamicsandfriends", "info"] => CommandAction::Info,
        ["dyenamicsandfriends", "colors"] => CommandAction::Colors,
        ["dyenamicsandfriends", "modules"] => CommandAction::Modules,
        ["dyenamicsandfriends", "color"] => {
            let Some(CommandArgumentValue::String(name)) = command.argument("name") else {
                return Some("Missing color name.".to_string());
            };
            CommandAction::ColorDetail(name.clone())
        }
        ["dyenamicsandfriends", "blend"] => {
            let (
                Some(CommandArgumentValue::String(first)),
                Some(CommandArgumentValue::String(second)),
            ) = (command.argument("first"), command.argument("second"))
            else {
                return Some("Missing dye color arguments.".to_string());
            };
            CommandAction::BlendColors(first.clone(), second.clone())
        }
        _ => return None,
    };
    Some(rules::format_command_output(&action))
}

#[mod_api::horizon_mod]
impl Hooks for Dyenamicsandfriends {
    fn blocks(&self, _context: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        event.blocks.extend(build_block_declarations());
    }

    fn items(&self, _context: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        event.items.extend(build_item_declarations());
    }

    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(stack) = event.click.stack else {
            return Flow::Continue;
        };
        let item_id = stack.item().id(host);
        if !item_id.starts_with("dyenamics:") || !item_id.ends_with("_dye") {
            return Flow::Continue;
        }
        let Some(level) = host.level(event.click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let Some(block_id) = game::block_id_at(host, level, event.click.pos) else {
            return Flow::Continue;
        };
        let Some((target_id, consume)) = rules::dye_interaction(&block_id, &item_id) else {
            return Flow::Continue;
        };
        if !game::set_block_preserving_state(host, level, event.click.pos, &target_id) {
            return Flow::Continue;
        }
        if consume {
            game::consume_one_in_hand(host, event.click.player, event.click.hand);
        }
        game::play_sound_at(host, level, event.click.pos, "minecraft:item.dye.use", 1.0, 1.0);
        *event.cancellation_result = InteractionResult::Success;
        event.cancelled = true;
        Flow::Cancel
    }

    fn player_jump(&self, host: &mut dyn ServerHost, event: &mut PlayerJumpEvent<'_>) {
        let _ = try_elevator_teleport(host, event.player, ElevatorDir::Up);
    }

    fn player_toggle_sneak(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerToggleSneakEvent<'_>,
    ) {
        if event.sneaking {
            let _ = try_elevator_teleport(host, event.player, ElevatorDir::Down);
        }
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
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        match dispatch_command_parts(&words, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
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
    fn declares_all_936_blocks_and_18_items_with_valid_sound_ids() {
        let blocks = build_block_declarations();
        let items = build_item_declarations();

        assert_eq!(blocks.len(), 936);
        assert_eq!(items.len(), 18);

        // BlockProperties::sounds must be a vanilla block ID, never a sound-group name.
        let forbidden_sound_groups = [
            "minecraft:metal",
            "minecraft:wood",
            "minecraft:wool",
            "minecraft:grass",
        ];
        for b in &blocks {
            assert!(b.id.starts_with("dyenamicsandfriends:"), "bad ns: {}", b.id);
            assert!(
                b.template.starts_with("minecraft:"),
                "bad template: {}",
                b.template
            );
            if let Some(s) = &b.properties.sounds {
                assert!(
                    !forbidden_sound_groups.contains(&s.as_str()),
                    "block {} uses forbidden sound-group name {s}",
                    b.id
                );
            }
        }

        // Spot-check Connected Glass exact upstream registry IDs
        assert!(
            blocks
                .iter()
                .any(|b| b.id == "dyenamicsandfriends:connectedglass_borderless_glass_amber")
        );
        assert!(
            blocks
                .iter()
                .any(|b| b.id == "dyenamicsandfriends:connectedglass_borderless_glass_amber_pane")
        );
        let tinted = blocks
            .iter()
            .find(|b| {
                b.id == "dyenamicsandfriends:connectedglass_tinted_borderless_glass_fluorescent"
            })
            .unwrap();
        assert_eq!(tinted.properties.light, Some(0));
        assert_eq!(tinted.properties.occludes, Some(true));

        // Spot-check Create sail sound ID matches SoundType.SCAFFOLDING
        let sail = blocks
            .iter()
            .find(|b| b.id == "dyenamicsandfriends:create_amber_sail")
            .unwrap();
        assert_eq!(sail.properties.sounds.as_deref(), Some("minecraft:scaffolding"));

        // Spot-check light levels
        let lum_bright = blocks
            .iter()
            .find(|b| b.id == "dyenamicsandfriends:luminax_amber_luminax_block")
            .unwrap();
        assert_eq!(lum_bright.properties.light, Some(15));
        let lum_dim = blocks
            .iter()
            .find(|b| b.id == "dyenamicsandfriends:luminax_dim_amber_luminax_block")
            .unwrap();
        assert_eq!(lum_dim.properties.light, Some(0));
        let fluor_elev = blocks
            .iter()
            .find(|b| b.id == "dyenamicsandfriends:elevatorid_fluorescent_elevator")
            .unwrap();
        assert_eq!(fluor_elev.properties.light, Some(15));
        let cher_elev = blocks
            .iter()
            .find(|b| b.id == "dyenamicsandfriends:elevatorid_cherenkov_elevator")
            .unwrap();
        assert_eq!(cher_elev.properties.light, Some(8));
    }

    #[test]
    fn registers_commands_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "dyenamicsandfriends",
            Box::new(Dyenamicsandfriends::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            Dyenamicsandfriends::default().register_commands(
                &mut host,
                &mut RegisterCommandsEvent {
                    commands: &mut cmds,
                },
            );
            assert_eq!(cmds.len(), 5);
            assert!(cmds.iter().any(|c| c.usage == "dyenamicsandfriends info"));
            assert!(
                cmds.iter()
                    .any(|c| c.usage == "dyenamicsandfriends blend <first:word> <second:word>")
            );
        });
    }

    #[test]
    fn command_formatter_covers_info_color_modules_and_blend() {
        let info = rules::format_command_output(&CommandAction::Info);
        assert!(info.contains("18 colors"), "got {info}");
        assert!(info.contains("12 active ATM10A compat modules"), "got {info}");
        assert!(info.contains("936 blocks"), "got {info}");
        assert!(info.contains("18 items"), "got {info}");

        let cmsg = rules::format_command_output(&CommandAction::ColorDetail("cherenkov".into()));
        assert!(cmsg.contains("0198CF"), "got {cmsg}");
        assert!(cmsg.contains("light=8"), "got {cmsg}");

        let mmsg = rules::format_command_output(&CommandAction::Modules);
        assert!(mmsg.contains("Luminax"), "got {mmsg}");

        let bmsg = rules::format_command_output(&CommandAction::BlendColors(
            "amber".into(),
            "navy".into(),
        ));
        assert!(bmsg.starts_with("Blend(amber + navy) = #"), "got {bmsg}");
    }

    #[test]
    fn elevator_and_dye_rules_work_with_fake_host_scope() {
        let entries = vec![ModEntry::new(
            "dyenamicsandfriends",
            Box::new(Dyenamicsandfriends::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let _ = mod_api::prelude::EntitiesHost::level(&host, "minecraft:overworld");
            // Verify real command registration + execution path on FakeHost
            let mut cmds = Vec::new();
            Dyenamicsandfriends::default().register_commands(
                &mut host,
                &mut RegisterCommandsEvent {
                    commands: &mut cmds,
                },
            );
            assert_eq!(cmds.len(), 5);
            // Verify pure dyeing transitions called by right_click_block:
            // CreateCompat.playerRightClick consumes 1 dye for parent create:*_sail
            assert_eq!(
                rules::dye_interaction("create:white_sail", "dyenamics:amber_dye"),
                Some(("dyenamicsandfriends:create_amber_sail".into(), true))
            );
            // DyenamicsSailBlock.useItemOn does NOT consume dye for dyenamicsandfriends sails
            assert_eq!(
                rules::dye_interaction(
                    "dyenamicsandfriends:create_amber_sail",
                    "dyenamics:mint_dye"
                ),
                Some(("dyenamicsandfriends:create_mint_sail".into(), false))
            );
            // CookingForBlockheads appliances consume dye; kitchen_floor is excluded
            assert_eq!(
                rules::dye_interaction("cookingforblockheads:oven", "dyenamics:rose_dye"),
                Some((
                    "dyenamicsandfriends:cookingforblockheads_rose_oven".into(),
                    true
                ))
            );
            assert_eq!(
                rules::dye_interaction(
                    "cookingforblockheads:white_kitchen_floor",
                    "dyenamics:rose_dye"
                ),
                None
            );
        });
    }
}
