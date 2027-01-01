//! Pure rules for Overloaded Armor Bar — no `mod_api` types, no game access.
//!
//! The jar's one behaviour is `ArmorBar.calculateArmorIcons(int)`: the vanilla
//! bar holds 20 points, and every further 20 points becomes a new *scale* with
//! its own colour. Ten icons of 2 points each show the current scale; a HALF
//! icon shows the previous scale on its right side. The other rows of the HUD
//! (hearts, food, air) are reproduced only because `health_hud` replaces them
//! all — they are not a family of this mod.

/// The jar's own `Configs.ClientConfig.colorValues` default (`Configs$Client`,
/// read from the cached class), in order. The sixth colour is forced for every
/// scale beyond it, exactly as `ArmorBar.setArmorIconColor` clamps the index.
pub const PALETTE: [&str; 6] = [
    "#FFFFFF", "#FF5500", "#FFC747", "#27FFE3", "#00FF00", "#7F00FF",
];

/// One icon out of the ten the mod draws (`ArmorIcon.Type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    None,
    Half,
    Full,
}

/// An RGB triple parsed from `#RRGGBB`. An invalid string leaves white, which
/// is the jar's `ArmorIconColor` constructor default when `setColorFromHex`
/// refuses the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// The jar's `^#[0-9A-Fa-f]{6}$` parse. Invalid -> `None` (caller uses white).
    pub fn parse(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() != 7 || b[0] != b'#' {
            return None;
        }
        let byte = |at: usize| {
            let hi = (b[at] as char).to_digit(16)?;
            let lo = (b[at + 1] as char).to_digit(16)?;
            Some((hi * 16 + lo) as u8)
        };
        Some(Self {
            r: byte(1)?,
            g: byte(3)?,
            b: byte(5)?,
        })
    }

    /// Packed ARGB for `GuiDraw` blits: alpha 255, R/G/B from the palette.
    pub fn argb(self) -> u32 {
        0xFF00_0000 | ((self.r as u32) << 16) | ((self.g as u32) << 8) | self.b as u32
    }

    /// `#RRGGBB` for the parsed readout, uppercase as the jar declares it.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

impl Default for Rgb {
    fn default() -> Self {
        Self {
            r: 255,
            g: 255,
            b: 255,
        }
    }
}

/// The result for one of the ten icons: its fill state and the two tier
/// colours (`primary` covers FULL and the left of HALF; `secondary` the right).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmorIcon {
    pub kind: IconKind,
    pub primary: Rgb,
    pub secondary: Rgb,
}

/// The jar's client config: its two optional flags (both `false` by default)
/// and the six `colorValues` read from `config/overloadedarmorbar-client.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub always_show: bool,
    pub show_empty: bool,
    pub colors: Vec<Rgb>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            always_show: false,
            show_empty: false,
            colors: PALETTE
                .iter()
                .map(|s| Rgb::parse(s).unwrap_or_default())
                .collect(),
        }
    }
}

/// The adjusted scale and the ten icons for `armor` points. This is the whole
/// ported family; `calculate_icons` in the jar is mirrored line for line.
pub fn armor_plan(armor: i32) -> (i32, [ArmorIcon; 10]) {
    armor_plan_with(armor, &default_colors())
}

/// The same plan with the colours read from the client config. The jar clamps
/// the palette index to `colors.size() - 1`, so the last colour is forced for
/// every later tier.
pub fn armor_plan_with(armor: i32, colors: &[Rgb]) -> (i32, [ArmorIcon; 10]) {
    let mut scale = armor / 20;
    let mut counter = armor - scale * 20;
    // The jar's exact-wrap case: a full bar at 20/40/… points uses the previous
    // tier's colour, not an empty row of the new one.
    if scale > 0 && counter == 0 {
        scale -= 1;
        counter = 20;
    }
    let last = colors.len().saturating_sub(1) as i32;
    let tier = |index: i32| -> Rgb {
        colors
            .get(index.clamp(0, last) as usize)
            .copied()
            .unwrap_or_default()
    };
    let mut icons = [ArmorIcon {
        kind: IconKind::None,
        primary: Rgb::default(),
        secondary: Rgb::default(),
    }; 10];
    for icon in &mut icons {
        let primary = if counter >= 1 {
            tier(scale)
        } else {
            tier(scale - 1)
        };
        let (kind, spent) = if counter >= 2 {
            (IconKind::Full, 2)
        } else if counter == 1 {
            (IconKind::Half, 1)
        } else {
            (IconKind::None, 0)
        };
        *icon = ArmorIcon {
            kind,
            primary,
            secondary: if kind == IconKind::Half {
                tier(scale - 1)
            } else {
                Rgb::default()
            },
        };
        counter -= spent;
    }
    (scale, icons)
}

