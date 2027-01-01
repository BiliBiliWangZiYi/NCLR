//! Horizon port of Mekanistic Routers (`mekanisticrouters`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host integration, item parts, tooltips, and `/mekrouters` commands live here.

pub mod rules;
mod game;

use game::{
    SneakTracker, dimension_id, living, read_chemical_settings, read_owner, read_refill_settings,
    read_target, tell, write_chemical_settings, write_owner, write_refill_settings, write_target,
};
use mod_api::*;
use rules::{
    ChemicalHandler, ChemicalStack, ITEM_MODULE_MK1, ITEM_MODULE_MK2, ITEM_REFILL_MODULE,
    ITEM_UPGRADE, ModuleTarget, MrConfig, RefillSection, RefillSlot, UPGRADE_INSTALLED_LIMIT,
    effective_mk2_range, execute_refill_module, get_router_max_transfer, try_chemical_transfer,
};
use std::sync::Arc;

const COMMAND_USAGES: &[&str] = &[
    "mekrouters info",
    "mekrouters help",
    "mekrouters rate <upgrades:integer>",
    "mekrouters range <upgrades:integer>",
    "mekrouters simulate <amount:integer> <capacity:integer> <upgrades:integer>",
    "mekrouters refill <buffer:integer> <slot_cap:integer> <slots:integer> <upgrades:integer>",
];

#[derive(Default)]
pub struct Mekanisticrouters {
    sneak: Arc<SneakTracker>,
}

/// Format tooltip lines for Chemical Module Mk1 or Mk2.
pub fn format_chemical_module_tooltip(stack: &ItemStack, mk2: bool) -> Vec<(Text, u32)> {
    let cfg = MrConfig::default();
    let settings = read_chemical_settings(stack);
    let mut lines = Vec::new();
    lines.push((
        Text::literal(format!("Direction: {}", settings.direction.label())),
        0xFFE6_CCFF,
    ));
    let rate_text = if settings.max_transfer == 0 {
        "Max Transfer: Router Max (unlimited)".to_string()
    } else {
        format!("Max Transfer: {} mB / op", settings.max_transfer)
    };
    lines.push((Text::literal(rate_text), 0xFF99_EEFF));
    let reg_mode = if settings.regulate_absolute {
        "Regulate Mode: Absolute (mB)"
    } else {
        "Regulate Mode: Percentage (%)"
    };
    lines.push((Text::literal(reg_mode), 0xFFFF_EE99));
    if mk2 {
        lines.push((
            Text::literal(format!(
                "Range: {} base / {} max blocks",
                cfg.mk2_base_range, cfg.mk2_max_range
            )),
            0xFFD9_B3FF,
        ));
        if let Some(target) = read_target(stack) {
            lines.push((
                Text::literal(format!(
                    "Target: {} ({}, {}, {})",
                    target.dimension, target.pos[0], target.pos[1], target.pos[2]
                )),
                0xFFA8_FFB0,
            ));
        } else {
            lines.push((
                Text::literal("Target: unbound (right-click a block to bind)"),
                0xFFAA_AAAA,
            ));
        }
        lines.push((
            Text::literal("Sneak+Use block: toggle direction | Use block: bind target"),
            0xFF88_8888,
        ));
    } else {
        lines.push((
            Text::literal("Sneak+Use block: toggle direction | Use block: cycle rate"),
            0xFF88_8888,
        ));
    }
    lines.push((
        Text::literal("Sneak+Use air: toggle regulate mode (mB / %)"),
        0xFF88_8888,
    ));
    lines
}

/// Format tooltip lines for Chemical Refill Module.
pub fn format_refill_module_tooltip(stack: &ItemStack) -> Vec<(Text, u32)> {
    let settings = read_refill_settings(stack);
    let owner = read_owner(stack)
        .map(|(name, _)| name)
        .unwrap_or_else(|| "-".to_string());
    vec![
        (Text::literal(format!("Owner: {owner}")), 0xFF99_EEFF),
        (
            Text::literal(format!("Section: {}", settings.section.label())),
            0xFFFF_EE99,
        ),
        (
            Text::literal("Use air: cycle section | Sneak+Use block: bind owner"),
            0xFF88_8888,
        ),
    ]
}

