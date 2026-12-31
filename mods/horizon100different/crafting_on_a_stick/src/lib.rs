//! Horizon 26.4.1 native port of Crafting On A Stick (`crafting_on_a_stick`).
//!
//! Clean-room Rust implementation matching Crafting On A Stick 1.21.0.6:
//! - 9 portable workstation sticks (Crafting Table, Loom, Grindstone, Cartography Table,
//!   Stonecutter, Smithing Table, Anvil, Chipped Anvil, Damaged Anvil)
//! - Opens real vanilla workstation menus with no block via `PlayerRef::open_station`
//! - Persists crafting table 3x3 grid contents in `minecraft:container` on close (`store_items`)
//! - Tracks portable anvil sessions and applies exact wear priority & 12% break chance on use
//! - Quick-open keybind (`V`), clean-room radial/list wheel UI, and `sb_open` server payload
//! - `/coas status`, `/coas list`, `/coas open <station:id>` commands
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).

pub mod rules;

mod game;
mod wheel_ui;

use game::{
    clear_container_component, find_item_key, find_menu_key, has_container_component,
    inventory_slot_ids, play_player_sound, read_container_slots, write_container_slots,
};
use mod_api::*;
use rules::{
    AnvilDamageOutcome, DeterministicRng, StickDef, WheelType, CHANNEL_OPEN, KEY_OPEN_WHEEL,
    MOD_ID, SETTING_STORE_ITEMS, SETTING_WHEEL_TYPE, STICKS,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use wheel_ui::WheelUi;

/// Active portable workstation session opened by this mod.
#[derive(Clone, Copy, Debug)]
struct OpenSession {
    window: i32,
    menu_id: &'static str,
}

/// Shared state across hooks, item parts, and payload handlers.
pub struct State {
    sessions: Mutex<HashMap<u128, OpenSession>>,
    wheel: WheelUi,
    store_items: AtomicBool,
    wheel_choice: std::sync::atomic::AtomicU32,
    craft_counter: AtomicU64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            wheel: WheelUi::default(),
            store_items: AtomicBool::new(true),
            wheel_choice: std::sync::atomic::AtomicU32::new(0),
            craft_counter: AtomicU64::new(1),
        }
    }
}

impl State {
    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<u128, OpenSession>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn store_items(&self) -> bool {
        self.store_items.load(Ordering::Relaxed)
    }

    pub fn wheel_type(&self) -> WheelType {
        WheelType::from_choice_index(self.wheel_choice.load(Ordering::Relaxed))
    }

    fn next_anvil_roll(&self, player: u128) -> f32 {
        let count = self.craft_counter.fetch_add(1, Ordering::Relaxed);
        let seed = (player as u64)
            ^ ((player >> 64) as u64).rotate_left(17)
            ^ count.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        DeterministicRng::new(seed).next_f32()
    }

    fn record_session(&self, player: u128, window: i32, menu_id: &'static str) {
        self.lock_sessions().insert(player, OpenSession { window, menu_id });
    }

    fn take_session(&self, player: u128, window: i32) -> Option<OpenSession> {
        let mut sessions = self.lock_sessions();
        if sessions.get(&player).is_some_and(|s| s.window == window) {
            sessions.remove(&player)
        } else {
            None
        }
    }

    fn has_active_anvil_session(&self, player: u128) -> bool {
        self.lock_sessions()
            .get(&player)
            .is_some_and(|s| s.menu_id == "minecraft:anvil")
    }
}

/// Top-level Horizon mod handle.
#[derive(Default)]
pub struct CraftingOnAStick {
    s: Arc<State>,
}

/// `ItemPart` attached to all 9 portable workstation sticks.
struct StickItemPart(Arc<State>);

#[mod_api::horizon_part]
impl ItemPart for StickItemPart {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let item_id = match &host {
            HostSide::Server(h) => event.stack.item().id(&**h),
            HostSide::Client(h) => event.stack.item().id(&**h),
        };
        let def = rules::lookup_stick(&item_id)?;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(player_ref) = host.player(event.player) else {
            return Some(InteractionResult::Pass);
        };
        if open_station_from_hand(&self.0, host, player_ref, event.hand, def, event.stack) {
            Some(InteractionResult::SuccessServer)
        } else {
            Some(InteractionResult::Fail)
        }
    }
}

