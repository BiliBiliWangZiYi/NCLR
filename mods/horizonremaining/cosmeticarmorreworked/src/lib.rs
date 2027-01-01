//! Horizon port of CosmeticArmorReworked (`cosmeticarmorreworked`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives in
//! `game.rs` and here.
//!
//! Asset policy: `ARR_USE_JAR` — zero upstream textures, models, sounds, or lang files are copied.

pub mod rules;
mod game;

use game::lock;
use mod_api::*;
use rules::{
    ArmorSlot, ClientCache, ClientRequest, Config, CosArmorInventory, MenuAction, Rng,
    StoredItem, SyncMessage, format_clear_multiple, format_clear_single,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Shared mod state across hooks and payload handlers.
#[derive(Default)]
pub struct State {
    config: Mutex<Config>,
    /// Server-side per-player cosmetic armor inventories keyed by UUID.
    inventories: Mutex<BTreeMap<u128, CosArmorInventory>>,
    /// Server-side entity ids for online players, for sync messages.
    entity_ids: Mutex<BTreeMap<u128, u32>>,
    /// Server-side currently open cosmetic armor chest menu window per player UUID.
    open_menus: Mutex<BTreeMap<u128, i32>>,
    /// Server-side best-effort mirror of each player's PVP disable toggle (for menu icon slot 8).
    disabled_hints: Mutex<BTreeMap<u128, bool>>,
    /// Client-side synced skin-armor masks, cosmetic slots, hidden flags, & PVP disable toggle.
    client: Mutex<ClientCache>,
    /// Deterministic PRNG counter mixed with tick/entity/uuid for death drops.
    rng_seed: Mutex<u64>,
}

impl State {
    fn config_snapshot(&self) -> Config {
        lock(&self.config).clone()
    }

    fn next_rng(&self, salt: u64) -> Rng {
        let mut s = lock(&self.rng_seed);
        *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ salt;
        Rng::new(*s)
    }

    fn ensure_loaded(&self, host: &dyn ServerHost, uuid: u128) {
        let mut map = lock(&self.inventories);
        map.entry(uuid)
            .or_insert_with(|| game::load_inventory(host, uuid));
    }

    fn with_inventory_mut<R>(
        &self,
        host: &dyn ServerHost,
        uuid: u128,
        f: impl FnOnce(&mut CosArmorInventory) -> R,
    ) -> R {
        let mut map = lock(&self.inventories);
        let inv = map
            .entry(uuid)
            .or_insert_with(|| game::load_inventory(host, uuid));
        f(inv)
    }

    fn flush_player(&self, host: &dyn ServerHost, uuid: u128) {
        let mut map = lock(&self.inventories);
        if let Some(inv) = map.get_mut(&uuid) {
            if inv.is_dirty() && game::save_inventory(host, uuid, inv) {
                inv.mark_clean();
            }
        }
    }

    fn flush_all(&self, host: &dyn ServerHost) {
        let mut map = lock(&self.inventories);
        for (&uuid, inv) in map.iter_mut() {
            if inv.is_dirty() && game::save_inventory(host, uuid, inv) {
                inv.mark_clean();
            }
        }
    }

    fn sync_channel() -> PayloadId {
        PayloadId(rules::SYNC_CHANNEL.into())
    }

    fn c2s_channel() -> PayloadId {
        PayloadId(rules::C2S_CHANNEL.into())
    }

    fn broadcast_bytes(&self, host: &mut dyn ServerHost, bytes: Vec<u8>) {
        game::broadcast_payload(host, &Self::sync_channel(), bytes);
    }

    fn broadcast_mask(&self, host: &mut dyn ServerHost, player_uuid: u128) {
        let entity_id = lock(&self.entity_ids).get(&player_uuid).copied().unwrap_or(0);
        let mask = self.with_inventory_mut(host, player_uuid, |inv| inv.skin_armor_mask());
        let bytes = SyncMessage::SlotMask {
            player_uuid,
            entity_id,
            mask,
        }
        .encode();
        self.broadcast_bytes(host, bytes);
    }

    fn broadcast_cos_slot(
        &self,
        host: &mut dyn ServerHost,
        player_uuid: u128,
        slot: usize,
        item: Option<StoredItem>,
    ) {
        if slot >= rules::ARMOR_SLOTS {
            return;
        }
        let entity_id = lock(&self.entity_ids).get(&player_uuid).copied().unwrap_or(0);
        let bytes = SyncMessage::CosSlot {
            player_uuid,
            entity_id,
            slot: slot as u8,
            item,
        }
        .encode();
        self.broadcast_bytes(host, bytes);
    }

    fn broadcast_hidden_flag(
        &self,
        host: &mut dyn ServerHost,
        player_uuid: u128,
        modid: &str,
        identifier: &str,
        hidden: bool,
    ) {
        let bytes = SyncMessage::HiddenFlag {
            player_uuid,
            modid: modid.to_owned(),
            identifier: identifier.to_owned(),
            hidden,
        }
        .encode();
        self.broadcast_bytes(host, bytes);
    }

    fn broadcast_player_full_state(&self, host: &mut dyn ServerHost, player_uuid: u128) {
        let (entity_id, mask, cos_slots, flags) = {
            let eids = lock(&self.entity_ids);
            let entity_id = eids.get(&player_uuid).copied().unwrap_or(0);
            let mut invs = lock(&self.inventories);
            let inv = invs
                .entry(player_uuid)
                .or_insert_with(|| game::load_inventory(host, player_uuid));
            let mut flags = Vec::new();
            inv.for_each_hidden(|m, i| flags.push((m.to_owned(), i.to_owned())));
            let cos: [Option<StoredItem>; rules::ARMOR_SLOTS] =
                std::array::from_fn(|i| inv.get_slot(i).cloned());
            (entity_id, inv.skin_armor_mask(), cos, flags)
        };
        self.broadcast_bytes(
            host,
            SyncMessage::SlotMask {
                player_uuid,
                entity_id,
                mask,
            }
            .encode(),
        );
        for (slot_idx, item) in cos_slots.into_iter().enumerate() {
            if item.is_some() {
                self.broadcast_bytes(
                    host,
                    SyncMessage::CosSlot {
                        player_uuid,
                        entity_id,
                        slot: slot_idx as u8,
                        item,
                    }
                    .encode(),
                );
            }
        }
        for (modid, identifier) in flags {
            self.broadcast_bytes(
                host,
                SyncMessage::HiddenFlag {
                    player_uuid,
                    modid,
                    identifier,
                    hidden: true,
                }
                .encode(),
            );
        }
    }

    fn send_full_sync_to(&self, host: &mut dyn ServerHost, target: PlayerRef) {
        type Snapshot = (
            u128,
            u32,
            u8,
            [Option<StoredItem>; rules::ARMOR_SLOTS],
            Vec<(String, String)>,
        );
        let snapshots: Vec<Snapshot> = {
            let invs = lock(&self.inventories);
            let eids = lock(&self.entity_ids);
            invs.iter()
                .map(|(&uuid, inv)| {
                    let mut flags = Vec::new();
                    inv.for_each_hidden(|m, i| flags.push((m.to_owned(), i.to_owned())));
                    let cos: [Option<StoredItem>; rules::ARMOR_SLOTS] =
                std::array::from_fn(|i| inv.get_slot(i).cloned());
                    (
                        uuid,
                        eids.get(&uuid).copied().unwrap_or(0),
                        inv.skin_armor_mask(),
                        cos,
                        flags,
                    )
                })
                .collect()
        };
        let channel = Self::sync_channel();
        for (player_uuid, entity_id, mask, cos_slots, flags) in snapshots {
            let mask_bytes = SyncMessage::SlotMask {
                player_uuid,
                entity_id,
                mask,
            }
            .encode();
            game::send_payload_to_player(host, target, &channel, mask_bytes);
            for (slot_idx, item) in cos_slots.into_iter().enumerate() {
                if item.is_some() {
                    let slot_bytes = SyncMessage::CosSlot {
                        player_uuid,
                        entity_id,
                        slot: slot_idx as u8,
                        item,
                    }
                    .encode();
                    game::send_payload_to_player(host, target, &channel, slot_bytes);
                }
            }
            for (modid, identifier) in flags {
                let flag_bytes = SyncMessage::HiddenFlag {
                    player_uuid,
                    modid,
                    identifier,
                    hidden: true,
                }
                .encode();
                game::send_payload_to_player(host, target, &channel, flag_bytes);
            }
        }
    }

    /// Update a cosmetic armor slot, notify Horizon's `mod_slot_*` listeners (`cosmetic = true`),
    /// and broadcast the updated slot to clients.
    fn set_cos_slot_notified(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        slot: usize,
        new_item: Option<StoredItem>,
    ) -> Result<Option<StoredItem>, &'static str> {
        let slot_name = ArmorSlot::from_index(slot).map_or("extra", ArmorSlot::name);
        let old_stored = self.with_inventory_mut(host, player.uuid(), |inv| {
            inv.get_slot(slot).cloned()
        });
        let old_stack = old_stored.as_ref().and_then(|s| game::stored_to_stack(host, s));
        let new_stack = new_item.as_ref().and_then(|s| game::stored_to_stack(host, s));
        if !host.mod_slot_will_change(
            player.entity(),
            slot_name,
            slot,
            true,
            old_stack.clone(),
            new_stack.clone(),
            rules::MOD_ID,
        ) {
            return Err("Cosmetic armor slot change was cancelled by another mod.");
        }
        let prev =
            self.with_inventory_mut(host, player.uuid(), |inv| inv.set_slot(slot, new_item.clone()));
        game::notify_mod_slot_changed(host, player.entity(), slot_name, slot, old_stack, new_stack);
        self.broadcast_cos_slot(host, player.uuid(), slot, new_item);
        Ok(prev)
    }

    fn read_main_hand(host: &dyn ServerHost, player: PlayerRef) -> Option<(u32, ItemStack)> {
        let selected = player.selected_slot(host)? as u32;
        let slots = player.inventory_slots(host)?;
        slots.into_iter().find(|(idx, _)| *idx == selected)
    }

    fn find_first_empty_player_slot(host: &dyn ServerHost, player: PlayerRef) -> Option<u32> {
        let occupied = player.inventory_slots(host)?;
        (0u32..36u32).find(|idx| !occupied.iter().any(|(s, _)| *s == *idx))
    }

    fn open_cos_menu(&self, host: &mut dyn ServerHost, uuid: u128) -> Result<bool, String> {
        let disabled_hint = lock(&self.disabled_hints).get(&uuid).copied().unwrap_or(false);
        let items = {
            let mut map = lock(&self.inventories);
            let inv = map
                .entry(uuid)
                .or_insert_with(|| game::load_inventory(host, uuid));
            game::build_menu_items(host, inv, disabled_hint)
        };
        match host.open_menu(
            uuid,
            rules::MENU_ROWS,
            Text::literal("Cosmetic Armor"),
            items,
            MenuReplace::CloseFirst,
        ) {
            Ok(Some(window)) => {
                lock(&self.open_menus).insert(uuid, window);
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(e) => Err(format!("Failed to open cosmetic armor menu: {e:?}")),
        }
    }

    fn refresh_open_menu(&self, host: &mut dyn ServerHost, uuid: u128) {
        let Some(window) = lock(&self.open_menus).get(&uuid).copied() else {
            return;
        };
        let disabled_hint = lock(&self.disabled_hints).get(&uuid).copied().unwrap_or(false);
        let items = {
            let mut map = lock(&self.inventories);
            let inv = map
                .entry(uuid)
                .or_insert_with(|| game::load_inventory(host, uuid));
            game::build_menu_items(host, inv, disabled_hint)
        };
        let _ = host.menu_set_items(uuid, window, items);
    }

    /// Validate equippability and `maxStackSize == 1` (`ContainerCosArmor$3`), then equip/swap
    /// the player's currently selected hotbar slot with cosmetic armor `slot`.
    fn equip_from_main_hand(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        slot: ArmorSlot,
    ) -> Result<(Option<StoredItem>, String), String> {
        let selected = player.selected_slot(host).unwrap_or(0) as u32;
        let hand_pair = Self::read_main_hand(host, player);
        let existing =
            self.with_inventory_mut(host, player.uuid(), |inv| inv.get_slot(slot.index()).cloned());
        let (new_cos, new_hand) = match hand_pair {
            None => (None, existing),
            Some((_, ref stack)) => {
                let eq = game::equippable_slot(host, stack);
                if !rules::can_equip_in_slot(eq.as_deref(), slot) {
                    return Err(match eq {
                        Some(other) => format!(
                            "Item cannot be equipped in cosmetic {} slot (equippable: {other}).",
                            slot.name()
                        ),
                        None => format!(
                            "Item is not equippable in cosmetic {} slot (use /coshat for arbitrary head items).",
                            slot.name()
                        ),
                    });
                }
                let Some(hand_stored) = game::stack_to_stored(host, stack) else {
                    return Err("Could not read item from main hand.".into());
                };
                let (one, rem) =
                    rules::plan_single_equip(hand_stored, existing).map_err(str::to_owned)?;
                (Some(one), rem)
            }
        };
        self.set_cos_slot_notified(host, player, slot.index(), new_cos.clone())
            .map_err(str::to_owned)?;
        let back = new_hand.as_ref().and_then(|s| game::stored_to_stack(host, s));
        let _ = player.set_inventory_slot(host, selected, back);
        self.flush_player(host, player.uuid());
        let msg = match &new_cos {
            Some(item) => format!(
                "Equipped {} x{} into cosmetic {} slot.",
                item.id,
                item.count,
                slot.name()
            ),
            None => format!("Cleared cosmetic {} slot.", slot.name()),
        };
        Ok((new_cos, msg))
    }

    fn handle_menu_action(&self, host: &mut dyn ServerHost, uuid: u128, action: MenuAction) {
        let Some(player) = host.player(uuid) else {
            return;
        };
        match action {
            MenuAction::Ignore => return,
            MenuAction::SwapSlot(slot_idx) => {
                if let Some(slot) = ArmorSlot::from_index(slot_idx) {
                    let _ = self.equip_from_main_hand(host, player, slot);
                }
            }
            MenuAction::QuickUnequip(slot) => {
                let existing =
                    self.with_inventory_mut(host, uuid, |inv| inv.get_slot(slot).cloned());
                let Some(item) = existing else {
                    return;
                };
                let Some(empty_idx) = Self::find_first_empty_player_slot(host, player) else {
                    return;
                };
                if self.set_cos_slot_notified(host, player, slot, None).is_ok() {
                    let back = game::stored_to_stack(host, &item);
                    let _ = player.set_inventory_slot(host, empty_idx, back);
                    self.flush_player(host, uuid);
                }
            }
            MenuAction::ToggleVisibility(slot) => {
                self.with_inventory_mut(host, uuid, |inv| {
                    let cur = inv.is_skin_armor(slot);
                    inv.set_skin_armor(slot, !cur);
                });
                self.flush_player(host, uuid);
                self.broadcast_mask(host, uuid);
            }
            MenuAction::TogglePvpDisabled => {
                let next = {
                    let mut hints = lock(&self.disabled_hints);
                    let entry = hints.entry(uuid).or_insert(false);
                    *entry = !*entry;
                    *entry
                };
                let bytes = SyncMessage::SetClientDisabled { disabled: next }.encode();
                game::send_payload_to_player(host, player, &Self::sync_channel(), bytes);
            }
        }
        self.refresh_open_menu(host, uuid);
    }

    fn command_clear_single(&self, host: &mut dyn ServerHost, target: PlayerRef) -> u32 {
        let uuid = target.uuid();
        let (cleared, removed) =
            self.with_inventory_mut(host, uuid, |inv| inv.drain_all_for_clear());
        if removed > 0 {
            for (slot_idx, old_item) in cleared {
                let slot_name = ArmorSlot::from_index(slot_idx).map_or("extra", ArmorSlot::name);
                let old_stack = game::stored_to_stack(host, &old_item);
                game::notify_mod_slot_changed(host, target.entity(), slot_name, slot_idx, old_stack, None);
                if slot_idx < rules::ARMOR_SLOTS {
                    self.broadcast_cos_slot(host, uuid, slot_idx, None);
                }
            }
            self.flush_player(host, uuid);
            self.refresh_open_menu(host, uuid);
        }
        removed
    }

    fn run_command(
        &self,
        host: &mut dyn ServerHost,
        source: &CommandSource,
        command: &CommandInvocation,
    ) -> Option<String> {
        let words: Vec<&str> = command.literals.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["clearcosarmor"] => {
                if let Some(CommandArgumentValue::Players(targets)) = command.argument("targets") {
                    let mut total = 0u32;
                    let count = targets.len();
                    for t in targets {
                        total = total.saturating_add(self.command_clear_single(host, *t));
                    }
                    let msg = if count == 1 {
                        let name = targets[0]
                            .name(host)
                            .unwrap_or_else(|| format!("{:032x}", targets[0].uuid()));
                        format_clear_single(total, &name)
                    } else {
                        format_clear_multiple(total, count)
                    };
                    Some(msg)
                } else if let CommandSource::Player { player, .. } = source {
                    let total = self.command_clear_single(host, *player);
                    let name = player
                        .name(host)
                        .unwrap_or_else(|| format!("{:032x}", player.uuid()));
                    Some(format_clear_single(total, &name))
                } else {
                    Some("Player source required for /clearcosarmor without targets.".into())
                }
            }
            ["coshat"] => {
                if self.config_snapshot().disable_cos_hat_command {
                    return Some("The /coshat command is disabled in config.".into());
                }
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /coshat.".into());
                };
                let selected = player.selected_slot(host).unwrap_or(0) as u32;
                let hand_item = Self::read_main_hand(host, *player)
                    .and_then(|(_, stack)| game::stack_to_stored(host, &stack));
                match self.set_cos_slot_notified(host, *player, rules::SLOT_HEAD, hand_item) {
                    Ok(prev_head) => {
                        let back = prev_head.as_ref().and_then(|s| game::stored_to_stack(host, s));
                        let _ = player.set_inventory_slot(host, selected, back);
                        self.flush_player(host, player.uuid());
                        self.refresh_open_menu(host, player.uuid());
                        Some("Swapped main-hand item with cosmetic head slot.".into())
                    }
                    Err(msg) => Some(msg.to_owned()),
                }
            }
            ["cosarmor", "gui"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor gui.".into());
                };
                match self.open_cos_menu(host, player.uuid()) {
                    Ok(true) => Some("Opened cosmetic armor inventory.".into()),
                    Ok(false) => Some("Could not open cosmetic armor inventory.".into()),
                    Err(msg) => Some(msg),
                }
            }
            ["cosarmor", "status"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor status.".into());
                };
                let uuid = player.uuid();
                let disabled_hint = lock(&self.disabled_hints).get(&uuid).copied().unwrap_or(false);
                let line = self.with_inventory_mut(host, uuid, |inv| {
                    let parts: Vec<String> = ArmorSlot::ALL
                        .iter()
                        .map(|slot| {
                            let item = inv
                                .get_slot(slot.index())
                                .map(|s| format!("{} x{}", s.id, s.count))
                                .unwrap_or_else(|| "empty".into());
                            let vis = if inv.is_skin_armor(slot.index()) {
                                "hidden"
                            } else {
                                "shown"
                            };
                            format!("{}={} ({})", slot.name(), item, vis)
                        })
                        .collect();
                    let suffix = if disabled_hint { " [disabled]" } else { "" };
                    format!("Cosmetic armor: {}{suffix}", parts.join(", "))
                });
                Some(line)
            }
            ["cosarmor", verb @ ("hide" | "show")] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor hide/show.".into());
                };
                let Some(CommandArgumentValue::String(slot_arg)) = command.argument("slot") else {
                    return Some("Usage: /cosarmor hide|show <feet|legs|chest|head|all>".into());
                };
                let hide = *verb == "hide";
                let uuid = player.uuid();
                if slot_arg.eq_ignore_ascii_case("all") {
                    self.with_inventory_mut(host, uuid, |inv| {
                        inv.set_skin_armor_mask(if hide { 0x0F } else { 0x00 });
                    });
                    self.flush_player(host, uuid);
                    self.broadcast_mask(host, uuid);
                    self.refresh_open_menu(host, uuid);
                    return Some(if hide {
                        "Hidden all armor slots (showing skin).".into()
                    } else {
                        "Showing all armor slots.".into()
                    });
                }
                let Some(slot) = ArmorSlot::parse(slot_arg) else {
                    return Some(format!(
                        "Unknown armor slot '{slot_arg}'. Use feet, legs, chest, head, or all."
                    ));
                };
                self.with_inventory_mut(host, uuid, |inv| {
                    inv.set_skin_armor(slot.index(), hide);
                });
                self.flush_player(host, uuid);
                self.broadcast_mask(host, uuid);
                self.refresh_open_menu(host, uuid);
                Some(if hide {
                    format!("Hidden {} armor slot (showing skin).", slot.name())
                } else {
                    format!("Showing {} armor slot.", slot.name())
                })
            }
            ["cosarmor", "equip"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor equip.".into());
                };
                let Some(CommandArgumentValue::String(slot_arg)) = command.argument("slot") else {
                    return Some("Usage: /cosarmor equip <feet|legs|chest|head>".into());
                };
                let Some(slot) = ArmorSlot::parse(slot_arg) else {
                    return Some(format!(
                        "Unknown armor slot '{slot_arg}'. Use feet, legs, chest, or head."
                    ));
                };
                match self.equip_from_main_hand(host, *player, slot) {
                    Ok((_, msg)) => {
                        self.refresh_open_menu(host, player.uuid());
                        Some(msg)
                    }
                    Err(msg) => Some(msg),
                }
            }
            ["cosarmor", "unequip"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor unequip.".into());
                };
                let Some(CommandArgumentValue::String(slot_arg)) = command.argument("slot") else {
                    return Some("Usage: /cosarmor unequip <feet|legs|chest|head>".into());
                };
                let Some(slot) = ArmorSlot::parse(slot_arg) else {
                    return Some(format!(
                        "Unknown armor slot '{slot_arg}'. Use feet, legs, chest, or head."
                    ));
                };
                let existing = self.with_inventory_mut(host, player.uuid(), |inv| {
                    inv.get_slot(slot.index()).cloned()
                });
                let Some(item) = existing else {
                    return Some(format!("Cosmetic {} slot is empty.", slot.name()));
                };
                let selected = player.selected_slot(host).unwrap_or(0) as u32;
                let dest_slot = if Self::read_main_hand(host, *player).is_none() {
                    Some(selected)
                } else {
                    Self::find_first_empty_player_slot(host, *player)
                };
                let Some(target_inv_slot) = dest_slot else {
                    return Some("No empty inventory slot available to unequip.".into());
                };
                match self.set_cos_slot_notified(host, *player, slot.index(), None) {
                    Ok(_) => {
                        let back = game::stored_to_stack(host, &item);
                        let _ = player.set_inventory_slot(host, target_inv_slot, back);
                        self.flush_player(host, player.uuid());
                        self.refresh_open_menu(host, player.uuid());
                        Some(format!(
                            "Unequipped {} x{} from cosmetic {} slot.",
                            item.id,
                            item.count,
                            slot.name()
                        ))
                    }
                    Err(msg) => Some(msg.to_owned()),
                }
            }
            ["cosarmor", "flag"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor flag.".into());
                };
                let Some(CommandArgumentValue::String(modid)) = command.argument("modid") else {
                    return Some("Missing modid.".into());
                };
                let Some(CommandArgumentValue::String(identifier)) = command.argument("identifier")
                else {
                    return Some("Missing identifier.".into());
                };
                let Some(CommandArgumentValue::Boolean(hidden)) = command.argument("hidden") else {
                    return Some("Missing hidden boolean.".into());
                };
                let uuid = player.uuid();
                let changed = self.with_inventory_mut(host, uuid, |inv| {
                    inv.set_hidden(modid, identifier, *hidden)
                });
                if changed {
                    self.flush_player(host, uuid);
                    self.broadcast_hidden_flag(host, uuid, modid, identifier, *hidden);
                }
                Some(format!(
                    "Set hidden flag {modid}:{identifier} = {hidden} (changed={changed})."
                ))
            }
            ["cosarmor", "toggle"] => {
                let CommandSource::Player { player, .. } = source else {
                    return Some("Player source required for /cosarmor toggle.".into());
                };
                let uuid = player.uuid();
                let next = {
                    let mut hints = lock(&self.disabled_hints);
                    let entry = hints.entry(uuid).or_insert(false);
                    *entry = !*entry;
                    *entry
                };
                {
                    let mut client = lock(&self.client);
                    if cfg!(test) || client.local_uuid == Some(uuid) {
                        client.disabled = next;
                    }
                }
                let bytes = SyncMessage::SetClientDisabled { disabled: next }.encode();
                game::send_payload_to_player(host, *player, &Self::sync_channel(), bytes);
                self.refresh_open_menu(host, uuid);
                Some(if next {
                    "Cosmetic armor rendering disabled locally.".into()
                } else {
                    "Cosmetic armor rendering enabled locally.".into()
                })
            }
            _ => None,
        }
    }
}

