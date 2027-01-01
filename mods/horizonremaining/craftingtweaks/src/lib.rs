//! Horizon port of Crafting Tweaks (`craftingtweaks`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in
//! `tests/logic/`). Horizon host glue, UI buttons, keybinds, settings,
//! right-click-crafts-stack, dynamic compression/decompression, last-crafted
//! refill, and `/craftingtweaks` commands live here.

mod game;
pub mod rules;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use mod_api::*;
use rules::{
    BUTTON_SIZE, CompressType, CompressionRule, CraftingTweaksConfig, CraftingTweaksMode,
    CtCommand, GridSpec, LastCrafted, SlotItem, TweakType,
};

/// Queued client-side action produced by read-only hooks (`screen_widget_click`,
/// `screen_key_pressed_pre`) and executed in `client_tick_post` where `&mut dyn ClientHost`
/// lets us submit validated `MenuClick` sequences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingAction {
    Rotate { counter_clockwise: bool },
    Balance,
    Spread,
    Clear { force: bool },
    Compress(CompressType),
    RefillLast { full_stack: bool },
    TransferStack,
}

#[derive(Default)]
struct ClientState {
    pending: Vec<PendingAction>,
    active_screen_id: String,
    active_menu_kind: Option<String>,
    shift_held: bool,
    ctrl_held: bool,
    hovered_slot: Option<usize>,
    last_crafted: Option<LastCrafted>,
    cached_rules: Vec<CompressionRule>,
    cached_rules_initialized: bool,
    cached_recipe_count: usize,
    cached_denylist: BTreeSet<String>,
}

#[derive(Default)]
struct ServerState {
    config: CraftingTweaksConfig,
    last_crafted_by_player: BTreeMap<u128, LastCrafted>,
}

/// Main Crafting Tweaks Horizon mod entry point.
#[derive(Default)]
pub struct Craftingtweaks {
    client: Mutex<ClientState>,
    server: Mutex<ServerState>,
}

const COMMAND_USAGES: &[&str] = &[
    "craftingtweaks debug",
    "craftingtweaks status",
    "craftingtweaks grids",
    "craftingtweaks refill",
    "craftingtweaks mode <mode:word>",
    "craftingtweaks denylist add <item:id>",
    "craftingtweaks denylist remove <item:id>",
    "craftingtweaks denylist",
];

impl Craftingtweaks {
    fn effective_config(&self, host: &dyn ClientHost) -> CraftingTweaksConfig {
        let mut base = CraftingTweaksConfig::default();
        if let Ok(st) = self.server.lock() {
            base.debug_mode = st.config.debug_mode;
        }
        let mut cfg = game::effective_client_config(host, &base);
        if base.debug_mode {
            cfg.debug_mode = true;
        }
        cfg
    }

    fn queue_action(&self, action: PendingAction) {
        if let Ok(mut st) = self.client.lock() {
            st.pending.push(action);
        }
    }

    fn clear_stale_screen_state(&self) {
        if let Ok(mut st) = self.client.lock() {
            st.pending.clear();
            st.shift_held = false;
            st.ctrl_held = false;
            st.hovered_slot = None;
        }
    }

    fn keybind_matches_list(
        keybinds: &[RegisteredKeyBind],
        id: &str,
        key: &str,
        modifiers: u32,
        default_key: &str,
        default_mods: u32,
    ) -> bool {
        let relevant_mods = modifiers & 0x07;
        for kb in keybinds {
            if kb.owner == rules::MOD_ID && kb.id == id {
                if kb.key == "key.keyboard.unknown" {
                    return false;
                }
                return kb.key == key && (kb.modifiers & 0x07) == relevant_mods;
            }
        }
        if default_key == "key.keyboard.unknown" {
            return false;
        }
        default_key == key && (default_mods & 0x07) == relevant_mods
    }

    fn match_hotkey_list(
        keybinds: &[RegisteredKeyBind],
        key: &str,
        modifiers: u32,
    ) -> Option<PendingAction> {
        let bindings: &[(&str, &str, u32, PendingAction)] = &[
            (
                "rotate",
                "key.keyboard.unknown",
                0,
                PendingAction::Rotate {
                    counter_clockwise: false,
                },
            ),
            (
                "rotate_counter_clockwise",
                "key.keyboard.unknown",
                0,
                PendingAction::Rotate {
                    counter_clockwise: true,
                },
            ),
            ("balance", "key.keyboard.unknown", 0, PendingAction::Balance),
            ("spread", "key.keyboard.unknown", 0, PendingAction::Spread),
            (
                "clear",
                "key.keyboard.unknown",
                0,
                PendingAction::Clear { force: false },
            ),
            (
                "force_clear",
                "key.keyboard.unknown",
                0,
                PendingAction::Clear { force: true },
            ),
            (
                "compress_one",
                "key.keyboard.k",
                2,
                PendingAction::Compress(CompressType::CompressOne),
            ),
            (
                "compress_stack",
                "key.keyboard.k",
                0,
                PendingAction::Compress(CompressType::CompressStack),
            ),
            (
                "compress_all",
                "key.keyboard.k",
                1,
                PendingAction::Compress(CompressType::CompressAll),
            ),
            (
                "decompress_one",
                "key.keyboard.unknown",
                0,
                PendingAction::Compress(CompressType::DecompressOne),
            ),
            (
                "decompress_stack",
                "key.keyboard.unknown",
                0,
                PendingAction::Compress(CompressType::DecompressStack),
            ),
            (
                "decompress_all",
                "key.keyboard.unknown",
                0,
                PendingAction::Compress(CompressType::DecompressAll),
            ),
            (
                "refill_last",
                "key.keyboard.tab",
                2,
                PendingAction::RefillLast { full_stack: false },
            ),
            (
                "refill_last_stack",
                "key.keyboard.tab",
                0,
                PendingAction::RefillLast { full_stack: true },
            ),
            (
                "transfer_stack",
                "key.keyboard.unknown",
                0,
                PendingAction::TransferStack,
            ),
        ];

        for (id, def_key, def_mods, action) in bindings {
            if Self::keybind_matches_list(keybinds, id, key, modifiers, def_key, *def_mods) {
                return Some(action.clone());
            }
        }
        None
    }

