//! The muffler's state and rules, with no Horizon types, so it can be unit-tested.
//!
//! `SoundMixin`, `Anchor`, `ISoundLists` and `DataManager`'s file formats (LeoBeliik, LGPL-3.0).

use std::collections::BTreeMap;

use mod_api::serde_json::{self, Value};

/// `Constants.EVERYTHING`: the translation of `anchors.everything.sound.name`, stored in anchors.
pub const EVERYTHING: &str = "EVERYTHING";
/// `ESMSlider.setSliderValue` clamps to 0.9.
pub const MAX_VOLUME: f64 = 0.9;

pub type Sounds = BTreeMap<String, f64>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Anchor {
    pub name: String,
    pub pos: Option<[i32; 3]>,
    /// `namespace:path`.
    pub dimension: Option<String>,
    pub radius: i32,
    pub muffled: Sounds,
    pub blocks: Vec<String>,
}

impl Anchor {
    /// `Anchor.containsSound`: everything first, then the sound, then its mod.
    fn contains_sound(&self, sound: &str, namespace: &str) -> f64 {
        self.muffled
            .get(EVERYTHING)
            .or_else(|| self.muffled.get(sound))
            .or_else(|| self.muffled.get(namespace))
            .copied()
            .unwrap_or(1.0)
    }

    /// `BlockPos.closerThan`.
    fn closer_than(&self, dimension: &str, at: [i32; 3]) -> bool {
        let Some(p) = self.pos else { return false };
        if self.dimension.as_deref() != Some(dimension) {
            return false;
        }
        let d: f64 = (0..3).map(|i| (f64::from(at[i]) - f64::from(p[i])).powi(2)).sum();
        d < f64::from(self.radius).powi(2)
    }
}

/// Where the player is, for anchors.
#[derive(Clone, Debug, PartialEq)]
pub struct Listener {
    pub dimension: String,
    /// `player.getOnPos()`.
    pub on_pos: [i32; 3],
}

#[derive(Debug, Default)]
pub struct Muffler {
    /// `MufflerScreen.isMuffling`.
    pub muffling: bool,
    pub muffled: Sounds,
    /// Block names (`muffledBlocks`).
    pub blocks: Vec<String>,
    pub anchors: Vec<Anchor>,
    pub recent: Vec<String>,
    pub forbidden: Vec<String>,
    pub anchors_enabled: bool,
}

pub fn is_forbidden(forbidden: &[String], id: &str) -> bool {
    forbidden.iter().any(|f| id.contains(f.as_str()))
}

impl Muffler {
    /// `SoundMixin.esm_setVolume`. Its `@ModifyArg` names no ordinal, so it changes the argument of both clamps in
    /// `calculateVolume(volume, source)`: a muffled sound's volume and its category's volume both become
    /// `volume * muffling`. A value that is 0 is left as it is. `None` leaves both.
    pub fn muffle(&mut self, id: &str, volume: f32, source_volume: f32, position: [f64; 3], listener: Option<&Listener>) -> Option<[f32; 2]> {
        if (volume == 0.0 && source_volume == 0.0) || !self.muffling {
            return None;
        }
        let new = self.new_volume(id, volume, position, listener)?;
        Some([volume, source_volume].map(|v| if v == 0.0 { v } else { new }))
    }

    fn new_volume(&mut self, id: &str, volume: f32, position: [f64; 3], listener: Option<&Listener>) -> Option<f32> {
        if !is_forbidden(&self.forbidden, id) && self.recent.last().is_none_or(|l| l != id) {
            self.recent.retain(|r| r != id);
            self.recent.push(id.to_owned());
        }
        let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
        // Thunder and the dragon's growl are far above 1.0, so they are lowered to 1.0 first.
        let base = if path.contains("entity.lightning_bolt.thunder") || path.contains("entity.ender_dragon.growl") {
            1.0
        } else {
            volume
        };
        if let Some(v) = self.muffled.get(id).or_else(|| self.muffled.get(namespace)) {
            return Some((f64::from(base) * v) as f32);
        }
        if !self.anchors_enabled {
            return None;
        }
        let l = listener?;
        // The minecart's inside sound is always at 0, so the player's position is used.
        let at = if path.contains("entity.minecart.inside") { l.on_pos } else { position.map(|c| c as i32) };
        for a in &self.anchors {
            if a.muffled.is_empty() || !a.closer_than(&l.dimension, at) {
                continue;
            }
            let v = a.contains_sound(id, namespace);
            if v != 1.0 {
                return Some((f64::from(base) * v) as f32);
            }
        }
        None
    }
}

