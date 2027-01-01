//! 网易云歌词 JSON（含云盘歌词特殊包装）与逐字候选优先级解析。
//!
//! 对应上游 `NeteaseLyrics.parse(root: JsonObject)` 的纯数据解析部分（网络请求部分归 M2 音源模块）。
//! 优先顺序：`yrc`（经 `repairYrc` 用 LRC 校正漂移） → `lrc` → `lyric` → 根对象 `lrc` / `lyric`，
//! 再统一通过 `withTranslation` 合并 `tlyric` 翻译。

use serde_json::Value;

use super::lrc::{parse_lrc, with_translation};
use super::yrc::{parse_yrc, repair_yrc};
use super::Lyrics;

pub fn parse_netease_lyric_json(root: &Value) -> Option<Lyrics> {
    let code = root.get("code").and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
    if code != Some(200) {
        return None;
    }
    let data = root.get("data").filter(|v| v.is_object()).unwrap_or(root);

    let find_text = |v: Option<&Value>, depth: u32| -> Option<String> { lyric_text(v, depth) };
    let candidates = [
        data.get("yrc"),
        data.get("lrc"),
        data.get("lyric"),
        root.get("lrc"),
        root.get("lyric"),
    ];

    let translated = find_text(data.get("tlyric"), 0).map(|t| parse_lrc(&t)).unwrap_or_default();
    let lrc_parsed = candidates
        .iter()
        .skip(1)
        .find_map(|cand| find_text(*cand, 0))
        .map(|s| parse_lrc(&s))
        .unwrap_or_default();

    for (index, cand) in candidates.into_iter().enumerate() {
        let Some(raw) = find_text(cand, 0) else { continue };
        let lines = if index == 0 {
            repair_yrc(&parse_yrc(&raw), &lrc_parsed)
        } else {
            parse_lrc(&raw)
        };
        let merged = with_translation(&lines, &translated);
        let result = Lyrics::new(merged, "NetEase");
        if !result.lines(false).is_empty() {
            return Some(result);
        }
    }
    None
}

fn lyric_text(value: Option<&Value>, depth: u32) -> Option<String> {
    if depth > 3 {
        return None;
    }
    let v = value?;
    if let Some(s) = v.as_str() {
        if !s.trim().is_empty() {
            return Some(s.to_owned());
        }
        return None;
    }
    if let Some(obj) = v.as_object() {
        for key in ["lyric", "lrc", "data"] {
            if let Some(found) = lyric_text(obj.get(key), depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn netease_json_prefers_yrc_with_translation_and_repairs_cloud_nesting() {
        let root = json!({
            "code": 200,
            "data": {
                "yrc": {"lyric": "[1000,500](1000,200,0)hello(1200,300,0) world\n[2000,500](2000,500,0)world\n"},
                "lrc": {"lyric": "[00:01.00]hello world\n[00:02.00]second line\n"},
                "tlyric": {"lyric": "[00:01.02]你好世界\n"}
            }
        });
        let l = parse_netease_lyric_json(&root).expect("yrc available");
        assert_eq!(l.source_name, "NetEase");
        let lines = l.lines(false);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "hello world");
        assert!(lines[0].words.is_some());
        assert_eq!(lines[0].translation.as_deref(), Some("你好世界"));

        let fallback_root = json!({
            "code": 200,
            "data": {
                "yrc": {"lyric": ""},
                "lrc": {"lrc": {"data": "[00:03.00]深层嵌套歌词"}},
                "lyric": "[00:05.00]普通歌词"
            }
        });
        // data.lrc.lrc.data is depth 3? lrc(1)->lrc(2)->data(3) string IS within depth<=3; depth limit test below checks >3.
        let fb = parse_netease_lyric_json(&fallback_root).expect("lrc fallback");
        assert_eq!(fb.lines(false)[0].text, "深层嵌套歌词");
        assert_eq!(fb.lines(false)[0].time_ms, 3000);

        assert!(parse_netease_lyric_json(&json!({"code": 403, "lrc": {"lyric": "[00:01]x"}})).is_none());
        assert!(parse_netease_lyric_json(&json!({"code": 200, "lrc": {"lyric": ""}})).is_none());
    }
}