/// Play-to-server handler for `crafting_on_a_stick:sb_open`.
struct OpenPayloadHandler(Arc<State>);

impl IPayloadHandler for OpenPayloadHandler {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let failed = |e| PayloadHandleError::Failed(format!("{e:?}"));
        let player_ref = context.player().map_err(failed)?;
        let host = context.server_host().map_err(failed)?;
        let Some(requested) = rules::decode_open_payload(&bytes.0) else {
            return Ok(());
        };
        let _ = open_station_from_inventory(&self.0, host, player_ref, requested.item_id);
        Ok(())
    }
}

/// Open a workstation directly from a held stick, restoring and stripping `minecraft:container`
/// for portable crafting tables (matching upstream `ItemOnAStick.openContainer`).
fn open_station_from_hand(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    def: &'static StickDef,
    stack: &ItemStack,
) -> bool {
    let Some(menu_key) = find_menu_key(&*host, def.menu_id) else {
        return false;
    };
    let inputs = if def.stores_items {
        read_container_slots(&*host, stack)
    } else {
        Vec::new()
    };
    let keep: Vec<ItemKey> = def
        .keep_ids
        .iter()
        .filter_map(|id| find_item_key(&*host, id))
        .collect();
    if keep.is_empty() {
        return false;
    }

    match player.open_station(host, menu_key, inputs, keep) {
        Ok(Some(window)) => {
            if def.stores_items && has_container_component(stack) {
                let mut cleared = stack.clone();
                clear_container_component(&mut cleared);
                if let Some(living) = host.living(player.entity()) {
                    let _ = living.set_hand_item(host, hand, Some(cleared));
                }
            }
            state.record_session(player.uuid(), window, def.menu_id);
            true
        }
        _ => false,
    }
}

/// Search the player's inventory for a stick matching `requested_id` (collapsing anvil tiers)
/// and open its workstation, stripping `minecraft:container` from the matched slot while open.
fn open_station_from_inventory(
    state: &State,
    host: &mut dyn ServerHost,
    player: PlayerRef,
    requested_id: &str,
) -> bool {
    let Some(slots) = player.inventory_slots(&*host) else {
        return false;
    };
    let ids: Vec<String> = slots.iter().map(|(_, s)| s.item().id(&*host)).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let Some((pos, def)) = rules::find_matching_inventory_slot(&id_refs, requested_id) else {
        return false;
    };
    let (slot_idx, orig_stack) = slots[pos].clone();
    let Some(menu_key) = find_menu_key(&*host, def.menu_id) else {
        return false;
    };
    let inputs = if def.stores_items {
        read_container_slots(&*host, &orig_stack)
    } else {
        Vec::new()
    };
    let keep: Vec<ItemKey> = def
        .keep_ids
        .iter()
        .filter_map(|id| find_item_key(&*host, id))
        .collect();
    if keep.is_empty() {
        return false;
    }

    match player.open_station(host, menu_key, inputs, keep) {
        Ok(Some(window)) => {
            if def.stores_items && has_container_component(&orig_stack) {
                let mut cleared = orig_stack;
                clear_container_component(&mut cleared);
                let _ = player.set_inventory_slot(host, slot_idx, Some(cleared));
            }
            state.record_session(player.uuid(), window, def.menu_id);
            true
        }
        _ => false,
    }
}

/// Persist non-empty crafting grid inputs back into the first `crafting_on_a_stick:crafting_table`
/// stick without an existing `minecraft:container` component, emptying the saved slots in `inputs`.
fn save_crafting_inputs_on_close(
    host: &mut dyn ServerHost,
    player: u128,
    inputs: &mut [Option<ItemStack>],
) {
    let Some(player_ref) = host.player(player) else {
        return;
    };
    let Some(slots) = player_ref.inventory_slots(&*host) else {
        return;
    };
    let Some((slot_idx, mut target)) = slots.into_iter().find(|(_, stack)| {
        stack.item().id(&*host) == "crafting_on_a_stick:crafting_table"
            && !has_container_component(stack)
    }) else {
        return;
    };

    let mut to_store: Vec<Option<ItemStack>> = vec![None; rules::CRAFTING_GRID_SLOTS];
    let mut kept_indices: Vec<usize> = Vec::new();
    for (idx, maybe_stack) in inputs.iter().take(rules::CRAFTING_GRID_SLOTS).enumerate() {
        let Some(stack) = maybe_stack else {
            continue;
        };
        let id = stack.item().id(&*host);
        if rules::should_store_item_id(&id) {
            to_store[idx] = Some(stack.clone());
            kept_indices.push(idx);
        }
    }
    if kept_indices.is_empty() {
        return;
    }
    if write_container_slots(&*host, &mut target, &to_store)
        && player_ref
            .set_inventory_slot(host, slot_idx, Some(target))
            .is_ok()
    {
        for idx in kept_indices {
            inputs[idx] = None;
        }
    }
}

