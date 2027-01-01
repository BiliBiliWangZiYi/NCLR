//! `config/DamageIndicatorsConfig`: `config/jeremyseqsdamageindicators.toml`, rewritten with its comments on start
//! and read again when it changes.

use std::sync::Mutex;

use mod_api::{ClientHost, ConfigPath};

#[derive(Clone, PartialEq)]
pub struct Config {
    pub directional: bool,
    pub texture: String,
    pub distance: i32,
    pub color: String,
    pub alpha: i32,
    pub fade_out: bool,
    pub indicate_time: i32,
    pub hitmarker: bool,
    pub duration: i32,
    pub size: i32,
    pub thickness: f32,
    pub gap: i32,
    pub hit_color: String,
    pub crit_color: String,
    pub kill_color: String,
    pub damage_text: bool,
    pub health_bar: bool,
    pub only_show_target: bool,
    pub blood_overlay: bool,
}

impl Config {
    fn defaults() -> Self {
        Self {
            directional: true,
            texture: "0".to_owned(),
            distance: 0,
            color: "#CE0025".to_owned(),
            alpha: 255,
            fade_out: true,
            indicate_time: 25,
            hitmarker: true,
            duration: 5,
            size: 10,
            thickness: 1.75,
            gap: 3,
            hit_color: "#FFFFFF".to_owned(),
            crit_color: "#FFFF00".to_owned(),
            kill_color: "#FF0000".to_owned(),
            damage_text: true,
            health_bar: false,
            only_show_target: true,
            blood_overlay: false,
        }
    }

    /// The keys the file has; a key it lacks is the default, as `getOrElse`.
    fn parse(text: &str) -> Self {
        let mut c = Self::defaults();
        let mut table = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[') {
                table = name.split(']').next().unwrap_or_default().trim().to_owned();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let text = string(value);
            let flag = |into: &mut bool| {
                if let Ok(v) = plain(value).parse() {
                    *into = v;
                }
            };
            let number = |into: &mut i32| {
                if let Ok(v) = plain(value).replace('_', "").parse() {
                    *into = v;
                }
            };
            let word = |into: &mut String| {
                if let Some(v) = &text {
                    into.clone_from(v);
                }
            };
            match (table.as_str(), key.trim()) {
                ("directional_indicator", "enable") => flag(&mut c.directional),
                ("directional_indicator", "texture") => word(&mut c.texture),
                ("directional_indicator", "distance") => number(&mut c.distance),
                ("directional_indicator", "color") => word(&mut c.color),
                ("directional_indicator", "alpha") => number(&mut c.alpha),
                ("directional_indicator", "fade_out") => flag(&mut c.fade_out),
                ("directional_indicator", "indicate_time") => number(&mut c.indicate_time),
                ("hitmarker", "enable") => flag(&mut c.hitmarker),
                ("hitmarker", "duration") => number(&mut c.duration),
                ("hitmarker", "size") => number(&mut c.size),
                ("hitmarker", "thickness") => {
                    if let Ok(v) = plain(value).parse() {
                        c.thickness = v;
                    }
                }
                ("hitmarker", "gap") => number(&mut c.gap),
                ("hitmarker", "color") => word(&mut c.hit_color),
                ("hitmarker", "crit_color") => word(&mut c.crit_color),
                ("hitmarker", "kill_color") => word(&mut c.kill_color),
                ("damage_text", "enable") => flag(&mut c.damage_text),
                ("health_bar", "enable") => flag(&mut c.health_bar),
                ("health_bar", "only_show_target") => flag(&mut c.only_show_target),
                ("blood_overlay", "enable") => flag(&mut c.blood_overlay),
                _ => {}
            }
        }
        c
    }

