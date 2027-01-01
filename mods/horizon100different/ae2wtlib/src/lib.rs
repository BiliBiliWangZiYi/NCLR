//! Horizon port of AE2WTLib (`ae2wtlib`, MIT).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic/`).
//! Custom crafting serializers (`ae2wtlib:combine`, `ae2wtlib:upgrade`) live in `recipes.rs`.
//! Horizon host glue lives here and in `game.rs`.

pub mod rules;
mod game;
mod optional_data;
mod recipes;

use mod_api::*;
use rules::{
    COMPONENT_TERMINAL_STATE, ITEM_MAGNET_CARD, ITEM_QUANTUM_BRIDGE_CARD,
    ITEM_UNIVERSAL_TERMINAL, IncludeExclude, MagnetMode, RECIPE_TYPE_COMBINE, RECIPE_TYPE_UPGRADE,
    TerminalType, WtlibConfig,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Shared runtime state across hooks and item parts.
#[derive(Default)]
pub struct State {
    config: Mutex<WtlibConfig>,
    server_tick_count: Mutex<u64>,
    last_player_tick: Mutex<HashMap<u128, u64>>,
    ae2_loaded: AtomicBool,
}

impl State {
    fn ae2_loaded(&self) -> bool {
        self.ae2_loaded.load(Ordering::Relaxed)
    }
}

/// Top-level mod entry point.
#[derive(Default)]
pub struct Ae2wtlib {
    pub state: Arc<State>,
}

/// Item part for AE2WTLib wireless terminals (WCT/WET/WAT/WUT).
struct TerminalPart {
    state: Arc<State>,
    item_id: &'static str,
}

#[mod_api::horizon_part]
impl ItemPart for TerminalPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(player) = server.player(event.player) else {
            return Some(InteractionResult::Pass);
        };
        let sneaking = player.is_secondary_use_active(&*server).unwrap_or(false);
        let range = game::lock(&self.state.config).magnet_card_range;
        let slot_idx = match event.hand {
            Hand::Main => player.selected_slot(&*server).map(|s| s as u32),
            Hand::Off => Some(40),
        };
        let mut st = game::read_state(&*server, event.stack);

        if sneaking {
            if self.item_id == ITEM_UNIVERSAL_TERMINAL && st.installed.count() >= 2 {
                if let Some(next) = st.cycle_terminal(false) {
                    if let Some(idx) = slot_idx {
                        let mut updated = event.stack.clone();
                        if game::write_state(&mut updated, &st) {
                            let _ = player.update_inventory_slot(server, idx, updated);
                        }
                    }
                    game::action_bar(
                        server,
                        event.player,
                        format!("Current Terminal: {}", next.display_name()),
                    );
                    return Some(InteractionResult::SuccessServer);
                }
            } else if let Some(next_mode) = st.cycle_magnet() {
                if let Some(idx) = slot_idx {
                    let mut updated = event.stack.clone();
                    if game::write_state(&mut updated, &st) {
                        let _ = player.update_inventory_slot(server, idx, updated);
                    }
                }
                game::action_bar(
                    server,
                    event.player,
                    format!("Magnet Card: {}", next_mode.display_name()),
                );
                return Some(InteractionResult::SuccessServer);
            }
        }

        if self.item_id == ITEM_UNIVERSAL_TERMINAL && st.installed.is_empty() {
            game::action_bar(
                server,
                event.player,
                "This terminal does not contain any other terminals",
            );
        }
        let summary = game::summarize_state(self.item_id, &st, range);
        game::tell(server, event.player, summary);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let st = game::read_state(host, event.stack);
        let installed = st.installed.list();
        if self.item_id == ITEM_UNIVERSAL_TERMINAL {
            let cur = st
                .current
                .map_or("None", TerminalType::display_name);
            event
                .lines
                .push((Text::literal(format!("Current Terminal: {cur}")), 0xFF55_FFFF));
            if !installed.is_empty() {
                event
                    .lines
                    .push((Text::literal("Installed Terminals:"), 0xFFAA_AAAA));
                for t in installed {
                    event
                        .lines
                        .push((Text::literal(format!("  - {}", t.display_name())), 0xFF7F_D8FF));
                }
            }
        }
        let mag = st.effective_magnet_mode();
        if mag != MagnetMode::NoCard {
            event.lines.push((
                Text::literal(format!("Magnet Card: {}", mag.display_name())),
                0xFF55_FF55,
            ));
        }
        if st.has_quantum_card {
            let sig = st
                .singularity_id
                .map_or_else(|| "Unbound".to_string(), |id| format!("#{id}"));
            event.lines.push((
                Text::literal(format!("Quantum Bridge Card: {sig}")),
                0xFFDD_77FF,
            ));
        }
        if st.restock {
            event
                .lines
                .push((Text::literal("Restock: On"), 0xFFFF_AA00));
        }
        event.lines.push((
            Text::literal(format!("Energy: {:.0} / {:.0} AE", st.energy, st.max_energy)),
            0xFF50_C8FF,
        ));
    }

    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let st = game::read_state(host, event.stack);
        let ratio = st.energy_bar_ratio();
        if ratio < 1.0 {
            let width = (ratio * 13.0).round().clamp(0.0, 13.0) as i32;
            *event.bar = Some((width, 0xFF50_C8FF));
        }
    }
}

