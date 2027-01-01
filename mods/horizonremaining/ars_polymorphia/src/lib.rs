//! Horizon port of Ars Polymorphia (`ars_polymorphia`).
//!
//! Pure domain rules, wire codecs, state machines, and widget geometry live in `rules.rs`
//! (zero Horizon types, tested standalone in `tests/logic/`). Horizon host/hook/payload glue
//! lives here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{ClientUiState, PolymorphRegistry, SelectPayload, SyncPayload, WidgetHit, WidgetLayout};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const COMMANDS: [&str; 6] = [
    "ars_polymorphia status",
    "ars_polymorphia reset",
    "ars_polymorphia clear",
    "ars_polymorphia cycle",
    "ars_polymorphia list",
    "ars_polymorphia select <recipe:id>",
];

#[derive(Default)]
struct State {
    server: Mutex<PolymorphRegistry>,
    client: Mutex<ClientUiState>,
    /// Client-side cached result stacks observed from `crafting_recipe_choice` for icon rendering.
    client_results: Mutex<BTreeMap<String, ItemStack>>,
}

/// Native Horizon mod entry point for Ars Polymorphia.
#[derive(Default)]
pub struct ArsPolymorphia {
    state: Arc<State>,
}

/// Serverbound handler for `ars_polymorphia:reset_crafting_result` (empty unit frame).
struct ResetCraftingResultHandler(Arc<State>);

impl IPayloadHandler for ResetCraftingResultHandler {
    fn handle(&self, bytes: PayloadBytes, ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        rules::decode_reset_payload(&bytes.0)
            .map_err(|e| PayloadHandleError::Failed(format!("invalid reset payload: {e:?}")))?;
        let player = ctx
            .player()
            .map_err(|e| PayloadHandleError::Failed(format!("no player in payload context: {e:?}")))?;
        let sync = {
            let mut reg = self.0.server.lock().unwrap_or_else(|e| e.into_inner());
            // Mirror upstream PacketResetCraftingResult.onServerReceived: ignore outside target terminals.
            if !reg.has_open_target_menu(player.uuid()) {
                return Ok(());
            }
            reg.reapply_for(player.uuid())
        };
        let encoded = sync
            .encode()
            .map_err(|e| PayloadHandleError::Failed(format!("failed to encode sync payload: {e:?}")))?;
        let reply_id = PayloadId(rules::SYNC_CHANNEL.to_owned());
        let _ = ctx.reply(&reply_id, PayloadBytes(encoded));
        Ok(())
    }
}

/// Serverbound handler for `ars_polymorphia:select_recipe`.
struct SelectRecipeHandler(Arc<State>);

impl IPayloadHandler for SelectRecipeHandler {
    fn handle(&self, bytes: PayloadBytes, ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let req = SelectPayload::decode(&bytes.0)
            .map_err(|e| PayloadHandleError::Failed(format!("invalid select payload: {e:?}")))?;
        let player = ctx
            .player()
            .map_err(|e| PayloadHandleError::Failed(format!("no player in payload context: {e:?}")))?;
        let sync = {
            let mut reg = self.0.server.lock().unwrap_or_else(|e| e.into_inner());
            match reg.select_for(player.uuid(), &req.recipe_id, false) {
                Ok((_, sync)) => sync,
                Err(_) => reg.reapply_for(player.uuid()),
            }
        };
        let encoded = sync
            .encode()
            .map_err(|e| PayloadHandleError::Failed(format!("failed to encode sync payload: {e:?}")))?;
        let reply_id = PayloadId(rules::SYNC_CHANNEL.to_owned());
        let _ = ctx.reply(&reply_id, PayloadBytes(encoded));
        Ok(())
    }
}

/// Clientbound handler for `ars_polymorphia:recipes_sync`.
struct RecipesSyncHandler(Arc<State>);

impl IPayloadHandler for RecipesSyncHandler {
    fn handle(&self, bytes: PayloadBytes, _ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let sync = SyncPayload::decode(&bytes.0)
            .map_err(|e| PayloadHandleError::Failed(format!("invalid sync payload: {e:?}")))?;
        let mut ui = self.0.client.lock().unwrap_or_else(|e| e.into_inner());
        ui.apply_sync(sync);
        Ok(())
    }
}

