// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The mod's settings, kept in `config/dreamsmenu.json` under the original's names.
use mod_api::{ClientHost, ConfigPath};
use std::sync::Mutex;

const FILE: &str = "dreamsmenu.json";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub monitor_screens: bool,
    pub nametag: bool,
    pub mouse_parallax: bool,
    /// The original's buttons instead of the game's.
    pub kit_buttons: bool,
    pub kit_buttons_everywhere: bool,
    pub space_menus: bool,
    /// A scene's name, or `auto`.
    pub scene: String,
    pub arrival_cutscene: bool,
    pub exit_cutscene: bool,
    /// Where leaving a world goes: `title` or `worlds`.
    pub exit_to: String,
    pub tips: bool,
    pub tips_seen: Vec<String>,
    pub first_launch_done: bool,
    pub face_animations: bool,
    /// `auto`, `wide` or `slim`.
    pub arms: String,
    pub animation_style: String,
    pub resource_packs: bool,
    pub wallpaper: String,
    pub music: bool,
    pub music_volume: f32,
    pub ambience: bool,
    /// The track picked for a scene.
    pub tracks: Vec<(String, String)>,
    /// Everything else in the file, as it was written.
    rest: Vec<(String, String)>,
}

const fn fresh() -> Config {
    Config {
        enabled: true,
        monitor_screens: true,
        nametag: true,
        mouse_parallax: true,
        kit_buttons: true,
        kit_buttons_everywhere: true,
        space_menus: true,
        scene: String::new(),
        arrival_cutscene: true,
        exit_cutscene: true,
        exit_to: String::new(),
        tips: true,
        tips_seen: Vec::new(),
        first_launch_done: false,
        face_animations: true,
        arms: String::new(),
        animation_style: String::new(),
        resource_packs: true,
        wallpaper: String::new(),
        music: true,
        music_volume: 0.7,
        ambience: true,
        tracks: Vec::new(),
        rest: Vec::new(),
    }
}

static CONFIG: Mutex<Config> = Mutex::new(fresh());

fn lock() -> std::sync::MutexGuard<'static, Config> {
    CONFIG.lock().unwrap_or_else(|e| e.into_inner())
}

/// The settings now; an empty name is the default's.
pub fn get() -> Config {
    lock().clone()
}

/// One of the settings, without a copy of them all.
pub fn read<T>(part: impl FnOnce(&Config) -> T) -> T {
    part(&lock())
}

pub fn load(host: &dyn ClientHost) {
    let Ok(path) = ConfigPath::new(FILE) else { return };
    let Ok(bytes) = host.config_files().read(&path) else { return };
    match std::str::from_utf8(&bytes).ok().and_then(Config::parse) {
        Some(config) => *lock() = config,
        None => {
            eprintln!("dreamsmenu: {FILE} can't be read, so the settings start afresh");
            if let Ok(kept) = ConfigPath::new(&format!("{FILE}.broken")) {
                drop(host.config_files().write(&kept, &bytes));
            }
        }
    }
}

/// Changes the settings; they are written down with `save`.
pub fn set(change: impl FnOnce(&mut Config)) {
    change(&mut lock());
}

pub fn save(host: &dyn ClientHost) {
    let text = lock().write();
    let Ok(path) = ConfigPath::new(FILE) else { return };
    if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
        eprintln!("dreamsmenu: the settings can't be saved: {e:?}");
    }
}

/// Changes the settings and writes them down.
pub fn change(host: &dyn ClientHost, change: impl FnOnce(&mut Config)) {
    set(change);
    save(host);
}

impl Config {
    /// Whether the menu makes any sound of its own.
    pub fn is_heard(&self) -> bool {
        self.music || self.ambience
    }

    /// Silences the menu's music and the scene's sounds together, or brings both back.
    pub fn switch_sound(&mut self) {
        let on = !self.is_heard();
        (self.music, self.ambience) = (on, on);
    }

    fn parse(text: &str) -> Option<Self> {
        let mut c = fresh();
        for (key, value) in entries(text)? {
            let on = value != "false";
            match key.as_str() {
                "enabled" => c.enabled = on,
                "monitorScreens" => c.monitor_screens = on,
                "nametag" => c.nametag = on,
                "mouseParallax" => c.mouse_parallax = on,
                "kitButtons" => c.kit_buttons = on,
                "kitButtonsEverywhere" => c.kit_buttons_everywhere = on,
                "spaceMenus" => c.space_menus = on,
                "scene" => c.scene = string(&value),
                "arrivalCutscene" => c.arrival_cutscene = on,
                "exitCutscene" => c.exit_cutscene = on,
                "exitTo" => c.exit_to = string(&value),
                "tips" => c.tips = on,
                "tipsSeen" => c.tips_seen = pieces(&value, ['[', ']'])?.iter().map(|v| string(v)).collect(),
                "firstLaunchDone" => c.first_launch_done = value == "true",
                "faceAnimations" => c.face_animations = on,
                "arms" => c.arms = string(&value),
                "animationStyle" => c.animation_style = string(&value),
                "resourcePacks" => c.resource_packs = on,
                "wallpaper" => c.wallpaper = string(&value),
                "music" => c.music = on,
                "musicVolume" => c.music_volume = value.parse::<f32>().ok()?.clamp(0.0, 1.0),
                "ambience" => c.ambience = on,
                "tracks" => c.tracks = entries(&value)?.into_iter().map(|(k, v)| (k, string(&v))).collect(),
                _ => c.rest.push((key, value)),
            }
        }
        Some(c)
    }

