//! The settings as plain values: the colours, `config/hitbox_colors.cfg`'s text and the rows on
//! the mod's page in Options > Mods, which hold the same settings.

pub const CONFIG_FILE: &str = "hitbox_colors.cfg";

/// The game's own line width, in pixels.
pub const VANILLA_WIDTH: f32 = 2.5;
/// Seconds for the rainbow to go once round.
const RAINBOW_PERIOD: f64 = 4.0;

/// The keys of the settings page's rows. All but the custom colours and `RESET` are the config
/// file's own.
pub mod key {
    pub const ENABLED: &str = "enabled";
    pub const BOX_COLOR: &str = "box_color";
    pub const BOX_CUSTOM: &str = "box_color_custom";
    pub const OPACITY: &str = "opacity";
    pub const LINE_WIDTH: &str = "line_width";
    pub const EYE_LINE: &str = "eye_line";
    pub const VIEW_ARROW: &str = "view_arrow";
    pub const SHOW: &str = "show";
    pub const REACH_COLORS: &str = "reach_colors";
    pub const REACH_FOR: &str = "reach_for";
    pub const IN_REACH_COLOR: &str = "in_reach_color";
    pub const IN_REACH_CUSTOM: &str = "in_reach_color_custom";
    pub const AIM_COLOR: &str = "aim_color";
    pub const AIM_CUSTOM: &str = "aim_color_custom";
    /// A switch that puts every setting back and turns itself off.
    pub const RESET: &str = "reset";
}

/// A colour setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    /// `0xRRGGBB`.
    Rgb(u32),
    /// The hue goes round over time.
    Rainbow,
}

/// The colour rows' option after the presets: the colour of the row below.
pub const CUSTOM: usize = PRESETS.len();
/// A custom colour before the player picks one.
pub const CUSTOM_DEFAULT: Color = Color::Rgb(0xFF_FFFF);

/// The named colours, in the order the settings page steps through them.
pub const PRESETS: [(&str, Color); 14] = [
    ("white", Color::Rgb(0xFF_FFFF)),
    ("red", Color::Rgb(0xFF_2020)),
    ("orange", Color::Rgb(0xFF_8C00)),
    ("yellow", Color::Rgb(0xFF_EE00)),
    ("lime", Color::Rgb(0x55_FF55)),
    ("green", Color::Rgb(0x00_A030)),
    ("cyan", Color::Rgb(0x00_E5FF)),
    ("light_blue", Color::Rgb(0x55_AAFF)),
    ("blue", Color::Rgb(0x20_40FF)),
    ("purple", Color::Rgb(0x99_33FF)),
    ("magenta", Color::Rgb(0xFF_33FF)),
    ("pink", Color::Rgb(0xFF_88CC)),
    ("black", Color::Rgb(0x00_0000)),
    ("rainbow", Color::Rainbow),
];

impl Color {
    fn named(name: &str) -> Option<Self> {
        let key = |s: &str| s.replace([' ', '_', '-'], "").to_ascii_lowercase();
        PRESETS.iter().find(|(n, _)| key(n) == key(name)).map(|(_, c)| *c)
    }
    /// Its place in [`PRESETS`], if it is one of them.
    fn preset(self) -> Option<usize> {
        PRESETS.iter().position(|(_, c)| *c == self)
    }
    /// How the config file writes it: a preset's name, or `#RRGGBB`.
    fn key(self) -> String {
        match (self.preset(), self) {
            (Some(i), _) => PRESETS[i].0.into(),
            (None, Color::Rgb(rgb)) => format!("#{rgb:06X}"),
            (None, Color::Rainbow) => "rainbow".into(),
        }
    }
    /// A preset name or `#RRGGBB` (`#` optional).
    fn parse(value: &str) -> Option<Self> {
        if let Some(c) = Self::named(value) {
            return Some(c);
        }
        let hex = value.strip_prefix('#').unwrap_or(value);
        (hex.len() == 6)
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten()
            .map(Color::Rgb)
    }
    /// `0xRRGGBB` at `time` seconds.
    pub fn rgb(self, time: f64) -> u32 {
        match self {
            Color::Rgb(rgb) => rgb & 0xFF_FFFF,
            Color::Rainbow => hue((time / RAINBOW_PERIOD).rem_euclid(1.0)),
        }
    }
}

