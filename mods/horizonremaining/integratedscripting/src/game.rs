//! Thin helpers bridging IntegratedScripting rules and Horizon host traits.

use crate::rules::{
    COMPONENT_DISK_ID, DISKS_SUBDIR, NBT_EXPOSED_DISK_ID, NO_DISK, ScriptingData, ScriptingNetwork,
    TYPINGS_FILENAME, WORLD_DIR_NAME, generate_typescript_typings, is_valid_script_path,
};
use mod_api::*;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// An integer data component read/written as `Tag::Int`.
pub struct IntComponent(pub &'static str);

impl Component for IntComponent {
    type Value = i32;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<i32> {
        match value {
            Tag::Int(v) => Some(*v),
            Tag::Short(v) => Some(i32::from(*v)),
            Tag::Byte(v) => Some(i32::from(*v)),
            _ => None,
        }
    }

    fn encode(&self, value: i32) -> Tag {
        Tag::Int(value)
    }
}

/// Reads the `integratedscripting:disk_id` component from a Scripting Disk stack.
pub fn get_disk_id(stack: &ItemStack) -> i32 {
    stack.get(&IntComponent(COMPONENT_DISK_ID)).unwrap_or(NO_DISK)
}

/// Sets the `integratedscripting:disk_id` component on a Scripting Disk stack.
pub fn set_disk_id(stack: &mut ItemStack, disk_id: i32) {
    let _ = stack.set(&IntComponent(COMPONENT_DISK_ID), disk_id);
}

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Returns the world's `integratedscripting/` directory (matching `ScriptingData.LEVEL_RESOURCE`).
pub fn scripting_dir(host: &dyn ServerHost) -> Option<PathBuf> {
    Some(host.world_dir()?.join(WORLD_DIR_NAME))
}

/// Creates a plain stack of `item_id` with `count`.
pub fn make_stack(host: &dyn Host, item_id: &str, count: u32) -> Option<ItemStack> {
    let key = host.item_keys().into_iter().find(|k| k.id(host) == item_id)?;
    ItemStack::new(key, count)
}

/// Returns a block's resource ID string at `pos`.
pub fn block_id_at(host: &dyn Host, dimension: &str, pos: [i32; 3]) -> Option<String> {
    let level = host.level(dimension)?;
    let key = level.block(host, pos)?;
    Some(key.id(host))
}

/// Persists `exposedDiskId` on `BlockEntityScriptingDrive` NBT (matching upstream `saveAdditional`).
pub fn sync_drive_be_disk(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], disk_id: i32) {
    let Some(level) = host.level(dimension) else {
        return;
    };
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let mut nbt = Compound::new();
    nbt.insert(NBT_EXPOSED_DISK_ID.into(), Tag::Int(disk_id));
    let _ = be.merge_data(host, nbt);
}

/// Spawns `stack` as an item entity at `pos` when inventory insertion fails or no player is present.
pub fn pop_stack(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], stack: ItemStack) -> bool {
    let Some(level) = host.level(dimension) else {
        return false;
    };
    level.pop_resource(host, pos, stack).is_ok_and(|e| e.is_some())
}

/// Gives `stack` to `player`'s inventory using a transactional `ENTITY_ITEMS` transfer.
pub fn give_stack(host: &mut dyn ServerHost, player: u128, stack: ItemStack) -> bool {
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(items) = entity.capability(host, &ENTITY_ITEMS, ()) else {
        return false;
    };
    let resource = ItemResource::of(&stack);
    let count = stack.count();
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &resource, count)))
        .unwrap_or(0);
    inserted == count
}

/// Shrinks one item from `player`'s `hand` (no-op in creative mode).
pub fn consume_one_in_hand(host: &mut dyn ServerHost, player: u128, hand: Hand) -> bool {
    if host.player(player).and_then(|p| p.is_creative(host)) == Some(true) {
        return true;
    }
    let Some(entity) = host.player(player).map(PlayerRef::entity) else {
        return false;
    };
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(held) = living.hand_item(host, hand) else {
        return false;
    };
    let left = held.shrink(1);
    living.set_hand_item(host, hand, left).is_ok_and(|c| c)
}

/// Returns a player's held item ID in `hand`.
pub fn held_item_id(host: &dyn Host, player: u128, hand: Hand) -> Option<String> {
    let entity = host.player(player)?.entity();
    let living = host.living(entity)?;
    let stack = living.hand_item(host, hand)?;
    Some(stack.item().id(host))
}

/// Writes `integratedscripting.d.ts` into the world scripting directory.
pub fn write_typings_file(host: &dyn ServerHost) {
    let Some(dir) = scripting_dir(host) else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join(TYPINGS_FILENAME);
    let tmp = dir.join(format!("{TYPINGS_FILENAME}.tmp"));
    let content = generate_typescript_typings();
    let _ = fs::write(&tmp, content).and_then(|()| fs::rename(&tmp, &path));
}