/// Format tooltip lines for Chemical Transfer Upgrade.
pub fn format_upgrade_tooltip() -> Vec<(Text, u32)> {
    let cfg = MrConfig::default();
    vec![
        (
            Text::literal(format!(
                "Increases chemical transfer rate by +{} mB/tick",
                cfg.mb_per_upgrade
            )),
            0xFFE6_CCFF,
        ),
        (
            Text::literal(format!("Max installed per router: {UPGRADE_INSTALLED_LIMIT}")),
            0xFFFF_EE99,
        ),
        (
            Text::literal(format!(
                "Max router rate at cap: {} mB/tick",
                get_router_max_transfer(cfg, UPGRADE_INSTALLED_LIMIT)
            )),
            0xFF99_EEFF,
        ),
    ]
}

/// ItemPart for `chemical_module_mk1` and `chemical_module_mk2`.
pub struct ChemicalModulePart {
    mk2: bool,
    sneak: Arc<SneakTracker>,
}

#[mod_api::horizon_part]
impl ItemPart for ChemicalModulePart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event
            .lines
            .extend(format_chemical_module_tooltip(event.stack, self.mk2));
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let mut updated = event.stack.clone();
        if self.sneak.is_sneaking(event.player) {
            let mut settings = read_chemical_settings(&updated);
            settings.direction = settings.direction.toggle();
            write_chemical_settings(&mut updated, settings);
            if let Some(l) = living(&*host, event.player) {
                let _ = l.set_hand_item(host, event.hand, Some(updated));
            }
            tell(
                host,
                event.player,
                format!("[Mekanistic Routers] Direction: {}", settings.direction.label()),
            );
            return Some(InteractionResult::Success);
        }

        if self.mk2 {
            let dim = dimension_id(host.dimension());
            let target = ModuleTarget {
                dimension: dim,
                pos: event.pos,
                face: event.face,
            };
            write_target(&mut updated, &target);
            if let Some(l) = living(&*host, event.player) {
                let _ = l.set_hand_item(host, event.hand, Some(updated));
            }
            tell(
                host,
                event.player,
                format!(
                    "[Mekanistic Routers] Bound Mk2 target: {} ({}, {}, {})",
                    target.dimension, target.pos[0], target.pos[1], target.pos[2]
                ),
            );
        } else {
            let mut settings = read_chemical_settings(&updated);
            settings.max_transfer = settings.next_max_transfer_preset();
            write_chemical_settings(&mut updated, settings);
            if let Some(l) = living(&*host, event.player) {
                let _ = l.set_hand_item(host, event.hand, Some(updated));
            }
            let rate = if settings.max_transfer == 0 {
                "unlimited (router max)".to_string()
            } else {
                format!("{} mB / op", settings.max_transfer)
            };
            tell(
                host,
                event.player,
                format!("[Mekanistic Routers] Max transfer: {rate}"),
            );
        }
        Some(InteractionResult::Success)
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Pass);
        };
        if !self.sneak.is_sneaking(event.player) {
            return Some(InteractionResult::Pass);
        }
        let mut updated = event.stack.clone();
        let mut settings = read_chemical_settings(&updated);
        settings.regulate_absolute = !settings.regulate_absolute;
        write_chemical_settings(&mut updated, settings);
        if let Some(l) = living(&*host, event.player) {
            let _ = l.set_hand_item(host, event.hand, Some(updated));
        }
        let mode = if settings.regulate_absolute {
            "Absolute (mB)"
        } else {
            "Percentage (%)"
        };
        tell(
            host,
            event.player,
            format!("[Mekanistic Routers] Regulation mode: {mode}"),
        );
        Some(InteractionResult::Success)
    }
}

/// ItemPart for `chemical_refill_module`.
pub struct RefillModulePart {
    sneak: Arc<SneakTracker>,
}

