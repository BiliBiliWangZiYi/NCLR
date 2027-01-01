//! The mod's own settings: their page, their files and `/boost`.
use crate::{
    NAME,
    values::{Level, Switch},
};
use mod_api::SettingSpec;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub switch: Switch,
    /// Lower the world's resolution while the GPU holds the frame rate under `target_fps`.
    pub dynamic_resolution: bool,
    pub target_fps: u32,
    /// The lowest world resolution, in percent of the player's own.
    pub min_scale: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            switch: Switch {
                level: Level::Max,
                cap_distance: true,
            },
            dynamic_resolution: true,
            target_fps: 120,
            min_scale: 60,
        }
    }
}

const FPS: std::ops::RangeInclusive<u32> = 10..=1000;
const PERCENT: std::ops::RangeInclusive<u32> = 25..=100;

/// The settings page.
pub fn settings() -> [SettingSpec; 5] {
    let d = Config::default();
    let range = |key: &str, bounds: std::ops::RangeInclusive<u32>, default: u32| {
        let (min, max) = (f64::from(*bounds.start()), f64::from(*bounds.end()));
        SettingSpec::range(key, label(key), min, max, 5.0, f64::from(default))
    };
    [
        SettingSpec::choice(
            "level",
            label("level"),
            Level::ALL.map(|l| format!("perf_boost.level.{}", l.name())),
            d.switch.level as usize,
        ),
        SettingSpec::toggle("cap_distance", label("cap_distance"), d.switch.cap_distance),
        SettingSpec::toggle(
            "dynamic_resolution",
            label("dynamic_resolution"),
            d.dynamic_resolution,
        ),
        range("target_fps", FPS, d.target_fps),
        range("min_scale", PERCENT, d.min_scale),
    ]
    .map(|s| {
        let tooltip = format!("{}.tooltip", s.label);
        s.tooltip(tooltip)
    })
}

fn label(key: &str) -> String {
    format!("perf_boost.setting.{key}")
}

/// Version 1 stored the level by name, the settings page by index: the index for a name.
pub fn migrated_level(stored: &str) -> Option<String> {
    Level::parse(stored.trim()).map(|l| (l as usize).to_string())
}

impl Config {
    /// From the stored values (`get` reads one key's); defaults for the ones missing or
    /// unreadable.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Self {
        let d = Self::default();
        let flag = |key: &str, default: bool| {
            get(key)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(default)
        };
        let number = |key: &str, default: u32| {
            get(key)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map_or(default, |v| v.round() as u32)
        };
        let level = get("level").and_then(|v| {
            let v = v.trim();
            Level::parse(v).or_else(|| Level::ALL.get(v.parse::<usize>().ok()?).copied())
        });
        Self {
            switch: Switch {
                level: level.unwrap_or(d.switch.level),
                cap_distance: flag("cap_distance", d.switch.cap_distance),
            },
            dynamic_resolution: flag("dynamic_resolution", d.dynamic_resolution),
            target_fps: number("target_fps", d.target_fps).clamp(*FPS.start(), *FPS.end()),
            min_scale: number("min_scale", d.min_scale).clamp(*PERCENT.start(), *PERCENT.end()),
        }
    }

    /// What to store, key by key.
    pub fn stored(&self) -> [(&'static str, String); 5] {
        [
            ("level", (self.switch.level as usize).to_string()),
            ("cap_distance", self.switch.cap_distance.to_string()),
            ("dynamic_resolution", self.dynamic_resolution.to_string()),
            ("target_fps", self.target_fps.to_string()),
            ("min_scale", self.min_scale.to_string()),
        ]
    }
}

/// What `/boost …` did.
#[derive(Clone, Debug, PartialEq)]
pub enum Ran {
    /// The config changed (to this), with a line for the chat.
    Set(Config, String),
    /// `/boost` or `/boost status`.
    Status,
    /// Not understood: the usage, for the chat.
    Usage,
}

/// The usages the chat box completes.
pub const USAGES: [&str; 13] = [
    "boost",
    "boost status",
    "boost off",
    "boost balanced",
    "boost max",
    "boost cap",
    "boost cap on",
    "boost cap off",
    "boost dynres",
    "boost dynres on",
    "boost dynres off",
    "boost target <fps:integer>",
    "boost min <percent:integer>",
];

pub const USAGE: &str = "/boost [off|balanced|max|status] · /boost cap|dynres [on|off] · \
     /boost target <fps> · /boost min <percent>";

/// Runs `command` (without its slash) when it is the mod's; None for other commands.
pub fn run(cfg: Config, command: &str) -> Option<Ran> {
    let command = command.to_ascii_lowercase();
    let mut words = command.split_whitespace();
    if words.next()? != "boost" {
        return None;
    }
    let args: Vec<&str> = words.collect();
    Some(change(cfg, &args).unwrap_or(Ran::Usage))
}

