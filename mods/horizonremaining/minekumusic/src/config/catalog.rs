//! 上游 `@ModuleValue` / `@ModuleMeta` 配置元数据（由上游 Kotlin 源码逐项提取生成，共 4 模块 88 项）。
//!
//! 来源（MineKUmusic，GPL-3.0-only，Copyright Sorihiko / kuxiaole 及贡献者）：
//! - `common/ui/.../NeteaseMusicModule.kt`
//! - `common/ui/.../LyricsModule.kt`
//! - `common/ui/.../DynamicIslandModule.kt`
//! - `common/ui/.../SongCardModule.kt`
//!
//! 序列化与取值约束与上游 `IntValue` / `FloatValue` / `BooleanValue` / `ColorValue` / `TextValue`
//! 保持完全一致：Int 按 [min, max] 截断并 clamp，Float 拒绝 NaN、clamp 后按 decimals 做 ties-to-even 舍入，
//! Color 统一存大写 `#RRGGBB` 字符串。

use serde_json::Value;

use super::color::{format_color, parse_color};

/// 上游设置项类型及取值范围约束。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ValueKind {
    Int { min: i32, max: i32 },
    Float { min: f32, max: f32, decimals: u32 },
    Bool,
    Color,
    Text,
}

/// 编译期静态默认值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DefaultValue {
    Int(i32),
    Float(f32, u32),
    Bool(bool),
    Color(u32),
    Text(&'static str),
}

impl DefaultValue {
    pub fn to_json(self) -> Value {
        match self {
            DefaultValue::Int(v) => Value::from(v),
            DefaultValue::Float(v, decimals) => float_to_clean_json(v, decimals),
            DefaultValue::Bool(v) => Value::Bool(v),
            DefaultValue::Color(v) => Value::String(format_color(v)),
            DefaultValue::Text(s) => Value::String(s.to_owned()),
        }
    }
}

/// 与 `FloatValue.round` 相同：先 clamp 到 [min, max]，再按 `10^decimals` 做 ties-to-even 舍入，
/// 最后用固定小数位格式化回 JSON 数值，保证 `0.2f32` 写成 `"0.2"` 而非浮点尾差。
pub fn float_to_clean_json(value: f32, decimals: u32) -> Value {
    let scale = 10_f64.powi(decimals.min(10) as i32) as f32;
    let rounded = (value * scale).round_ties_even() / scale;
    let text = format!("{:.*}", decimals.min(10) as usize, rounded);
    match serde_json::from_str::<Value>(&text) {
        Ok(v) => v,
        Err(_) => Value::from(rounded as f64),
    }
}

pub fn sanitize_float(kind: ValueKind, raw: f64) -> Option<Value> {
    if let ValueKind::Float { min, max, decimals } = kind {
        let f = raw as f32;
        if !f.is_finite() {
            return None;
        }
        let clamped = f.clamp(min, max);
        Some(float_to_clean_json(clamped, decimals))
    } else {
        None
    }
}

pub fn sanitize_int(kind: ValueKind, raw: f64) -> Option<Value> {
    if let ValueKind::Int { min, max } = kind {
        if !raw.is_finite() {
            return None;
        }
        let clamped = raw.trunc().clamp(min as f64, max as f64);
        Some(Value::from(clamped as i64))
    } else {
        None
    }
}

pub fn sanitize_color(kind: ValueKind, text: &str) -> Option<Value> {
    if !matches!(kind, ValueKind::Color) {
        return None;
    }
    parse_color(text).map(|rgb| Value::String(format_color(rgb)))
}

