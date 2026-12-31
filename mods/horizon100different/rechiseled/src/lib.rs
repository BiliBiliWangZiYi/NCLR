//! Horizon port of Rechiseled (`rechiseled`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.
//! Asset policy: `CLEAN_ROOM_ORIGINAL` — 100% original procedural pixel-art textures,
//! shared models, blockstates, lang, and atlas bundled inside `.hmod` (no `[[jar]]` layer).

pub mod rules;
mod game;

use game::lock;
use mod_api::*;
use rules::{BlockShape, ChiselState, DisplayVariant, RecipeIndex};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Chest-menu slot indices (9x6 = 54 slots).
const SLOT_SOURCE: i32 = 0;
const SLOT_SHAPE: i32 = 2;
const SLOT_CONNECTING: i32 = 3;
const SLOT_CHISEL_ALL_SHAPE: i32 = 4;
const SLOT_CHISEL_ALL_ANY: i32 = 5;
const SLOT_PREV_PAGE: i32 = 6;
const SLOT_PAGE_INFO: i32 = 7;
const SLOT_NEXT_PAGE: i32 = 8;
const SLOT_VARIANT_START: i32 = 9;
const MENU_SIZE: usize = 54;

/// Commands registered by this mod.
const COMMANDS: &[&str] = &[
    "rechiseled info",
    "rechiseled open",
    "rechiseled families",
    "rechiseled cycle",
    "rechiseled select <target:id>",
    "rechiseled convert <target:id>",
];

/// Per-player active chisel chest-menu session.
struct MenuSession {
    window: i32,
    hand: Option<Hand>,
    state: ChiselState,
    source_item: Option<String>,
    source_count: u32,
    variants: Vec<DisplayVariant>,
}

/// Shared runtime state across global hooks and item parts.
#[derive(Default)]
pub struct State {
    sessions: Mutex<HashMap<u128, MenuSession>>,
}

#[derive(Default)]
pub struct Rechiseled {
    state: Arc<State>,
}

/// Item part attached to `rechiseled:chisel`.
struct ChiselPart(Arc<State>);

impl State {
    fn open_chisel_menu(
        &self,
        host: &mut dyn ServerHost,
        player: u128,
        hand: Option<Hand>,
        initial_state: ChiselState,
        source: Option<(String, u32)>,
    ) -> bool {
        let idx = RecipeIndex::global();
        let mut state = initial_state;
        let (source_item, source_count) = match source {
            Some((id, count)) => {
                if let Some(m) = idx.lookup(&id) {
                    if state.family_idx != Some(m.family_idx) {
                        state.page = 0;
                    }
                    state.family_idx = Some(m.family_idx);
                    state.shape = m.shape;
                }
                (Some(id), count)
            }
            None => (None, 0),
        };
        if state.family_idx.is_none() {
            state.family_idx = idx.family_index_by_id("rechiseled:oak_planks").or(Some(0));
        }

        let (items, variants, title) = build_menu_contents(host, &mut state, source_item.as_deref(), source_count);
        let Ok(Some(window)) = host.open_menu(player, 6, Text::literal(title), items, MenuReplace::InPlace) else {
            return false;
        };
        lock(&self.sessions).insert(
            player,
            MenuSession {
                window,
                hand,
                state,
                source_item,
                source_count,
                variants,
            },
        );
        true
    }

    fn refresh_session(&self, host: &mut dyn ServerHost, player: u128) {
        let snapshot = {
            let mut sessions = lock(&self.sessions);
            let Some(session) = sessions.get_mut(&player) else {
                return;
            };
            let (items, variants, _title) =
                build_menu_contents(host, &mut session.state, session.source_item.as_deref(), session.source_count);
            session.variants = variants;
            (session.window, items)
        };
        let _ = host.menu_set_items(player, snapshot.0, snapshot.1);
    }

    fn persist_to_hand(&self, host: &mut dyn ServerHost, player: u128, hand: Option<Hand>, state: &ChiselState) {
        let Some(hand) = hand else { return };
        let Some(living) = game::living(host, player) else { return };
        let Some(mut held) = living.hand_item(host, hand) else { return };
        if game::stack_id(host, &held) != rules::CHISEL_ITEM {
            return;
        }
        game::save_chisel_state(&mut held, state);
        let _ = living.set_hand_item(host, hand, Some(held));
    }

