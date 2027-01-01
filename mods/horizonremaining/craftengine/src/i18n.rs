//! Embedded upstream translations (`assets/craftengine/lang/*.json`, 18 keys).

pub const EN_US_JSON: &str = include_str!("lang/en_us.json");
pub const ZH_CN_JSON: &str = include_str!("lang/zh_cn.json");

pub fn parse_entries(json_text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(serde_json::Value::Object(map)) =
        serde_json::from_str::<serde_json::Value>(json_text)
    {
        let mut keys: Vec<String> = map.keys().cloned().collect();
        keys.sort();
        for k in keys {
            if let Some(v) = map.get(&k).and_then(|x| x.as_str()) {
                out.push((k, v.to_owned()));
            }
        }
    }
    out
}

pub fn en_us() -> Vec<(String, String)> {
    parse_entries(EN_US_JSON)
}

pub fn zh_cn() -> Vec<(String, String)> {
    parse_entries(ZH_CN_JSON)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn both_locales_have_exactly_18_keys_and_reload_message() {
        let en = en_us();
        let zh = zh_cn();
        assert_eq!(en.len(), 18);
        assert_eq!(zh.len(), 18);
        let en_map: HashMap<_, _> = en.into_iter().collect();
        let zh_map: HashMap<_, _> = zh.into_iter().collect();
        assert_eq!(
            en_map.get("craftengine.reload.success").map(String::as_str),
            Some("The configuration file has been reloaded.")
        );
        assert_eq!(
            zh_map.get("craftengine.reload.success").map(String::as_str),
            Some("已重新加载配置文件")
        );
        for k in en_map.keys() {
            assert!(zh_map.contains_key(k), "zh_cn missing {k}");
        }
    }
}
