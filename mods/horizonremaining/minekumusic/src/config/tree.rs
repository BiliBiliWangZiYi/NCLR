//! 与上游 `ConfigManager.kt` 完全对齐的配置树：
//! 根 JSON 为 `{ "<模块名>": { "enabled": bool, "values": { "<字段>": 原始值 } } }`。
//!
//! 读取规则与上游一致：
//! - 缺失模块 / 缺失字段保留默认；
//! - 单个字段值非法只跳过该字段（`applyValue` 抛错被 catch 跳过），绝不 panic；
//! - 整个 JSON 非法 / 非对象时由 `ConfigStore` 回退整份默认配置；
//! - 写出时只输出已注册模块的已声明 `@ModuleValue` 字段（与上游 `serialize()` 遍历 modules 一致）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::catalog::{
    MODULES, ValueKind, find_setting, sanitize_color, sanitize_float, sanitize_int,
};
use super::color::format_color;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModuleEntry {
    pub enabled: bool,
    pub values: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConfigTree {
    #[serde(flatten)]
    pub modules: BTreeMap<String, ModuleEntry>,
}

/// Gson `JsonPrimitive.getAsBoolean()` 语义：布尔原样返回，字符串忽略大小写等于 `"true"` 为 true（其余 false）。
fn parse_gson_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::String(s) => Some(s.eq_ignore_ascii_case("true")),
        _ => None,
    }
}

/// Gson `JsonPrimitive.getAsString()` 语义：字符串 / 数字 / 布尔均可转字符串。
fn gson_as_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Gson `JsonPrimitive.getAsInt()` 容错转换：数字直接取，字符串尝试按数字解析（失败返回 None 跳过）。
fn gson_as_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn sanitize_by_kind(kind: ValueKind, raw: &Value) -> Option<Value> {
    match kind {
        ValueKind::Int { .. } => gson_as_f64(raw).and_then(|v| sanitize_int(kind, v)),
        ValueKind::Float { .. } => gson_as_f64(raw).and_then(|v| sanitize_float(kind, v)),
        ValueKind::Bool => parse_gson_bool(raw).map(Value::Bool),
        ValueKind::Color => {
            gson_as_string(raw).and_then(|s| sanitize_color(kind, &s))
        }
        ValueKind::Text => gson_as_string(raw).map(Value::String),
    }
}

// 配置模型是后续 85 个设置项 UI（滑条、颜色选择器、文本框等）的统一读写接口，公共 getter/setter 成对声明。
#[allow(dead_code)]
impl ConfigTree {
    pub fn defaults() -> Self {
        let mut modules = BTreeMap::new();
        for meta in MODULES {
            let mut values = BTreeMap::new();
            for setting in meta.settings {
                values.insert(setting.key.to_owned(), setting.default_value.to_json());
            }
            modules.insert(
                meta.name.to_owned(),
                ModuleEntry {
                    enabled: meta.enabled_by_default,
                    values,
                },
            );
        }
        Self { modules }
    }

    /// 从已解析的 JSON 根值合并到默认配置上；单字段异常自动跳过保留默认。
    pub fn from_json_value(root: &Value) -> Self {
        let mut tree = Self::defaults();
        let Some(root_obj) = root.as_object() else {
            return tree;
        };

        for meta in MODULES {
            let Some(mod_val) = root_obj.get(meta.name).and_then(Value::as_object) else {
                continue;
            };
            if let Some(enabled_val) = mod_val.get("enabled").and_then(parse_gson_bool) {
                if let Some(entry) = tree.modules.get_mut(meta.name) {
                    entry.enabled = enabled_val;
                }
            }
            let values_obj = mod_val.get("values").and_then(Value::as_object);
            if let Some(values) = values_obj {
                if let Some(entry) = tree.modules.get_mut(meta.name) {
                    for setting in meta.settings {
                        if let Some(raw) = values.get(setting.key) {
                            if let Some(clean) = sanitize_by_kind(setting.kind, raw) {
                                entry.values.insert(setting.key.to_owned(), clean);
                            }
                        }
                    }
                }
            }
        }
        tree
    }

    pub fn to_pretty_json(&self) -> std::result::Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn module_enabled(&self, module: &str) -> Option<bool> {
        self.modules.get(module).map(|m| m.enabled)
    }

    pub fn set_module_enabled(&mut self, module: &str, enabled: bool) -> bool {
        if let Some(entry) = self.modules.get_mut(module) {
            if entry.enabled != enabled {
                entry.enabled = enabled;
                return true;
            }
        }
        false
    }

    pub fn get_bool(&self, module: &str, key: &str) -> Option<bool> {
        self.modules
            .get(module)?
            .values
            .get(key)
            .and_then(parse_gson_bool)
    }

    pub fn set_bool(&mut self, module: &str, key: &str, value: bool) -> bool {
        self.insert_clean(module, key, ValueKind::Bool, Value::Bool(value))
    }

    pub fn get_int(&self, module: &str, key: &str) -> Option<i32> {
        self.modules
            .get(module)?
            .values
            .get(key)?
            .as_f64()
            .map(|v| v as i32)
    }

    pub fn set_int(&mut self, module: &str, key: &str, value: i32) -> bool {
        self.set_raw_sanitized(module, key, &Value::from(value))
    }

    pub fn get_float(&self, module: &str, key: &str) -> Option<f32> {
        self.modules
            .get(module)?
            .values
            .get(key)?
            .as_f64()
            .map(|v| v as f32)
    }

    pub fn set_float(&mut self, module: &str, key: &str, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        self.set_raw_sanitized(module, key, &Value::from(value as f64))
    }

    pub fn get_color_hex(&self, module: &str, key: &str) -> Option<String> {
        self.modules
            .get(module)?
            .values
            .get(key)?
            .as_str()
            .map(str::to_owned)
    }