    fn convert_player_inventory(
        &self,
        host: &mut dyn ServerHost,
        player: u128,
        target_id: &str,
        family_idx: usize,
        shape_filter: Option<BlockShape>,
    ) -> u32 {
        let idx = RecipeIndex::global();
        let Some(p) = host.player(player) else { return 0 };
        let Some(slots) = p.inventory_slots(host) else { return 0 };
        let mut converted_items = 0u32;

        for (slot, stack) in slots {
            // Only convert main inventory (0..36) and offhand (40).
            if slot >= 36 && slot != 40 {
                continue;
            }
            let src_id = game::stack_id(host, &stack);
            if src_id == target_id {
                continue;
            }
            let Some(src_match) = idx.lookup(src_id) else {
                continue;
            };
            if src_match.family_idx != family_idx {
                continue;
            }
            if let Some(required_shape) = shape_filter
                && src_match.shape != required_shape
            {
                continue;
            }
            let Some(res) = idx.convert_to_id(src_id, stack.count(), target_id, rules::DEFAULT_MAX_STACK) else {
                continue;
            };
            if res.remainder_count == 0 {
                if let Some(out) = game::stack(host, res.output_item, res.output_count) {
                    let _ = p.set_inventory_slot(host, slot, Some(out));
                    converted_items += res.output_count;
                }
            } else {
                let dst_worth = idx.lookup(res.output_item).map(|m| m.worth_milli).unwrap_or(1000);
                if let Some(rem) = game::stack(host, src_id, res.remainder_count) {
                    let _ = p.set_inventory_slot(host, slot, Some(rem));
                }
                if let Some(out) = game::stack(host, res.output_item, res.output_count) {
                    if let Some(leftover) = game::give(host, player, out) {
                        let inserted = res.output_count.saturating_sub(leftover.count());
                        if inserted == 0 {
                            // Restore original stack if player inventory had no space for any output.
                            let _ = p.set_inventory_slot(host, slot, Some(stack));
                            continue;
                        }
                        let consumed = rules::partial_consumed_source(src_match.worth_milli, dst_worth, inserted);
                        let new_rem = stack.count().saturating_sub(consumed);
                        let rem_stack = game::stack(host, src_id, new_rem);
                        let _ = p.set_inventory_slot(host, slot, rem_stack);
                        converted_items += inserted;
                        continue;
                    }
                    converted_items += res.output_count;
                }
            }
        }
        converted_items
    }

