//! Thin helpers bridging pure `rules` types and Horizon host traits.

use crate::rules::{self, ArmorSlot, Config, CosArmorInventory, StoredItem};
use mod_api::*;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Resolve a stack's item identifier string (`minecraft:diamond_helmet`).
pub fn item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Resolve an `ItemKey` by namespaced id.
pub fn item_key(host: &dyn Host, id: &str) -> Option<ItemKey> {
    #[cfg(test)]
    {
        let _ = (host, id);
        None
    }
    #[cfg(not(test))]
    {
        host.item_keys().into_iter().find(|k| k.id(host) == id)
    }
}

/// Resolve an item stack's `minecraft:equippable` slot name (`head`, `chest`, `legs`, `feet`, ...).
pub fn equippable_slot(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    ItemResource::of(stack).equippable_slot(host)
}

/// Convert a Horizon `ItemStack` into a pure-Rust `StoredItem`, preserving full saved NBT/components.
pub fn stack_to_stored(host: &dyn Host, stack: &ItemStack) -> Option<StoredItem> {
    let id = item_id(host, stack);
    let nbt_hex = stack
        .to_saved_nbt(host)
        .and_then(|compound| Tag::Compound(compound).to_network_bytes().ok())
        .map(|bytes| rules::hex_encode(&bytes));
    StoredItem::with_nbt(id, stack.count(), nbt_hex)
}

/// Reconstruct a Horizon `ItemStack` from a `StoredItem`, restoring saved NBT/components when present.
pub fn stored_to_stack(host: &dyn Host, item: &StoredItem) -> Option<ItemStack> {
    if let Some(hex) = &item.nbt_hex {
        if let Some(bytes) = rules::hex_decode(hex) {
            if let Ok((Tag::Compound(compound), _)) = Tag::from_network_bytes(&bytes, None) {
                if let Some(mut stack) = ItemStack::from_saved_nbt(host, &compound) {
                    if stack.count() != item.count {
                        let _ = stack.set_count(item.count);
                    }
                    return Some(stack);
                }
            }
        }
    }
    let key = item_key(host, &item.id)?;
    ItemStack::new(key, item.count)
}

/// Build a clean-room icon stack for the cosmetic armor chest menu.
fn menu_icon(host: &dyn Host, id: &str, name: &str, lore_lines: &[&str]) -> Option<ItemStack> {
    let key = item_key(host, id)?;
    let mut stack = ItemStack::new(key, 1)?;
    let lore: Vec<Text> = lore_lines.iter().map(|s| Text::literal(*s)).collect();
    let _ = stack.set_display(host, Some(&Text::literal(name)), &lore);
    Some(stack)
}

/// Build the 9 slots of the cosmetic armor chest menu:
/// - `0..4`: Feet, Legs, Chest, Head cosmetic stacks (empty when unequipped)
/// - `4..8`: Per-slot skin-armor visibility toggle buttons (`lime_dye` = shown, `gray_dye` = hidden)
/// - `8`: PVP disable toggle button (`shield` = active, `barrier` = disabled)
pub fn build_menu_items(
    host: &dyn Host,
    inv: &CosArmorInventory,
    disabled_hint: bool,
) -> Vec<Option<ItemStack>> {
    let mut items = Vec::with_capacity(rules::MENU_SLOTS);
    for slot in ArmorSlot::ALL {
        let stack = inv
            .get_slot(slot.index())
            .and_then(|s| stored_to_stack(host, s));
        items.push(stack);
    }
    for slot in ArmorSlot::ALL {
        let hidden = inv.is_skin_armor(slot.index());
        let label = match slot {
            ArmorSlot::Feet => "Feet",
            ArmorSlot::Legs => "Legs",
            ArmorSlot::Chest => "Chest",
            ArmorSlot::Head => "Head",
        };
        let (icon_id, title, hint) = if hidden {
            (
                "minecraft:gray_dye",
                format!("{label}: Hidden (Skin)"),
                "Click to show armor",
            )
        } else {
            (
                "minecraft:lime_dye",
                format!("{label}: Shown"),
                "Click to hide armor & show skin",
            )
        };
        items.push(menu_icon(
            host,
            icon_id,
            &title,
            &[
                hint,
                "Left-click 0-3 swaps hand",
                "Right-click 0-3 toggles; Shift-click unequips",
            ],
        ));
    }
    let pvp_item = if disabled_hint {
        menu_icon(
            host,
            "minecraft:barrier",
            "Cosmetic Armor: OFF (PVP)",
            &["Click to enable locally"],
        )
    } else {
        menu_icon(
            host,
            "minecraft:shield",
            "Cosmetic Armor: ON",
            &["Click to disable locally (PVP)"],
        )
    };
    items.push(pvp_item);
    items
}

/// Read the server `minecraft:keep_inventory` gamerule (defaults to `false` if unavailable).
pub fn keep_inventory_enabled(host: &dyn ServerHost) -> bool {
    #[cfg(test)]
    {
        let _ = host;
        TEST_KEEP_INVENTORY.with(|c| c.get())
    }
    #[cfg(not(test))]
    {
        match host.game_rule("minecraft:keep_inventory") {
            Ok(GameRuleValue::Bool(v)) => v,
            _ => match host.game_rule("keep_inventory") {
                Ok(GameRuleValue::Bool(v)) => v,
                _ => false,
            },
        }
    }
}

