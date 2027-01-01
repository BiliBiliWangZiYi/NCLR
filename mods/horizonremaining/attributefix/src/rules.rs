//! Pure domain rules for AttributeFix (zero Horizon types; unit-tested in tests/logic).
//!
//! Matches upstream `net.darkhax.attributefix.common.impl.config.RangeConfig` (21.1.3):
//! - Per-attribute JSON config `{ "modify_range": bool, "min": f64, "max": f64 }`
//!   stored at `config/attributefix/<namespace>/<path>.json`.
//! - Default range widening of `1_000_000.0` for the five attributes in
//!   `RangeConfig.NEW_DEFAULT_VALUES`, updated from 1.21.1 `generic.*` IDs to
//!   Minecraft 26.4.1 unprefixed IDs (while accepting legacy `generic.*` aliases).
//! - Deterministic validation and Horizon widening-union computation.

use std::collections::BTreeMap;
use std::fmt;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "attributefix";

/// Display name used in logs and reports.
pub const MOD_NAME: &str = "AttributeFix";

/// Upstream `RangeConfig.NEW_DEFAULT_VALUES` raised maximum.
pub const DEFAULT_NEW_MAX: f64 = 1_000_000.0;

/// Maximum config JSON file size accepted (matches Horizon's `CONFIG_FILE_MAX`).
pub const MAX_CONFIG_BYTES: u64 = 4 << 20;

/// Options > Mods setting key for enabling/disabling AttributeFix at registration.
pub const SETTING_ENABLED: &str = "enabled";

/// Maximum value allowed on the Options > Mods slider for core attribute caps.
pub const SETTING_SLIDER_MAX: f64 = 1_000_000_000.0;

/// Baseline metadata for a Minecraft 26.4.1 vanilla ranged attribute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttributeBaseline {
    /// Canonical Minecraft 26.4.1 namespaced attribute ID.
    pub id: &'static str,
    /// Legacy 1.21.1 ID if renamed in 1.21.2+; otherwise `None`.
    pub legacy_id: Option<&'static str>,
    /// Vanilla default value.
    pub default: f64,
    /// Vanilla minimum bound.
    pub vanilla_min: f64,
    /// Vanilla maximum bound.
    pub vanilla_max: f64,
    /// Whether upstream AttributeFix sets `modify_range = true` by default.
    pub default_modify: bool,
    /// Default `max` written into the config file (1_000_000.0 for the 5 core entries).
    pub default_max: f64,
    /// Options > Mods setting key, for the 5 core AttributeFix attributes.
    pub setting_key: Option<&'static str>,
}