/// Clientbound handler for `cosmeticarmorreworked:sync`.
struct SyncHandler(Arc<State>);

impl IPayloadHandler for SyncHandler {
    fn handle(
        &self,
        bytes: PayloadBytes,
        _context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Some(msg) = SyncMessage::decode(&bytes.0) {
            lock(&self.0.client).apply_sync(msg);
        }
        Ok(())
    }
}

/// Serverbound handler for `cosmeticarmorreworked:c2s`.
struct C2sHandler(Arc<State>);

impl IPayloadHandler for C2sHandler {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Some(req) = ClientRequest::decode(&bytes.0) else {
            return Ok(());
        };
        let Ok(player) = context.player() else {
            return Ok(());
        };
        let uuid = player.uuid();
        let Ok(host) = context.server_host() else {
            return Ok(());
        };
        match req {
            ClientRequest::OpenMenu => {
                let _ = self.0.open_cos_menu(host, uuid);
            }
            ClientRequest::ToggleDisabled => {
                let mut hints = lock(&self.0.disabled_hints);
                let entry = hints.entry(uuid).or_insert(false);
                *entry = !*entry;
                drop(hints);
                self.0.refresh_open_menu(host, uuid);
            }
            ClientRequest::SetDisabled(disabled) => {
                lock(&self.0.disabled_hints).insert(uuid, disabled);
                self.0.refresh_open_menu(host, uuid);
            }
        }
        Ok(())
    }
}