    /// `writeWithComments`, as night-config lays it out.
    fn write(&self) -> String {
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let float = |f: f32| {
            let s = f.to_string();
            if s.contains('.') { s } else { format!("{s}.0") }
        };
        let tables: [(&str, &str, Vec<(&str, &str, String)>); 5] = [
            ("directional_indicator", " arrow that shows where incoming damage came from", vec![
                ("enable", " enables the directional damage indicator", self.directional.to_string()),
                ("texture", " which indicator texture to use (0 or 1)", q(&self.texture)),
                ("distance", " distance from the center of the screen that the indicator appears", self.distance.to_string()),
                ("color", " hex color code, e.g. #CE0025", q(&self.color)),
                ("alpha", " opacity, 0-255", self.alpha.to_string()),
                ("fade_out", " fade out the damage indicator over time", self.fade_out.to_string()),
                ("indicate_time", " time for damage indicator to show (in ticks)", self.indicate_time.to_string()),
            ]),
            ("hitmarker", " a brief X shown when you hit another entity", vec![
                ("enable", " enables the hit marker", self.hitmarker.to_string()),
                ("duration", " time for the hit marker to show (in ticks)", self.duration.to_string()),
                ("size", " length of the hit marker lines", self.size.to_string()),
                ("thickness", " thickness of the hit marker lines", float(self.thickness)),
                ("gap", " gap of the hitmarker lines", self.gap.to_string()),
                ("color", " hex color of the hit marker for a normal hit, e.g. #FFFFFF", q(&self.hit_color)),
                ("crit_color", " hex color of the hit marker for a critical hit, e.g. #FFFF00", q(&self.crit_color)),
                ("kill_color", " hex color of the hit marker when the hit kills the entity, e.g. #FF0000", q(&self.kill_color)),
            ]),
            ("damage_text", " floating text that shows the amount of damage done to an entity", vec![
                ("enable", " enables damage text", self.damage_text.to_string()),
            ]),
            ("health_bar", " a text health bar for entities", vec![
                ("enable", " enables health bar", self.health_bar.to_string()),
                ("only_show_target", " only show health bar for entities the player is directly looking at (if false, shows health bar for all nearby entities)", self.only_show_target.to_string()),
            ]),
            ("blood_overlay", " an overlay of red outlining your screen when you take damage", vec![
                ("enable", " enables blood overlay", self.blood_overlay.to_string()),
            ]),
        ];
        let mut out = String::new();
        for (i, (table, about, keys)) in tables.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!("#{about}\n[{table}]\n"));
            for (key, about, value) in keys {
                out.push_str(&format!("\t#{about}\n\t{key} = {value}\n"));
            }
        }
        out
    }
}

/// A bare value without its trailing comment.
fn plain(value: &str) -> &str {
    value.split('#').next().unwrap_or_default().trim()
}

/// A basic or literal TOML string.
fn string(value: &str) -> Option<String> {
    if let Some(rest) = value.strip_prefix('\'') {
        return rest.split_once('\'').map(|(s, _)| s.to_owned());
    }
    let mut chars = value.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

/// `java.awt.Color.decode`, as `0xRRGGBB`.
pub fn decode(text: &str) -> Option<u32> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (digits, radix) = if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")).or_else(|| rest.strip_prefix('#')) {
        (hex, 16)
    } else if rest.len() > 1 && rest.starts_with('0') {
        (&rest[1..], 8)
    } else {
        (rest, 10)
    };
    if digits.starts_with(['+', '-']) {
        return None;
    }
    let n = i64::from_str_radix(digits, radix).ok()?;
    let n = i32::try_from(if negative { -n } else { n }).ok()?;
    Some(n as u32 & 0xFF_FFFF)
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
/// The text last read or written, to see the file change.
static SEEN: Mutex<Option<Vec<u8>>> = Mutex::new(None);

pub fn get() -> Config {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Config::defaults).clone()
}

fn path() -> Option<ConfigPath> {
    ConfigPath::new("jeremyseqsdamageindicators.toml").ok()
}

fn set(bytes: &[u8]) {
    let config = Config::parse(&String::from_utf8_lossy(bytes));
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(config);
}

/// `load()` on the first call (read, then rewrite with the comments), `reloadIfChanged()` after.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(path) = path() else { return };
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    match seen.as_ref() {
        None => {
            if let Ok(bytes) = host.config_files().read(&path) {
                set(&bytes);
            }
            let text = get().write();
            if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
                eprintln!("[jeremyseqsdamageindicators] failed to write the config: {e:?}");
            }
            *seen = Some(text.into_bytes());
        }
        Some(last) => {
            if let Ok(bytes) = host.config_files().read(&path)
                && bytes != *last
            {
                set(&bytes);
                println!("[jeremyseqsdamageindicators] config reloaded");
                *seen = Some(bytes);
            }
        }
    }
}