/// A fully saturated colour of hue `h` (0 to 1).
fn hue(h: f64) -> u32 {
    let x = h * 6.0;
    let f = x - x.floor();
    let up = (f * 255.0).round() as u32;
    let down = 255 - up;
    let (r, g, b) = match x.floor() as u32 % 6 {
        0 => (255, up, 0),
        1 => (down, 255, 0),
        2 => (0, 255, up),
        3 => (0, down, 255),
        4 => (up, 0, 255),
        _ => (255, 0, down),
    };
    r << 16 | g << 8 | b
}

/// Which boxes are drawn at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// Every box F3+B draws: mobs, players, items, arrows, boats...
    All,
    /// Living mobs and players.
    Mobs,
    /// Players only (others and your own in third person).
    Players,
}

/// Whose box turns the reach colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReachFor {
    Players,
    /// Players and hostile mobs.
    Hostile,
    /// Every living mob and player.
    Mobs,
}

/// A setting with a fixed list of values, in the order the settings page steps through them.
pub trait Named: Sized + Copy + PartialEq + 'static {
    const ALL: &'static [Self];
    /// How the config file writes it.
    fn key(self) -> &'static str;
    fn parse(value: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.key().eq_ignore_ascii_case(value))
    }
    fn index(self) -> usize {
        Self::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }
}

impl Named for Show {
    const ALL: &'static [Self] = &[Show::All, Show::Mobs, Show::Players];
    fn key(self) -> &'static str {
        match self {
            Show::All => "all",
            Show::Mobs => "mobs",
            Show::Players => "players",
        }
    }
}

impl Named for ReachFor {
    const ALL: &'static [Self] = &[ReachFor::Players, ReachFor::Hostile, ReachFor::Mobs];
    fn key(self) -> &'static str {
        match self {
            ReachFor::Players => "players",
            ReachFor::Hostile => "hostile",
            ReachFor::Mobs => "mobs",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub box_color: Color,
    /// Percent, 10 to 100.
    pub opacity: u8,
    pub line_width: f32,
    pub eye_line: bool,
    pub view_arrow: bool,
    pub show: Show,
    pub reach_colors: bool,
    pub reach_for: ReachFor,
    pub in_reach_color: Color,
    /// `None`: an aimed box keeps the in-reach colour.
    pub aim_color: Option<Color>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            box_color: Color::Rgb(0xFF_FFFF),
            opacity: 100,
            line_width: VANILLA_WIDTH,
            eye_line: true,
            view_arrow: true,
            show: Show::All,
            reach_colors: true,
            reach_for: ReachFor::Players,
            in_reach_color: Color::Rgb(0xFF_2020),
            aim_color: None,
        }
    }
}

impl Config {
    fn apply(&mut self, key: &str, value: &str) -> Result<(), String> {
        let flag = || parse_bool(value).ok_or_else(|| format!("{key}: expected true or false"));
        let color = || Color::parse(value).ok_or_else(|| format!("{key}: expected a colour name or #RRGGBB"));
        match key {
            "enabled" => self.enabled = flag()?,
            "eye_line" => self.eye_line = flag()?,
            "view_arrow" => self.view_arrow = flag()?,
            "reach_colors" => self.reach_colors = flag()?,
            "box_color" => self.box_color = color()?,
            "in_reach_color" => self.in_reach_color = color()?,
            "aim_color" => {
                self.aim_color = if value.eq_ignore_ascii_case("same") { None } else { Some(color()?) }
            }
            "opacity" => {
                self.opacity = value
                    .trim_end_matches('%')
                    .parse()
                    .ok()
                    .filter(|o| (10..=100).contains(o))
                    .ok_or_else(|| format!("{key}: expected 10 to 100"))?
            }
            "line_width" => {
                self.line_width = value
                    .parse()
                    .ok()
                    .filter(|w: &f32| (0.5..=10.0).contains(w))
                    .ok_or_else(|| format!("{key}: expected 0.5 to 10"))?
            }
            "show" => self.show = Show::parse(value).ok_or_else(|| format!("{key}: unknown value {value}"))?,
            "reach_for" => {
                self.reach_for = ReachFor::parse(value).ok_or_else(|| format!("{key}: unknown value {value}"))?
            }
            _ => return Err(format!("unknown setting {key}")),
        }
        Ok(())
    }

