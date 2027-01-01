//! Registry key ↔ id resolution, cached.
//!
//! The old client's stacks and records carried their registry ids
//! natively; the new API's records carry opaque registration keys
//! (`ItemKey`, `BlockKey`, …). The callable resolution surface is
//! the keys' own inherent methods — `key.id(host)` — plus the host's
//! key lists (`host.item_keys()`, …), both generated from the
//! `KeysHost` declarations (horizon-mod-vocab `src/host/keys.rs`;
//! the `*_key_id` trait methods themselves are backend-only). The
//! bridge primes a bidirectional cache from the first host it sees
//! and resolves through it afterwards; the priming is also what lets
//! host-less contexts (the `ingredient_test` loop context) resolve a
//! key once any host-bearing receiver has run. An unprimed or
//! unknown key resolves to `None`, and callers treat that as "no
//! opinion" — never as a guessed id.

use std::collections::HashMap;
use std::sync::RwLock;

macro_rules! key_cache {
    ($name:ident, $key:ty, $list:ident) => {
        mod $name {
            use super::*;

            pub static IDS: RwLock<Option<HashMap<$key, String>>> = RwLock::new(None);
            pub static KEYS: RwLock<Option<HashMap<String, $key>>> = RwLock::new(None);

            pub fn prime(host: &dyn mod_api::Host) {
                if IDS.read().map(|ids| ids.is_some()).unwrap_or(false) {
                    return;
                }
                let mut ids = HashMap::new();
                let mut keys = HashMap::new();
                for key in host.$list() {
                    let id = key.id(host);
                    keys.insert(id.clone(), key);
                    ids.insert(key, id);
                }
                if let Ok(mut slot) = IDS.write() {
                    *slot = Some(ids);
                }
                if let Ok(mut slot) = KEYS.write() {
                    *slot = Some(keys);
                }
            }

            pub fn id(host: &dyn mod_api::Host, key: $key) -> String {
                if let Some(id) = id_cached(key) {
                    return id;
                }
                let id = key.id(host);
                prime(host);
                id
            }

            pub fn id_cached(key: $key) -> Option<String> {
                IDS.read().ok()?.as_ref()?.get(&key).cloned()
            }

            pub fn key(host: &dyn mod_api::Host, id: &str) -> Option<$key> {
                prime(host);
                KEYS.read().ok()?.as_ref()?.get(id).copied()
            }

            #[allow(dead_code)]
            pub fn key_cached(id: &str) -> Option<$key> {
                KEYS.read().ok()?.as_ref()?.get(id).copied()
            }
        }
    };
}

key_cache!(items, mod_api::ItemKey, item_keys);
key_cache!(blocks, mod_api::BlockKey, block_keys);
key_cache!(menus, mod_api::MenuKey, menu_keys);
key_cache!(entity_types, mod_api::EntityTypeKey, entity_type_keys);

/// An item key's id, resolved through `host`.
pub fn item_id(host: &dyn mod_api::Host, key: mod_api::ItemKey) -> String {
    items::id(host, key)
}

/// An item key's id, when the cache is already primed.
pub fn item_id_cached(key: mod_api::ItemKey) -> Option<String> {
    items::id_cached(key)
}

/// The item key registered under `id`, resolved through `host`.
pub fn item_key(host: &dyn mod_api::Host, id: &str) -> Option<mod_api::ItemKey> {
    items::key(host, id)
}

/// The item key registered under `id`, when the cache is primed.
pub fn item_key_cached(id: &str) -> Option<mod_api::ItemKey> {
    items::key_cached(id)
}

/// A block key's id, resolved through `host`.
pub fn block_id(host: &dyn mod_api::Host, key: mod_api::BlockKey) -> String {
    blocks::id(host, key)
}

/// A block key's id, when the cache is already primed.
pub fn block_id_cached(key: mod_api::BlockKey) -> Option<String> {
    blocks::id_cached(key)
}

/// The block key registered under `id`, resolved through `host`.
pub fn block_key(host: &dyn mod_api::Host, id: &str) -> Option<mod_api::BlockKey> {
    blocks::key(host, id)
}

/// The block key registered under `id`, when the cache is primed.
pub fn block_key_cached(id: &str) -> Option<mod_api::BlockKey> {
    blocks::key_cached(id)
}

/// A menu key's id, resolved through `host`.
pub fn menu_id(host: &dyn mod_api::Host, key: mod_api::MenuKey) -> String {
    menus::id(host, key)
}

/// The menu key registered under `id`, resolved through `host`.
pub fn menu_key(host: &dyn mod_api::Host, id: &str) -> Option<mod_api::MenuKey> {
    menus::key(host, id)
}

/// An entity type key's id, resolved through `host`.
pub fn entity_type_id(host: &dyn mod_api::Host, key: mod_api::EntityTypeKey) -> String {
    entity_types::id(host, key)
}

/// The entity type key registered under `id`, resolved through `host`.
pub fn entity_type_key(host: &dyn mod_api::Host, id: &str) -> Option<mod_api::EntityTypeKey> {
    entity_types::key(host, id)
}
