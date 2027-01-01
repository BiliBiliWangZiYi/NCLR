use crate::{clicker, zoom};

pub struct FeatureInfo {
    pub name: &'static str,
    pub column: usize,
    pub default_key: &'static str,
    pub enabled_by_default: bool,
    pub help: &'static str,
}

macro_rules! catalog {
    ($( $id:ident, $name:literal, $column:expr, $key:literal, $default:expr, $help:literal; )*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Feature { $($id,)* }

        pub const ALL: &[Feature] = &[$(Feature::$id,)*];

        impl Feature {
            pub fn info(self) -> FeatureInfo {
                match self {
                    $(Self::$id => FeatureInfo {
                        name: $name,
                        column: $column,
                        default_key: $key,
                        enabled_by_default: $default,
                        help: $help,
                    },)*
                }
            }

            pub fn id(self) -> &'static str {
                match self {
                    Self::Freecam => "freecam",
                    Self::Fullbright => "fullbright",
                    Self::Shulkers => "inspect",
                    _ => match self { $(Self::$id => stringify!($id),)* }
                }
            }
        }
    }
}

catalog! {
    AutoClick, "Auto Clicker", 0, "", false, "It clicks what did you expect?";
    Refill, "Auto Refill", 0, "", false, "Refills the stack you just ran out of";
    Find, "Item Search", 0, "", true, "Ctrl + F to search your inventory or a chest";
    Food, "Food HUD", 0, "", true, "Shows saturation and how much food you'll get";
    Freecam, "Freecam", 1, "g", false, "Liberates your camera";
    Fullbright, "Fullbright", 1, "b", false, "Lets you see in the dark";
    MiniMap, "Minimap", 1, "", true, "Still maps stuff when you hide it";
    WorldMap, "World Map", 1, "m", true, "Press M to see where you've been";
    Zoom, "Zoom", 1, "c", true, "Hold C and scroll to zoom";
    Shulkers, "Shulker Boxes", 1, "left.control", true, "Hold Left Ctrl over a shulker to see what's in it";
    Light, "Light Overlay", 1, "", false, "Marks spots with zero block light";
    Chunks, "Chunk Borders", 1, "", false, "Shows the chunk you're in";
    Tilt, "No Hurt Tilt", 1, "", false, "Stops the camera tilt when you get hit";
    Smooth, "Smooth Flight", 1, "", false, "Smooths out freecam movement";
    Marker, "Player Marker", 1, "", true, "Shows where you left your player in freecam";
    Photo, "Photo Mode", 1, "", false, "Pick what to hide for screenshots";
    Points, "Waypoints", 2, "n", true, "Press N to save a spot and check Points for coords";
    Death, "Death Marker", 2, "", true, "Shows where you last died in this dimension";
    Chat, "Better Chat", 2, "", false, "Adds timestamps and lets you copy messages";
    Copy, "Copy Screenshot", 2, "", false, "F2 saves the screenshot and copies it too";
    Blur, "Menu Blur", 2, "", true, "Blurs the game behind this menu";
    AntiPause, "AntiPause", 2, "", false, "Keeps the game running when you tab out";
}
pub use Feature::*;
pub const ID: &str = "baconutil";
pub const MENU: &str = "menu";
pub const LAYERS: [&str; 4] = ["Hide HUD", "Hide hand", "Hide particles", "Hide names"];
pub const COLORS: [u32; 5] = [0xffff6033, 0xff62e7ff, 0xffffdb53, 0xff93fa84, 0xffcda4ff];

#[derive(Clone)]
pub struct Prefs {
    pub flags: [bool; ALL.len()],
    pub clicks: clicker::Settings,
    pub layers: [bool; 4],
    pub map_position: [f32; 2],
    pub zoom: f32,
    pub map_zoom: i32,
    pub rotate_map: bool,
    pub cave_zoom: bool,
    pub fov: f32,
    pub color: usize,
    pub radius: i32,
}