#[mod_api::horizon_part]
impl ItemPart for RefillModulePart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event
            .lines
            .extend(format_refill_module_tooltip(event.stack));
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        if !self.sneak.is_sneaking(event.player) {
            return Some(InteractionResult::Pass);
        }
        let player_name = host
            .player(event.player)
            .and_then(|p| p.name(&*host))
            .unwrap_or_else(|| format!("{:032x}", event.player));
        let mut updated = event.stack.clone();
        write_owner(&mut updated, &player_name, event.player);
        if let Some(l) = living(&*host, event.player) {
            let _ = l.set_hand_item(host, event.hand, Some(updated));
        }
        tell(
            host,
            event.player,
            format!("[Mekanistic Routers] Refill Module owner bound to {player_name}"),
        );
        Some(InteractionResult::Success)
    }

    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let mut updated = event.stack.clone();
        let mut settings = read_refill_settings(&updated);
        settings.section = settings.section.cycle();
        write_refill_settings(&mut updated, settings);
        if let Some(l) = living(&*host, event.player) {
            let _ = l.set_hand_item(host, event.hand, Some(updated));
        }
        tell(
            host,
            event.player,
            format!(
                "[Mekanistic Routers] Refill target section: {}",
                settings.section.label()
            ),
        );
        Some(InteractionResult::Success)
    }
}

/// ItemPart for `chemical_upgrade`.
pub struct UpgradePart;

#[mod_api::horizon_part]
impl ItemPart for UpgradePart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.extend(format_upgrade_tooltip());
    }
}

/// Execute a `/mekrouters ...` command and return feedback text, or `None` if not ours.
pub fn run_command(command: &CommandInvocation) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"mekrouters") {
        return None;
    }
    let cfg = MrConfig::default();
    let msg = match words.as_slice() {
        ["mekrouters", "info"] => format!(
            "Mekanistic Routers | base={} mB/t, +{} mB/t/upgrade (cap {}), Mk2 range={}/{}, radiation_transfer={}",
            cfg.base_chemical_rate,
            cfg.mb_per_upgrade,
            UPGRADE_INSTALLED_LIMIT,
            cfg.mk2_base_range,
            cfg.mk2_max_range,
            cfg.radiation_transfer
        ),
        ["mekrouters", "help"] => {
            format!("Commands: {}", COMMAND_USAGES.join(" | "))
        }
        ["mekrouters", "rate"] => {
            let Some(CommandArgumentValue::Integer(raw)) = command.argument("upgrades") else {
                return Some("Usage: /mekrouters rate <upgrades:integer>".to_string());
            };
            let upgrades = (*raw).max(0) as u32;
            let clamped = upgrades.min(UPGRADE_INSTALLED_LIMIT);
            let rate = get_router_max_transfer(cfg, upgrades);
            format!(
                "Mekanistic Routers rate: {rate} mB/t ({clamped}/{UPGRADE_INSTALLED_LIMIT} upgrades)"
            )
        }
        ["mekrouters", "range"] => {
            let Some(CommandArgumentValue::Integer(raw)) = command.argument("upgrades") else {
                return Some("Usage: /mekrouters range <upgrades:integer>".to_string());
            };
            let range = effective_mk2_range(cfg, *raw);
            format!(
                "Mekanistic Routers Mk2 range: {range} blocks (base {}, max {})",
                cfg.mk2_base_range, cfg.mk2_max_range
            )
        }
        ["mekrouters", "simulate"] => {
            let Some(CommandArgumentValue::Integer(amount)) = command.argument("amount") else {
                return Some(
                    "Usage: /mekrouters simulate <amount:integer> <capacity:integer> <upgrades:integer>"
                        .to_string(),
                );
            };
            let Some(CommandArgumentValue::Integer(capacity)) = command.argument("capacity")
            else {
                return Some(
                    "Usage: /mekrouters simulate <amount:integer> <capacity:integer> <upgrades:integer>"
                        .to_string(),
                );
            };
            let Some(CommandArgumentValue::Integer(upgrades)) = command.argument("upgrades")
            else {
                return Some(
                    "Usage: /mekrouters simulate <amount:integer> <capacity:integer> <upgrades:integer>"
                        .to_string(),
                );
            };
            let src_amt = (*amount).max(0) as u64;
            let dst_cap = (*capacity).max(0) as u64;
            let upg = (*upgrades).max(0) as u32;
            let max_rate = u64::from(get_router_max_transfer(cfg, upg));
            let mut src = ChemicalHandler::single(
                src_amt.max(1),
                ChemicalStack::new("mekanism:hydrogen", src_amt),
            );
            let mut dst = ChemicalHandler::single_empty(dst_cap);
            let moved = try_chemical_transfer(&mut src, &mut dst, max_rate, true);
            format!(
                "Mekanistic Routers simulate: transferred={} mB, src_left={} mB, dst_now={} mB (rate={} mB/t)",
                moved.amount,
                src.total_amount(),
                dst.total_amount(),
                max_rate
            )
        }
        ["mekrouters", "refill"] => {
            let usage = "Usage: /mekrouters refill <buffer:integer> <slot_cap:integer> <slots:integer> <upgrades:integer>";
            let Some(CommandArgumentValue::Integer(buffer)) = command.argument("buffer") else {
                return Some(usage.to_string());
            };
            let Some(CommandArgumentValue::Integer(slot_cap)) = command.argument("slot_cap") else {
                return Some(usage.to_string());
            };
            let Some(CommandArgumentValue::Integer(slots)) = command.argument("slots") else {
                return Some(usage.to_string());
            };
            let Some(CommandArgumentValue::Integer(upgrades)) = command.argument("upgrades") else {
                return Some(usage.to_string());
            };
            let buf_amt = (*buffer).max(0) as u64;
            let cap = (*slot_cap).max(0) as u64;
            let count = (*slots).clamp(0, 4) as usize;
            let upg = (*upgrades).max(0) as u32;
            let max_rate = get_router_max_transfer(cfg, upg);
            let mut router = ChemicalHandler::single(
                buf_amt.max(1),
                ChemicalStack::new("mekanism:hydrogen", buf_amt),
            );
            let mut armor: Vec<RefillSlot> = (0..count)
                .map(|i| RefillSlot {
                    item_id: format!("mekanism:tank_{i}"),
                    handler: Some(ChemicalHandler::single_empty(cap)),
                })
                .collect();
            let outcome = execute_refill_module(
                cfg,
                upg,
                RefillSection::Armor,
                "minecraft:overworld",
                "minecraft:overworld",
                &[],
                &mut router,
                &mut armor,
                |_| true,
            );
            format!(
                "Mekanistic Routers refill: transferred={} mB, slots_refilled={}/{}, buf_left={} mB (rate={} mB/t)",
                outcome.total_transferred,
                outcome.slots_refilled,
                count,
                router.total_amount(),
                max_rate
            )
        }
        _ => return None,
    };
    Some(msg)
}