    fn handle_menu_click(&self, host: &mut dyn ServerHost, event: &MenuClickedEvent) {
        let player = event.uuid;
        let slot = event.slot;

        // Check if click belongs to our open chisel window.
        let (is_ours, hand, family_idx, shape, connecting, page, variants_len, source_item, source_count) = {
            let sessions = lock(&self.sessions);
            let Some(session) = sessions.get(&player) else { return };
            if session.window != event.window {
                return;
            }
            (
                true,
                session.hand,
                session.state.family_idx,
                session.state.shape,
                session.state.connecting,
                session.state.page,
                session.variants.len(),
                session.source_item.clone(),
                session.source_count,
            )
        };
        if !is_ours {
            return;
        }

        let idx = RecipeIndex::global();

        // Click inside player inventory (bottom 36 slots): load that chiselable item as active source!
        if slot >= MENU_SIZE as i32 {
            let inv_index = (slot - MENU_SIZE as i32) as usize;
            let p_slot = if inv_index < 27 { (inv_index + 9) as u32 } else { (inv_index - 27) as u32 };
            if let Some(p) = host.player(player)
                && let Some(slots) = p.inventory_slots(host)
                && let Some((_, st)) = slots.into_iter().find(|(s, _)| *s == p_slot)
            {
                let id = game::stack_id(host, &st);
                if let Some(m) = idx.lookup(id) {
                    let new_state = {
                        let mut sessions = lock(&self.sessions);
                        let Some(session) = sessions.get_mut(&player) else { return };
                        if session.state.family_idx != Some(m.family_idx) {
                            session.state.page = 0;
                        }
                        session.state.family_idx = Some(m.family_idx);
                        session.state.shape = m.shape;
                        session.state.connecting = m.connecting;
                        session.source_item = Some(id.to_string());
                        session.source_count = st.count();
                        session.state.clone()
                    };
                    self.persist_to_hand(host, player, hand, &new_state);
                    self.refresh_session(host, player);
                }
            }
            return;
        }

        match slot {
            SLOT_SHAPE => {
                let new_state = {
                    let mut sessions = lock(&self.sessions);
                    let Some(session) = sessions.get_mut(&player) else { return };
                    session.state.shape = session.state.shape.next();
                    session.state.page = 0;
                    session.state.clone()
                };
                self.persist_to_hand(host, player, hand, &new_state);
                self.refresh_session(host, player);
            }
            SLOT_CONNECTING => {
                let new_state = {
                    let mut sessions = lock(&self.sessions);
                    let Some(session) = sessions.get_mut(&player) else { return };
                    session.state.connecting = !session.state.connecting;
                    session.state.clone()
                };
                self.persist_to_hand(host, player, hand, &new_state);
                self.refresh_session(host, player);
            }
            SLOT_PREV_PAGE => {
                if page > 0 {
                    let mut sessions = lock(&self.sessions);
                    if let Some(session) = sessions.get_mut(&player) {
                        session.state.page = session.state.page.saturating_sub(1);
                    }
                    drop(sessions);
                    self.refresh_session(host, player);
                }
            }
            SLOT_NEXT_PAGE => {
                let total_pages = ChiselState::default().page_count(variants_len);
                if page + 1 < total_pages {
                    let mut sessions = lock(&self.sessions);
                    if let Some(session) = sessions.get_mut(&player) {
                        session.state.page += 1;
                    }
                    drop(sessions);
                    self.refresh_session(host, player);
                }
            }
            SLOT_CHISEL_ALL_SHAPE | SLOT_CHISEL_ALL_ANY => {
                let Some(fam) = family_idx else { return };
                let target = {
                    let sessions = lock(&self.sessions);
                    let Some(session) = sessions.get(&player) else { return };
                    session
                        .state
                        .selected_target
                        .clone()
                        .or_else(|| session.variants.first().map(|v| v.item.to_string()))
                };
                let Some(target_id) = target else { return };
                let filter = if slot == SLOT_CHISEL_ALL_SHAPE {
                    let src_shape = source_item.as_deref().and_then(|s| idx.lookup(s)).map(|m| m.shape);
                    Some(src_shape.unwrap_or(shape))
                } else {
                    None
                };
                let total = self.convert_player_inventory(host, player, &target_id, fam, filter);
                game::tell(
                    host,
                    player,
                    format!("[Rechiseled] Converted {total} items to {}.", rules::human_name(&target_id)),
                );
                self.refresh_session(host, player);
            }
            s if (SLOT_VARIANT_START..MENU_SIZE as i32).contains(&s) => {
                let offset = (s - SLOT_VARIANT_START) as usize + page * rules::MENU_VARIANT_SLOTS;
                let chosen = {
                    let mut sessions = lock(&self.sessions);
                    let Some(session) = sessions.get_mut(&player) else { return };
                    let Some(v) = session.variants.get(offset).copied() else { return };
                    session.state.entry_idx = v.entry_idx;
                    session.state.selected_target = Some(v.item.to_string());
                    session.state.connecting = connecting;
                    (v, session.state.clone())
                };
                let (variant, new_state) = chosen;
                self.persist_to_hand(host, player, hand, &new_state);

                // If a source block is loaded, convert matching items of the source's shape immediately.
                if let (Some(src_id), count) = (source_item, source_count)
                    && let Some(fam) = family_idx
                    && count > 0
                    && src_id != variant.item
                    && let Some(src_match) = idx.lookup(&src_id)
                    && let Some(res) = idx.convert(&src_id, count, fam, variant.entry_idx, shape, connecting, rules::DEFAULT_MAX_STACK)
                {
                    let total = self.convert_player_inventory(host, player, res.output_item, fam, Some(src_match.shape));
                    if total > 0 {
                        game::tell(
                            host,
                            player,
                            format!("[Rechiseled] Chiseled {total}x {}.", rules::human_name(res.output_item)),
                        );
                    }
                } else {
                    game::tell(
                        host,
                        player,
                        format!("[Rechiseled] Selected: {}.", rules::human_name(variant.item)),
                    );
                }
                self.refresh_session(host, player);
            }
            _ => {}
        }
    }
}

