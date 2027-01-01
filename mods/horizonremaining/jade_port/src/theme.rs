//! `Theme`, `BoxStyle`, `ColorPalette`, `SneakyDetails`, `Color` and `ThemeHelper`'s loading.
use crate::config::{Id, WailaConfig};
use crate::json::{J, JavaHash};
use crate::ui::MessageType;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// `Color.valueOf(value).toInt()`.
pub fn parse_color(value: &str) -> Option<u32> {
    let v = value.trim().to_lowercase();
    if v.contains("rgb") || v.contains("hsl") {
        let v = v.replace('/', " ");
        let inner = v.get(v.find('(')? + 1..v.find(')')?)?;
        let sep = if inner.contains(',') { ',' } else { ' ' };
        let parts: Vec<&str> = inner.split(sep).map(str::trim).filter(|p| !p.is_empty()).collect();
        let num = |s: &str, limit: f64| -> Option<f64> {
            let n: f64 = s.replace('%', "").trim().parse().ok()?;
            Some(if s.contains('%') { n * (limit / 100.0) } else { n })
        };
        let opacity = parts.get(3).map_or(Some(1.0), |p| num(p, 1.0))?;
        if v.contains("rgb") {
            let percent = parts.get(..3)?.iter().filter(|p| p.contains('%')).count();
            if percent != 0 && percent != 3 {
                return None;
            }
            let c = |i: usize| num(parts[i], 255.0).map(|n: f64| ((n + 0.5).floor() as i32).min(255));
            return Some(argb(c(0)?, c(1)?, c(2)?, opacity));
        }
        let hue = degrees(parts.first()?)?;
        return Some(hsl(hue, num(parts.get(1)?, 1.0)?, num(parts.get(2)?, 1.0)?, opacity));
    }
    if v == "transparent" {
        return Some(0);
    }
    if !(v.starts_with('#') || matches!(v.len(), 3 | 4 | 6 | 8)) {
        return None;
    }
    let hex = v.strip_prefix('#').unwrap_or(&v);
    let hex: String =
        if matches!(hex.len(), 3 | 4) { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_string() };
    let part = |i: usize| i32::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let opacity = if hex.len() == 8 { part(6)? as f64 / 255.0 } else { 1.0 };
    Some(argb(part(0)?, part(2)?, part(4)?, opacity))
}

fn degrees(v: &str) -> Option<f64> {
    let n = |unit: &str| v.replace(unit, "").trim().parse::<f64>().ok();
    if v.contains("deg") {
        n("deg")
    } else if v.contains("grad") {
        Some(n("grad")? / 400.0 * 360.0)
    } else if v.contains("rad") {
        Some(n("rad")?.to_degrees())
    } else if v.contains("turn") {
        Some(n("turn")? * 360.0)
    } else {
        let d = n("%")?;
        Some(if v.contains('%') { d * 3.6 } else { d })
    }
}

fn argb(r: i32, g: i32, b: i32, opacity: f64) -> u32 {
    let c = |v: i32| (v & 0xff) as u32;
    (c((opacity * 255.0) as i32) << 24) | (c(r) << 16) | (c(g) << 8) | c(b)
}

/// `Color.hsl(...).toInt()`.
pub fn hsl(hue: f64, saturation: f64, lightness: f64, opacity: f64) -> u32 {
    let c = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let h = hue / 60.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let rgb = match h {
        h if (0.0..1.0).contains(&h) => [c, x, 0.0],
        h if (1.0..2.0).contains(&h) => [x, c, 0.0],
        h if (2.0..3.0).contains(&h) => [0.0, c, x],
        h if (3.0..4.0).contains(&h) => [0.0, x, c],
        h if (4.0..5.0).contains(&h) => [x, 0.0, c],
        h if (5.0..6.0).contains(&h) => [c, 0.0, x],
        _ => [0.0; 3],
    };
    let m = lightness - c / 2.0;
    let v = rgb.map(|p| ((p + m) * 255.0) as i32);
    argb(v[0], v[1], v[2], opacity)
}

/// `IWailaConfig.Overlay.applyAlpha`.
pub fn apply_alpha(color: u32, alpha: f32) -> u32 {
    if alpha == 1.0 {
        return color;
    }
    if alpha == 0.0 {
        return 0;
    }
    let before = color >> 24;
    let alpha = if before == 255 { alpha } else { alpha * before as f32 / 255.0 };
    (color & 0x00FF_FFFF) | (as_8_bit(alpha) << 24)
}