#[mod_api::horizon_mod]
impl Hooks for Mekanisticrouters {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let mk1 = r.item_key(ITEM_MODULE_MK1);
        r.item_part(
            mk1,
            ChemicalModulePart {
                mk2: false,
                sneak: self.sneak.clone(),
            },
        );
        let mk2 = r.item_key(ITEM_MODULE_MK2);
        r.item_part(
            mk2,
            ChemicalModulePart {
                mk2: true,
                sneak: self.sneak.clone(),
            },
        );
        let refill = r.item_key(ITEM_REFILL_MODULE);
        r.item_part(
            refill,
            RefillModulePart {
                sneak: self.sneak.clone(),
            },
        );
        let upgrade = r.item_key(ITEM_UPGRADE);
        r.item_part(upgrade, UpgradePart);
    }

    fn player_toggle_sneak(&self, _host: &mut dyn ServerHost, event: &mut PlayerToggleSneakEvent<'_>) {
        self.sneak.set(event.player, event.sneaking);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMAND_USAGES {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(event.command) {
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
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::{self, FakeHost};
    use rules::{ChemicalSettings, RefillSection, RefillSettings, TransferDirection};

    fn make_cmd(literals: &[&str], args: Vec<(&str, CommandArgumentValue)>) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| s.to_string()).collect(),
            args.into_iter()
                .map(|(k, v)| CommandArgument::new(k.to_string(), v))
                .collect(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_all_items_and_commands_on_fake_host() {
        let entries = vec![ModEntry::new(
            "mekanisticrouters",
            Box::new(Mekanisticrouters::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut ev = RegisterCommandsEvent { commands: &mut cmds };
            let m = Mekanisticrouters::default();
            m.register_commands(&mut host, &mut ev);
            assert_eq!(cmds.len(), COMMAND_USAGES.len());
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::ALL_ITEMS.len(), 4);
        });
    }

    #[test]
    fn command_handlers_produce_expected_output() {
        let info = run_command(&make_cmd(&["mekrouters", "info"], vec![])).unwrap();
        assert!(info.contains("base=1000 mB/t"));
        assert!(info.contains("+200 mB/t/upgrade"));
        assert!(info.contains("cap 35"));
        assert!(info.contains("radiation_transfer=false"));

        let rate5 = run_command(&make_cmd(
            &["mekrouters", "rate"],
            vec![("upgrades", CommandArgumentValue::Integer(5))],
        ))
        .unwrap();
        assert!(rate5.contains("2000 mB/t"));
        assert!(rate5.contains("5/35"));

        let rate99 = run_command(&make_cmd(
            &["mekrouters", "rate"],
            vec![("upgrades", CommandArgumentValue::Integer(99))],
        ))
        .unwrap();
        assert!(rate99.contains("8000 mB/t"));
        assert!(rate99.contains("35/35"));

        let range = run_command(&make_cmd(
            &["mekrouters", "range"],
            vec![("upgrades", CommandArgumentValue::Integer(4))],
        ))
        .unwrap();
        assert!(range.contains("16 blocks"));

        let sim = run_command(&make_cmd(
            &["mekrouters", "simulate"],
            vec![
                ("amount", CommandArgumentValue::Integer(1500)),
                ("capacity", CommandArgumentValue::Integer(1000)),
                ("upgrades", CommandArgumentValue::Integer(2)),
            ],
        ))
        .unwrap();
        assert!(sim.contains("transferred=1000 mB"));
        assert!(sim.contains("src_left=500 mB"));
        assert!(sim.contains("rate=1400 mB/t"));

        let sim_empty = run_command(&make_cmd(
            &["mekrouters", "simulate"],
            vec![
                ("amount", CommandArgumentValue::Integer(0)),
                ("capacity", CommandArgumentValue::Integer(1000)),
                ("upgrades", CommandArgumentValue::Integer(0)),
            ],
        ))
        .unwrap();
        assert!(sim_empty.contains("transferred=0 mB"));

        let refill = run_command(&make_cmd(
            &["mekrouters", "refill"],
            vec![
                ("buffer", CommandArgumentValue::Integer(1500)),
                ("slot_cap", CommandArgumentValue::Integer(600)),
                ("slots", CommandArgumentValue::Integer(3)),
                ("upgrades", CommandArgumentValue::Integer(0)),
            ],
        ))
        .unwrap();
        assert!(refill.contains("transferred=1000 mB"));
        assert!(refill.contains("slots_refilled=2/3"));
        assert!(refill.contains("buf_left=500 mB"));
        assert!(refill.contains("rate=1000 mB/t"));

        let help = run_command(&make_cmd(&["mekrouters", "help"], vec![])).unwrap();
        assert!(help.contains("mekrouters refill"));
        assert!(help.contains("mekrouters simulate"));

        assert!(run_command(&make_cmd(&["other", "info"], vec![])).is_none());
    }

    #[test]
    fn run_mod_command_cancels_ours_and_continues_foreign() {
        let entries = vec![ModEntry::new(
            "mekanisticrouters",
            Box::new(Mekanisticrouters::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let m = Mekanisticrouters::default();

            let source = CommandSource::Console {
                permission: PermissionLevel::All,
            };
            let ours = make_cmd(&["mekrouters", "info"], vec![]);
            let mut ev_ours = RunModCommandEvent {
                source: &source,
                command: &ours,
                cancelled: false,
            };
            assert_eq!(m.run_mod_command(&mut host, &mut ev_ours), Flow::Cancel);

            let foreign = make_cmd(&["minecraft", "help"], vec![]);
            let mut ev_foreign = RunModCommandEvent {
                source: &source,
                command: &foreign,
                cancelled: false,
            };
            assert_eq!(
                m.run_mod_command(&mut host, &mut ev_foreign),
                Flow::Continue
            );
        });
    }

    #[test]
    fn item_parts_register_and_handle_offhand_and_sneak_hooks() {
        let entries = vec![ModEntry::new(
            "mekanisticrouters",
            Box::new(Mekanisticrouters::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            host.registries
                .resolve_items(
                    rules::ALL_ITEMS
                        .into_iter()
                        .map(|id| Identifier::parse(id).expect("valid id")),
                )
                .expect("resolve items");

            let m = Mekanisticrouters::default();
            assert!(!m.sneak.is_sneaking(42));
            let mut ev_on = PlayerToggleSneakEvent {
                player: 42,
                name: "Tester",
                sneaking: true,
            };
            m.player_toggle_sneak(&mut host, &mut ev_on);
            assert!(m.sneak.is_sneaking(42));
            let mut ev_off = PlayerToggleSneakEvent {
                player: 42,
                name: "Tester",
                sneaking: false,
            };
            m.player_toggle_sneak(&mut host, &mut ev_off);
            assert!(!m.sneak.is_sneaking(42));

            let mk1_id = Identifier::parse(ITEM_MODULE_MK1).expect("valid id");
            let mk1_key = ItemsHost::item_key(&host, &mk1_id).expect("mk1 key");
            let stack = ItemStack::new(mk1_key, 1).expect("item stack");
            let mk1_lines = format_chemical_module_tooltip(&stack, false);
            assert!(mk1_lines.len() >= 5);

            // Offhand interactions return None (ignored).
            let part = ChemicalModulePart {
                mk2: false,
                sneak: m.sneak.clone(),
            };
            let mut use_item_ev = UseItemEvent {
                stack: &stack,
                hand: Hand::Off,
                player: 42,
                player_entity_id: 1,
            };
            assert_eq!(
                ItemPart::use_item(&part, HostSide::Server(&mut host), &mut use_item_ev),
                None
            );

            // Main-hand without sneaking passes through.
            let mut use_item_main = UseItemEvent {
                stack: &stack,
                hand: Hand::Main,
                player: 42,
                player_entity_id: 1,
            };
            assert_eq!(
                ItemPart::use_item(&part, HostSide::Server(&mut host), &mut use_item_main),
                Some(InteractionResult::Pass)
            );
        });
    }

    #[test]
    fn item_custom_data_round_trip_and_tooltips() {
        let entries = vec![ModEntry::new(
            "mekanisticrouters",
            Box::new(Mekanisticrouters::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            host.registries
                .resolve_items(
                    rules::ALL_ITEMS
                        .into_iter()
                        .map(|id| Identifier::parse(id).expect("valid id")),
                )
                .expect("resolve items");
            let mk2_id = Identifier::parse(ITEM_MODULE_MK2).expect("valid id");
            let mk2_key = ItemsHost::item_key(&host, &mk2_id).expect("mk2 key");
            let mut stack = ItemStack::new(mk2_key, 1).expect("item stack");

            let cs = ChemicalSettings {
                direction: TransferDirection::FromRouter,
                max_transfer: 500,
                regulate_absolute: true,
            };
            write_chemical_settings(&mut stack, cs);
            assert_eq!(read_chemical_settings(&stack), cs);

            let target = ModuleTarget {
                dimension: "minecraft:overworld".into(),
                pos: [10, 64, -5],
                face: [0, 1, 0],
            };
            write_target(&mut stack, &target);
            assert_eq!(read_target(&stack), Some(target));

            let rs = RefillSettings {
                section: RefillSection::MainNoHotbar,
            };
            write_refill_settings(&mut stack, rs);
            assert_eq!(read_refill_settings(&stack), rs);

            write_owner(&mut stack, "Tester", 0xABCD);
            assert_eq!(
                read_owner(&stack),
                Some(("Tester".to_string(), format!("{:032x}", 0xABCDu128)))
            );

            let mod_lines = format_chemical_module_tooltip(&stack, true);
            assert!(mod_lines.len() >= 5);
            let refill_lines = format_refill_module_tooltip(&stack);
            assert_eq!(refill_lines.len(), 3);
            let upg_lines = format_upgrade_tooltip();
            assert_eq!(upg_lines.len(), 3);
        });
    }

    #[test]
    fn sneak_tracker_updates_correctly() {
        let tracker = SneakTracker::default();
        assert!(!tracker.is_sneaking(1));
        tracker.set(1, true);
        assert!(tracker.is_sneaking(1));
        tracker.set(1, false);
        assert!(!tracker.is_sneaking(1));
    }
}