fn compute_menu_layout(state: &mut ChiselState) -> (Vec<DisplayVariant>, usize, usize, String) {
    let idx = RecipeIndex::global();
    let fam_idx = state.family_idx.unwrap_or(0);
    let variants = idx.variants(fam_idx, state.shape, state.connecting);
    state.clamp_page(variants.len());
    let total_pages = state.page_count(variants.len());
    let start = state.page * rules::MENU_VARIANT_SLOTS;
    let fam_title = idx.family(fam_idx).map(|f| f.title).unwrap_or("Chisel");
    let conn_label = if state.connecting { "CT" } else { "Base" };
    let title = format!("Rechiseled: {fam_title} ({}, {conn_label})", state.shape.label());
    (variants, start, total_pages, title)
}

fn build_menu_contents(
    host: &dyn Host,
    state: &mut ChiselState,
    source_item: Option<&str>,
    source_count: u32,
) -> (Vec<Option<ItemStack>>, Vec<DisplayVariant>, String) {
    let (variants, start, total_pages, title) = compute_menu_layout(state);

    let mut items: Vec<Option<ItemStack>> = vec![None; MENU_SIZE];

    if let Some(src) = source_item {
        items[SLOT_SOURCE as usize] = game::stack(host, src, source_count.clamp(1, 64));
    }

    let shape_icon = match state.shape {
        BlockShape::Block => "minecraft:stone",
        BlockShape::Slab => "minecraft:stone_slab",
        BlockShape::Stairs => "minecraft:stone_stairs",
    };
    items[SLOT_SHAPE as usize] = game::stack(host, shape_icon, 1);
    items[SLOT_CONNECTING as usize] = game::stack(
        host,
        if state.connecting { "minecraft:lime_dye" } else { "minecraft:gray_dye" },
        1,
    );
    items[SLOT_CHISEL_ALL_SHAPE as usize] = game::stack(host, "minecraft:iron_pickaxe", 1);
    items[SLOT_CHISEL_ALL_ANY as usize] = game::stack(host, "minecraft:diamond_pickaxe", 1);
    if state.page > 0 {
        items[SLOT_PREV_PAGE as usize] = game::stack(host, "minecraft:arrow", 1);
    }
    items[SLOT_PAGE_INFO as usize] = game::stack(host, "minecraft:paper", (state.page + 1).clamp(1, 64) as u32);
    if state.page + 1 < total_pages {
        items[SLOT_NEXT_PAGE as usize] = game::stack(host, "minecraft:spectral_arrow", 1);
    }

    for (i, v) in variants.iter().skip(start).take(rules::MENU_VARIANT_SLOTS).enumerate() {
        items[SLOT_VARIANT_START as usize + i] = game::stack(host, v.item, 1);
    }

    (items, variants, title)
}