/// Complete catalog of Minecraft 26.4.1 vanilla attributes and their exact bounds
/// (decoded from Horizon 0342a42 `attributes.json`).
///
/// The five attributes with `default_modify: true` match upstream
/// `RangeConfig.NEW_DEFAULT_VALUES` in `attributefix-neoforge-1.21.1-21.1.3.jar`.
pub const VANILLA_ATTRIBUTES: &[AttributeBaseline] = &[
    AttributeBaseline {
        id: "minecraft:air_drag_modifier",
        legacy_id: None,
        default: 1.0,
        vanilla_min: 0.0,
        vanilla_max: 2048.0,
        default_modify: false,
        default_max: 2048.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:armor",
        legacy_id: Some("minecraft:generic.armor"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 30.0,
        default_modify: true,
        default_max: DEFAULT_NEW_MAX,
        setting_key: Some("max.armor"),
    },
    AttributeBaseline {
        id: "minecraft:armor_toughness",
        legacy_id: Some("minecraft:generic.armor_toughness"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 20.0,
        default_modify: true,
        default_max: DEFAULT_NEW_MAX,
        setting_key: Some("max.armor_toughness"),
    },
    AttributeBaseline {
        id: "minecraft:attack_damage",
        legacy_id: Some("minecraft:generic.attack_damage"),
        default: 2.0,
        vanilla_min: 0.0,
        vanilla_max: 2048.0,
        default_modify: true,
        default_max: DEFAULT_NEW_MAX,
        setting_key: Some("max.attack_damage"),
    },
    AttributeBaseline {
        id: "minecraft:attack_knockback",
        legacy_id: Some("minecraft:generic.attack_knockback"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 5.0,
        default_modify: true,
        default_max: DEFAULT_NEW_MAX,
        setting_key: Some("max.attack_knockback"),
    },
    AttributeBaseline {
        id: "minecraft:attack_speed",
        legacy_id: Some("minecraft:generic.attack_speed"),
        default: 4.0,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:below_name_distance",
        legacy_id: None,
        default: 10.0,
        vanilla_min: 0.0,
        vanilla_max: 512.0,
        default_modify: false,
        default_max: 512.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:block_break_speed",
        legacy_id: Some("minecraft:player.block_break_speed"),
        default: 1.0,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:block_interaction_range",
        legacy_id: Some("minecraft:player.block_interaction_range"),
        default: 4.5,
        vanilla_min: 0.0,
        vanilla_max: 64.0,
        default_modify: false,
        default_max: 64.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:bounciness",
        legacy_id: None,
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:burning_time",
        legacy_id: Some("minecraft:generic.burning_time"),
        default: 1.0,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:camera_distance",
        legacy_id: None,
        default: 4.0,
        vanilla_min: 0.0,
        vanilla_max: 32.0,
        default_modify: false,
        default_max: 32.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:entity_interaction_range",
        legacy_id: Some("minecraft:player.entity_interaction_range"),
        default: 3.0,
        vanilla_min: 0.0,
        vanilla_max: 64.0,
        default_modify: false,
        default_max: 64.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:explosion_knockback_resistance",
        legacy_id: Some("minecraft:generic.explosion_knockback_resistance"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:fall_damage_multiplier",
        legacy_id: Some("minecraft:generic.fall_damage_multiplier"),
        default: 1.0,
        vanilla_min: 0.0,
        vanilla_max: 100.0,
        default_modify: false,
        default_max: 100.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:flying_speed",
        legacy_id: Some("minecraft:generic.flying_speed"),
        default: 0.4,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:follow_range",
        legacy_id: Some("minecraft:generic.follow_range"),
        default: 32.0,
        vanilla_min: 0.0,
        vanilla_max: 2048.0,
        default_modify: false,
        default_max: 2048.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:friction_modifier",
        legacy_id: None,
        default: 1.0,
        vanilla_min: 0.0,
        vanilla_max: 2048.0,
        default_modify: false,
        default_max: 2048.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:gravity",
        legacy_id: Some("minecraft:generic.gravity"),
        default: 0.08,
        vanilla_min: -1.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:jump_strength",
        legacy_id: Some("minecraft:generic.jump_strength"),
        default: 0.419_999_986_886_978_15,
        vanilla_min: 0.0,
        vanilla_max: 32.0,
        default_modify: false,
        default_max: 32.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:knockback_resistance",
        legacy_id: Some("minecraft:generic.knockback_resistance"),
        default: 0.0,
        vanilla_min: -2.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:luck",
        legacy_id: Some("minecraft:generic.luck"),
        default: 0.0,
        vanilla_min: -1024.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:max_absorption",
        legacy_id: Some("minecraft:generic.max_absorption"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 2048.0,
        default_modify: false,
        default_max: 2048.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:max_health",
        legacy_id: Some("minecraft:generic.max_health"),
        default: 20.0,
        vanilla_min: 1.0,
        vanilla_max: 1024.0,
        default_modify: true,
        default_max: DEFAULT_NEW_MAX,
        setting_key: Some("max.max_health"),
    },
    AttributeBaseline {
        id: "minecraft:mining_efficiency",
        legacy_id: Some("minecraft:player.mining_efficiency"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:movement_efficiency",
        legacy_id: Some("minecraft:generic.movement_efficiency"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:movement_speed",
        legacy_id: Some("minecraft:generic.movement_speed"),
        default: 0.7,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:name_tag_distance",
        legacy_id: None,
        default: 64.0,
        vanilla_min: 0.0,
        vanilla_max: 512.0,
        default_modify: false,
        default_max: 512.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:oxygen_bonus",
        legacy_id: Some("minecraft:generic.oxygen_bonus"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:safe_fall_distance",
        legacy_id: Some("minecraft:generic.safe_fall_distance"),
        default: 3.0,
        vanilla_min: -1024.0,
        vanilla_max: 1024.0,
        default_modify: false,
        default_max: 1024.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:scale",
        legacy_id: Some("minecraft:generic.scale"),
        default: 1.0,
        vanilla_min: 0.0625,
        vanilla_max: 16.0,
        default_modify: false,
        default_max: 16.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:sneaking_speed",
        legacy_id: Some("minecraft:player.sneaking_speed"),
        default: 0.3,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:spawn_reinforcements",
        legacy_id: Some("minecraft:zombie.spawn_reinforcements"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:step_height",
        legacy_id: Some("minecraft:generic.step_height"),
        default: 0.6,
        vanilla_min: 0.0,
        vanilla_max: 10.0,
        default_modify: false,
        default_max: 10.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:submerged_mining_speed",
        legacy_id: Some("minecraft:player.submerged_mining_speed"),
        default: 0.2,
        vanilla_min: 0.0,
        vanilla_max: 20.0,
        default_modify: false,
        default_max: 20.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:sweeping_damage_ratio",
        legacy_id: Some("minecraft:player.sweeping_damage_ratio"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:tempt_range",
        legacy_id: None,
        default: 10.0,
        vanilla_min: 0.0,
        vanilla_max: 2048.0,
        default_modify: false,
        default_max: 2048.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:water_movement_efficiency",
        legacy_id: Some("minecraft:generic.water_movement_efficiency"),
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 1.0,
        default_modify: false,
        default_max: 1.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:waypoint_receive_range",
        legacy_id: None,
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 60_000_000.0,
        default_modify: false,
        default_max: 60_000_000.0,
        setting_key: None,
    },
    AttributeBaseline {
        id: "minecraft:waypoint_transmit_range",
        legacy_id: None,
        default: 0.0,
        vanilla_min: 0.0,
        vanilla_max: 60_000_000.0,
        default_modify: false,
        default_max: 60_000_000.0,
        setting_key: None,
    },
];

/// Returns the five core attributes widened to `1_000_000.0` by default.
pub fn default_override_attributes() -> impl Iterator<Item = &'static AttributeBaseline> {
    VANILLA_ATTRIBUTES.iter().filter(|a| a.default_modify)
}

/// Safe lower bound for an Options > Mods cap slider.
///
/// Guarantees `slider_min > vanilla_min` and `slider_min >= default` so users
/// cannot accidentally drag a slider to `min == vanilla_min` and trigger
/// upstream's `MinNotLessThanMax` error.
pub fn slider_min_for(base: &AttributeBaseline) -> f64 {
    base.default.max(base.vanilla_min + 1.0)
}

/// Checks whether a string is a valid identifier segment or namespaced identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Checks whether a string is a valid `namespace:path` identifier accepted by Horizon.
pub fn is_valid_namespaced_id(id: &str) -> bool {
    let Some((ns, path)) = id.split_once(':') else {
        return false;
    };
    if ns.is_empty() || path.is_empty() || path.contains(':') {
        return false;
    }
    let valid_ns = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.');
    let valid_path = |b: u8| valid_ns(b) || b == b'/';
    ns.bytes().all(valid_ns) && path.bytes().all(valid_path)
}

/// Canonicalizes a raw attribute identifier (adding `minecraft:` when omitted and
/// mapping legacy 1.21.1 `generic.` / `player.` / `zombie.` prefixes to 26.4.1 IDs).
pub fn canonical_attribute_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let qualified = if trimmed.contains(':') {
        trimmed.to_owned()
    } else {
        format!("minecraft:{trimmed}")
    };
    if let Some(base) = find_baseline_exact_or_legacy(&qualified) {
        return base.id.to_owned();
    }
    qualified
}

/// Looks up a vanilla baseline by canonical 26.4.1 ID or legacy 1.21.1 ID.
pub fn find_baseline(id: &str) -> Option<&'static AttributeBaseline> {
    let trimmed = id.trim();
    let qualified = if trimmed.contains(':') {
        trimmed.to_owned()
    } else {
        format!("minecraft:{trimmed}")
    };
    find_baseline_exact_or_legacy(&qualified)
}

fn find_baseline_exact_or_legacy(qualified: &str) -> Option<&'static AttributeBaseline> {
    VANILLA_ATTRIBUTES
        .iter()
        .find(|a| a.id == qualified || a.legacy_id == Some(qualified))
}

/// Per-attribute configuration matching upstream `RangeConfig` JSON layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeConfig {
    /// Whether this attribute's range should be modified.
    pub modify_range: bool,
    /// Configured lower bound.
    pub min: f64,
    /// Configured upper bound.
    pub max: f64,
}

impl RangeConfig {
    /// Default config for a known vanilla attribute baseline.
    pub fn default_for(base: &AttributeBaseline) -> Self {
        Self {
            modify_range: base.default_modify,
            min: base.vanilla_min,
            max: base.default_max,
        }
    }

    /// Relative path inside `config/` matching upstream `ConfigManager.load("attributefix/<ns>/<path>")`.
    pub fn config_file_path(id: &str) -> Option<String> {
        if !is_valid_namespaced_id(id) {
            return None;
        }
        let (ns, path) = id.split_once(':')?;
        if path.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
            return None;
        }
        Some(format!("{MOD_ID}/{ns}/{path}.json"))
    }

    /// Recovers the attribute ID from a relative config path like `attributefix/minecraft/max_health.json`.
    pub fn attribute_id_from_config_path(rel_path: &str) -> Option<String> {
        let prefix = format!("{MOD_ID}/");
        let rest = rel_path.strip_prefix(&prefix)?.strip_suffix(".json")?;
        let (ns, path) = rest.split_once('/')?;
        let id = format!("{ns}:{path}");
        is_valid_namespaced_id(&id).then_some(id)
    }

    /// Serializes to clean Prickle-compatible JSON.
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"modify_range\": {},\n  \"min\": {},\n  \"max\": {}\n}}\n",
            self.modify_range,
            format_json_f64(self.min),
            format_json_f64(self.max)
        )
    }

    /// Parses a Prickle-compatible JSON object containing `modify_range`, `min`, and `max`.
    pub fn parse_json(text: &str) -> Result<Self, ConfigParseError> {
        let mut parser = JsonParser::new(text);
        parser.skip_ws();
        parser.expect_byte(b'{')?;
        parser.skip_ws();

        let mut modify_range: Option<bool> = None;
        let mut min: Option<f64> = None;
        let mut max: Option<f64> = None;

        if parser.peek() == Some(b'}') {
            return Err(ConfigParseError::MissingField("modify_range"));
        }

        loop {
            parser.skip_ws();
            let key = parser.parse_string()?;
            parser.skip_ws();
            parser.expect_byte(b':')?;
            parser.skip_ws();
            match key.as_str() {
                "modify_range" => modify_range = Some(parser.parse_bool()?),
                "min" => min = Some(parser.parse_number()?),
                "max" => max = Some(parser.parse_number()?),
                _ => parser.skip_value()?,
            }
            parser.skip_ws();
            match parser.peek() {
                Some(b',') => {
                    parser.pos += 1;
                    // Allow trailing comma? Reject per strict JSON.
                    parser.skip_ws();
                    if parser.peek() == Some(b'}') {
                        return Err(ConfigParseError::Syntax("trailing comma"));
                    }
                }
                Some(b'}') => {
                    parser.pos += 1;
                    break;
                }
                _ => return Err(ConfigParseError::Syntax("expected ',' or '}'")),
            }
        }

        parser.skip_ws();
        if parser.pos != parser.bytes.len() {
            return Err(ConfigParseError::Syntax("unexpected trailing characters"));
        }

        Ok(Self {
            modify_range: modify_range.ok_or(ConfigParseError::MissingField("modify_range"))?,
            min: min.ok_or(ConfigParseError::MissingField("min"))?,
            max: max.ok_or(ConfigParseError::MissingField("max"))?,
        })
    }
}

/// Format an `f64` cleanly for JSON (preserving `.0` for integer floats so Prickle/Java parses cleanly).
pub fn format_json_f64(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_owned();
    }
    let s = format!("{value}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

/// Format an `f64` compactly for chat/command display.
pub fn format_display_f64(value: f64) -> String {
    let normalized = if value == 0.0 { 0.0 } else { value };
    if normalized.is_finite() && normalized.fract() == 0.0 && normalized.abs() < 1e15 {
        format!("{normalized:.0}")
    } else {
        format!("{normalized}")
    }
}

/// Parse a Horizon `SettingKind::Range` serialized value (stringified `f64`).
pub fn parse_setting_f64(raw: &str) -> Option<f64> {
    let v = raw.trim().parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

/// Parse a Horizon `SettingKind::Toggle` serialized value.
pub fn parse_setting_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Errors produced when parsing a `RangeConfig` JSON file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigParseError {
    Syntax(&'static str),
    MissingField(&'static str),
    InvalidNumber,
    InvalidBool,
    InvalidString,
}

impl fmt::Display for ConfigParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(msg) => write!(f, "JSON syntax error: {msg}"),
            Self::MissingField(field) => write!(f, "missing required field '{field}'"),
            Self::InvalidNumber => f.write_str("invalid or non-finite JSON number"),
            Self::InvalidBool => f.write_str("expected boolean 'true' or 'false'"),
            Self::InvalidString => f.write_str("invalid JSON string"),
        }
    }
}

/// Errors produced when validating a `RangeConfig` before applying it.
#[derive(Clone, Debug, PartialEq)]
pub enum RangeError {
    InvalidId(String),
    NotFinite { id: String, min: f64, max: f64 },
    MinNotLessThanMax { id: String, min: f64, max: f64 },
    DefaultOutsideBounds { id: String, default: f64, min: f64, max: f64 },
}

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId(id) => write!(f, "Invalid attribute identifier: {id}"),
            Self::NotFinite { id, min, max } => {
                write!(f, "Attribute bounds must be finite: Attribute={id} Min={min} Max={max}")
            }
            Self::MinNotLessThanMax { id, min, max } => {
                // Exact upstream AttributeFix error message wording.
                write!(
                    f,
                    "User Error: A minimum can not exceed or equal a maximum value! Attribute={id} Min={min} Max={max}"
                )
            }
            Self::DefaultOutsideBounds { id, default, min, max } => {
                write!(
                    f,
                    "Attribute default {default} is outside configured bounds [{min}, {max}] for {id}"
                )
            }
        }
    }
}

