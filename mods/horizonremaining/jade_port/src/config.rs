//! `WailaConfig`, `ClientPluginConfig`, `ServerPluginConfig`, `JsonConfig` and
//! the config entries.
use crate::json::{J, JMap, JavaHash, java_hash};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `Identifier`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id {
    pub ns: String,
    pub path: String,
}

impl Id {
    pub fn new(ns: &str, path: &str) -> Option<Id> {
        let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c);
        (ns.chars().all(ok) && path.chars().all(|c| ok(c) || c == '/'))
            .then(|| Id { ns: ns.into(), path: path.into() })
    }
    pub fn parse(s: &str) -> Option<Id> {
        match s.split_once(':') {
            Some(("", p)) => Id::new("minecraft", p),
            Some((n, p)) => Id::new(n, p),
            None => Id::new("minecraft", s),
        }
    }
    /// `IPluginConfig.isPrimaryKey`.
    pub fn is_primary(&self) -> bool {
        !self.path.contains('.')
    }
    /// `IPluginConfig.getPrimaryKey`.
    pub fn primary(&self) -> Id {
        Id { ns: self.ns.clone(), path: self.path.split('.').next().unwrap_or("").into() }
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.ns, self.path)
    }
}

impl JavaHash for Id {
    fn java_hash(&self) -> i32 {
        java_hash(&self.ns).wrapping_mul(31).wrapping_add(java_hash(&self.path))
    }
}

macro_rules! names {
    ($($name:ident { $($v:ident = $s:literal),+ })+) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($v),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),+];
            pub const NAMES: &'static [&'static str] = &[$($s),+];
            pub fn name(self) -> &'static str { match self { $($name::$v => $s),+ } }
            pub fn of(s: &str) -> Option<Self> { match s { $($s => Some($name::$v),)+ _ => None } }
        }
    )+};
}

names! {
    IconMode { Top = "TOP", Centered = "CENTERED", Inline = "INLINE", Hide = "HIDE" }
    TtsMode { Toggle = "TOGGLE", Press = "PRESS" }
    DisplayMode { HoldKey = "HOLD_KEY", Toggle = "TOGGLE", Lite = "LITE" }
    FluidMode { None = "NONE", Any = "ANY", Fallback = "FALLBACK" }
    BossBarOverlapMode {
        NoOperation = "NO_OPERATION", HideBossBar = "HIDE_BOSS_BAR",
        HideTooltip = "HIDE_TOOLTIP", PushDown = "PUSH_DOWN"
    }
    PerspectiveMode { Camera = "CAMERA", Eye = "EYE" }
}

/// Decoding with `fieldOf(..).orElse(..)`: a missing or wrong field is the default.
struct Fields<'a>(Option<&'a J>);

impl Fields<'_> {
    fn b(&self, k: &str, def: bool) -> bool {
        self.0.and_then(|j| j.get(k)).and_then(J::bool).unwrap_or(def)
    }
    fn f(&self, k: &str, def: f32) -> f32 {
        self.0.and_then(|j| j.get(k)).and_then(J::f32).unwrap_or(def)
    }
    fn range(&self, k: &str, def: f32, min: f32, max: f32) -> f32 {
        Some(self.f(k, def)).filter(|v| (min..=max).contains(v)).unwrap_or(def)
    }
    fn i(&self, k: &str, def: i32) -> i32 {
        self.0.and_then(|j| j.get(k)).and_then(J::i32).unwrap_or(def)
    }
    fn e<T>(&self, k: &str, def: T, of: fn(&str) -> Option<T>) -> T {
        self.0.and_then(|j| j.get(k)).and_then(J::str).and_then(of).unwrap_or(def)
    }
    fn sub(&self, k: &str) -> Fields<'_> {
        Fields(self.0.and_then(|j| j.get(k)).filter(|j| j.obj().is_some()))
    }
}

