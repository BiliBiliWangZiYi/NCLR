//! `config/`: the Java classes field for field (their order is the file's), the deserializers'
//! per-key fallbacks, `validate`, and Gson's way of writing the file.

use std::sync::Mutex;

use fancy_regex::Regex;
use mod_api::ClientHost;
use mod_api::{ConfigFileError, ConfigPath};
use serde::Serialize;
use serde_json::{Map, Value};

pub const FILE_NAME: &str = "chatnotify.json";
pub const UNREADABLE_FILE_NAME: &str = "chatnotify.unreadable.json";
pub const OLD_FILE_NAME: &str = "chatnotify.old.json";

/// An enum the file writes by name.
macro_rules! choice {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize)]
        pub enum $name {
            #[default]
            $(#[serde(rename = $text)] $variant),+
        }
        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
            fn parse(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name() == text)
            }
        }
    };
}

choice!(DebugMode { None => "NONE", All => "ALL" });
choice!(NotifMode { AllSingleSound => "ALL_SINGLE_SOUND", All => "ALL", Single => "SINGLE" });
choice!(RestyleMode { AllInstances => "ALL_INSTANCES", Single => "SINGLE" });
choice!(SendMode { Packet => "PACKET", Screen => "SCREEN" });
choice!(SoundSource {
    Master => "MASTER", Music => "MUSIC", Records => "RECORDS", Weather => "WEATHER",
    Blocks => "BLOCKS", Hostile => "HOSTILE", Neutral => "NEUTRAL", Players => "PLAYERS",
    Ambient => "AMBIENT", Voice => "VOICE", Ui => "UI",
});
choice!(ChatDetectionMode { HudKnownTags => "HUD_KNOWN_TAGS", Hud => "HUD", Packet => "PACKET" });
choice!(CommonDetectionMode { None => "NONE", Hud => "HUD", Packet => "PACKET" });
choice!(SenderDetectionMode { Combined => "COMBINED", SentMatch => "SENT_MATCH" });
choice!(CheckOwnMode { Defer => "DEFER", On => "ON", Off => "OFF" });
choice!(TriggerType { Normal => "NORMAL", Regex => "REGEX", Key => "KEY" });
choice!(TargetType { Normal => "NORMAL", Regex => "REGEX", Capturing => "CAPTURING" });
choice!(ResponseType { Normal => "NORMAL", Regex => "REGEX", CommandKeys => "COMMANDKEYS" });
choice!(FormatMode { Disabled => "DISABLED", On => "ON", Off => "OFF" });

pub const DEFAULT_COLOR: i32 = 0xFFFF_C400_u32 as i32;
pub const DEFAULT_SOUND_ID: &str = "block.note_block.bell";
pub const DEFAULT_PREFIXES: [&str; 4] = ["/shout", "/say", "/me", "!"];

/// `Config.validateColor`.
pub fn validate_color(color: i32) -> i32 {
    if (0..=0xFF_FFFF).contains(&color) { color | 0xFF00_0000_u32 as i32 } else { color }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sound {
    pub version: i32,
    pub enabled: bool,
    pub id: String,
    pub volume: f32,
    pub pitch: f32,
}

impl Default for Sound {
    fn default() -> Self {
        Sound { version: 1, enabled: true, id: DEFAULT_SOUND_ID.into(), volume: 1.0, pitch: 1.0 }
    }
}

/// `Identifier.tryParse`, the full id.
pub fn identifier(text: &str) -> Option<String> {
    let (namespace, path) = match text.split_once(':') {
        Some(("", path)) => ("minecraft", path),
        Some(parts) => parts,
        None => ("minecraft", text),
    };
    let ok = |s: &str, slash: bool| {
        s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c) || (slash && c == '/'))
    };
    (ok(namespace, false) && ok(path, true) && namespace != ".." ).then(|| format!("{namespace}:{path}"))
}