impl Default for Prefs {
    fn default() -> Self {
        let mut prefs = Self {
            flags: [false; ALL.len()],
            clicks: Default::default(),
            layers: [true; 4],
            map_position: [0.015, 0.02],
            zoom: zoom::DEFAULT,
            map_zoom: 0,
            rotate_map: true,
            cave_zoom: true,
            fov: 0.,
            color: 2,
            radius: 5,
        };
        for &feature in ALL {
            prefs.flags[feature as usize] = feature.info().enabled_by_default;
        }
        prefs
    }
}

impl Prefs {
    pub fn on(&self, feature: Feature) -> bool {
        self.flags[feature as usize]
    }
}

#[derive(Clone)]
pub struct Point {
    pub world: String,
    pub dim: String,
    pub xyz: [f64; 3],
    pub label: String,
}

impl Feature {
    pub fn key_mapping(self) -> String {
        let key = self.info().default_key;
        let key = if key.is_empty() { "unknown" } else { key };
        format!("key.keyboard.{key}")
    }

    fn persistent(self) -> bool {
        !matches!(self, Freecam | Fullbright | Photo | AutoClick)
    }
}

impl Point {
    fn parse(line: &str) -> Option<Self> {
        let [_, world, dim, x, y, z, label]: [&str; 7] =
            line.split('\t').collect::<Vec<_>>().try_into().ok()?;
        let xyz: [f64; 3] = [x.parse().ok()?, y.parse().ok()?, z.parse().ok()?];
        if world.is_empty() || dim.is_empty() || !xyz.iter().all(|n| n.is_finite()) {
            return None;
        }
        Some(Self {
            world: world.into(),
            dim: dim.into(),
            xyz,
            label: label.into(),
        })
    }

    pub fn coords(&self, convert: bool) -> Option<String> {
        let scale = match (convert, self.dim.as_str()) {
            (false, _) => 1.,
            (true, "minecraft:overworld") => 0.125,
            (true, "minecraft:the_nether") => 8.,
            _ => return None,
        };
        let [x, y, z] = self.xyz;
        Some(format!(
            "{} {} {}",
            (x * scale).floor() as i64,
            y.floor() as i64,
            (z * scale).floor() as i64
        ))
    }

    pub fn next_label(points: &[Point]) -> String {
        let max = points
            .iter()
            .filter_map(|point| point.label.strip_prefix("Point ")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("Point {}", u128::from(max) + 1)
    }
}

pub fn encode(prefs: &Prefs, points: &[Point]) -> String {
    let mut text = String::new();

    for &feature in ALL {
        if feature.persistent() {
            text += &format!("{} {}\n", feature.id(), prefs.on(feature));
        }
    }
    text += &format!(
        "clicker {} {}\n",
        prefs.clicks.button.label(),
        prefs.clicks.delay_ms
    );
    text += &format!(
        "view {} {} {} {}\n",
        prefs.zoom, prefs.fov, prefs.color, prefs.radius
    );
    text += &format!(
        "minimap {} {} {}\n",
        prefs.map_zoom, prefs.rotate_map, prefs.cave_zoom
    );

    // Old configs use 5 for the minimap
    let [x, y] = prefs.map_position;
    text += &format!("pos 5 {x} {y}\n");
    text += "display ";
    for hidden in &prefs.layers {
        text += if *hidden { "1" } else { "0" };
    }
    text += "\n";
    for point in points {
        let [x, y, z] = point.xyz;
        text += &format!(
            "point\t{}\t{}\t{x}\t{y}\t{z}\t{}\n",
            point.world, point.dim, point.label
        );
    }

    text
}

fn next_value<T: std::str::FromStr>(fields: &mut std::str::SplitWhitespace<'_>) -> Option<T> {
    fields.next()?.parse().ok()
}

pub fn decode(text: &str, prefs: &mut Prefs, points: &mut Vec<Point>) -> Option<()> {
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let Some(key) = fields.next() else { continue };

        match key {
            "clicker" => {
                if let Some(settings) = clicker::Settings::parse(fields) {
                    prefs.clicks = settings;
                }
            }
            "minimap" => read_minimap(prefs, &mut fields),
            "values" | "presets" | "view" => read_view(prefs, &mut fields, key),
            "pos" => read_position(prefs, &mut fields),
            "point" => {
                points.push(Point::parse(line)?);
            }
            "display" => {
                if let Some(bits) = fields.next() {
                    read_display(prefs, bits);
                }
            }
            _ if matches!(key.len(), 10 | 16) && key.bytes().all(|v| matches!(v, b'0' | b'1')) => {
                read_display(prefs, &key[6..])
            }
            _ => {
                if let Some(&feature) = ALL.iter().find(|feature| feature.id() == key)
                    && feature.persistent()
                    && let Some(value) = next_value::<bool>(&mut fields)
                {
                    prefs.flags[feature as usize] = value;
                }
            }
        }
    }
    Some(())
}