/// The ten icon states as `F`/`H`/`N`, the compact form the probe prints.
pub fn icon_chars(icons: &[ArmorIcon; 10]) -> String {
    icons
        .iter()
        .map(|icon| match icon.kind {
            IconKind::Full => 'F',
            IconKind::Half => 'H',
            IconKind::None => 'N',
        })
        .collect()
}

/// The parsed client readout the harness asserts: it is produced by the very
/// same `armor_plan` the `health_hud` hook uses.
pub fn plan_line(armor: i32) -> String {
    plan_line_with(armor, &default_colors())
}

/// The jar's palette as parsed `Rgb` values, used when no config has been read.
pub fn default_colors() -> Vec<Rgb> {
    PALETTE
        .iter()
        .map(|s| Rgb::parse(s).unwrap_or_default())
        .collect()
}

/// The parsed readout with the palette the client config actually supplied.
pub fn plan_line_with(armor: i32, colors: &[Rgb]) -> String {
    let (scale, icons) = armor_plan_with(armor, colors);
    let last = colors.len().saturating_sub(1) as i32;
    let tier = |index: i32| -> Rgb {
        colors
            .get(index.clamp(0, last) as usize)
            .copied()
            .unwrap_or_default()
    };
    format!(
        "oab armor={armor} scale={scale} icons={} primary={} secondary={}",
        icon_chars(&icons),
        tier(scale).hex(),
        tier(scale - 1).hex()
    )
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Parse the client config text. Missing keys keep the jar's defaults; an
/// invalid `#RRGGBB` keeps that slot's default colour, as the jar's strict
/// `ArmorIconColor` parse does.
pub fn parse_config(text: &str) -> Config {
    let mut cfg = Config::default();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "alwaysShowArmorBar" | "always_show_armor_bar" => {
                if let Some(b) = parse_bool(value) {
                    cfg.always_show = b;
                }
            }
            "showEmptyArmorIcons" | "show_empty_armor_icons" => {
                if let Some(b) = parse_bool(value) {
                    cfg.show_empty = b;
                }
            }
            "colorValues" | "color_values" => {
                let list = value.trim().trim_start_matches('[').trim_end_matches(']');
                let mut colors = Vec::new();
                for part in list.split(',') {
                    let hex = part.trim().trim_matches(['"', '\'']);
                    // The jar's `setColorFromHex` leaves the constructor's white
                    // on a bad string, so an invalid config colour is white too.
                    colors.push(Rgb::parse(hex).unwrap_or_default());
                }
                if !colors.is_empty() {
                    cfg.colors = colors;
                }
            }
            _ => {}
        }
    }
    cfg
}

/// The TOML text written to `config/overloadedarmorbar-client.toml`.
pub fn format_config(cfg: &Config) -> String {
    let colors = if cfg.colors.is_empty() {
        default_colors()
    } else {
        cfg.colors.clone()
    };
    let values = colors
        .iter()
        .map(|c| format!("\"{}\"", c.hex()))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "# Overloaded Armor Bar client config (read by the Horizon port)\n\
         alwaysShowArmorBar = {}\n\
         showEmptyArmorIcons = {}\n\
         colorValues = [{}]\n",
        cfg.always_show, cfg.show_empty, values
    )
}

/// How many NONE slots the current config turns into `armor_empty` draws.
pub fn empty_icon_count(armor: i32, cfg: &Config) -> usize {
    if armor <= 0 && !cfg.always_show {
        return 0;
    }
    armor_plan_with(armor.max(0), &cfg.colors)
        .1
        .iter()
        .filter(|icon| icon.kind == IconKind::None)
        .count()
}

/// How many `hud/armor_empty` sprites the config would draw. A NONE slot is
/// drawn only when `showEmptyArmorIcons` is on and the bar is in fact shown.
pub fn empty_draw_count(armor: i32, cfg: &Config) -> usize {
    if !cfg.show_empty {
        return 0;
    }
    empty_icon_count(armor, cfg)
}