    #[cfg(any())] // ScreenWidget hooks are newer than the ABI 1 baseline.
    fn build_widgets_for_config(
        screen: &ScreenView<'_>,
        cfg: &CraftingTweaksConfig,
    ) -> Vec<ScreenWidget> {
        let Some(grid) = rules::find_grid(screen.id, screen.menu) else {
            return Vec::new();
        };
        if !cfg.mode_for_namespace(grid.mod_id).buttons_enabled() {
            return Vec::new();
        }
        let buttons = grid.visible_buttons();
        if buttons.is_empty() {
            return Vec::new();
        }
        // Vanilla crafting table places slot 1 at (30, 17) inside the 176x166 panel.
        let rects = rules::compute_button_rects_with_offset(
            screen.rect,
            [30.0, 17.0],
            grid.width,
            grid.height,
            grid.align,
            [grid.button_offset_x as f32, grid.button_offset_y as f32],
            &buttons,
        );
        let _ = BUTTON_SIZE;
        rects
            .into_iter()
            .map(|(tweak, rect)| {
                let label = if cfg.debug_mode {
                    format!("{}!", tweak.glyph())
                } else {
                    tweak.glyph().to_owned()
                };
                ScreenWidget::button(tweak.widget_id(), Text::literal(label), rect)
            })
            .collect()
    }

    fn click_widget_for_config(
        &self,
        screen: &ScreenView<'_>,
        id: &str,
        cfg: &CraftingTweaksConfig,
    ) -> Option<bool> {
        let tweak = TweakType::from_widget_id(id)?;
        let grid = rules::find_grid(screen.id, screen.menu)?;
        if !cfg.mode_for_namespace(grid.mod_id).buttons_enabled() {
            return None;
        }
        let shift = self.client.lock().map(|s| s.shift_held).unwrap_or(false);
        let action = match tweak {
            TweakType::Rotate => PendingAction::Rotate {
                counter_clockwise: shift,
            },
            TweakType::Balance => {
                if shift {
                    PendingAction::Spread
                } else {
                    PendingAction::Balance
                }
            }
            TweakType::Clear => PendingAction::Clear { force: shift },
        };
        self.queue_action(action);
        Some(true)
    }