/// A validated attribute widening request ready for `Registrar::widen_attribute_bounds`.
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedBounds {
    /// Target attribute ID present in the registry.
    pub id: String,
    /// Configured `min` value from config/settings.
    pub requested_min: f64,
    /// Configured `max` value from config/settings.
    pub requested_max: f64,
    /// Effective lower bound submitted to Horizon (`vanilla_min.min(requested_min)`).
    pub min: f64,
    /// Effective upper bound submitted to Horizon (`vanilla_max.max(requested_max)`).
    pub max: f64,
    /// True if Horizon cannot lower the vanilla maximum down to `requested_max`.
    pub narrowed_max: bool,
    /// True if Horizon cannot raise the vanilla minimum up to `requested_min`.
    pub narrowed_min: bool,
    /// Upstream-style log lines describing changes.
    pub log_lines: Vec<String>,
}

/// Validates `config` for `id` (against `baseline` if known) and returns the
/// effective Horizon widening request, or `Ok(None)` if `modify_range` is `false`.
pub fn validate_and_resolve(
    id: &str,
    config: &RangeConfig,
    baseline: Option<&AttributeBaseline>,
) -> Result<Option<AppliedBounds>, RangeError> {
    if !config.modify_range {
        return Ok(None);
    }
    if !is_valid_namespaced_id(id) {
        return Err(RangeError::InvalidId(id.to_owned()));
    }
    if !config.min.is_finite() || !config.max.is_finite() {
        return Err(RangeError::NotFinite {
            id: id.to_owned(),
            min: config.min,
            max: config.max,
        });
    }
    if config.min >= config.max {
        return Err(RangeError::MinNotLessThanMax {
            id: id.to_owned(),
            min: config.min,
            max: config.max,
        });
    }

    let (eff_min, eff_max, narrowed_min, narrowed_max, log_lines) = if let Some(b) = baseline {
        if !(config.min..=config.max).contains(&b.default) {
            return Err(RangeError::DefaultOutsideBounds {
                id: id.to_owned(),
                default: b.default,
                min: config.min,
                max: config.max,
            });
        }
        let mut lines = Vec::new();
        let n_min = config.min > b.vanilla_min;
        let n_max = config.max < b.vanilla_max;
        let e_min = b.vanilla_min.min(config.min);
        let e_max = b.vanilla_max.max(config.max);
        if e_min != b.vanilla_min {
            lines.push(format!(
                "Changing minimum value for {id} from {} to {}.",
                format_display_f64(b.vanilla_min),
                format_display_f64(e_min)
            ));
        }
        if e_max != b.vanilla_max {
            lines.push(format!(
                "Changing maximum value for {id} from {} to {}.",
                format_display_f64(b.vanilla_max),
                format_display_f64(e_max)
            ));
        }
        if n_min || n_max {
            lines.push(format!(
                "Note: Horizon widen_attribute_bounds cannot narrow {id} inside vanilla bounds [{}, {}].",
                format_display_f64(b.vanilla_min),
                format_display_f64(b.vanilla_max)
            ));
        }
        (e_min, e_max, n_min, n_max, lines)
    } else {
        (
            config.min,
            config.max,
            false,
            false,
            vec![format!(
                "Widening bounds for {id} to [{}, {}].",
                format_display_f64(config.min),
                format_display_f64(config.max)
            )],
        )
    };

    Ok(Some(AppliedBounds {
        id: id.to_owned(),
        requested_min: config.min,
        requested_max: config.max,
        min: eff_min,
        max: eff_max,
        narrowed_min,
        narrowed_max,
        log_lines,
    }))
}