/// The `/oab hud` readout, with the config fields the harness asserts.
pub fn hud_line(armor: i32, cfg: &Config) -> String {
    let colors = cfg
        .colors
        .iter()
        .map(|c| c.hex())
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{} empty={} emptydraw={} colors={}",
        plan_line_with(armor, &cfg.colors),
        empty_icon_count(armor, cfg),
        empty_draw_count(armor, cfg),
        colors
    )
}

/// A partial `/oab config` write: only the keys the line names are changed, so
/// a `colorValues` write leaves the two flags alone and vice versa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigWrite {
    pub show_empty: Option<bool>,
    pub always_show: Option<bool>,
    pub colors: Option<Vec<Rgb>>,
}

impl ConfigWrite {
    /// Whether the line named at least one key (an empty write is no probe).
    pub fn is_empty(&self) -> bool {
        self.show_empty.is_none() && self.always_show.is_none() && self.colors.is_none()
    }
}

/// `/oab ...` probe parsing. The command hook receives the line without `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    Hud,
    Plan(i32),
    /// `/oab config showEmptyArmorIcons=true alwaysShowArmorBar=true …`: the
    /// harness writes the client config file through the port's own probe. Any
    /// subset of the keys may be named, `colorValues` included.
    Config(ConfigWrite),
    Unknown,
}

/// Apply a partial probe write onto the config in force: only the keys the
/// line named change, so a `colorValues` write keeps the flags the file already
/// carries and a flag write keeps its colours.
pub fn apply_config_write(cfg: &Config, write: &ConfigWrite) -> Config {
    let mut next = cfg.clone();
    if let Some(show_empty) = write.show_empty {
        next.show_empty = show_empty;
    }
    if let Some(always_show) = write.always_show {
        next.always_show = always_show;
    }
    if let Some(colors) = &write.colors
        && !colors.is_empty()
    {
        next.colors = colors.clone();
    }
    next
}

pub fn parse_probe(line: &str) -> Probe {
    if line == "oab hud" {
        return Probe::Hud;
    }
    if let Some(value) = line.strip_prefix("oab plan ")
        && let Ok(armor) = value.trim().parse::<i32>()
    {
        return Probe::Plan(armor);
    }
    if let Some(rest) = line.strip_prefix("oab config ") {
        let mut write = ConfigWrite::default();
        let mut refused = false;
        for token in rest.split_whitespace() {
            if let Some(v) = token.strip_prefix("showEmptyArmorIcons=") {
                match parse_bool(v) {
                    Some(flag) => write.show_empty = Some(flag),
                    None => refused = true,
                }
            } else if let Some(v) = token.strip_prefix("alwaysShowArmorBar=") {
                match parse_bool(v) {
                    Some(flag) => write.always_show = Some(flag),
                    None => refused = true,
                }
            } else if let Some(v) = token.strip_prefix("colorValues=") {
                write.colors = Some(parse_color_list(v));
            }
        }
        // A malformed key refuses the whole line rather than applying the half
        // that parsed: a probe that silently ignores a typo would report a
        // config the file does not carry.
        return if refused || write.is_empty() {
            Probe::Unknown
        } else {
            Probe::Config(write)
        };
    }
    Probe::Unknown
}

/// The body of `colorValues=`: a bare or bracketed, comma-separated list in the
/// config's own shape. An invalid `#RRGGBB` keeps white, exactly as
/// `parse_config` and the jar's strict `setColorFromHex` do.
fn parse_color_list(value: &str) -> Vec<Rgb> {
    let list = value.trim().trim_start_matches('[').trim_end_matches(']');
    list.split(',')
        .map(|part| Rgb::parse(part.trim().trim_matches(['"', '\''])).unwrap_or_default())
        .collect()
}

/// One plain draw call, mapped to `mod_api::GuiDraw` in the glue. Keeping the
/// plan here (rather than in `lib.rs`) is what makes the rows unit-testable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Draw {
    Sprite {
        sprite: String,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        region: Option<[i32; 4]>,
        color: u32,
    },
}

/// The plain snapshot of `HealthInputs` the pure layout needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudInputs {
    pub tick: i32,
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub armor: i32,
    pub food: i32,
    pub saturation: f32,
    pub hardcore: bool,
    pub hunger: bool,
    pub under_water: bool,
    pub air: i32,
    pub max_air: i32,
    pub vehicle_hearts: i32,
}

