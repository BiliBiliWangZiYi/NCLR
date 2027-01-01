//! Thin helpers bridging `rules` and Horizon host traits.

use crate::rules::{self, RangeConfig};
use mod_api::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Convert Horizon's `InstanceDirectory` to a `PathBuf`.
pub fn instance_dir_path(dir: &InstanceDirectory) -> Option<PathBuf> {
    match dir {
        #[cfg(unix)]
        InstanceDirectory::Unix(bytes) => {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            Some(PathBuf::from(OsStr::from_bytes(bytes)))
        }
        #[cfg(windows)]
        InstanceDirectory::Windows(wide) => {
            use std::ffi::OsString;
            use std::os::windows::ffi::OsStringExt;
            Some(PathBuf::from(OsString::from_wide(wide)))
        }
        _ => None,
    }
}

/// Safely loads existing `config/attributefix/<ns>/<path>.json` overrides from
/// `game_dir` (read-only), matching Horizon's own `ConfigFiles` safety guards:
/// ignores symlinks, rejects files above `rules::MAX_CONFIG_BYTES`, and ignores
/// invalid directory/file names.
pub fn load_config_overrides(game_dir: &Path) -> (BTreeMap<String, RangeConfig>, Vec<String>) {
    let mut overrides = BTreeMap::new();
    let mut errors = Vec::new();
    let root = game_dir.join("config").join(rules::MOD_ID);

    // Never traverse a symlinked attributefix config folder.
    let Ok(meta) = std::fs::symlink_metadata(&root) else {
        return (overrides, errors);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return (overrides, errors);
    }

    let Ok(ns_entries) = std::fs::read_dir(&root) else {
        return (overrides, errors);
    };
    let mut ns_paths: Vec<(String, PathBuf)> = ns_entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.is_empty()
                || matches!(name.as_str(), "." | "..")
                || name.contains(['/', '\\', ':'])
            {
                return None;
            }
            let ft = e.file_type().ok()?;
            if ft.is_symlink() || !ft.is_dir() {
                return None;
            }
            Some((name, e.path()))
        })
        .collect();
    ns_paths.sort_by(|a, b| a.0.cmp(&b.0));

    for (ns, ns_dir) in ns_paths {
        walk_namespace_dir(&ns, &ns_dir, "", &mut overrides, &mut errors);
    }

    (overrides, errors)
}

fn walk_namespace_dir(
    ns: &str,
    dir: &Path,
    rel_prefix: &str,
    overrides: &mut BTreeMap<String, RangeConfig>,
    errors: &mut Vec<String>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut sorted: Vec<_> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.is_empty() || matches!(name.as_str(), "." | "..") {
                return None;
            }
            let ft = e.file_type().ok()?;
            if ft.is_symlink() {
                return None;
            }
            Some((name, e.path(), ft))
        })
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, path, ft) in sorted {
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        if ft.is_dir() {
            walk_namespace_dir(ns, &path, &rel, overrides, errors);
        } else if ft.is_file() && rel.ends_with(".json") {
            let attr_path = &rel[..rel.len() - 5];
            let id = format!("{ns}:{attr_path}");
            if !rules::is_valid_namespaced_id(&id) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || meta.len() > rules::MAX_CONFIG_BYTES {
                errors.push(format!(
                    "[AttributeFix] Skipped config for {id}: symlink or exceeds {} bytes",
                    rules::MAX_CONFIG_BYTES
                ));
                continue;
            }
            match std::fs::read_to_string(&path) {
                Ok(text) => match RangeConfig::parse_json(&text) {
                    Ok(cfg) => {
                        overrides.insert(rules::canonical_attribute_id(&id), cfg);
                    }
                    Err(err) => {
                        errors.push(format!("[AttributeFix] Failed to parse {rel}: {err}"));
                    }
                },
                Err(err) => {
                    errors.push(format!("[AttributeFix] Failed to read {rel}: {err}"));
                }
            }
        }
    }
}

/// Emit a plain feedback message to a command source (chat or console).
pub fn send_feedback(host: &mut dyn ServerHost, text: String) {
    let _ = host.commands().feedback(Text::literal(text));
}

/// Emit a plain chat message to a player.
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}
