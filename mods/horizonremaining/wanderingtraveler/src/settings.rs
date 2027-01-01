//! The settings on the mod's page in Options > Mods: the Java edition's, with its defaults.
use std::collections::HashSet;

use mod_api::{ClientHost, Registrar, SettingSpec, SettingValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Underground {
    Show,
    PlainText,
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowWhen {
    Always,
    NotSeenRecently,
    FirstTimeOnly,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub enabled: bool,
    pub artwork: bool,
    pub dimensions: bool,
    /// Percent, for short, medium and long names.
    pub artwork_sizes: [u32; 3],
    pub text_size: u32,
    pub text_color: u32,
    pub text_shadow: bool,
    /// None works it out from the text's colour.
    pub shadow_color: Option<u32>,
    /// -1, 0 or 1: left, centre, right and top, middle, bottom.
    pub anchor: [i32; 2],
    pub nudge: [i32; 2],
    pub fade_in: u32,
    pub hold: u32,
    pub fade_out: u32,
    pub min_hold: u32,
    pub distance: i32,
    pub faster_fades: bool,
    pub end_when_leaving: bool,
    pub hide_gliding: bool,
    pub underground: Underground,
    pub show_when: ShowWhen,
    pub remember: usize,
    /// Ticks.
    pub cooldown: u64,
    pub skip_spawn: bool,
    /// Biome and dimension ids, from the text file.
    pub never_show: HashSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            artwork: true,
            dimensions: true,
            artwork_sizes: [300, 275, 250],
            text_size: 150,
            text_color: 0xFF_FFFF,
            text_shadow: true,
            shadow_color: None,
            anchor: [0, -1],
            nudge: [0, 0],
            fade_in: 8,
            hold: 40,
            fade_out: 16,
            min_hold: 20,
            distance: 3,
            faster_fades: false,
            end_when_leaving: false,
            hide_gliding: false,
            underground: Underground::Hide,
            show_when: ShowWhen::Always,
            remember: 5,
            cooldown: 0,
            skip_spawn: false,
            never_show: HashSet::new(),
        }
    }
}

const ANCHORS: [&str; 9] = [
    "top_left",
    "top_center",
    "top_right",
    "middle_left",
    "middle_center",
    "middle_right",
    "bottom_left",
    "bottom_center",
    "bottom_right",
];

/// The sides of `ANCHORS[index]`, as `Settings::anchor` has them.
fn sides(index: u32) -> [i32; 2] {
    let index = index as i32;
    [index % 3 - 1, index / 3 - 1]
}

const UNDERGROUND: [&str; 3] = ["show", "plain_text", "hide"];
const SHOW_WHEN: [&str; 3] = ["always", "not_seen_recently", "first_time_only"];

/// Each setting under its heading, in the order the page shows them.
fn specs() -> Vec<(&'static str, SettingSpec)> {
    let label = |key: &str| format!("wanderingtraveler.setting.{key}");
    let toggle = |key, on| SettingSpec::toggle(key, label(key), on);
    let range =
        |key, min, max, step, value| SettingSpec::range(key, label(key), min, max, step, value);
    let choice = |key, group: &str, options: &[&str], value| {
        let options = options
            .iter()
            .map(|option| format!("wanderingtraveler.{group}.{option}"));
        SettingSpec::choice(key, label(key), options, value)
    };
    let size = |key, value| range(key, 50.0, 600.0, 5.0, value);
    let color = |key, value| SettingSpec::color(key, label(key), value);
    [
        ("general", toggle("show_biome_titles", true)),
        ("general", toggle("use_artwork", true)),
        ("general", toggle("show_dimension_titles", true)),
        ("appearance", size("size_short_names", 300.0)),
        ("appearance", size("size_medium_names", 275.0)),
        ("appearance", size("size_long_names", 250.0)),
        ("appearance", size("size_plain_text", 150.0)),
        ("appearance", color("plain_text_colour", 0xFF_FFFF)),
        ("appearance", toggle("plain_text_shadow", true)),
        ("appearance", toggle("derive_shadow_colour_from_text", true)),
        ("appearance", color("plain_text_shadow_colour", 0x3F_3F3F)),
        (
            "placement",
            choice("corner_of_the_screen", "anchor", &ANCHORS, 1),
        ),
        ("placement", range("offset_right", -300.0, 300.0, 1.0, 0.0)),
        ("placement", range("offset_down", -300.0, 300.0, 1.0, 0.0)),
        ("timing", range("fade_in_ticks", 0.0, 60.0, 1.0, 8.0)),
        (
            "timing",
            range("time_on_screen_ticks", 0.0, 400.0, 1.0, 40.0),
        ),
        ("timing", range("fade_out_ticks", 0.0, 60.0, 1.0, 16.0)),
        (
            "timing",
            range("minimum_time_on_screen", 0.0, 60.0, 1.0, 20.0),
        ),
        (
            "timing",
            range("distance_into_a_biome", 0.0, 16.0, 1.0, 3.0),
        ),
        ("timing", toggle("faster_fades_when_busy", false)),
        ("timing", toggle("end_title_when_you_leave", false)),
        ("situations", toggle("hide_while_flying_with_elytra", false)),
        (
            "situations",
            choice(
                "surface_biomes_while_underground",
                "underground",
                &UNDERGROUND,
                2,
            ),
        ),
        (
            "suppression",
            choice("show_a_title", "showwhen", &SHOW_WHEN, 0),
        ),
        (
            "suppression",
            range("remember_last_titles", 1.0, 50.0, 1.0, 5.0),
        ),
        (
            "suppression",
            range("same_title_cooldown", 0.0, 120.0, 1.0, 0.0),
        ),
        ("suppression", toggle("skip_the_biome_you_spawn_in", false)),
    ]
    .into_iter()
    .map(|(category, spec)| {
        let tooltip = format!("{}.tooltip", spec.label);
        (category, spec.tooltip(tooltip))
    })
    .collect()
}