    pub fn set_color_hex(&mut self, module: &str, key: &str, hex_text: &str) -> bool {
        self.set_raw_sanitized(module, key, &Value::String(hex_text.to_owned()))
    }

    pub fn set_color_rgb(&mut self, module: &str, key: &str, rgb: u32) -> bool {
        self.set_color_hex(module, key, &format_color(rgb))
    }

    pub fn get_text(&self, module: &str, key: &str) -> Option<String> {
        self.modules
            .get(module)?
            .values
            .get(key)?
            .as_str()
            .map(str::to_owned)
    }

    pub fn set_text(&mut self, module: &str, key: &str, text: &str) -> bool {
        self.insert_clean(module, key, ValueKind::Text, Value::String(text.to_owned()))
    }

    pub fn set_raw_sanitized(&mut self, module: &str, key: &str, raw: &Value) -> bool {
        let Some(meta) = find_setting(module, key) else {
            return false;
        };
        let Some(clean) = sanitize_by_kind(meta.kind, raw) else {
            return false;
        };
        let Some(entry) = self.modules.get_mut(module) else {
            return false;
        };
        if entry.values.get(key) == Some(&clean) {
            return false;
        }
        entry.values.insert(key.to_owned(), clean);
        true
    }

    fn insert_clean(&mut self, module: &str, key: &str, kind: ValueKind, raw: Value) -> bool {
        let Some(meta) = find_setting(module, key) else {
            return false;
        };
        // 类型必须与声明完全一致（避免把 Text 写进 Bool 字段）。
        let type_matches = matches!(
            (kind, meta.kind),
            (ValueKind::Bool, ValueKind::Bool) | (ValueKind::Text, ValueKind::Text)
        );
        if !type_matches {
            return false;
        }
        let Some(clean) = sanitize_by_kind(kind, &raw) else {
            return false;
        };
        let Some(entry) = self.modules.get_mut(module) else {
            return false;
        };
        if entry.values.get(key) == Some(&clean) {
            return false;
        }
        entry.values.insert(key.to_owned(), clean);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_contain_all_declared_settings() {
        let tree = ConfigTree::defaults();
        assert_eq!(tree.modules.len(), 4);
        assert_eq!(tree.get_float("NeteaseMusic", "volume"), Some(0.2));
        assert_eq!(tree.get_int("NeteaseMusic", "openKey"), Some(50));
        assert_eq!(tree.get_bool("NeteaseMusic", "normalize"), Some(true));
        assert_eq!(
            tree.get_color_hex("Lyrics", "textColor"),
            Some("#F7E1D7".to_owned())
        );
        assert_eq!(tree.module_enabled("SongCard"), Some(false));
        assert_eq!(tree.module_enabled("Lyrics"), Some(true));
    }

    #[test]
    fn partial_and_bad_fields_skip_only_bad_values() {
        let raw = serde_json::json!({
            "NeteaseMusic": {
                "enabled": true,
                "values": {
                    "volume": 99.0,
                    "openKey": "not-a-number",
                    "shuffle": true
                }
            },
            "Lyrics": {
                "enabled": "false",
                "values": {
                    "textColor": "#abc",
                    "wiggleFps": 500
                }
            }
        });
        let tree = ConfigTree::from_json_value(&raw);
        // volume 超范围 -> clamp 到 1.0
        assert_eq!(tree.get_float("NeteaseMusic", "volume"), Some(1.0));
        // openKey 非数字 -> 保留默认 50
        assert_eq!(tree.get_int("NeteaseMusic", "openKey"), Some(50));
        assert_eq!(tree.get_bool("NeteaseMusic", "shuffle"), Some(true));
        assert_eq!(tree.module_enabled("Lyrics"), Some(false));
        assert_eq!(
            tree.get_color_hex("Lyrics", "textColor"),
            Some("#AABBCC".to_owned())
        );
        // wiggleFps 范围 4..=24 -> clamp 到 24
        assert_eq!(tree.get_int("Lyrics", "wiggleFps"), Some(24));
        // 未提供的模块使用默认
        assert_eq!(tree.module_enabled("DynamicIsland"), Some(true));
    }

    #[test]
    fn setters_respect_ranges_rounding_and_change_detection() {
        let mut tree = ConfigTree::defaults();
        assert!(tree.set_float("NeteaseMusic", "volume", 0.126));
        // 写入同样的值不会重复标脏
        assert!(!tree.set_float("NeteaseMusic", "volume", 0.13));
        assert_eq!(tree.get_float("NeteaseMusic", "volume"), Some(0.13));
        assert!(!tree.set_float("NeteaseMusic", "volume", f32::NAN));
        // 类型不匹配拒绝写入
        assert!(!tree.set_bool("NeteaseMusic", "volume", true));
        assert!(tree.set_color_hex("Lyrics", "glowColor", "123456"));
        assert_eq!(
            tree.get_color_hex("Lyrics", "glowColor"),
            Some("#123456".to_owned())
        );
    }

    #[test]
    fn json_layout_matches_gson_structure() {
        let tree = ConfigTree::defaults();
        let text = tree.to_pretty_json().expect("serialize defaults");
        let parsed: Value = serde_json::from_str(&text).expect("valid JSON");
        let root_obj = parsed.as_object().expect("root object");
        assert!(root_obj.contains_key("NeteaseMusic"));
        assert!(root_obj["Lyrics"].get("enabled").is_some());
        assert!(root_obj["Lyrics"].get("values").is_some());
        assert!(root_obj["Lyrics"].get("enabled").and_then(Value::as_bool).is_some());
        assert!(!text.contains("modules"), "flatten must not wrap under 'modules'");
    }
}
