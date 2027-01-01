//! Thin helpers bridging `rules` and Horizon host traits.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use mod_api::text::{TextClick, TextStyle};
use mod_api::*;

use crate::rules::{
    self, BackupRecord, BackupType, GraveData, LocationData, SavedItem, ServerConfig,
    SpotCandidate, TrackedLocation,
};

/// Current wall-clock time in epoch milliseconds.
pub fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Send a plain chat message to a player.
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    tell_text(host, player, Text::literal(text.into()));
}

/// Send a rich `Text` component chat message to a player.
pub fn tell_text(host: &mut dyn ServerHost, player: u128, text: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, text);
    }
}

/// Send an action-bar message to a player (falls back to chat if action-bar unavailable).
pub fn tell_action_bar(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    let msg = text.into();
    if let Some(p) = host.player(player) {
        if !p.action_bar(host, Text::literal(msg.clone())).is_ok() {
            let _ = p.tell(host, Text::literal(msg));
        }
    }
}

/// Send a plain message back to a command source (player chat or console feedback).
pub fn reply(host: &mut dyn ServerHost, source: &CommandSource, text: impl Into<String>) {
    reply_text(host, source, Text::literal(text.into()));
}

/// Send a rich `Text` component back to a command source (player chat or console feedback).
pub fn reply_text(host: &mut dyn ServerHost, source: &CommandSource, text: Text) {
    match source {
        CommandSource::Player { player, .. } => {
            let _ = player.tell(host, text);
        }
        _ => {
            let _ = host.commands().feedback(text);
        }
    }
}

/// Build a colored, clickable, hoverable text component.
fn styled_link(label: String, color: &str, click: TextClick, hover_label: &str) -> Text {
    let mut hover_style = TextStyle::default();
    hover_style.color = Some("dark_gray".to_owned());
    let hover_text = Text::literal(hover_label).with_style(hover_style);
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    style.click = Some(click);
    style.hover = Some(TextHover::Text(Box::new(hover_text)));
    Text::literal(label).with_style(style)
}

/// Build `message.epitaphs.grave_created` with green styling and clickable teleport coordinates.
pub fn grave_created_text(dimension: &str, pos: [i32; 3]) -> Text {
    let coords = styled_link(
        rules::format_coords(pos),
        "gold",
        TextClick::SuggestCommand(rules::teleport_command(dimension, pos)),
        rules::msg_autofill_command(),
    );
    let mut style = TextStyle::default();
    style.color = Some("green".to_owned());
    Text::literal("Created a grave with your items at ")
        .with_style(style)
        .append(coords)
}

/// Build `message.epitaphs.highlight_info` with a clickable `/epitaphs highlight latest` link.
pub fn highlight_info_text() -> Text {
    let link = styled_link(
        format!("[{}]", rules::highlight_latest_command()),
        "gold",
        TextClick::SuggestCommand(rules::highlight_latest_command().to_owned()),
        rules::msg_autofill_command(),
    );
    Text::literal("Use ")
        .append(link)
        .append(Text::literal(" to find your way back to your grave"))
}

/// Build `command.epitaphs.uuid.result` with a clickable copy-to-clipboard UUID.
pub fn uuid_result_text(player_name: &str, uuid: u128) -> Text {
    let uuid_str = rules::format_uuid_dashed(uuid);
    let link = styled_link(
        uuid_str.clone(),
        "gold",
        TextClick::CopyToClipboard(uuid_str),
        rules::msg_copy_to_clipboard(),
    );
    Text::literal(format!("Player {player_name} has the following uuid ")).append(link)
}

/// Build `command.epitaphs.list.latest` with clickable teleport coordinates.
pub fn list_latest_text(dimension: &str, pos: [i32; 3]) -> Text {
    let coords = styled_link(
        rules::format_coords(pos),
        "gold",
        TextClick::SuggestCommand(rules::teleport_command(dimension, pos)),
        rules::msg_autofill_command(),
    );
    Text::literal("Your latest death was at ")
        .append(coords)
        .append(Text::literal(format!(" in {dimension}")))
}