/// Item part for upgrade cards (`magnet_card`, `quantum_bridge_card`).
struct UpgradeCardPart {
    card_id: &'static str,
    desc: &'static str,
}

#[mod_api::horizon_part]
impl ItemPart for UpgradeCardPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(server) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(player) = server.player(event.player) else {
            return Some(InteractionResult::Pass);
        };
        let Some((term_slot, mut term_stack, mut st)) =
            game::find_terminal_slot(&*server, player, None)
        else {
            game::tell(
                server,
                event.player,
                "[AE2WTLib] Carry a wireless terminal to install this upgrade card.",
            );
            return Some(InteractionResult::SuccessServer);
        };

        if !st.install_upgrade(self.card_id) {
            let reason = if self.card_id == ITEM_MAGNET_CARD
                && !st.installed.has(TerminalType::Crafting)
            {
                "Magnet Card requires a Crafting-capable wireless terminal."
            } else {
                "That upgrade card is already installed."
            };
            game::tell(server, event.player, format!("[AE2WTLib] {reason}"));
            return Some(InteractionResult::SuccessServer);
        }

        if !game::write_state(&mut term_stack, &st) {
            return Some(InteractionResult::Fail);
        }
        if player
            .update_inventory_slot(server, term_slot, term_stack)
            .is_err()
        {
            return Some(InteractionResult::Fail);
        }

        // Consume one card when not in creative mode.
        if !player.has_infinite_materials(&*server).unwrap_or(false) {
            let card_slot = match event.hand {
                Hand::Main => player.selected_slot(&*server).map(|s| s as u32),
                Hand::Off => Some(40),
            };
            if let Some(idx) = card_slot {
                if event.stack.count() <= 1 {
                    let _ = player.set_inventory_slot(server, idx, None);
                } else {
                    let mut rem = event.stack.clone();
                    if rem.set_count(event.stack.count() - 1).is_ok() {
                        let _ = player.update_inventory_slot(server, idx, rem);
                    }
                }
            }
        }

        game::action_bar(
            server,
            event.player,
            format!("Installed {} into terminal.", self.card_id),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event
            .lines
            .push((Text::literal(self.desc), 0xFFAA_AAAA));
        event.lines.push((
            Text::literal("Right-click while carrying a wireless terminal to install"),
            0xFF66_6666,
        ));
    }
}

/// Command usages registered under `/ae2wtlib`.
const COMMANDS: [&str; 17] = [
    "ae2wtlib status",
    "ae2wtlib magnet",
    "ae2wtlib magnet <mode:word>",
    "ae2wtlib restock",
    "ae2wtlib pickblock",
    "ae2wtlib craft_missing",
    "ae2wtlib cycle",
    "ae2wtlib cycle back",
    "ae2wtlib select <terminal:word>",
    "ae2wtlib upgrade <card:word>",
    "ae2wtlib filter <kind:word> <action:word>",
    "ae2wtlib filter <kind:word> add <item:id>",
    "ae2wtlib filter <kind:word> remove <item:id>",
    "ae2wtlib link <singularity:long>",
    "ae2wtlib config",
    "ae2wtlib config range <blocks:number>",
    "ae2wtlib config selector <enabled:boolean>",
];

