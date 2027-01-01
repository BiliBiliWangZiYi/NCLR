//! Mod configuration persisted to `<instance>/config/craftengine/config.yml`.
//!
//! Mirrors upstream `ModConfig.java` defaults and reload rules without pulling a
//! YAML crate that is unavailable offline: only the five top-level scalar keys
//! CraftEngine defines are read and written. Unknown keys and comments are
//! preserved neither way (same as SnakeYAML round-trip of a 5-field POJO), and a
//! malformed value falls back to the current in-memory value with a warning.

use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_SERVER_SIDE_BLOCKS: u32 = 10_000;
pub const MAX_SERVER_SIDE_BLOCKS: u32 = 20_000;
pub const PACKED_BLOCK_STATES: u32 = 20_000;

pub const KEY_ENABLE_CUSTOM_BLOCK: &str = "enable-client-custom-block";
pub const KEY_CANCEL_BLOCK_UPDATE: &str = "enable-cancel-block-update";
pub const KEY_SERVER_SIDE_BLOCKS: &str = "server-side-blocks";
pub const KEY_DISABLE_RESOURCEPACK_LOADING_SCREEN: &str = "disable-resource-pack-loading-screen";
pub const KEY_FORCE_GHOST_COUNT: &str = "force-ghost-recipe-show-input-itemstack-count";

/// Native settings keys use underscores (`SettingSpec::check` forbids `-`).
pub const SETTING_ENABLE_CUSTOM_BLOCK: &str = "enable_client_custom_block";
pub const SETTING_CANCEL_BLOCK_UPDATE: &str = "enable_cancel_block_update";
pub const SETTING_SERVER_SIDE_BLOCKS: &str = "server_side_blocks";
pub const SETTING_DISABLE_RESOURCEPACK_LOADING_SCREEN: &str = "disable_resourcepack_loading_screen";
pub const SETTING_FORCE_GHOST_COUNT: &str = "force_ghost_recipe_show_input_itemstack_count";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModConfig {
    pub enable_client_custom_block: bool,
    pub enable_cancel_block_update: bool,
    pub server_side_blocks: u32,
    pub disable_resource_pack_loading_screen: bool,
    pub force_ghost_recipe_show_input_itemstack_count: bool,
}

impl Default for ModConfig {
    fn default() -> Self {
        Self {
            enable_client_custom_block: false,
            enable_cancel_block_update: false,
            server_side_blocks: DEFAULT_SERVER_SIDE_BLOCKS,
            disable_resource_pack_loading_screen: false,
            force_ghost_recipe_show_input_itemstack_count: false,
        }
    }
}

impl ModConfig {
    pub fn clamp_server_side_blocks(value: i64) -> u32 {
        value.clamp(0, MAX_SERVER_SIDE_BLOCKS as i64) as u32
    }

    pub fn to_yaml(&self) -> String {
        format!(
            "{}: {}\n{}: {}\n{}: {}\n{}: {}\n{}: {}\n",
            KEY_ENABLE_CUSTOM_BLOCK,
            self.enable_client_custom_block,
            KEY_CANCEL_BLOCK_UPDATE,
            self.enable_cancel_block_update,
            KEY_SERVER_SIDE_BLOCKS,
            self.server_side_blocks,
            KEY_DISABLE_RESOURCEPACK_LOADING_SCREEN,
            self.disable_resource_pack_loading_screen,
            KEY_FORCE_GHOST_COUNT,
            self.force_ghost_recipe_show_input_itemstack_count,
        )
    }