#[mod_api::horizon_part]
impl ItemPart for ChiselPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let state = game::load_chisel_state(event.stack);
        // Auto-load offhand chiselable block if present.
        let other = match event.hand {
            Hand::Main => Hand::Off,
            Hand::Off => Hand::Main,
        };
        let source = game::living(host, event.player)
            .and_then(|l| l.hand_item(host, other))
            .and_then(|st| {
                let id = game::stack_id(host, &st);
                RecipeIndex::global().lookup(id).map(|_| (id.to_string(), st.count()))
            });
        self.0.open_chisel_menu(host, event.player, Some(event.hand), state, source);
        Some(InteractionResult::SuccessServer)
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            return Some(InteractionResult::Pass);
        };
        let block_id = game::block_name(host, level.block(host, event.pos));
        let idx = RecipeIndex::global();
        let mut state = game::load_chisel_state(event.stack);

        if game::is_sneaking(host, event.player) {
            if let Some(m) = idx.lookup(block_id)
                && let Some(next_id) = idx.cycle_variant(block_id, 1)
                && game::set_block_preserving(host, level, event.pos, m.shape, next_id)
            {
                state.select_item(next_id);
                self.0.persist_to_hand(host, event.player, Some(event.hand), &state);
                game::play_chisel_sound(host, level, event.pos);
                return Some(InteractionResult::SuccessServer);
            }
            return Some(InteractionResult::Pass);
        }

        let source = idx.lookup(block_id).map(|_| (block_id.to_string(), 1));
        self.0.open_chisel_menu(host, event.player, Some(event.hand), state, source);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let state = game::load_chisel_state(event.stack);
        if let Some(target) = &state.selected_target {
            event
                .lines
                .push((Text::literal(format!("Selected: {}", rules::human_name(target))), 0xFFAAAAAA));
        }
        let conn = if state.connecting { "On" } else { "Off" };
        event
            .lines
            .push((Text::literal(format!("Connected textures: {conn}")), 0xFF77AA77));
        event
            .lines
            .push((Text::literal("Right-click: menu | Shift+R-click: cycle | L-click: chisel"), 0xFF666666));
    }
}

#[mod_api::horizon_mod]
impl Hooks for Rechiseled {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let chisel = r.item_key(rules::CHISEL_ITEM);
        r.item_part(chisel, ChiselPart(self.state.clone()));
    }

    fn component_types(&self, _ctx: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.types.push(rules::STATE_COMPONENT.to_string());
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        self.state.handle_menu_click(host, event);
    }

    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        let mut sessions = lock(&self.state.sessions);
        if sessions.get(&event.uuid).is_some_and(|s| s.window == event.window) {
            sessions.remove(&event.uuid);
        }
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        let Some(player_ref) = host.players().acting_player() else {
            return Flow::Continue;
        };
        let player = player_ref.uuid();
        let Some(living) = game::living(host, player) else {
            return Flow::Continue;
        };
        let Some(held) = living.hand_item(host, Hand::Main) else {
            return Flow::Continue;
        };
        if game::stack_id(host, &held) != rules::CHISEL_ITEM {
            return Flow::Continue;
        }
        let state = game::load_chisel_state(&held);
        let Some(target_id) = state.selected_target.as_deref() else {
            return Flow::Continue;
        };
        let idx = RecipeIndex::global();
        let Some(target_match) = idx.lookup(target_id) else {
            return Flow::Continue;
        };

        let dim = host.dimension().to_string();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let origin_block = game::block_name(host, level.block(host, event.pos));
        let Some(origin_match) = idx.lookup(origin_block) else {
            return Flow::Continue;
        };
        if origin_match.family_idx != target_match.family_idx || origin_match.shape != target_match.shape {
            return Flow::Continue;
        }
        if origin_block == target_id {
            return Flow::Cancel;
        }

        let sneaking = game::is_sneaking(host, player);
        let origin_name = origin_block;
        let positions = rules::find_chiselable_positions(
            event.pos,
            event.face,
            sneaking,
            rules::DEFAULT_CHISEL_RADIUS,
            rules::DEFAULT_CHISEL_MAX_BLOCKS,
            |pos| game::block_name(host, level.block(host, pos)) == origin_name,
        );

        let mut changed = 0usize;
        for pos in positions {
            if game::set_block_preserving(host, level, pos, origin_match.shape, target_id) {
                changed += 1;
            }
        }
        if changed > 0 {
            game::play_chisel_sound(host, level, event.pos);
        }
        Flow::Cancel
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let Some(reply) = run_command(&self.state, host, event.source, event.command) else {
            return Flow::Continue;
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }
}

fn source_player_uuid(source: &CommandSource) -> Option<u128> {
    match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    }
}