    fn write(&self) -> String {
        let name = |name: &str, default: &str| quoted(if name.is_empty() { default } else { name });
        let list = |all: Vec<String>, [open, close]: [char; 2]| {
            if all.is_empty() { format!("{open}{close}") } else { format!("{open}\n    {}\n  {close}", all.join(",\n    ")) }
        };
        let seen = self.tips_seen.iter().map(|t| quoted(t)).collect();
        let tracks = self.tracks.iter().map(|(k, v)| format!("{}: {}", quoted(k), quoted(v))).collect();
        let own = [
            ("enabled", self.enabled.to_string()),
            ("monitorScreens", self.monitor_screens.to_string()),
            ("nametag", self.nametag.to_string()),
            ("mouseParallax", self.mouse_parallax.to_string()),
            ("kitButtons", self.kit_buttons.to_string()),
            ("kitButtonsEverywhere", self.kit_buttons_everywhere.to_string()),
            ("spaceMenus", self.space_menus.to_string()),
            ("scene", name(&self.scene, "auto")),
            ("arrivalCutscene", self.arrival_cutscene.to_string()),
            ("exitCutscene", self.exit_cutscene.to_string()),
            ("exitTo", name(&self.exit_to, "title")),
            ("tips", self.tips.to_string()),
            ("tipsSeen", list(seen, ['[', ']'])),
            ("firstLaunchDone", self.first_launch_done.to_string()),
            ("faceAnimations", self.face_animations.to_string()),
            ("arms", name(&self.arms, "auto")),
            ("animationStyle", name(&self.animation_style, "classic")),
            ("resourcePacks", self.resource_packs.to_string()),
            ("wallpaper", name(&self.wallpaper, "dusk")),
            ("music", self.music.to_string()),
            ("musicVolume", format!("{:?}", self.music_volume)),
            ("ambience", self.ambience.to_string()),
            ("tracks", list(tracks, ['{', '}'])),
        ];
        let rest = self.rest.iter().map(|(key, value)| (key.as_str(), value.clone()));
        let lines: Vec<_> = own.into_iter().chain(rest).map(|(key, value)| format!("  \"{key}\": {value}")).collect();
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }
}

pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// A quoted value's text; nothing for one that isn't.
pub fn string(value: &str) -> String {
    let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else { return String::new() };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match (c, if c == '\\' { chars.next() } else { None }) {
            (_, Some('n')) => out.push('\n'),
            (_, Some('t')) => out.push('\t'),
            (_, Some('u')) => {
                let code: String = chars.by_ref().take(4).collect();
                out.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
            }
            (_, Some(c)) => out.push(c),
            (c, None) => out.push(c),
        }
    }
    out
}

/// The parts of a JSON list or object, each as it was written.
pub fn pieces(text: &str, [open, close]: [char; 2]) -> Option<Vec<&str>> {
    let body = text.trim().strip_prefix(open)?.strip_suffix(close)?;
    let (mut depth, mut quoted, mut escaped, mut start) = (0, false, false, 0);
    let mut out = Vec::new();
    for (i, c) in body.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(body[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    if quoted || depth != 0 {
        return None;
    }
    if !body.trim().is_empty() {
        out.push(body[start..].trim());
    }
    Some(out)
}

/// A JSON object's names and their values as written. Names with escapes in them aren't known here.
pub fn entries(text: &str) -> Option<Vec<(String, String)>> {
    let split = |piece: &str| {
        let (key, value) = piece.strip_prefix('"')?.split_once('"')?;
        Some((key.to_owned(), value.trim().strip_prefix(':')?.trim().to_owned()))
    };
    pieces(text, ['{', '}'])?.into_iter().map(split).collect()
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn one_press_silences_everything() {
        for (music, ambience) in [(true, true), (true, false), (false, true)] {
            let mut config = Config { music, ambience, ..super::fresh() };
            config.switch_sound();
            assert!(!config.music && !config.ambience);
            config.switch_sound();
            assert!(config.music && config.ambience);
        }
    }

    #[test]
    fn keeps_what_it_does_not_know() {
        let text = "{\"scene\": \"room\", \"kitButtons\": false, \"tipsSeen\": [\"a,b\", \"{\"], \"musicVolume\": 0.25, \"tracks\": {\"room\": \"x\"}, \"new\": {\"a\": [1, 2]}}";
        let config = Config::parse(text).unwrap();
        assert_eq!((config.scene.as_str(), config.kit_buttons, config.music_volume), ("room", false, 0.25));
        assert_eq!(config.tips_seen, ["a,b", "{"]);
        assert_eq!(config.tracks, [("room".to_owned(), "x".to_owned())]);
        let written = config.write();
        assert!(written.contains("\"new\": {\"a\": [1, 2]}") && written.contains("\"wallpaper\": \"dusk\""), "{written}");
        assert_eq!(Config::parse(&written).unwrap().write(), written);
        assert_eq!(Config::parse("{\"scene\": \"room\""), None);
        assert!(Config::parse("{}").unwrap().write().contains("\"scene\": \"auto\""));
    }
}