/// None when `args` are not understood.
fn change(mut c: Config, args: &[&str]) -> Option<Ran> {
    let on_off = |on| if on { "ON" } else { "OFF" };
    let what = match args {
        [] | ["status"] => return Some(Ran::Status),
        ["cap", rest @ ..] => {
            c.switch.cap_distance = switch(c.switch.cap_distance, rest)?;
            format!("render distance cap {}", on_off(c.switch.cap_distance))
        }
        ["dynres" | "dynamic", rest @ ..] => {
            c.dynamic_resolution = switch(c.dynamic_resolution, rest)?;
            format!("dynamic resolution {}", on_off(c.dynamic_resolution))
        }
        ["target", fps] => {
            c.target_fps = fps.parse().ok().filter(|fps| FPS.contains(fps))?;
            format!("target {} FPS", c.target_fps)
        }
        ["min", percent] => {
            let percent = percent.trim_end_matches('%').parse().ok();
            c.min_scale = percent.filter(|p| PERCENT.contains(p))?;
            format!("lowest resolution {}%", c.min_scale)
        }
        [level] => {
            c.switch.level = Level::parse(level)?;
            c.switch.level.label().to_owned()
        }
        _ => return None,
    };
    Some(Ran::Set(c, format!("{NAME}: {what}")))
}

/// `on`/`off` set it, nothing or `toggle` toggles it; anything else is None.
fn switch(now: bool, args: &[&str]) -> Option<bool> {
    match args {
        [] | ["toggle"] => Some(!now),
        ["on"] => Some(true),
        ["off"] => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_page_reads_what_the_mod_stores() {
        let c = Config {
            target_fps: 1000,
            min_scale: 25,
            ..Config::default()
        };
        for (spec, (key, value)) in settings().iter().zip(c.stored()) {
            assert_eq!(spec.check(), Ok(()));
            assert_eq!(spec.key, key);
            let shown = spec.read(Some(&value));
            assert_eq!(spec.store(shown), Some(value));
        }
        for (spec, (_, value)) in settings().iter().zip(Config::default().stored()) {
            assert_eq!(spec.store(spec.default_value()), Some(value));
        }
    }

    #[test]
    fn every_label_has_its_english_text() {
        let lang = include_str!("../assets/perf_boost/lang/en_us.json");
        for spec in settings() {
            let mut keys = vec![spec.label, spec.tooltip.unwrap()];
            if let mod_api::SettingKind::Choice { options, .. } = spec.kind {
                keys.extend(options);
            }
            for key in keys {
                assert!(lang.contains(&format!("\"{key}\":")), "{key}");
            }
        }
    }

    #[test]
    fn config_reads_both_versions_and_keeps_to_the_bounds() {
        assert_eq!(Config::read(|_| None), Config::default());
        let c = Config::read(|k| match k {
            "level" => Some("balanced".into()),
            "target_fps" => Some("5".into()),
            "cap_distance" => Some("false\n".into()),
            "min_scale" => Some("x".into()),
            _ => None,
        });
        assert_eq!(
            (
                c.switch.level,
                c.switch.cap_distance,
                c.target_fps,
                c.min_scale
            ),
            (Level::Balanced, false, 10, 60)
        );
        let stored = c.stored();
        let get = |k: &str| stored.iter().find(|s| s.0 == k).map(|s| s.1.clone());
        assert_eq!(Config::read(get), c);
        assert_eq!(migrated_level("balanced").as_deref(), Some("1"));
        assert_eq!(migrated_level("1"), None);
    }

    #[test]
    fn commands() {
        let c = Config::default();
        let set = |command| match run(c, command) {
            Some(Ran::Set(c, _)) => c,
            other => panic!("{command}: {other:?}"),
        };
        assert_eq!(run(c, "boost"), Some(Ran::Status));
        assert_eq!(run(c, "BOOST status"), Some(Ran::Status));
        assert_eq!(set("boost off").switch.level, Level::Off);
        assert!(!set("boost dynres off").dynamic_resolution);
        assert_eq!(set("boost target 144").target_fps, 144);
        assert_eq!(set("boost min 75%").min_scale, 75);
        assert!(!set("boost cap").switch.cap_distance);
        assert_eq!(run(c, "boost target 2"), Some(Ran::Usage));
        assert_eq!(run(c, "boost turbo"), Some(Ran::Usage));
        assert_eq!(run(c, "boosted"), None);
        assert_eq!(run(c, ""), None);
    }
}