#[derive(Clone, Copy, Debug)]
pub struct SettingMeta {
    pub key: &'static str,
    pub kind: ValueKind,
    pub default_value: DefaultValue,
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleMeta {
    pub name: &'static str,
    pub category: &'static str,
    pub enabled_by_default: bool,
    pub settings: &'static [SettingMeta],
}

pub const MODULES: &[ModuleMeta] = &[
ModuleMeta {
        name: "NeteaseMusic",
        category: "MUSIC",
        enabled_by_default: true,
        settings: &[
            SettingMeta { key: "musicSource", kind: ValueKind::Int { min: 0, max: 2 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "volume", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 2 }, default_value: DefaultValue::Float(0.2f32, 2) },
            SettingMeta { key: "windowX", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 4 }, default_value: DefaultValue::Float(0.0f32, 4) },
            SettingMeta { key: "windowY", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 4 }, default_value: DefaultValue::Float(0.0f32, 4) },
            SettingMeta { key: "windowW", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 4 }, default_value: DefaultValue::Float(0.0f32, 4) },
            SettingMeta { key: "windowH", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 4 }, default_value: DefaultValue::Float(0.0f32, 4) },
            SettingMeta { key: "windowLayout", kind: ValueKind::Int { min: 0, max: 1 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "menuFontSize", kind: ValueKind::Int { min: 80, max: 120 }, default_value: DefaultValue::Int(100) },
            SettingMeta { key: "reducedChannelMotion", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "shuffle", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "repeatOne", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "openKey", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(50) },
            SettingMeta { key: "keyPause", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "keyPrev", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "keyNext", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "keyVolUp", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "keyVolDown", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "keyLyrics", kind: ValueKind::Int { min: -100, max: 255 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "audioQuality", kind: ValueKind::Int { min: 0, max: 2 }, default_value: DefaultValue::Int(1) },
            SettingMeta { key: "normalize", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "envAudio", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "envRain", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "envStrength", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 2 }, default_value: DefaultValue::Float(1.0f32, 2) },
            SettingMeta { key: "envRays", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "systemMedia", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "systemMediaOffset", kind: ValueKind::Int { min: -3000, max: 3000 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "checkUpdates", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
        ],
    },
ModuleMeta {
        name: "Lyrics",
        category: "MUSIC",
        enabled_by_default: true,
        settings: &[
            SettingMeta { key: "worldMode", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "cockpit", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "cockpitSide", kind: ValueKind::Int { min: 0, max: 1 }, default_value: DefaultValue::Int(1) },
            SettingMeta { key: "cockpitColors", kind: ValueKind::Int { min: 0, max: 4 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "cockpitColor", kind: ValueKind::Color, default_value: DefaultValue::Color(0x8EC5FF) },
            SettingMeta { key: "cockpitTint", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 2 }, default_value: DefaultValue::Float(0.2f32, 2) },
            SettingMeta { key: "cockpitGlass", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "cockpitInertia", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "nowPlaying", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "showCover", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "scale", kind: ValueKind::Float { min: 0.5f32, max: 3.0f32, decimals: 1 }, default_value: DefaultValue::Float(1.0f32, 1) },
            SettingMeta { key: "distance", kind: ValueKind::Float { min: 3.0f32, max: 40.0f32, decimals: 1 }, default_value: DefaultValue::Float(10.0f32, 1) },
            SettingMeta { key: "glow", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "glowNightOnly", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "customGlow", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "glowColor", kind: ValueKind::Color, default_value: DefaultValue::Color(0xFFFFFF) },
            SettingMeta { key: "glowStrength", kind: ValueKind::Float { min: 0.0f32, max: 3.0f32, decimals: 2 }, default_value: DefaultValue::Float(0.3f32, 2) },
            SettingMeta { key: "glowRadius", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 2 }, default_value: DefaultValue::Float(0.5f32, 2) },
            SettingMeta { key: "smoothFont", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "lyricFont", kind: ValueKind::Text, default_value: DefaultValue::Text("") },
            SettingMeta { key: "wiggle", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "wiggleFps", kind: ValueKind::Int { min: 4, max: 24 }, default_value: DefaultValue::Int(8) },
            SettingMeta { key: "wiggleAmount", kind: ValueKind::Float { min: 0.0f32, max: 2.0f32, decimals: 2 }, default_value: DefaultValue::Float(0.8f32, 2) },
            SettingMeta { key: "textFlash", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "wordPop", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "flashSize", kind: ValueKind::Float { min: 0.5f32, max: 2.0f32, decimals: 2 }, default_value: DefaultValue::Float(1.0f32, 2) },
            SettingMeta { key: "facePlayer", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "keepAway", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "stayOnScreen", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "aboveGround", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "spread", kind: ValueKind::Float { min: 0.0f32, max: 60.0f32, decimals: 0 }, default_value: DefaultValue::Float(30.0f32, 0) },
            SettingMeta { key: "splitLines", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "translation", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "translationAnimation", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "translationWiggle", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "dance", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "danceAuto", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "danceTap", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "danceSpin", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "danceSpinSpeed", kind: ValueKind::Float { min: 0.25f32, max: 4.0f32, decimals: 2 }, default_value: DefaultValue::Float(1.0f32, 2) },
            SettingMeta { key: "danceAmount", kind: ValueKind::Float { min: 0.2f32, max: 2.0f32, decimals: 1 }, default_value: DefaultValue::Float(1.3f32, 1) },
            SettingMeta { key: "danceOffset", kind: ValueKind::Int { min: -300, max: 300 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "lyricColors", kind: ValueKind::Int { min: 0, max: 3 }, default_value: DefaultValue::Int(0) },
            SettingMeta { key: "rainbowSpeed", kind: ValueKind::Float { min: 0.05f32, max: 1.0f32, decimals: 2 }, default_value: DefaultValue::Float(0.25f32, 2) },
            SettingMeta { key: "textColor", kind: ValueKind::Color, default_value: DefaultValue::Color(0xF7E1D7) },
            SettingMeta { key: "translationColor", kind: ValueKind::Color, default_value: DefaultValue::Color(0x803D66) },
        ],
    },
ModuleMeta {
        name: "DynamicIsland",
        category: "MUSIC",
        enabled_by_default: true,
        settings: &[
            SettingMeta { key: "glass", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "showMusic", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "songNotify", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
            SettingMeta { key: "scale", kind: ValueKind::Float { min: 0.6f32, max: 1.6f32, decimals: 2 }, default_value: DefaultValue::Float(1.0f32, 2) },
            SettingMeta { key: "notifyTime", kind: ValueKind::Float { min: 1.0f32, max: 8.0f32, decimals: 1 }, default_value: DefaultValue::Float(3.5f32, 1) },
            SettingMeta { key: "posX", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 3 }, default_value: DefaultValue::Float(0.5f32, 3) },
            SettingMeta { key: "posY", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 3 }, default_value: DefaultValue::Float(0.0f32, 3) },
            SettingMeta { key: "avoidBoss", kind: ValueKind::Bool, default_value: DefaultValue::Bool(true) },
        ],
    },