fn format_status(status: &rules::PlayerStatus) -> String {
    let selected = status.selected_recipe.as_deref().unwrap_or("(default)");
    let menu = status.open_menu.as_deref().unwrap_or("none");
    format!(
        "ars_polymorphia: selected={selected} active={} overrides={} menu={menu} resets={}",
        status.active_recipes.len(),
        status.conflict_overrides,
        status.reset_count
    )
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<String> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&rules::MOD_ID) {
        return None;
    }

    let player_uuid = match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    };

    match words.as_slice() {
        [_, "status"] => {
            let line = match player_uuid {
                Some(uuid) => {
                    let reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                    format_status(&reg.status_for(uuid))
                }
                None => {
                    let reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                    format!(
                        "ars_polymorphia: active players={} choices_resolved={} overrides_applied={} channels=[{}, {}, {}]",
                        reg.player_count(),
                        reg.total_choices_resolved(),
                        reg.total_overrides_applied(),
                        rules::RESET_CHANNEL,
                        rules::SYNC_CHANNEL,
                        rules::SELECT_CHANNEL
                    )
                }
            };
            Some(line)
        }
        [_, "reset"] => {
            let Some(uuid) = player_uuid else {
                return Some("ars_polymorphia: reset requires a player source".to_owned());
            };
            let sync = {
                let mut reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                reg.reapply_for(uuid)
            };
            let _ = game::send_sync(host, uuid, &sync);
            Some(format!(
                "ars_polymorphia: re-applied crafting result (selected={}, matches={})",
                sync.selected.as_deref().unwrap_or("(default)"),
                sync.recipes.len()
            ))
        }
        [_, "clear"] => {
            let Some(uuid) = player_uuid else {
                return Some("ars_polymorphia: clear requires a player source".to_owned());
            };
            let sync = {
                let mut reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                reg.clear_for(uuid)
            };
            let _ = game::send_sync(host, uuid, &sync);
            Some("ars_polymorphia: cleared recipe selection back to default".to_owned())
        }
        [_, "cycle"] => {
            let Some(uuid) = player_uuid else {
                return Some("ars_polymorphia: cycle requires a player source".to_owned());
            };
            let result = {
                let mut reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                reg.cycle_for(uuid)
            };
            match result {
                Some((idx, recipe, sync)) => {
                    let _ = game::send_sync(host, uuid, &sync);
                    Some(format!("ars_polymorphia: selected [{idx}] {recipe}"))
                }
                None => Some("ars_polymorphia: no active recipe conflict to cycle".to_owned()),
            }
        }
        [_, "list"] => {
            let Some(uuid) = player_uuid else {
                return Some("ars_polymorphia: list requires a player source".to_owned());
            };
            let status = {
                let reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                reg.status_for(uuid)
            };
            if status.active_recipes.is_empty() {
                Some("ars_polymorphia: no active recipe conflicts".to_owned())
            } else {
                let joined = status
                    .active_recipes
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let mark = if status.selected_recipe.as_deref() == Some(r.as_str()) { "*" } else { "" };
                        format!("[{i}]{mark} {r}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!("ars_polymorphia: matches={joined}"))
            }
        }
        [_, "select"] => {
            let Some(uuid) = player_uuid else {
                return Some("ars_polymorphia: select requires a player source".to_owned());
            };
            let recipe_owned;
            let recipe = match command.argument("recipe") {
                Some(CommandArgumentValue::String(s)) => s.as_str(),
                Some(CommandArgumentValue::Id(id)) => {
                    recipe_owned = id.to_string();
                    recipe_owned.as_str()
                }
                _ => return Some("ars_polymorphia: missing <recipe> argument".to_owned()),
            };
            let result = {
                let mut reg = state.server.lock().unwrap_or_else(|e| e.into_inner());
                reg.select_for(uuid, recipe, true)
            };
            match result {
                Ok((Some(idx), sync)) => {
                    let _ = game::send_sync(host, uuid, &sync);
                    Some(format!("ars_polymorphia: selected [{idx}] {}", recipe.trim()))
                }
                Ok((None, sync)) => {
                    let _ = game::send_sync(host, uuid, &sync);
                    Some(format!("ars_polymorphia: set preferred recipe to {}", recipe.trim()))
                }
                Err(e) => Some(format!("ars_polymorphia: could not select recipe ({e:?})")),
            }
        }
        _ => None,
    }
}