/// Build a `/epitaphs list` entry line with clickable teleport coordinates.
pub fn list_entry_text(timestamp_ms: i64, dimension: &str, pos: [i32; 3]) -> Text {
    let coords = styled_link(
        rules::format_coords(pos),
        "gold",
        TextClick::SuggestCommand(rules::teleport_command(dimension, pos)),
        rules::msg_autofill_command(),
    );
    Text::literal(format!(" - {timestamp_ms}: "))
        .append(coords)
        .append(Text::literal(format!(" in {dimension}")))
}

/// Build a `/epitaphs files` entry line with a clickable `/epitaphs recover` link.
pub fn file_entry_text(name: &str, kind: BackupType, timestamp_ms: i64, is_uuid: bool, target: &str) -> Text {
    let link = styled_link(
        format!("{name} ({}{timestamp_ms})", kind.prefix()),
        "gold",
        TextClick::SuggestCommand(rules::recover_command(is_uuid, target, timestamp_ms)),
        rules::msg_autofill_command(),
    );
    Text::literal(" - ").append(link)
}

/// Reset a player's visible experience progress and level counters to zero.
pub fn clear_player_xp(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.set_experience_points(host, 0);
    let _ = player.set_experience_levels(host, 0);
}

/// Remove a grave's timestamp from `owner_uuid`'s location history and clear tracking if it matched.
pub fn remove_grave_location(
    host: &mut dyn ServerHost,
    owner_uuid: u128,
    timestamp_ms: i64,
    dim: &str,
    pos: [i32; 3],
) {
    let mut owner_locs = load_locations(host, owner_uuid);
    if owner_locs.remove(timestamp_ms) {
        save_locations(host, owner_uuid, &owner_locs);
    }
    if let Some(tracked) = load_tracked(host, owner_uuid) {
        if tracked.matches(dim, pos) {
            save_tracked(host, owner_uuid, None);
        }
    }
}

/// Check whether `source` has at least `level` command permission.
pub fn source_has_permission(source: &CommandSource, level: u8) -> bool {
    match source.permission() {
        PermissionLevel::All => level == 0,
        PermissionLevel::Moderators => level <= 1,
        PermissionLevel::Gamemasters => level <= 2,
        PermissionLevel::Admins => level <= 3,
        PermissionLevel::Owners => level <= 4,
        _ => false,
    }
}

/// Set a block state by id at `pos`.
pub fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        return false;
    };
    level
        .set_block(
            host,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// Check whether `state` is air or replaceable (or matches the grave block check).
pub fn is_replaceable_state(host: &dyn Host, state: BlockState) -> bool {
    let bs = host.block_states();
    if bs.is_air(state).unwrap_or(false) {
        return true;
    }
    if bs.replaceable(state).unwrap_or(false) {
        return true;
    }
    let name = host.block_state_string(state).unwrap_or_default();
    let base = name.split('[').next().unwrap_or(&name);
    matches!(
        base,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:snow"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:fire"
            | "minecraft:soul_fire"
    )
}

/// Check whether the block at `pos` is an `epitaphs:grave` block.
pub fn is_grave_block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let Some(name) = host.block_state_string(state) else {
        return false;
    };
    let base = name.split('[').next().unwrap_or(&name);
    base == rules::GRAVE_BLOCK_ID
}

/// Read the `keep_inventory` gamerule for `level`.
pub fn is_keep_inventory(host: &dyn Host, level: LevelRef) -> bool {
    matches!(
        level.game_rule(host, "keep_inventory"),
        Ok(Some(GameRuleValue::Bool(true)))
    )
}

/// Check whether `stack` has the `epitaphs:soulbound` or `epitaphs:experience_soulbound` enchantment.
pub fn stack_is_soulbound(stack: &ItemStack) -> bool {
    stack
        .enchantments()
        .iter()
        .any(|(id, level)| *level > 0 && rules::is_soulbound_enchant(id))
}

/// Check whether `stack` has the `epitaphs:experience_soulbound` enchantment.
pub fn stack_is_xp_bound(stack: &ItemStack) -> bool {
    stack
        .enchantments()
        .iter()
        .any(|(id, level)| *level > 0 && rules::is_xp_soulbound_enchant(id))
}