    /// Parse a YAML mapping of scalar keys on top of `base` (current values).
    pub fn parse_yaml(text: &str, base: &ModConfig) -> (Self, Vec<String>) {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed == "null" || trimmed == "~" || trimmed == "{}" {
            return (Self::default(), Vec::new());
        }
        let mut out = base.clone();
        let mut warnings = Vec::new();
        for (lineno, raw_line) in text.lines().enumerate() {
            let line = strip_comment(raw_line).trim().to_owned();
            if line.is_empty() || line.starts_with("---") || line.starts_with("...") {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once(':') else {
                warnings.push(format!("line {}: not a `key: value` entry, ignored", lineno + 1));
                continue;
            };
            let key = unquote(raw_key.trim());
            let val = unquote(raw_val.trim());
            match key.as_str() {
                KEY_ENABLE_CUSTOM_BLOCK => match parse_bool(&val) {
                    Some(v) => out.enable_client_custom_block = v,
                    None => warnings.push(format!(
                        "line {}: invalid boolean for {KEY_ENABLE_CUSTOM_BLOCK}, kept {}",
                        lineno + 1,
                        base.enable_client_custom_block
                    )),
                },
                KEY_CANCEL_BLOCK_UPDATE => match parse_bool(&val) {
                    Some(v) => out.enable_cancel_block_update = v,
                    None => warnings.push(format!(
                        "line {}: invalid boolean for {KEY_CANCEL_BLOCK_UPDATE}, kept {}",
                        lineno + 1,
                        base.enable_cancel_block_update
                    )),
                },
                KEY_SERVER_SIDE_BLOCKS => match val.trim().parse::<i64>() {
                    Ok(n) => {
                        let clamped = Self::clamp_server_side_blocks(n);
                        if clamped as i64 != n {
                            warnings.push(format!(
                                "line {}: {KEY_SERVER_SIDE_BLOCKS} {n} clamped to {clamped} (allowed 0..={MAX_SERVER_SIDE_BLOCKS})",
                                lineno + 1
                            ));
                        }
                        out.server_side_blocks = clamped;
                    }
                    Err(_) => warnings.push(format!(
                        "line {}: invalid integer for {KEY_SERVER_SIDE_BLOCKS}, kept {}",
                        lineno + 1,
                        base.server_side_blocks
                    )),
                },
                KEY_DISABLE_RESOURCEPACK_LOADING_SCREEN => {
                    match parse_bool(&val) {
                        Some(v) => out.disable_resource_pack_loading_screen = v,
                        None => warnings.push(format!(
                            "line {}: invalid boolean for {KEY_DISABLE_RESOURCEPACK_LOADING_SCREEN}, kept {}",
                            lineno + 1,
                            base.disable_resource_pack_loading_screen
                        )),
                    }
                }
                KEY_FORCE_GHOST_COUNT => match parse_bool(&val) {
                    Some(v) => out.force_ghost_recipe_show_input_itemstack_count = v,
                    None => warnings.push(format!(
                        "line {}: invalid boolean for {KEY_FORCE_GHOST_COUNT}, kept {}",
                        lineno + 1,
                        base.force_ghost_recipe_show_input_itemstack_count
                    )),
                },
                _ => {}
            }
        }
        (out, warnings)
    }
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single && (i == 0 || bytes[i - 1] != b'\\') => in_double = !in_double,
            b'#' if !in_single && !in_double
                && (i == 0 || bytes[i - 1].is_ascii_whitespace()) => {
                    return &line[..i];
                }
            _ => {}
        }
        i += 1;
    }
    line
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 {
        let b = s.as_bytes();
        if (b[0] == b'"' && b[s.len() - 1] == b'"') || (b[0] == b'\'' && b[s.len() - 1] == b'\'') {
            return s[1..s.len() - 1].to_owned();
        }
    }
    s.to_owned()
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Some(true),
        "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn config_path(instance_dir: &Path) -> PathBuf {
    instance_dir
        .join("config")
        .join("craftengine")
        .join("config.yml")
}

pub fn save_config(path: &Path, cfg: &ModConfig) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("yml.tmp");
    fs::write(&tmp, cfg.to_yaml())?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => fs::write(path, cfg.to_yaml()),
    }
}