/// Apply anvil wear after a portable anvil craft finishes.
fn apply_portable_anvil_wear(state: &State, host: &mut dyn ServerHost, player: u128) {
    let Some(player_ref) = host.player(player) else {
        return;
    };
    let creative = player_ref.is_creative(&*host).unwrap_or(false);
    let Some(slots) = player_ref.inventory_slots(&*host) else {
        return;
    };
    let ids: Vec<String> = slots.iter().map(|(_, s)| s.item().id(&*host)).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let roll = state.next_anvil_roll(player);
    let outcome = rules::anvil_damage_plan(&id_refs, creative, roll);

    match outcome {
        AnvilDamageOutcome::Degraded { slot, new_item_id } => {
            if let (Some((inv_slot, orig)), Some(new_key)) =
                (slots.get(slot), find_item_key(&*host, new_item_id))
                && let Some(mut replacement) = ItemStack::new(new_key, 1)
            {
                // Preserve any custom name / component patch when degrading (transmuteCopy).
                if let Some(patch) = orig.components() {
                    let _ = replacement.set_components(patch.as_nbt().clone());
                }
                let _ = player_ref.set_inventory_slot(host, *inv_slot, Some(replacement));
            }
        }
        AnvilDamageOutcome::Broken { slot } => {
            if let Some((inv_slot, _)) = slots.get(slot) {
                let _ = player_ref.set_inventory_slot(host, *inv_slot, None);
            }
        }
        AnvilDamageOutcome::NoDamage | AnvilDamageOutcome::NoAnvilFound => {}
    }
    play_player_sound(host, player_ref, outcome.sound_id());
}

const COMMANDS: [&str; 3] = [
    "coas status",
    "coas list",
    "coas open <station:id>",
];

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Option<Text>> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"coas") {
        return None;
    }
    match words.as_slice() {
        ["coas", "status"] => {
            let owned_count = match source {
                CommandSource::Player { player, .. } => {
                    let slots = inventory_slot_ids(&*host, *player);
                    let refs: Vec<&str> = slots.iter().map(|(_, id)| id.as_str()).collect();
                    rules::dedup_wheel_entries(&refs).len()
                }
                _ => 0,
            };
            let msg = rules::format_status_summary(
                state.store_items(),
                owned_count,
                state.wheel_type(),
            );
            Some(Some(Text::literal(msg)))
        }
        ["coas", "list"] => {
            let owned_ids: Vec<String> = match source {
                CommandSource::Player { player, .. } => inventory_slot_ids(&*host, *player)
                    .into_iter()
                    .map(|(_, id)| id)
                    .collect(),
                _ => Vec::new(),
            };
            let mut lines = Vec::with_capacity(STICKS.len() + 1);
            lines.push("Crafting On A Stick stations:".to_string());
            for def in STICKS {
                let mark = if owned_ids.iter().any(|id| id == def.item_id) {
                    "[owned]"
                } else {
                    "[ - ]"
                };
                lines.push(format!("  {mark} {} ({})", def.item_id, def.menu_id));
            }
            Some(Some(Text::literal(lines.join("\n"))))
        }
        ["coas", "open"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(Some(Text::literal(
                    "Only a player can open a workstation on a stick.",
                )));
            };
            let arg = match command.argument("station") {
                Some(CommandArgumentValue::Id(id)) => format!("{id}"),
                Some(CommandArgumentValue::String(s)) => s.clone(),
                _ => {
                    return Some(Some(Text::literal(
                        "Usage: /coas open <station:id>",
                    )));
                }
            };
            let Some(def) = rules::resolve_station_arg(&arg) else {
                return Some(Some(Text::literal(format!(
                    "Unknown station '{arg}'."
                ))));
            };
            if open_station_from_inventory(state, host, *player, def.item_id) {
                Some(Some(Text::literal(format!("Opened {}.", def.label))))
            } else {
                Some(Some(Text::literal(format!(
                    "You do not have {} in your inventory.",
                    def.label
                ))))
            }
        }
        _ => None,
    }
}