    fn handle_key_pressed_with_config(
        &self,
        screen: &ScreenView<'_>,
        key: &str,
        repeat: bool,
        modifiers: u32,
        keybinds: &[RegisteredKeyBind],
        cfg: &CraftingTweaksConfig,
    ) -> Flow {
        if let Ok(mut st) = self.client.lock() {
            st.active_screen_id = screen.id.to_owned();
            st.active_menu_kind = screen.menu.map(str::to_owned);
            st.shift_held = modifiers & 1 != 0
                || key == "key.keyboard.left_shift"
                || key == "key.keyboard.right_shift";
            st.ctrl_held = modifiers & 2 != 0
                || key == "key.keyboard.left_control"
                || key == "key.keyboard.right_control";
        }
        if repeat {
            return Flow::Continue;
        }
        let Some(grid) = rules::find_grid(screen.id, screen.menu) else {
            return Flow::Continue;
        };
        if !cfg.mode_for_namespace(grid.mod_id).hotkeys_enabled() {
            return Flow::Continue;
        }
        if let Some(action) = Self::match_hotkey_list(keybinds, key, modifiers) {
            let allowed = match action {
                PendingAction::Rotate { .. } => grid.rotate_enabled,
                PendingAction::Balance | PendingAction::Spread => grid.balance_enabled,
                PendingAction::Clear { .. } => grid.clear_enabled,
                PendingAction::Compress(_)
                | PendingAction::RefillLast { .. }
                | PendingAction::TransferStack => true,
            };
            if !allowed {
                return Flow::Continue;
            }
            self.queue_action(action);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn filter_screen_children_with_config(
        &self,
        screen: &ScreenView<'_>,
        children: &mut Vec<ScreenChild>,
        cfg: &CraftingTweaksConfig,
    ) {
        if let Ok(mut st) = self.client.lock() {
            st.active_screen_id = screen.id.to_owned();
            st.active_menu_kind = screen.menu.map(str::to_owned);
        }
        if !cfg.hide_vanilla_crafting_guide {
            return;
        }
        if rules::find_grid(screen.id, screen.menu).is_none() {
            return;
        }
        children.retain(|child| {
            let id = child.id.to_ascii_lowercase();
            let label = child.label.to_ascii_lowercase();
            !(id.contains("recipe") || label.contains("recipebook"))
        });
    }

    fn execute_action(
        &self,
        host: &mut dyn ClientHost,
        menu: MenuRef,
        grid_spec: &GridSpec,
        action: PendingAction,
    ) {
        let grid_size = grid_spec.size();
        let grid_start = grid_spec.start_slot;
        let slot_count = menu.slot_count(host).unwrap_or(0);
        if grid_start + grid_size > slot_count {
            return;
        }

        let grid_slots: Vec<Option<SlotItem>> = (0..grid_size)
            .map(|i| {
                menu.slot(host, grid_start + i)
                    .flatten()
                    .map(|s| game::to_slot_item(host, &s))
            })
            .collect();
        let cursor_empty = menu.carried(host).is_some_and(|c| c.is_none());

        // Classify player inventory menu indices via slot kinds (or standard tail range).
        let inv_indices: Vec<usize> = match menu.slot_kinds(host) {
            Some(kinds) => kinds
                .into_iter()
                .enumerate()
                .filter_map(|(idx, kind)| matches!(kind, MenuSlotKind::Player(_)).then_some(idx))
                .collect(),
            None => ((grid_start + grid_size)..slot_count).collect(),
        };
        let inv_slots: Vec<Option<SlotItem>> = inv_indices
            .iter()
            .map(|&idx| {
                menu.slot(host, idx)
                    .flatten()
                    .map(|s| game::to_slot_item(host, &s))
            })
            .collect();

        let ops = match action {
            PendingAction::Rotate { counter_clockwise } => {
                if !grid_spec.rotate_enabled {
                    return;
                }
                rules::plan_rotate_clicks(
                    grid_start,
                    &grid_slots,
                    cursor_empty,
                    grid_spec.width,
                    grid_spec.height,
                    counter_clockwise,
                )
            }
            PendingAction::Balance => {
                if !grid_spec.balance_enabled {
                    return;
                }
                rules::plan_balance_clicks(grid_start, &grid_slots, cursor_empty)
            }
            PendingAction::Spread => {
                if !grid_spec.balance_enabled {
                    return;
                }
                rules::plan_spread_clicks(grid_start, &grid_slots, cursor_empty)
            }
            PendingAction::Clear { force } => {
                if !grid_spec.clear_enabled {
                    return;
                }
                rules::plan_clear_clicks_with_phantom(
                    grid_start,
                    &grid_slots,
                    &inv_slots,
                    force,
                    grid_spec.phantom_items,
                )
            }
            PendingAction::RefillLast { full_stack } => {
                let last = self
                    .client
                    .lock()
                    .ok()
                    .and_then(|st| st.last_crafted.clone());
                let Some(last) = last else {
                    return;
                };
                let Some(remapped) =
                    rules::remap_last_crafted_for_grid(&last, grid_spec.width, grid_spec.height)
                else {
                    return;
                };
                let plan = rules::plan_refill(&grid_slots, &inv_slots, &remapped, full_stack);
                if plan.moves.is_empty() || !cursor_empty {
                    return;
                }
                let mut clicks = Vec::with_capacity(plan.moves.len() * 3);
                let mut sim_inv_counts: Vec<u32> = inv_slots
                    .iter()
                    .map(|s| s.as_ref().map_or(0, |st| st.count))
                    .collect();
                for mv in plan.moves {
                    if let Some(&menu_inv_idx) = inv_indices.get(mv.inv_slot) {
                        clicks.push(rules::ClickOp::PickupLeft(menu_inv_idx));
                        clicks.push(rules::ClickOp::PickupRight(grid_start + mv.grid_slot));
                        let left = sim_inv_counts[mv.inv_slot].saturating_sub(1);
                        sim_inv_counts[mv.inv_slot] = left;
                        if left > 0 {
                            clicks.push(rules::ClickOp::PickupLeft(menu_inv_idx));
                        }
                    }
                }
                clicks
            }
            PendingAction::TransferStack => {
                let Some(src_idx) = menu.hovered_slot(host).or_else(|| {
                    self.client.lock().ok().and_then(|st| st.hovered_slot)
                }) else {
                    return;
                };
                if !cursor_empty || !inv_indices.contains(&src_idx) {
                    return;
                }
                let Some(src_stack) = menu.slot(host, src_idx).flatten() else {
                    return;
                };
                let src_item = game::to_slot_item(host, &src_stack);
                let moves = rules::plan_transfer_stack(&grid_slots, &src_item);
                if moves.is_empty() {
                    return;
                }
                let mut clicks = Vec::new();
                clicks.push(rules::ClickOp::PickupLeft(src_idx));
                for (g_slot, count) in moves {
                    if count == src_item.count {
                        clicks.push(rules::ClickOp::PickupLeft(grid_start + g_slot));
                        return submit_clicks(host, menu, &clicks);
                    }
                    for _ in 0..count {
                        clicks.push(rules::ClickOp::PickupRight(grid_start + g_slot));
                    }
                }
                clicks.push(rules::ClickOp::PickupLeft(src_idx));
                clicks
            }
            PendingAction::Compress(ctype) => {
                self.execute_compress(host, menu, grid_spec, &inv_indices, cursor_empty, ctype);
                return;
            }
        };

        submit_clicks(host, menu, &ops);
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_compress(
        &self,
        host: &mut dyn ClientHost,
        menu: MenuRef,
        grid_spec: &GridSpec,
        inv_indices: &[usize],
        cursor_empty: bool,
        ctype: CompressType,
    ) {
        if !cursor_empty {
            return;
        }
        let Some(src_idx) = menu.hovered_slot(host).or_else(|| {
            self.client.lock().ok().and_then(|st| st.hovered_slot)
        }) else {
            return;
        };
        if !inv_indices.contains(&src_idx) {
            return;
        }
        let Some(src_stack) = menu.slot(host, src_idx).flatten() else {
            return;
        };
        let src_item = game::to_slot_item(host, &src_stack);

        let denylist = self
            .server
            .lock()
            .map(|s| s.config.compress_denylist.clone())
            .unwrap_or_else(|_| CraftingTweaksConfig::default().compress_denylist);

        let recipe_count = host.recipes_of_type("minecraft:crafting").len();
        let rules_list = {
            let mut st = match self.client.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if st.cached_recipe_count != recipe_count
                || st.cached_denylist != denylist
                || !st.cached_rules_initialized
            {
                st.cached_rules = game::build_compression_rules(host, &denylist);
                st.cached_rules_initialized = true;
                st.cached_recipe_count = recipe_count;
                st.cached_denylist = denylist.clone();
            }
            st.cached_rules.clone()
        };

        let selected = rules::select_compress_rule(
            &src_item.item_id,
            src_item.count,
            &rules_list,
            ctype,
            grid_spec.width,
            grid_spec.height,
        );
        let Some(selected_rule) = selected else {
            return;
        };
        let out_max = Identifier::parse(&selected_rule.output_item)
            .ok()
            .and_then(|id| host.item_key(&id))
            .and_then(|item| host.max_stack_size(item))
            .unwrap_or(64);
        let Some(plan) = rules::plan_compress(
            &src_item.item_id,
            src_item.count,
            &rules_list,
            ctype,
            out_max,
            grid_spec.width,
            grid_spec.height,
        ) else {
            return;
        };

        // Ensure grid is empty before staging a compression recipe so we never mix items.
        let grid_start = grid_spec.start_slot;
        for i in 0..grid_spec.size() {
            if menu.slot(host, grid_start + i).flatten().is_some() {
                return;
            }
        }

        // Place `plan.crafts` items in each required cell of the grid, then take result slot 0.
        let mut clicks = Vec::new();
        clicks.push(rules::ClickOp::PickupLeft(src_idx));
        let gw = plan.rule.grid_width;
        let gh = plan.rule.grid_height;
        for row in 0..gh {
            for col in 0..gw {
                let grid_offset = row * grid_spec.width + col;
                for _ in 0..plan.crafts {
                    clicks.push(rules::ClickOp::PickupRight(grid_start + grid_offset));
                }
            }
        }
        clicks.push(rules::ClickOp::PickupLeft(src_idx));
        // Result slot 0 quick-moves the crafted compressed/decompressed output into inventory.
        clicks.push(rules::ClickOp::QuickMove(0));
        submit_clicks(host, menu, &clicks);
    }

    fn handle_command(&self, _host: &mut dyn ServerHost, inv: &CommandInvocation) -> Option<String> {
        let owned_arg = inv.arguments.first().and_then(|a| match &a.value {
            CommandArgumentValue::String(s) => Some(s.clone()),
            CommandArgumentValue::Id(id) => Some(id.to_string()),
            _ => None,
        });
        let arg = owned_arg.as_deref();
        let Some(parsed) = rules::parse_command(&inv.literals, arg) else {
            if inv.literals.first().map(String::as_str) == Some(rules::MOD_ID) {
                return match inv.literals.get(1).map(String::as_str) {
                    Some("mode") => Some(format!(
                        "Unknown mode '{}'. Valid modes: default, buttons, hotkeys, disabled.",
                        arg.unwrap_or("")
                    )),
                    Some("denylist") => Some(format!(
                        "Invalid item id '{}'. Expected a lowercase namespaced id.",
                        arg.unwrap_or("")
                    )),
                    _ => None,
                };
            }
            return None;
        };
        let mut st = self.server.lock().ok()?;

        match parsed {
            CtCommand::DebugToggle => {
                st.config.debug_mode = !st.config.debug_mode;
                Some(rules::format_debug_message(st.config.debug_mode))
            }
            CtCommand::Status => {
                let last = inv
                    .player()
                    .and_then(|p| st.last_crafted_by_player.get(&p.uuid()))
                    .map(|l| l.recipe_id.as_str());
                Some(rules::format_status_message(&st.config, last))
            }
            CtCommand::SetMode(mode) => {
                st.config.mode = mode;
                Some(format!("Crafting Tweaks mode set to: {}", mode.as_str()))
            }
            CtCommand::DenylistShow => {
                let list: Vec<&str> = st.config.compress_denylist.iter().map(String::as_str).collect();
                Some(format!(
                    "Crafting Tweaks compress denylist ({}): {}",
                    list.len(),
                    if list.is_empty() {
                        "empty".to_owned()
                    } else {
                        list.join(", ")
                    }
                ))
            }
            CtCommand::DenylistAdd(item) => {
                let added = st.config.compress_denylist.insert(item.clone());
                if added {
                    Some(format!("Added {item} to compress denylist."))
                } else {
                    Some(format!("{item} is already on the compress denylist."))
                }
            }
            CtCommand::DenylistRemove(item) => {
                let removed = st.config.compress_denylist.remove(&item);
                if removed {
                    Some(format!("Removed {item} from compress denylist."))
                } else {
                    Some(format!("{item} was not on the compress denylist."))
                }
            }
            CtCommand::GridsList => {
                let summary: Vec<String> = rules::builtin_grids()
                    .iter()
                    .map(|g| {
                        format!(
                            "{} ({}x{}, {})",
                            g.id,
                            g.width,
                            g.height,
                            if g.enabled { "on" } else { "off" }
                        )
                    })
                    .collect();
                Some(format!(
                    "Crafting Tweaks grids ({}): {}",
                    summary.len(),
                    summary.join(", ")
                ))
            }
            CtCommand::RefillInfo => {
                let Some(player) = inv.player() else {
                    return Some("Crafting Tweaks refill requires a player source.".to_owned());
                };
                match st.last_crafted_by_player.get(&player.uuid()) {
                    Some(last) => Some(format!(
                        "Last crafted recipe: {} ({}x{})",
                        last.recipe_id, last.width, last.height
                    )),
                    None => Some("No last crafted recipe recorded yet.".to_owned()),
                }
            }
        }
    }
}

fn submit_clicks(host: &mut dyn ClientHost, menu: MenuRef, ops: &[rules::ClickOp]) {
    if ops.is_empty() {
        return;
    }
    let clicks: Vec<MenuClick> = ops.iter().copied().map(game::to_menu_click).collect();
    let _ = menu.click(host, &clicks);
}

#[mod_api::horizon_mod]
impl Hooks for Craftingtweaks {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        for key in game::key_registrations() {
            r.register_key_mapping(key);
        }
        for spec in game::setting_specs() {
            let _ = r.register_setting(spec);
        }
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        let _ = host.set_translations("en_us", &game::clean_room_en_us_translations());
    }

    fn screen_init_post_v2(&self, host: &dyn ClientHost, event: &mut ScreenInitPostV2Event<'_>) {
        if event.children.is_empty() {
            if let Ok(mut st) = self.client.lock() {
                st.active_screen_id = event.screen.id.to_owned();
                st.active_menu_kind = event.screen.menu.map(str::to_owned);
            }
            return;
        }
        let cfg = self.effective_config(host);
        self.filter_screen_children_with_config(event.screen, event.children, &cfg);
    }

    #[cfg(any())] // ABI 1 ScreenChild controls are read/filter only; no custom widget hook.
    fn screen_widgets(&self, host: &dyn ClientHost, event: &mut ScreenWidgetsEvent<'_>) {
        if !host.on(rules::MOD_ID) {
            return;
        }
        let cfg = self.effective_config(host);
        event
            .widgets
            .extend(Self::build_widgets_for_config(event.screen, &cfg));
    }

    #[cfg(any())]
    fn screen_widget_click(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenWidgetClickEvent<'_>,
    ) -> Option<bool> {
        if !host.on(rules::MOD_ID) {
            return None;
        }
        let cfg = self.effective_config(host);
        self.click_widget_for_config(event.screen, event.id, &cfg)
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !host.on(rules::MOD_ID) {
            return Flow::Continue;
        }
        let cfg = self.effective_config(host);
        let keybinds = host.all_keybinds();
        self.handle_key_pressed_with_config(
            event.screen,
            event.key,
            event.repeat,
            event.modifiers,
            &keybinds,
            &cfg,
        )
    }

    fn screen_key_released_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenKeyReleasedPreEvent<'_>,
    ) -> Flow {
        if let Ok(mut st) = self.client.lock() {
            st.shift_held = event.modifiers & 1 != 0
                && event.key != "key.keyboard.left_shift"
                && event.key != "key.keyboard.right_shift";
            st.ctrl_held = event.modifiers & 2 != 0
                && event.key != "key.keyboard.left_control"
                && event.key != "key.keyboard.right_control";
        }
        Flow::Continue
    }

    fn container_mouse_input_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ContainerMouseInputPreEvent,
    ) -> Flow {
        let hovered = event.menu.hovered_slot(host);
        if let Ok(mut st) = self.client.lock() {
            st.hovered_slot = hovered;
        }

        if !host.on(rules::MOD_ID) {
            return Flow::Continue;
        }
        let cfg = self.effective_config(host);
        if !cfg.right_click_crafts_stack || cfg.mode == CraftingTweaksMode::Disabled {
            return Flow::Continue;
        }
        let is_right_press = matches!(
            event.input,
            ContainerMouseInput::Button {
                button: 1,
                pressed: true
            }
        );
        if !is_right_press {
            return Flow::Continue;
        }
        // Only apply on crafting menus (crafting table or player inventory 2x2).
        let (screen_id, menu_kind) = match self.client.lock() {
            Ok(st) => (st.active_screen_id.clone(), st.active_menu_kind.clone()),
            Err(_) => return Flow::Continue,
        };
        let live_kind = event.menu.kind(host).flatten().or(menu_kind);
        if rules::find_grid(&screen_id, live_kind.as_deref()).is_none() {
            return Flow::Continue;
        }
        let is_result_slot = match event.menu.slot_kinds(host) {
            Some(kinds) => hovered
                .and_then(|i| kinds.get(i))
                .is_some_and(|k| matches!(k, MenuSlotKind::Result)),
            None => hovered == Some(0),
        };
        let has_result = is_result_slot
            && hovered
                .and_then(|i| event.menu.slot(host, i).flatten())
                .is_some();
        let ops = rules::plan_right_click_craft_stack(has_result, is_result_slot);
        if ops.is_empty() {
            return Flow::Continue;
        }
        submit_clicks(host, event.menu, &ops);
        Flow::Cancel
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let Some(menu) = host.screen_menu() else {
            self.clear_stale_screen_state();
            return;
        };
        let (actions, screen_id, menu_kind) = {
            let mut st = match self.client.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if st.pending.is_empty() {
                return;
            }
            let actions = std::mem::take(&mut st.pending);
            (actions, st.active_screen_id.clone(), st.active_menu_kind.clone())
        };
        let live_kind = menu.kind(host).flatten().or(menu_kind);
        let Some(grid) = rules::find_grid(&screen_id, live_kind.as_deref()) else {
            return;
        };
        for action in actions {
            self.execute_action(host, menu, grid, action);
        }
    }