/// Extract a namespaced or bare identifier argument from either `Id` or `String`.
fn arg_id_string(command: &CommandInvocation, name: &str) -> Option<String> {
    match command.argument(name)? {
        CommandArgumentValue::Id(id) => Some(id.to_string()),
        CommandArgumentValue::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn execute_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Option<Text>> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"ae2wtlib") {
        return None;
    }

    // Config commands may be executed by console or player.
    match words.as_slice() {
        ["ae2wtlib", "config"] => {
            let cfg = game::lock(&state.config);
            return Some(Some(Text::literal(format!(
                "[AE2WTLib] config: range={:.1} blocks, always_show_terminal_selector={}, ae2_loaded={}",
                cfg.magnet_card_range,
                cfg.always_show_terminal_selector,
                state.ae2_loaded(),
            ))));
        }
        ["ae2wtlib", "config", "range"] => {
            let Some(CommandArgumentValue::Number(raw)) = command.argument("blocks") else {
                return Some(Some(Text::literal("[AE2WTLib] Missing numeric range.")));
            };
            let mut cfg = game::lock(&state.config);
            return match cfg.set_magnet_range(*raw) {
                Some(clamped) => Some(Some(Text::literal(format!(
                    "[AE2WTLib] Magnet Card range set to {clamped:.1} blocks."
                )))),
                None => Some(Some(Text::literal("[AE2WTLib] Range must be finite."))),
            };
        }
        ["ae2wtlib", "config", "selector"] => {
            let Some(CommandArgumentValue::Boolean(enabled)) = command.argument("enabled") else {
                return Some(Some(Text::literal("[AE2WTLib] Missing boolean value.")));
            };
            let mut cfg = game::lock(&state.config);
            cfg.always_show_terminal_selector = *enabled;
            return Some(Some(Text::literal(format!(
                "[AE2WTLib] Always Show Terminal Selector: {enabled}"
            ))));
        }
        _ => {}
    }

    let CommandSource::Player { player, .. } = source else {
        return Some(Some(Text::literal(
            "[AE2WTLib] This subcommand requires a player.",
        )));
    };
    let uuid = player.uuid();
    let range = game::lock(&state.config).magnet_card_range;

    let Some((slot, mut stack, mut st)) = game::find_terminal_slot(&*host, *player, None) else {
        return Some(Some(Text::literal(
            "[AE2WTLib] No AE2WTLib wireless terminal found in inventory.",
        )));
    };
    let term_id = game::item_id(&*host, &stack);
    let mut dirty = false;

    let msg = match words.as_slice() {
        ["ae2wtlib", "status"] => game::summarize_state(&term_id, &st, range),
        ["ae2wtlib", "magnet"] => {
            if let Some(CommandArgumentValue::String(mode_name)) = command.argument("mode") {
                let Some(mode) = MagnetMode::from_name(mode_name) else {
                    return Some(Some(Text::literal(
                        "[AE2WTLib] Unknown magnet mode (use: off, inv, me, me_no_magnet).",
                    )));
                };
                if !st.set_magnet_mode(mode) {
                    "[AE2WTLib] Install a Magnet Card first.".to_string()
                } else {
                    dirty = true;
                    format!("[AE2WTLib] Magnet Card: {}", mode.display_name())
                }
            } else {
                match st.cycle_magnet() {
                    Some(next) => {
                        dirty = true;
                        format!("[AE2WTLib] Magnet Card: {}", next.display_name())
                    }
                    None => "[AE2WTLib] Install a Magnet Card first.".to_string(),
                }
            }
        }
        ["ae2wtlib", "restock"] => {
            let on = st.toggle_restock();
            dirty = true;
            format!("[AE2WTLib] Restock: {}", if on { "On" } else { "Off" })
        }
        ["ae2wtlib", "pickblock"] => {
            let on = st.toggle_pick_block();
            dirty = true;
            format!("[AE2WTLib] Pick Block: {}", if on { "On" } else { "Off" })
        }
        ["ae2wtlib", "craft_missing"] => {
            let on = st.toggle_craft_if_missing();
            dirty = true;
            format!(
                "[AE2WTLib] Craft if Missing: {}",
                if on { "On" } else { "Off" }
            )
        }
        ["ae2wtlib", "cycle"] => match st.cycle_terminal(false) {
            Some(next) => {
                dirty = true;
                format!("[AE2WTLib] Current Terminal: {}", next.display_name())
            }
            None => "[AE2WTLib] This terminal does not contain any other terminals".to_string(),
        },
        ["ae2wtlib", "cycle", "back"] => match st.cycle_terminal(true) {
            Some(next) => {
                dirty = true;
                format!("[AE2WTLib] Current Terminal: {}", next.display_name())
            }
            None => "[AE2WTLib] This terminal does not contain any other terminals".to_string(),
        },
        ["ae2wtlib", "select"] => {
            let Some(CommandArgumentValue::String(name)) = command.argument("terminal") else {
                return Some(None);
            };
            let Some(target) = TerminalType::from_id(name) else {
                return Some(Some(Text::literal(
                    "[AE2WTLib] Unknown terminal (use: crafting, pattern_encoding, pattern_access).",
                )));
            };
            if st.select_terminal(target) {
                dirty = true;
                format!("[AE2WTLib] Current Terminal: {}", target.display_name())
            } else {
                format!(
                    "[AE2WTLib] {} is not installed in this terminal.",
                    target.display_name()
                )
            }
        }
        ["ae2wtlib", "upgrade"] => {
            let Some(CommandArgumentValue::String(card_name)) = command.argument("card") else {
                return Some(None);
            };
            let card_id = match card_name.to_ascii_lowercase().as_str() {
                "magnet" | "magnet_card" => ITEM_MAGNET_CARD,
                "quantum" | "quantum_bridge_card" => ITEM_QUANTUM_BRIDGE_CARD,
                _ => {
                    return Some(Some(Text::literal(
                        "[AE2WTLib] Unknown upgrade card (use: magnet, quantum).",
                    )));
                }
            };
            let creative = player.has_infinite_materials(&*host).unwrap_or(false);
            let card_slot = game::find_item_slot(&*host, *player, card_id);
            if !creative && card_slot.is_none() {
                format!("[AE2WTLib] Missing {card_id} in inventory.")
            } else if !st.install_upgrade(card_id) {
                format!("[AE2WTLib] Cannot install {card_id} on this terminal.")
            } else {
                if !creative
                    && let Some((c_slot, c_stack)) = card_slot
                {
                    if c_stack.count() <= 1 {
                        let _ = player.set_inventory_slot(host, c_slot, None);
                    } else {
                        let mut rem = c_stack;
                        let new_count = rem.count() - 1;
                        if rem.set_count(new_count).is_ok() {
                            let _ = player.update_inventory_slot(host, c_slot, rem);
                        }
                    }
                }
                dirty = true;
                format!("[AE2WTLib] Installed {card_id}.")
            }
        }
        ["ae2wtlib", "filter"] => {
            let Some(CommandArgumentValue::String(kind)) = command.argument("kind") else {
                return Some(None);
            };
            let pickup = match kind.to_ascii_lowercase().as_str() {
                "pickup" => true,
                "insert" => false,
                _ => {
                    return Some(Some(Text::literal(
                        "[AE2WTLib] Filter kind must be 'pickup' or 'insert'.",
                    )));
                }
            };
            let Some(CommandArgumentValue::String(action)) = command.argument("action") else {
                return Some(None);
            };
            match action.to_ascii_lowercase().as_str() {
                "allow" | "deny" => {
                    let mode = IncludeExclude::from_str(action).unwrap();
                    if pickup {
                        st.pickup_mode = mode;
                    } else {
                        st.insert_mode = mode;
                    }
                    dirty = true;
                    format!("[AE2WTLib] {kind} filter mode: {}", mode.display_name())
                }
                "clear" => {
                    if pickup {
                        st.pickup_filter.clear();
                    } else {
                        st.insert_filter.clear();
                    }
                    dirty = true;
                    format!("[AE2WTLib] Cleared {kind} filter.")
                }
                "copy" => {
                    if pickup {
                        st.copy_pickup_to_insert();
                        dirty = true;
                        "[AE2WTLib] Copied pickup filter to insert.".to_string()
                    } else {
                        st.copy_insert_to_pickup();
                        dirty = true;
                        "[AE2WTLib] Copied insert filter to pickup.".to_string()
                    }
                }
                "switch" => {
                    st.switch_filters();
                    dirty = true;
                    "[AE2WTLib] Switched pickup and insert filters.".to_string()
                }
                "list" => {
                    format!("[AE2WTLib] {kind} filter: {}", st.format_filter_list(pickup))
                }
                _ => "[AE2WTLib] Unknown filter action (allow, deny, clear, copy, switch, list)."
                    .to_string(),
            }
        }
        ["ae2wtlib", "filter", "add"] | ["ae2wtlib", "filter", "remove"] => {
            let is_add = words[2] == "add";
            let Some(CommandArgumentValue::String(kind)) = command.argument("kind") else {
                return Some(None);
            };
            let Some(target_item) = arg_id_string(command, "item") else {
                return Some(None);
            };
            let pickup = match kind.to_ascii_lowercase().as_str() {
                "pickup" => true,
                "insert" => false,
                _ => {
                    return Some(Some(Text::literal(
                        "[AE2WTLib] Filter kind must be 'pickup' or 'insert'.",
                    )));
                }
            };
            let ok = if is_add {
                st.add_filter_item(pickup, &target_item)
            } else {
                st.remove_filter_item(pickup, &target_item)
            };
            if ok {
                dirty = true;
                format!(
                    "[AE2WTLib] {} {target_item} ({kind} filter).",
                    if is_add { "Added" } else { "Removed" }
                )
            } else {
                format!("[AE2WTLib] No change to {kind} filter for {target_item}.")
            }
        }
        ["ae2wtlib", "link"] => {
            let sig = match command.argument("singularity") {
                Some(CommandArgumentValue::Long(s)) => *s,
                Some(CommandArgumentValue::Integer(s)) => i64::from(*s),
                _ => return Some(None),
            };
            if !st.has_quantum_card {
                "[AE2WTLib] Missing Quantum Bridge Card".to_string()
            } else {
                st.singularity_id = Some(sig);
                dirty = true;
                format!("[AE2WTLib] Bound entangled singularity frequency #{sig}.")
            }
        }
        _ => return Some(None),
    };

    if dirty && game::write_state(&mut stack, &st) {
        let _ = player.update_inventory_slot(host, slot, stack);
    }
    let _ = uuid;
    Some(Some(Text::literal(msg)))
}