/// Serialize an `ItemStack` to a lossless `SavedItem` via network NBT bytes.
pub fn encode_item(host: &dyn Host, slot: u32, stack: &ItemStack) -> Option<SavedItem> {
    let nbt = stack.to_nbt(host)?;
    let bytes = Tag::Compound(nbt).to_network_bytes().ok()?;
    Some(SavedItem {
        slot,
        nbt_hex: rules::bytes_to_hex(&bytes),
    })
}

/// Deserialize a `SavedItem` back into an `ItemStack`.
pub fn decode_item(host: &dyn Host, saved: &SavedItem) -> Option<ItemStack> {
    let bytes = rules::hex_to_bytes(&saved.nbt_hex)?;
    let (tag, _) = Tag::from_network_bytes(&bytes, None).ok()?;
    let Tag::Compound(compound) = tag else {
        return None;
    };
    ItemStack::from_nbt(host, &compound)
}

/// Find a safe spot for a grave near `origin`, matching `GraveBlock.findSafeSpot`.
///
/// Scans a bounded local box in the same chunk (radius ±3 XZ, ±6 Y) around `origin`
/// because Horizon's `LevelRef` does not expose `ChunkAccess::findBlocks`.
pub fn find_safe_grave_spot(host: &dyn Host, level: LevelRef, origin: [i32; 3]) -> [i32; 3] {
    let (min_y, max_y) = level.height(host).unwrap_or((-64, 320));
    let clamped = [
        origin[0],
        rules::clamp_grave_y(origin[1], min_y, max_y),
        origin[2],
    ];
    let mut candidates = Vec::new();

    for dy in -6..=6 {
        for dx in -3..=3 {
            for dz in -3..=3 {
                let pos = [clamped[0] + dx, clamped[1] + dy, clamped[2] + dz];
                let below = [pos[0], pos[1] - 1, pos[2]];
                let in_bounds = level.in_world_bounds(host, pos).unwrap_or(pos[1] >= min_y && pos[1] < max_y)
                    && level.in_world_bounds(host, below).unwrap_or(below[1] >= min_y && below[1] < max_y);
                if !in_bounds {
                    continue;
                }
                let Some(state) = level.block_state(host, pos) else {
                    continue;
                };
                if !is_replaceable_state(host, state) {
                    continue;
                }
                let below_supported = level
                    .block_state(host, below)
                    .map(|b| !is_replaceable_state(host, b))
                    .unwrap_or(false);
                candidates.push(SpotCandidate {
                    pos,
                    replaceable: true,
                    below_supported,
                    in_bounds: true,
                });
            }
        }
    }

    rules::choose_safe_spot(origin, min_y, max_y, &candidates)
}

/// Write `GraveData` onto the grave block entity at `pos`.
pub fn write_grave_data(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], data: &GraveData) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let mut tag = Compound::new();
    let owner_uuid = rules::format_uuid_dashed(data.owner_uuid);
    tag.insert("uuid".into(), Tag::String(owner_uuid.as_str().into()));
    tag.insert("name".into(), Tag::String(data.owner_name.as_str().into()));
    tag.insert("timestamp".into(), Tag::Long(data.timestamp_ms));
    let ok = be.merge_data(host, tag).unwrap_or(false);
    let _ = be.set_changed(host);
    host.block_entity_sync(pos);
    ok
}

/// Read `GraveData` from the grave block entity at `pos`.
pub fn read_grave_data(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<GraveData> {
    let be = host.block_entity(level, pos)?;
    let nbt = be.data(host)?;
    let uuid_str = match nbt.get(&"uuid".into())? {
        Tag::String(s) => s.to_string_lossy(),
        _ => return None,
    };
    let owner_uuid = rules::parse_uuid_str(&uuid_str)?;
    let owner_name = match nbt.get(&"name".into()) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => "Unknown".to_owned(),
    };
    let timestamp_ms = match nbt.get(&"timestamp".into())? {
        Tag::Long(ts) => *ts,
        Tag::Int(ts) => i64::from(*ts),
        _ => return None,
    };
    Some(GraveData {
        owner_uuid,
        owner_name,
        timestamp_ms,
    })
}