fn channel_id() -> PayloadId {
    PayloadId(CHANNEL_OPEN.into())
}

#[mod_api::horizon_mod]
impl Hooks for CraftingOnAStick {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        // Quick-open key mapping (default V, matching upstream COASKeyMappings).
        let mut mapping = KeyRegistration::new(KEY_OPEN_WHEEL, "key.keyboard.v");
        mapping.label = "crafting_on_a_stick.key.open_curios".into();
        mapping.category = "key.categories.inventory".into();
        r.register_key_mapping(mapping);

        // Settings matching upstream COASConfig (common + client).
        let _ = r.register_setting(SettingSpec::toggle(
            SETTING_STORE_ITEMS,
            "crafting_on_a_stick.config.store_items",
            true,
        ));
        let _ = r.register_setting(SettingSpec::choice(
            SETTING_WHEEL_TYPE,
            "crafting_on_a_stick.config.wheel_type",
            WheelType::OPTIONS,
            0,
        ));

        // Server-bound open request payload for the quick-open wheel / hotkey.
        r.payload_handlers().registrar("1").play_to_server(
            channel_id(),
            Arc::new(OpenPayloadHandler(self.s.clone())),
        );

        // Attach right-click handler to all 9 stick items.
        for def in STICKS {
            let key = r.item_key(def.item_id);
            r.item_part(key, StickItemPart(self.s.clone()));
        }
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        if event.mod_id != MOD_ID {
            return;
        }
        match event.key {
            SETTING_STORE_ITEMS => {
                if let Some(val) = host.setting_bool(SETTING_STORE_ITEMS) {
                    self.s.store_items.store(val, Ordering::Relaxed);
                }
            }
            SETTING_WHEEL_TYPE => {
                if let Some(idx) = host.setting_choice(SETTING_WHEEL_TYPE) {
                    self.s.wheel_choice.store(idx, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }

    fn station_closing(&self, host: &mut dyn ServerHost, event: &mut StationClosingEvent<'_>) {
        let Some(session) = self.s.take_session(event.player, event.window) else {
            return;
        };
        if session.menu_id == "minecraft:crafting" && self.s.store_items() {
            save_crafting_inputs_on_close(host, event.player, event.inputs);
        }
    }

    fn anvil_craft_post(&self, host: &mut dyn ServerHost, event: &mut AnvilCraftPostEvent<'_>) {
        if self.s.has_active_anvil_session(event.player) {
            apply_portable_anvil_wear(&self.s, host, event.player);
        }
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.s.lock_sessions().remove(&event.player);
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
        match run_command(&self.s, host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                if let Some(text) = line {
                    let _ = host.commands().feedback(text);
                }
                Flow::Cancel
            }
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        if !host.consume_click(MOD_ID, KEY_OPEN_WHEEL) {
            return;
        }
        if host.current_screen().is_some() || self.s.wheel.is_open() {
            return;
        }
        let Some(player) = host.local_player() else {
            return;
        };
        let slots = inventory_slot_ids(&*host, player);
        let refs: Vec<&str> = slots.iter().map(|(_, id)| id.as_str()).collect();
        let entries = rules::dedup_wheel_entries(&refs);
        match entries.as_slice() {
            [] => {}
            [single] => {
                self.s.wheel.queue_open(single.item_id);
            }
            _ => {
                let wheel_type = host
                    .setting_choice(SETTING_WHEEL_TYPE)
                    .map(WheelType::from_choice_index)
                    .unwrap_or_else(|| self.s.wheel_type());
                if host.mod_screen_open(wheel_ui::SCREEN_ID) {
                    self.s.wheel.open(entries, wheel_type);
                }
            }
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if self.s.wheel.take_pending_close() {
            host.mod_screen_close(wheel_ui::SCREEN_ID);
        }
        if let Some(item_id) = self.s.wheel.take_pending_open()
            && let Some(bytes) = rules::encode_open_payload(item_id)
        {
            let _ = host.send_payload_to_server(&channel_id(), PayloadBytes(bytes));
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        self.s.wheel.draw(host, &mut *event.draw, event.screen);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        self.s.wheel.press(event.screen, event.button)
    }

    fn screen_key_pressed_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        self.s.wheel.key(event.screen, event.key)
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        self.s.wheel.screen_closed(event.screen);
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
            MOD_ID,
            Box::new(CraftingOnAStick::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert_eq!(STICKS.len(), 9);
            assert!(rules::is_valid_id(MOD_ID));
        });
    }

    #[test]
    fn session_tracking_matches_window_and_anvil_state() {
        let state = State::default();
        let player = 42u128;

        assert!(!state.has_active_anvil_session(player));
        state.record_session(player, 7, "minecraft:anvil");
        assert!(state.has_active_anvil_session(player));

        // Wrong window id does not clear session.
        assert!(state.take_session(player, 99).is_none());
        assert!(state.has_active_anvil_session(player));

        // Matching window clears session.
        let taken = state.take_session(player, 7).expect("session should be removed");
        assert_eq!(taken.menu_id, "minecraft:anvil");
        assert!(!state.has_active_anvil_session(player));
    }

    #[test]
    fn crafting_session_is_not_treated_as_anvil() {
        let state = State::default();
        let player = 7u128;
        state.record_session(player, 1, "minecraft:crafting");
        assert!(!state.has_active_anvil_session(player));
    }

    #[test]
    fn store_items_defaults_true_and_wheel_defaults_round() {
        let state = State::default();
        assert!(state.store_items());
        assert_eq!(state.wheel_type(), WheelType::Round);
    }

    #[test]
    fn register_commands_declares_three_coas_commands() {
        let mod_inst = CraftingOnAStick::default();
        let entries = vec![ModEntry::new(MOD_ID, Box::new(mod_inst))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mut cmds = Vec::new();
            let mut event = RegisterCommandsEvent {
                commands: &mut cmds,
            };
            CraftingOnAStick::default().register_commands(&mut host, &mut event);
            assert_eq!(cmds.len(), 3);
        });
    }

    #[test]
    fn payload_round_trip_covers_all_nine_sticks() {
        for def in STICKS {
            let bytes = rules::encode_open_payload(def.item_id).expect("encode should succeed");
            let decoded = rules::decode_open_payload(&bytes).expect("decode should succeed");
            assert_eq!(decoded.item_id, def.item_id);
        }
    }

    #[test]
    fn deterministic_rng_produces_unit_interval_rolls() {
        let state = State::default();
        for _ in 0..200 {
            let r = state.next_anvil_roll(12345);
            assert!((0.0..1.0).contains(&r), "roll out of range: {r}");
        }
    }

    #[test]
    fn container_component_read_write_round_trips_on_fake_host() {
        let entries = vec![ModEntry::new(
            MOD_ID,
            Box::new(CraftingOnAStick::default()),
        )];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let Some(stick_key) = host.item_key(&Identifier::parse("minecraft:stick").unwrap())
            else {
                return; // FakeHost without vanilla registry loaded
            };
            let mut carrier = ItemStack::new(stick_key, 1).unwrap();
            let item_a = ItemStack::new(stick_key, 3).unwrap();
            let mut slots = vec![None; rules::CRAFTING_GRID_SLOTS];
            slots[4] = Some(item_a);

            assert!(write_container_slots(&host, &mut carrier, &slots));
            assert!(has_container_component(&carrier));
            let decoded = read_container_slots(&host, &carrier);
            assert!(decoded[4].is_some());
            assert_eq!(decoded[4].as_ref().unwrap().count(), 3);
            assert!(decoded[0].is_none());

            clear_container_component(&mut carrier);
            assert!(!has_container_component(&carrier));
        });
    }

