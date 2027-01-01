//! Thin helpers bridging `rules.rs` and Horizon host traits.

use crate::rules::{
    CONFIGURE_FILES, ConfigBundle, DIR_CROPS, DIR_MOB_SOUL_TYPES, DIR_TIERS, DIR_TYPES,
    FILE_CONFIGURE_AUGMENTS, FILE_CONFIGURE_CROPS, FILE_CONFIGURE_MOB_SOUL_TYPES,
    FILE_CONFIGURE_TIERS, FILE_CONFIGURE_TYPES, MOD_ID, RegistryProbe, ResourceId,
};
use mod_api::*;
use std::collections::BTreeSet;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Read-only `RegistryProbe` backed by Horizon's `ServerHost`.
pub struct HostProbe<'a> {
    host: &'a dyn ServerHost,
    loaded_mods: BTreeSet<String>,
    items: BTreeSet<String>,
}

impl<'a> HostProbe<'a> {
    /// Snapshot loaded mod IDs and item IDs from `host`.
    pub fn new(host: &'a dyn ServerHost) -> Self {
        let loaded_mods = host.loaded_mod_ids().into_iter().collect();
        let items = host
            .item_ids()
            .into_iter()
            .map(|id| id.to_string())
            .collect();
        Self {
            host,
            loaded_mods,
            items,
        }
    }
}

impl RegistryProbe for HostProbe<'_> {
    fn has_mod(&self, mod_id: &str) -> bool {
        self.loaded_mods.contains(mod_id)
    }

    fn block_exists(&self, id: &ResourceId) -> bool {
        if id.namespace == "minecraft" && id.path == "air" {
            return false;
        }
        self.host.block_state_id(&id.as_string()).is_some()
    }

    fn is_farmland(&self, id: &ResourceId) -> bool {
        // Horizon 0342a42 does not expose Java's `instanceof FarmBlock` hierarchy.
        // Accept registered blocks whose path is `farmland` or ends with `_farmland`.
        self.block_exists(id) && (id.path == "farmland" || id.path.ends_with("_farmland"))
    }

    fn item_exists(&self, id: &ResourceId) -> bool {
        if id.namespace == "minecraft" && id.path == "air" {
            return false;
        }
        self.items.contains(&id.as_string())
    }
}

/// Maximum subdirectory recursion depth when walking `config/mysticalcustomization/<dir>/`.
const MAX_WALK_DEPTH: usize = 16;

/// Read all customization JSON files from `config/mysticalcustomization/` via Horizon's
/// mod-scoped `ConfigFiles` service. Auto-creates empty `{}` for missing `configure-*.json`
/// files, matching upstream Mystical Customization loaders.
pub fn read_config_bundle(host: &dyn ServerHost) -> ConfigBundle {
    read_config_bundle_from(host.config_files())
}

/// Read all customization JSON files from a [`ConfigFiles`] implementation.
pub fn read_config_bundle_from(files: &dyn ConfigFiles) -> ConfigBundle {
    let mut bundle = ConfigBundle::default();

    // Ensure default empty configure-*.json files exist (matches upstream loaders).
    for name in CONFIGURE_FILES {
        let rel = format!("{MOD_ID}/{name}");
        if let Ok(path) = ConfigPath::new(&rel)
            && matches!(files.stat(&path), Ok(None))
        {
            let _ = files.write(&path, b"{}\n");
        }
    }

    bundle.tier_files = read_json_dir(files, DIR_TIERS);
    bundle.type_files = read_json_dir(files, DIR_TYPES);
    bundle.crop_files = read_json_dir(files, DIR_CROPS);
    bundle.mob_soul_type_files = read_json_dir(files, DIR_MOB_SOUL_TYPES);

    bundle.configure_tiers = read_utf8_file(files, FILE_CONFIGURE_TIERS);
    bundle.configure_types = read_utf8_file(files, FILE_CONFIGURE_TYPES);
    bundle.configure_crops = read_utf8_file(files, FILE_CONFIGURE_CROPS);
    bundle.configure_mob_soul_types = read_utf8_file(files, FILE_CONFIGURE_MOB_SOUL_TYPES);
    bundle.configure_augments = read_utf8_file(files, FILE_CONFIGURE_AUGMENTS);

    bundle
}

fn read_utf8_file(files: &dyn ConfigFiles, name: &str) -> Option<String> {
    let rel = format!("{MOD_ID}/{name}");
    let path = ConfigPath::new(&rel).ok()?;
    let bytes = files.read(&path).ok()?;
    String::from_utf8(bytes).ok()
}

fn read_json_dir(files: &dyn ConfigFiles, subdir: &str) -> Vec<(String, String)> {
    let dir_rel = format!("{MOD_ID}/{subdir}");
    read_json_dir_with(
        &dir_rel,
        |dir, after, limit| {
            let path = ConfigPath::new(dir).ok()?;
            let page = files.list(&path, after, limit).ok()?;
            Some(
                page.into_iter()
                    .filter_map(|e| match e.stat.kind {
                        ConfigEntryKind::Folder => Some((e.name, true)),
                        ConfigEntryKind::File => Some((e.name, false)),
                        _ => None,
                    })
                    .collect(),
            )
        },
        |rel| {
            let path = ConfigPath::new(rel).ok()?;
            let bytes = files.read(&path).ok()?;
            String::from_utf8(bytes).ok()
        },
    )
}

/// Recursively walk `dir_rel` using caller-supplied listing and file-reading closures.
/// Matches upstream `Files.walk(...)` + `file.getName()`, sorted deterministically by full path.
pub(crate) fn read_json_dir_with(
    dir_rel: &str,
    list: impl Fn(&str, Option<&str>, u32) -> Option<Vec<(String, bool)>>,
    read: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    walk_json_dir(dir_rel, 0, &list, &read, &mut entries);
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.into_iter().map(|(_, name, text)| (name, text)).collect()
}

fn walk_json_dir(
    dir_rel: &str,
    depth: usize,
    list: &impl Fn(&str, Option<&str>, u32) -> Option<Vec<(String, bool)>>,
    read: &impl Fn(&str) -> Option<String>,
    out: &mut Vec<(String, String, String)>,
) {
    if depth > MAX_WALK_DEPTH {
        return;
    }
    let mut after: Option<String> = None;
    loop {
        let Some(page) = list(dir_rel, after.as_deref(), CONFIG_LIST_MAX as u32) else {
            break;
        };
        if page.is_empty() {
            break;
        }
        for (name, is_dir) in &page {
            let entry_rel = format!("{dir_rel}/{name}");
            if *is_dir {
                walk_json_dir(&entry_rel, depth + 1, list, read, out);
            } else if name.to_ascii_lowercase().ends_with(".json")
                && let Some(text) = read(&entry_rel)
            {
                out.push((entry_rel, name.clone(), text));
            }
        }
        after = page.last().map(|(name, _)| name.clone());
    }
}
