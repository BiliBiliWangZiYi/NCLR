//! Horizon port of Fuel Goes Here (`fuelgoeshere`).
//!
//! Clean-room Rust rewrite matching ATM10 Aeronautics behavior:
//! cooking fuels listed in `#fuelgoeshere:forced_fuels` (default: `minecraft:coal`,
//! `minecraft:charcoal`) are shift-clicked into furnace fuel slots (slot 1) first,
//! even when the item also has a smelting recipe.
//!
//! Pure domain rules live in [`rules`] (zero Horizon types); Horizon host glue
//! lives in `game.rs`.

pub mod rules;
mod game;

use mod_api::*;

/// Fuel Goes Here mod entry point.
#[derive(Default)]
pub struct Fuelgoeshere;

#[mod_api::horizon_mod]
impl Hooks for Fuelgoeshere {
    fn register(&self, _r: &mut dyn Registrar, _ctx: &RegistrationContext) {}

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new(rules::COMMAND_NAME));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        game::handle_command(host, event.command)
    }

    fn container_mouse_input_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ContainerMouseInputPreEvent,
    ) -> Flow {
        game::handle_client_mouse_input_pre(host, event)
    }

    fn container_click(
        &self,
        host: &mut dyn ServerHost,
        event: &mut ContainerClickEvent<'_>,
    ) -> Flow {
        game::handle_server_container_click(host, event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "fuelgoeshere",
            Box::new(Fuelgoeshere::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mod_impl = Fuelgoeshere::default();
            let mut ev = RegisterCommandsEvent {
                commands: &mut cmds,
            };
            mod_impl.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), 1);
            assert!(rules::is_valid_id(rules::MOD_ID));
        });
    }

    #[test]
    fn command_reports_active_status_and_fallback_fuels() {
        let entries = vec![ModEntry::new(
            "fuelgoeshere",
            Box::new(Fuelgoeshere::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let flow =
                game::handle_command_literals(&mut host, &[rules::COMMAND_NAME.to_owned()]);
            assert_eq!(flow, Flow::Cancel);
            let feedback = host
                .commands
                .feedback
                .iter()
                .map(|t| format!("{t:?}"))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                feedback.contains("Fuel Goes Here active"),
                "unexpected feedback: {feedback}"
            );
            assert!(
                feedback.contains("menus=minecraft:furnace,minecraft:blast_furnace,minecraft:smoker"),
                "expected all three vanilla furnace menus in feedback: {feedback}"
            );
            assert!(
                feedback.contains("#fuelgoeshere:forced_fuels (fallback)=[minecraft:coal, minecraft:charcoal]"),
                "expected fallback forced fuels in feedback: {feedback}"
            );
        });
    }

    #[test]
    fn ignores_unrelated_commands() {
        let entries = vec![ModEntry::new(
            "fuelgoeshere",
            Box::new(Fuelgoeshere::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            assert_eq!(
                game::handle_command_literals(&mut host, &["other_mod".to_owned()]),
                Flow::Continue
            );
            assert!(host.commands.feedback.is_empty());
        });
    }

    #[test]
    fn server_container_click_ignores_inventory_and_non_quick_move() {
        let entries = vec![ModEntry::new(
            "fuelgoeshere",
            Box::new(Fuelgoeshere::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_impl = Fuelgoeshere::default();
            // Already cancelled event must not run
            let mut ev_cancelled = ContainerClickEvent {
                player: 1,
                window: 1,
                slot: 30,
                button: 0,
                mode: rules::QUICK_MOVE_MODE,
                carried: None,
                clicked: None,
                cancelled: true,
            };
            assert_eq!(
                mod_impl.container_click(&mut host, &mut ev_cancelled),
                Flow::Continue
            );

            // Player inventory window 0
            let mut ev_inv = ContainerClickEvent {
                player: 1,
                window: 0,
                slot: 10,
                button: 0,
                mode: rules::QUICK_MOVE_MODE,
                carried: None,
                clicked: None,
                cancelled: false,
            };
            assert_eq!(
                mod_impl.container_click(&mut host, &mut ev_inv),
                Flow::Continue
            );

            // Non-quick-move click modes (pickup, swap, clone, throw, pickup_all)
            for mode in [0, 2, 3, 4, 6] {
                let mut ev_mode = ContainerClickEvent {
                    player: 1,
                    window: 1,
                    slot: 10,
                    button: 0,
                    mode,
                    carried: None,
                    clicked: None,
                    cancelled: false,
                };
                assert_eq!(
                    mod_impl.container_click(&mut host, &mut ev_mode),
                    Flow::Continue
                );
            }

            // Middle click and outside clicks
            for (button, slot) in [(2, 10), (0, -999), (0, -1)] {
                let mut ev_bad = ContainerClickEvent {
                    player: 1,
                    window: 1,
                    slot,
                    button,
                    mode: rules::QUICK_MOVE_MODE,
                    carried: None,
                    clicked: None,
                    cancelled: false,
                };
                assert_eq!(
                    mod_impl.container_click(&mut host, &mut ev_bad),
                    Flow::Continue
                );
            }

            // Quick move from furnace own slots (0, 1, 2 < 3)
            for slot in [0, 1, 2] {
                let mut ev_furnace_slot = ContainerClickEvent {
                    player: 1,
                    window: 1,
                    slot,
                    button: 0,
                    mode: rules::QUICK_MOVE_MODE,
                    carried: None,
                    clicked: None,
                    cancelled: false,
                };
                assert_eq!(
                    mod_impl.container_click(&mut host, &mut ev_furnace_slot),
                    Flow::Continue
                );
            }

            // Valid candidate slot with no live player/menu gracefully continues
            for button in [0, 1] {
                let mut ev_candidate = ContainerClickEvent {
                    player: 999,
                    window: 1,
                    slot: 30,
                    button,
                    mode: rules::QUICK_MOVE_MODE,
                    carried: None,
                    clicked: None,
                    cancelled: false,
                };
                assert_eq!(
                    mod_impl.container_click(&mut host, &mut ev_candidate),
                    Flow::Continue
                );
            }
        });
    }

    #[test]
    fn forced_fuel_helper_uses_fallback_when_tags_unavailable() {
        let entries = vec![ModEntry::new(
            "fuelgoeshere",
            Box::new(Fuelgoeshere::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let coal = Identifier::parse("minecraft:coal").unwrap();
            let charcoal = Identifier::parse("minecraft:charcoal").unwrap();
            let coal_block = Identifier::parse("minecraft:coal_block").unwrap();
            let planks = Identifier::parse("minecraft:oak_planks").unwrap();
            let iron = Identifier::parse("minecraft:iron_ore").unwrap();
            host.registries
                .resolve_items([
                    coal.clone(),
                    charcoal.clone(),
                    coal_block.clone(),
                    planks.clone(),
                    iron.clone(),
                ])
                .unwrap();
            let coal_key = host.item_key(&coal).unwrap();
            let charcoal_key = host.item_key(&charcoal).unwrap();
            let coal_block_key = host.item_key(&coal_block).unwrap();
            let planks_key = host.item_key(&planks).unwrap();
            let iron_key = host.item_key(&iron).unwrap();
            assert!(game::is_forced_fuel(&host, coal_key, "minecraft:coal"));
            assert!(game::is_forced_fuel(
                &host,
                charcoal_key,
                "minecraft:charcoal"
            ));
            assert!(!game::is_forced_fuel(
                &host,
                coal_block_key,
                "minecraft:coal_block"
            ));
            assert!(!game::is_forced_fuel(
                &host,
                planks_key,
                "minecraft:oak_planks"
            ));
            assert!(!game::is_forced_fuel(&host, iron_key, "minecraft:iron_ore"));
            let (bound, members) = game::forced_fuel_members(&host);
            assert!(!bound);
            assert_eq!(members, vec!["minecraft:coal", "minecraft:charcoal"]);
        });
    }
}