fn make_item(id: &str, max_stack: u8, rarity: Rarity) -> Item {
    let mut item = Item::new(id, "minecraft:stick");
    item.max_stack_size = Some(max_stack);
    item.rarity = Some(rarity);
    item
}

/// Item declarations emitted during `Hooks::items`.
pub fn declared_items() -> Vec<Item> {
    vec![
        make_item(ITEM_MAGNET_CARD, rules::UPGRADE_CARD_MAX_STACK, Rarity::Uncommon),
        make_item(
            ITEM_QUANTUM_BRIDGE_CARD,
            rules::UPGRADE_CARD_MAX_STACK,
            Rarity::Rare,
        ),
        make_item(rules::ITEM_PATTERN_ENCODING_TERMINAL, 1, Rarity::Uncommon),
        make_item(rules::ITEM_PATTERN_ACCESS_TERMINAL, 1, Rarity::Uncommon),
        make_item(ITEM_UNIVERSAL_TERMINAL, 1, Rarity::Rare),
    ]
}

/// Custom NBT component types emitted during `Hooks::component_types`.
pub fn declared_component_types() -> Vec<String> {
    vec![COMPONENT_TERMINAL_STATE.to_string()]
}

#[mod_api::horizon_mod]
impl Hooks for Ae2wtlib {
    fn items(&self, context: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        self.state
            .ae2_loaded
            .store(context.mods().get(rules::AE2_MOD_ID).is_some(), Ordering::Relaxed);
        event.items.extend(declared_items());
    }

    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.extend(declared_component_types());
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event
            .files
            .extend(optional_data::entries(self.state.ae2_loaded()));
    }

    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != "minecraft:tools_and_utilities" {
            return;
        }
        for id in rules::ALL_ITEMS {
            if let Ok(parsed) = Identifier::parse(id)
                && let Some(key) = host.item_key(&parsed)
                && let Some(stack) = ItemStack::new(key, 1)
            {
                event.items.push(stack);
            }
        }
    }

    fn register(&self, r: &mut dyn Registrar, ctx: &RegistrationContext) {
        let ae2_loaded = ctx.mods().get(rules::AE2_MOD_ID).is_some();
        self.state.ae2_loaded.store(ae2_loaded, Ordering::Relaxed);

        // Custom WUT crafting recipe serializers.
        let combine = recipes::CombineKind::new(r, ae2_loaded);
        r.register_crafting_recipe_serializer(RECIPE_TYPE_COMBINE, combine);
        let upgrade = recipes::UpgradeKind::new(r, ae2_loaded);
        r.register_crafting_recipe_serializer(RECIPE_TYPE_UPGRADE, upgrade);

        // Attach ItemParts to the 3 terminal items.
        for item_id in rules::TERMINAL_ITEMS {
            let key = r.item_key(item_id);
            r.item_part(
                key,
                TerminalPart {
                    state: self.state.clone(),
                    item_id,
                },
            );
        }

        // Attach ItemParts to the 2 upgrade cards.
        let magnet_key = r.item_key(ITEM_MAGNET_CARD);
        r.item_part(
            magnet_key,
            UpgradeCardPart {
                card_id: ITEM_MAGNET_CARD,
                desc: "Magnet upgrade for the Wireless Crafting Terminal",
            },
        );
        let quantum_key = r.item_key(ITEM_QUANTUM_BRIDGE_CARD);
        r.item_part(
            quantum_key,
            UpgradeCardPart {
                card_id: ITEM_QUANTUM_BRIDGE_CARD,
                desc: "Allows wireless terminals to connect to a quantum bridge for unlimited range",
            },
        );
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            let mut ticks = game::lock(&self.state.server_tick_count);
            *ticks = ticks.wrapping_add(1);
        }
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(server) = host else {
            return;
        };
        let uuid = event.player.uuid();
        let current_tick = *game::lock(&self.state.server_tick_count);
        {
            let mut seen = game::lock(&self.state.last_player_tick);
            if seen.get(&uuid) == Some(&current_tick) {
                return;
            }
            seen.insert(uuid, current_tick);
        }

        let range = game::lock(&self.state.config).magnet_card_range;
        if let Some((_slot, _stack, st)) = game::find_terminal_slot(&*server, event.player, None)
            && st.effective_magnet_mode().magnet()
        {
            let _ = game::run_magnet_scan(server, event.player, &st, range);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match execute_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                if let Some(line) = line {
                    let _ = host.commands().feedback(line);
                }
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
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("ae2wtlib", Box::new(Ae2wtlib::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("ae2wtlib"));
        });
    }

    #[test]
    fn declares_all_five_items_and_component_type() {
        let items = declared_items();
        assert_eq!(items.len(), 5);
        for expected in rules::ALL_ITEMS {
            assert!(
                items.iter().any(|i| i.id == expected),
                "missing item declaration: {expected}"
            );
        }
        let wut = items.iter().find(|i| i.id == ITEM_UNIVERSAL_TERMINAL).unwrap();
        assert_eq!(wut.max_stack_size, Some(1));
        assert_eq!(wut.rarity, Some(Rarity::Rare));

        // Upstream AE2wtlibItems declares both upgrade cards with stacksTo(1).
        let magnet = items.iter().find(|i| i.id == ITEM_MAGNET_CARD).unwrap();
        assert_eq!(magnet.max_stack_size, Some(1));
        assert_eq!(magnet.rarity, Some(Rarity::Uncommon));
        let quantum = items.iter().find(|i| i.id == ITEM_QUANTUM_BRIDGE_CARD).unwrap();
        assert_eq!(quantum.max_stack_size, Some(1));
        assert_eq!(quantum.rarity, Some(Rarity::Rare));

        let types = declared_component_types();
        assert_eq!(types, vec![COMPONENT_TERMINAL_STATE.to_string()]);
    }

    #[test]
    fn commands_use_id_kind_and_config_selector_works() {
        assert!(COMMANDS.iter().any(|c| c.contains("<item:id>")));
        assert!(!COMMANDS.iter().any(|c| c.contains("<item:word>")));

        let mod_impl = Ae2wtlib::default();
        let entries = vec![ModEntry::new("ae2wtlib", Box::new(Ae2wtlib::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };

            let cmd_sel = CommandInvocation::new(
                vec!["ae2wtlib".into(), "config".into(), "selector".into()],
                vec![CommandArgument::new(
                    "enabled".into(),
                    CommandArgumentValue::Boolean(true),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = execute_command(&mod_impl.state, &mut host, &console, &cmd_sel);
            assert!(format!("{reply:?}").contains("true"));
            assert!(game::lock(&mod_impl.state.config).always_show_terminal_selector);

            let cmd_show = CommandInvocation::new(
                vec!["ae2wtlib".into(), "config".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply_show = execute_command(&mod_impl.state, &mut host, &console, &cmd_show);
            let txt = format!("{reply_show:?}");
            assert!(txt.contains("always_show_terminal_selector=true"));
            assert!(txt.contains("ae2_loaded=false"));
        });
    }

    #[test]
    fn arg_id_string_handles_both_id_and_string_variants() {
        let id = Identifier::parse("minecraft:diamond").unwrap();
        let cmd_id = CommandInvocation::new(
            vec!["ae2wtlib".into(), "filter".into(), "add".into()],
            vec![
                CommandArgument::new("kind".into(), CommandArgumentValue::String("pickup".into())),
                CommandArgument::new("item".into(), CommandArgumentValue::Id(id)),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(arg_id_string(&cmd_id, "item").as_deref(), Some("minecraft:diamond"));

        let cmd_str = CommandInvocation::new(
            vec!["ae2wtlib".into(), "filter".into(), "add".into()],
            vec![
                CommandArgument::new("kind".into(), CommandArgumentValue::String("pickup".into())),
                CommandArgument::new(
                    "item".into(),
                    CommandArgumentValue::String("ae2:certus_quartz_crystal".into()),
                ),
            ],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert_eq!(
            arg_id_string(&cmd_str, "item").as_deref(),
            Some("ae2:certus_quartz_crystal")
        );
    }

    #[test]
    fn data_pack_files_gate_on_ae2_presence() {
        let mod_impl = Ae2wtlib::default();
        let entries = vec![ModEntry::new("ae2wtlib", Box::new(Ae2wtlib::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();

            // Standalone (ae2 absent) -> zero cross-mod recipes/advancements emitted.
            let mut files = Vec::new();
            mod_impl.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
            assert!(files.is_empty());

            // With ae2 loaded -> 8 recipes + 7 advancements emitted, all using MC 26.4.1 schema.
            mod_impl.state.ae2_loaded.store(true, Ordering::Relaxed);
            let mut files = Vec::new();
            mod_impl.data_pack_files(&mut host, &mut DataPackFilesEvent { files: &mut files });
            let n_rec = files.iter().filter(|(k, _)| k.starts_with("recipe/")).count();
            let n_adv = files.iter().filter(|(k, _)| k.starts_with("advancement/")).count();
            assert_eq!(n_rec, 8);
            assert_eq!(n_adv, 7);

            for (key, bytes) in &files {
                let text = std::str::from_utf8(bytes).expect("utf8 json");
                if key.starts_with("advancement/") {
                    assert!(
                        !text.contains("\"item\":"),
                        "legacy MC 1.20.4 item predicate in {key}"
                    );
                    assert!(
                        !text.contains("\"recipe\":"),
                        "legacy MC 1.21.1 recipe condition key in {key} (expected \"recipes\")"
                    );
                    assert!(
                        !text.contains("/ip\"") && !text.contains("/ci\"") && !text.contains("/cp\""),
                        "broken upstream recipe ID in {key}"
                    );
                }
            }
        });
    }

    #[test]
    fn registers_all_commands() {
        let mod_impl = Ae2wtlib::default();
        let entries = vec![ModEntry::new("ae2wtlib", Box::new(Ae2wtlib::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut commands = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut commands,
            };
            mod_impl.register_commands(&mut host, &mut event);
            assert_eq!(commands.len(), COMMANDS.len());
        });
    }

    #[test]
    fn config_range_command_updates_shared_state() {
        let mod_impl = Ae2wtlib::default();
        let entries = vec![ModEntry::new("ae2wtlib", Box::new(Ae2wtlib::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let console = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let cmd = CommandInvocation::new(
                vec!["ae2wtlib".into(), "config".into(), "range".into()],
                vec![CommandArgument::new(
                    "blocks".into(),
                    CommandArgumentValue::Number(32.5),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = execute_command(&mod_impl.state, &mut host, &console, &cmd);
            assert!(reply.is_some());
            assert!((game::lock(&mod_impl.state.config).magnet_card_range - 32.5).abs() < 1e-6);

            // Clamps over max range (128.0).
            let cmd_high = CommandInvocation::new(
                vec!["ae2wtlib".into(), "config".into(), "range".into()],
                vec![CommandArgument::new(
                    "blocks".into(),
                    CommandArgumentValue::Number(999.0),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let _ = execute_command(&mod_impl.state, &mut host, &console, &cmd_high);
            assert!((game::lock(&mod_impl.state.config).magnet_card_range - 128.0).abs() < 1e-6);
        });
    }

    #[test]
    fn state_component_roundtrips_nbt_string() {
        let mut st = rules::TerminalState::new_for_item(ITEM_UNIVERSAL_TERMINAL);
        st.installed.insert(TerminalType::Crafting);
        st.installed.insert(TerminalType::PatternEncoding);
        st.current = Some(TerminalType::PatternEncoding);
        st.install_upgrade(ITEM_QUANTUM_BRIDGE_CARD);
        st.install_upgrade(ITEM_MAGNET_CARD);
        st.singularity_id = Some(42_000);
        st.set_magnet_mode(MagnetMode::PickupMe);

        let comp = game::StateComponent;
        let tag = comp.encode(st.encode());
        let decoded_str = comp.decode(&tag).expect("should decode Tag::String");
        let restored = rules::TerminalState::decode(&decoded_str, ITEM_UNIVERSAL_TERMINAL);
        assert_eq!(restored, st);
        assert_eq!(comp.decode(&Tag::Int(5)), None);
    }

    #[test]
    fn decodes_all_extracted_and_optional_wut_recipes() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/ae2wtlib/recipe/wireless_universal_terminal");
        let mut combine_count = 0usize;
        let mut upgrade_count = 0usize;
        for entry in std::fs::read_dir(base).expect("wut recipe dir exists") {
            let path = entry.unwrap().path();
            let raw = std::fs::read_to_string(&path).unwrap();
            if raw.contains("\"ae2wtlib:combine\"") {
                recipes::decode_combine_json(&raw)
                    .unwrap_or_else(|e| panic!("failed to decode {}: {e}", path.display()));
                combine_count += 1;
            } else if raw.contains("\"ae2wtlib:upgrade\"") {
                recipes::decode_upgrade_json(&raw)
                    .unwrap_or_else(|e| panic!("failed to decode {}: {e}", path.display()));
                upgrade_count += 1;
            }
        }
        // Pure ae2wtlib recipes stay in mod/data/.
        assert_eq!(combine_count, 1);
        assert_eq!(upgrade_count, 2);

        // Remaining AE2-dependent WUT recipes live in optional_data.
        for (key, raw) in optional_data::AE2_GATED_FILES {
            if !key.starts_with("recipe/ae2wtlib:wireless_universal_terminal/") {
                continue;
            }
            if raw.contains("\"ae2wtlib:combine\"") {
                recipes::decode_combine_json(raw)
                    .unwrap_or_else(|e| panic!("failed to decode {key}: {e}"));
                combine_count += 1;
            } else if raw.contains("\"ae2wtlib:upgrade\"") {
                recipes::decode_upgrade_json(raw)
                    .unwrap_or_else(|e| panic!("failed to decode {key}: {e}"));
                upgrade_count += 1;
            }
        }
        assert_eq!(combine_count, 3);
        assert_eq!(upgrade_count, 3);
    }

    #[test]
    fn decode_combine_accepts_object_ingredient_form() {
        let legacy = r#"{
            "type": "ae2wtlib:combine",
            "terminalA": { "item": "ae2wtlib:wireless_pattern_access_terminal" },
            "terminalB": { "item": "ae2wtlib:wireless_pattern_encoding_terminal" },
            "terminalAName": "pattern_access",
            "terminalBName": "pattern_encoding"
        }"#;
        let parsed = recipes::decode_combine_json(legacy).expect("object ingredient form");
        assert_eq!(parsed.terminal_a_item, rules::ITEM_PATTERN_ACCESS_TERMINAL);
        assert_eq!(parsed.terminal_b_item, rules::ITEM_PATTERN_ENCODING_TERMINAL);
    }
}