/// Directory holding all persisted backups for a player UUID inside `world_dir`.
pub fn player_backup_dir(host: &dyn ServerHost, uuid: u128) -> Option<PathBuf> {
    let world = host.world_dir()?;
    Some(
        world
            .join("epitaphs")
            .join("players")
            .join(rules::format_uuid_dashed(uuid)),
    )
}

/// Root directory containing all player UUID backup directories.
#[allow(dead_code)]
pub fn players_root_dir(host: &dyn ServerHost) -> Option<PathBuf> {
    Some(host.world_dir()?.join("epitaphs").join("players"))
}

/// Write a `BackupRecord` to disk and prune old snapshots according to `config`.
pub fn save_backup_file(host: &dyn ServerHost, record: &BackupRecord, config: ServerConfig) -> Option<PathBuf> {
    let dir = player_backup_dir(host, record.owner_uuid)?;
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join(record.kind.filename(record.timestamp_ms));
    fs::write(&path, record.encode()).ok()?;

    let cfg = config.normalized();
    if record.kind == BackupType::Save {
        prune_dir(&dir, BackupType::Save, cfg.max_backups);
    } else if record.kind == BackupType::OldDeath {
        prune_dir(&dir, BackupType::OldDeath, cfg.max_old_deaths);
    }
    Some(path)
}

/// List `(BackupType, timestamp_ms, filename)` entries in a player's backup directory, newest first.
pub fn list_backup_files(host: &dyn ServerHost, uuid: u128, filter: BackupType) -> Vec<(BackupType, i64, String)> {
    let Some(dir) = player_backup_dir(host, uuid) else {
        return Vec::new();
    };
    list_backup_files_in_dir(&dir, filter)
}

fn list_backup_files_in_dir(dir: &Path, filter: BackupType) -> Vec<(BackupType, i64, String)> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if let Some((kind, ts)) = BackupType::parse_filename(&name) {
            if kind.matches(filter) {
                entries.push((kind, ts, name));
            }
        }
    }
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    entries
}

/// Read a backup file matching `(uuid, timestamp_ms, filter)`.
pub fn read_backup_file(
    host: &dyn ServerHost,
    uuid: u128,
    timestamp_ms: i64,
    filter: BackupType,
) -> Option<BackupRecord> {
    let dir = player_backup_dir(host, uuid)?;
    let candidates = match filter {
        BackupType::Any => vec![BackupType::Death, BackupType::Save, BackupType::OldDeath],
        other => vec![other],
    };
    for kind in candidates {
        let path = dir.join(kind.filename(timestamp_ms));
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Some(rec) = BackupRecord::decode(&raw) {
                return Some(rec);
            }
        }
    }
    None
}

/// Invalidate an active death backup by renaming `death_<ts>.epb` to `old_<ts>.epb` and pruning.
pub fn invalidate_death_backup(host: &dyn ServerHost, uuid: u128, timestamp_ms: i64, config: ServerConfig) {
    let Some(dir) = player_backup_dir(host, uuid) else {
        return;
    };
    let src = dir.join(BackupType::Death.filename(timestamp_ms));
    let dst = dir.join(BackupType::OldDeath.filename(timestamp_ms));
    if src.exists() {
        let _ = fs::rename(&src, &dst);
    }
    prune_dir(&dir, BackupType::OldDeath, config.normalized().max_old_deaths);
}