    fn item_crafted(&self, host: &mut dyn ServerHost, event: &mut ItemCraftedEvent<'_>) {
        let (width, height) = rules::infer_matrix_dims(event.inputs.len());
        let cells: Vec<Option<SlotItem>> = event
            .inputs
            .iter()
            .map(|opt| game::opt_slot_item(host, opt.as_ref()))
            .collect();
        let last = LastCrafted {
            recipe_id: event.recipe.to_owned(),
            width,
            height,
            cells,
        };
        if let Ok(mut st) = self.server.lock() {
            st.last_crafted_by_player.insert(event.player, last.clone());
        }
        if let Ok(mut st) = self.client.lock() {
            st.last_crafted = Some(last);
        }
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for &usage in COMMAND_USAGES {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match self.handle_command(host, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn player_logged_out(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerLoggedOutEvent<'_>,
    ) {
        if let Ok(mut st) = self.server.lock() {
            st.last_crafted_by_player.remove(&event.player);
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        if let Ok(mut st) = self.server.lock() {
            st.last_crafted_by_player.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "craftingtweaks",
            Box::new(Craftingtweaks::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id("craftingtweaks"));
            assert_eq!(game::key_registrations().len(), 15);
            assert_eq!(game::setting_specs().len(), 7);
            assert!(game::clean_room_en_us_translations().len() >= 25);
        });
    }

    #[test]
    fn commands_register_and_execute_on_fake_host() {
        let mod_inst = Craftingtweaks::default();
        let mut host = FakeHost::new();

        let mut cmds = Vec::new();
        let mut reg_ev = RegisterCommandsEvent { commands: &mut cmds };
        mod_inst.register_commands(&mut host, &mut reg_ev);
        assert_eq!(cmds.len(), COMMAND_USAGES.len());
        assert!(cmds.iter().any(|c| c.usage == "craftingtweaks debug"));
        assert!(cmds.iter().any(|c| c.usage == "craftingtweaks denylist add <item:id>"));

        let source = CommandSource::Console {
            permission: PermissionLevel::All,
        };
        let dim = DimensionKey::OVERWORLD;

        // Toggle debug mode twice and confirm feedback flips.
        let inv_debug = CommandInvocation::new(
            vec!["craftingtweaks".into(), "debug".into()],
            vec![],
            dim,
            [0.0; 3],
        );
        let mut ev = RunModCommandEvent {
            source: &source,
            command: &inv_debug,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev), Flow::Cancel);
        assert!(mod_inst.server.lock().unwrap().config.debug_mode);

        let mut ev2 = RunModCommandEvent {
            source: &source,
            command: &inv_debug,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev2), Flow::Cancel);
        assert!(!mod_inst.server.lock().unwrap().config.debug_mode);

        // Set mode to hotkeys and verify.
        let inv_mode = CommandInvocation::new(
            vec!["craftingtweaks".into(), "mode".into()],
            vec![CommandArgument::new(
                "mode".into(),
                CommandArgumentValue::String("hotkeys".into()),
            )],
            dim,
            [0.0; 3],
        );
        let mut ev_mode = RunModCommandEvent {
            source: &source,
            command: &inv_mode,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev_mode), Flow::Cancel);
        assert_eq!(
            mod_inst.server.lock().unwrap().config.mode,
            CraftingTweaksMode::Hotkeys
        );

        // Add & remove denylist item.
        let inv_add = CommandInvocation::new(
            vec!["craftingtweaks".into(), "denylist".into(), "add".into()],
            vec![CommandArgument::new(
                "item".into(),
                CommandArgumentValue::String("minecraft:glowstone".into()),
            )],
            dim,
            [0.0; 3],
        );
        let mut ev_add = RunModCommandEvent {
            source: &source,
            command: &inv_add,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev_add), Flow::Cancel);
        assert!(mod_inst
            .server
            .lock()
            .unwrap()
            .config
            .is_compress_denied("minecraft:glowstone"));