/// Read an entity's world position (defaults to `[0.0, 64.0, 0.0]` under `cfg(test)`).
pub fn entity_position(host: &dyn ServerHost, entity: EntityRef) -> [f64; 3] {
    #[cfg(test)]
    {
        let _ = (host, entity);
        [0.0, 64.0, 0.0]
    }
    #[cfg(not(test))]
    {
        entity.position_at(host, 1.0).unwrap_or([0.0, 64.0, 0.0])
    }
}

/// Emit `mod_slot_changed` for a cosmetic armor slot (captured under `cfg(test)`).
#[allow(clippy::too_many_arguments)]
pub fn notify_mod_slot_changed(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    slot_name: &str,
    slot_idx: usize,
    old_stack: Option<ItemStack>,
    new_stack: Option<ItemStack>,
) {
    #[cfg(test)]
    {
        let _ = (host, old_stack, new_stack);
        TEST_SLOT_EVENTS.with(|q| {
            q.borrow_mut()
                .push((entity.id(), slot_name.to_owned(), slot_idx));
        });
    }
    #[cfg(not(test))]
    {
        host.mod_slot_changed(
            entity,
            slot_name,
            slot_idx,
            true,
            old_stack,
            new_stack,
            rules::MOD_ID,
        );
    }
}

#[cfg(test)]
thread_local! {
    static TEST_KEEP_INVENTORY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TEST_SLOT_EVENTS: std::cell::RefCell<Vec<(u32, String, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub fn take_test_slot_events() -> Vec<(u32, String, usize)> {
    TEST_SLOT_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

#[cfg(test)]
pub fn set_test_keep_inventory(v: bool) {
    TEST_KEEP_INVENTORY.with(|c| c.set(v));
}

/// Optional per-world config file path (`<world_dir>/cosmeticarmorreworked/config.txt`).
fn config_path(host: &dyn ServerHost) -> Option<PathBuf> {
    Some(host.world_dir()?.join(rules::MOD_ID).join("config.txt"))
}

/// Load config from `<world_dir>/cosmeticarmorreworked/config.txt`, or return `Config::default()`.
pub fn load_config(host: &dyn ServerHost) -> Config {
    let Some(path) = config_path(host) else {
        return Config::default();
    };
    match fs::read_to_string(path) {
        Ok(text) => Config::decode(&text),
        Err(_) => Config::default(),
    }
}

/// Per-player persistence file path inside the world folder.
fn storage_path(host: &dyn ServerHost, uuid: u128) -> Option<PathBuf> {
    Some(
        host.world_dir()?
            .join(rules::MOD_ID)
            .join(format!("{uuid:032x}.txt")),
    )
}

/// Load a player's cosmetic armor inventory from disk; returns an empty inventory if missing.
pub fn load_inventory(host: &dyn ServerHost, uuid: u128) -> CosArmorInventory {
    let Some(path) = storage_path(host, uuid) else {
        return CosArmorInventory::new();
    };
    match fs::read_to_string(path) {
        Ok(text) => CosArmorInventory::decode(&text),
        Err(_) => CosArmorInventory::new(),
    }
}

/// Atomically persist a player's cosmetic armor inventory to disk (temp file + rename).
pub fn save_inventory(host: &dyn ServerHost, uuid: u128, inv: &CosArmorInventory) -> bool {
    let Some(path) = storage_path(host, uuid) else {
        return false;
    };
    if let Some(dir) = path.parent() {
        if fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    let tmp = path.with_extension("txt.tmp");
    let encoded = inv.encode();
    fs::write(&tmp, encoded)
        .and_then(|()| fs::rename(&tmp, &path))
        .is_ok()
}

#[cfg(test)]
thread_local! {
    static TEST_SENT: std::cell::RefCell<Vec<(u128, String, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub fn take_test_sent_payloads() -> Vec<(u128, String, Vec<u8>)> {
    TEST_SENT.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

/// Send a clientbound payload to one player.
/// Under `cfg(test)`, captures payloads because `FakeHost` leaves payload sends `unimplemented!`.
pub fn send_payload_to_player(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    channel: &PayloadId,
    bytes: Vec<u8>,
) {
    #[cfg(test)]
    {
        let _ = host;
        TEST_SENT.with(|q| q.borrow_mut().push((player.uuid(), channel.0.clone(), bytes)));
    }
    #[cfg(not(test))]
    {
        let _ = player.send_payload(host, channel, PayloadBytes(bytes));
    }
}

/// Broadcast a clientbound payload to all online players in one batched call.
/// Under `cfg(test)`, captures payloads because `FakeHost` leaves payload sends `unimplemented!`.
pub fn broadcast_payload(host: &mut dyn ServerHost, channel: &PayloadId, bytes: Vec<u8>) {
    let players = host.players().server_players();
    if players.is_empty() {
        return;
    }
    #[cfg(test)]
    {
        TEST_SENT.with(|q| {
            let mut v = q.borrow_mut();
            for p in &players {
                v.push((p.uuid(), channel.0.clone(), bytes.clone()));
            }
        });
    }
    #[cfg(not(test))]
    {
        let _ = host.send_payload_to_players(&players, channel, PayloadBytes(bytes));
    }
}