    #[test]
    fn wheel_ui_requests_close_and_records_last_selection() {
        let ui = WheelUi::default();
        let entries = vec![&STICKS[0], &STICKS[1], &STICKS[4], &STICKS[6]];
        ui.open(entries, WheelType::Round);
        assert!(ui.is_open());

        // Click top wedge (index 0 = crafting_table) at center (100, 100), radius 54 -> (100, 46).
        let rect = [0.0, 0.0, 200.0, 200.0];
        assert!(matches!(ui.press_in("mod", rect, [100.0, 46.0], 0), Flow::Cancel));
        assert!(!ui.is_open());
        assert!(ui.take_pending_close());
        assert!(!ui.take_pending_close());
        assert_eq!(ui.take_pending_open(), Some("crafting_on_a_stick:crafting_table"));
        assert_eq!(ui.last_selected(), Some("crafting_on_a_stick:crafting_table"));

        // Escape also schedules screen close without queuing open.
        ui.open(vec![&STICKS[0], &STICKS[1]], WheelType::List);
        assert!(matches!(ui.key_in("mod", "key.keyboard.escape"), Flow::Cancel));
        assert!(!ui.is_open());
        assert!(ui.take_pending_close());
        assert_eq!(ui.take_pending_open(), None);

        // Non-left mouse button cancels and closes without queuing open.
        ui.open(vec![&STICKS[0], &STICKS[1]], WheelType::List);
        assert!(matches!(ui.press_in("mod", rect, [100.0, 46.0], 1), Flow::Cancel));
        assert!(!ui.is_open());
        assert!(ui.take_pending_close());
        assert_eq!(ui.take_pending_open(), None);

        // Events for other screens are ignored.
        ui.open(vec![&STICKS[0], &STICKS[1]], WheelType::List);
        assert!(matches!(ui.press_in("inventory", rect, [100.0, 46.0], 0), Flow::Continue));
        assert!(matches!(ui.key_in("inventory", "key.keyboard.escape"), Flow::Continue));
        assert!(ui.is_open());
    }