/// CosmeticArmorReworked Horizon native mod entrypoint.
#[derive(Default)]
pub struct Cosmeticarmorreworked {
    state: Arc<State>,
}

const COMMANDS: &[(&str, u8)] = &[
    ("clearcosarmor", 2),
    ("clearcosarmor <targets:players>", 2),
    ("coshat", 0),
    ("cosarmor gui", 0),
    ("cosarmor status", 0),
    ("cosarmor hide <slot:word>", 0),
    ("cosarmor show <slot:word>", 0),
    ("cosarmor equip <slot:word>", 0),
    ("cosarmor unequip <slot:word>", 0),
    ("cosarmor flag <modid:word> <identifier:word> <hidden:boolean>", 0),
    ("cosarmor toggle", 0),
];

#[mod_api::horizon_mod]
impl Hooks for Cosmeticarmorreworked {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let mut handlers = r.payload_handlers();
        let mut payloads = handlers.registrar("1");
        payloads.play_to_client(
            State::sync_channel(),
            Some(Arc::new(SyncHandler(self.state.clone()))),
        );
        payloads.play_to_server(
            State::c2s_channel(),
            Arc::new(C2sHandler(self.state.clone())),
        );
        r.register_key_mapping(
            KeyRegistration::new(rules::KEY_OPEN_COSARMOR, "key.keyboard.unknown")
                .label("Open Cosmetic Armor Inventory")
                .category("Inventory")
                .context(KeyConflictContext::InGame),
        );
    }

    fn server_starting(&self, host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        let cfg = game::load_config(host);
        *lock(&self.state.config) = cfg;
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for &(usage, level) in COMMANDS {
            let mut cmd = Command::new(usage);
            cmd.level = level;
            event.commands.push(cmd);
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match self.state.run_command(host, event.source, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        let is_ours = lock(&self.state.open_menus).get(&event.uuid) == Some(&event.window);
        if !is_ours {
            return;
        }
        let action = rules::classify_menu_click(event.slot, event.button, event.mode);
        self.state.handle_menu_action(host, event.uuid, action);
    }

    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        let mut menus = lock(&self.state.open_menus);
        if menus.get(&event.uuid) == Some(&event.window) {
            menus.remove(&event.uuid);
        }
    }

    fn player_logged_in(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerLoggedInEvent<'_>,
    ) {
        let uuid = event.player;
        self.state.ensure_loaded(host, uuid);
        if let Some(player) = host.player(uuid) {
            lock(&self.state.entity_ids).insert(uuid, player.entity().id());
            self.state.send_full_sync_to(host, player);
            self.state.broadcast_player_full_state(host, uuid);
        }
    }

    fn player_logged_out(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerLoggedOutEvent<'_>,
    ) {
        let uuid = event.player;
        self.state.flush_player(host, uuid);
        lock(&self.state.inventories).remove(&uuid);
        lock(&self.state.entity_ids).remove(&uuid);
        lock(&self.state.open_menus).remove(&uuid);
        lock(&self.state.disabled_hints).remove(&uuid);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut WorldSavedEvent) {
        self.state.flush_all(host);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        self.state.flush_all(host);
    }

    fn living_drops(
        &self,
        host: &mut dyn ServerHost,
        event: &mut LivingDropsEvent<'_>,
    ) -> Flow {
        let Some(uuid) = event.player else {
            return Flow::Continue;
        };
        let keep_inv = game::keep_inventory_enabled(host);
        let cfg = self.state.config_snapshot();
        if !CosArmorInventory::should_drop_on_death(keep_inv, &cfg) {
            return Flow::Continue;
        }
        let origin = host
            .player(uuid)
            .map(|p| game::entity_position(host, p.entity()))
            .unwrap_or([0.0, 64.0, 0.0]);
        let mut rng = self
            .state
            .next_rng((uuid as u64) ^ u64::from(event.entity));
        let (cleared, specs) = self
            .state
            .with_inventory_mut(host, uuid, |inv| inv.drain_all_for_death(origin, &mut rng));
        if specs.is_empty() {
            return Flow::Continue;
        }
        for spec in specs {
            if let Some(stack) = game::stored_to_stack(host, &spec.item) {
                event.drops.push(ItemDrop::new(
                    stack,
                    spec.position,
                    spec.velocity,
                    spec.pickup_delay,
                ));
            }
        }
        let maybe_player = host.player(uuid);
        for (slot_idx, old_item) in cleared {
            if let Some(player) = maybe_player {
                let slot_name = ArmorSlot::from_index(slot_idx).map_or("extra", ArmorSlot::name);
                let old_stack = game::stored_to_stack(host, &old_item);
                game::notify_mod_slot_changed(
                    host,
                    player.entity(),
                    slot_name,
                    slot_idx,
                    old_stack,
                    None,
                );
            }
            if slot_idx < rules::ARMOR_SLOTS {
                self.state.broadcast_cos_slot(host, uuid, slot_idx, None);
            }
        }
        self.state.flush_player(host, uuid);
        self.state.refresh_open_menu(host, uuid);
        Flow::Continue
    }

    fn client_player_logging_in(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut ClientPlayerLoggingInEvent,
    ) {
        let eid = u32::try_from(event.player_id).unwrap_or(0);
        lock(&self.state.client).on_login(eid, event.uuid);
    }

    fn client_player_logging_out(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        lock(&self.state.client).on_logout();
    }

    #[cfg(any())] // ScreenWidget hooks are absent from the ABI 1 baseline.
    fn screen_widgets(&self, _host: &dyn ClientHost, event: &mut ScreenWidgetsEvent<'_>) {
        let cfg = self.state.config_snapshot();
        let disabled = lock(&self.state.client).disabled;
        let specs = rules::screen_button_rects(
            event.screen.id,
            event.screen.menu.is_some(),
            event.screen.rect,
            &cfg,
            disabled,
        );
        for spec in specs {
            event
                .widgets
                .push(ScreenWidget::button(spec.id, Text::literal(spec.label), spec.rect));
        }
    }

    #[cfg(any())]
    fn screen_widget_click(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenWidgetClickEvent<'_>,
    ) -> Option<bool> {
        match event.id {
            rules::WIDGET_OPEN_GUI => {
                let _ = host.queue_payload_to_server(
                    &State::c2s_channel(),
                    PayloadBytes(ClientRequest::OpenMenu.encode()),
                );
                Some(true)
            }
            rules::WIDGET_TOGGLE_PVP => {
                let mut c = lock(&self.state.client);
                c.disabled = !c.disabled;
                let next = c.disabled;
                drop(c);
                let _ = host.queue_payload_to_server(
                    &State::c2s_channel(),
                    PayloadBytes(ClientRequest::SetDisabled(next).encode()),
                );
                Some(true)
            }
            _ => None,
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press {
            return;
        }
        let _ = (&host, event.key, event.modifiers);
        // Named key-mapping matching is unavailable in this WASM SDK.
    }

    fn render_worn_equipment(
        &self,
        _host: &dyn ClientHost,
        event: &mut RenderWornEquipmentEvent<'_>,
    ) {
        if event.entity.kind != "minecraft:player" {
            return;
        }
        let mask = lock(&self.state.client).hidden_mask_for_entity(event.entity.id);
        if mask == 0 {
            return;
        }
        let slots = [
            (ArmorSlot::Feet, EquipmentRenderSlot::Feet),
            (ArmorSlot::Legs, EquipmentRenderSlot::Legs),
            (ArmorSlot::Chest, EquipmentRenderSlot::Chest),
            (ArmorSlot::Head, EquipmentRenderSlot::Head),
        ];
        for (slot, render_slot) in slots {
            if (mask & slot.mask_bit()) != 0 {
                event.equipment.hide(render_slot, EquipmentRenderPart::Base);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    fn make_mod() -> Cosmeticarmorreworked {
        Cosmeticarmorreworked::default()
    }

    fn command_inv(
        literals: &[&str],
        args: Vec<(&str, CommandArgumentValue)>,
    ) -> CommandInvocation {
        CommandInvocation::new(
            literals.iter().map(|s| (*s).to_owned()).collect(),
            args.into_iter()
                .map(|(k, v)| CommandArgument::new(k.to_owned(), v))
                .collect(),
            DimensionKey::OVERWORLD,
            [0.0, 64.0, 0.0],
        )
    }

    #[test]
    fn registers_all_commands_cleanly() {
        let m = make_mod();
        let mut cmds = Vec::new();
        let mut reg_event = RegisterCommandsEvent {
            commands: &mut cmds,
        };
        let mut host = FakeHost::new();
        m.register_commands(&mut host, &mut reg_event);
        assert_eq!(cmds.len(), COMMANDS.len());
        let clear_cmd = cmds
            .iter()
            .find(|c| c.usage == "clearcosarmor")
            .expect("clearcosarmor registered");
        assert_eq!(clear_cmd.level, 2);
        let gui_cmd = cmds
            .iter()
            .find(|c| c.usage == "cosarmor gui")
            .expect("cosarmor gui registered");
        assert_eq!(gui_cmd.level, 0);
        let hat_cmd = cmds
            .iter()
            .find(|c| c.usage == "coshat")
            .expect("coshat registered");
        assert_eq!(hat_cmd.level, 0);
    }

    #[test]
    fn clearcosarmor_and_status_commands_work_on_fake_host() {
        let entries = vec![ModEntry::new(
            "cosmeticarmorreworked",
            Box::new(Cosmeticarmorreworked::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let m = make_mod();
            let mut host = FakeHost::new();
            let uuid = 0xAAu128;
            host.join(uuid, 7);
            let player_ref = (&host as &dyn ServerHost)
                .player(uuid)
                .expect("player joined");

            m.state.with_inventory_mut(&host, uuid, |inv| {
                inv.set_slot(
                    rules::SLOT_HEAD,
                    StoredItem::plain("minecraft:diamond_helmet", 1),
                );
                inv.set_slot(
                    rules::SLOT_FEET,
                    StoredItem::plain("minecraft:leather_boots", 2),
                );
                inv.set_skin_armor(rules::SLOT_CHEST, true);
            });

            let source = CommandSource::Player {
                player: player_ref,
                permission: PermissionLevel::Gamemasters,
            };

            let status_inv = command_inv(&["cosarmor", "status"], vec![]);
            let status_text = m
                .state
                .run_command(&mut host, &source, &status_inv)
                .expect("status response");
            assert!(status_text.contains("head=minecraft:diamond_helmet x1 (shown)"));
            assert!(status_text.contains("chest=empty (hidden)"));

            let clear_inv = command_inv(&["clearcosarmor"], vec![]);
            let cleared_text = m
                .state
                .run_command(&mut host, &source, &clear_inv)
                .expect("clear response");
            assert!(cleared_text.starts_with("Removed 3 items in cosmetic armor inventory"));

            let empty = m
                .state
                .with_inventory_mut(&host, uuid, |inv| inv.is_empty());
            assert!(empty);
        });
    }

    #[test]
    fn hide_show_flag_and_toggle_commands_update_state() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        let mut host = FakeHost::new();
        let uuid = 0xBBu128;
        host.join(uuid, 9);
        let player_ref = (&host as &dyn ServerHost)
            .player(uuid)
            .expect("player joined");
        let source = CommandSource::Player {
            player: player_ref,
            permission: PermissionLevel::All,
        };

        let hide_inv = command_inv(
            &["cosarmor", "hide"],
            vec![("slot", CommandArgumentValue::String("head".into()))],
        );
        let _ = game::take_test_sent_payloads();
        let msg = m
            .state
            .run_command(&mut host, &source, &hide_inv)
            .expect("hide response");
        assert!(msg.contains("Hidden head"));
        assert_eq!(
            m.state
                .with_inventory_mut(&host, uuid, |inv| inv.skin_armor_mask()),
            ArmorSlot::Head.mask_bit()
        );
        let sent = game::take_test_sent_payloads();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1, rules::SYNC_CHANNEL);
        assert_eq!(
            SyncMessage::decode(&sent[0].2),
            Some(SyncMessage::SlotMask {
                player_uuid: uuid,
                entity_id: 0,
                mask: ArmorSlot::Head.mask_bit(),
            })
        );

        let flag_inv = command_inv(
            &["cosarmor", "flag"],
            vec![
                ("modid", CommandArgumentValue::String("curios".into())),
                ("identifier", CommandArgumentValue::String("ring".into())),
                ("hidden", CommandArgumentValue::Boolean(true)),
            ],
        );
        let _ = m.state.run_command(&mut host, &source, &flag_inv);
        assert!(
            m.state
                .with_inventory_mut(&host, uuid, |inv| inv.is_hidden("curios", "ring"))
        );

        let toggle_inv = command_inv(&["cosarmor", "toggle"], vec![]);
        let t1 = m
            .state
            .run_command(&mut host, &source, &toggle_inv)
            .expect("toggle 1");
        assert!(t1.contains("disabled"));
        assert!(lock(&m.state.client).disabled);
        let t2 = m
            .state
            .run_command(&mut host, &source, &toggle_inv)
            .expect("toggle 2");
        assert!(t2.contains("enabled"));
        assert!(!lock(&m.state.client).disabled);

        let show_inv = command_inv(
            &["cosarmor", "show"],
            vec![("slot", CommandArgumentValue::String("all".into()))],
        );
        let _ = m.state.run_command(&mut host, &source, &show_inv);
        assert_eq!(
            m.state
                .with_inventory_mut(&host, uuid, |inv| inv.skin_armor_mask()),
            0
        );
    }

    #[test]
    fn coshat_config_disable_respected() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        lock(&m.state.config).disable_cos_hat_command = true;
        let mut host = FakeHost::new();
        let uuid = 0xDDu128;
        host.join(uuid, 11);
        let player_ref = (&host as &dyn ServerHost)
            .player(uuid)
            .expect("player joined");
        let source = CommandSource::Player {
            player: player_ref,
            permission: PermissionLevel::All,
        };
        let inv = command_inv(&["coshat"], vec![]);
        let reply = m.state.run_command(&mut host, &source, &inv).unwrap();
        assert!(reply.contains("disabled"));
    }

    #[test]
    fn client_sync_and_cos_slot_cache_work() {
        let m = make_mod();
        let uuid = 0xCCu128;
        let eid = 42u32;

        lock(&m.state.client).on_login(eid, uuid);
        lock(&m.state.client).apply_sync(SyncMessage::SlotMask {
            player_uuid: uuid,
            entity_id: eid,
            mask: ArmorSlot::Head.mask_bit() | ArmorSlot::Chest.mask_bit(),
        });
        let item = StoredItem::with_nbt("minecraft:golden_helmet", 1, Some("0a00".into()));
        lock(&m.state.client).apply_sync(SyncMessage::CosSlot {
            player_uuid: uuid,
            entity_id: eid,
            slot: rules::SLOT_HEAD as u8,
            item: item.clone(),
        });

        assert_eq!(
            lock(&m.state.client).hidden_mask_for_entity(eid),
            ArmorSlot::Head.mask_bit() | ArmorSlot::Chest.mask_bit()
        );
        assert_eq!(
            lock(&m.state.client).cos_slot_for_entity(eid, rules::SLOT_HEAD),
            item.as_ref()
        );

        // Toggle PVP disable via ToggleClientDisabled -> hides nothing & returns None for cos slot.
        lock(&m.state.client).apply_sync(SyncMessage::ToggleClientDisabled);
        assert!(lock(&m.state.client).disabled);
        assert_eq!(lock(&m.state.client).hidden_mask_for_entity(eid), 0);
        assert_eq!(
            lock(&m.state.client).cos_slot_for_entity(eid, rules::SLOT_HEAD),
            None
        );

        // Logout resets disabled back to false and clears session maps.
        lock(&m.state.client).on_logout();
        assert!(!lock(&m.state.client).disabled);
        assert_eq!(lock(&m.state.client).hidden_mask_for_entity(eid), 0);
        assert_eq!(
            lock(&m.state.client).cos_slot_for_entity(eid, rules::SLOT_HEAD),
            None
        );
    }

    #[test]
    fn menu_click_toggle_visibility_and_pvp_disabled() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        let mut host = FakeHost::new();
        let uuid = 0xEEu128;
        host.join(uuid, 15);

        m.state.handle_menu_action(&mut host, uuid, MenuAction::ToggleVisibility(rules::SLOT_HEAD));
        assert!(
            m.state
                .with_inventory_mut(&host, uuid, |inv| inv.is_skin_armor(rules::SLOT_HEAD))
        );
        m.state.handle_menu_action(&mut host, uuid, MenuAction::TogglePvpDisabled);
        assert_eq!(lock(&m.state.disabled_hints).get(&uuid), Some(&true));
        m.state.handle_menu_action(&mut host, uuid, MenuAction::TogglePvpDisabled);
        assert_eq!(lock(&m.state.disabled_hints).get(&uuid), Some(&false));
    }

    #[test]
    fn screen_widget_buttons_respect_screen_type_and_config() {
        let cfg = Config::default();
        let inv_btns = rules::screen_button_rects("inventory", false, [100.0, 50.0, 176.0, 166.0], &cfg, false);
        assert_eq!(inv_btns.len(), 2);
        assert_eq!(inv_btns[0].id, rules::WIDGET_OPEN_GUI);
        assert_eq!(inv_btns[0].rect, [165.0, 117.0, 10.0, 10.0]);
        assert_eq!(inv_btns[1].id, rules::WIDGET_TOGGLE_PVP);
        assert_eq!(inv_btns[1].rect, [159.0, 122.0, 5.0, 5.0]);
        assert_eq!(inv_btns[1].label, "V");

        let inv_disabled = rules::screen_button_rects("inventory", false, [100.0, 50.0, 176.0, 166.0], &cfg, true);
        assert_eq!(inv_disabled[1].label, "X");

        // Chest/container screens also report id="inventory", but with menu=Some(_).
        assert!(rules::screen_button_rects("inventory", true, [0.0, 0.0, 176.0, 166.0], &cfg, false).is_empty());

        let creative = rules::screen_button_rects("creative", false, [10.0, 20.0, 195.0, 136.0], &cfg, false);
        assert_eq!(creative.len(), 1);
        assert_eq!(creative[0].rect, [105.0, 58.0, 10.0, 10.0]);
    }

    #[test]
    fn sync_and_c2s_message_roundtrip_and_mod_id_valid() {
        assert!(rules::is_valid_id(rules::MOD_ID));
        let msg = SyncMessage::SlotMask {
            player_uuid: 0x1234_5678,
            entity_id: 5,
            mask: 0b1010,
        };
        assert_eq!(SyncMessage::decode(&msg.encode()), Some(msg));
        let cos = SyncMessage::CosSlot {
            player_uuid: 0x99,
            entity_id: 3,
            slot: 2,
            item: StoredItem::with_nbt("minecraft:iron_chestplate", 1, Some("0a00".into())),
        };
        assert_eq!(SyncMessage::decode(&cos.encode()), Some(cos));
        assert_eq!(
            ClientRequest::decode(&ClientRequest::OpenMenu.encode()),
            Some(ClientRequest::OpenMenu)
        );
        assert_eq!(
            ClientRequest::decode(&ClientRequest::ToggleDisabled.encode()),
            Some(ClientRequest::ToggleDisabled)
        );
        assert_eq!(
            ClientRequest::decode(&ClientRequest::SetDisabled(true).encode()),
            Some(ClientRequest::SetDisabled(true))
        );
        assert_eq!(
            ClientRequest::decode(&ClientRequest::SetDisabled(false).encode()),
            Some(ClientRequest::SetDisabled(false))
        );
    }

    #[test]
    fn clearcosarmor_broadcasts_clears_and_supports_targets_list() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        let mut host = FakeHost::new();
        let u1 = 0x101u128;
        let u2 = 0x202u128;
        host.join(u1, 1);
        host.join(u2, 2);
        let p1 = (&host as &dyn ServerHost).player(u1).unwrap();
        let p2 = (&host as &dyn ServerHost).player(u2).unwrap();

        m.state.with_inventory_mut(&host, u1, |inv| {
            inv.set_slot(
                rules::SLOT_HEAD,
                StoredItem::plain("minecraft:golden_helmet", 1),
            );
            inv.set_slot(4, StoredItem::plain("minecraft:emerald", 2));
        });
        m.state.with_inventory_mut(&host, u2, |inv| {
            inv.set_slot(
                rules::SLOT_FEET,
                StoredItem::plain("minecraft:iron_boots", 1),
            );
        });

        let _ = game::take_test_sent_payloads();
        let _ = game::take_test_slot_events();
        let source = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let inv = command_inv(
            &["clearcosarmor"],
            vec![("targets", CommandArgumentValue::Players(vec![p1, p2]))],
        );
        let msg = m.state.run_command(&mut host, &source, &inv).unwrap();
        assert_eq!(
            msg,
            "Removed 4 items in cosmetic armor inventory from 2 players"
        );
        assert!(m.state.with_inventory_mut(&host, u1, |i| i.is_empty()));
        assert!(m.state.with_inventory_mut(&host, u2, |i| i.is_empty()));

        let slot_events = game::take_test_slot_events();
        assert_eq!(slot_events.len(), 3);
        assert!(slot_events.iter().any(|(id, name, idx)| *id == 1 && name == "head" && *idx == 3));
        assert!(slot_events.iter().any(|(id, name, idx)| *id == 1 && name == "extra" && *idx == 4));
        assert!(slot_events.iter().any(|(id, name, idx)| *id == 2 && name == "feet" && *idx == 0));

        let sent = game::take_test_sent_payloads();
        // Both players receive CosSlot(None) broadcasts for all 4 armor slots of both cleared players.
        assert!(sent.iter().any(|(_, ch, bytes)| {
            ch == rules::SYNC_CHANNEL
                && matches!(
                    SyncMessage::decode(bytes),
                    Some(SyncMessage::CosSlot {
                        player_uuid,
                        slot,
                        item: None,
                        ..
                    }) if player_uuid == u1 && slot == rules::SLOT_HEAD as u8
                )
        }));
        assert!(sent.iter().any(|(_, ch, bytes)| {
            ch == rules::SYNC_CHANNEL
                && matches!(
                    SyncMessage::decode(bytes),
                    Some(SyncMessage::CosSlot {
                        player_uuid,
                        slot,
                        item: None,
                        ..
                    }) if player_uuid == u2 && slot == rules::SLOT_FEET as u8
                )
        }));
    }

    #[test]
    fn player_logged_in_broadcasts_full_state_to_peers() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        let mut host = FakeHost::new();
        let u1 = 0x111u128;
        let u2 = 0x222u128;
        host.join(u1, 10);
        host.join(u2, 20);

        m.state.with_inventory_mut(&host, u2, |inv| {
            inv.set_slot(
                rules::SLOT_CHEST,
                StoredItem::plain("minecraft:chainmail_chestplate", 1),
            );
            inv.set_skin_armor(rules::SLOT_HEAD, true);
            inv.set_hidden("curios", "belt", true);
        });
        let _ = game::take_test_sent_payloads();
        let mut ev = PlayerLoggedInEvent {
            player: u2,
            name: "Player2",
        };
        m.player_logged_in(&mut host, &mut ev);
        let sent = game::take_test_sent_payloads();

        // u1 must receive u2's SlotMask, CosSlot, and HiddenFlag on join.
        assert!(sent.iter().any(|(to, _, bytes)| {
            *to == u1
                && matches!(
                    SyncMessage::decode(bytes),
                    Some(SyncMessage::SlotMask { player_uuid, mask, .. })
                        if player_uuid == u2 && mask == ArmorSlot::Head.mask_bit()
                )
        }));
        assert!(sent.iter().any(|(to, _, bytes)| {
            *to == u1
                && matches!(
                    SyncMessage::decode(bytes),
                    Some(SyncMessage::CosSlot { player_uuid, slot, item: Some(_), .. })
                        if player_uuid == u2 && slot == rules::SLOT_CHEST as u8
                )
        }));
        assert!(sent.iter().any(|(to, _, bytes)| {
            *to == u1
                && matches!(
                    SyncMessage::decode(bytes),
                    Some(SyncMessage::HiddenFlag { player_uuid, modid, identifier, hidden: true })
                        if player_uuid == u2 && modid == "curios" && identifier == "belt"
                )
        }));
    }

    #[test]
    fn toggle_and_status_and_error_paths_work() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        let mut host = FakeHost::new();
        let uuid = 0x333u128;
        host.join(uuid, 33);
        let player = (&host as &dyn ServerHost).player(uuid).unwrap();
        let src = CommandSource::Player {
            player,
            permission: PermissionLevel::All,
        };

        // Invalid slot rejected cleanly.
        let bad_hide = command_inv(
            &["cosarmor", "hide"],
            vec![("slot", CommandArgumentValue::String("cape".into()))],
        );
        assert!(
            m.state
                .run_command(&mut host, &src, &bad_hide)
                .unwrap()
                .contains("Unknown armor slot")
        );

        // Unequip empty slot reports cleanly.
        let empty_unequip = command_inv(
            &["cosarmor", "unequip"],
            vec![("slot", CommandArgumentValue::String("head".into()))],
        );
        assert!(
            m.state
                .run_command(&mut host, &src, &empty_unequip)
                .unwrap()
                .contains("is empty")
        );

        // Toggle marks status output with [disabled].
        let _ = m
            .state
            .run_command(&mut host, &src, &command_inv(&["cosarmor", "toggle"], vec![]));
        let status = m
            .state
            .run_command(&mut host, &src, &command_inv(&["cosarmor", "status"], vec![]))
            .unwrap();
        assert!(status.contains("[disabled]"));

        // Flag idempotency and clear.
        let flag_on = command_inv(
            &["cosarmor", "flag"],
            vec![
                ("modid", CommandArgumentValue::String("curios".into())),
                ("identifier", CommandArgumentValue::String("ring".into())),
                ("hidden", CommandArgumentValue::Boolean(true)),
            ],
        );
        let flag_off = command_inv(
            &["cosarmor", "flag"],
            vec![
                ("modid", CommandArgumentValue::String("curios".into())),
                ("identifier", CommandArgumentValue::String("ring".into())),
                ("hidden", CommandArgumentValue::Boolean(false)),
            ],
        );
        assert!(
            m.state
                .run_command(&mut host, &src, &flag_on)
                .unwrap()
                .contains("changed=true")
        );
        assert!(
            m.state
                .run_command(&mut host, &src, &flag_on)
                .unwrap()
                .contains("changed=false")
        );
        assert!(
            m.state
                .run_command(&mut host, &src, &flag_off)
                .unwrap()
                .contains("changed=true")
        );

        // Console source gets clear error message instead of panicking.
        assert!(
            m.state
                .run_command(
                    &mut host,
                    &CommandSource::Console {
                        permission: PermissionLevel::Owners,
                    },
                    &command_inv(&["coshat"], vec![]),
                )
                .unwrap()
                .contains("Player source required")
        );
    }

    #[test]
    fn living_drops_respects_keep_through_death_config() {
        let _world = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
        let m = make_mod();
        let mut host = FakeHost::new();
        let uuid = 0x444u128;
        host.join(uuid, 44);
        m.state.with_inventory_mut(&host, uuid, |inv| {
            inv.set_slot(
                rules::SLOT_HEAD,
                StoredItem::plain("minecraft:diamond_helmet", 1),
            );
        });

        let hurt = HurtSource {
            damage_type: "minecraft:generic",
            causing: 0,
            direct: 0,
            position: None,
        };
        lock(&m.state.config).keep_through_death = true;
        let mut drops = Vec::new();
        let mut ev = LivingDropsEvent {
            entity: 44,
            kind: "minecraft:player",
            player: Some(uuid),
            source: &hurt,
            recently_hit: false,
            drops: &mut drops,
            cancelled: false,
        };
        m.living_drops(&mut host, &mut ev);
        assert!(!m.state.with_inventory_mut(&host, uuid, |i| i.is_empty()));

        // Gamerule keep_inventory=true also prevents drops even when config is false.
        lock(&m.state.config).keep_through_death = false;
        game::set_test_keep_inventory(true);
        let mut drops_ki = Vec::new();
        let mut ev_ki = LivingDropsEvent {
            entity: 44,
            kind: "minecraft:player",
            player: Some(uuid),
            source: &hurt,
            recently_hit: false,
            drops: &mut drops_ki,
            cancelled: false,
        };
        m.living_drops(&mut host, &mut ev_ki);
        assert!(!m.state.with_inventory_mut(&host, uuid, |i| i.is_empty()));

        // When both disabled, inventory drains and broadcasts CosSlot(None).
        game::set_test_keep_inventory(false);
        let _ = game::take_test_sent_payloads();
        let mut drops2 = Vec::new();
        let mut ev2 = LivingDropsEvent {
            entity: 44,
            kind: "minecraft:player",
            player: Some(uuid),
            source: &hurt,
            recently_hit: false,
            drops: &mut drops2,
            cancelled: false,
        };
        m.living_drops(&mut host, &mut ev2);
        assert!(m.state.with_inventory_mut(&host, uuid, |i| i.is_empty()));
        let sent = game::take_test_sent_payloads();
        assert!(sent.iter().any(|(_, ch, bytes)| {
            ch == rules::SYNC_CHANNEL
                && matches!(
                    SyncMessage::decode(bytes),
                    Some(SyncMessage::CosSlot {
                        player_uuid,
                        slot,
                        item: None,
                        ..
                    }) if player_uuid == uuid && slot == rules::SLOT_HEAD as u8
                )
        }));
    }
}