fn cmd_target_id(cmd: &CommandInvocation) -> Option<String> {
    match cmd.argument("target") {
        Some(CommandArgumentValue::Id(id)) => Some(id.to_string()),
        Some(CommandArgumentValue::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = cmd.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"rechiseled") {
        return None;
    }
    let idx = RecipeIndex::global();
    match words.as_slice() {
        ["rechiseled", "info"] | ["rechiseled"] => Some(format!(
            "Rechiseled: {} families, {} entries, {} indexed blocks ({} rechiseled)",
            idx.family_count(),
            idx.entry_count(),
            idx.item_count(),
            idx.rechiseled_item_count()
        )),
        ["rechiseled", "families"] => {
            let names: Vec<&str> = idx.family_ids().into_iter().map(|s| s.split_once(':').map(|(_, p)| p).unwrap_or(s)).collect();
            Some(format!("Rechiseled families ({}): {}", names.len(), names.join(", ")))
        }
        ["rechiseled", "open"] => {
            let Some(player) = source_player_uuid(source) else {
                return Some("Player required.".into());
            };
            let Some(living) = game::living(host, player) else {
                return Some("Player required.".into());
            };
            let main = living.hand_item(host, Hand::Main);
            let (hand, chisel_state, source_item) = match main.as_ref() {
                Some(st) if game::stack_id(host, st) == rules::CHISEL_ITEM => {
                    (Some(Hand::Main), game::load_chisel_state(st), None)
                }
                Some(st) => {
                    let id = game::stack_id(host, st);
                    let src = idx.lookup(id).map(|_| (id.to_string(), st.count()));
                    (None, ChiselState::default(), src)
                }
                None => (None, ChiselState::default(), None),
            };
            if state.open_chisel_menu(host, player, hand, chisel_state, source_item) {
                Some("Opened Rechiseled chisel menu.".into())
            } else {
                Some("Could not open Rechiseled menu.".into())
            }
        }
        ["rechiseled", "cycle"] => {
            let Some(player) = source_player_uuid(source) else {
                return Some("Player required.".into());
            };
            let Some(living) = game::living(host, player) else {
                return Some("Player required.".into());
            };
            let Some(held) = living.hand_item(host, Hand::Main) else {
                return Some("Hold a chiselable block to cycle.".into());
            };
            let id = game::stack_id(host, &held);
            let Some(next_id) = idx.cycle_variant(id, 1) else {
                return Some(format!("{} is not a chiselable block.", rules::human_name(id)));
            };
            let out = game::stack(host, next_id, held.count())?;
            let _ = living.set_hand_item(host, Hand::Main, Some(out));
            Some(format!("Cycled to {}.", rules::human_name(next_id)))
        }
        ["rechiseled", "select"] => {
            let raw_target = cmd_target_id(cmd).unwrap_or_default();
            let Some(player) = source_player_uuid(source) else {
                return Some("Player required.".into());
            };
            let Some(living) = game::living(host, player) else {
                return Some("Player required.".into());
            };
            let Some(mut held) = living.hand_item(host, Hand::Main) else {
                return Some("Hold a Rechiseled chisel to select a target.".into());
            };
            if game::stack_id(host, &held) != rules::CHISEL_ITEM {
                return Some("Hold a Rechiseled chisel to select a target.".into());
            }
            let Some(target) = idx.resolve_id(&raw_target) else {
                return Some(format!("Unknown chiselable block: {raw_target}"));
            };
            let mut cs = game::load_chisel_state(&held);
            if !cs.select_item(target) {
                return Some(format!("Unknown chiselable block: {raw_target}"));
            }
            game::save_chisel_state(&mut held, &cs);
            let _ = living.set_hand_item(host, Hand::Main, Some(held));
            Some(format!("Selected {}.", rules::human_name(target)))
        }
        ["rechiseled", "convert"] => {
            let raw_target = cmd_target_id(cmd).unwrap_or_default();
            let Some(player) = source_player_uuid(source) else {
                return Some("Player required.".into());
            };
            let Some(living) = game::living(host, player) else {
                return Some("Player required.".into());
            };
            let Some(held) = living.hand_item(host, Hand::Main) else {
                return Some("Hold a chiselable block to convert.".into());
            };
            let src_id = game::stack_id(host, &held);
            let Some(target) = idx.resolve_id(&raw_target) else {
                return Some(format!("Cannot convert {}x {src_id} to {raw_target}.", held.count()));
            };
            let Some(res) = idx.convert_to_id(src_id, held.count(), target, rules::DEFAULT_MAX_STACK) else {
                return Some(format!("Cannot convert {}x {src_id} to {target}.", held.count()));
            };
            if res.remainder_count == 0 {
                if let Some(out) = game::stack(host, res.output_item, res.output_count) {
                    let _ = living.set_hand_item(host, Hand::Main, Some(out));
                }
                Some(format!(
                    "Converted {}x {} -> {}x {}.",
                    res.consumed_source,
                    rules::human_name(src_id),
                    res.output_count,
                    rules::human_name(res.output_item)
                ))
            } else {
                let src_worth = idx.lookup(src_id).map(|m| m.worth_milli).unwrap_or(1000);
                let dst_worth = idx.lookup(res.output_item).map(|m| m.worth_milli).unwrap_or(1000);
                if let Some(rem) = game::stack(host, src_id, res.remainder_count) {
                    let _ = living.set_hand_item(host, Hand::Main, Some(rem));
                }
                if let Some(out) = game::stack(host, res.output_item, res.output_count)
                    && let Some(leftover) = game::give(host, player, out)
                {
                    let inserted = res.output_count.saturating_sub(leftover.count());
                    if inserted == 0 {
                        let _ = living.set_hand_item(host, Hand::Main, Some(held));
                        return Some("Inventory full; no items converted.".into());
                    }
                    let consumed = rules::partial_consumed_source(src_worth, dst_worth, inserted);
                    let new_rem = held.count().saturating_sub(consumed);
                    let rem_stack = game::stack(host, src_id, new_rem);
                    let _ = living.set_hand_item(host, Hand::Main, rem_stack);
                    return Some(format!(
                        "Converted {}x {} -> {}x {} (inventory full).",
                        consumed,
                        rules::human_name(src_id),
                        inserted,
                        rules::human_name(res.output_item)
                    ));
                }
                Some(format!(
                    "Converted {}x {} -> {}x {}.",
                    res.consumed_source,
                    rules::human_name(src_id),
                    res.output_count,
                    rules::human_name(res.output_item)
                ))
            }
        }
        _ => Some("Usage: /rechiseled <info|open|families|cycle|select <id>|convert <id>>".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let idx = RecipeIndex::global();
            assert_eq!(idx.family_count(), 44);
            assert_eq!(idx.entry_count(), 708);
            assert_eq!(idx.rechiseled_item_count(), 3627);
        });
    }

    #[test]
    fn commands_list_uses_typed_id_args() {
        assert_eq!(COMMANDS.len(), 6);
        for c in COMMANDS {
            if c.contains('<') {
                assert!(c.contains("<target:id>"), "command {c} must use <target:id>");
            }
        }
    }

    #[test]
    fn command_info_and_families_respond_on_fake_host() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let src = CommandSource::Console { permission: PermissionLevel::Owners };
            let cmd = CommandInvocation::new(
                vec!["rechiseled".into(), "info".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let reply = run_command(&state, &mut host, &src, &cmd).expect("reply");
            assert!(reply.contains("44 families"));
            assert!(reply.contains("708 entries"));
            assert!(reply.contains("3627 rechiseled"));

            let fam_cmd = CommandInvocation::new(
                vec!["rechiseled".into(), "families".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let fam_reply = run_command(&state, &mut host, &src, &fam_cmd).expect("fam reply");
            assert!(fam_reply.contains("oak_planks"));
            assert!(fam_reply.contains("stone"));
        });
    }

    #[test]
    fn builds_menu_layout_for_oak_planks_and_clamps_page() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let mut state = ChiselState::default();
            state.family_idx = RecipeIndex::global().family_index_by_id("rechiseled:oak_planks");
            state.page = 5;
            let (variants, start, total_pages, title) = compute_menu_layout(&mut state);
            assert_eq!(variants.len(), 20);
            assert_eq!(start, 0);
            assert_eq!(total_pages, 1);
            assert_eq!(state.page, 0);
            assert!(title.contains("Oak Planks"));
            assert!(title.contains("Block"));
            assert!(title.contains("CT"));
        });
    }

    #[test]
    fn builds_menu_layout_for_slabs_stairs_and_base_mode() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let mut state = ChiselState::default();
            state.family_idx = RecipeIndex::global().family_index_by_id("rechiseled:cobblestone");
            state.shape = BlockShape::Slab;
            state.connecting = false;
            let (slab_vars, _, _, slab_title) = compute_menu_layout(&mut state);
            assert!(!slab_vars.is_empty());
            assert!(slab_title.contains("Slab"));
            assert!(slab_title.contains("Base"));

            state.shape = BlockShape::Stairs;
            let (stair_vars, _, _, stair_title) = compute_menu_layout(&mut state);
            assert!(!stair_vars.is_empty());
            assert!(stair_title.contains("Stairs"));
            assert!(stair_title.contains("Base"));
        });
    }

    #[test]
    fn console_commands_require_player_cleanly() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let src = CommandSource::Console { permission: PermissionLevel::Owners };

            for sub in ["open", "cycle"] {
                let cmd = CommandInvocation::new(
                    vec!["rechiseled".into(), sub.into()],
                    vec![],
                    DimensionKey::OVERWORLD,
                    [0.0, 100.0, 0.0],
                );
                let reply = run_command(&state, &mut host, &src, &cmd).expect("reply");
                assert_eq!(reply, "Player required.");
            }
            for sub in ["select", "convert"] {
                let cmd = CommandInvocation::new(
                    vec!["rechiseled".into(), sub.into()],
                    vec![CommandArgument::new(
                        "target".to_string(),
                        CommandArgumentValue::String("rechiseled:oak_planks_bricks".into()),
                    )],
                    DimensionKey::OVERWORLD,
                    [0.0, 100.0, 0.0],
                );
                let reply = run_command(&state, &mut host, &src, &cmd).expect("reply");
                assert_eq!(reply, "Player required.");
            }
        });
    }

    #[test]
    fn cmd_target_id_accepts_both_id_and_string() {
        let str_cmd = CommandInvocation::new(
            vec!["rechiseled".into(), "select".into()],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::String("rechiseled:oak_planks_bricks".into()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(cmd_target_id(&str_cmd).as_deref(), Some("rechiseled:oak_planks_bricks"));

        let id_cmd = CommandInvocation::new(
            vec!["rechiseled".into(), "convert".into()],
            vec![CommandArgument::new(
                "target".to_string(),
                CommandArgumentValue::Id(Identifier::from_parts("rechiseled", "stone_tiles").unwrap()),
            )],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(cmd_target_id(&id_cmd).as_deref(), Some("rechiseled:stone_tiles"));

        let empty_cmd = CommandInvocation::new(
            vec!["rechiseled".into(), "info".into()],
            vec![],
            DimensionKey::OVERWORLD,
            [0.0, 100.0, 0.0],
        );
        assert_eq!(cmd_target_id(&empty_cmd), None);
    }

    #[test]
    fn unknown_subcommand_returns_usage_and_foreign_cmd_returns_none() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let src = CommandSource::Console { permission: PermissionLevel::Owners };

            let bad = CommandInvocation::new(
                vec!["rechiseled".into(), "bogus".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            let reply = run_command(&state, &mut host, &src, &bad).expect("usage reply");
            assert!(reply.starts_with("Usage: /rechiseled"));

            let foreign = CommandInvocation::new(
                vec!["other".into(), "info".into()],
                vec![],
                DimensionKey::OVERWORLD,
                [0.0, 100.0, 0.0],
            );
            assert!(run_command(&state, &mut host, &src, &foreign).is_none());
        });
    }

    #[test]
    fn chisel_commands_have_no_shadowing_literals() {
        let entries = vec![ModEntry::new("rechiseled", Box::new(Rechiseled::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let mut seen = std::collections::HashSet::new();
            for usage in COMMANDS {
                let lits: Vec<&str> = usage.split_whitespace().take_while(|t| !t.starts_with('<')).collect();
                assert!(seen.insert(lits.clone()), "duplicate literal prefix: {lits:?}");
            }
            assert_eq!(rules::STATE_COMPONENT, "rechiseled:state");
        });
    }
}