// ------------------------------------------------------------------ files (Gson, pretty printing)

enum J {
    Raw(String),
    Obj(Vec<(String, J)>),
    Arr(Vec<J>),
}

/// Gson's string writing, with its HTML-safe escapes.
fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '<' | '>' | '&' | '=' | '\'' | '\u{2028}' | '\u{2029}' => o.push_str(&format!("\\u{:04x}", c as u32)),
            c if c < ' ' => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// `Double.toString`.
fn double(v: f64) -> String {
    if v == 0.0 || v.abs() >= 1e-3 {
        return format!("{v:?}");
    }
    let s = format!("{v:e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    format!("{m}{}E{e}", if m.contains('.') { "" } else { ".0" })
}

fn write(j: &J, indent: usize, o: &mut String) {
    let pad = "  ".repeat(indent + 1);
    let end = "  ".repeat(indent);
    match j {
        J::Raw(r) => o.push_str(r),
        J::Obj(e) if e.is_empty() => o.push_str("{}"),
        J::Arr(e) if e.is_empty() => o.push_str("[]"),
        J::Obj(e) => {
            o.push('{');
            for (i, (k, v)) in e.iter().enumerate() {
                o.push_str(if i == 0 { "\n" } else { ",\n" });
                o.push_str(&format!("{pad}{}: ", quote(k)));
                write(v, indent + 1, o);
            }
            o.push_str(&format!("\n{end}}}"));
        }
        J::Arr(e) => {
            o.push('[');
            for (i, v) in e.iter().enumerate() {
                o.push_str(if i == 0 { "\n" } else { ",\n" });
                o.push_str(&pad);
                write(v, indent + 1, o);
            }
            o.push_str(&format!("\n{end}]"));
        }
    }
}

/// The order a Java `HashMap` with string keys iterates in, which is the order Gson writes.
fn hash_order(map: &Sounds) -> J {
    let mut cap = 16u32;
    while map.len() as u32 > cap / 4 * 3 {
        cap *= 2;
    }
    let mut e: Vec<(&String, &f64)> = map.iter().collect();
    e.sort_by_key(|(k, _)| {
        let h = k.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
        (h ^ (h >> 16)) & (cap - 1)
    });
    J::Obj(e.into_iter().map(|(k, v)| (k.clone(), J::Raw(double(*v)))).collect())
}

fn strings(list: &[String]) -> J {
    J::Arr(list.iter().map(|s| J::Raw(quote(s))).collect())
}

fn text(j: J) -> String {
    let mut o = String::new();
    write(&j, 0, &mut o);
    o
}

pub fn sounds_json(map: &Sounds) -> String {
    text(hash_order(map))
}

pub fn blocks_json(list: &[String]) -> String {
    text(strings(list))
}

pub fn anchors_json(anchors: &[Anchor]) -> String {
    let n = |v: i32| J::Raw(v.to_string());
    let one = |a: &Anchor| {
        let mut o = Vec::new();
        if let Some([x, y, z]) = a.pos {
            o.push(("anchorPos".into(), J::Obj(vec![("x".into(), n(x)), ("y".into(), n(y)), ("z".into(), n(z))])));
        }
        o.push(("name".into(), J::Raw(quote(&a.name))));
        if let Some(d) = &a.dimension {
            let (ns, p) = d.split_once(':').unwrap_or(("minecraft", d));
            o.push(("dimension".into(), J::Obj(vec![("namespace".into(), J::Raw(quote(ns))), ("path".into(), J::Raw(quote(p)))])));
        }
        o.push(("radius".into(), n(a.radius)));
        o.push(("muffledSounds".into(), hash_order(&a.muffled)));
        o.push(("muffledBlocks".into(), strings(&a.blocks)));
        J::Obj(o)
    };
    text(J::Arr(anchors.iter().map(one).collect()))
}

pub fn parse_sounds(t: &str) -> Option<Sounds> {
    serde_json::from_str::<Value>(t).ok()?.as_object().map(sounds_of)
}

fn sounds_of(m: &serde_json::Map<String, Value>) -> Sounds {
    m.iter().filter_map(|(k, v)| v.as_f64().map(|v| (k.clone(), v))).collect()
}

fn strings_of(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

pub fn parse_blocks(t: &str) -> Option<Vec<String>> {
    let v = serde_json::from_str::<Value>(t).ok()?;
    v.is_array().then(|| strings_of(Some(&v)))
}

/// `DataManager.loadAnchors` with its two filters: no dimension (pre 4.0 files) is dropped, and
/// the range is capped.
pub fn parse_anchors(t: &str, max_range: i32) -> Vec<Anchor> {
    let Ok(v) = serde_json::from_str::<Value>(t) else { return Vec::new() };
    let Some(a) = v.as_array() else { return Vec::new() };
    a.iter()
        .filter_map(|v| {
            let d = v.get("dimension")?;
            let dimension = format!("{}:{}", d.get("namespace")?.as_str()?, d.get("path")?.as_str()?);
            let c = |p: &Value, k: &str| p.get(k).and_then(Value::as_i64).map(|n| n as i32);
            let pos = v.get("anchorPos").and_then(|p| Some([c(p, "x")?, c(p, "y")?, c(p, "z")?]));
            Some(Anchor {
                name: v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                pos,
                dimension: Some(dimension),
                radius: (v.get("radius").and_then(Value::as_i64).unwrap_or(0) as i32).min(max_range),
                muffled: v.get("muffledSounds").and_then(Value::as_object).map(sounds_of).unwrap_or_default(),
                blocks: strings_of(v.get("muffledBlocks")),
            })
        })
        .collect()
}

/// `FileUtil.findAvailableName` for the world's folder: unsafe characters and reserved Windows names are replaced,
/// and a name already `taken` in the game folder gets ` (n)`.
pub fn world_file_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut cleaned: String = name
        .trim()
        .chars()
        .map(|c| if matches!(c, '/' | '\n' | '\r' | '\t' | '\0' | '\u{c}' | '`' | '?' | '*' | '\\' | '<' | '>' | '|' | '"' | ':' | '.') { '_' } else { c })
        .collect();
    if cleaned.is_empty() {
        return "ServerWorld".into();
    }
    let upper = cleaned.to_ascii_uppercase();
    let numbered = upper.len() == 4 && (upper.starts_with("COM") || upper.starts_with("LPT")) && matches!(upper.as_bytes()[3], b'1'..=b'9');
    if numbered || matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$") {
        cleaned = format!("_{cleaned}_");
    }
    let (mut base, mut count) = (cleaned.clone(), 0u32);
    if let Some((head, tail)) = cleaned.strip_suffix(')').and_then(|c| c.rsplit_once(" ("))
        && !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n) = tail.parse()
    {
        (base, count) = (head.to_owned(), n);
    }
    loop {
        let candidate = if count == 0 { base.clone() } else { format!("{base} ({count})") };
        if !taken(&candidate) {
            return candidate;
        }
        count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muffler() -> Muffler {
        Muffler { muffling: true, anchors_enabled: true, forbidden: vec!["ui.".into()], ..Muffler::default() }
    }

    #[test]
    fn sound_then_mod_then_anchor() {
        let mut m = muffler();
        m.muffled.insert("minecraft:block.stone.break".into(), 0.5);
        assert_eq!(m.muffle("minecraft:block.stone.break", 0.8, 1.0, [0.0; 3], None), Some([0.4, 0.4]));
        assert_eq!(m.muffle("minecraft:block.wood.break", 0.8, 1.0, [0.0; 3], None), None);
        let l = Listener { dimension: "minecraft:overworld".into(), on_pos: [0, 0, 0] };
        m.anchors.push(Anchor {
            name: "a".into(),
            pos: Some([0, 0, 0]),
            dimension: Some("minecraft:overworld".into()),
            radius: 8,
            muffled: [(EVERYTHING.to_owned(), 0.0)].into(),
            blocks: Vec::new(),
        });
        assert_eq!(m.muffle("minecraft:block.wood.break", 0.8, 1.0, [7.9, 0.0, 0.0], Some(&l)), Some([0.0, 0.0]));
        assert_eq!(m.muffle("minecraft:block.wood.break", 0.8, 1.0, [8.0, 0.0, 0.0], Some(&l)), None);
        assert_eq!(m.recent.len(), 2);
        m.muffle("minecraft:ui.button.click", 1.0, 1.0, [0.0; 3], None);
        assert_eq!(m.recent.len(), 2);
    }

    #[test]
    fn thunder_minecart_mods_and_silent_sounds() {
        let mut m = muffler();
        m.muffled.insert("minecraft:entity.lightning_bolt.thunder".into(), 0.5);
        // Thunder's 10000 is lowered to 1 before muffling.
        assert_eq!(m.muffle("minecraft:entity.lightning_bolt.thunder", 10000.0, 1.0, [0.0; 3], None), Some([0.5, 0.5]));
        // A silent category stays silent; a silent sound stays silent and is still listed as recent.
        assert_eq!(m.muffle("minecraft:entity.lightning_bolt.thunder", 1.0, 0.0, [0.0; 3], None), Some([0.5, 0.0]));
        assert_eq!(m.muffle("minecraft:entity.minecart.riding", 0.0, 1.0, [0.0; 3], None), None);
        assert_eq!(m.recent.last().map(String::as_str), Some("minecraft:entity.minecart.riding"));
        // A whole mod by its namespace.
        m.muffled.insert("somemod".into(), 0.0);
        assert_eq!(m.muffle("somemod:block.machine.hum", 1.0, 1.0, [0.0; 3], None), Some([0.0, 0.0]));
        // The minecart's inside sound uses the player's position, not its own.
        let l = Listener { dimension: "minecraft:overworld".into(), on_pos: [100, 64, 100] };
        m.anchors.push(Anchor {
            name: "cart".into(),
            pos: Some([100, 64, 100]),
            dimension: Some("minecraft:overworld".into()),
            radius: 4,
            muffled: [("minecraft:entity.minecart.inside".to_owned(), 0.0)].into(),
            blocks: Vec::new(),
        });
        assert_eq!(m.muffle("minecraft:entity.minecart.inside", 0.6, 1.0, [0.0; 3], Some(&l)), Some([0.0, 0.0]));
    }

    #[test]
    fn world_folder_names_as_file_util_makes_them() {
        assert_eq!(world_file_name(" New World ", |_| false), "New World");
        assert_eq!(world_file_name("a/b.c:d", |_| false), "a_b_c_d");
        assert_eq!(world_file_name("con", |_| false), "_con_");
        assert_eq!(world_file_name("config", |n| n == "config"), "config (1)");
        assert_eq!(world_file_name("Copy (2)", |n| n == "Copy (2)"), "Copy (3)");
    }

    #[test]
    fn files_round_trip_as_gson_writes_them() {
        assert_eq!(sounds_json(&Sounds::new()), "{}");
        assert_eq!(blocks_json(&[]), "[]");
        let t = "[\n  {\n    \"anchorPos\": {\n      \"x\": 1,\n      \"y\": -2,\n      \"z\": 3\n    },\n    \"name\": \"a\",\n    \"dimension\": {\n      \"namespace\": \"minecraft\",\n      \"path\": \"overworld\"\n    },\n    \"radius\": 16,\n    \"muffledSounds\": {\n      \"EVERYTHING\": 0.0\n    },\n    \"muffledBlocks\": []\n  }\n]";
        assert_eq!(anchors_json(&parse_anchors(t, 32)), t);
        assert!(parse_anchors("[{\"id\":0,\"name\":\"Anchor 0\",\"radius\":0,\"muffledSounds\":{}}]", 32).is_empty());
        // Java: "b".hashCode() < "a:".. ordering follows buckets, not the alphabet.
        let m: Sounds = [("q".to_owned(), 0.0), ("b".to_owned(), 0.5)].into();
        assert_eq!(sounds_json(&m), "{\n  \"q\": 0.0,\n  \"b\": 0.5\n}");
    }
}