/// A setting that only means something while an earlier one has this value.
const SHOWN_WHEN: [(&str, &str, SettingValue); 2] = [
    (
        "plain_text_shadow_colour",
        "derive_shadow_colour_from_text",
        SettingValue::Toggle(false),
    ),
    (
        "remember_last_titles",
        "show_a_title",
        SettingValue::Choice(1),
    ),
];

pub fn register(registrar: &mut dyn Registrar) {
    let mut refused = Vec::new();
    for (category, spec) in specs() {
        let key = spec.key.clone();
        let heading = format!("wanderingtraveler.category.{category}");
        refused.extend(
            registrar
                .register_setting(spec)
                .err()
                .map(|e| e.to_string()),
        );
        refused.extend(
            registrar
                .categorize_setting(&key, &heading)
                .err()
                .map(|e| e.to_string()),
        );
    }
    for (key, when, value) in SHOWN_WHEN {
        refused.extend(
            registrar
                .show_setting_when_choice(key, when, value)
                .err()
                .map(|e| e.to_string()),
        );
    }
    // A setting that is refused reads as its default.
    for why in refused {
        eprintln!("[wanderingtraveler] settings: {why}");
    }
}

impl Settings {
    /// What the player chose, read again; `never_show` comes from its own file and stays.
    pub fn read(&mut self, host: &dyn ClientHost) {
        let usual = Self::default();
        let on = |key, usual| host.setting_bool(key).unwrap_or(usual);
        let number = |key, usual: f64| host.setting_f64(key).unwrap_or(usual).round();
        let count = |key, usual: u32| number(key, usual.into()) as u32;
        let pick = |key| host.setting_choice(key);
        let color = |key, usual| host.setting_color(key).unwrap_or(usual);
        let [short, medium, long] = usual.artwork_sizes;
        let anchor = pick("corner_of_the_screen").unwrap_or(1);
        *self = Self {
            enabled: on("show_biome_titles", usual.enabled),
            artwork: on("use_artwork", usual.artwork),
            dimensions: on("show_dimension_titles", usual.dimensions),
            artwork_sizes: [
                count("size_short_names", short),
                count("size_medium_names", medium),
                count("size_long_names", long),
            ],
            text_size: count("size_plain_text", usual.text_size),
            text_color: color("plain_text_colour", usual.text_color),
            text_shadow: on("plain_text_shadow", usual.text_shadow),
            shadow_color: (!on("derive_shadow_colour_from_text", true))
                .then(|| color("plain_text_shadow_colour", 0x3F_3F3F)),
            anchor: sides(anchor),
            nudge: ["offset_right", "offset_down"].map(|key| number(key, 0.0) as i32),
            fade_in: count("fade_in_ticks", usual.fade_in),
            hold: count("time_on_screen_ticks", usual.hold),
            fade_out: count("fade_out_ticks", usual.fade_out),
            min_hold: count("minimum_time_on_screen", usual.min_hold),
            distance: number("distance_into_a_biome", usual.distance.into()) as i32,
            faster_fades: on("faster_fades_when_busy", usual.faster_fades),
            end_when_leaving: on("end_title_when_you_leave", usual.end_when_leaving),
            hide_gliding: on("hide_while_flying_with_elytra", usual.hide_gliding),
            underground: match pick("surface_biomes_while_underground") {
                Some(0) => Underground::Show,
                Some(1) => Underground::PlainText,
                _ => Underground::Hide,
            },
            show_when: match pick("show_a_title") {
                Some(1) => ShowWhen::NotSeenRecently,
                Some(2) => ShowWhen::FirstTimeOnly,
                _ => ShowWhen::Always,
            },
            remember: count("remember_last_titles", usual.remember as u32) as usize,
            cooldown: u64::from(count("same_title_cooldown", 0)) * 20,
            skip_spawn: on("skip_the_biome_you_spawn_in", usual.skip_spawn),
            never_show: std::mem::take(&mut self.never_show),
        };
    }

