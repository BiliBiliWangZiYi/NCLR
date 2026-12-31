//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules::{
    self, CoilSettings, CoilTier, Config, FilterEntry, MagnetKind, MagnetSettings,
    ALLOW_MACHINE_REMOTE_MOVEMENT, COMP_ACTIVE, COMP_GLINT, COMP_SETTINGS, FILTER_SLOTS,
    PREVENT_REMOTE_MOVEMENT, TOGGLE_SOUND, TOGGLE_SOUND_VOLUME,
};
use mod_api::*;

/// Generic NBT data component handle matching Horizon's dynamic component access.
pub struct Nbt(pub &'static str);

impl Component for Nbt {
    type Value = Tag;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// Helper to read a string field from an NBT compound.
pub fn nbt_string(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Helper to read an int field from an NBT compound.
pub fn nbt_int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(i32::from(*v)),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// Helper to read a boolean field from an NBT compound.
pub fn nbt_bool(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(v)) => Some(*v != 0),
        Some(Tag::Int(v)) => Some(*v != 0),
        _ => None,
    }
}

/// Return a stack's namespaced item ID.
pub fn stack_item_id(host: &dyn Host, stack: &ItemStack) -> String {
    stack.item().id(host)
}

/// Return a `MagnetKind` if `stack` is a Basic or Advanced Magnet.
pub fn magnet_kind(host: &dyn Host, stack: &ItemStack) -> Option<MagnetKind> {
    MagnetKind::from_item_id(&stack_item_id(host, stack))
}

/// Return whether a magnet stack is currently active.
pub fn is_magnet_active(stack: &ItemStack) -> bool {
    let Some(Tag::Compound(data)) = stack.get(&Nbt("minecraft:custom_data")) else {
        return false;
    };
    nbt_bool(&data, COMP_ACTIVE).unwrap_or(false)
}

/// Set a magnet stack's active state and enchantment glint override.
pub fn set_magnet_active(stack: &mut ItemStack, active: bool) {
    let mut data = match stack.get(&Nbt("minecraft:custom_data")) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    data.insert(COMP_ACTIVE.into(), Tag::Byte(i8::from(active)));
    let _ = stack.set(&Nbt("minecraft:custom_data"), Tag::Compound(data));
    let _ = stack.set(&Nbt(COMP_GLINT), Tag::Byte(i8::from(active)));
}

/// Read `MagnetSettings` from a magnet stack's `minecraft:custom_data`.
pub fn read_magnet_settings(stack: &ItemStack, cfg: &Config) -> MagnetSettings {
    let mut settings = MagnetSettings::with_config(cfg);
    let Some(Tag::Compound(custom)) = stack.get(&Nbt("minecraft:custom_data")) else {
        return settings;
    };
    let Some(Tag::Compound(c)) = custom.get(&COMP_SETTINGS.into()) else {
        return settings;
    };
    if let Some(v) = nbt_bool(c, "collectItems") {
        settings.collect_items = v;
    }
    if let Some(v) = nbt_int(c, "itemRange") {
        settings.set_item_range(v, cfg);
    }
    if let Some(v) = nbt_bool(c, "collectXp") {
        settings.collect_xp = v;
    }
    if let Some(v) = nbt_int(c, "xpRange") {
        settings.set_xp_range(v, cfg);
    }
    if let Some(v) = nbt_bool(c, "whitelist") {
        settings.is_whitelist = v;
    }
    if let Some(v) = nbt_bool(c, "filterDurability") {
        settings.is_filter_durability = v;
    }
    for i in 0..FILTER_SLOTS {
        let key = format!("filter{i}");
        if let Some(raw) = nbt_string(c, &key) {
            settings.item_filter[i] = FilterEntry::decode(&raw);
        }
    }
    settings
}

/// Write `MagnetSettings` into a magnet stack's `minecraft:custom_data`.
pub fn write_magnet_settings(stack: &mut ItemStack, settings: &MagnetSettings) {
    let mut custom = match stack.get(&Nbt("minecraft:custom_data")) {
        Some(Tag::Compound(c)) => c,
        _ => Compound::new(),
    };
    let mut c = Compound::new();
    c.insert("collectItems".into(), Tag::Byte(i8::from(settings.collect_items)));
    c.insert("itemRange".into(), Tag::Int(settings.item_range));
    c.insert("collectXp".into(), Tag::Byte(i8::from(settings.collect_xp)));
    c.insert("xpRange".into(), Tag::Int(settings.xp_range));
    c.insert("whitelist".into(), Tag::Byte(i8::from(settings.is_whitelist)));
    c.insert("filterDurability".into(), Tag::Byte(i8::from(settings.is_filter_durability)));
    for i in 0..FILTER_SLOTS {
        if let Some(entry) = &settings.item_filter[i] {
            let key = format!("filter{i}");
            let val = entry.encode();
            c.insert(key.as_str().into(), Tag::String(val.as_str().into()));
        }
    }
    custom.insert(COMP_SETTINGS.into(), Tag::Compound(c));
    let _ = stack.set(&Nbt("minecraft:custom_data"), Tag::Compound(custom));
}

/// Read `CoilSettings` from a Demagnetization Coil block entity's NBT compound.
/// Keys match `DemagnetizationCoilBlockEntity.writeData/readData`.
pub fn read_coil_settings(tier: CoilTier, nbt: &Compound, cfg: &Config) -> CoilSettings {
    let mut s = CoilSettings::new(tier, cfg);
    if let Some(v) = nbt_int(nbt, "rangeX") {
        s.set_range_x(v, cfg);
    }
    if let Some(v) = nbt_int(nbt, "rangeY") {
        s.set_range_y(v, cfg);
    }
    if let Some(v) = nbt_int(nbt, "rangeZ") {
        s.set_range_z(v, cfg);
    }
    if let Some(v) = nbt_bool(nbt, "filterWhitelist") {
        s.filter_whitelist = v;
    }
    if let Some(v) = nbt_bool(nbt, "filterDurability") {
        s.filter_durability = v;
    }
    if let Some(v) = nbt_bool(nbt, "showRange") {
        s.show_range = v;
    }
    for i in 0..FILTER_SLOTS {
        let key = format!("filter{i}");
        if let Some(raw) = nbt_string(nbt, &key) {
            s.filter[i] = FilterEntry::decode(&raw);
        }
    }
    s
}

/// Write `CoilSettings` into a Demagnetization Coil block entity's NBT compound.
pub fn write_coil_settings(settings: &CoilSettings, nbt: &mut Compound) {
    nbt.insert("rangeX".into(), Tag::Int(settings.range_x));
    nbt.insert("rangeY".into(), Tag::Int(settings.range_y));
    nbt.insert("rangeZ".into(), Tag::Int(settings.range_z));
    nbt.insert("filterWhitelist".into(), Tag::Byte(i8::from(settings.filter_whitelist)));
    nbt.insert("filterDurability".into(), Tag::Byte(i8::from(settings.filter_durability)));
    nbt.insert("showRange".into(), Tag::Byte(i8::from(settings.show_range)));
    for i in 0..FILTER_SLOTS {
        let key = format!("filter{i}");
        if let Some(entry) = &settings.filter[i] {
            let val = entry.encode();
            nbt.insert(key.as_str().into(), Tag::String(val.as_str().into()));
        } else {
            nbt.remove(&key.as_str().into());
        }
    }
}

/// Build a pure `FilterEntry` from an `ItemStack`.
pub fn filter_entry_from_stack(host: &dyn Host, stack: &ItemStack) -> FilterEntry {
    let item_id = stack_item_id(host, stack);
    let damage = stack.damage();
    let comp_key = if damage != 0 {
        Some(format!("dmg:{damage}"))
    } else if let Some(comps) = stack.components() {
        let nbt = comps.as_nbt();
        if nbt.is_empty() {
            None
        } else {
            Some(format!("{nbt:?}"))
        }
    } else {
        None
    };
    FilterEntry {
        item_id,
        components_key: comp_key,
    }
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Send an action-bar message to a player.
pub fn action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::literal(text.into()));
    }
}