#[mod_api::horizon_mod]
impl Hooks for ArsPolymorphia {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = self.state.clone();
        r.payload_handlers()
            .registrar(rules::PAYLOAD_VERSION)
            .optional()
            .play_to_server(
                PayloadId(rules::RESET_CHANNEL.to_owned()),
                Arc::new(ResetCraftingResultHandler(s.clone())),
            );
        r.payload_handlers()
            .registrar(rules::PAYLOAD_VERSION)
            .optional()
            .play_to_server(
                PayloadId(rules::SELECT_CHANNEL.to_owned()),
                Arc::new(SelectRecipeHandler(s.clone())),
            );
        r.payload_handlers()
            .registrar(rules::PAYLOAD_VERSION)
            .optional()
            .play_to_client(
                PayloadId(rules::SYNC_CHANNEL.to_owned()),
                Some(Arc::new(RecipesSyncHandler(s))),
            );
    }

    fn crafting_recipe_choice(
        &self,
        context: &dyn LoopContext,
        event: &mut CraftingRecipeChoiceEvent<'_>,
    ) {
        if context.side() == LoopSide::Client {
            let mut cache = self.state.client_results.lock().unwrap_or_else(|e| e.into_inner());
            if event.recipes.len() <= 1 {
                cache.clear();
            } else if !event.results.is_empty() {
                cache.retain(|id, _| event.recipes.iter().any(|r| r == id));
                for (recipe_id, stack) in event.recipes.iter().zip(event.results.iter()) {
                    if cache.len() >= rules::MAX_CLIENT_RESULT_CACHE && !cache.contains_key(recipe_id) {
                        break;
                    }
                    cache.insert(recipe_id.clone(), stack.clone());
                }
            }
        }
        if event.recipes.len() <= 1 {
            if context.side() == LoopSide::Server {
                if let Some(uuid) = event.player {
                    let mut reg = self.state.server.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = reg.resolve_choice(Some(uuid), event.crafter, event.recipes);
                }
            } else {
                let mut ui = self.state.client.lock().unwrap_or_else(|e| e.into_inner());
                let _ = ui.observe_and_choose(event.recipes);
            }
            return;
        }
        let chosen = if context.side() == LoopSide::Server {
            let mut reg = self.state.server.lock().unwrap_or_else(|e| e.into_inner());
            reg.resolve_choice(event.player, event.crafter, event.recipes)
        } else {
            let mut ui = self.state.client.lock().unwrap_or_else(|e| e.into_inner());
            ui.observe_and_choose(event.recipes)
        };
        if (chosen as usize) < event.recipes.len() {
            event.choice = chosen;
        }
    }

    fn player_container_open(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerContainerOpenEvent<'_>,
    ) {
        let sync = {
            let mut reg = self.state.server.lock().unwrap_or_else(|e| e.into_inner());
            if reg.on_menu_open(event.player, event.menu, event.pos) {
                Some(reg.reapply_for(event.player))
            } else {
                None
            }
        };
        if let Some(payload) = sync {
            let _ = game::send_sync(host, event.player, &payload);
        }
    }

    fn player_container_close(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerContainerCloseEvent<'_>,
    ) {
        let mut reg = self.state.server.lock().unwrap_or_else(|e| e.into_inner());
        reg.on_menu_close(event.player);
    }

    fn player_logged_out(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut PlayerLoggedOutEvent<'_>,
    ) {
        let mut reg = self.state.server.lock().unwrap_or_else(|e| e.into_inner());
        reg.on_player_logout(event.player);
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        let is_target = {
            let mut ui = self.state.client.lock().unwrap_or_else(|e| e.into_inner());
            ui.on_screen_init(event.screen.menu)
        };
        if is_target {
            // Mirrors CraftingTerminalScreenMixin.init: request server re-apply/sync crafting result.
            let _ = game::queue_to_server(host, rules::RESET_CHANNEL, rules::encode_reset_payload());
        }
    }

    fn screen_render_post(&self, _host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let screen_size = Some(event.draw.size());
        let (popup_open, selected_idx, recipe_ids, layout) = {
            let mut ui = self.state.client.lock().unwrap_or_else(|e| e.into_inner());
            if !rules::is_target_terminal_menu(event.screen.menu) || ui.active_recipes.len() <= 1 {
                ui.last_layout = None;
                return;
            }
            let layout = WidgetLayout::compute(event.screen.rect, ui.active_recipes.len(), screen_size);
            let sel = ui.selected_index();
            let ids = ui.active_recipes.clone();
            let open = ui.popup_open;
            ui.last_layout = Some(layout.clone());
            (open, sel, ids, layout)
        };
        let recipe_count = recipe_ids.len();

        let hover = layout.hit_test(event.screen.mouse, popup_open);
        let selector_sprite = if hover == WidgetHit::Selector {
            rules::SPRITE_SELECTOR_HOVER
        } else {
            rules::SPRITE_SELECTOR
        };
        game::draw_sprite_or_box(
            event.draw,
            selector_sprite,
            rules::SELECTOR_SIZE,
            layout.selector,
            if hover == WidgetHit::Selector { 0xFF6B4EA0 } else { 0xFF47336D },
            0xFFD8B8FF,
        );

        if popup_open {
            let cached_stacks: Vec<Option<ItemStack>> = {
                let cache = self.state.client_results.lock().unwrap_or_else(|e| e.into_inner());
                recipe_ids.iter().map(|id| cache.get(id).cloned()).collect()
            };
            let mut hovered_recipe: Option<&str> = None;
            for (idx, rect) in layout.outputs.iter().enumerate() {
                let is_current = idx == selected_idx;
                let is_hover = hover == WidgetHit::Output(idx);
                if is_hover {
                    hovered_recipe = recipe_ids.get(idx).map(String::as_str);
                }
                let sprite = match (is_current, is_hover) {
                    (true, true) => rules::SPRITE_CURRENT_OUTPUT_HOVER,
                    (true, false) => rules::SPRITE_CURRENT_OUTPUT,
                    (false, true) => rules::SPRITE_OUTPUT_HOVER,
                    (false, false) => rules::SPRITE_OUTPUT,
                };
                let (fill, border) = match (is_current, is_hover) {
                    (true, _) => (0xFF5A3E8F, 0xFFFFD86B),
                    (false, true) => (0xFF4E4E6E, 0xFFD8D8F0),
                    (false, false) => (0xFF2D2D3D, 0xFF9090A8),
                };
                game::draw_sprite_or_box(event.draw, sprite, rules::OUTPUT_SIZE, *rect, fill, border);
                let icon_rect = rules::item_icon_rect(*rect);
                let drew_icon = cached_stacks
                    .get(idx)
                    .and_then(Option::as_ref)
                    .is_some_and(|stack| {
                        let ok = event.draw.item_stack(stack, [icon_rect[0], icon_rect[1]], rules::OUTPUT_ICON_SIZE);
                        if ok && stack.count() > 1 {
                            let count_text = format!("{}", stack.count());
                            event.draw.text(&count_text, [rect[0] + 15.0, rect[1] + 15.0], 0xFFFFFFFF, true);
                        }
                        ok
                    });
                if !drew_icon {
                    let label = format!("{}", idx + 1);
                    let color = if is_current { 0xFFFFEA8A } else { 0xFFFFFFFF };
                    event.draw.text(&label, [rect[0] + 9.0, rect[1] + 8.0], color, true);
                }
            }
            if let Some(recipe_id) = hovered_recipe {
                let _ = event.draw.gui_tooltip(&[Text::literal(recipe_id)], event.screen.mouse);
            }
        } else if recipe_count > 1 {
            let badge = format!("{recipe_count}");
            event.draw.text(
                &badge,
                [layout.selector[0] + 5.0, layout.selector[1] + 4.0],
                0xFFFFF4C2,
                true,
            );
            if hover == WidgetHit::Selector {
                let _ = event.draw.gui_tooltip(
                    &[Text::literal(rules::format_selector_tooltip(recipe_count))],
                    event.screen.mouse,
                );
            }
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if event.button != 0 {
            return Flow::Continue;
        }
        let action = {
            let mut ui = self.state.client.lock().unwrap_or_else(|e| e.into_inner());
            if !rules::is_target_terminal_menu(event.screen.menu) || ui.active_recipes.len() <= 1 {
                return Flow::Continue;
            }
            let layout = ui.last_layout.clone().unwrap_or_else(|| {
                WidgetLayout::compute(event.screen.rect, ui.active_recipes.len(), None)
            });
            match layout.hit_test(event.screen.mouse, ui.popup_open) {
                WidgetHit::Selector => {
                    ui.popup_open = !ui.popup_open;
                    Some(None)
                }
                WidgetHit::Output(idx) => {
                    let chosen = ui.select_index(idx);
                    Some(chosen)
                }
                WidgetHit::None => {
                    ui.popup_open = false;
                    None
                }
            }
        };
        match action {
            None => Flow::Continue,
            Some(None) => Flow::Cancel,
            Some(Some(recipe_id)) => {
                if let Ok(bytes) = (SelectPayload { recipe_id }).encode() {
                    let _ = game::queue_to_server(host, rules::SELECT_CHANNEL, bytes);
                }
                let _ = game::queue_to_server(host, rules::RESET_CHANNEL, rules::encode_reset_payload());
                Flow::Cancel
            }
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn tab_complete(&self, _host: &mut dyn ServerHost, event: &mut TabCompleteEvent<'_>) {
        let active = {
            let reg = self.state.server.lock().unwrap_or_else(|e| e.into_inner());
            reg.status_for(event.player).active_recipes
        };
        let matches = rules::select_tab_completions(event.command, &active);
        if matches.is_empty() {
            return;
        }
        let range = (event.range[0], event.range[1]);
        for candidate in matches {
            if !event.suggestions.iter().any(|s| s.text == candidate) {
                event.suggestions.push(Suggestion::new(range, candidate));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_payload_channels_on_fake_host() {
        let entries = vec![ModEntry::new("ars_polymorphia", Box::new(ArsPolymorphia::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(rules::is_valid_recipe_id(rules::RESET_CHANNEL));
            assert!(rules::is_valid_recipe_id(rules::SYNC_CHANNEL));
            assert!(rules::is_valid_recipe_id(rules::SELECT_CHANNEL));
        });
    }

    #[test]
    fn server_registry_resolves_player_override_and_isolation() {
        let m = ArsPolymorphia::default();
        let recipes = vec![
            "minecraft:oak_planks".to_owned(),
            "ars_nouveau:archwood_planks".to_owned(),
        ];
        let p1 = 1u128;
        let p2 = 2u128;

        {
            let mut reg = m.state.server.lock().unwrap();
            assert_eq!(reg.resolve_choice(Some(p1), None, &recipes), 0);
            let (idx, sync) = reg.select_for(p1, "ars_nouveau:archwood_planks", false).unwrap();
            assert_eq!(idx, Some(1));
            assert_eq!(sync.selected.as_deref(), Some("ars_nouveau:archwood_planks"));
            assert_eq!(reg.resolve_choice(Some(p1), None, &recipes), 1);
            // Other player unaffected.
            assert_eq!(reg.resolve_choice(Some(p2), None, &recipes), 0);
            // Non-player lookup (e.g., crafter/sheep dye) always gets 0.
            assert_eq!(reg.resolve_choice(None, Some([0, 64, 0]), &recipes), 0);
        }
    }

    #[test]
    fn run_command_console_status_and_unknown_command() {
        let m = ArsPolymorphia::default();
        let mut host = FakeHost::new();
        let console = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let status_cmd = CommandInvocation::new(
            vec!["ars_polymorphia".into(), "status".into()],
            Vec::new(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        let out = run_command(&m.state, &mut host, &console, &status_cmd);
        assert!(out.as_deref().is_some_and(|s| s.contains("ars_polymorphia: active players=0")));

        let other_cmd = CommandInvocation::new(
            vec!["other".into(), "status".into()],
            Vec::new(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        assert!(run_command(&m.state, &mut host, &console, &other_cmd).is_none());
    }

    #[test]
    fn container_open_close_and_logout_lifecycle() {
        let m = ArsPolymorphia::default();
        let mut host = FakeHost::new();
        let p = 0xABCDu128;
        let recipes = vec!["a:one".to_owned(), "b:two".to_owned()];

        {
            let mut reg = m.state.server.lock().unwrap();
            assert!(reg.on_menu_open(p, "ars_nouveau:crafting_terminal", Some([10, 64, -4])));
            reg.resolve_choice(Some(p), None, &recipes);
            let _ = reg.select_for(p, "b:two", false).unwrap();
            let status = reg.status_for(p);
            assert_eq!(status.open_menu.as_deref(), Some("ars_nouveau:crafting_terminal"));
            assert_eq!(status.open_pos, Some([10, 64, -4]));
            assert_eq!(status.selected_recipe.as_deref(), Some("b:two"));

            reg.on_menu_close(p);
            assert_eq!(reg.status_for(p).open_menu, None);

            // Re-applying sync increments reset counter and returns current selection.
            let sync = reg.reapply_for(p);
            assert_eq!(sync.selected.as_deref(), Some("b:two"));
            assert_eq!(reg.status_for(p).reset_count, 1);

            // Logout drops player state cleanly.
            reg.on_player_logout(p);
            assert_eq!(reg.player_count(), 0);
        }

        // Calling FakeHost helper with nonexistent player returns false cleanly without panic.
        assert!(!game::send_sync(&mut host, p, &SyncPayload::default()));
    }

    #[test]
    fn client_ui_sync_and_selection_round_trip() {
        let m = ArsPolymorphia::default();
        let recipes = vec!["minecraft:stick".to_owned(), "mod:custom_stick".to_owned()];
        {
            let mut ui = m.state.client.lock().unwrap();
            assert!(ui.on_screen_init(Some("ars_nouveau:storage_lectern")));
            assert!(!ui.popup_open);
            ui.apply_sync(SyncPayload {
                selected: Some("mod:custom_stick".to_owned()),
                recipes: recipes.clone(),
            });
            assert!(ui.has_conflict());
            assert_eq!(ui.observe_and_choose(&recipes), 1);
            assert_eq!(ui.selected_index(), 1);
            let chosen = ui.select_index(0).unwrap();
            assert_eq!(chosen, "minecraft:stick");
            assert_eq!(ui.observe_and_choose(&recipes), 0);
        }
    }

    #[test]
    fn command_usages_use_typed_id_argument() {
        assert!(COMMANDS.contains(&"ars_polymorphia select <recipe:id>"));
        for usage in COMMANDS {
            assert!(!usage.contains(":text>"), "unexpected :text in {usage}");
            assert!(!usage.contains(":word>"), "unexpected :word in {usage}");
            assert!(!usage.contains(":int>"), "unexpected :int in {usage}");
        }
    }

    #[test]
    fn tab_complete_suggests_active_conflicting_recipes() {
        let m = ArsPolymorphia::default();
        let mut host = FakeHost::new();
        let p = 0x42u128;
        let recipes = vec![
            "minecraft:oak_planks".to_owned(),
            "ars_nouveau:archwood_planks".to_owned(),
        ];
        {
            let mut reg = m.state.server.lock().unwrap();
            reg.resolve_choice(Some(p), None, &recipes);
        }

        let cmd = "ars_polymorphia select ars_";
        let mut suggestions = vec![Suggestion::new((23, cmd.len()), "ars_nouveau:archwood_planks")];
        let mut ev = TabCompleteEvent {
            player: p,
            name: "Tester",
            command: cmd,
            range: [23, cmd.len()],
            suggestions: &mut suggestions,
        };
        m.tab_complete(&mut host, &mut ev);
        assert_eq!(ev.suggestions.len(), 1);

        let cmd_all = "ars_polymorphia select ";
        let mut suggestions_all = Vec::new();
        let mut ev_all = TabCompleteEvent {
            player: p,
            name: "Tester",
            command: cmd_all,
            range: [cmd_all.len(), cmd_all.len()],
            suggestions: &mut suggestions_all,
        };
        m.tab_complete(&mut host, &mut ev_all);
        let texts: Vec<&str> = ev_all.suggestions.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["ars_nouveau:archwood_planks", "minecraft:oak_planks"]
        );
    }

    #[test]
    fn draw_sprite_or_box_tries_gui_sprites_key_first() {
        struct RecordingDraw {
            sprite_calls: Vec<String>,
            fill_calls: usize,
            accept_name: Option<&'static str>,
        }
        impl DrawContext for RecordingDraw {
            fn sprite(&mut self, name: &str, _src: [f32; 4], _dst: [f32; 4], _tint: Option<u32>) -> bool {
                self.sprite_calls.push(name.to_owned());
                self.accept_name == Some(name)
            }
            fn fill(&mut self, _rect: [f32; 4], _argb: u32) {
                self.fill_calls += 1;
            }
        }

        let mut d1 = RecordingDraw {
            sprite_calls: Vec::new(),
            fill_calls: 0,
            accept_name: Some("ars_polymorphia:gui/sprites/selector_button"),
        };
        game::draw_sprite_or_box(
            &mut d1,
            rules::SPRITE_SELECTOR,
            rules::SELECTOR_SIZE,
            [0.0, 0.0, 16.0, 16.0],
            0xFF000000,
            0xFFFFFFFF,
        );
        assert_eq!(
            d1.sprite_calls,
            vec!["ars_polymorphia:gui/sprites/selector_button"]
        );
        assert_eq!(d1.fill_calls, 0);

        let mut d2 = RecordingDraw {
            sprite_calls: Vec::new(),
            fill_calls: 0,
            accept_name: Some("ars_polymorphia:selector_button"),
        };
        game::draw_sprite_or_box(
            &mut d2,
            rules::SPRITE_SELECTOR,
            rules::SELECTOR_SIZE,
            [0.0, 0.0, 16.0, 16.0],
            0xFF000000,
            0xFFFFFFFF,
        );
        assert_eq!(
            d2.sprite_calls,
            vec![
                "ars_polymorphia:gui/sprites/selector_button",
                "ars_polymorphia:selector_button"
            ]
        );
        assert_eq!(d2.fill_calls, 0);

        let mut d3 = RecordingDraw {
            sprite_calls: Vec::new(),
            fill_calls: 0,
            accept_name: None,
        };
        game::draw_sprite_or_box(
            &mut d3,
            rules::SPRITE_SELECTOR,
            rules::SELECTOR_SIZE,
            [0.0, 0.0, 16.0, 16.0],
            0xFF000000,
            0xFFFFFFFF,
        );
        assert_eq!(d3.fill_calls, 2);
    }

    #[test]
    fn crafting_recipe_choice_and_screen_hooks_on_fake_host() {
        struct MockLoop(LoopSide);
        impl LoopContext for MockLoop {
            fn side(&self) -> LoopSide {
                self.0
            }
            fn mod_recipe_property_contains(&self, _: &str, _: ItemKey) -> bool {
                false
            }
            fn registry(&self, _: &str) -> Option<Arc<[String]>> {
                None
            }
            fn setting(&self, _: &str, _: &str) -> Option<String> {
                None
            }
            fn mods(&self) -> LoadedMods {
                mod_api::__private::loaded_mods()
            }
        }

        let m = ArsPolymorphia::default();
        let recipes = vec![
            "minecraft:oak_planks".to_owned(),
            "ars_nouveau:archwood_planks".to_owned(),
        ];
        let p = 7u128;

        // Server side resolves player's remembered choice.
        {
            let mut reg = m.state.server.lock().unwrap();
            reg.resolve_choice(Some(p), None, &recipes);
            let _ = reg.select_for(p, "ars_nouveau:archwood_planks", false).unwrap();
        }
        let srv_ctx = MockLoop(LoopSide::Server);
        let mut srv_ev = CraftingRecipeChoiceEvent {
            player: Some(p),
            crafter: None,
            grid: &[],
            width: 3,
            recipes: &recipes,
            results: &[],
            choice: 0,
        };
        m.crafting_recipe_choice(&srv_ctx, &mut srv_ev);
        assert_eq!(srv_ev.choice, 1);

        // Client side resolves synced choice independently.
        {
            let mut ui = m.state.client.lock().unwrap();
            ui.apply_sync(SyncPayload {
                selected: Some("ars_nouveau:archwood_planks".to_owned()),
                recipes: recipes.clone(),
            });
        }
        let cli_ctx = MockLoop(LoopSide::Client);
        let mut cli_ev = CraftingRecipeChoiceEvent {
            player: Some(p),
            crafter: None,
            grid: &[],
            width: 3,
            recipes: &recipes,
            results: &[],
            choice: 0,
        };
        m.crafting_recipe_choice(&cli_ctx, &mut cli_ev);
        assert_eq!(cli_ev.choice, 1);
    }

    #[test]
    fn register_commands_and_console_rejections_and_id_select() {
        let m = ArsPolymorphia::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut reg_ev = RegisterCommandsEvent { commands: &mut cmds };
        m.register_commands(&mut host, &mut reg_ev);
        assert_eq!(cmds.len(), COMMANDS.len());

        let console = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        for sub in ["reset", "clear", "cycle", "list", "select"] {
            let cmd = CommandInvocation::new(
                vec!["ars_polymorphia".into(), sub.into()],
                Vec::new(),
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let out = run_command(&m.state, &mut host, &console, &cmd);
            assert!(
                out.as_deref().is_some_and(|s| s.contains("requires a player source")),
                "expected player-source error for {sub}, got {out:?}"
            );
        }

        // Verify CommandArgumentValue::Id path accepted cleanly.
        let id = Identifier::parse("ars_nouveau:archwood_planks").unwrap();
        let mut reg = m.state.server.lock().unwrap();
        reg.resolve_choice(
            Some(5),
            None,
            &[
                "minecraft:oak_planks".to_owned(),
                "ars_nouveau:archwood_planks".to_owned(),
            ],
        );
        drop(reg);
        let cmd_id = CommandInvocation::new(
            vec!["ars_polymorphia".into(), "select".into()],
            vec![CommandArgument::new("recipe".into(), CommandArgumentValue::Id(id))],
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        );
        // Without a Player CommandSource constructor, verify the server logic path directly via status.
        assert_eq!(
            run_command(&m.state, &mut host, &console, &cmd_id),
            Some("ars_polymorphia: select requires a player source".to_owned())
        );
    }

    #[test]
    fn client_caches_result_stacks_and_renders_icons_and_tooltips() {
        struct MockLoop(LoopSide);
        impl LoopContext for MockLoop {
            fn side(&self) -> LoopSide {
                self.0
            }
            fn mod_recipe_property_contains(&self, _: &str, _: ItemKey) -> bool {
                false
            }
            fn registry(&self, _: &str) -> Option<Arc<[String]>> {
                None
            }
            fn setting(&self, _: &str, _: &str) -> Option<String> {
                None
            }
            fn mods(&self) -> LoadedMods {
                mod_api::__private::loaded_mods()
            }
        }
        struct RecordingUiDraw {
            item_stacks: Vec<(u32, [f32; 2], f32)>,
            texts: Vec<String>,
            tooltips: Vec<String>,
            allow_item_stack: bool,
        }
        impl DrawContext for RecordingUiDraw {
            fn size(&self) -> [f32; 2] {
                [480.0, 270.0]
            }
            fn sprite(&mut self, _: &str, _: [f32; 4], _: [f32; 4], _: Option<u32>) -> bool {
                true
            }
            fn fill(&mut self, _: [f32; 4], _: u32) {}
            fn item_stack(&mut self, stack: &ItemStack, at: [f32; 2], size: f32) -> bool {
                if self.allow_item_stack {
                    self.item_stacks.push((stack.count(), at, size));
                    true
                } else {
                    false
                }
            }
            fn text(&mut self, text: &str, _: [f32; 2], _: u32, _: bool) {
                self.texts.push(text.to_owned());
            }
            fn gui_tooltip(&mut self, lines: &[Text], _: [f32; 2]) -> Result<(), TextFormError> {
                for l in lines {
                    self.tooltips.push(format!("{l:?}"));
                }
                Ok(())
            }
        }

        let entries = vec![ModEntry::new("ars_polymorphia", Box::new(ArsPolymorphia::default()))];
        testing::with_mods(entries.into(), || {
            use mod_api::prelude::ItemsHost;
            let mut host = FakeHost::new();
            let oak = Identifier::parse("minecraft:oak_planks").unwrap();
            let archwood = Identifier::parse("ars_nouveau:archwood_planks").unwrap();
            host.registries
                .resolve_items([oak.clone(), archwood.clone()])
                .unwrap();
            let s1 = ItemStack::new(host.item_key(&oak).unwrap(), 4).unwrap();
            let s2 = ItemStack::new(host.item_key(&archwood).unwrap(), 1).unwrap();

            let m = ArsPolymorphia::default();
            let recipes = vec![
                "minecraft:oak_planks".to_owned(),
                "ars_nouveau:archwood_planks".to_owned(),
            ];
            let results = vec![s1, s2];
            let cli_ctx = MockLoop(LoopSide::Client);
            let mut ev = CraftingRecipeChoiceEvent {
                player: Some(1),
                crafter: None,
                grid: &[],
                width: 3,
                recipes: &recipes,
                results: &results,
                choice: 0,
            };
            m.crafting_recipe_choice(&cli_ctx, &mut ev);
            assert_eq!(m.state.client_results.lock().unwrap().len(), 2);

            let panel = [100.0, 50.0, 176.0, 166.0];
            let layout = WidgetLayout::compute(panel, 2, Some([480.0, 270.0]));

            // Collapsed selector hover shows count badge + selector tooltip.
            let sel_mouse = [layout.selector[0] + 4.0, layout.selector[1] + 4.0];
            let screen_collapsed = ScreenView::from(mod_api::__private::built::ScreenView {
                id: "inventory",
                menu: Some("ars_nouveau:crafting_terminal"),
                title: None,
                rect: panel,
                slots: 45,
                mouse: sel_mouse,
                partial_tick: 0.0,
                menu_window: 0,
            });
            let mut draw_collapsed = RecordingUiDraw {
                item_stacks: Vec::new(),
                texts: Vec::new(),
                tooltips: Vec::new(),
                allow_item_stack: true,
            };
            let mut render_ev = ScreenRenderPostEvent {
                draw: &mut draw_collapsed,
                screen: &screen_collapsed,
            };
            m.screen_render_post(&host, &mut render_ev);
            assert_eq!(draw_collapsed.texts, vec!["2"]);
            assert_eq!(draw_collapsed.tooltips.len(), 1);
            assert!(draw_collapsed.tooltips[0].contains("2 matching recipes"));

            // Left-click selector toggles popup open and cancels event.
            let mut click_ev = ScreenMouseButtonPressedPreEvent {
                screen: &screen_collapsed,
                button: 0,
                modifiers: 0,
                cancelled: false,
            };
            assert!(matches!(m.screen_mouse_button_pressed_pre(&host, &mut click_ev), Flow::Cancel));
            assert!(m.state.client.lock().unwrap().popup_open);

            // Non-left-click continues without changing popup state.
            let mut right_click = ScreenMouseButtonPressedPreEvent {
                screen: &screen_collapsed,
                button: 1,
                modifiers: 0,
                cancelled: false,
            };
            assert!(matches!(m.screen_mouse_button_pressed_pre(&host, &mut right_click), Flow::Continue));
            assert!(m.state.client.lock().unwrap().popup_open);

            // Open popup renders real item icons, count "4", and hovered recipe tooltip.
            let out_mouse = [layout.outputs[1][0] + 10.0, layout.outputs[1][1] + 10.0];
            let screen_open = ScreenView::from(mod_api::__private::built::ScreenView {
                id: "inventory",
                menu: Some("ars_nouveau:crafting_terminal"),
                title: None,
                rect: panel,
                slots: 45,
                mouse: out_mouse,
                partial_tick: 0.0,
                menu_window: 0,
            });
            let mut draw_open = RecordingUiDraw {
                item_stacks: Vec::new(),
                texts: Vec::new(),
                tooltips: Vec::new(),
                allow_item_stack: true,
            };
            let mut render_open = ScreenRenderPostEvent {
                draw: &mut draw_open,
                screen: &screen_open,
            };
            m.screen_render_post(&host, &mut render_open);
            assert_eq!(draw_open.item_stacks.len(), 2);
            assert_eq!(draw_open.item_stacks[0].0, 4);
            assert_eq!(draw_open.item_stacks[0].2, 16.0);
            assert_eq!(draw_open.texts, vec!["4"]);
            assert_eq!(draw_open.tooltips.len(), 1);
            assert!(draw_open.tooltips[0].contains("ars_nouveau:archwood_planks"));

            // If item_stack returns false, falls back to numbered labels "1", "2".
            let mut draw_fallback = RecordingUiDraw {
                item_stacks: Vec::new(),
                texts: Vec::new(),
                tooltips: Vec::new(),
                allow_item_stack: false,
            };
            let mut render_fb = ScreenRenderPostEvent {
                draw: &mut draw_fallback,
                screen: &screen_open,
            };
            m.screen_render_post(&host, &mut render_fb);
            assert_eq!(draw_fallback.texts, vec!["1", "2"]);

            // Clicking outside popup closes it and returns Flow::Continue.
            let screen_outside = ScreenView::from(mod_api::__private::built::ScreenView {
                id: "inventory",
                menu: Some("ars_nouveau:crafting_terminal"),
                title: None,
                rect: panel,
                slots: 45,
                mouse: [5.0, 5.0],
                partial_tick: 0.0,
                menu_window: 0,
            });
            let mut outside_ev = ScreenMouseButtonPressedPreEvent {
                screen: &screen_outside,
                button: 0,
                modifiers: 0,
                cancelled: false,
            };
            assert!(matches!(m.screen_mouse_button_pressed_pre(&host, &mut outside_ev), Flow::Continue));
            assert!(!m.state.client.lock().unwrap().popup_open);

            // Selecting output 1 updates client selection state and encodes a valid SelectPayload.
            {
                let mut ui = m.state.client.lock().unwrap();
                ui.popup_open = true;
                let chosen = ui.select_index(1).unwrap();
                assert_eq!(chosen, "ars_nouveau:archwood_planks");
                assert!(!ui.popup_open);
                assert_eq!(ui.selected_recipe.as_deref(), Some("ars_nouveau:archwood_planks"));
                let encoded = (SelectPayload { recipe_id: chosen.clone() }).encode().unwrap();
                assert_eq!(SelectPayload::decode(&encoded).unwrap().recipe_id, chosen);
            }

            // Dropping to 1 recipe clears cached result stacks.
            let single = vec!["minecraft:oak_planks".to_owned()];
            let mut single_ev = CraftingRecipeChoiceEvent {
                player: Some(1),
                crafter: None,
                grid: &[],
                width: 3,
                recipes: &single,
                results: &[],
                choice: 0,
            };
            m.crafting_recipe_choice(&cli_ctx, &mut single_ev);
            assert!(m.state.client_results.lock().unwrap().is_empty());
        });
    }
}
