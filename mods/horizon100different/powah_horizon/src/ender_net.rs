//! Upstream's `EnderNetwork`: the energy each owner keeps on each of 12
//! channels, shared by all their ender blocks in every dimension.
//!
//! Upstream saves it as the overworld's `powah_network` saved data. Here it is
//! `ender_network.txt` in the save's mod data, read on first use and written
//! when a level saves (`setDirty`) and when the server stops. A network is
//! empty (no capacity) until an extender raises it.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ConfigPath, LevelRef, ServerHost, Tag};

/// `EnderNetwork.MAX_CHANNELS`.
pub(crate) const MAX_CHANNELS: i32 = 12;
/// `Energy.MAX`.
pub(crate) const MAX: i64 = 9_000_000_000_000_000_000;
/// `RangedInt channel`, saved as `channel`.
pub(crate) const CHANNEL_KEY: &str = "channel";
/// The owner's UUID, four ints, most significant first (the game profile's id).
pub(crate) const OWNER_KEY: &str = "owner";

const FILE: &str = "ender_network.txt";

/// One channel's energy (`Energy`): stored and capacity.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Net {
    pub stored: i64,
    pub capacity: i64,
}

struct Store {
    /// The overworld of the save this was read from.
    world: LevelRef,
    map: HashMap<(u128, i32), Net>,
    dirty: bool,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn path() -> Option<ConfigPath> {
    ConfigPath::new(FILE).ok()
}

fn load(host: &dyn ServerHost) -> HashMap<(u128, i32), Net> {
    let mut map = HashMap::new();
    let Some(bytes) = path().and_then(|p| host.world_data_files().read(&p).ok()) else {
        return map;
    };
    for line in String::from_utf8_lossy(&bytes).lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [owner, channel, stored, capacity] = parts[..] else {
            continue;
        };
        let (Ok(owner), Ok(channel), Ok(stored), Ok(capacity)) =
            (u128::from_str_radix(owner, 16), channel.parse(), stored.parse(), capacity.parse())
        else {
            continue;
        };
        map.insert((owner, channel), Net { stored, capacity });
    }
    map
}

/// Runs `f` on the save's networks, reading them on first use.
fn with<R>(host: &dyn ServerHost, f: impl FnOnce(&mut HashMap<(u128, i32), Net>, &mut bool) -> R) -> Option<R> {
    let world = host.level("minecraft:overworld")?;
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_none_or(|s| s.world != world) {
        *guard = Some(Store { world, map: load(host), dirty: false });
    }
    let store = guard.as_mut()?;
    Some(f(&mut store.map, &mut store.dirty))
}

/// `getEnergy(owner, channel)`; no owner or a channel past 12 has none.
pub(crate) fn get(host: &dyn ServerHost, owner: Option<u128>, channel: i32) -> Net {
    let Some(owner) = owner else {
        return Net::default();
    };
    if !(0..MAX_CHANNELS).contains(&channel) {
        return Net::default();
    }
    with(host, |map, _| map.get(&(owner, channel)).copied().unwrap_or_default()).unwrap_or_default()
}

/// Sets a channel's energy and marks the networks for saving.
pub(crate) fn set(host: &dyn ServerHost, owner: Option<u128>, channel: i32, net: Net) {
    let Some(owner) = owner else {
        return;
    };
    if !(0..MAX_CHANNELS).contains(&channel) {
        return;
    }
    let net = Net { capacity: net.capacity.clamp(0, MAX), stored: net.stored.clamp(0, net.capacity.clamp(0, MAX)) };
    with(host, |map, dirty| {
        if map.get(&(owner, channel)).copied().unwrap_or_default() != net {
            map.insert((owner, channel), net);
            *dirty = true;
        }
    });
}

/// Writes the networks when they changed (`SavedData.setDirty`).
pub(crate) fn save(host: &dyn ServerHost) {
    let Some(path) = path() else {
        return;
    };
    let text = with(host, |map, dirty| {
        if !*dirty {
            return None;
        }
        *dirty = false;
        let mut keys: Vec<_> = map.keys().copied().collect();
        keys.sort();
        let mut text = String::new();
        for key in keys {
            let net = map[&key];
            text.push_str(&format!("{:032x} {} {} {}\n", key.0, key.1, net.stored, net.capacity));
        }
        Some(text)
    })
    .flatten();
    if let Some(text) = text
        && host.world_data_files().write(&path, text.as_bytes()).is_err()
    {
        with(host, |_, dirty| *dirty = true);
    }
}

/// Forgets the save's networks once its server is gone.
pub(crate) fn unload() {
    *STORE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A block's owner, as `OWNER_KEY` keeps it.
pub(crate) fn owner(saved: &Tag) -> Option<u128> {
    match saved.get(OWNER_KEY) {
        Some(Tag::IntArray(a)) if a.len() == 4 => Some(a.iter().fold(0u128, |acc, v| (acc << 32) | u128::from(*v as u32))),
        _ => None,
    }
}

pub(crate) fn owner_tag(uuid: u128) -> Tag {
    Tag::IntArray((0..4).rev().map(|i| (uuid >> (32 * i)) as u32 as i32).collect())
}

/// A block's channel, 0 to 11.
pub(crate) fn channel(saved: &Tag) -> i32 {
    match saved.get(CHANNEL_KEY) {
        Some(Tag::Int(v)) => (*v).clamp(0, MAX_CHANNELS - 1),
        _ => 0,
    }
}