/// Play the bell toggle sound at the player's position.
pub fn play_toggle_sound(host: &mut dyn ServerHost, player: u128, now_active: bool, cfg: &Config) {
    if !cfg.play_toggle_sound {
        return;
    }
    let Some(p) = host.player(player) else { return };
    let Some(pos) = p.entity().position(&*host) else { return };
    let dim = host.dimension();
    let Some(level) = host.level(dim) else { return };
    let pitch = rules::toggle_pitch(now_active);
    let _ = level.play_sound(host, TOGGLE_SOUND, pos, SoundSource::Players, TOGGLE_SOUND_VOLUME, pitch);
}

/// Returns `true` if `player` is currently in Spectator mode.
pub fn is_spectator(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.game_mode(host))
        .is_some_and(|gm| matches!(gm, GameMode::Spectator))
}

/// Returns `true` if `player` is holding shift/sneak.
pub fn is_sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player)
        .and_then(|p| p.entity().is_shift_key_down(host))
        == Some(true)
}

/// Returns `true` if `entity` is marked with `PreventRemoteMovement` (by tag or persistent NBT).
pub fn has_prevent_remote_movement(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    if entity
        .tags(&*host)
        .is_some_and(|tags| tags.iter().any(|t| t == PREVENT_REMOTE_MOVEMENT))
    {
        return true;
    }
    if let Some(nbt) = entity.nbt(host) {
        if nbt_bool(&nbt, PREVENT_REMOTE_MOVEMENT) == Some(true) {
            return true;
        }
        if let Some(Tag::Compound(pd)) = nbt.get(&"NeoForgeData".into())
            && nbt_bool(pd, PREVENT_REMOTE_MOVEMENT) == Some(true)
        {
            return true;
        }
    }
    false
}

