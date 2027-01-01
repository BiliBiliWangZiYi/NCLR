//! Horizon port of Refined Storage - Curios Integration (`refinedstorage_curios_integration`).
//!
//! Pure domain rules, stream codec, slot container state machine, and deterministic place-key
//! mapping live in [`rules`] (zero Horizon types). Host integration lives in `game.rs` and here:
//! - Registers Horizon `PlaceProvider` `"refinedstorage_curios_integration:curios"` exposing the
//!   2 per-player Refined Storage Curios slots as `ItemPlace::Mod`.
//! - Stores slot stacks in persistent player attachment `refinedstorage_curios_integration:slots`
//!   (`copy_on_death: true`).
//! - Emits Horizon's `mod_slot_will_change` / `mod_slot_changed` events around every mutation.
//! - Registers `/rscurios` commands (`status`, `equip`, `unequip`, `find`, `clear`).

pub mod rules;
mod game;

use mod_api::*;
use std::sync::{Arc, Mutex};

/// Shared mod state across hooks and the registered `PlaceProvider`.
#[derive(Default)]
pub struct State {
    place_keys: Mutex<rules::PlaceKeyTable>,
}

impl State {
    /// Allocates or retrieves the stable `u64` `ItemPlace::Mod` key for `(player_uuid, slot_index)`.
    pub fn place_key_for(
        &self,
        player_uuid: u128,
        slot_index: usize,
    ) -> Result<u64, rules::SlotMutationError> {
        game::lock(&self.place_keys).key_for(player_uuid, slot_index)
    }

    /// Resolves a `PlaceProvider` key back to `(player_uuid, slot_index)`.
    pub fn resolve_place_key(&self, key: u64) -> Option<(u128, usize)> {
        game::lock(&self.place_keys).resolve(key)
    }

    /// Ensures both slot indices (`0..2`) have keys allocated for `player_uuid`.
    pub fn ensure_player_keys(&self, player_uuid: u128) {
        let mut table = game::lock(&self.place_keys);
        for index in 0..rules::SLOT_SIZE {
            let _ = table.key_for(player_uuid, index);
        }
    }
}

/// Horizon `PlaceProvider` backing `ItemPlace::Mod { provider: "refinedstorage_curios_integration:curios", key }`.
struct RsCuriosPlaceProvider {
    state: Arc<State>,
}

impl PlaceProvider for RsCuriosPlaceProvider {
    fn stack(&self, host: &mut dyn ServerHost, key: u64) -> Option<ItemStack> {
        let (player_uuid, slot_index) = self.state.resolve_place_key(key)?;
        game::read_slot_stack(host, player_uuid, slot_index)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        key: u64,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 {
            return 0;
        }
        let Some((player_uuid, slot_index)) = self.state.resolve_place_key(key) else {
            return 0;
        };
        if !game::is_resource_eligible(host, resource) {
            return 0;
        }
        let current = game::read_slot_stack(host, player_uuid, slot_index);
        let (new_stack, inserted) = match current {
            None => {
                let take = amount.min(1);
                match resource.to_stack(take) {
                    Some(s) => (s, take),
                    None => return 0,
                }
            }
            Some(held) => {
                // Curios Refined Storage grid slots hold a single grid item (max stack 1).
                if !resource.matches(&held) || held.count() >= 1 {
                    return 0;
                }
                let take = amount.min(1);
                match resource.to_stack(held.count() + take) {
                    Some(s) => (s, take),
                    None => return 0,
                }
            }
        };
        match game::replace_slot(host, player_uuid, slot_index, Some(new_stack), "equip") {
            Ok(_) => inserted,
            Err(_) => 0,
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        key: u64,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 {
            return 0;
        }
        let Some((player_uuid, slot_index)) = self.state.resolve_place_key(key) else {
            return 0;
        };
        let Some(held) = game::read_slot_stack(host, player_uuid, slot_index) else {
            return 0;
        };
        if !resource.matches(&held) {
            return 0;
        }
        let take = amount.min(held.count());
        let remaining = held.count() - take;
        let next = if remaining == 0 {
            None
        } else {
            let Some(stack) = resource.to_stack(remaining) else {
                return 0;
            };
            Some(stack)
        };
        match game::replace_slot(host, player_uuid, slot_index, next, "unequip") {
            Ok(_) => take,
            Err(_) => 0,
        }
    }
}

/// Commands registered by this port.
const COMMANDS: [&str; 5] = [
    "rscurios status",
    "rscurios equip <slot:integer(0,1)>",
    "rscurios unequip <slot:integer(0,1)>",
    "rscurios find",
    "rscurios clear",
];

#[derive(Default)]
pub struct RefinedstorageCuriosIntegration {
    state: Arc<State>,
}

impl RefinedstorageCuriosIntegration {
    /// Returns the shared state handle (used in tests and inter-mod wiring).
    pub fn state(&self) -> Arc<State> {
        self.state.clone()
    }
}

#[mod_api::horizon_mod]
impl Hooks for RefinedstorageCuriosIntegration {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        r.place_provider(
            rules::FACTORY_ID,
            Arc::new(RsCuriosPlaceProvider {
                state: self.state.clone(),
            }),
        );
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.push((
            rules::ITEM_TAG_PACK_KEY.to_owned(),
            rules::item_tag_json().into_bytes(),
        ));
    }