/// `ARGB.white(alpha)`.
pub fn white(alpha: f32) -> u32 {
    (as_8_bit(alpha) << 24) | 0x00FF_FFFF
}

fn as_8_bit(v: f32) -> u32 {
    ((v * 255.0).floor() as i32 & 0xff) as u32
}

/// `ColorPalette`, in `MessageType` order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette([u32; 7]);

impl Default for Palette {
    fn default() -> Self {
        Palette([0xFFA0A0A0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFF55FF55, 0xFFFFC107, 0xFFFF5555, 0xFFAA0000])
    }
}

impl Palette {
    pub fn get(&self, ty: MessageType) -> u32 {
        self.0[ty as usize]
    }
}

type Res<T> = Result<T, String>;

/// `optionalFieldOf`: missing is the default, wrong is an error.
fn opt<T>(j: &J, key: &str, read: impl Fn(&J) -> Option<T>) -> Res<Option<T>> {
    match j.get(key) {
        None => Ok(None),
        Some(v) => read(v).map(Some).ok_or_else(|| format!("invalid \"{key}\"")),
    }
}

fn color(j: &J) -> Option<u32> {
    parse_color(j.str()?)
}

fn id(j: &J) -> Option<Id> {
    Id::parse(j.str()?)
}

fn palette(j: &J) -> Option<Palette> {
    j.obj()?;
    let mut out = Palette::default();
    for (i, k) in ["normal", "info", "title", "success", "warning", "danger", "failure"].iter().enumerate() {
        if let Some(c) = opt(j, k, color).ok()? {
            out.0[i] = c;
        }
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoxStyle {
    /// Up, right, down, left as the arrays are written in the theme files
    /// (Java indexes both with `ScreenDirection.ordinal()`, see `side`).
    pub progress_offset: Option<[f32; 4]>,
    pub progress_colors: Palette,
    /// Top, right, bottom, left as the layout uses them.
    pub padding: [i32; 4],
    pub border_width: i32,
    pub sprite: Option<Id>,
    pub with_icon_sprite: Option<Id>,
    pub tooltip: bool,
}

/// `ScreenDirection` is UP, DOWN, LEFT, RIGHT; this turns an array indexed by it
/// into top, right, bottom, left.
fn side<T: Copy>(a: [T; 4]) -> [T; 4] {
    [a[0], a[3], a[1], a[2]]
}

impl BoxStyle {
    pub fn sprite(sprite: Option<Id>, padding: Option<[i32; 4]>, border_width: i32) -> Self {
        BoxStyle {
            progress_offset: None,
            progress_colors: Palette::default(),
            padding: side(padding.unwrap_or([3; 4])),
            border_width,
            sprite,
            with_icon_sprite: None,
            tooltip: false,
        }
    }
    pub fn transparent() -> Self {
        Self::sprite(None, None, 0)
    }
    fn decode(j: &J) -> Res<Self> {
        j.obj().ok_or("box style is not an object")?;
        let floats = |v: &J| v.arr()?.iter().map(J::f32).collect::<Option<Vec<_>>>()?.try_into().ok();
        let ints = |v: &J| v.arr()?.iter().map(J::i32).collect::<Option<Vec<_>>>()?.try_into().ok();
        let mut s = Self::sprite(opt(j, "sprite", id)?, opt(j, "padding", ints)?, 1);
        s.progress_offset = opt(j, "boxProgressOffset", floats)?.map(side);
        s.progress_colors = opt(j, "boxProgressColors", palette)?.unwrap_or_default();
        s.border_width = opt(j, "borderWidth", J::i32)?.unwrap_or(1);
        s.with_icon_sprite = opt(j, "withIconSprite", id)?;
        s.tooltip = opt(j, "tooltip", J::bool)?.unwrap_or(false);
        Ok(s)
    }
}

/// `SneakyDetails.Simple`.
#[derive(Clone, Debug, PartialEq)]
pub struct SneakyDetails {
    pub sprite: Id,
    pub width: i32,
    pub height: i32,
    pub offset: [f32; 2],
    pub animation: String,
    pub distance: f32,
    pub period: f32,
}

fn jade(path: &str) -> Id {
    Id { ns: "jade".into(), path: path.into() }
}

impl SneakyDetails {
    fn standard() -> Self {
        SneakyDetails {
            sprite: jade("details_arrow"),
            width: 7,
            height: 5,
            offset: [0.0; 2],
            animation: "breath".into(),
            distance: 1.0,
            period: 12.0,
        }
    }
    fn decode(j: &J) -> Res<Self> {
        if j.get("type").and_then(J::str) != Some("simple") {
            return Err("unknown sneakyDetails type".into());
        }
        let positive = |v: &J| v.f32().filter(|v| *v > 0.0);
        Ok(SneakyDetails {
            sprite: opt(j, "sprite", id)?.ok_or("no sprite")?,
            width: opt(j, "width", J::i32)?.ok_or("no width")?,
            height: opt(j, "height", J::i32)?.ok_or("no height")?,
            offset: [
                opt(j, "offsetX", J::f32)?.unwrap_or(0.0),
                opt(j, "offsetY", J::f32)?.unwrap_or(0.0),
            ],
            animation: opt(j, "animation", |v| v.str().map(String::from))?.unwrap_or_default(),
            distance: opt(j, "animationDistance", positive)?.unwrap_or(1.0),
            period: opt(j, "animationPeriod", positive)?.unwrap_or(12.0),
        })
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: Id,
    pub style_name: String,
    pub tooltip_style: Rc<BoxStyle>,
    pub nested_box_style: Rc<BoxStyle>,
    pub view_group_style: Rc<BoxStyle>,
    pub colors: Palette,
    pub shadow: bool,
    /// A text style object.
    pub mod_name_style: Option<J>,
    pub item_amount_color: u32,
    pub change_opacity: f32,
    pub light: bool,
    pub icon_slot_sprite: Option<Id>,
    pub icon_slot_inflation: i32,
    pub sneaky_details: SneakyDetails,
    pub progress_colors: Palette,
    pub sprite_mapping: HashMap<Id, Id>,
}

impl Theme {
    pub fn main_id(&self) -> Id {
        let main = self.id.path.split('/').next().unwrap_or("");
        Id { ns: self.id.ns.clone(), path: main.into() }
    }
    pub fn style_id(&self) -> &str {
        self.id.path.split_once('/').map_or("", |p| p.1)
    }
    pub fn map_sprite<'a>(&'a self, sprite: &'a Id) -> &'a Id {
        self.sprite_mapping.get(sprite).unwrap_or(sprite)
    }
    fn decode(id_: Id, j: &J) -> Res<Self> {
        let box_or = |key: &str, def: BoxStyle| match j.get(key) {
            Some(v) => BoxStyle::decode(v).map(Rc::new),
            None => Ok(Rc::new(def)),
        };
        let empty = J::Obj(Vec::new());
        let text = j.get("text").unwrap_or(&empty);
        text.obj().ok_or("invalid \"text\"")?;
        let mapping = |v: &J| {
            v.obj()?.iter().map(|(k, v)| Some((Id::parse(k)?, id(v)?))).collect::<Option<HashMap<_, _>>>()
        };
        let style = |v: &J| v.obj().map(|_| v.clone());
        Ok(Theme {
            style_name: opt(j, "styleName", |v| v.str().filter(|s| !s.is_empty()).map(String::from))?
                .unwrap_or_else(|| "jade.default".into()),
            tooltip_style: Rc::new(BoxStyle::decode(j.get("tooltipStyle").ok_or("no tooltipStyle")?)?),
            nested_box_style: box_or("nestedBoxStyle", BoxStyle::sprite(Some(jade("nested_box")), None, 1))?,
            view_group_style: box_or(
                "viewGroupStyle",
                BoxStyle::sprite(Some(jade("view_group")), Some([2; 4]), 0),
            )?,
            colors: opt(text, "colors", palette)?.unwrap_or_default(),
            shadow: opt(text, "shadow", J::bool)?.unwrap_or(true),
            mod_name_style: opt(text, "modNameStyle", style)?,
            item_amount_color: opt(text, "itemAmountColor", color)?.unwrap_or(u32::MAX),
            change_opacity: opt(j, "changeOpacity", |v| v.f32().filter(|v| (0.0..=1.0).contains(v)))?.unwrap_or(0.0),
            light: opt(j, "lightColorScheme", J::bool)?.unwrap_or(false),
            icon_slot_sprite: opt(j, "iconSlotSprite", id)?,
            icon_slot_inflation: opt(j, "iconSlotInflation", J::i32)?.unwrap_or(0),
            sneaky_details: match j.get("sneakyDetails") {
                Some(v) => SneakyDetails::decode(v)?,
                None => SneakyDetails::standard(),
            },
            progress_colors: opt(j, "progressColors", palette)?.unwrap_or_default(),
            sprite_mapping: opt(j, "spriteMapping", mapping)?.unwrap_or_default(),
            id: id_,
        })
    }
}

/// `ThemeHelper`: the loaded themes, the one in use and a preview's override.
#[derive(Default)]
pub struct Themes {
    pub all: BTreeMap<OrderedId, Rc<Theme>>,
    pub current: Option<Rc<Theme>>,
    pub override_: Option<Rc<Theme>>,
}

/// `Identifier.compareTo`: by path, then by namespace.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrderedId(String, String);

impl From<&Id> for OrderedId {
    fn from(id: &Id) -> Self {
        OrderedId(id.path.clone(), id.ns.clone())
    }
}

/// The files of `assets/jade/jade_themes`.
const BUILT_IN: [(&str, &str); 7] = [
    ("dark", include_str!("../assets/jade/jade_themes/dark.json")),
    ("dark/slim", include_str!("../assets/jade/jade_themes/dark/slim.json")),
    ("waila", include_str!("../assets/jade/jade_themes/waila.json")),
    ("waila/slim", include_str!("../assets/jade/jade_themes/waila/slim.json")),
    ("create", include_str!("../assets/jade/jade_themes/create.json")),
    ("create/slim", include_str!("../assets/jade/jade_themes/create/slim.json")),
    ("top", include_str!("../assets/jade/jade_themes/top.json")),
];

impl Themes {
    /// `ThemeHelper.apply`; `extra` are theme files of resource packs. Returns
    /// whether the config changed, and messages for the log.
    pub fn load(
        &mut self,
        extra: Vec<(Id, String)>,
        config: &mut WailaConfig,
        themes_hash: &mut i32,
    ) -> (bool, Vec<String>) {
        let mut log = Vec::new();
        let old: Vec<OrderedId> = self.all.keys().cloned().collect();
        let mut enable: Option<Rc<Theme>> = None;
        self.all.clear();
        let built_in = BUILT_IN.iter().map(|(p, t)| (jade(p), t.to_string()));
        for (id, text) in built_in.chain(extra) {
            let read = J::parse(&text).and_then(|j| {
                let version = j.get("version").and_then(J::i32).filter(|v| *v >= 0).ok_or("no version")?;
                let auto = opt(&j, "autoEnable", J::bool)?.unwrap_or(false);
                Ok((version, auto, Theme::decode(id.clone(), &j)?))
            });
            match read {
                Ok((version, auto, theme)) if (200..=299).contains(&version) => {
                    let theme = Rc::new(theme);
                    let key = OrderedId::from(&id);
                    if auto && enable.is_none() && !old.contains(&key) {
                        enable = Some(theme.clone());
                    }
                    self.all.insert(key, theme);
                }
                Ok((version, ..)) => {
                    log.push(format!("Theme {id} has unsupported version {version}. Skipping."));
                }
                Err(e) => log.push(format!("Couldn't parse theme {id}: {e}")),
            }
        }
        let hash = self.all.values().fold(0i32, |h, t| h.wrapping_mul(31).wrapping_add(t.id.java_hash()));
        let changed = hash != *themes_hash;
        if changed {
            if let Some(theme) = enable {
                config.overlay.active_theme = theme.id.clone();
                if theme.change_opacity != 0.0 {
                    config.overlay.set_alpha(theme.change_opacity);
                }
            }
            *themes_hash = hash;
        }
        self.apply(config);
        (changed, log)
    }
    /// `Overlay.applyTheme(activeTheme)`: an unknown one becomes `jade:dark`.
    pub fn apply(&mut self, config: &mut WailaConfig) {
        let found = self.get(&config.overlay.active_theme);
        if let Some(t) = &found {
            config.overlay.active_theme = t.id.clone();
        }
        self.current = found;
    }
    pub fn get(&self, id: &Id) -> Option<Rc<Theme>> {
        self.all.get(&id.into()).or_else(|| self.all.get(&(&jade("dark")).into())).cloned()
    }
    pub fn theme(&self) -> Option<Rc<Theme>> {
        self.override_.clone().or_else(|| self.current.clone())
    }
}