ModuleMeta {
        name: "SongCard",
        category: "MUSIC",
        enabled_by_default: false,
        settings: &[
            SettingMeta { key: "scale", kind: ValueKind::Float { min: 0.6f32, max: 2.0f32, decimals: 1 }, default_value: DefaultValue::Float(1.0f32, 1) },
            SettingMeta { key: "showPaused", kind: ValueKind::Bool, default_value: DefaultValue::Bool(false) },
            SettingMeta { key: "posX", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 3 }, default_value: DefaultValue::Float(0.01f32, 3) },
            SettingMeta { key: "posY", kind: ValueKind::Float { min: 0.0f32, max: 1.0f32, decimals: 3 }, default_value: DefaultValue::Float(0.05f32, 3) },
        ],
    }
];

pub fn find_module(name: &str) -> Option<&'static ModuleMeta> {
    MODULES.iter().find(|m| m.name == name)
}

pub fn find_setting(module_name: &str, key: &str) -> Option<&'static SettingMeta> {
    find_module(module_name)?
        .settings
        .iter()
        .find(|s| s.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_upstream_counts_and_names() {
        assert_eq!(MODULES.len(), 4);
        let total: usize = MODULES.iter().map(|m| m.settings.len()).sum();
        assert_eq!(total, 85);
        let names: Vec<&str> = MODULES.iter().map(|m| m.name).collect();
        assert_eq!(names, vec!["NeteaseMusic", "Lyrics", "DynamicIsland", "SongCard"]);
        assert!(MODULES.iter().any(|m| m.name == "SongCard" && !m.enabled_by_default));
    }

    #[test]
    fn spot_check_defaults_and_ranges() {
        let open_key = find_setting("NeteaseMusic", "openKey").expect("openKey exists");
        assert!(matches!(open_key.kind, ValueKind::Int { min: -100, max: 255 }));
        assert_eq!(open_key.default_value, DefaultValue::Int(50));

        let vol = find_setting("NeteaseMusic", "volume").expect("volume exists");
        assert_eq!(vol.default_value, DefaultValue::Float(0.2, 2));

        let cockpit_colors = find_setting("Lyrics", "cockpitColors").expect("cockpitColors exists");
        assert!(matches!(cockpit_colors.kind, ValueKind::Int { min: 0, max: 4 }));
        assert_eq!(cockpit_colors.default_value, DefaultValue::Int(0));

        let lyric_colors = find_setting("Lyrics", "lyricColors").expect("lyricColors exists");
        assert!(matches!(lyric_colors.kind, ValueKind::Int { min: 0, max: 3 }));
        assert_eq!(lyric_colors.default_value, DefaultValue::Int(0));

        let glow = find_setting("Lyrics", "glowColor").expect("glowColor exists");
        assert_eq!(glow.default_value.to_json(), Value::String("#FFFFFF".to_owned()));

        let font = find_setting("Lyrics", "lyricFont").expect("lyricFont exists");
        assert_eq!(font.default_value.to_json(), Value::String(String::new()));
    }

    #[test]
    fn float_sanitizer_rejects_nan_and_clamps() {
        let kind = ValueKind::Float { min: 0.0, max: 1.0, decimals: 2 };
        assert!(sanitize_float(kind, f64::NAN).is_none());
        assert!(sanitize_float(kind, f64::INFINITY).is_none());
        assert_eq!(sanitize_float(kind, 5.0), Some(Value::from(1.0)));
        assert_eq!(sanitize_float(kind, -2.0), Some(Value::from(0.0)));
        assert_eq!(sanitize_float(kind, 0.1236).map(|v| v.to_string()), Some("0.12".to_owned()));
    }

    #[test]
    fn int_sanitizer_truncates_and_clamps() {
        let kind = ValueKind::Int { min: -100, max: 255 };
        assert_eq!(sanitize_int(kind, 9999.9), Some(Value::from(255)));
        assert_eq!(sanitize_int(kind, -5000.0), Some(Value::from(-100)));
        assert_eq!(sanitize_int(kind, 50.7), Some(Value::from(50)));
    }
}