/// Complete deterministic resolution result produced during `Hooks::register`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartupResolution {
    /// Whether AttributeFix is enabled (via `enabled` toggle setting).
    pub enabled: bool,
    /// Effective widenings to pass to `Registrar::widen_attribute_bounds` (sorted by ID).
    pub applied: Vec<AppliedBounds>,
    /// Validation errors encountered (logged honestly without crashing unrelated mods).
    pub errors: Vec<String>,
    /// Active config snapshot for every managed attribute (canonical ID -> RangeConfig).
    pub active_configs: BTreeMap<String, RangeConfig>,
}

/// Resolves all startup attribute widenings deterministically.
///
/// Precedence per attribute:
/// 1. Default `RangeConfig` (5 core attributes widened to `1_000_000.0`, other 35 unchanged).
/// 2. On-disk JSON config overrides (`config/attributefix/<ns>/<path>.json`).
/// 3. Explicit Options > Mods slider overrides when different from default.
///
/// When `registered_attributes` is `Some(list)`, only attributes actually present in
/// that registry list are emitted (preventing Horizon load refusals for missing IDs).
pub fn resolve_startup_widenings(
    enabled: bool,
    registered_attributes: Option<&[String]>,
    file_overrides: &BTreeMap<String, RangeConfig>,
    setting_max_overrides: &BTreeMap<String, f64>,
) -> StartupResolution {
    let mut configs: BTreeMap<String, RangeConfig> = BTreeMap::new();
    for base in VANILLA_ATTRIBUTES {
        configs.insert(base.id.to_owned(), RangeConfig::default_for(base));
    }

    for (raw_id, cfg) in file_overrides {
        let id = canonical_attribute_id(raw_id);
        if is_valid_namespaced_id(&id) {
            configs.insert(id, *cfg);
        }
    }

    for base in default_override_attributes() {
        if let Some(key) = base.setting_key
            && let Some(&slider_max) = setting_max_overrides.get(key)
            && slider_max.is_finite()
            && (slider_max - base.default_max).abs() > f64::EPSILON
        {
            let entry = configs
                .entry(base.id.to_owned())
                .or_insert_with(|| RangeConfig::default_for(base));
            entry.modify_range = true;
            entry.max = slider_max;
        }
    }

    let mut res = StartupResolution {
        enabled,
        applied: Vec::new(),
        errors: Vec::new(),
        active_configs: configs.clone(),
    };

    if !enabled {
        return res;
    }

    for (canon_id, cfg) in &configs {
        if !cfg.modify_range {
            continue;
        }
        let baseline = find_baseline(canon_id);
        let target_id = match registered_attributes {
            Some(list) => match pick_registered_id(canon_id, baseline, list) {
                Some(found) => found,
                None => continue,
            },
            None => canon_id.clone(),
        };

        match validate_and_resolve(&target_id, cfg, baseline) {
            Ok(Some(applied)) => res.applied.push(applied),
            Ok(None) => {}
            Err(err) => res.errors.push(err.to_string()),
        }
    }

    res
}