fn read_display(prefs: &mut Prefs, bits: &str) {
    if bits.len() < 4 || !bits.bytes().all(|b| matches!(b, b'0' | b'1')) {
        return;
    }
    for (hidden, bit) in prefs.layers.iter_mut().zip(bits.bytes()) {
        *hidden = bit == b'1';
    }
}

fn read_minimap(prefs: &mut Prefs, fields: &mut std::str::SplitWhitespace<'_>) {
    prefs.map_zoom = next_value::<i32>(fields).unwrap_or(0).clamp(-1, 3);
    if let Some(v) = next_value(fields) {
        prefs.rotate_map = v;
    }
    if let Some(v) = next_value(fields) {
        prefs.cave_zoom = v;
    }
}

fn read_view(prefs: &mut Prefs, fields: &mut std::str::SplitWhitespace<'_>, key: &str) {
    let value = next_value(fields).unwrap_or(zoom::DEFAULT);
    prefs.zoom = zoom::starting_zoom(value, key == "values");
    prefs.fov = next_value::<f32>(fields)
        .filter(|v| v.is_finite() && *v >= 30.)
        .unwrap_or(0.)
        .min(120.);

    // Old configs had a warning percentage here
    if key != "view" {
        fields.next();
    }
    prefs.color = next_value::<usize>(fields).unwrap_or(2) % COLORS.len();
    prefs.radius = next_value::<i32>(fields).unwrap_or(5).clamp(2, 10);
}

fn read_position(prefs: &mut Prefs, fields: &mut std::str::SplitWhitespace<'_>) {
    if let (Some(i), Some(x), Some(y)) = (
        next_value::<usize>(fields),
        next_value::<f32>(fields),
        next_value::<f32>(fields),
    ) && i == 5
        && x.is_finite()
        && y.is_finite()
    {
        prefs.map_position = [x.clamp(0., 1.), y.clamp(0., 1.)];
    }
}

#[derive(Clone, Copy)]
pub enum Adjustment {
    ClickButton,
    PhotoLayer(usize),
    MapZoom,
    RotateMap,
    CaveZoom,
    StartingZoom,
    CameraFov,
    ScanRadius,
    LineColor,
    CameraSetting(Feature),
}

impl Prefs {
    pub fn adjust(&mut self, setting: Adjustment, decrease: bool) {
        let step = if decrease { -1 } else { 1 };
        match setting {
            Adjustment::ClickButton => {
                self.clicks.button.flip();
            }
            Adjustment::PhotoLayer(i) => {
                self.layers[i] ^= true;
            }
            Adjustment::CameraSetting(feature) => {
                self.flags[feature as usize] ^= true;
            }
            Adjustment::RotateMap => {
                self.rotate_map ^= true;
            }
            Adjustment::CaveZoom => {
                self.cave_zoom ^= true;
            }
            Adjustment::MapZoom => {
                self.map_zoom = (self.map_zoom + step).clamp(-1, 3);
            }
            Adjustment::StartingZoom => {
                self.zoom = (self.zoom + step as f32 * 0.25).max(1.25);
            }
            Adjustment::CameraFov => {
                self.fov = match self.fov as i32 + step * 5 {
                    5 => 30.,
                    25 | 125 => 0.,
                    -5 => 120.,
                    value => value as f32,
                };
            }
            Adjustment::ScanRadius => {
                self.radius = (self.radius + step).clamp(2, 10);
            }
            Adjustment::LineColor => {
                self.color = (self.color as i32 + step).rem_euclid(COLORS.len() as i32) as usize;
            }
        }
    }
}