impl Sound {
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if enabled && self.volume == 0.0 {
            self.volume = 1.0;
        }
    }

    pub fn set_id(&mut self, id: &str) {
        if identifier(id).is_some() {
            self.id = id.to_owned();
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if self.volume == 0.0 {
            self.enabled = false;
        } else if !self.enabled {
            self.enabled = true;
        }
    }

    pub fn set_pitch(&mut self, pitch: f32) {
        self.pitch = pitch.clamp(0.5, 2.0);
    }

    fn validate(&mut self) {
        if !(0.0..=1.0).contains(&self.volume) {
            self.volume = 1.0;
        }
        if !(0.5..=2.0).contains(&self.pitch) {
            self.pitch = 1.0;
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStyle {
    pub version: i32,
    pub do_color: bool,
    pub color: i32,
    pub bold: FormatMode,
    pub italic: FormatMode,
    pub underlined: FormatMode,
    pub strikethrough: FormatMode,
    pub obfuscated: FormatMode,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle::with_color(DEFAULT_COLOR)
    }
}

impl TextStyle {
    pub fn with_color(color: i32) -> Self {
        TextStyle {
            version: 2,
            do_color: true,
            color,
            bold: FormatMode::Disabled,
            italic: FormatMode::Disabled,
            underlined: FormatMode::Disabled,
            strikethrough: FormatMode::Disabled,
            obfuscated: FormatMode::Disabled,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.do_color
            || [self.bold, self.italic, self.underlined, self.strikethrough, self.obfuscated]
                .iter()
                .any(|m| *m != FormatMode::Disabled)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleTarget {
    pub version: i32,
    pub enabled: bool,
    pub string: String,
    #[serde(rename = "type")]
    pub kind: TargetType,
    #[serde(skip)]
    pub pattern: Option<Regex>,
    #[serde(skip)]
    pub group_indexes: Vec<usize>,
}

impl Default for StyleTarget {
    fn default() -> Self {
        StyleTarget {
            version: 2,
            enabled: false,
            string: String::new(),
            kind: TargetType::Normal,
            pattern: None,
            group_indexes: Vec::new(),
        }
    }
}

impl StyleTarget {
    pub fn compile(&mut self) {
        match self.kind {
            TargetType::Regex => self.pattern = compile(&self.string),
            TargetType::Capturing => {
                self.group_indexes.clear();
                for part in self.string.split(',') {
                    match part.parse::<usize>() {
                        Ok(index) => self.group_indexes.push(index),
                        Err(_) => self.pattern = None,
                    }
                }
            }
            TargetType::Normal => {}
        }
    }
}

/// `Pattern.compile`: a pattern that does not parse matches nothing.
pub fn compile(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trigger {
    pub version: i32,
    pub enabled: bool,
    pub string: String,
    pub style_target: StyleTarget,
    #[serde(rename = "type")]
    pub kind: TriggerType,
    #[serde(skip)]
    pub pattern: Option<Regex>,
}

impl Trigger {
    pub fn new(string: &str) -> Self {
        Trigger {
            version: 4,
            enabled: true,
            string: string.into(),
            style_target: StyleTarget::default(),
            kind: TriggerType::Normal,
            pattern: None,
        }
    }

    fn validate(&mut self) {
        if self.kind == TriggerType::Key {
            self.string = self.string.to_lowercase();
        }
        if self.style_target.string.trim().is_empty() {
            self.style_target.enabled = false;
        }
    }

    pub fn compile(&mut self) {
        if self.kind == TriggerType::Regex {
            self.pattern = compile(&self.string);
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub version: i32,
    pub enabled: bool,
    pub string: String,
    pub delay_ticks: i32,
    pub cooldown_ticks: i32,
    #[serde(rename = "type")]
    pub kind: ResponseType,
    /// Ticks until it may be sent again, shared by every copy of this response.
    #[serde(skip)]
    pub cooldown: std::sync::Arc<std::sync::atomic::AtomicI32>,
}

impl Default for Response {
    fn default() -> Self {
        Response {
            version: 2,
            enabled: true,
            string: String::new(),
            delay_ticks: 0,
            cooldown_ticks: 0,
            kind: ResponseType::Normal,
            cooldown: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub version: i32,
    pub enabled: bool,
    pub check_own_mode: CheckOwnMode,
    pub cooldown: i32,
    pub restart_cooldown_on_trigger: bool,
    pub inclusion_enabled: bool,
    pub exclusion_enabled: bool,
    pub response_enabled: bool,
    pub sound: Sound,
    pub text_style: TextStyle,
    pub replacement_msg: String,
    pub replacement_msg_enabled: bool,
    pub status_bar_msg: String,
    pub status_bar_msg_enabled: bool,
    pub title_msg: String,
    pub title_msg_enabled: bool,
    pub subtitle_msg: String,
    pub subtitle_msg_enabled: bool,
    pub toast_msg: String,
    pub toast_msg_enabled: bool,
    pub typed_msg: String,
    pub typed_msg_enabled: bool,
    pub clipboard_msg: String,
    pub clipboard_msg_enabled: bool,
    pub sound_sync: bool,
    pub delay: i32,
    pub title_fade_in: i32,
    pub title_stay: i32,
    pub title_fade_out: i32,
    pub status_bar_stay: i32,
    pub toast_stay: i32,
    pub triggers: Vec<Trigger>,
    pub inclusion_triggers: Vec<Trigger>,
    pub exclusion_triggers: Vec<Trigger>,
    pub responses: Vec<Response>,
    /// Open in the editor: not triggered meanwhile.
    #[serde(skip)]
    pub editing: bool,
    #[serde(skip)]
    pub countdown: i64,
}

impl Notification {
    pub fn blank(sound: Sound, text_style: TextStyle) -> Self {
        Notification {
            version: 8,
            enabled: true,
            check_own_mode: CheckOwnMode::Defer,
            cooldown: 0,
            restart_cooldown_on_trigger: false,
            inclusion_enabled: true,
            exclusion_enabled: true,
            response_enabled: true,
            sound,
            text_style,
            replacement_msg: String::new(),
            replacement_msg_enabled: false,
            status_bar_msg: String::new(),
            status_bar_msg_enabled: false,
            title_msg: String::new(),
            title_msg_enabled: false,
            subtitle_msg: String::new(),
            subtitle_msg_enabled: false,
            toast_msg: String::new(),
            toast_msg_enabled: false,
            typed_msg: String::new(),
            typed_msg_enabled: false,
            clipboard_msg: String::new(),
            clipboard_msg_enabled: false,
            sound_sync: true,
            delay: 0,
            title_fade_in: 10,
            title_stay: 70,
            title_fade_out: 20,
            status_bar_stay: 60,
            toast_stay: 100,
            triggers: vec![Trigger::new("")],
            inclusion_triggers: Vec::new(),
            exclusion_triggers: Vec::new(),
            responses: Vec::new(),
            editing: false,
            countdown: 0,
        }
    }

    pub fn user() -> Self {
        let mut n = Notification::blank(Sound::default(), TextStyle::default());
        n.triggers = vec![Trigger::new("Profile name"), Trigger::new("Display name")];
        n
    }

    pub fn can_be_triggered(&self, own_message: bool, check_own_messages: bool) -> bool {
        if !self.enabled || self.editing {
            return false;
        }
        !own_message
            || match self.check_own_mode {
                CheckOwnMode::Defer => check_own_messages,
                CheckOwnMode::On => true,
                CheckOwnMode::Off => false,
            }
    }

    /// `getString`: what the search field filters on.
    pub fn string(&self) -> String {
        self.triggers.iter().map(|t| t.string.as_str()).collect()
    }

    fn validate(&mut self) {
        self.text_style.color = validate_color(self.text_style.color);
        self.sound.validate();
        for list in [&mut self.triggers, &mut self.inclusion_triggers, &mut self.exclusion_triggers] {
            list.retain_mut(|t| {
                t.validate();
                !t.string.trim().is_empty()
            });
        }
        self.responses.retain_mut(|r| {
            r.delay_ticks = r.delay_ticks.max(0);
            !r.string.trim().is_empty()
        });
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub version: i32,
    pub debug_mode: DebugMode,
    pub notif_mode: NotifMode,
    pub restyle_mode: RestyleMode,
    pub send_mode: SendMode,
    pub sound_source: SoundSource,
    pub default_color: i32,
    pub default_sound: Sound,
    pub detection_mode: ChatDetectionMode,
    pub action_bar_detection_mode: CommonDetectionMode,
    pub title_detection_mode: CommonDetectionMode,
    pub subtitle_detection_mode: CommonDetectionMode,
    pub sender_detection_mode: SenderDetectionMode,
    pub check_own_messages: bool,
    pub prefixes: Vec<String>,
    pub notifications: Vec<Notification>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: 9,
            debug_mode: DebugMode::default(),
            notif_mode: NotifMode::default(),
            restyle_mode: RestyleMode::default(),
            send_mode: SendMode::default(),
            sound_source: SoundSource::Players,
            default_color: DEFAULT_COLOR,
            default_sound: Sound::default(),
            detection_mode: ChatDetectionMode::default(),
            action_bar_detection_mode: CommonDetectionMode::default(),
            title_detection_mode: CommonDetectionMode::default(),
            subtitle_detection_mode: CommonDetectionMode::default(),
            sender_detection_mode: SenderDetectionMode::default(),
            check_own_messages: true,
            prefixes: DEFAULT_PREFIXES.iter().map(|p| p.to_string()).collect(),
            notifications: vec![Notification::user()],
        }
    }
}

impl Config {
    pub fn user_notif(&mut self) -> &mut Notification {
        self.validate_user_notif();
        &mut self.notifications[0]
    }

    pub fn set_profile_name(&mut self, name: &str) {
        self.user_notif().triggers[0].string = name.to_owned();
    }

    pub fn set_display_name(&mut self, name: &str) {
        self.user_notif().triggers[1].string = name.to_owned();
    }

    pub fn add_notif(&mut self) {
        let sound = self.default_sound.clone();
        self.notifications.push(Notification::blank(sound, TextStyle::with_color(self.default_color)));
    }

    pub fn remove_notif(&mut self, index: usize) -> bool {
        if index == 0 || index >= self.notifications.len() {
            return false;
        }
        self.notifications.remove(index);
        true
    }

    pub fn move_notif(&mut self, from: usize, to: usize) -> bool {
        if from == 0 || to == 0 || from == to {
            return false;
        }
        let n = self.notifications.remove(from);
        self.notifications.insert(to, n);
        true
    }

    fn validate_user_notif(&mut self) {
        if self.notifications.is_empty() {
            self.notifications.push(Notification::user());
        } else if self.notifications[0].triggers.len() < 2 {
            self.notifications[0] = Notification::user();
        }
    }

    pub fn validate(&mut self) {
        self.default_color = validate_color(self.default_color);
        self.default_sound.validate();
        self.prefixes.retain(|p| !p.trim().is_empty());
        self.prefixes.sort_by_key(|p| std::cmp::Reverse(p.encode_utf16().count()));
        self.validate_user_notif();
        let mut first = true;
        self.notifications.retain_mut(|n| {
            n.validate();
            let keep = first || !(n.triggers.is_empty() && n.exclusion_triggers.is_empty() && n.responses.is_empty());
            first = false;
            keep
        });
    }

    /// `onConfigSaved`: the patterns are compiled from what is saved.
    pub fn compile(&mut self) {
        for n in &mut self.notifications {
            for t in &mut n.triggers {
                t.compile();
                t.style_target.compile();
            }
            for t in n.inclusion_triggers.iter_mut().chain(&mut n.exclusion_triggers) {
                t.compile();
            }
        }
    }

    /// Gson's pretty printing, which also escapes the characters HTML minds.
    pub fn json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        // None of these occur outside a string in JSON.
        for (c, escape) in
            [('<', "\\u003c"), ('>', "\\u003e"), ('&', "\\u0026"), ('=', "\\u003d"), ('\'', "\\u0027"), ('\u{2028}', "\\u2028"), ('\u{2029}', "\\u2029")]
        {
            if text.contains(c) {
                text = text.replace(c, escape);
            }
        }
        text
    }
}

// --- `JsonUtil` and the deserializers -----------------------------------------------------------

/// A JSON object being read, remembering whether any key had to be defaulted.
struct Reader<'a, 'c> {
    object: &'a Map<String, Value>,
    changed: &'c std::cell::Cell<bool>,
}

/// A file that Gson would refuse.
struct Unreadable;

impl<'a, 'c> Reader<'a, 'c> {
    fn new(value: &'a Value, changed: &'c std::cell::Cell<bool>) -> Result<(Self, i64), Unreadable> {
        let object = value.as_object().ok_or(Unreadable)?;
        let version = object.get("version").and_then(Value::as_i64).ok_or(Unreadable)?;
        Ok((Reader { object, changed }, version))
    }

    fn get<T>(&self, key: &str, read: impl FnOnce(&'a Value) -> Option<T>, default: T) -> T {
        match self.object.get(key).and_then(read) {
            Some(value) => value,
            None => {
                self.changed.set(true);
                default
            }
        }
    }

    fn bool(&self, key: &str, default: bool) -> bool {
        self.get(key, Value::as_bool, default)
    }

    fn int(&self, key: &str, default: i32) -> i32 {
        self.get(key, |v| v.as_i64().map(|n| n as i32).or_else(|| v.as_f64().map(|n| n as i32)), default)
    }

    fn float(&self, key: &str, default: f32) -> f32 {
        self.get(key, |v| v.as_f64().map(|n| n as f32), default)
    }

    fn string(&self, key: &str, default: &str) -> String {
        self.get(key, |v| v.as_str().map(str::to_owned), default.to_owned())
    }

    fn choice<T>(&self, key: &str, parse: fn(&str) -> Option<T>, default: T) -> T {
        self.get(key, |v| v.as_str().and_then(parse), default)
    }

    fn object<T>(
        &self,
        key: &str,
        read: fn(&Value, &std::cell::Cell<bool>) -> Result<T, Unreadable>,
        default: T,
    ) -> Result<T, Unreadable> {
        match self.object.get(key).filter(|v| v.is_object()) {
            Some(value) => read(value, self.changed),
            None => {
                self.changed.set(true);
                Ok(default)
            }
        }
    }

    fn list<T>(
        &self,
        key: &str,
        read: fn(&Value, &std::cell::Cell<bool>) -> Result<T, Unreadable>,
        default: Vec<T>,
    ) -> Result<Vec<T>, Unreadable> {
        match self.object.get(key).and_then(Value::as_array) {
            Some(values) => values.iter().filter(|v| v.is_object()).map(|v| read(v, self.changed)).collect(),
            None => {
                self.changed.set(true);
                Ok(default)
            }
        }
    }
}

fn read_sound(value: &Value, changed: &std::cell::Cell<bool>) -> Result<Sound, Unreadable> {
    let (r, _) = Reader::new(value, changed)?;
    let mut sound = Sound {
        version: 1,
        enabled: r.bool("enabled", true),
        id: r.string("id", DEFAULT_SOUND_ID),
        volume: r.float("volume", 1.0),
        pitch: r.float("pitch", 1.0),
    };
    if identifier(&sound.id).is_none() {
        return Err(Unreadable);
    }
    sound.validate();
    Ok(sound)
}

fn read_text_style(value: &Value, changed: &std::cell::Cell<bool>) -> Result<TextStyle, Unreadable> {
    let (r, _) = Reader::new(value, changed)?;
    let format = |key| r.choice(key, FormatMode::parse, FormatMode::Disabled);
    Ok(TextStyle {
        version: 2,
        do_color: r.bool("doColor", true),
        color: validate_color(r.int("color", DEFAULT_COLOR)),
        bold: format("bold"),
        italic: format("italic"),
        underlined: format("underlined"),
        strikethrough: format("strikethrough"),
        obfuscated: format("obfuscated"),
    })
}

fn read_style_target(value: &Value, changed: &std::cell::Cell<bool>) -> Result<StyleTarget, Unreadable> {
    let (r, _) = Reader::new(value, changed)?;
    Ok(StyleTarget {
        enabled: r.bool("enabled", false),
        string: r.string("string", ""),
        kind: r.choice("type", TargetType::parse, TargetType::Normal),
        ..StyleTarget::default()
    })
}

fn read_trigger(value: &Value, changed: &std::cell::Cell<bool>) -> Result<Trigger, Unreadable> {
    let (r, version) = Reader::new(value, changed)?;
    let mut t = Trigger::new("");
    t.enabled = r.bool("enabled", true);
    t.string = r.string("string", "");
    t.style_target = if version < 4 {
        let target = r.string("styleString", "");
        StyleTarget { enabled: true, string: target, ..StyleTarget::default() }
    } else {
        r.object("styleTarget", read_style_target, StyleTarget::default())?
    };
    t.kind = r.choice("type", TriggerType::parse, TriggerType::Normal);
    if version < 3 {
        let is_key = r.bool("isKey", false);
        let is_regex = r.bool("isRegex", false);
        t.kind = if is_key {
            TriggerType::Key
        } else if is_regex {
            TriggerType::Regex
        } else {
            TriggerType::Normal
        };
    }
    t.validate();
    Ok(t)
}

fn read_response(value: &Value, changed: &std::cell::Cell<bool>) -> Result<Response, Unreadable> {
    let (r, _) = Reader::new(value, changed)?;
    Ok(Response {
        version: 2,
        enabled: r.bool("enabled", true),
        string: r.string("string", ""),
        delay_ticks: r.int("delayTicks", 0).max(0),
        cooldown_ticks: r.int("cooldownTicks", 0),
        kind: r.choice("type", ResponseType::parse, ResponseType::Normal),
        cooldown: Default::default(),
    })
}

fn read_notification(value: &Value, changed: &std::cell::Cell<bool>) -> Result<Notification, Unreadable> {
    let (r, version) = Reader::new(value, changed)?;
    let mut n = Notification::blank(Sound::default(), TextStyle::default());
    n.enabled = r.bool("enabled", true);
    n.inclusion_enabled = r.bool("inclusionEnabled", true);
    n.exclusion_enabled = r.bool("exclusionEnabled", true);
    n.check_own_mode = r.choice("checkOwnMode", CheckOwnMode::parse, CheckOwnMode::Defer);
    n.cooldown = r.int("cooldown", 0);
    n.restart_cooldown_on_trigger = r.bool("restartCooldownOnTrigger", false);
    n.response_enabled = r.bool("responseEnabled", true);
    n.sound = r.object("sound", read_sound, Sound::default())?;
    n.text_style = r.object("textStyle", read_text_style, TextStyle::default())?;
    n.replacement_msg = r.string("replacementMsg", "");
    n.replacement_msg_enabled = r.bool("replacementMsgEnabled", false);
    n.status_bar_msg = r.string("statusBarMsg", "");
    n.status_bar_msg_enabled = r.bool("statusBarMsgEnabled", false);
    n.title_msg = r.string("titleMsg", "");
    n.title_msg_enabled = r.bool("titleMsgEnabled", false);
    n.subtitle_msg = r.string("subtitleMsg", "");
    n.subtitle_msg_enabled = r.bool("subtitleMsgEnabled", false);
    n.toast_msg = r.string("toastMsg", "");
    n.toast_msg_enabled = r.bool("toastMsgEnabled", false);
    n.typed_msg = r.string("typedMsg", "");
    n.typed_msg_enabled = r.bool("typedMsgEnabled", false);
    n.clipboard_msg = r.string("clipboardMsg", "");
    n.clipboard_msg_enabled = r.bool("clipboardMsgEnabled", false);
    n.sound_sync = r.bool("soundSync", true);
    n.delay = r.int("delay", 0);
    n.title_fade_in = r.int("titleFadeIn", 10);
    n.title_stay = r.int("titleStay", 70);
    n.title_fade_out = r.int("titleFadeOut", 20);
    n.status_bar_stay = r.int("statusBarStay", 60);
    n.toast_stay = r.int("toastStay", 100);
    n.triggers = r.list("triggers", read_trigger, Vec::new())?;
    n.inclusion_triggers = r.list("inclusionTriggers", read_trigger, Vec::new())?;
    n.exclusion_triggers = r.list("exclusionTriggers", read_trigger, Vec::new())?;
    n.responses = r.list("responses", read_response, Vec::new())?;
    if version < 8 {
        n.responses = r.list("responseMessages", read_response, Vec::new())?;
    }
    if version <= 3 {
        let mut total = 0;
        for response in &mut n.responses {
            response.delay_ticks -= total;
            total += response.delay_ticks;
        }
    }
    n.validate();
    Ok(n)
}

/// The config in the file's text, and whether any key was missing or of the wrong kind.
pub fn parse(text: &str) -> Option<(Config, bool)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let changed = std::cell::Cell::new(false);
    let read = || -> Result<Config, Unreadable> {
        let (r, _) = Reader::new(&value, &changed)?;
        let mut c = Config::default();
        c.debug_mode = r.choice("debugMode", DebugMode::parse, c.debug_mode);
        c.notif_mode = r.choice("notifMode", NotifMode::parse, c.notif_mode);
        c.restyle_mode = r.choice("restyleMode", RestyleMode::parse, c.restyle_mode);
        c.send_mode = r.choice("sendMode", SendMode::parse, c.send_mode);
        c.sound_source = r.choice("soundSource", SoundSource::parse, c.sound_source);
        c.default_color = r.int("defaultColor", DEFAULT_COLOR);
        c.default_sound = r.object("defaultSound", read_sound, Sound::default())?;
        c.detection_mode = r.choice("detectionMode", ChatDetectionMode::parse, c.detection_mode);
        c.action_bar_detection_mode =
            r.choice("actionBarDetectionMode", CommonDetectionMode::parse, c.action_bar_detection_mode);
        c.title_detection_mode = r.choice("titleDetectionMode", CommonDetectionMode::parse, c.title_detection_mode);
        c.subtitle_detection_mode =
            r.choice("subtitleDetectionMode", CommonDetectionMode::parse, c.subtitle_detection_mode);
        c.sender_detection_mode =
            r.choice("senderDetectionMode", SenderDetectionMode::parse, c.sender_detection_mode);
        c.check_own_messages = r.bool("checkOwnMessages", true);
        c.prefixes = r.get(
            "prefixes",
            |v| v.as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect()),
            c.prefixes.clone(),
        );
        c.notifications = r.list("notifications", read_notification, c.notifications.clone())?;
        c.validate();
        Ok(c)
    };
    read().ok().map(|c| (c, changed.get()))
}

// --- The live config ---------------------------------------------------------------------------

struct Live {
    config: Option<Config>,
    /// The text to write at the next client tick, when there is a host to write it.
    pending: Vec<(&'static str, String)>,
    reset: bool,
    loaded: bool,
}

static LIVE: Mutex<Live> =
    Mutex::new(Live { config: None, pending: Vec::new(), reset: false, loaded: false });

fn live() -> std::sync::MutexGuard<'static, Live> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Read or change the config; the defaults until `load` has run.
pub fn with<T>(f: impl FnOnce(&mut Config) -> T) -> T {
    f(live().config.get_or_insert_with(Config::default))
}

/// `Config.save`: validated, compiled and queued for writing.
pub fn save() {
    let mut live = live();
    // Never write over the user's file before it has been read.
    if !live.loaded {
        return;
    }
    let Some(config) = live.config.as_mut() else { return };
    config.validate();
    config.compile();
    let text = config.json();
    live.pending.push((FILE_NAME, text));
}

pub fn reset_and_save() {
    live().config = Some(Config::default());
    save();
}

/// The unreadable-file toast is due, once.
pub fn take_reset() -> bool {
    std::mem::take(&mut live().reset)
}

/// `Config.getAndSave` at start: read, back up what had to be changed, write.
/// `Config.reload`: what was changed since the last save is given up.
pub fn reload(host: &dyn ClientHost) {
    live().loaded = false;
    load(host);
}

pub fn load(host: &dyn ClientHost) {
    if live().loaded {
        return;
    }
    let files = host.config_files();
    let Ok(file) = ConfigPath::new(FILE_NAME) else { return };
    // Anything but "there is none" leaves the file alone, to be read on a later tick.
    let text = match files.read(&file) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(ConfigFileError::NotFound) => None,
        Err(_) => return,
    };
    let mut config = None;
    let mut backup = None;
    if let Some(text) = &text {
        match parse(text) {
            Some((read, changed)) => {
                config = Some(read);
                if changed {
                    backup = Some(OLD_FILE_NAME);
                }
            }
            None => {
                backup = Some(UNREADABLE_FILE_NAME);
                live().reset = true;
            }
        }
    }
    if let (Some(Ok(path)), Some(text)) = (backup.map(ConfigPath::new), &text) {
        let _ = files.write(&path, text.as_bytes());
    }
    {
        let mut live = live();
        live.config = Some(config.unwrap_or_default());
        live.loaded = true;
    }
    save();
    flush(host);
}

/// Write what `save` queued.
pub fn flush(host: &dyn ClientHost) {
    let pending = std::mem::take(&mut live().pending);
    for (name, text) in pending {
        if let Ok(path) = ConfigPath::new(name) {
            let _ = host.config_files().write(&path, text.as_bytes());
        }
    }
}