const WHITE: u32 = 0xFFFF_FFFF;

fn sprite(sprite: &str, x: i32, y: i32, region: Option<[i32; 4]>, color: u32) -> Draw {
    Draw::Sprite {
        sprite: sprite.to_owned(),
        x,
        y,
        w: 9,
        h: 9,
        region,
        color,
    }
}

fn ceil_div(n: i32, d: i32) -> i32 {
    let d = d.max(1);
    (n + d - 1) / d
}

fn heart(half: bool, hardcore: bool) -> String {
    let kind = if half { "half" } else { "full" };
    let hc = if hardcore { "_hardcore" } else { "" };
    format!("hud/heart/{kind}{hc}")
}

/// The complete replacement answer for `health_hud`: the mod's own armour row
/// plus the vanilla hearts, food and air rows it displaces. The latter follow
/// `horizon-client-render/src/hud_layout.rs::HealthHud::layout` at this pin; the
/// blink/regeneration jitter and the air-pop sound are deliberately omitted
/// (recorded in `notes.md` — they are not the mod's family).
pub fn health_draws(input: &HudInputs, wi: i32, hi: i32, cfg: Config) -> Vec<Draw> {
    let mut out = Vec::new();
    let (x_left, x_right, y_base) = (wi / 2 - 91, wi / 2 + 91, hi - 39);
    let current = input.health.ceil() as i32;
    let max_health = input.max_health.max(current as f32);
    let absorption = input.absorption.ceil() as i32;
    let rows = ceil_div((max_health + absorption as f32) as i32, 20);
    let row_height = (10 - (rows - 2)).max(3);

    // The ported family: the vanilla armour icons replaced with their tier
    // colours, at the same positions the jar uses (`guiWidth/2 - 91`, 8 px apart).
    if input.armor > 0 || cfg.always_show {
        let (_, icons) = armor_plan_with(input.armor.max(0), &cfg.colors);
        let y = y_base - (rows - 1) * row_height - 10;
        for (n, icon) in icons.iter().enumerate() {
            let x = x_left + n as i32 * 8;
            match icon.kind {
                IconKind::Full => {
                    out.push(sprite("hud/armor_full", x, y, None, icon.primary.argb()))
                }
                IconKind::Half => {
                    out.push(sprite("hud/armor_half", x, y, None, icon.primary.argb()));
                    // The jar's partial blit: the right four pixels of the full
                    // icon, in the previous tier's colour.
                    out.push(sprite(
                        "hud/armor_full",
                        x + 5,
                        y,
                        Some([9, 9, 5, 0]),
                        icon.secondary.argb(),
                    ));
                }
                IconKind::None => {
                    if cfg.show_empty && (cfg.always_show || input.armor > 0) {
                        out.push(sprite("hud/armor_empty", x, y, None, icon.primary.argb()));
                    }
                }
            }
        }
    }

    // Hearts, including absorption containers.
    let containers = ceil_div(max_health as i32, 2);
    let absorb_containers = ceil_div(absorption, 2);
    for c in (0..containers + absorb_containers).rev() {
        let x = x_left + (c % 10) * 8;
        let y = y_base - (c / 10) * row_height;
        let container = if input.hardcore {
            "hud/heart/container_hardcore"
        } else {
            "hud/heart/container"
        };
        out.push(sprite(container, x, y, None, WHITE));
        let halves = c * 2;
        let name = if c < containers {
            if halves + 1 < current {
                heart(false, input.hardcore)
            } else if halves + 1 == current {
                heart(true, input.hardcore)
            } else {
                continue;
            }
        } else {
            let ah = halves - containers * 2;
            if ah >= absorption {
                continue;
            }
            format!(
                "hud/heart/absorbing_{}",
                if ah + 1 == absorption { "half" } else { "full" }
            )
        };
        out.push(sprite(&name, x, y, None, WHITE));
    }

    // Food (the mount's hearts replace it when riding).
    if input.vehicle_hearts == 0 {
        let (empty, half, full) = if input.hunger {
            (
                "hud/food_empty_hunger",
                "hud/food_half_hunger",
                "hud/food_full_hunger",
            )
        } else {
            ("hud/food_empty", "hud/food_half", "hud/food_full")
        };
        for n in 0..10 {
            let x = x_right - n * 8 - 9;
            out.push(sprite(empty, x, y_base, None, WHITE));
            if n * 2 + 1 < input.food {
                out.push(sprite(full, x, y_base, None, WHITE));
            } else if n * 2 + 1 == input.food {
                out.push(sprite(half, x, y_base, None, WHITE));
            }
        }
    }

    // Air bubbles.
    let max_air = input.max_air.max(1);
    let air = input.air.clamp(0, max_air);
    if input.under_water || air < max_air {
        let vehicle_rows = ceil_div(input.vehicle_hearts, 10);
        let y = y_base - 20 - (vehicle_rows - 1) * 10;
        let full = ceil_div((air - 2) * 10, max_air).max(0);
        let empty = 10 - ceil_div(air * 10, max_air);
        for b in 1..=10 {
            let x = x_right - (b - 1) * 8 - 9;
            if b <= full {
                out.push(sprite("hud/air", x, y, None, WHITE));
            } else if b > 10 - empty {
                out.push(sprite("hud/air_empty", x, y, None, WHITE));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> HudInputs {
        HudInputs {
            tick: 100,
            health: 20.0,
            max_health: 20.0,
            absorption: 0.0,
            armor: 30,
            food: 20,
            saturation: 5.0,
            hardcore: false,
            hunger: false,
            under_water: false,
            air: 300,
            max_air: 300,
            vehicle_hearts: 0,
        }
    }

    #[test]
    fn hud_answer_replaces_armour_with_the_current_tier_colour() {
        let draws = health_draws(&sample(), 1280, 720, Config::default());
        let coloured = draws
            .iter()
            .filter(|d| {
                matches!(
                    d,
                    Draw::Sprite { sprite, color: 0xFFFF_5500, .. } if sprite == "hud/armor_full"
                )
            })
            .count();
        assert_eq!(coloured, 5, "armor=30 must draw five #FF5500 full icons");
    }

    #[test]
    fn hud_answer_keeps_the_rows_the_hook_replaces() {
        let draws = health_draws(&sample(), 1280, 720, Config::default());
        assert!(draws.iter().any(|d| matches!(d, Draw::Sprite { sprite, .. }
            if sprite == "hud/heart/container")));
        assert_eq!(
            draws
                .iter()
                .filter(|d| matches!(d, Draw::Sprite { sprite, .. }
            if sprite == "hud/food_full"))
                .count(),
            10
        );
    }

    #[test]
    fn no_armor_draws_no_icons_with_the_jar_defaults() {
        let mut i = sample();
        i.armor = 0;
        let draws = health_draws(&i, 1280, 720, Config::default());
        assert!(
            !draws.iter().any(|d| matches!(d, Draw::Sprite { sprite, .. }
            if sprite.starts_with("hud/armor")))
        );
    }

    fn chars(armor: i32) -> String {
        icon_chars(&armor_plan(armor).1)
    }

    #[test]
    fn empty_bar_has_ten_none_icons() {
        assert_eq!(chars(0), "NNNNNNNNNN");
    }

    #[test]
    fn one_point_is_a_half_icon() {
        assert_eq!(chars(1), "HNNNNNNNNN");
    }

    #[test]
    fn two_points_are_a_full_icon() {
        assert_eq!(chars(2), "FNNNNNNNNN");
        assert_eq!(chars(19), "FFFFFFFFFH");
    }

    #[test]
    fn exact_twenty_wraps_to_the_previous_scale() {
        // The jar's wrap-around: scale 1 / counter 0 becomes scale 0 / counter 20.
        let (scale, icons) = armor_plan(20);
        assert_eq!(scale, 0);
        assert_eq!(icon_chars(&icons), "FFFFFFFFFF");
        assert_eq!(icons[0].primary, Rgb::parse("#FFFFFF").unwrap());
    }

    #[test]
    fn twenty_one_starts_the_second_colour() {
        let (scale, icons) = armor_plan(21);
        assert_eq!(scale, 1);
        assert_eq!(icon_chars(&icons), "HNNNNNNNNN");
        assert_eq!(icons[0].primary, Rgb::parse("#FF5500").unwrap());
        assert_eq!(icons[0].secondary, Rgb::parse("#FFFFFF").unwrap());
    }

    #[test]
    fn thirty_shows_five_coloured_icons() {
        assert_eq!(
            plan_line(30),
            "oab armor=30 scale=1 icons=FFFFFNNNNN primary=#FF5500 secondary=#FFFFFF"
        );
    }

    #[test]
    fn forty_is_a_full_second_scale() {
        assert_eq!(
            plan_line(40),
            "oab armor=40 scale=1 icons=FFFFFFFFFF primary=#FF5500 secondary=#FFFFFF"
        );
    }

    #[test]
    fn sixth_colour_is_forced_beyond_the_palette() {
        // The jar keeps `scale` unclamped (9) and clamps only the palette index,
        // so the tenth tier still draws the sixth colour.
        assert_eq!(
            plan_line(200),
            "oab armor=200 scale=9 icons=FFFFFFFFFF primary=#7F00FF secondary=#7F00FF"
        );
    }

    #[test]
    fn parse_hex_is_strict_and_defaults_to_white() {
        assert_eq!(
            Rgb::parse("#27FFE3"),
            Some(Rgb {
                r: 0x27,
                g: 0xFF,
                b: 0xE3
            })
        );
        assert_eq!(
            Rgb::parse("#27ffe3"),
            Some(Rgb {
                r: 0x27,
                g: 0xFF,
                b: 0xE3
            })
        );
        assert_eq!(Rgb::parse("#FF550"), None);
        assert_eq!(Rgb::parse("FF5500"), None);
        assert_eq!(Rgb::default().argb(), 0xFFFF_FFFF);
    }

    #[test]
    fn probe_parses_both_modes_and_refuses_other_lines() {
        assert_eq!(parse_probe("oab hud"), Probe::Hud);
        assert_eq!(parse_probe("oab plan 21"), Probe::Plan(21));
        assert_eq!(parse_probe("oab plan -1"), Probe::Plan(-1));
        assert_eq!(parse_probe("oab nope"), Probe::Unknown);
        assert_eq!(parse_probe("bat fuel minecraft:coal"), Probe::Unknown);
    }

    #[test]
    fn config_reads_both_flags_and_keeps_defaults_for_missing_keys() {
        let cfg = parse_config(
            "# the jar's Client config\nalwaysShowArmorBar = true\nshowEmptyArmorIcons = true\n",
        );
        assert!(cfg.always_show, "alwaysShowArmorBar must read true");
        assert!(cfg.show_empty, "showEmptyArmorIcons must read true");
        assert_eq!(
            cfg.colors,
            default_colors(),
            "missing colorValues keep the defaults"
        );
    }

    #[test]
    fn config_reads_six_colours_and_a_bad_slot_stays_white() {
        let cfg = parse_config(
            "colorValues = [\"#112233\", \"#445566\", \"#778899\", \"#AABBCC\", \"bogus\", \"#7F00FF\"]\n",
        );
        assert_eq!(cfg.colors[0], Rgb::parse("#112233").unwrap());
        assert_eq!(cfg.colors[3], Rgb::parse("#AABBCC").unwrap());
        assert_eq!(cfg.colors[4], Rgb::default(), "an invalid hex stays white");
        assert_eq!(cfg.colors[5], Rgb::parse("#7F00FF").unwrap());
    }

    #[test]
    fn empty_icons_are_counted_only_when_the_bar_is_shown() {
        let cfg = Config {
            show_empty: true,
            always_show: true,
            ..Config::default()
        };
        assert_eq!(
            empty_icon_count(30, &cfg),
            5,
            "five NONE slots at armour 30"
        );
        assert_eq!(
            empty_draw_count(30, &cfg),
            5,
            "one armor_empty sprite per NONE slot"
        );
        let no_always = Config {
            show_empty: true,
            ..Config::default()
        };
        assert_eq!(
            empty_icon_count(0, &no_always),
            0,
            "no bar at zero without always_show"
        );
    }

    #[test]
    fn probe_parses_the_client_config_write() {
        assert_eq!(
            parse_probe("oab config showEmptyArmorIcons=true alwaysShowArmorBar=true"),
            Probe::Config(ConfigWrite {
                show_empty: Some(true),
                always_show: Some(true),
                colors: None,
            })
        );
        assert_eq!(
            parse_probe("oab config showEmptyArmorIcons=maybe alwaysShowArmorBar=true"),
            Probe::Unknown,
            "a non-boolean flag is refused"
        );
    }

    #[test]
    fn probe_parses_a_color_values_write() {
        let Probe::Config(write) =
            parse_probe("oab config colorValues=#FFFFFF,#00FF00,#FFC747,#27FFE3,#00FF00,#7F00FF")
        else {
            panic!("a colorValues line must parse as a config write");
        };
        assert_eq!(write.show_empty, None, "a colour write names no flag");
        assert_eq!(write.always_show, None, "a colour write names no flag");
        let colors = write.colors.expect("the six colours must parse");
        assert_eq!(colors.len(), 6);
        assert_eq!(colors[1], Rgb::parse("#00FF00").unwrap());
        assert_eq!(colors[5], Rgb::parse("#7F00FF").unwrap());
        assert_eq!(
            parse_probe("oab config"),
            Probe::Unknown,
            "an empty write is no probe"
        );
        assert_eq!(parse_probe("oab config bogus=1"), Probe::Unknown);
    }

    #[test]
    fn color_write_retints_the_second_tier_and_keeps_the_flags() {
        let cfg = Config {
            show_empty: true,
            always_show: true,
            ..Config::default()
        };
        let write = ConfigWrite {
            colors: Some(vec![
                Rgb::parse("#FFFFFF").unwrap(),
                Rgb::parse("#00FF00").unwrap(),
                Rgb::parse("#FFC747").unwrap(),
                Rgb::parse("#27FFE3").unwrap(),
                Rgb::parse("#00FF00").unwrap(),
                Rgb::parse("#7F00FF").unwrap(),
            ]),
            ..ConfigWrite::default()
        };
        let next = apply_config_write(&cfg, &write);
        assert!(
            next.show_empty && next.always_show,
            "a colour write must not clear the two flags it did not name"
        );
        assert_eq!(
            hud_line(30, &next),
            "oab armor=30 scale=1 icons=FFFFFNNNNN primary=#00FF00 secondary=#FFFFFF \
             empty=5 emptydraw=5 colors=#FFFFFF,#00FF00,#FFC747,#27FFE3,#00FF00,#7F00FF",
            "the second tier must draw the configured second colour"
        );
    }

    #[test]
    fn flag_write_keeps_the_configured_palette() {
        let cfg = Config {
            always_show: false,
            show_empty: false,
            colors: vec![
                Rgb::parse("#101010").unwrap(),
                Rgb::parse("#202020").unwrap(),
            ],
        };
        let next = apply_config_write(
            &cfg,
            &ConfigWrite {
                show_empty: Some(true),
                always_show: Some(true),
                colors: None,
            },
        );
        assert_eq!(
            next.colors, cfg.colors,
            "a flag write must keep the colours the file already carries"
        );
        assert!(next.show_empty && next.always_show);
    }

    #[test]
    fn color_write_is_written_back_as_readable_toml() {
        let cfg = apply_config_write(
            &Config::default(),
            &ConfigWrite {
                colors: Some(vec![Rgb::parse("#010203").unwrap()]),
                ..ConfigWrite::default()
            },
        );
        let text = format_config(&cfg);
        assert!(text.contains("colorValues = [\"#010203\"]"), "got: {text}");
        assert_eq!(parse_config(&text), cfg, "the written text must round-trip");
    }

    #[test]
    fn external_reload_text_parses_to_the_flags_on_default_palette() {
        // The exact text the e2e harness writes behind the port's back (the
        // external client-toml reload leg): flags on, the jar's default
        // palette quoted inside the bracketed list.
        let external = "# Overloaded Armor Bar client config (read by the Horizon port)\n\
                        alwaysShowArmorBar = true\n\
                        showEmptyArmorIcons = true\n\
                        colorValues = [\"#FFFFFF\", \"#FF5500\", \"#FFC747\", \"#27FFE3\", \"#00FF00\", \"#7F00FF\"]\n";
        let cfg = parse_config(external);
        assert!(
            cfg.always_show && cfg.show_empty,
            "both flags must read true"
        );
        assert_eq!(
            cfg.colors,
            default_colors(),
            "the default palette must survive"
        );
        assert_eq!(
            empty_icon_count(30, &cfg),
            5,
            "five NONE slots at armour 30"
        );
        assert_eq!(
            empty_draw_count(30, &cfg),
            5,
            "five armor_empty sprites at armour 30"
        );
        // The same-text control: the flags-off default the game writes at
        // startup keeps emptydraw at 0.
        let default = format_config(&Config::default());
        let off = parse_config(&default);
        assert!(!off.show_empty && !off.always_show);
        assert_eq!(
            empty_draw_count(30, &off),
            0,
            "flags off draws no empty sprite"
        );
    }
}