fn prune_dir(dir: &Path, kind: BackupType, limit: usize) {
    let entries = list_backup_files_in_dir(dir, kind);
    for name in rules::select_backups_to_prune(&entries, kind, limit) {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// Restore a player's saved items and XP. Overflow items are spawned at the player's position.
///
/// When `clear_existing` is true (used by `/epitaphs reset`), the player's inventory and XP are
/// cleared before applying the backup.
pub fn restore_record_to_player(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    record: &BackupRecord,
    clear_existing: bool,
) -> bool {
    let Some(player) = host.player(player_uuid) else {
        return false;
    };
    let dim = player
        .dimension(host)
        .map(|d| d.to_string())
        .unwrap_or_else(|| host.dimension().to_owned());
    let level = host.level(&dim);
    let drop_pos = player
        .entity()
        .position(host)
        .unwrap_or([0.0, 64.0, 0.0]);

    if clear_existing {
        let _ = player.take_inventory(host);
        clear_player_xp(host, player);
    }

    let mut overflow: Vec<ItemStack> = Vec::new();
    for saved in &record.items {
        let Some(stack) = decode_item(host, saved) else {
            continue;
        };
        let existing = player
            .inventory_slots(host)
            .and_then(|slots| slots.into_iter().find(|(s, _)| *s == saved.slot))
            .map(|(_, st)| st);
        if existing.is_none() {
            if player.set_inventory_slot(host, saved.slot, Some(stack.clone())).is_err() {
                overflow.push(stack);
            }
        } else {
            overflow.push(stack);
        }
    }

    // Place overflow into any free main inventory slot before dropping on the ground.
    if !overflow.is_empty() {
        let used: std::collections::HashSet<u32> = player
            .inventory_slots(host)
            .unwrap_or_default()
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        let mut free = (0u32..36).filter(|s| !used.contains(s));
        for stack in overflow {
            if let Some(slot) = free.next() {
                if player.set_inventory_slot(host, slot, Some(stack.clone())).is_ok() {
                    continue;
                }
            }
            if let Some(lvl) = level {
                let _ = lvl.spawn_item(host, drop_pos[0], drop_pos[1], drop_pos[2], stack, 0);
            }
        }
    }

    if record.total_xp > 0 {
        let _ = player.give_experience_points(host, record.total_xp as u32);
    }
    true
}

/// Drop all items from a `BackupRecord` at `pos` in `level`.
pub fn drop_record_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], record: &BackupRecord) {
    let x = f64::from(pos[0]) + 0.5;
    let y = f64::from(pos[1]) + 0.5;
    let z = f64::from(pos[2]) + 0.5;
    for saved in &record.items {
        if let Some(stack) = decode_item(host, saved) {
            let _ = level.spawn_item(host, x, y, z, stack, 10);
        }
    }
}

/// Play Epitaphs' grave claim sound (`minecraft:entity.item.pickup`, volume `0.4`).
pub fn play_claim_sound(host: &mut dyn ServerHost, player: u128) {
    if let Some(p) = host.player(player) {
        let _ = p.play_sound(host, "minecraft:entity.item.pickup", SoundSource::Players, 0.4, 1.5);
    }
}