    /// The shadow's colour: a quarter of the text's, as the game's own text has.
    pub fn shadow(&self) -> u32 {
        self.shadow_color
            .unwrap_or((self.text_color & 0xFC_FCFC) >> 2)
    }
}

/// The page has no control for a list, so this one setting is a file.
pub const NEVER_SHOW_FILE: &str = "wanderingtraveler-never-show.txt";
pub const NEVER_SHOW_DEFAULT: &str = "\
# Wandering Traveler: places that never get a title.
# One biome or dimension id per line, for example:
#   minecraft:river
# A name on its own is a vanilla one. Saving this file applies it at once.
";

pub fn never_show(text: &str) -> HashSet<String> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim().to_lowercase())
        .filter(|id| !id.is_empty())
        .map(|id| {
            if id.contains(':') {
                id
            } else {
                format!("minecraft:{id}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANG: &str = include_str!("../assets/wanderingtraveler/lang/en_us.json");

    #[test]
    fn the_game_takes_every_setting_and_each_text_has_a_translation() {
        let has = |key: &str| assert!(LANG.contains(&format!("\"{key}\":")), "no text for {key}");
        let mut keys = HashSet::new();
        for (category, spec) in specs() {
            assert_eq!(spec.check(), Ok(()), "{}", spec.key);
            assert!(keys.insert(spec.key.clone()), "{} twice", spec.key);
            has(&spec.label);
            has(spec.tooltip.as_ref().unwrap());
            has(&format!("wanderingtraveler.category.{category}"));
            if let mod_api::SettingKind::Choice { options, .. } = &spec.kind {
                options.iter().for_each(|option| has(option));
            }
        }
        for (key, when, value) in SHOWN_WHEN {
            let at = |key| {
                specs()
                    .iter()
                    .position(|(_, spec)| spec.key == key)
                    .unwrap()
            };
            assert!(at(when) < at(key));
            assert!(specs()[at(when)].1.store(value).is_some());
        }
    }

    #[test]
    fn the_file_lists_ids_and_ignores_comments() {
        assert_eq!(never_show(NEVER_SHOW_DEFAULT), HashSet::new());
        let ids = never_show("# no\n River \r\nmod:A_b # why\n\n");
        assert_eq!(
            ids,
            HashSet::from(["minecraft:river".into(), "mod:a_b".into()])
        );
    }

    #[test]
    fn the_shadow_follows_the_text_unless_it_is_chosen() {
        let mut settings = Settings::default();
        assert_eq!(settings.shadow(), 0x3F_3F3F);
        settings.shadow_color = Some(0x12_3456);
        assert_eq!(settings.shadow(), 0x12_3456);
    }

    #[test]
    fn each_position_is_where_its_name_says() {
        for (name, index) in ANCHORS.iter().zip(0..) {
            let (row, column) = name.split_once('_').unwrap();
            let at = |name, names: [&str; 3]| names.iter().position(|n| *n == name).unwrap() as i32;
            let across = at(column, ["left", "center", "right"]) - 1;
            let down = at(row, ["top", "middle", "bottom"]) - 1;
            assert_eq!(sides(index), [across, down], "{name}");
        }
        assert_eq!(sides(1), Settings::default().anchor);
    }
}