    #[test]
    fn player_logged_out_clears_active_session() {
        let mod_inst = CraftingOnAStick::default();
        let player = 99u128;
        mod_inst.s.record_session(player, 3, "minecraft:anvil");
        assert!(mod_inst.s.has_active_anvil_session(player));

        let mut host = FakeHost::new();
        let mut event = PlayerLoggedOutEvent {
            player,
            name: "Tester",
        };
        mod_inst.player_logged_out(&mut host, &mut event);
        assert!(!mod_inst.s.has_active_anvil_session(player));
    }

    #[test]
    fn run_command_handles_status_list_and_non_player_open() {
        let state = State::default();
        let mut host = FakeHost::new();
        let source = CommandSource::Console {
            permission: PermissionLevel::Gamemasters,
        };
        let dim = DimensionKey::OVERWORLD;

        let status = CommandInvocation::new(
            vec!["coas".into(), "status".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let out = run_command(&state, &mut host, &source, &status)
            .expect("handled")
            .expect("message");
        assert!(out.plain().contains("9 items registered"));

        let list = CommandInvocation::new(
            vec!["coas".into(), "list".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let out = run_command(&state, &mut host, &source, &list)
            .expect("handled")
            .expect("message");
        assert!(out.plain().contains("crafting_on_a_stick:crafting_table (minecraft:crafting)"));
        assert!(out.plain().contains("crafting_on_a_stick:damaged_anvil (minecraft:anvil)"));

        let open = CommandInvocation::new(
            vec!["coas".into(), "open".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let out = run_command(&state, &mut host, &source, &open)
            .expect("handled")
            .expect("message");
        assert!(out.plain().contains("Only a player"));

        let other = CommandInvocation::new(vec!["other".into()], vec![], dim, [0.0, 64.0, 0.0]);
        assert!(run_command(&state, &mut host, &source, &other).is_none());
    }

    #[test]
    fn setting_changed_ignores_foreign_mod_and_unknown_key() {
        let mod_inst = CraftingOnAStick::default();
        let mut host = FakeHost::new();

        let mut foreign = SettingChangedEvent {
            mod_id: "other_mod",
            key: SETTING_STORE_ITEMS,
        };
        mod_inst.setting_changed(&mut host, &mut foreign);
        assert!(mod_inst.s.store_items());
        assert_eq!(mod_inst.s.wheel_type(), WheelType::Round);

        let mut unknown = SettingChangedEvent {
            mod_id: MOD_ID,
            key: "nonexistent_setting",
        };
        mod_inst.setting_changed(&mut host, &mut unknown);
        assert!(mod_inst.s.store_items());
        assert_eq!(mod_inst.s.wheel_type(), WheelType::Round);
    }

    #[test]
    fn wheel_ui_handles_nine_entries_hub_and_list_clicks() {
        let ui = WheelUi::default();
        let all: Vec<&'static StickDef> = STICKS.iter().collect();
        let rect = [0.0, 0.0, 300.0, 300.0];
        let center = [150.0, 150.0];

        // Clicking inside the center hub closes without queuing an open.
        ui.open(all.clone(), WheelType::Round);
        assert!(matches!(ui.press_in("mod", rect, center, 0), Flow::Cancel));
        assert!(!ui.is_open());
        assert!(ui.take_pending_close());
        assert_eq!(ui.take_pending_open(), None);

        // Clicking outside the outer radius closes without queuing an open.
        ui.open(all.clone(), WheelType::Round);
        assert!(matches!(ui.press_in("mod", rect, [5.0, 5.0], 0), Flow::Cancel));
        assert!(!ui.is_open());
        assert!(ui.take_pending_close());
        assert_eq!(ui.take_pending_open(), None);

        // Clicking each of the 9 round wheel icon centers selects the matching stick.
        let positions = rules::round_wheel_positions(all.len(), center, 54.0);
        for (def, pos) in all.iter().zip(positions.iter()) {
            ui.open(all.clone(), WheelType::Round);
            assert!(matches!(ui.press_in("mod", rect, *pos, 0), Flow::Cancel));
            assert_eq!(ui.take_pending_open(), Some(def.item_id));
            assert_eq!(ui.last_selected(), Some(def.item_id));
            assert!(ui.take_pending_close());
        }

        // Clicking row 2 (index 2 = grindstone) in list layout selects it.
        let list_rects = rules::list_wheel_rects(4, center, 168.0, 22.0, 4.0);
        let row2 = [
            list_rects[2][0] + list_rects[2][2] / 2.0,
            list_rects[2][1] + list_rects[2][3] / 2.0,
        ];
        ui.open(vec![&STICKS[0], &STICKS[1], &STICKS[2], &STICKS[3]], WheelType::List);
        assert!(matches!(ui.press_in("mod", rect, row2, 0), Flow::Cancel));
        assert_eq!(ui.take_pending_open(), Some(STICKS[2].item_id));
        assert!(ui.take_pending_close());

        // V key also closes the wheel cleanly.
        ui.open(vec![&STICKS[0], &STICKS[1]], WheelType::Round);
        assert!(matches!(ui.key_in("mod", "key.keyboard.v"), Flow::Cancel));
        assert!(!ui.is_open());
        assert!(ui.take_pending_close());
        assert_eq!(ui.take_pending_open(), None);
    }

    #[test]
    fn state_tracks_multiple_players_independently() {
        let state = State::default();
        let p1 = 1u128;
        let p2 = 2u128;

        state.record_session(p1, 10, "minecraft:anvil");
        state.record_session(p2, 20, "minecraft:crafting");
        assert!(state.has_active_anvil_session(p1));
        assert!(!state.has_active_anvil_session(p2));

        assert!(state.take_session(p1, 20).is_none());
        assert!(state.take_session(p1, 10).is_some());
        assert!(!state.has_active_anvil_session(p1));
        assert_eq!(state.take_session(p2, 20).map(|s| s.menu_id), Some("minecraft:crafting"));
    }

    #[test]
    fn open_payload_rejects_malformed_inputs() {
        assert!(rules::decode_open_payload(&[1, 0]).is_none());
        assert!(rules::decode_open_payload(&[1, 2, 0xFF, 0xFE]).is_none());
        assert!(rules::decode_open_payload(&[1, 129, b'a']).is_none());
        let mut extra = rules::encode_open_payload("crafting_on_a_stick:loom").unwrap();
        extra.push(0);
        assert!(rules::decode_open_payload(&extra).is_none());
    }

    #[test]
    fn anvil_damage_plan_uses_state_rng_and_respects_creative() {
        let state = State::default();
        let inv = ["crafting_on_a_stick:anvil", "crafting_on_a_stick:chipped_anvil"];
        let mut damaged = 0usize;
        for _ in 0..2000 {
            let roll = state.next_anvil_roll(777);
            match rules::anvil_damage_plan(&inv, false, roll) {
                AnvilDamageOutcome::Degraded { slot, new_item_id } => {
                    assert_eq!(slot, 1);
                    assert_eq!(new_item_id, "crafting_on_a_stick:damaged_anvil");
                    damaged += 1;
                }
                AnvilDamageOutcome::NoDamage => {}
                other => panic!("unexpected outcome: {other:?}"),
            }
            assert_eq!(
                rules::anvil_damage_plan(&inv, true, roll),
                AnvilDamageOutcome::NoDamage
            );
        }
        assert!(damaged > 160 && damaged < 320, "unexpected damage count: {damaged}");
    }
}