/// Mark an item entity as demagnetized so magnets skip pulling it.
pub fn mark_demagnetized(host: &mut dyn ServerHost, entity: EntityRef) {
    let _ = entity.add_tag(host, PREVENT_REMOTE_MOVEMENT);
    let _ = entity.add_tag(host, ALLOW_MACHINE_REMOTE_MOVEMENT);
    let mut patch = Compound::new();
    patch.insert(PREVENT_REMOTE_MOVEMENT.into(), Tag::Byte(1));
    patch.insert(ALLOW_MACHINE_REMOTE_MOVEMENT.into(), Tag::Byte(1));
    let _ = entity.merge_nbt(host, patch);
}

/// Insert `stack` into `player`'s inventory via `ENTITY_ITEMS` capability. Returns leftover.
pub fn give_stack(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> Option<ItemStack> {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return Some(stack);
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return Some(stack);
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let went = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    resource.to_stack(count - went.min(count))
}

/// Find a magnet in `player`'s inventory: main hand -> offhand -> hotbar/inventory.
/// Returns `(inventory_slot_id, stack, kind)`.
pub fn find_player_magnet(host: &mut dyn ServerHost, player: u128) -> Option<(i32, ItemStack, MagnetKind)> {
    let p = host.player(player)?;
    let selected = p.selected_slot(&*host).map(|s| s as i32);

    let check_slot = |host: &mut dyn ServerHost, slot: i32| -> Option<(i32, ItemStack, MagnetKind)> {
        let stack = ItemPlace::PlayerSlot { player, slot }.stack(host)?;
        let kind = magnet_kind(&*host, &stack)?;
        Some((slot, stack, kind))
    };

    // 1. Main hand
    if let Some(sel) = selected
        && let Some(found) = check_slot(host, sel)
    {
        return Some(found);
    }
    // 2. Offhand (-106 in PlayerSlot / Inventory.tick)
    if let Some(found) = check_slot(host, -106) {
        return Some(found);
    }
    // 3. Hotbar + main inventory (0..36)
    for slot in 0..36 {
        if selected == Some(slot) {
            continue;
        }
        if let Some(found) = check_slot(host, slot) {
            return Some(found);
        }
    }
    None
}

/// Edit a player's stack in place via `ItemPlace::PlayerSlot` inside a transaction.
pub fn edit_player_slot(
    host: &mut dyn ServerHost,
    player: u128,
    slot: i32,
    edit: impl FnOnce(&mut ItemStack),
) -> bool {
    let place = ItemPlace::PlayerSlot { player, slot };
    let mut edit = Some(edit);
    host.transaction(|host, tx| {
        Ok::<bool, ()>(place.edit(host, tx, |stack| {
            if let Some(f) = edit.take() {
                f(stack);
            }
        }))
    })
    .unwrap_or(false)
}

/// Toggle a magnet in `slot` for `player`, playing the bell ding and showing the action-bar msg.
/// Returns the new active state.
pub fn toggle_magnet(
    host: &mut dyn ServerHost,
    player: u128,
    slot: i32,
    current: &ItemStack,
    cfg: &Config,
) -> bool {
    let now_active = !is_magnet_active(current);
    let _ = edit_player_slot(host, player, slot, |stack| {
        set_magnet_active(stack, now_active);
    });
    if cfg.show_toggle_message {
        action_bar(host, player, rules::toggle_message(now_active));
    }
    play_toggle_sound(host, player, now_active, cfg);
    now_active
}

/// Extract an XP orb's point value from its entity NBT (`Value` short/int tag).
pub fn xp_orb_value(host: &mut dyn ServerHost, entity: EntityRef) -> i32 {
    let Some(nbt) = entity.nbt(host) else {
        return 0;
    };
    nbt_int(&nbt, "Value").unwrap_or(0)
}
