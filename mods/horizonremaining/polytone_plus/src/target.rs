//! Polytone-style resource-pack target matching (`targets`, implicit IDs, `polytone_ignore`).

use crate::json::Json;

/// Normalizes an identifier by prefixing `minecraft:` when no namespace is given.
pub fn normalize_id(raw: &str) -> String {
    let s = raw.trim();
    if s.contains(':') {
        s.to_owned()
    } else {
        format!("minecraft:{s}")
    }
}

/// Extracts the implicit `namespace:path` ID for a file at
/// `assets/<namespace>/polytone/<kind>/<path>.json`.
pub fn implicit_id(relative: &str, kind: &str) -> Option<String> {
    let rest = relative.strip_prefix("assets/")?;
    let (ns, after_ns) = rest.split_once('/')?;
    let prefix = format!("polytone/{kind}/");
    let sub = after_ns.strip_prefix(&prefix)?;
    let stem = sub.strip_suffix(".json")?;
    if ns.is_empty() || stem.is_empty() {
        return None;
    }
    Some(format!("{ns}:{stem}"))
}

/// Checks if a Polytone JSON document has `"polytone_ignore": true`.
pub fn is_ignored(json: &Json) -> bool {
    json.get("polytone_ignore").and_then(Json::as_bool) == Some(true)
}

/// One target pattern in a Polytone modifier's `targets` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Exact(String),
    Wildcard(String),
}

/// Set of targets a modifier applies to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Targets {
    pub items: Vec<Target>,
}

impl Targets {
    /// Parses `targets` (string or array of strings), falling back to `implicit` when omitted.
    pub fn parse(field: Option<&Json>, implicit: Option<&str>) -> Self {
        let mut items = Vec::new();
        match field {
            Some(Json::String(s)) => {
                if let Some(t) = parse_one(s) {
                    items.push(t);
                }
            }
            Some(Json::Array(arr)) => {
                for entry in arr {
                    if let Some(s) = entry.as_str()
                        && let Some(t) = parse_one(s)
                    {
                        items.push(t);
                    }
                }
            }
            _ => {
                if let Some(id) = implicit {
                    items.push(Target::Exact(normalize_id(id)));
                }
            }
        }
        Self { items }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Returns true if any target matches the normalized identifier `id`.
    pub fn matches(&self, id: &str) -> bool {
        self.items.iter().any(|t| t.matches(id))
    }
}

fn parse_one(raw: &str) -> Option<Target> {
    let s = raw.trim();
    if s.is_empty() || s.starts_with('#') {
        // Tag targets are skipped when no tag table is available.
        return None;
    }
    if s.contains('*') || s.contains(".*") {
        let pattern = if s.contains(':') {
            s.replace(".*", "*")
        } else {
            format!("minecraft:{}", s.replace(".*", "*"))
        };
        Some(Target::Wildcard(pattern))
    } else {
        Some(Target::Exact(normalize_id(s)))
    }
}

impl Target {
    pub fn matches(&self, id: &str) -> bool {
        match self {
            Self::Exact(exact) => exact == id,
            Self::Wildcard(pat) => wildcard_match(pat, id),
        }
    }
}

/// Simple glob matching where `*` matches zero or more characters.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(s) = star_idx {
            pi = s + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_id_parses_polytone_paths() {
        assert_eq!(
            implicit_id("assets/minecraft/polytone/block_modifiers/oak_planks.json", "block_modifiers"),
            Some("minecraft:oak_planks".to_owned())
        );
        assert_eq!(
            implicit_id("assets/vfx_desert/polytone/post_shaders/desert_mud.json", "post_shaders"),
            Some("vfx_desert:desert_mud".to_owned())
        );
        assert_eq!(
            implicit_id("assets/vfx_lens/polytone/global_expressions/sky_a.json", "global_expressions"),
            Some("vfx_lens:sky_a".to_owned())
        );
    }

    #[test]
    fn wildcard_and_exact_targets_match() {
        let j = Json::parse(r#"["stone", "minecraft:*_planks"]"#).unwrap();
        let t = Targets::parse(Some(&j), None);
        assert!(t.matches("minecraft:stone"));
        assert!(t.matches("minecraft:oak_planks"));
        assert!(!t.matches("minecraft:dirt"));
    }
}