    fn player_logged_in(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        self.state.ensure_player_keys(event.player);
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
        match run_command(&self.state, host, event.source, event.command) {
            None => Flow::Continue,
            Some(lines) => {
                for line in lines {
                    let _ = host.commands().feedback(Text::literal(line));
                }
                Flow::Cancel
            }
        }
    }
}

fn run_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    command: &CommandInvocation,
) -> Option<Vec<String>> {
    let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
    if words.first() != Some(&"rscurios") {
        return None;
    }

    match words.as_slice() {
        ["rscurios", "status"] => {
            let mut lines = vec![rules::format_status_header()];
            if let CommandSource::Player { player, .. } = source {
                let uuid = player.uuid();
                state.ensure_player_keys(uuid);
                let slots = game::read_all_slots(host, uuid);
                for (idx, stack) in slots.iter().enumerate() {
                    let entry = stack
                        .as_ref()
                        .map(|s| (game::item_id(host, s.item()), s.count()));
                    lines.push(rules::format_slot_line(
                        idx,
                        entry.as_ref().map(|(id, c)| (id.as_str(), *c)),
                    ));
                }
            } else {
                lines.push(format!(
                    "  eligible_items={} entities={}",
                    rules::ELIGIBLE_ITEMS.len(),
                    rules::ELIGIBLE_ENTITIES.join(",")
                ));
            }
            Some(lines)
        }
        ["rscurios", "equip"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(vec!["rscurios equip requires a player".to_owned()]);
            };
            let Some(CommandArgumentValue::Integer(slot_i32)) = command.argument("slot") else {
                return Some(vec!["missing slot index (0 or 1)".to_owned()]);
            };
            if !rules::is_valid_slot_index(*slot_i32) {
                return Some(vec![format!("invalid slot index {slot_i32}; expected 0 or 1")]);
            }
            let slot_idx = *slot_i32 as usize;
            let uuid = player.uuid();
            state.ensure_player_keys(uuid);
            let Some(living) = host.living(player.entity()) else {
                return Some(vec!["player living handle unavailable".to_owned()]);
            };
            let Some(held) = living.hand_item(host, Hand::Main) else {
                return Some(vec!["hold an eligible Refined Storage grid item in your main hand".to_owned()]);
            };
            let held_id = game::item_id(host, held.item());
            let split = held.split(1);
            let Some(single) = split.taken else {
                return Some(vec!["hold an eligible Refined Storage grid item in your main hand".to_owned()]);
            };
            match game::equip_slot(host, uuid, slot_idx, single, "equip") {
                Ok(()) => {
                    let _ = living.set_hand_item(host, Hand::Main, split.remainder);
                    Some(vec![format!("equipped {held_id} in slot[{slot_idx}]")])
                }
                Err(rules::SlotMutationError::ItemNotEligible(id)) => Some(vec![format!(
                    "{id} is not eligible for {} (expected tag {})",
                    rules::SLOT_IDENTIFIER,
                    rules::ITEM_TAG
                )]),
                Err(rules::SlotMutationError::SlotOccupied(i)) => {
                    Some(vec![format!("slot[{i}] is already occupied")])
                }
                Err(rules::SlotMutationError::InvalidStackCount(c)) => {
                    Some(vec![format!("expected single item to equip, got count {c}")])
                }
                Err(rules::SlotMutationError::Cancelled) => {
                    Some(vec![format!("equip into slot[{slot_idx}] was cancelled")])
                }
                Err(rules::SlotMutationError::PersistenceFailed(msg)) => {
                    Some(vec![format!("equip failed to persist: {msg}")])
                }
                Err(err) => Some(vec![format!("equip failed: {err:?}")]),
            }
        }
        ["rscurios", "unequip"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(vec!["rscurios unequip requires a player".to_owned()]);
            };
            let Some(CommandArgumentValue::Integer(slot_i32)) = command.argument("slot") else {
                return Some(vec!["missing slot index (0 or 1)".to_owned()]);
            };
            if !rules::is_valid_slot_index(*slot_i32) {
                return Some(vec![format!("invalid slot index {slot_i32}; expected 0 or 1")]);
            }
            let slot_idx = *slot_i32 as usize;
            let uuid = player.uuid();
            match game::unequip_slot(host, uuid, slot_idx, "unequip") {
                Ok(stack) => {
                    let id = game::item_id(host, stack.item());
                    if let Some(leftover) = game::give(host, uuid, stack) {
                        // Restore stack so items are never lost if inventory is full.
                        let _ = game::replace_slot(host, uuid, slot_idx, Some(leftover), "unequip");
                        Some(vec![format!("inventory full; {id} kept in slot[{slot_idx}]")])
                    } else {
                        Some(vec![format!("unequipped {id} from slot[{slot_idx}]")])
                    }
                }
                Err(rules::SlotMutationError::SlotEmpty(i)) => {
                    Some(vec![format!("slot[{i}] is empty")])
                }
                Err(rules::SlotMutationError::Cancelled) => {
                    Some(vec![format!("unequip from slot[{slot_idx}] was cancelled")])
                }
                Err(rules::SlotMutationError::PersistenceFailed(msg)) => {
                    Some(vec![format!("unequip failed to persist: {msg}")])
                }
                Err(err) => Some(vec![format!("unequip failed: {err:?}")]),
            }
        }
        ["rscurios", "find"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(vec!["rscurios find requires a player".to_owned()]);
            };
            let refs = game::find_eligible_player_references(host, player.uuid());
            Some(vec![rules::format_reference_list(&refs)])
        }
        ["rscurios", "clear"] => {
            let CommandSource::Player { player, .. } = source else {
                return Some(vec!["rscurios clear requires a player".to_owned()]);
            };
            let uuid = player.uuid();
            let mut cleared = 0usize;
            let mut kept = 0usize;
            for idx in 0..rules::SLOT_SIZE {
                if let Ok(stack) = game::unequip_slot(host, uuid, idx, "unequip") {
                    if let Some(leftover) = game::give(host, uuid, stack) {
                        let _ = game::replace_slot(host, uuid, idx, Some(leftover), "unequip");
                        kept += 1;
                    } else {
                        cleared += 1;
                    }
                }
            }
            Some(vec![format!(
                "cleared {cleared} slot(s), kept {kept} slot(s)"
            )])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ModStateHost;
    use mod_api::testing::{self, FakeHost};

    fn console_source() -> CommandSource {
        CommandSource::Console {
            permission: PermissionLevel::Owners,
        }
    }

    fn cmd(words: &[&str]) -> CommandInvocation {
        CommandInvocation::new(
            words.iter().map(|s| (*s).to_owned()).collect(),
            Vec::new(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let entries_fixture = vec![ModEntry::new(
                rules::MOD_ID,
                Box::new(RefinedstorageCuriosIntegration::default()),
            )];
            mod_api::__private::part_tests::install_parts_fixture(&entries_fixture).unwrap();
            let host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(
                host.capability_providers()
                    .place_provider(rules::FACTORY_ID)
                    .is_some(),
                "PlaceProvider {} must be registered",
                rules::FACTORY_ID
            );
        });
    }

    #[test]
    fn player_login_allocates_both_slot_keys() {
        let mod_inst = RefinedstorageCuriosIntegration::default();
        let state = mod_inst.state();
        let mut host = FakeHost::new();
        let uuid = 0xDEAD_BEEF_1234_5678u128;
        host.join(uuid, 7);
        let mut event = PlayerLoggedInEvent {
            player: uuid,
            name: "Tester",
        };
        mod_inst.player_logged_in(&mut host, &mut event);
        let k0 = state.place_key_for(uuid, 0).unwrap();
        let k1 = state.place_key_for(uuid, 1).unwrap();
        assert_eq!(state.resolve_place_key(k0), Some((uuid, 0)));
        assert_eq!(state.resolve_place_key(k1), Some((uuid, 1)));
    }

    #[test]
    fn run_mod_command_dispatches_and_ignores_foreign_roots() {
        let state = State::default();
        let mut host = FakeHost::new();
        let source = console_source();

        assert!(run_command(&state, &mut host, &source, &cmd(&["other", "cmd"])).is_none());
        assert!(run_command(&state, &mut host, &source, &cmd(&["rscurios", "unknown"])).is_none());

        for sub in ["equip", "unequip", "find", "clear"] {
            let out = run_command(&state, &mut host, &source, &cmd(&["rscurios", sub]))
                .expect("should handle subcommand");
            assert!(
                out[0].contains("requires a player"),
                "unexpected response for {sub}: {out:?}"
            );
        }
    }

    #[test]
    fn place_provider_handles_unknown_keys_cleanly() {
        let state = State::default();
        let provider = RsCuriosPlaceProvider {
            state: Arc::new(state),
        };
        let mut host = FakeHost::new();
        assert!(provider.stack(&mut host, 9999).is_none());
    }

    #[test]
    fn attachment_transaction_rollback_restores_previous_slots() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let uuid = 0x1234_ABCDu128;
            host.join(uuid, 3);

            let mut original = game::SavedSlots::default();
            let mut item_a = Compound::new();
            item_a.insert("id".into(), Tag::String("refinedstorage:wireless_grid".into()));
            item_a.insert("count".into(), Tag::Int(1));
            original.set(0, Some(item_a.clone())).unwrap();
            game::SLOTS
                .set(host.attachments(), Holder::Player(uuid), original)
                .unwrap();

            let res: Result<(), &'static str> = host.transaction(|host, _tx| {
                let mut mutated = game::SavedSlots::default();
                let mut item_b = Compound::new();
                item_b.insert("id".into(), Tag::String("refinedstorage:portable_grid".into()));
                item_b.insert("count".into(), Tag::Int(1));
                mutated.set(1, Some(item_b)).unwrap();
                game::SLOTS
                    .set(host.attachments(), Holder::Player(uuid), mutated)
                    .unwrap();
                Err("abort")
            });
            assert_eq!(res, Err("abort"));

            let after = game::read_saved_slots(&mut host, uuid);
            assert_eq!(after.get(0), Some(&item_a));
            assert_eq!(after.get(1), None);
        });
    }

    #[test]
    fn place_key_allocation_and_isolation_per_player() {
        let state = State::default();
        let p1 = 100u128;
        let p2 = 200u128;
        state.ensure_player_keys(p1);
        state.ensure_player_keys(p2);

        let k10 = state.place_key_for(p1, 0).unwrap();
        let k11 = state.place_key_for(p1, 1).unwrap();
        let k20 = state.place_key_for(p2, 0).unwrap();
        assert_ne!(k10, k11);
        assert_ne!(k10, k20);
        assert_eq!(state.resolve_place_key(k10), Some((p1, 0)));
        assert_eq!(state.resolve_place_key(k11), Some((p1, 1)));
        assert_eq!(state.resolve_place_key(k20), Some((p2, 0)));
    }

    #[test]
    fn attachment_codec_round_trips_slot_compounds() {
        let mut slots = game::SavedSlots::default();
        let mut item = Compound::new();
        item.insert("id".into(), Tag::String("refinedstorage:wireless_grid".into()));
        item.insert("count".into(), Tag::Int(1));
        slots.set(0, Some(item.clone())).unwrap();

        let codec = game::SLOTS.codec.as_ref().expect("codec must be present");
        let encoded = (codec.encode)(&slots).unwrap();
        let decoded = (codec.decode)(&encoded).unwrap();
        assert_eq!(decoded, slots);
        assert_eq!(decoded.get(0), Some(&item));
        assert_eq!(decoded.get(1), None);
        assert!(game::SLOTS.copy_on_death);
    }

    #[test]
    fn console_status_command_reports_upstream_slot_metadata() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let state = State::default();
            let source = CommandSource::Console {
                permission: PermissionLevel::Owners,
            };
            let inv = CommandInvocation::new(
                vec!["rscurios".into(), "status".into()],
                Vec::new(),
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let out = run_command(&state, &mut host, &source, &inv).expect("handled");
            assert!(out[0].contains("refinedstorage_curios_integration"));
            assert!(out[0].contains("order=5"));
            assert!(out[0].contains("size=2"));
            assert!(out[0].contains("factory=refinedstorage_curios_integration:curios"));
            assert!(out[1].contains("eligible_items=6"));
        });
    }

    #[test]
    fn register_commands_lists_all_five_usages() {
        let mod_inst = RefinedstorageCuriosIntegration::default();
        let mut host = FakeHost::new();
        let mut commands = Vec::new();
        let mut event = RegisterCommandsEvent {
            commands: &mut commands,
        };
        mod_inst.register_commands(&mut host, &mut event);
        assert_eq!(commands.len(), 5);
        let usages: Vec<&str> = commands.iter().map(|c| c.usage.as_str()).collect();
        assert_eq!(usages, COMMANDS);
    }

    #[test]
    fn attachment_persists_per_player_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let uuid = 0xCAFE_BABEu128;
            host.join(uuid, 1);

            let mut saved = game::SavedSlots::default();
            let mut grid = Compound::new();
            grid.insert("id".into(), Tag::String("refinedstorage:portable_grid".into()));
            grid.insert("count".into(), Tag::Int(1));
            saved.set(1, Some(grid.clone())).unwrap();

            game::SLOTS
                .set(host.attachments(), Holder::Player(uuid), saved)
                .unwrap();

            let read_back = game::read_saved_slots(&mut host, uuid);
            assert_eq!(read_back.get(0), None);
            assert_eq!(read_back.get(1), Some(&grid));
        });
    }

    fn setup_items_fixture(host: &mut FakeHost) {
        let ids = [
            "minecraft:dirt",
            "refinedstorage:wireless_grid",
            "refinedstorage:portable_grid",
            "refinedstorage:creative_wireless_grid",
            "refinedstorage_quartz_arsenal:wireless_crafting_grid",
        ]
        .into_iter()
        .map(|s| Identifier::parse(s).unwrap());
        let _ = host.registries.resolve_items(ids);
    }

    fn stack_of(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        use mod_api::prelude::ItemsHost;
        let key = host
            .item_key(&Identifier::parse(id).unwrap())
            .unwrap_or_else(|| panic!("missing resolved item {id}"));
        ItemStack::new(key, count).unwrap()
    }

    #[test]
    fn eligibility_checks_canonical_items_and_rejects_foreign() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            setup_items_fixture(&mut host);

            let grid = stack_of(&host, "refinedstorage:wireless_grid", 1);
            let craft_grid = stack_of(
                &host,
                "refinedstorage_quartz_arsenal:wireless_crafting_grid",
                1,
            );
            let dirt = stack_of(&host, "minecraft:dirt", 1);

            assert!(game::is_item_eligible(&host, &grid));
            assert!(game::is_item_eligible(&host, &craft_grid));
            assert!(!game::is_item_eligible(&host, &dirt));

            assert!(game::is_resource_eligible(&host, &ItemResource::of(&grid)));
            assert!(!game::is_resource_eligible(&host, &ItemResource::of(&dirt)));
        });
    }

    #[test]
    fn place_provider_insert_extract_enforces_single_grid_and_eligibility() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            setup_items_fixture(&mut host);
            let state = Arc::new(State::default());
            let provider = RsCuriosPlaceProvider {
                state: state.clone(),
            };
            // Offline UUID avoids FakeHost's unimplemented mod_slot_* listener hooks while still
            // exercising the full attachment persistence, eligibility, NBT, and transaction path.
            let uuid = 0x55AA_1122_3344_5566u128;
            let k0 = state.place_key_for(uuid, 0).unwrap();
            let k1 = state.place_key_for(uuid, 1).unwrap();

            let grid = stack_of(&host, "refinedstorage:wireless_grid", 1);
            let portable = stack_of(&host, "refinedstorage:portable_grid", 1);
            let dirt = stack_of(&host, "minecraft:dirt", 1);
            let grid_res = ItemResource::of(&grid);
            let portable_res = ItemResource::of(&portable);
            let dirt_res = ItemResource::of(&dirt);

            // Ineligible items, zero amounts, and unknown keys are rejected.
            let inserted_bad = host
                .transaction(|host, tx| {
                    let a = provider.insert(host, tx, k0, &dirt_res, 1);
                    let b = provider.insert(host, tx, k0, &grid_res, 0);
                    let c = provider.insert(host, tx, 99999, &grid_res, 1);
                    Ok::<_, ()>((a, b, c))
                })
                .unwrap();
            assert_eq!(inserted_bad, (0, 0, 0));
            assert!(provider.stack(&mut host, k0).is_none());

            // Requesting amount=5 inserts at most 1 (single grid per Curios slot).
            let inserted = host
                .transaction(|host, tx| Ok::<_, ()>(provider.insert(host, tx, k0, &grid_res, 5)))
                .unwrap();
            assert_eq!(inserted, 1);
            assert_eq!(
                provider
                    .stack(&mut host, k0)
                    .map(|s| (game::item_id(&host, s.item()), s.count())),
                Some(("refinedstorage:wireless_grid".to_owned(), 1))
            );

            // Inserting into an already occupied slot returns 0 (both same and different item).
            let blocked = host
                .transaction(|host, tx| {
                    let same = provider.insert(host, tx, k0, &grid_res, 1);
                    let other = provider.insert(host, tx, k0, &portable_res, 1);
                    Ok::<_, ()>((same, other))
                })
                .unwrap();
            assert_eq!(blocked, (0, 0));

            // Slot 1 is independent and accepts a second grid.
            let inserted_k1 = host
                .transaction(|host, tx| {
                    Ok::<_, ()>(provider.insert(host, tx, k1, &portable_res, 1))
                })
                .unwrap();
            assert_eq!(inserted_k1, 1);

            // Extracting wrong item or amount=0 or unknown key returns 0.
            let bad_extract = host
                .transaction(|host, tx| {
                    let a = provider.extract(host, tx, k0, &portable_res, 1);
                    let b = provider.extract(host, tx, k0, &grid_res, 0);
                    let c = provider.extract(host, tx, 99999, &grid_res, 1);
                    Ok::<_, ()>((a, b, c))
                })
                .unwrap();
            assert_eq!(bad_extract, (0, 0, 0));

            // Valid extract removes the item and leaves slot 1 intact.
            let extracted = host
                .transaction(|host, tx| Ok::<_, ()>(provider.extract(host, tx, k0, &grid_res, 4)))
                .unwrap();
            assert_eq!(extracted, 1);
            assert!(provider.stack(&mut host, k0).is_none());
            assert!(provider.stack(&mut host, k1).is_some());
        });
    }

    #[test]
    fn equip_unequip_and_find_lifecycle_on_fake_host() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            setup_items_fixture(&mut host);
            let uuid = 0xAABB_CCDD_EEFF_0011u128;

            let dirt = stack_of(&host, "minecraft:dirt", 1);
            let grid = stack_of(&host, "refinedstorage:wireless_grid", 1);
            let grid_pair = stack_of(&host, "refinedstorage:wireless_grid", 2);
            let craft = stack_of(
                &host,
                "refinedstorage_quartz_arsenal:wireless_crafting_grid",
                1,
            );

            assert_eq!(
                game::equip_slot(&mut host, uuid, 2, grid.clone(), "test"),
                Err(rules::SlotMutationError::InvalidSlotIndex(2))
            );
            assert_eq!(
                game::equip_slot(&mut host, uuid, 0, grid_pair, "test"),
                Err(rules::SlotMutationError::InvalidStackCount(2))
            );
            assert_eq!(
                game::equip_slot(&mut host, uuid, 0, dirt, "test"),
                Err(rules::SlotMutationError::ItemNotEligible(
                    "minecraft:dirt".to_owned()
                ))
            );

            game::equip_slot(&mut host, uuid, 0, grid.clone(), "test").unwrap();
            assert_eq!(
                game::equip_slot(&mut host, uuid, 0, craft.clone(), "test"),
                Err(rules::SlotMutationError::SlotOccupied(0))
            );
            game::equip_slot(&mut host, uuid, 1, craft, "test").unwrap();

            let all = game::find_eligible_player_references(&mut host, uuid);
            assert_eq!(
                all,
                vec![
                    rules::CuriosSlotReference::for_rs(0),
                    rules::CuriosSlotReference::for_rs(1),
                ]
            );
            let filtered = game::find_player_references(
                &mut host,
                uuid,
                &["refinedstorage_quartz_arsenal:wireless_crafting_grid"],
            );
            assert_eq!(filtered, vec![rules::CuriosSlotReference::for_rs(1)]);

            let removed = game::unequip_slot(&mut host, uuid, 0, "test").unwrap();
            assert_eq!(game::item_id(&host, removed.item()), "refinedstorage:wireless_grid");
            assert_eq!(
                game::unequip_slot(&mut host, uuid, 0, "test"),
                Err(rules::SlotMutationError::SlotEmpty(0))
            );
            assert_eq!(
                game::unequip_slot(&mut host, uuid, 5, "test"),
                Err(rules::SlotMutationError::InvalidSlotIndex(5))
            );
        });
    }

    #[test]
    fn stack_split_preserves_remainder_for_equip_command() {
        let entries = vec![ModEntry::new(
            rules::MOD_ID,
            Box::new(RefinedstorageCuriosIntegration::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            setup_items_fixture(&mut host);
            let stack = stack_of(&host, "refinedstorage:wireless_grid", 3);
            let split = stack.split(1);
            assert_eq!(split.taken.as_ref().map(ItemStack::count), Some(1));
            assert_eq!(split.remainder.as_ref().map(ItemStack::count), Some(2));
        });
    }

    #[test]
    fn invalid_slot_argument_in_equip_and_unequip_reports_error() {
        use mod_api::prelude::PlayersHost;

        let state = State::default();
        let mut host = FakeHost::new();
        host.join(0x7777u128, 9);
        let player = host.player(0x7777u128).unwrap();
        let source = CommandSource::Player {
            player,
            permission: PermissionLevel::All,
        };

        for sub in ["equip", "unequip"] {
            let inv = CommandInvocation::new(
                vec!["rscurios".into(), sub.into()],
                vec![CommandArgument::new(
                    "slot".to_owned(),
                    CommandArgumentValue::Integer(5),
                )],
                DimensionKey::OVERWORLD,
                [0.0, 64.0, 0.0],
            );
            let out = run_command(&state, &mut host, &source, &inv).expect("handled");
            assert!(
                out[0].contains("invalid slot index 5"),
                "unexpected output for {sub}: {out:?}"
            );
        }
    }

    #[test]
    fn data_pack_files_contributes_curios_item_tag_without_claiming_namespace() {
        let mod_inst = RefinedstorageCuriosIntegration::default();
        let mut host = FakeHost::new();
        let mut files = Vec::new();
        let mut event = DataPackFilesEvent { files: &mut files };
        mod_inst.data_pack_files(&mut host, &mut event);

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, rules::ITEM_TAG_PACK_KEY);
        let body = std::str::from_utf8(&files[0].1).unwrap();
        assert!(body.contains("\"replace\": false"));
        for item in rules::ELIGIBLE_ITEMS {
            assert!(body.contains(item), "missing item {item}");
        }
        assert_eq!(body.matches("\"required\": false").count(), 6);
    }
}