fn pick_registered_id(
    canon_id: &str,
    baseline: Option<&AttributeBaseline>,
    registered: &[String],
) -> Option<String> {
    if registered.iter().any(|r| r == canon_id) {
        return Some(canon_id.to_owned());
    }
    if let Some(legacy) = baseline.and_then(|b| b.legacy_id)
        && registered.iter().any(|r| r == legacy)
    {
        return Some(legacy.to_owned());
    }
    None
}

/// Formats a concise summary for `/attributefix` and `/attributefix list`.
pub fn format_list_report(
    enabled: bool,
    applied: &[AppliedBounds],
    pending_restart_count: usize,
) -> String {
    format_list_report_with_errors(enabled, applied, pending_restart_count, 0)
}

/// Formats a concise summary for `/attributefix` and `/attributefix list`,
/// including any recorded config/validation error count.
pub fn format_list_report_with_errors(
    enabled: bool,
    applied: &[AppliedBounds],
    pending_restart_count: usize,
    error_count: usize,
) -> String {
    if !enabled {
        return format!(
            "[AttributeFix] Disabled via mod setting (enabled=false){}.",
            error_suffix(error_count)
        );
    }
    if applied.is_empty() {
        return format!(
            "[AttributeFix] Enabled, 0 attribute ranges widened{}{}.",
            pending_suffix(pending_restart_count),
            error_suffix(error_count)
        );
    }
    let mut parts = Vec::with_capacity(applied.len());
    for entry in applied {
        let short = entry.id.strip_prefix("minecraft:").unwrap_or(&entry.id);
        parts.push(format!(
            "{short} [{}..{}]",
            format_display_f64(entry.min),
            format_display_f64(entry.max)
        ));
    }
    format!(
        "[AttributeFix] Widened {} attributes: {}{}{}.",
        applied.len(),
        parts.join(", "),
        pending_suffix(pending_restart_count),
        error_suffix(error_count)
    )
}