/// Read a string key from a player's `persistent_data`.
pub fn get_player_string(host: &dyn Host, player: u128, key: &str) -> Option<String> {
    let p = host.player(player)?;
    let nbt = p.persistent_data(host)?;
    match nbt.get(&key.into())? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Write a string key into a player's `persistent_data`.
pub fn set_player_string(host: &mut dyn ServerHost, player: u128, key: &str, val: Option<&str>) {
    let Some(p) = host.player(player) else {
        return;
    };
    let mut nbt = p.persistent_data(host).unwrap_or_default();
    let jkey = key.into();
    match val {
        Some(v) => {
            nbt.insert(jkey, Tag::String(v.into()));
        }
        None => {
            nbt.remove(&jkey);
        }
    }
    let _ = p.set_persistent_data(host, nbt);
}

/// Read a bool key from a player's `persistent_data`.
pub fn get_player_bool(host: &dyn Host, player: u128, key: &str) -> bool {
    let Some(p) = host.player(player) else {
        return false;
    };
    let Some(nbt) = p.persistent_data(host) else {
        return false;
    };
    matches!(nbt.get(&key.into()), Some(Tag::Byte(1)))
}

/// Write a bool key into a player's `persistent_data`.
pub fn set_player_bool(host: &mut dyn ServerHost, player: u128, key: &str, val: bool) {
    let Some(p) = host.player(player) else {
        return;
    };
    let mut nbt = p.persistent_data(host).unwrap_or_default();
    nbt.insert(key.into(), Tag::Byte(i8::from(val)));
    let _ = p.set_persistent_data(host, nbt);
}

/// Load a player's `LocationData` from `persistent_data`.
pub fn load_locations(host: &dyn Host, player: u128) -> LocationData {
    get_player_string(host, player, rules::KEY_LOCATIONS)
        .map(|raw| LocationData::decode(&raw))
        .unwrap_or_default()
}

/// Save a player's `LocationData` to `persistent_data`.
pub fn save_locations(host: &mut dyn ServerHost, player: u128, data: &LocationData) {
    if data.is_empty() {
        set_player_string(host, player, rules::KEY_LOCATIONS, None);
    } else {
        let encoded = data.encode();
        set_player_string(host, player, rules::KEY_LOCATIONS, Some(&encoded));
    }
}

/// Load a player's active `TrackedLocation` from `persistent_data`.
pub fn load_tracked(host: &dyn Host, player: u128) -> Option<TrackedLocation> {
    get_player_string(host, player, rules::KEY_TRACKED)
        .and_then(|raw| TrackedLocation::decode(&raw))
}

/// Save or clear a player's active `TrackedLocation` in `persistent_data`.
pub fn save_tracked(host: &mut dyn ServerHost, player: u128, tracked: Option<&TrackedLocation>) {
    match tracked {
        Some(t) => {
            let encoded = t.encode();
            set_player_string(host, player, rules::KEY_TRACKED, Some(&encoded));
        }
        None => set_player_string(host, player, rules::KEY_TRACKED, None),
    }
}

/// Return the player currently executing the active hook (if any) and whether they are in Creative mode.
pub fn acting_player_is_creative(host: &dyn ServerHost) -> (Option<PlayerRef>, bool) {
    let acting = host.players().acting_player();
    let is_creative = acting
        .and_then(|p| p.game_mode(host))
        .is_some_and(|m| m == GameMode::Creative);
    (acting, is_creative)
}

/// Collect all online players via `ServerHost::players().server_players()`, falling back to
/// standard dimension scans when `server_players()` is empty.
pub fn all_online_players(host: &dyn ServerHost) -> Vec<PlayerRef> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for p in host.players().server_players() {
        if seen.insert(p.uuid()) {
            out.push(p);
        }
    }
    if !out.is_empty() {
        return out;
    }
    for dim in ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end", host.dimension()] {
        let Some(level) = host.level(dim) else {
            continue;
        };
        let Some(players) = level.online_players(host) else {
            continue;
        };
        for p in players {
            if seen.insert(p.uuid()) {
                out.push(p);
            }
        }
    }
    out
}

/// Find an online player by exact name (case-insensitive).
pub fn find_online_player_by_name(host: &dyn ServerHost, name: &str) -> Option<PlayerRef> {
    all_online_players(host).into_iter().find(|p| {
        p.name(host)
            .map(|n| n.eq_ignore_ascii_case(name))
            .unwrap_or(false)
    })
}

/// Snapshot a player's full current inventory and total experience into a `BackupRecord`.
pub fn snapshot_player(
    host: &dyn Host,
    player: PlayerRef,
    timestamp_ms: i64,
    kind: BackupType,
) -> Option<BackupRecord> {
    let uuid = player.uuid();
    let name = player.name(host).unwrap_or_else(|| "Unknown".to_owned());
    let dimension = player
        .dimension(host)
        .map(|d| d.to_string())
        .unwrap_or_else(|| host.dimension().to_owned());
    let pos = player.entity().block_position(host).unwrap_or([0, 64, 0]);
    let total_xp = player.experience(host).map(|e| e.total).unwrap_or(0);
    let items: Vec<SavedItem> = player
        .inventory_slots(host)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(slot, stack)| encode_item(host, slot, &stack))
        .collect();
    Some(BackupRecord {
        owner_uuid: uuid,
        owner_name: name,
        timestamp_ms,
        kind,
        dimension,
        pos,
        total_xp,
        items,
    })
}