fn obj(fields: Vec<(&str, J)>) -> J {
    J::Obj(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

#[derive(Clone, Debug)]
pub struct General {
    pub display_tooltip: bool,
    pub display_blocks: bool,
    pub display_entities: bool,
    pub display_bosses: bool,
    pub display_mode: DisplayMode,
    pub fluid_mode: FluidMode,
    pub perspective_mode: PerspectiveMode,
    pub extended_reach: f32,
    pub debug: bool,
    pub item_mod_name_tooltip: bool,
    pub boss_bar_overlap_mode: BossBarOverlapMode,
    pub builtin_camouflage: bool,
    pub hide_from_tab_list: bool,
    pub hide_from_guis: bool,
}

impl General {
    pub fn set_display_fluids(&mut self, on: bool) {
        self.fluid_mode = if on { FluidMode::Any } else { FluidMode::None };
    }
    pub fn should_display_fluids(&self) -> bool {
        self.fluid_mode != FluidMode::None
    }
    pub fn set_extended_reach(&mut self, v: f32) {
        self.extended_reach = v.clamp(0.0, 20.0);
    }
}

#[derive(Clone, Debug)]
pub struct Overlay {
    pub active_theme: Id,
    pos_x: f32,
    pos_y: f32,
    scale: f32,
    anchor_x: f32,
    anchor_y: f32,
    pub auto_scale_threshold: f32,
    alpha: f32,
    pub icon_mode: IconMode,
    pub animation: bool,
    pub disappearing_delay: f32,
}

macro_rules! clamped {
    ($($get:ident $set:ident $field:ident $min:literal $max:literal;)+) => {$(
        pub fn $get(&self) -> f32 { self.$field.clamp($min, $max) }
        pub fn $set(&mut self, v: f32) { self.$field = v.clamp($min, $max); }
    )+};
}

impl Overlay {
    clamped! {
        pos_x set_pos_x pos_x 0.0 1.0;
        pos_y set_pos_y pos_y 0.0 1.0;
        scale set_scale scale 0.2 2.0;
        anchor_x set_anchor_x anchor_x 0.0 1.0;
        anchor_y set_anchor_y anchor_y 0.0 1.0;
        alpha set_alpha alpha 0.0 1.0;
    }
    pub fn should_show_icon(&self) -> bool {
        self.icon_mode != IconMode::Hide
    }
}

#[derive(Clone, Debug)]
pub struct Accessibility {
    pub enable_text_to_speech: bool,
    pub tts_mode: TtsMode,
    pub enable_accessibility_plugin: bool,
    pub text_background_opacity: f32,
    pub flip_main_hand: bool,
    pub narrate_keys: bool,
    pub always_list_mode: bool,
}

impl Accessibility {
    pub fn should_enable_tts(&self) -> bool {
        self.tts_mode == TtsMode::Toggle && self.enable_text_to_speech
    }
}

/// `ConfigEntry` and its subclasses.
#[derive(Clone, Debug)]
pub enum EntryKind {
    Bool,
    Enum(&'static [&'static str]),
    Float { min: f32, max: f32, slider: bool },
    Int { min: i32, max: i32, slider: bool },
    Str(fn(&str) -> bool),
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: Id,
    pub default: J,
    pub kind: EntryKind,
    pub synced: Option<J>,
}

impl Entry {
    /// `convertValue`; `None` where Java throws.
    pub fn convert(&self, v: &J) -> Option<J> {
        match self.kind {
            EntryKind::Bool => match v {
                J::Bool(_) => Some(v.clone()),
                J::Str(s) => Some(J::Bool(s.eq_ignore_ascii_case("true"))),
                J::Num(_) => Some(J::Bool(v.i32()? != 0)),
                _ => None,
            },
            EntryKind::Enum(names) => {
                let s = match v {
                    J::Str(s) => s.clone(),
                    J::Bool(b) => b.to_string().to_uppercase(),
                    _ => return None,
                };
                names.contains(&s.as_str()).then_some(J::Str(s))
            }
            EntryKind::Float { .. } => v.f32().map(J::float),
            EntryKind::Int { .. } => v.i32().map(J::int),
            EntryKind::Str(_) => v.str().map(J::s),
        }
    }
    pub fn is_valid(&self, v: &J) -> bool {
        match self.kind {
            EntryKind::Bool => v.bool().is_some(),
            EntryKind::Enum(names) => v.str().is_some_and(|s| names.contains(&s)),
            EntryKind::Float { min, max, .. } => v.f32().is_some_and(|f| (min..=max).contains(&f)),
            EntryKind::Int { min, max, .. } => v.i32().is_some_and(|f| (min..=max).contains(&f)),
            EntryKind::Str(valid) => v.str().is_some_and(valid),
        }
    }
}

/// `ClientPluginConfig`; also the data of `ServerPluginConfig`.
#[derive(Clone, Debug, Default)]
pub struct PluginConfig {
    values: JMap<Id, J>,
    merged: HashMap<Id, J>,
}

impl PluginConfig {
    pub fn decode(j: Option<&J>) -> Self {
        let mut out = Self::default();
        let Some(j) = j.and_then(J::obj) else { return out };
        // One value that is not a primitive fails the whole map.
        let primitive = |v: &J| matches!(v, J::Bool(_) | J::Num(_) | J::Str(_));
        if !j.iter().all(|(_, m)| m.obj().is_some_and(|m| m.iter().all(|e| primitive(&e.1)))) {
            return out;
        }
        for (ns, m) in j {
            for (path, v) in m.obj().unwrap_or_default() {
                if let Some(id) = Id::new(ns, path) {
                    out.values.put(id.clone(), v.clone());
                    out.merged.insert(id, v.clone());
                }
            }
        }
        out
    }
    /// Only these values, to be written.
    pub fn of(values: Vec<(Id, J)>) -> Self {
        let mut out = Self::default();
        for (id, v) in values {
            out.values.put(id, v);
        }
        out
    }
    pub fn encode(&self) -> J {
        let mut map: JMap<String, JMap<String, J>> = JMap::default();
        for (id, v) in self.values.iter() {
            if map.get(&id.ns).is_none() {
                map.put(id.ns.clone(), JMap::default());
            }
            if let Some(sub) = map.get_mut(&id.ns) {
                sub.put(id.path.clone(), v.clone());
            }
        }
        J::Obj(map.iter().map(|(k, m)| (k.clone(), J::Obj(m.iter().cloned().collect()))).collect())
    }
    pub fn values(&self) -> impl Iterator<Item = &(Id, J)> {
        self.values.iter()
    }
    pub fn raw(&self, id: &Id) -> Option<&J> {
        self.merged.get(id)
    }
    pub fn get(&self, id: &Id) -> bool {
        self.raw(id).and_then(J::bool).unwrap_or(false)
    }
    pub fn name(&self, id: &Id) -> &str {
        self.raw(id).and_then(J::str).unwrap_or("")
    }
    pub fn int(&self, id: &Id) -> i32 {
        self.raw(id).and_then(J::i32).unwrap_or(0)
    }
    pub fn float(&self, id: &Id) -> f32 {
        self.raw(id).and_then(J::f32).unwrap_or(0.0)
    }
    /// `set`; false for an unknown option or an illegal value.
    pub fn set(&mut self, entries: &[Entry], id: &Id, value: J) -> bool {
        let Some(entry) = entries.iter().find(|e| e.id == *id) else { return false };
        let Some(value) = entry.convert(&value).filter(|v| entry.is_valid(v)) else { return false };
        if self.values.put(id.clone(), value.clone()).as_ref() != Some(&value) {
            self.ensure_entry(entry);
        }
        true
    }
    /// `ensureEntry`; true when the effective value changed (`notifyChange`).
    pub fn ensure_entry(&mut self, entry: &Entry) -> bool {
        let old = self.values.get(&entry.id);
        let value = old.and_then(|v| entry.convert(v)).unwrap_or_else(|| entry.default.clone());
        self.values.put(entry.id.clone(), value.clone());
        let value = entry.synced.clone().unwrap_or(value);
        self.merged.insert(entry.id.clone(), value.clone()) != Some(value)
    }
}

#[derive(Clone, Debug)]
pub struct WailaConfig {
    pub name: String,
    pub general: General,
    pub overlay: Overlay,
    /// `formatting.itemModNameStyle`, a text style object.
    pub item_mod_name_style: J,
    pub accessibility: Accessibility,
    pub plugin: PluginConfig,
}

impl Default for WailaConfig {
    fn default() -> Self {
        Self::decode(&J::Obj(Vec::new()))
    }
}

impl WailaConfig {
    pub const MAX_NAME_LENGTH: usize = 100;

    pub fn decode(j: &J) -> Self {
        let root = Fields(Some(j));
        let (g, o, a) = (root.sub("general"), root.sub("overlay"), root.sub("accessibility"));
        let name = j.get("name").and_then(J::str).unwrap_or("");
        WailaConfig {
            name: if name.encode_utf16().count() <= Self::MAX_NAME_LENGTH { name.into() } else { String::new() },
            general: General {
                display_tooltip: g.b("displayTooltip", true),
                display_blocks: g.b("displayBlocks", true),
                display_entities: g.b("displayEntities", true),
                display_bosses: g.b("displayBosses", true),
                display_mode: g.e("displayMode", DisplayMode::Toggle, DisplayMode::of),
                fluid_mode: g.e("fluidMode", FluidMode::Any, FluidMode::of),
                perspective_mode: g.e("perspectiveMode", PerspectiveMode::Camera, PerspectiveMode::of),
                extended_reach: g.range("extendedReach", 0.0, 0.0, 20.0),
                debug: g.b("debug", false),
                item_mod_name_tooltip: g.b("itemModNameTooltip", true),
                boss_bar_overlap_mode: g.e("bossBarOverlapMode", BossBarOverlapMode::PushDown, BossBarOverlapMode::of),
                builtin_camouflage: g.b("builtinCamouflage", true),
                hide_from_tab_list: g.b("hideFromTabList", true),
                hide_from_guis: g.b("hideFromGUIs", true),
            },
            overlay: Overlay {
                active_theme: o.e("activeTheme", Id { ns: "jade".into(), path: "dark".into() }, Id::parse),
                pos_x: o.f("overlayPosX", 0.5),
                pos_y: o.f("overlayPosY", 1.0),
                scale: o.range("overlayScale", 1.0, 0.2, 2.0),
                anchor_x: o.f("overlayAnchorX", 0.5),
                anchor_y: o.f("overlayAnchorY", 0.0),
                auto_scale_threshold: o.range("autoScaleThreshold", 0.4, 0.0, 1.0),
                alpha: o.range("alpha", 0.7, 0.0, 1.0),
                icon_mode: o.e("iconMode", IconMode::Top, IconMode::of),
                animation: o.b("animation", true),
                disappearing_delay: o.range("disappearingDelay", 0.0, 0.0, f32::MAX),
            },
            item_mod_name_style: j
                .get("formatting")
                .and_then(|f| f.get("itemModNameStyle"))
                .filter(|s| s.obj().is_some())
                .cloned()
                .unwrap_or_else(|| obj(vec![("color", J::s("blue")), ("italic", J::Bool(true))])),
            accessibility: Accessibility {
                enable_text_to_speech: a.b("enableTextToSpeech", false),
                tts_mode: a.e("ttsMode", TtsMode::Toggle, TtsMode::of),
                enable_accessibility_plugin: a.b("enableAccessibilityPlugin", false),
                text_background_opacity: a.range("textBackgroundOpacity", 0.0, 0.0, 1.0),
                flip_main_hand: a.b("flipMainHand", false),
                narrate_keys: a.b("narrateKeys", false),
                always_list_mode: a.b("alwaysListMode", false),
            },
            plugin: PluginConfig::decode(j.get("plugin")),
        }
    }

    fn fields(&self) -> Vec<(String, J)> {
        let (g, o, a) = (&self.general, &self.overlay, &self.accessibility);
        let mut out = Vec::new();
        if !self.name.is_empty() {
            out.push(("name", J::s(&self.name)));
        }
        out.push(("general", obj(vec![
            ("displayTooltip", J::Bool(g.display_tooltip)),
            ("displayBlocks", J::Bool(g.display_blocks)),
            ("displayEntities", J::Bool(g.display_entities)),
            ("displayBosses", J::Bool(g.display_bosses)),
            ("displayMode", J::s(g.display_mode.name())),
            ("fluidMode", J::s(g.fluid_mode.name())),
            ("perspectiveMode", J::s(g.perspective_mode.name())),
            ("extendedReach", J::float(g.extended_reach)),
            ("debug", J::Bool(g.debug)),
            ("itemModNameTooltip", J::Bool(g.item_mod_name_tooltip)),
            ("bossBarOverlapMode", J::s(g.boss_bar_overlap_mode.name())),
            ("builtinCamouflage", J::Bool(g.builtin_camouflage)),
            ("hideFromTabList", J::Bool(g.hide_from_tab_list)),
            ("hideFromGUIs", J::Bool(g.hide_from_guis)),
        ])));
        out.push(("overlay", obj(vec![
            ("activeTheme", J::Str(o.active_theme.to_string())),
            ("overlayPosX", J::float(o.pos_x())),
            ("overlayPosY", J::float(o.pos_y())),
            ("overlayScale", J::float(o.scale)),
            ("overlayAnchorX", J::float(o.anchor_x())),
            ("overlayAnchorY", J::float(o.anchor_y())),
            ("autoScaleThreshold", J::float(o.auto_scale_threshold)),
            ("alpha", J::float(o.alpha)),
            ("iconMode", J::s(o.icon_mode.name())),
            ("animation", J::Bool(o.animation)),
            ("disappearingDelay", J::float(o.disappearing_delay)),
        ])));
        out.push(("formatting", obj(vec![("itemModNameStyle", self.item_mod_name_style.clone())])));
        out.push(("accessibility", obj(vec![
            ("enableTextToSpeech", J::Bool(a.should_enable_tts())),
            ("ttsMode", J::s(a.tts_mode.name())),
            ("enableAccessibilityPlugin", J::Bool(a.enable_accessibility_plugin)),
            ("textBackgroundOpacity", J::float(a.text_background_opacity)),
            ("flipMainHand", J::Bool(a.flip_main_hand)),
            ("narrateKeys", J::Bool(a.narrate_keys)),
            ("alwaysListMode", J::Bool(a.always_list_mode)),
        ])));
        out.push(("plugin", self.plugin.encode()));
        out.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }

    pub fn encode(&self) -> J {
        J::Obj(self.fields())
    }
}

/// `WailaConfig.History`.
#[derive(Clone, Debug)]
pub struct History {
    pub preview_overlay: bool,
    pub hint_overlay_toggle: bool,
    pub hint_narrator_toggle: bool,
    pub accessibility_mod_memory: bool,
    pub themes_hash: i32,
    pub users_hash: Vec<i32>,
}

impl History {
    fn decode(h: Fields<'_>) -> Self {
        let users = h.0.and_then(|j| j.get("usersHash")).and_then(J::arr);
        History {
            preview_overlay: h.b("previewOverlay", true),
            hint_overlay_toggle: h.b("hintOverlayToggle", true),
            hint_narrator_toggle: h.b("hintNarratorToggle", true),
            accessibility_mod_memory: h.b("accessibilityModMemory", false),
            themes_hash: h.i("themesHash", 0),
            users_hash: users.and_then(|a| a.iter().map(J::i32).collect()).unwrap_or_default(),
        }
    }
    fn encode(&self) -> J {
        obj(vec![
            ("previewOverlay", J::Bool(self.preview_overlay)),
            ("hintOverlayToggle", J::Bool(self.hint_overlay_toggle)),
            ("hintNarratorToggle", J::Bool(self.hint_narrator_toggle)),
            ("accessibilityModMemory", J::Bool(self.accessibility_mod_memory)),
            ("themesHash", J::int(self.themes_hash)),
            ("usersHash", J::Arr(self.users_hash.iter().map(|v| J::int(*v)).collect())),
        ])
    }
    pub fn check_new_user(&mut self, hash: i32) {
        if self.users_hash.first() == Some(&0) || self.users_hash.contains(&hash) {
            return;
        }
        self.users_hash.push(hash);
        self.preview_overlay = true;
        self.hint_overlay_toggle = true;
        self.hint_narrator_toggle = true;
    }
}

/// `WailaConfig.Root`.
#[derive(Clone, Debug)]
pub struct Root {
    pub enable_profiles: bool,
    pub profile_index: usize,
    pub config: WailaConfig,
    pub history: History,
}

impl Root {
    pub fn decode(j: &J) -> Self {
        let f = Fields(Some(j));
        Root {
            enable_profiles: f.b("enableProfiles", false),
            profile_index: usize::try_from(f.i("profileIndex", 0)).ok().filter(|i| *i <= 3).unwrap_or(0),
            config: WailaConfig::decode(j),
            history: History::decode(f.sub("history")),
        }
    }
    pub fn encode(&self) -> J {
        let mut out = vec![
            ("enableProfiles".to_string(), J::Bool(self.enable_profiles)),
            ("profileIndex".to_string(), J::int(self.profile_index as i32)),
        ];
        out.extend(self.config.fields());
        out.push(("history".into(), self.history.encode()));
        J::Obj(out)
    }
    pub fn set_enable_profiles(&mut self, on: bool) {
        self.enable_profiles = on;
        if !on {
            self.profile_index = 0;
        }
    }
}

/// `JsonConfig.write`: a temporary file moved over the old one.
pub fn write(file: &Path, j: &J) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut temp = file.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    let done = std::fs::write(&temp, j.pretty()).and_then(|()| std::fs::rename(&temp, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    done
}

/// `JsonConfig.get`'s reading: the parsed file, or `None` when the default has
/// to be written. A broken file is kept as `<file>.invalid`; the error text goes
/// to the caller for the log.
pub fn read(file: &Path) -> (Option<J>, Option<String>) {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (None, None),
        Err(e) => return (None, Some(e.to_string())),
    };
    match J::parse(&String::from_utf8_lossy(&bytes)) {
        Ok(J::Null) => (None, None),
        Ok(j) if j.obj().is_some() => (Some(j), None),
        other => {
            if !bytes.is_empty() {
                let mut to = file.as_os_str().to_owned();
                to.push(".invalid");
                let _ = std::fs::rename(file, PathBuf::from(to));
            }
            (None, Some(other.err().unwrap_or_else(|| "Not a JSON object".into())))
        }
    }
}