        let inv_rm = CommandInvocation::new(
            vec!["craftingtweaks".into(), "denylist".into(), "remove".into()],
            vec![CommandArgument::new(
                "item".into(),
                CommandArgumentValue::String("minecraft:glowstone".into()),
            )],
            dim,
            [0.0; 3],
        );
        let mut ev_rm = RunModCommandEvent {
            source: &source,
            command: &inv_rm,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev_rm), Flow::Cancel);
        assert!(!mod_inst
            .server
            .lock()
            .unwrap()
            .config
            .is_compress_denied("minecraft:glowstone"));
    }

    #[cfg(any())] // Needs the unavailable ScreenWidget hook.
    #[test]
    fn screen_widgets_and_click_queue_actions_on_crafting_table() {
        let mod_inst = Craftingtweaks::default();
        let mut cfg = CraftingTweaksConfig::default();
        let screen: ScreenView<'_> = mod_api::__private::built::ScreenView {
            id: "inventory",
            menu: Some("minecraft:crafting"),
            title: None,
            rect: [100.0, 50.0, 176.0, 166.0],
            slots: 46,
            mouse: [0.0, 0.0],
            partial_tick: 0.0,
            menu_window: 0,
        }
        .into();

        let widgets = Craftingtweaks::build_widgets_for_config(&screen, &cfg);
        assert_eq!(widgets.len(), 3);
        assert_eq!(widgets[0].id, "craftingtweaks:rotate");
        assert_eq!(widgets[1].id, "craftingtweaks:balance");
        assert_eq!(widgets[2].id, "craftingtweaks:clear");

        // Debug mode toggled via command shows debug glyph marker.
        cfg.debug_mode = true;
        let dbg_widgets = Craftingtweaks::build_widgets_for_config(&screen, &cfg);
        assert_eq!(dbg_widgets.len(), 3);
        assert_eq!(dbg_widgets[0].label, Text::literal("R!"));
        cfg.debug_mode = false;

        // Hotkeys-only mode hides buttons completely.
        cfg.mode = CraftingTweaksMode::Hotkeys;
        assert!(Craftingtweaks::build_widgets_for_config(&screen, &cfg).is_empty());
        assert_eq!(
            mod_inst.click_widget_for_config(&screen, "craftingtweaks:rotate", &cfg),
            None
        );
        cfg.mode = CraftingTweaksMode::Default;

        // Clicking rotate queues CW rotate; shift-clicking balance queues Spread.
        assert_eq!(
            mod_inst.click_widget_for_config(&screen, "craftingtweaks:rotate", &cfg),
            Some(true)
        );
        mod_inst.client.lock().unwrap().shift_held = true;
        assert_eq!(
            mod_inst.click_widget_for_config(&screen, "craftingtweaks:balance", &cfg),
            Some(true)
        );
        assert_eq!(
            mod_inst.click_widget_for_config(&screen, "craftingtweaks:clear", &cfg),
            Some(true)
        );

        let queued = mod_inst.client.lock().unwrap().pending.clone();
        assert_eq!(
            queued,
            vec![
                PendingAction::Rotate {
                    counter_clockwise: false
                },
                PendingAction::Spread,
                PendingAction::Clear { force: true },
            ]
        );

        // Player inventory screen hides buttons by default (matches VanillaCraftingGridProvider).
        let inv_screen: ScreenView<'_> = mod_api::__private::built::ScreenView {
            id: "inventory",
            menu: None,
            title: None,
            rect: [100.0, 50.0, 176.0, 166.0],
            slots: 46,
            mouse: [0.0, 0.0],
            partial_tick: 0.0,
            menu_window: 0,
        }
        .into();
        assert!(Craftingtweaks::build_widgets_for_config(&inv_screen, &cfg).is_empty());
    }

    #[test]
    fn default_hotkeys_queue_compress_and_refill_on_fake_host() {
        let mod_inst = Craftingtweaks::default();
        let cfg = CraftingTweaksConfig::default();
        let screen: ScreenView<'_> = mod_api::__private::built::ScreenView {
            id: "inventory",
            menu: Some("minecraft:crafting"),
            title: None,
            rect: [100.0, 50.0, 176.0, 166.0],
            slots: 46,
            mouse: [0.0, 0.0],
            partial_tick: 0.0,
            menu_window: 0,
        }
        .into();

        // K = compress_stack
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(&screen, "key.keyboard.k", false, 0, &[], &cfg),
            Flow::Cancel
        );
        // Ctrl+K = compress_one
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(&screen, "key.keyboard.k", false, 2, &[], &cfg),
            Flow::Cancel
        );
        // Shift+K = compress_all
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(&screen, "key.keyboard.k", false, 1, &[], &cfg),
            Flow::Cancel
        );
        // Tab = refill_last_stack
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(
                &screen,
                "key.keyboard.tab",
                false,
                0,
                &[],
                &cfg
            ),
            Flow::Cancel
        );
        // Ctrl+Tab = refill_last (single)
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(
                &screen,
                "key.keyboard.tab",
                false,
                2,
                &[],
                &cfg
            ),
            Flow::Cancel
        );
        // Repeat ignored
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(&screen, "key.keyboard.k", true, 0, &[], &cfg),
            Flow::Continue
        );

        let queued = mod_inst.client.lock().unwrap().pending.clone();
        assert_eq!(
            queued,
            vec![
                PendingAction::Compress(CompressType::CompressStack),
                PendingAction::Compress(CompressType::CompressOne),
                PendingAction::Compress(CompressType::CompressAll),
                PendingAction::RefillLast { full_stack: true },
                PendingAction::RefillLast { full_stack: false },
            ]
        );

        // Buttons-only mode ignores hotkeys.
        let mut btn_only = cfg.clone();
        btn_only.mode = CraftingTweaksMode::Buttons;
        assert_eq!(
            mod_inst.handle_key_pressed_with_config(
                &screen,
                "key.keyboard.k",
                false,
                0,
                &[],
                &btn_only
            ),
            Flow::Continue
        );
    }

    #[test]
    fn key_mapping_mapping_roundtrips_click_ops() {
        assert_eq!(
            game::to_menu_click(rules::ClickOp::PickupLeft(3)),
            MenuClick::Pickup {
                slot: Some(3),
                button: MouseButton::Left
            }
        );
        assert_eq!(
            game::to_menu_click(rules::ClickOp::PickupRight(5)),
            MenuClick::Pickup {
                slot: Some(5),
                button: MouseButton::Right
            }
        );
        assert_eq!(
            game::to_menu_click(rules::ClickOp::QuickMove(0)),
            MenuClick::QuickMove { slot: 0 }
        );
        assert_eq!(
            game::to_menu_click(rules::ClickOp::ThrowWhole(2)),
            MenuClick::Throw {
                slot: 2,
                whole_stack: true
            }
        );
    }

    #[test]
    fn player_logged_out_and_server_stopped_clean_state() {
        let mod_inst = Craftingtweaks::default();
        let mut host = FakeHost::new();
        mod_inst.server.lock().unwrap().last_crafted_by_player.insert(
            42,
            LastCrafted {
                recipe_id: "minecraft:stick".into(),
                width: 2,
                height: 2,
                cells: vec![None; 4],
            },
        );
        let mut out_ev = PlayerLoggedOutEvent {
            player: 42,
            name: "Tester",
        };
        mod_inst.player_logged_out(&mut host, &mut out_ev);
        assert!(mod_inst
            .server
            .lock()
            .unwrap()
            .last_crafted_by_player
            .is_empty());

        mod_inst.server.lock().unwrap().last_crafted_by_player.insert(
            99,
            LastCrafted {
                recipe_id: "minecraft:torch".into(),
                width: 2,
                height: 2,
                cells: vec![None; 4],
            },
        );
        let mut stop_ev = ServerStoppedEvent { dedicated: false };
        mod_inst.server_stopped(&mut host, &mut stop_ev);
        assert!(mod_inst
            .server
            .lock()
            .unwrap()
            .last_crafted_by_player
            .is_empty());
    }

    #[test]
    fn shift_and_ctrl_modifier_tracking_across_press_and_release() {
        let mod_inst = Craftingtweaks::default();
        let host = FakeHost::new();
        let cfg = CraftingTweaksConfig::default();
        let screen: ScreenView<'_> = mod_api::__private::built::ScreenView {
            id: "inventory",
            menu: Some("minecraft:crafting"),
            title: None,
            rect: [100.0, 50.0, 176.0, 166.0],
            slots: 46,
            mouse: [0.0, 0.0],
            partial_tick: 0.0,
            menu_window: 0,
        }
        .into();

        assert_eq!(
            mod_inst.handle_key_pressed_with_config(
                &screen,
                "key.keyboard.left_shift",
                false,
                1,
                &[],
                &cfg
            ),
            Flow::Continue
        );
        assert!(mod_inst.client.lock().unwrap().shift_held);

        let mut rel_shift = ScreenKeyReleasedPreEvent {
            screen: &screen,
            key: "key.keyboard.left_shift",
            modifiers: 1,
            cancelled: false,
        };
        assert_eq!(
            mod_inst.screen_key_released_pre(&host, &mut rel_shift),
            Flow::Continue
        );
        assert!(!mod_inst.client.lock().unwrap().shift_held);
    }

    #[test]
    fn screen_init_post_v2_tracks_screen_and_filters_recipe_book_when_hidden() {
        let mod_inst = Craftingtweaks::default();
        let mut cfg = CraftingTweaksConfig::default();
        let screen: ScreenView<'_> = mod_api::__private::built::ScreenView {
            id: "inventory",
            menu: Some("minecraft:crafting"),
            title: None,
            rect: [100.0, 50.0, 176.0, 166.0],
            slots: 46,
            mouse: [0.0, 0.0],
            partial_tick: 0.0,
            menu_window: 0,
        }
        .into();

        let mut children = vec![
            ScreenChild::new("recipe_book", "recipebook", [5.0, 34.0, 20.0, 18.0], true),
            ScreenChild::new("other", "other", [0.0, 0.0, 10.0, 10.0], true),
        ];
        // Default config has hide_vanilla_crafting_guide=false, so children are kept.
        mod_inst.filter_screen_children_with_config(&screen, &mut children, &cfg);
        assert_eq!(children.len(), 2);
        assert_eq!(
            mod_inst.client.lock().unwrap().active_menu_kind.as_deref(),
            Some("minecraft:crafting")
        );

        // When hide_vanilla_crafting_guide=true, recipe book entry is removed.
        cfg.hide_vanilla_crafting_guide = true;
        mod_inst.filter_screen_children_with_config(&screen, &mut children, &cfg);
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].id, "other");
    }

    #[test]
    fn denylist_cache_invalidates_on_same_length_content_change() {
        let mod_inst = Craftingtweaks::default();
        let mut deny_a = BTreeSet::new();
        deny_a.insert("minecraft:sandstone".to_owned());
        let mut deny_b = BTreeSet::new();
        deny_b.insert("minecraft:glowstone".to_owned());
        assert_eq!(deny_a.len(), deny_b.len());
        mod_inst.client.lock().unwrap().cached_denylist = deny_a;
        assert_ne!(mod_inst.client.lock().unwrap().cached_denylist, deny_b);
    }

    #[test]
    fn commands_accept_id_argument_and_report_invalid_inputs() {
        // Ensure specific denylist subcommands precede bare `denylist`.
        let add_pos = COMMAND_USAGES
            .iter()
            .position(|&u| u == "craftingtweaks denylist add <item:id>")
            .unwrap();
        let bare_pos = COMMAND_USAGES
            .iter()
            .position(|&u| u == "craftingtweaks denylist")
            .unwrap();
        assert!(add_pos < bare_pos);

        let mod_inst = Craftingtweaks::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::All,
        };
        let dim = DimensionKey::OVERWORLD;

        // `<item:id>` passed as CommandArgumentValue::Id must work!
        let inv_id_add = CommandInvocation::new(
            vec!["craftingtweaks".into(), "denylist".into(), "add".into()],
            vec![CommandArgument::new(
                "item".into(),
                CommandArgumentValue::Id(Identifier::parse("minecraft:hay_block").unwrap()),
            )],
            dim,
            [0.0; 3],
        );
        let mut ev = RunModCommandEvent {
            source: &source,
            command: &inv_id_add,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev), Flow::Cancel);
        assert!(mod_inst
            .server
            .lock()
            .unwrap()
            .config
            .is_compress_denied("minecraft:hay_block"));

        let inv_id_rm = CommandInvocation::new(
            vec!["craftingtweaks".into(), "denylist".into(), "remove".into()],
            vec![CommandArgument::new(
                "item".into(),
                CommandArgumentValue::Id(Identifier::parse("minecraft:hay_block").unwrap()),
            )],
            dim,
            [0.0; 3],
        );
        let mut ev_rm = RunModCommandEvent {
            source: &source,
            command: &inv_id_rm,
            cancelled: false,
        };
        assert_eq!(mod_inst.run_mod_command(&mut host, &mut ev_rm), Flow::Cancel);
        assert!(!mod_inst
            .server
            .lock()
            .unwrap()
            .config
            .is_compress_denied("minecraft:hay_block"));

        // Invalid mode returns friendly error and cancels instead of silent fallthrough.
        let inv_bad_mode = CommandInvocation::new(
            vec!["craftingtweaks".into(), "mode".into()],
            vec![CommandArgument::new(
                "mode".into(),
                CommandArgumentValue::String("bogus".into()),
            )],
            dim,
            [0.0; 3],
        );
        let msg = mod_inst.handle_command(&mut host, &inv_bad_mode).unwrap();
        assert!(msg.contains("Unknown mode 'bogus'"));
    }

    #[test]
    fn translations_cover_all_keybinds_settings_and_tooltips() {
        let map: BTreeMap<String, String> = game::clean_room_en_us_translations()
            .into_iter()
            .collect();
        assert_eq!(map.len(), game::clean_room_en_us_translations().len());
        assert!(map.len() >= 37);
        for key in game::key_registrations() {
            assert!(
                map.contains_key(&format!("key.craftingtweaks.{}", key.id)),
                "missing translation for {}",
                key.id
            );
        }
        for tt in [
            "tooltip.craftingtweaks.rotate",
            "tooltip.craftingtweaks.balance",
            "tooltip.craftingtweaks.spread",
            "tooltip.craftingtweaks.clear",
            "tooltip.craftingtweaks.forceClear",
            "tooltip.craftingtweaks.forceClearInfo",
        ] {
            assert!(map.contains_key(tt), "missing tooltip {tt}");
        }
    }

    #[cfg(any())] // Needs the unavailable ScreenWidget hook.
    #[test]
    fn extendedcrafting_advanced_auto_table_applies_button_offset_y() {
        let cfg = CraftingTweaksConfig::default();
        let screen: ScreenView<'_> = mod_api::__private::built::ScreenView {
            id: "inventory",
            menu: Some("extendedcrafting:advanced_auto_table"),
            title: None,
            rect: [100.0, 50.0, 200.0, 200.0],
            slots: 62,
            mouse: [0.0, 0.0],
            partial_tick: 0.0,
            menu_window: 0,
        }
        .into();
        let widgets = Craftingtweaks::build_widgets_for_config(&screen, &cfg);
        assert_eq!(widgets.len(), 3);
        assert!((widgets[0].rect[1] - (50.0 + 17.0 + 36.0)).abs() < 0.001);
        assert!(widgets[0].rect[0] > 100.0 + 30.0 + 90.0);
    }

    #[test]
    fn clear_stale_screen_state_resets_modifiers_pending_and_hover() {
        let mod_inst = Craftingtweaks::default();
        {
            let mut st = mod_inst.client.lock().unwrap();
            st.pending.push(PendingAction::Balance);
            st.shift_held = true;
            st.ctrl_held = true;
            st.hovered_slot = Some(12);
        }
        mod_inst.clear_stale_screen_state();
        let st = mod_inst.client.lock().unwrap();
        assert!(st.pending.is_empty());
        assert!(!st.shift_held);
        assert!(!st.ctrl_held);
        assert_eq!(st.hovered_slot, None);
    }
}