/// Load config from disk. Missing or unreadable file resets to defaults and
/// attempts to write defaults back (upstream `ModConfig.loadConfig`).
pub fn load_config(path: &Path) -> (ModConfig, Vec<String>) {
    match fs::read_to_string(path) {
        Ok(text) => ModConfig::parse_yaml(&text, &ModConfig::default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let defaults = ModConfig::default();
            if let Err(we) = save_config(path, &defaults) {
                return (
                    defaults,
                    vec![format!("could not write default config {}: {we}", path.display())],
                );
            }
            (defaults, Vec::new())
        }
        Err(e) => (
            ModConfig::default(),
            vec![format!("failed to read {}: {e}; using defaults", path.display())],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ce_cfg_{tag}_{}_{}", std::process::id(), n));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_upstream_modconfig() {
        let c = ModConfig::default();
        assert!(!c.enable_client_custom_block);
        assert!(!c.enable_cancel_block_update);
        assert_eq!(c.server_side_blocks, 10_000);
        assert!(!c.disable_resource_pack_loading_screen);
        assert!(!c.force_ghost_recipe_show_input_itemstack_count);
    }

    #[test]
    fn roundtrip_yaml_preserves_all_five_fields() {
        let c = ModConfig {
            enable_client_custom_block: true,
            enable_cancel_block_update: true,
            server_side_blocks: 4321,
            disable_resource_pack_loading_screen: true,
            force_ghost_recipe_show_input_itemstack_count: true,
        };
        let (parsed, warnings) = ModConfig::parse_yaml(&c.to_yaml(), &ModConfig::default());
        assert_eq!(parsed, c);
        assert!(warnings.is_empty());
    }

    #[test]
    fn comments_quotes_and_crlf_are_handled() {
        let yaml = "# header comment\r\n\"enable-client-custom-block\": 'true' # trailing comment\r\nserver-side-blocks: \"250\" # size\r\nenable-cancel-block-update: yes\n";
        let (c, w) = ModConfig::parse_yaml(yaml, &ModConfig::default());
        assert!(w.is_empty(), "{w:?}");
        assert!(c.enable_client_custom_block);
        assert_eq!(c.server_side_blocks, 250);
        assert!(c.enable_cancel_block_update);
    }

    #[test]
    fn missing_keys_keep_base_values() {
        let base = ModConfig {
            enable_client_custom_block: true,
            ..ModConfig::default()
        };
        let (c, w) = ModConfig::parse_yaml("server-side-blocks: 77\n", &base);
        assert!(w.is_empty());
        assert!(c.enable_client_custom_block);
        assert_eq!(c.server_side_blocks, 77);
    }

    #[test]
    fn malformed_values_keep_previous_value_and_warn() {
        let base = ModConfig {
            server_side_blocks: 999,
            enable_client_custom_block: true,
            ..ModConfig::default()
        };
        let (c, w) = ModConfig::parse_yaml(
            "server-side-blocks: abc\nenable-client-custom-block: banana\n",
            &base,
        );
        assert_eq!(w.len(), 2);
        assert_eq!(c.server_side_blocks, 999);
        assert!(c.enable_client_custom_block);
    }

    #[test]
    fn server_side_blocks_clamps_to_safe_bounds() {
        let (high, w1) = ModConfig::parse_yaml("server-side-blocks: 9999999\n", &ModConfig::default());
        assert_eq!(high.server_side_blocks, MAX_SERVER_SIDE_BLOCKS);
        assert_eq!(w1.len(), 1);
        let (neg, w2) = ModConfig::parse_yaml("server-side-blocks: -5\n", &ModConfig::default());
        assert_eq!(neg.server_side_blocks, 0);
        assert_eq!(w2.len(), 1);
        assert_eq!(ModConfig::clamp_server_side_blocks(0), 0);
        assert_eq!(ModConfig::clamp_server_side_blocks(20_000), 20_000);
    }

    #[test]
    fn empty_null_and_document_markers_give_defaults() {
        for text in ["", "   \n", "null\n", "~\n", "{}"] {
            let (c, w) = ModConfig::parse_yaml(text, &ModConfig::default());
            assert_eq!(c, ModConfig::default(), "input {text:?}");
            assert!(w.is_empty());
        }
        let (c, _) = ModConfig::parse_yaml("---\nenable-client-custom-block: true\n...\n", &ModConfig::default());
        assert!(c.enable_client_custom_block);
    }

    #[test]
    fn hash_inside_quoted_value_is_not_a_comment() {
        let (c, w) = ModConfig::parse_yaml(
            "key: ignored # note\nserver-side-blocks: 123 # comment with # hash\n",
            &ModConfig::default(),
        );
        assert_eq!(c.server_side_blocks, 123);
        assert!(w.is_empty());
    }

    #[test]
    fn load_missing_file_writes_defaults_to_disk() {
        let dir = temp_dir("missing");
        let path = config_path(&dir);
        assert!(!path.exists());
        let (c, w) = load_config(&path);
        assert_eq!(c, ModConfig::default());
        assert!(w.is_empty());
        assert!(path.exists());
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(written, ModConfig::default().to_yaml());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn save_then_load_from_disk_roundtrips() {
        let dir = temp_dir("rt");
        let path = config_path(&dir);
        let cfg = ModConfig {
            enable_client_custom_block: true,
            enable_cancel_block_update: true,
            server_side_blocks: 12345,
            disable_resource_pack_loading_screen: true,
            force_ghost_recipe_show_input_itemstack_count: false,
        };
        save_config(&path, &cfg).unwrap();
        let (loaded, w) = load_config(&path);
        assert_eq!(loaded, cfg);
        assert!(w.is_empty());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn setting_keys_use_only_underscore_safe_identifiers() {
        for k in [
            SETTING_ENABLE_CUSTOM_BLOCK,
            SETTING_CANCEL_BLOCK_UPDATE,
            SETTING_SERVER_SIDE_BLOCKS,
            SETTING_DISABLE_RESOURCEPACK_LOADING_SCREEN,
            SETTING_FORCE_GHOST_COUNT,
        ] {
            assert!(k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'), "{k}");
        }
    }
}
