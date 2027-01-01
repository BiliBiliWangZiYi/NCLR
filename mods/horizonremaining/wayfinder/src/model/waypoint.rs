//! Waypoints, sets and the JSON shape stored under `waypoints/`.

use serde::{Deserialize, Serialize};

/// Coordinate bounds matching Minecraft's world border (blocks).
pub const MIN_COORD: i32 = -30_000_000;
pub const MAX_COORD: i32 = 30_000_000;

pub(crate) fn clamp_coord(v: i32) -> i32 {
    v.clamp(MIN_COORD, MAX_COORD)
}

/// The default waypoint colour (red); a new waypoint usually picks a random one from the palette.
pub const DEFAULT_COLOR: u32 = 0xFF_0000;
pub const COLOR_VALUES: [u32; 16] = [
    0x00_0000, 0x00_00AA, 0x00_AA00, 0x00_AAAA, 0xAA_0000, 0xAA_00AA, 0xFF_AA00, 0xAA_AAAA,
    0x55_5555, 0x55_55FF, 0x55_FF55, 0x55_FFFF, 0xFF_0000, 0xFF_55FF, 0xFF_FF55, 0xFF_FFFF,
];

/// A palette colour chosen from `seed` (for new waypoints).
pub fn random_color(seed: u64) -> u32 {
    COLOR_VALUES[(seed % COLOR_VALUES.len() as u64) as usize]
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaypointKind {
    #[default]
    Normal,
    Death,
    #[serde(alias = "old_deathpoint")]
    OldDeath,
    Temporary,
}

impl WaypointKind {
    /// Rendered with the death/skull marker.
    pub fn is_death(self) -> bool {
        matches!(self, Self::Death | Self::OldDeath)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaypointVisibility {
    #[default]
    Local,
    Global,
}

fn default_color() -> u32 {
    DEFAULT_COLOR
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Waypoint {
    pub name: String,
    pub initials: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    #[serde(default = "default_color")]
    pub color: u32,
    pub disabled: bool,
    pub kind: WaypointKind,
    pub y_included: bool,
    pub rotate_on_tp: bool,
    pub yaw: i32,
    pub visibility: WaypointVisibility,
    pub destination: bool,
    pub created_at: u64,
}

impl Default for Waypoint {
    fn default() -> Self {
        Self {
            name: String::new(),
            initials: String::new(),
            x: 0,
            y: 0,
            z: 0,
            color: DEFAULT_COLOR,
            disabled: false,
            kind: WaypointKind::Normal,
            y_included: true,
            rotate_on_tp: false,
            yaw: 0,
            visibility: WaypointVisibility::Local,
            destination: false,
            created_at: 0,
        }
    }
}

impl Waypoint {
    pub fn new(name: &str, x: i32, y: i32, z: i32, color: u32) -> Self {
        let mut wp = Self {
            name: name.to_owned(),
            x: clamp_coord(x),
            y: clamp_coord(y),
            z: clamp_coord(z),
            color,
            ..Self::default()
        };
        wp.initials = default_initials(name);
        wp
    }

    /// A deathpoint: global by default and skull-marked.
    pub fn death(x: i32, y: i32, z: i32, created_at: u64) -> Self {
        Self {
            name: "Death".to_owned(),
            initials: "D".to_owned(),
            x: clamp_coord(x),
            y: clamp_coord(y),
            z: clamp_coord(z),
            color: 0x00_0000,
            disabled: false,
            kind: WaypointKind::Death,
            y_included: true,
            rotate_on_tp: false,
            yaw: 0,
            visibility: WaypointVisibility::Global,
            destination: true,
            created_at,
        }
    }

    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.initials
        } else {
            &self.name
        }
    }
}

/// The automatic initials of `name`: its first alphanumeric character, uppercased.
pub fn default_initials(name: &str) -> String {
    let first = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect::<String>());
    first.unwrap_or_else(|| "W".to_owned())
}

/// Prefix for Wayfinder's chat waypoint sharing format.
pub const SHARE_PREFIX: &str = "wayfinder-wp:";

fn escape_share_field(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '§' => {
                let _ = chars.next();
            }
            c if c.is_control() => {}
            '%' => out.push_str("%25"),
            ':' => out.push_str("%3A"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_share_field(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let code = &bytes[i + 1..i + 3];
            if code.eq_ignore_ascii_case(b"3A") {
                out.push(':');
                i += 3;
                continue;
            }
            if code == b"25" {
                out.push('%');
                i += 3;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn valid_share_dimension(dim: &str) -> Option<String> {
    let token = dim.split_whitespace().next()?;
    let cleaned: String = token.chars().filter(|c| !c.is_control()).collect();
    if cleaned.is_empty() || cleaned.len() > 128 {
        return None;
    }
    let normalized = if cleaned.contains(':') {
        cleaned
    } else {
        format!("minecraft:{cleaned}")
    };
    if normalized.len() > 128 {
        return None;
    }
    let (ns, path) = normalized.split_once(':')?;
    if ns.is_empty() || path.is_empty() || path.contains(':') {
        return None;
    }
    let valid_ns = ns
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-'));
    let valid_path = path.bytes().all(|b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-' | b'/')
    });
    (valid_ns && valid_path).then_some(normalized)
}

fn truncate_escaped_chars(escaped: &str, max_chars: usize) -> &str {
    let mut count = 0usize;
    let mut last_safe = 0usize;
    let mut iter = escaped.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        let next_end = idx + ch.len_utf8();
        if count >= max_chars {
            break;
        }
        if ch == '%' {
            let bytes = escaped.as_bytes();
            if idx + 2 < bytes.len()
                && (bytes[idx + 1..idx + 3].eq_ignore_ascii_case(b"3A")
                    || &bytes[idx + 1..idx + 3] == b"25")
            {
                if count + 3 > max_chars {
                    break;
                }
                let _ = iter.next();
                let _ = iter.next();
                count += 3;
                last_safe = idx + 3;
                continue;
            }
        }
        count += 1;
        last_safe = next_end;
    }
    &escaped[..last_safe]
}

/// Encode a waypoint using Wayfinder's chat share format:
/// `wayfinder-wp:<name>:<initials>:<x>:<y>:<z>:<color_index>:<rotate_on_tp>:<yaw>:<dimension>`.
pub fn share_text(wp: &Waypoint, dimension: &str) -> String {
    let color_index = COLOR_VALUES
        .iter()
        .position(|color| *color == (wp.color & 0x00FF_FFFF))
        .unwrap_or(12);
    let y = if wp.y_included {
        wp.y.to_string()
    } else {
        "~".to_owned()
    };
    let esc_initials = escape_share_field(&wp.initials);
    let esc_dim = escape_share_field(dimension);
    let suffix = format!(
        ":{esc_initials}:{}:{y}:{}:{}:{}:{}:{esc_dim}",
        wp.x, wp.z, color_index, wp.rotate_on_tp, wp.yaw
    );
    let esc_name = escape_share_field(&wp.name);
    let full = format!("{SHARE_PREFIX}{esc_name}{suffix}");
    if full.chars().count() <= 255 {
        return full;
    }
    let avail = 255usize.saturating_sub(SHARE_PREFIX.chars().count() + suffix.chars().count());
    let trimmed_name = truncate_escaped_chars(&esc_name, avail);
    format!("{SHARE_PREFIX}{trimmed_name}{suffix}")
}

/// Parse a Wayfinder shared waypoint from a plain chat line (formatting codes already stripped).
/// Returns `(waypoint, optional_dimension_id)`.
pub fn parse_share_text(line: &str) -> Option<(Waypoint, Option<String>)> {
    let start = line.find(SHARE_PREFIX)?;
    let fields = &line[start + SHARE_PREFIX.len()..];
    let args: Vec<&str> = fields.split(':').collect();
    if args.len() < 8 {
        return None;
    }
    let sanitize = |s: &str, max_chars: usize| -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .take(max_chars)
            .collect()
    };
    let name_raw = sanitize(&unescape_share_field(args[0]), 64);
    let name = name_raw.trim().to_owned();
    let initials = sanitize(&unescape_share_field(args[1]), 3)
        .trim()
        .to_owned();
    let x = args[2].parse::<i32>().ok().map(clamp_coord)?;
    let (y, y_included) = if args[3] == "~" {
        (0, false)
    } else {
        (args[3].parse::<i32>().ok().map(clamp_coord)?, true)
    };
    let z = args[4].parse::<i32>().ok().map(clamp_coord)?;
    let color_index = args[5].parse::<usize>().unwrap_or(12);
    let rotate_on_tp = args.get(6).is_some_and(|s| s.eq_ignore_ascii_case("true"));
    let yaw = args.get(7).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
    let target_dim = args.get(8).and_then(|raw| {
        let first_tok = raw.split_whitespace().next()?;
        let dim_norm = unescape_share_field(first_tok);
        valid_share_dimension(&dim_norm)
    });
    let color = COLOR_VALUES[color_index % COLOR_VALUES.len()];
    let mut wp = Waypoint::new(&name, x, y, z, color);
    if !initials.is_empty() {
        wp.initials = initials;
    }
    wp.y_included = y_included;
    wp.rotate_on_tp = rotate_on_tp;
    wp.yaw = yaw;
    Some((wp, target_dim))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaypointSet {
    pub name: String,
    pub waypoints: Vec<Waypoint>,
}

impl Default for WaypointSet {
    fn default() -> Self {
        Self {
            name: "Default".to_owned(),
            waypoints: Vec::new(),
        }
    }
}

impl WaypointSet {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            waypoints: Vec::new(),
        }
    }
}

/// Persisted waypoint sets for a single `(source, map, dimension)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaypointFile {
    #[serde(default = "default_true")]
    pub auto: bool,
    pub current_set: String,
    pub sets: Vec<WaypointSet>,
}