fn error_suffix(error_count: usize) -> String {
    if error_count == 0 {
        String::new()
    } else if error_count == 1 {
        " (1 error; run /attributefix errors)".to_owned()
    } else {
        format!(" ({error_count} errors; run /attributefix errors)")
    }
}

/// Formats recorded load/reload/validation errors for `/attributefix errors`.
pub fn format_errors_report(errors: &[String]) -> String {
    if errors.is_empty() {
        return "[AttributeFix] 0 errors recorded.".to_owned();
    }
    let shown: Vec<&str> = errors.iter().take(5).map(String::as_str).collect();
    if errors.len() > 5 {
        format!(
            "[AttributeFix] {} errors (showing first 5): {}",
            errors.len(),
            shown.join(" | ")
        )
    } else {
        format!("[AttributeFix] {} error(s): {}", errors.len(), shown.join(" | "))
    }
}

fn pending_suffix(pending_restart_count: usize) -> String {
    if pending_restart_count == 0 {
        String::new()
    } else if pending_restart_count == 1 {
        " (1 config change pending restart)".to_owned()
    } else {
        format!(" ({pending_restart_count} config changes pending restart)")
    }
}

/// Formats detailed attribute information for `/attributefix info <attribute>`.
pub fn format_info_report(
    raw_query: &str,
    applied: &[AppliedBounds],
    active_configs: &BTreeMap<String, RangeConfig>,
    pending_configs: &BTreeMap<String, RangeConfig>,
) -> String {
    let canon = canonical_attribute_id(raw_query);
    if canon.is_empty() || !is_valid_namespaced_id(&canon) {
        return format!("[AttributeFix] Invalid attribute id: {raw_query}");
    }
    let baseline = find_baseline(&canon);
    let active = applied.iter().find(|a| a.id == canon || baseline.is_some_and(|b| b.legacy_id == Some(a.id.as_str())));
    let cfg = active_configs.get(&canon).copied();
    let pending = pending_configs.get(&canon).copied();

    let mut out = format!("[AttributeFix] {canon}");
    if let Some(b) = baseline {
        out.push_str(&format!(
            " | vanilla [{}..{}] (default {})",
            format_display_f64(b.vanilla_min),
            format_display_f64(b.vanilla_max),
            format_display_f64(b.default)
        ));
    }
    if let Some(a) = active {
        out.push_str(&format!(
            " | active [{}..{}]",
            format_display_f64(a.min),
            format_display_f64(a.max)
        ));
        if a.narrowed_min || a.narrowed_max {
            out.push_str(" (narrowing ignored by Horizon)");
        }
    } else if let Some(c) = cfg {
        if c.modify_range {
            out.push_str(&format!(
                " | configured [{}..{}] (not applied)",
                format_display_f64(c.min),
                format_display_f64(c.max)
            ));
        } else {
            out.push_str(" | modify_range=false");
        }
    } else {
        out.push_str(" | unmanaged attribute");
    }
    if let Some(p) = pending {
        out.push_str(&format!(
            " | pending restart: modify_range={}, [{}..{}]",
            p.modify_range,
            format_display_f64(p.min),
            format_display_f64(p.max)
        ));
    }
    out
}