/// Loads disk scripts and state from `<world>/integratedscripting/` if present.
pub fn load_from_world(
    host: &dyn ServerHost,
    data: &mut ScriptingData,
    net: &mut ScriptingNetwork,
) -> Vec<(String, [i32; 3], i32)> {
    let mut loaded_drives = Vec::new();
    let Some(root) = scripting_dir(host) else {
        return loaded_drives;
    };
    // Load state.txt (`next_disk_id` + `drive <dim> <x> <y> <z> <disk_id>`)
    if let Ok(text) = fs::read_to_string(root.join("state.txt")) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts.as_slice() {
                ["next_disk_id", n] => {
                    if let Ok(id) = n.parse::<i32>() {
                        data.set_next_disk_id(id);
                    }
                }
                ["drive", dim, x, y, z, disk] => {
                    if let (Ok(x), Ok(y), Ok(z), Ok(disk_id)) = (
                        x.parse::<i32>(),
                        y.parse::<i32>(),
                        z.parse::<i32>(),
                        disk.parse::<i32>(),
                    ) {
                        data.ensure_disk(disk_id);
                        net.set_drive_disk(*dim, [x, y, z], disk_id);
                        loaded_drives.push((dim.to_string(), [x, y, z], disk_id));
                    }
                }
                _ => {}
            }
        }
    }
    // Load disk scripts under `disks/<disk_id>/...`
    let disks_dir = root.join(DISKS_SUBDIR);
    let Ok(entries) = fs::read_dir(&disks_dir) else {
        return loaded_drives;
    };
    for entry in entries.flatten() {
        let Ok(disk_id) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        if disk_id < 0 || !entry.path().is_dir() {
            continue;
        }
        data.ensure_disk(disk_id);
        load_disk_dir(&entry.path(), "", disk_id, data);
    }
    // Drain dirty flags generated during load.
    let _ = data.drain_dirty();
    let _ = data.drain_dirty_logs();
    let _ = data.drain_deleted();
    loaded_drives
}

fn load_disk_dir(dir: &std::path::Path, prefix: &str, disk_id: i32, data: &mut ScriptingData) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if path.is_dir() {
            load_disk_dir(&path, &rel, disk_id, data);
        } else if is_valid_script_path(&rel)
            && let Ok(src) = fs::read_to_string(&path)
        {
            let _ = data.set_script(disk_id, rel, src);
        }
    }
}

/// Flushes dirty/deleted scripts, stdout/stderr logs, and drive/counter state to `<world>/integratedscripting/`.
pub fn save_to_world(
    host: &dyn ServerHost,
    data: &mut ScriptingData,
    drives_snapshot: &[(String, [i32; 3], i32)],
) {
    let Some(root) = scripting_dir(host) else {
        return;
    };
    let disks_dir = root.join(DISKS_SUBDIR);
    if fs::create_dir_all(&disks_dir).is_err() {
        return;
    }

    // Delete removed script files
    for (disk_id, rel) in data.drain_deleted() {
        let target = disks_dir.join(disk_id.to_string()).join(&rel);
        let _ = fs::remove_file(&target);
        let _ = fs::remove_file(format!("{}.stdout", target.display()));
        let _ = fs::remove_file(format!("{}.stderr", target.display()));
    }

    // Write dirty script files atomically (suffix `.tmp` avoids colliding `a.js` with `a.mjs`).
    let mut log_targets = std::collections::BTreeSet::new();
    for (disk_id, rel) in data.drain_dirty() {
        let Some(src) = data.get_script(disk_id, &rel) else {
            continue;
        };
        let target = disks_dir.join(disk_id.to_string()).join(&rel);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = format!("{}.tmp", target.display());
        let _ = fs::write(&tmp, src).and_then(|()| fs::rename(&tmp, &target));
        log_targets.insert((disk_id, rel));
    }

    // Flush `.stdout`/`.stderr` for scripts whose logs changed even if source text did not.
    for key in data.drain_dirty_logs() {
        log_targets.insert(key);
    }
    for (disk_id, rel) in log_targets {
        let target = disks_dir.join(disk_id.to_string()).join(&rel);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let out_lines = data.stdout(disk_id, &rel);
        if !out_lines.is_empty() {
            let _ = fs::write(format!("{}.stdout", target.display()), out_lines.join("\n"));
        }
        let err_lines = data.stderr(disk_id, &rel);
        if !err_lines.is_empty() {
            let _ = fs::write(format!("{}.stderr", target.display()), err_lines.join("\n"));
        }
    }

    // Write state.txt
    let mut state = String::new();
    state.push_str(&format!("next_disk_id {}\n", data.next_disk_id()));
    for (dim, pos, disk_id) in drives_snapshot {
        state.push_str(&format!("drive {dim} {} {} {} {disk_id}\n", pos[0], pos[1], pos[2]));
    }
    let state_path = root.join("state.txt");
    let state_tmp = root.join("state.txt.tmp");
    let _ = fs::write(&state_tmp, state).and_then(|()| fs::rename(&state_tmp, &state_path));
}

/// Captures a serializable list of `(dimension, pos, disk_id)` from `ScriptingNetwork`.
/// Kept in `lib.rs` via a parallel map inside `State`.
pub fn _marker() -> &'static str {
    "integratedscripting"
}