impl Default for WaypointFile {
    fn default() -> Self {
        Self {
            auto: true,
            current_set: "Default".to_owned(),
            sets: vec![WaypointSet::default()],
        }
    }
}

impl WaypointFile {
    /// The index of the current set, falling back to the first one (created when missing).
    pub fn current_set_index(&mut self) -> usize {
        if self.sets.is_empty() {
            self.sets.push(WaypointSet::default());
        }
        if let Some(i) = self.sets.iter().position(|s| s.name == self.current_set) {
            return i;
        }
        self.current_set = self.sets[0].name.clone();
        0
    }

    pub fn current_set(&mut self) -> &mut WaypointSet {
        let i = self.current_set_index();
        &mut self.sets[i]
    }

    pub fn get_set(&self, name: &str) -> Option<&WaypointSet> {
        self.sets.iter().find(|s| s.name == name)
    }

    pub fn get_set_mut(&mut self, name: &str) -> Option<&mut WaypointSet> {
        self.sets.iter_mut().find(|s| s.name == name)
    }

    /// All waypoints of the current set (read-only view across sets when `all_sets`).
    #[cfg(test)]
    pub fn visible_waypoints(&self, all_sets: bool, show_disabled: bool) -> Vec<&Waypoint> {
        let mut out = Vec::new();
        if all_sets {
            for set in &self.sets {
                for wp in &set.waypoints {
                    if show_disabled || !wp.disabled {
                        out.push(wp);
                    }
                }
            }
        } else if let Some(set) = self.get_set(&self.current_set) {
            for wp in &set.waypoints {
                if show_disabled || !wp.disabled {
                    out.push(wp);
                }
            }
        }
        out
    }