/// Checks whether a newly reloaded config differs from the active load-time config.
pub fn config_changed(active: Option<&RangeConfig>, reloaded: &RangeConfig) -> bool {
    match active {
        None => reloaded.modify_range,
        Some(prev) => {
            prev.modify_range != reloaded.modify_range
                || (prev.min - reloaded.min).abs() > f64::EPSILON
                || (prev.max - reloaded.max).abs() > f64::EPSILON
        }
    }
}

/// Command parsed from `/attributefix ...`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModCommand {
    List,
    Info(String),
    Errors,
}

/// Parses a parsed Horizon command invocation (`literals` + optional `attribute` arg).
pub fn parse_command_parts(literals: &[&str], attribute_arg: Option<&str>) -> Option<ModCommand> {
    match literals {
        [MOD_ID] | [MOD_ID, "list"] => Some(ModCommand::List),
        [MOD_ID, "errors"] => Some(ModCommand::Errors),
        [MOD_ID, "info"] => Some(ModCommand::Info(attribute_arg?.to_owned())),
        _ => None,
    }
}

/// Parses a mod command line (without leading slash) belonging to `attributefix`.
pub fn parse_command(line: &str) -> Option<ModCommand> {
    let trimmed = line.trim().strip_prefix('/').unwrap_or(line.trim());
    let mut parts = trimmed.split_whitespace();
    match parts.next()? {
        MOD_ID => {}
        _ => return None,
    }
    match parts.next() {
        None | Some("list") if parts.next().is_none() => Some(ModCommand::List),
        Some("errors") if parts.next().is_none() => Some(ModCommand::Errors),
        Some("info") => {
            let arg = parts.next()?;
            if parts.next().is_some() {
                return None;
            }
            Some(ModCommand::Info(arg.to_owned()))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency strict JSON parser for RangeConfig files
// ---------------------------------------------------------------------------

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), ConfigParseError> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(ConfigParseError::Syntax("unexpected character"))
        }
    }

    fn parse_bool(&mut self) -> Result<bool, ConfigParseError> {
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Ok(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Ok(false)
        } else {
            Err(ConfigParseError::InvalidBool)
        }
    }

    fn parse_string(&mut self) -> Result<String, ConfigParseError> {
        self.expect_byte(b'"').map_err(|_| ConfigParseError::InvalidString)?;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.peek().ok_or(ConfigParseError::InvalidString)?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let unit = self.parse_hex4()?;
                            let ch = if (0xD800..=0xDBFF).contains(&unit) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err(ConfigParseError::InvalidString);
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(ConfigParseError::InvalidString);
                                }
                                let code = 0x10000
                                    + (((unit as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                char::from_u32(code).ok_or(ConfigParseError::InvalidString)?
                            } else if (0xDC00..=0xDFFF).contains(&unit) {
                                return Err(ConfigParseError::InvalidString);
                            } else {
                                char::from_u32(unit as u32).ok_or(ConfigParseError::InvalidString)?
                            };
                            out.push(ch);
                        }
                        _ => return Err(ConfigParseError::InvalidString),
                    }
                }
                c if c < 0x20 => return Err(ConfigParseError::InvalidString),
                _ => {
                    // Safe UTF-8 copy
                    let start = self.pos - 1;
                    while let Some(nb) = self.peek() {
                        if nb == b'"' || nb == b'\\' || nb < 0x20 {
                            break;
                        }
                        self.pos += 1;
                    }
                    let slice = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| ConfigParseError::InvalidString)?;
                    out.push_str(slice);
                }
            }
        }
        Err(ConfigParseError::InvalidString)
    }

    fn parse_hex4(&mut self) -> Result<u16, ConfigParseError> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or(ConfigParseError::InvalidString)?;
        self.pos += 4;
        let s = std::str::from_utf8(slice).map_err(|_| ConfigParseError::InvalidString)?;
        if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ConfigParseError::InvalidString);
        }
        u16::from_str_radix(s, 16).map_err(|_| ConfigParseError::InvalidString)
    }

    fn parse_number(&mut self) -> Result<f64, ConfigParseError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let int_start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == int_start {
            return Err(ConfigParseError::InvalidNumber);
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos == frac_start {
                return Err(ConfigParseError::InvalidNumber);
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos == exp_start {
                return Err(ConfigParseError::InvalidNumber);
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| ConfigParseError::InvalidNumber)?;
        let value = slice.parse::<f64>().map_err(|_| ConfigParseError::InvalidNumber)?;
        if !value.is_finite() {
            return Err(ConfigParseError::InvalidNumber);
        }
        Ok(value)
    }

    fn skip_value(&mut self) -> Result<(), ConfigParseError> {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => {
                self.parse_string()?;
                Ok(())
            }
            Some(b't' | b'f') => {
                self.parse_bool()?;
                Ok(())
            }
            Some(b'n') => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(())
                } else {
                    Err(ConfigParseError::Syntax("expected null"))
                }
            }
            Some(b'-' | b'0'..=b'9') => {
                self.parse_number()?;
                Ok(())
            }
            Some(b'[') => {
                self.pos += 1;
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(());
                }
                loop {
                    self.skip_value()?;
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(());
                        }
                        _ => return Err(ConfigParseError::Syntax("expected ',' or ']'")),
                    }
                }
            }
            Some(b'{') => {
                self.pos += 1;
                self.skip_ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(());
                }
                loop {
                    self.skip_ws();
                    self.parse_string()?;
                    self.skip_ws();
                    self.expect_byte(b':')?;
                    self.skip_value()?;
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(());
                        }
                        _ => return Err(ConfigParseError::Syntax("expected ',' or '}'")),
                    }
                }
            }
            _ => Err(ConfigParseError::Syntax("unexpected token")),
        }
    }
}