    /// The settings in `text`; a bad line keeps that setting's default and
    /// gives a note.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut config = Self::default();
        let mut notes = Vec::new();
        for (n, line) in text.lines().enumerate() {
            // `#` starts a comment, except as the first character of a value
            // (`box_color = #00FF00`).
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let applied = match line.split_once('=') {
                Some((key, value)) => {
                    let value = value.trim();
                    let value = match value.get(1..).and_then(|rest| rest.find('#')) {
                        Some(i) => value[..=i].trim(),
                        None => value,
                    };
                    config.apply(&key.trim().to_ascii_lowercase(), value)
                }
                None => Err("expected key = value".to_string()),
            };
            if let Err(e) = applied {
                notes.push(format!("line {}: {e}", n + 1));
            }
        }
        (config, notes)
    }

    pub fn to_text(&self) -> String {
        format!(
            "# Hitbox Colors settings. Options > Mods > Hitbox Colors changes them too, and a\n\
             # change saved here is picked up while the game runs.\n\
             # The boxes are the game's F3+B hitboxes: press F3+B to show them.\n\
             # Colours: a name (white, red, orange, yellow, lime, green, cyan, light_blue,\n\
             # blue, purple, magenta, pink, black, rainbow) or #RRGGBB.\n\
             #\n\
             # Recolour the hitboxes at all (false: the game's own look).\n\
             enabled = {}\n\
             # The box's colour.\n\
             box_color = {}\n\
             # How solid the lines are, 10 to 100 (percent).\n\
             opacity = {}\n\
             # Line width in pixels, 0.5 to 10 (the game's is 2.5).\n\
             line_width = {}\n\
             # The red eye-height line of living entities.\n\
             eye_line = {}\n\
             # The blue arrow showing where an entity looks.\n\
             view_arrow = {}\n\
             # Which boxes to draw: all, mobs (mobs and players) or players.\n\
             show = {}\n\
             # Turn a box another colour while it is within your attack reach.\n\
             reach_colors = {}\n\
             # Whose box does that: players, hostile (players and hostile mobs) or mobs.\n\
             reach_for = {}\n\
             # The colour of a box in reach.\n\
             in_reach_color = {}\n\
             # The colour of the box under your crosshair while in reach, or same.\n\
             aim_color = {}\n",
            self.enabled,
            self.box_color.key(),
            self.opacity,
            self.line_width,
            self.eye_line,
            self.view_arrow,
            self.show.key(),
            self.reach_colors,
            self.reach_for.key(),
            self.in_reach_color.key(),
            self.aim_color.map_or("same".into(), Color::key),
        )
    }

    /// Every row of the settings page with the text the game keeps for it. A colour is two rows: a
    /// preset's index and, for one that is none, the custom colour itself (left as the player last
    /// picked it otherwise).
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        let mut rows = vec![
            (key::ENABLED, self.enabled.to_string()),
            (key::OPACITY, self.opacity.to_string()),
            (key::LINE_WIDTH, self.line_width.to_string()),
            (key::EYE_LINE, self.eye_line.to_string()),
            (key::VIEW_ARROW, self.view_arrow.to_string()),
            (key::SHOW, self.show.index().to_string()),
            (key::REACH_COLORS, self.reach_colors.to_string()),
            (key::REACH_FOR, self.reach_for.index().to_string()),
            (key::RESET, false.to_string()),
        ];
        let mut color = |row, custom_row, color: Color, first: usize| {
            rows.push((row, (first + color.preset().unwrap_or(CUSTOM)).to_string()));
            if let (None, Color::Rgb(rgb)) = (color.preset(), color) {
                rows.push((custom_row, format!("#{rgb:06x}")));
            }
        };
        color(key::BOX_COLOR, key::BOX_CUSTOM, self.box_color, 0);
        color(key::IN_REACH_COLOR, key::IN_REACH_CUSTOM, self.in_reach_color, 0);
        match self.aim_color {
            Some(aim) => color(key::AIM_COLOR, key::AIM_CUSTOM, aim, 1),
            None => rows.push((key::AIM_COLOR, "0".into())),
        }
        rows
    }

    /// The player changed row `changed` of the settings page: that setting follows it. `row` reads
    /// a row's kept text.
    pub fn set_row(&mut self, changed: &str, row: impl Fn(&str) -> Option<String>) {
        let index = |key: &str| row(key).and_then(|v| v.trim().parse::<usize>().ok());
        // The colour picked by a preset row whose presets start at `first`.
        let color = |preset_row: &str, custom_row: &str, first: usize| {
            let i = index(preset_row)?.checked_sub(first)?;
            match PRESETS.get(i) {
                Some((_, c)) => Some(*c),
                None => Some(row(custom_row).and_then(|v| Color::parse(v.trim())).unwrap_or(CUSTOM_DEFAULT)),
            }
        };
        match changed {
            key::BOX_COLOR | key::BOX_CUSTOM => {
                if let Some(c) = color(key::BOX_COLOR, key::BOX_CUSTOM, 0) {
                    self.box_color = c;
                }
            }
            key::IN_REACH_COLOR | key::IN_REACH_CUSTOM => {
                if let Some(c) = color(key::IN_REACH_COLOR, key::IN_REACH_CUSTOM, 0) {
                    self.in_reach_color = c;
                }
            }
            key::AIM_COLOR | key::AIM_CUSTOM => self.aim_color = color(key::AIM_COLOR, key::AIM_CUSTOM, 1),
            key::SHOW => {
                if let Some(show) = index(key::SHOW).and_then(|i| Show::ALL.get(i)) {
                    self.show = *show;
                }
            }
            key::REACH_FOR => {
                if let Some(reach_for) = index(key::REACH_FOR).and_then(|i| ReachFor::ALL.get(i)) {
                    self.reach_for = *reach_for;
                }
            }
            key::RESET => {
                if row(key::RESET).is_some_and(|v| v.trim() == "true") {
                    *self = Self::default();
                }
            }
            // The other rows keep their value as the config file writes it, within its limits.
            _ => {
                if let Some(value) = row(changed) {
                    let _ = self.apply(changed, value.trim());
                }
            }
        }
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" | "1" => Some(true),
        "false" | "off" | "no" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn config_round_trips() {
        let config = Config {
            enabled: false,
            box_color: Color::Rgb(0x12_34AB),
            opacity: 50,
            line_width: 4.0,
            eye_line: false,
            view_arrow: false,
            show: Show::Players,
            reach_colors: false,
            reach_for: ReachFor::Hostile,
            in_reach_color: Color::Rainbow,
            aim_color: Some(Color::Rgb(0x55_FF55)),
        };
        let (read, notes) = Config::parse(&config.to_text());
        assert_eq!(read, config);
        assert!(notes.is_empty(), "{notes:?}");
        let (read, notes) = Config::parse(&Config::default().to_text());
        assert_eq!(read, Config::default());
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn colours_parse_by_name_or_hex() {
        assert_eq!(Color::parse("Light Blue"), Some(Color::Rgb(0x55_AAFF)));
        assert_eq!(Color::parse("light_blue"), Some(Color::Rgb(0x55_AAFF)));
        assert_eq!(Color::parse("#ff00aa"), Some(Color::Rgb(0xFF_00AA)));
        assert_eq!(Color::parse("FF00AA"), Some(Color::Rgb(0xFF_00AA)));
        assert_eq!(Color::parse("rainbow"), Some(Color::Rainbow));
        assert_eq!(Color::parse("#FFF"), None);
        assert_eq!(Color::parse("sunset"), None);
        assert_eq!(Color::Rgb(0x12_34AB).key(), "#1234AB");
        assert_eq!(Color::Rgb(0xFF_FFFF).key(), "white");
    }

    #[test]
    fn a_hex_value_is_not_a_comment() {
        let (read, notes) = Config::parse("box_color = #00FF00 # green\n# a comment\n  # another");
        assert_eq!(read.box_color, Color::Rgb(0x00_FF00));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn bad_values_fall_back_with_a_note() {
        let (read, notes) =
            Config::parse("opacity = 5\nline_width = 99\nshow = moon\nbox_color = sunset\nnope\nwhat = 1");
        assert_eq!(read, Config::default());
        assert_eq!(notes.len(), 6, "{notes:?}");
        assert!(notes[0].starts_with("line 1:"));
    }

    #[test]
    fn rainbow_goes_round() {
        assert_eq!(Color::Rainbow.rgb(0.0), 0xFF_0000);
        assert_eq!(Color::Rainbow.rgb(RAINBOW_PERIOD / 3.0), 0x00_FF00);
        assert_eq!(Color::Rainbow.rgb(RAINBOW_PERIOD * 2.0 / 3.0), 0x00_00FF);
        assert_eq!(Color::Rainbow.rgb(RAINBOW_PERIOD), 0xFF_0000);
    }

    /// A config's rows, as the game keeps them.
    fn kept(config: &Config) -> HashMap<String, String> {
        config.rows().into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }

    #[test]
    fn rows_give_every_setting_back() {
        let config = Config {
            enabled: false,
            box_color: Color::Rgb(0x12_34AB),
            opacity: 33,
            line_width: 2.3,
            eye_line: false,
            view_arrow: false,
            show: Show::Players,
            reach_colors: false,
            reach_for: ReachFor::Mobs,
            in_reach_color: Color::Rainbow,
            aim_color: Some(Color::Rgb(0x65_4321)),
        };
        let rows = kept(&config);
        let mut read = Config::default();
        for key in rows.keys() {
            read.set_row(key, |k| rows.get(k).cloned());
        }
        assert_eq!(read, config);
    }

    #[test]
    fn the_custom_colour_counts_only_while_custom_is_picked() {
        let mut rows = kept(&Config::default());
        rows.insert(key::AIM_CUSTOM.into(), "#0a0b0c".into());
        let mut config = Config::default();
        config.set_row(key::AIM_CUSTOM, |k| rows.get(k).cloned());
        assert_eq!(config.aim_color, None, "same as in reach");
        rows.insert(key::AIM_COLOR.into(), (1 + CUSTOM).to_string());
        config.set_row(key::AIM_COLOR, |k| rows.get(k).cloned());
        assert_eq!(config.aim_color, Some(Color::Rgb(0x0A_0B0C)));
        rows.insert(key::AIM_COLOR.into(), "1".into());
        config.set_row(key::AIM_COLOR, |k| rows.get(k).cloned());
        assert_eq!(config.aim_color, Some(PRESETS[0].1));
    }

    #[test]
    fn reset_puts_the_defaults_back_only_when_switched_on() {
        let changed = Config { opacity: 50, enabled: false, ..Config::default() };
        let mut config = changed.clone();
        config.set_row(key::RESET, |_| Some("false".into()));
        assert_eq!(config, changed);
        config.set_row(key::RESET, |_| Some("true".into()));
        assert_eq!(config, Config::default());
        assert!(config.rows().contains(&(key::RESET, "false".into())), "the switch goes back off");
    }
}