    /// Serialize to pretty JSON bytes.
    #[cfg(test)]
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_else(|_| b"{}".to_vec())
    }

    #[cfg(test)]
    pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waypoint_coordinates_are_clamped_to_world_border() {
        let wp = Waypoint::new("Far", 40_000_000, 50_000_000, -40_000_000, DEFAULT_COLOR);
        assert_eq!(wp.x, MAX_COORD);
        assert_eq!(wp.y, MAX_COORD);
        assert_eq!(wp.z, MIN_COORD);
        let death = Waypoint::death(i32::MIN, i32::MAX, 123, 0);
        assert_eq!(death.x, MIN_COORD);
        assert_eq!(death.y, MAX_COORD);
        assert_eq!(death.z, 123);
    }

    #[test]
    fn initials_follow_name() {
        assert_eq!(default_initials("Base"), "B");
        assert_eq!(default_initials("my cool base"), "M");
        assert_eq!(default_initials("  "), "W");
    }

    #[test]
    fn defaults_fill_in_missing_json_fields() {
        let wp: Waypoint = serde_json::from_str(r#"{"name":"Home","x":1,"z":2}"#).unwrap();
        assert_eq!(wp.y, 0);
        assert!(wp.y_included);
        assert_eq!(wp.color, DEFAULT_COLOR);
        assert_eq!(wp.kind, WaypointKind::Normal);
    }

    #[test]
    fn death_kinds_use_skull_marker() {
        assert!(WaypointKind::Death.is_death());
        assert!(WaypointKind::OldDeath.is_death());
        assert!(!WaypointKind::Normal.is_death());
    }

    #[test]
    fn file_round_trip_and_sets() {
        let mut file = WaypointFile::default();
        file.current_set().name = "Default".to_owned();
        file.current_set()
            .waypoints
            .push(Waypoint::new("Home", 10, 64, 20, COLOR_VALUES[1]));
        file.sets.push(WaypointSet {
            name: "Mining".to_owned(),
            waypoints: vec![Waypoint::death(5, 30, -9, 42)],
        });
        file.current_set = "Mining".to_owned();
        let json = file.to_json();
        let back = WaypointFile::from_json(&json).unwrap();
        assert_eq!(back.sets.len(), 2);
        let mut back = back;
        assert_eq!(back.current_set().name, "Mining");
        assert_eq!(back.current_set().waypoints[0].kind, WaypointKind::Death);
        assert_eq!(back.visible_waypoints(false, false).len(), 1);
        assert_eq!(back.visible_waypoints(true, false).len(), 2);
    }

    #[test]
    fn missing_current_set_falls_back() {
        let mut file = WaypointFile {
            current_set: "Gone".to_owned(),
            sets: vec![WaypointSet::new("First")],
            auto: true,
        };
        assert_eq!(file.current_set().name, "First");
        assert_eq!(file.current_set, "First");
    }

    #[test]
    fn shared_waypoint_text_round_trips_with_escaping() {
        let mut wp = Waypoint::new("A:B%3A*", 4, 70, -9, COLOR_VALUES[12]);
        wp.initials = "H:§".to_owned();
        wp.rotate_on_tp = true;
        wp.yaw = 45;
        let encoded = share_text(&wp, "minecraft:overworld");
        assert_eq!(
            encoded,
            "wayfinder-wp:A%3AB%253A*:H%3A:4:70:-9:12:true:45:minecraft%3Aoverworld"
        );
        let (parsed, dim) = parse_share_text(&format!("<Steve> {encoded}")).unwrap();
        assert_eq!(parsed.name, "A:B%3A*");
        assert_eq!(parsed.initials, "H:");
        assert_eq!([parsed.x, parsed.y, parsed.z], [4, 70, -9]);
        assert!(parsed.y_included);
        assert_eq!(parsed.color, COLOR_VALUES[12]);
        assert!(parsed.rotate_on_tp);
        assert_eq!(parsed.yaw, 45);
        assert_eq!(dim.as_deref(), Some("minecraft:overworld"));
    }

    #[test]
    fn parse_share_text_handles_omitted_y_and_custom_dimension() {
        let line = "wayfinder-wp:Cave:CV:-120:~:44:3:false:0:mod%3Aabyss";
        let (wp, dim) = parse_share_text(line).unwrap();
        assert!(!wp.y_included);
        assert_eq!([wp.x, wp.y, wp.z], [-120, 0, 44]);
        assert_eq!(wp.color, COLOR_VALUES[3]);
        assert_eq!(dim.as_deref(), Some("mod:abyss"));
    }

    #[test]
    fn share_text_handles_malformed_utf8_percent_and_sanitizes_fields() {
        // Reproduces the previously crashing chat payload (`%€` split a UTF-8 char).
        let (wp, dim) = parse_share_text("wayfinder-wp:%€:A:0:0:0:0:false:0").unwrap();
        assert_eq!(wp.name, "%€");
        assert_eq!(wp.initials, "A");
        assert_eq!(dim, None);

        // `§` formatting codes and following code char are stripped.
        assert_eq!(escape_share_field("§aHello§lWorld"), "HelloWorld");

        // Long names are truncated to <= 255 chars in share_text without splitting UTF-8.
        let mut long_wp = Waypoint::new(&"ą".repeat(400), 1, 2, 3, COLOR_VALUES[0]);
        long_wp.initials = "  XY  ".to_owned();
        let encoded = share_text(&long_wp, "minecraft:overworld");
        let name_field = encoded
            .strip_prefix(SHARE_PREFIX)
            .unwrap()
            .split(':')
            .next()
            .unwrap();
        assert!(name_field.chars().count() <= 255);
        assert!(parse_share_text(&encoded).is_some());

        // Whitespace-only initials are trimmed so default initials apply.
        let (trimmed, _) = parse_share_text("wayfinder-wp:Base:   :1:2:3:0:false:0").unwrap();
        assert_eq!(trimmed.initials, "B");

        // Target dimension rejects multiple colons and takes only the first whitespace token.
        let (_, dim_trailing) =
            parse_share_text("wayfinder-wp:Base:B:1:2:3:0:false:0:minecraft%3Athe_nether extra")
                .unwrap();
        assert_eq!(dim_trailing.as_deref(), Some("minecraft:the_nether"));
        let (_, dim_bad) =
            parse_share_text("wayfinder-wp:Base:B:1:2:3:0:false:0:mod%3Aa%3Ab").unwrap();
        assert_eq!(dim_bad, None);
    }
}
