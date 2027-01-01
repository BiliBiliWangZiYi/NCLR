//! Declared settings: a mod names typed settings while it sets up, the game keeps their values and
//! draws them on the mod's own page in Options > Mods, and the mod reads the current value back
//! through the handle it was given. NeoForge keeps the same shape in `ModConfigSpec`; Fabric API
//! has no equivalent. PlutoLib stores no values itself: the handle is owner-bound, so a mod can
//! only ever read or write its own settings, and the bridge keeps the game's values mirrored here.

use std::marker::PhantomData;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex};

use super::base::Event;

/// What a setting is, with its default.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingKind {
    /// On or off.
    Toggle {
        /// The value before the player changes it.
        default: bool,
    },
    /// One of `options`, by index; each option is a translation key.
    Choice {
        /// The options' translation keys, in the order the button cycles through them.
        options: Vec<String>,
        /// The index picked before the player changes it.
        default: usize,
    },
    /// A number from `min` to `max` in steps of `step`, drawn as a slider.
    Range {
        /// The smallest value.
        min: f64,
        /// The largest value.
        max: f64,
        /// The distance between two values the slider stops at.
        step: f64,
        /// The value before the player changes it.
        default: f64,
    },
    /// A colour, `0xRRGGBB`, without alpha.
    Color {
        /// The colour before the player changes it.
        default: u32,
    },
}

impl SettingKind {
    /// The value a setting of this kind starts with.
    pub fn default_value(&self) -> SettingValue {
        match self {
            SettingKind::Toggle { default } => SettingValue::Toggle(*default),
            SettingKind::Choice { default, .. } => SettingValue::Choice(*default),
            SettingKind::Range { default, .. } => SettingValue::Range(*default),
            SettingKind::Color { default } => SettingValue::Color(*default),
        }
    }

    /// Whether `value` is a value of this kind: the same variant, and inside the kind's bounds
    /// (a choice's index among its options, a range's number finite and inside `min..=max`,
    /// a colour without alpha bits).
    pub fn accepts(&self, value: SettingValue) -> bool {
        match (self, value) {
            (SettingKind::Toggle { .. }, SettingValue::Toggle(_)) => true,
            (SettingKind::Choice { options, .. }, SettingValue::Choice(index)) => index < options.len(),
            (SettingKind::Range { min, max, .. }, SettingValue::Range(v)) => v.is_finite() && (*min..=*max).contains(&v),
            (SettingKind::Color { .. }, SettingValue::Color(rgb)) => rgb <= 0xFF_FFFF,
            _ => false,
        }
    }
}

/// A setting's value, as the game keeps it and the mod reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingValue {
    /// A toggle's state.
    Toggle(bool),
    /// A choice's index.
    Choice(usize),
    /// A range's number.
    Range(f64),
    /// A colour, `0xRRGGBB`.
    Color(u32),
}

impl SettingValue {
    /// The state, when this is a toggle's value.
    pub fn as_bool(self) -> Option<bool> {
        match self {
            SettingValue::Toggle(on) => Some(on),
            _ => None,
        }
    }

    /// The index, when this is a choice's value.
    pub fn as_index(self) -> Option<usize> {
        match self {
            SettingValue::Choice(index) => Some(index),
            _ => None,
        }
    }

    /// The number, when this is a range's value.
    pub fn as_number(self) -> Option<f64> {
        match self {
            SettingValue::Range(v) => Some(v),
            _ => None,
        }
    }

    /// The colour, when this is a colour's value.
    pub fn as_color(self) -> Option<u32> {
        match self {
            SettingValue::Color(rgb) => Some(rgb),
            _ => None,
        }
    }
}

/// Why a setting was refused at registration. A spec the game would refuse is still recorded
/// here; [`SettingSpec::check`] names the reason, and the bridge reports the host's refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingError {
    /// The key is empty, too long, starts with `.` or holds a character outside
    /// `a-z`, `0-9`, `_`, `-` and `.`.
    InvalidKey(String),
    /// The mod registered a setting with this key already.
    Duplicate(String),
    /// The label, or an option of a choice, is empty.
    EmptyLabel,
    /// A choice has no options, or its default is not one of them.
    InvalidChoice,
    /// A range's `min` is not below its `max`, or a bound is not finite.
    EmptyRange,
    /// A range's `step` is zero, negative, not finite or wider than the range.
    InvalidStep,
    /// A range's default is outside `min..=max`.
    DefaultOutOfRange,
    /// A colour holds alpha or more than 24 bits.
    ColorAlpha,
}

impl std::fmt::Display for SettingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidKey(key) => write!(f, "invalid setting key {key:?}"),
            Self::Duplicate(key) => write!(f, "setting {key:?} is registered twice"),
            Self::EmptyLabel => f.write_str("a setting's label or option is empty"),
            Self::InvalidChoice => f.write_str("a choice needs options and a default among them"),
            Self::EmptyRange => f.write_str("a range needs finite bounds with min below max"),
            Self::InvalidStep => f.write_str("a range's step must be above zero and fit in it"),
            Self::DefaultOutOfRange => f.write_str("a range's default is outside min..=max"),
            Self::ColorAlpha => f.write_str("a colour is 0xRRGGBB, without alpha"),
        }
    }
}

impl std::error::Error for SettingError {}

/// Longest setting key, in bytes.
pub const SETTING_KEY_MAX: usize = 64;

/// A setting a mod declares: its key (unique within the mod), the translation keys of its label
/// and tooltip, and what it is. PlutoLib builds these from the `register_*` calls; read them
/// back with a `SettingSpec` only in tooling.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingSpec {
    /// The mod that declared the setting.
    pub mod_id: String,
    /// The setting's key within its mod (`show_transit_items`).
    pub key: String,
    /// The translation key of the label its row shows.
    pub label: String,
    /// The translation key of the tooltip its row shows, if any.
    pub tooltip: Option<String>,
    /// What it is, with its default.
    pub kind: SettingKind,
}

impl SettingSpec {
    /// The value the setting starts with.
    pub fn default_value(&self) -> SettingValue {
        self.kind.default_value()
    }

    /// Whether the game takes this spec: the key's form, a label, and a kind whose default fits.
    pub fn check(&self) -> Result<(), SettingError> {
        let key_ok = !self.key.is_empty()
            && self.key.len() <= SETTING_KEY_MAX
            && !self.key.starts_with('.')
            && self.key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-' || b == b'.');
        if !key_ok {
            return Err(SettingError::InvalidKey(self.key.clone()));
        }
        if self.label.is_empty() {
            return Err(SettingError::EmptyLabel);
        }
        match &self.kind {
            SettingKind::Toggle { .. } => Ok(()),
            SettingKind::Choice { options, default } => {
                if options.iter().any(String::is_empty) {
                    Err(SettingError::EmptyLabel)
                } else if options.is_empty() || *default >= options.len() {
                    Err(SettingError::InvalidChoice)
                } else {
                    Ok(())
                }
            }
            SettingKind::Range { min, max, step, default } => {
                if !(min.is_finite() && max.is_finite() && min < max) {
                    Err(SettingError::EmptyRange)
                } else if !(step.is_finite() && *step > 0.0 && *step <= max - min) {
                    Err(SettingError::InvalidStep)
                } else if !(*min..=*max).contains(default) {
                    Err(SettingError::DefaultOutOfRange)
                } else {
                    Ok(())
                }
            }
            SettingKind::Color { default } if *default > 0xFF_FFFF => Err(SettingError::ColorAlpha),
            SettingKind::Color { .. } => Ok(()),
        }
    }
}

/// The Rust type a setting's value is read and written as. Implemented for `bool` (toggle),
/// `usize` (choice), `f64` (range) and `u32` (colour).
pub trait SettingValueOf: Copy {
    /// The value as this type, when it is one.
    fn from_value(value: SettingValue) -> Option<Self>;
    /// This type as a setting value.
    fn into_value(self) -> SettingValue;
    /// The answer for a handle nobody registered in this process.
    fn zero() -> Self;
}

impl SettingValueOf for bool {
    fn from_value(value: SettingValue) -> Option<Self> {
        value.as_bool()
    }
    fn into_value(self) -> SettingValue {
        SettingValue::Toggle(self)
    }
    fn zero() -> Self {
        false
    }
}

impl SettingValueOf for usize {
    fn from_value(value: SettingValue) -> Option<Self> {
        value.as_index()
    }
    fn into_value(self) -> SettingValue {
        SettingValue::Choice(self)
    }
    fn zero() -> Self {
        0
    }
}

impl SettingValueOf for f64 {
    fn from_value(value: SettingValue) -> Option<Self> {
        value.as_number()
    }
    fn into_value(self) -> SettingValue {
        SettingValue::Range(self)
    }
    fn zero() -> Self {
        0.0
    }
}

impl SettingValueOf for u32 {
    fn from_value(value: SettingValue) -> Option<Self> {
        value.as_color()
    }
    fn into_value(self) -> SettingValue {
        SettingValue::Color(self)
    }
    fn zero() -> Self {
        0
    }
}

/// An owner-bound handle to a declared setting, handed back by
/// [`SettingBuilder::done`]. It names its mod and key and nothing else, so it can be stored
/// anywhere and can never reach another mod's setting.
pub struct Setting<T> {
    mod_id: String,
    key: String,
    marker: PhantomData<fn() -> T>,
}

impl<T> Setting<T> {
    fn new(mod_id: String, key: String) -> Self {
        Setting { mod_id, key, marker: PhantomData }
    }

    /// The mod that declared the setting.
    pub fn mod_id(&self) -> &str {
        &self.mod_id
    }

    /// The setting's key within its mod.
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl<T> Clone for Setting<T> {
    fn clone(&self) -> Self {
        Setting::new(self.mod_id.clone(), self.key.clone())
    }
}

impl<T> std::fmt::Debug for Setting<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Setting").field("mod_id", &self.mod_id).field("key", &self.key).finish()
    }
}

/// A setting being declared, from one of the `Settings::register_*` calls. The label defaults
/// to `<mod_id>.setting.<key>` and the tooltip to none; override either, then [`done`](Self::done).
pub struct SettingBuilder<T> {
    mod_id: String,
    key: String,
    label: Option<String>,
    tooltip: Option<String>,
    kind: SettingKind,
    marker: PhantomData<fn() -> T>,
}

impl<T> SettingBuilder<T> {
    fn new(mod_id: String, key: String, kind: SettingKind) -> Self {
        SettingBuilder { mod_id, key, label: None, tooltip: None, kind, marker: PhantomData }
    }

    /// The translation key of the label the row shows, instead of `<mod_id>.setting.<key>`.
    pub fn label(mut self, label: &str) -> Self {
        self.label = Some(label.to_owned());
        self
    }

    /// The translation key of the tooltip the row shows.
    pub fn tooltip(mut self, tooltip: &str) -> Self {
        self.tooltip = Some(tooltip.to_owned());
        self
    }

    /// Declares the setting and returns its handle. Declaring the same key twice keeps the
    /// first declaration; the handle names the same setting either way.
    pub fn done(self) -> Setting<T> {
        let label = self.label.unwrap_or_else(|| format!("{}.setting.{}", self.mod_id, self.key));
        let spec = SettingSpec { mod_id: self.mod_id.clone(), key: self.key.clone(), label, tooltip: self.tooltip, kind: self.kind };
        declare(spec);
        Setting::new(self.mod_id, self.key)
    }
}

/// What [`ConfigScreenFactory`] is told when the player presses Config for its mod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigScreenContext {
    /// The mod whose Config button was pressed.
    pub mod_id: String,
}

/// A mod's own config screen opener, for settings that do not fit rows and sliders: the game
/// calls it when Config is pressed for the mod, and returning `true` opens the mod's screen
/// (drawn through the screen API) over the Mods screen; closing it returns there with the mod
/// still selected. Returning `false` keeps the Mods screen.
pub type ConfigScreenFactory = Arc<dyn Fn(&ConfigScreenContext) -> bool + Send + Sync>;

/// A setting's new value, as [`SettingsEvents::CHANGED`] reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingChange {
    /// The mod that owns the setting.
    pub mod_id: String,
    /// The setting's key within its mod.
    pub key: String,
    /// The value it holds now.
    pub value: SettingValue,
}

/// Setting events. Every mod hears every change, so a callback checks `change.mod_id`.
pub struct SettingsEvents;

static CHANGED: Event<SettingChange, ()> = Event::void();

impl SettingsEvents {
    /// A setting's value changed: the player flipped it on the mod's page, a mod wrote it
    /// through [`Settings::set`], or the game reloaded its settings. Drop cached state that
    /// was derived from the old value here.
    pub const CHANGED: &'static Event<SettingChange, ()> = &CHANGED;
}

/// A mod's settings facade: declare through it in the register phase, read and write through
/// it anywhere. Cheap to make; `Settings::new("pipes")` is the whole setup.
#[derive(Clone, Debug)]
pub struct Settings {
    mod_id: String,
}

impl Settings {
    /// The facade for one mod's settings. Every handle it hands out and every read or write
    /// through it stays inside that mod's own settings.
    pub fn new(mod_id: &str) -> Settings {
        Settings { mod_id: mod_id.to_owned() }
    }

    /// The mod this facade speaks for.
    pub fn mod_id(&self) -> &str {
        &self.mod_id
    }

    /// Declares an on/off setting, `default` before the player changes it.
    pub fn register_bool(&self, key: &str, default: bool) -> SettingBuilder<bool> {
        SettingBuilder::new(self.mod_id.clone(), key.to_owned(), SettingKind::Toggle { default })
    }

    /// Declares a setting that is one of `options` (translation keys, in the order the button
    /// cycles through them), picked by index; `default` is an index among them.
    pub fn register_choice(&self, key: &str, options: &[&str], default: usize) -> SettingBuilder<usize> {
        let options = options.iter().map(|option| option.to_string()).collect();
        SettingBuilder::new(self.mod_id.clone(), key.to_owned(), SettingKind::Choice { options, default })
    }

    /// Declares a number setting drawn as a slider over `range`, stopping every `step`;
    /// `default` is inside the range.
    pub fn register_range(&self, key: &str, range: RangeInclusive<f64>, step: f64, default: f64) -> SettingBuilder<f64> {
        let (min, max) = (*range.start(), *range.end());
        SettingBuilder::new(self.mod_id.clone(), key.to_owned(), SettingKind::Range { min, max, step, default })
    }

    /// Declares a colour setting, `0xRRGGBB` without alpha.
    pub fn register_color(&self, key: &str, default: u32) -> SettingBuilder<u32> {
        SettingBuilder::new(self.mod_id.clone(), key.to_owned(), SettingKind::Color { default })
    }

    /// The setting's current value: the game's, as the bridge mirrors it, or the declared
    /// default before the bridge has reported one. A handle this facade did not declare (or
    /// nobody declared in this process) reads as the type's zero.
    pub fn get<T: SettingValueOf>(&self, setting: &Setting<T>) -> T {
        if setting.mod_id != self.mod_id {
            return T::zero();
        }
        let entries = STORE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(entry) = entries.iter().find(|entry| entry.spec.mod_id == setting.mod_id && entry.spec.key == setting.key) else {
            return T::zero();
        };
        let value = entry.current.unwrap_or_else(|| entry.spec.default_value());
        T::from_value(value).or_else(|| T::from_value(entry.spec.default_value())).unwrap_or_else(T::zero)
    }

    /// Writes the setting: the value lands here at once (and [`SettingsEvents::CHANGED`]
    /// fires), and the bridge publishes it to the game at the next moment a host is lent.
    /// Returns `false` — and changes nothing — for another mod's handle, an undeclared
    /// handle, or a value outside the setting's bounds.
    pub fn set<T: SettingValueOf>(&self, setting: &Setting<T>, value: T) -> bool {
        if setting.mod_id != self.mod_id {
            return false;
        }
        let value = value.into_value();
        {
            let mut entries = STORE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(entry) = entries.iter_mut().find(|entry| entry.spec.mod_id == setting.mod_id && entry.spec.key == setting.key) else {
                return false;
            };
            if !entry.spec.kind.accepts(value) {
                return false;
            }
            entry.current = Some(value);
        }
        let change = SettingChange { mod_id: setting.mod_id.clone(), key: setting.key.clone(), value };
        if let Ok(mut pending) = PENDING.lock() {
            pending.push(change.clone());
        }
        CHANGED.invoke(&change);
        true
    }

    /// Gives the mod its own config screen: the game calls `factory` when Config is pressed
    /// for this mod, instead of drawing the settings page. One screen per mod; a second
    /// registration replaces the first. Tier 1 declarations stay the default choice — reach
    /// for this only when rows and sliders do not fit.
    pub fn register_screen<F>(&self, factory: F)
    where
        F: Fn(&ConfigScreenContext) -> bool + Send + Sync + 'static,
    {
        let factory: ConfigScreenFactory = Arc::new(factory);
        if let Ok(mut screens) = SCREENS.lock() {
            screens.retain(|(owner, _)| *owner != self.mod_id);
            screens.push((self.mod_id.clone(), factory));
        }
    }
}

struct Entry {
    spec: SettingSpec,
    current: Option<SettingValue>,
}

static STORE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static SCREENS: Mutex<Vec<(String, ConfigScreenFactory)>> = Mutex::new(Vec::new());
static PENDING: Mutex<Vec<SettingChange>> = Mutex::new(Vec::new());

fn declare(spec: SettingSpec) {
    if let Ok(mut entries) = STORE.lock() {
        if entries.iter().any(|entry| entry.spec.mod_id == spec.mod_id && entry.spec.key == spec.key) {
            return;
        }
        entries.push(Entry { spec, current: None });
    }
}

/// Everything declared so far, in declaration order (read by the bridge when it registers
/// the settings with the game).
pub(crate) fn registered() -> Vec<SettingSpec> {
    STORE.lock().map(|entries| entries.iter().map(|entry| entry.spec.clone()).collect()).unwrap_or_default()
}

/// The declared settings of one mod, in declaration order.
pub(crate) fn registered_for(mod_id: &str) -> Vec<SettingSpec> {
    registered().into_iter().filter(|spec| spec.mod_id == mod_id).collect()
}

/// A setting's declared default, when it is declared (the bridge's fallback
/// for a host value of a kind this version does not know).
pub(crate) fn default_value_of(mod_id: &str, key: &str) -> Option<SettingValue> {
    STORE.lock().ok()?.iter().find(|entry| entry.spec.mod_id == mod_id && entry.spec.key == key).map(|entry| entry.spec.default_value())
}

/// The config screen factories declared so far.
pub(crate) fn registered_screens() -> Vec<(String, ConfigScreenFactory)> {
    SCREENS.lock().map(|screens| screens.clone()).unwrap_or_default()
}

/// The config screen factory declared by one mod, if any.
pub(crate) fn registered_screen_for(mod_id: &str) -> Option<ConfigScreenFactory> {
    SCREENS.lock().ok()?.iter().find(|(owner, _)| owner == mod_id).map(|(_, factory)| factory.clone())
}

/// Writes mods made through [`Settings::set`] that the bridge has not published to the game
/// yet. The bridge drains this whenever a host that can write is lent, then the game's own
/// change notice reports the value back through [`host_value`].
pub(crate) fn take_pending_writes() -> Vec<SettingChange> {
    PENDING.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default()
}

/// The bridge reports a value the game holds for a setting. With `announce` the value is a
/// change (the game's screen, a typed write, a reload) and [`SettingsEvents::CHANGED`] fires;
/// without it the value only fills a setting nobody has reported yet, silently — the seeding
/// a bridge does when a session starts. Values the setting's kind does not accept are ignored.
pub(crate) fn host_value(mod_id: &str, key: &str, value: SettingValue, announce: bool) {
    let change = {
        let Ok(mut entries) = STORE.lock() else { return };
        let Some(entry) = entries.iter_mut().find(|entry| entry.spec.mod_id == mod_id && entry.spec.key == key) else { return };
        if !entry.spec.kind.accepts(value) {
            return;
        }
        if !announce && entry.current.is_some() {
            return;
        }
        entry.current = Some(value);
        SettingChange { mod_id: mod_id.to_owned(), key: key.to_owned(), value }
    };
    if announce {
        CHANGED.invoke(&change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn declared_settings_read_as_their_defaults_and_carry_the_conventional_label() {
        let settings = Settings::new("settings_test_a");
        let show = settings.register_bool("show_widgets", true).done();
        let mode = settings.register_choice("mode", &["settings_test_a.mode.a", "settings_test_a.mode.b"], 1).done();
        let speed = settings.register_range("speed", 0.5..=4.0, 0.5, 1.5).done();
        let tint = settings.register_color("tint", 0x33_66CC).done();

        assert!(settings.get(&show));
        assert_eq!(settings.get(&mode), 1);
        assert_eq!(settings.get(&speed), 1.5);
        assert_eq!(settings.get(&tint), 0x33_66CC);

        let specs = registered_for("settings_test_a");
        assert_eq!(specs.len(), 4);
        assert_eq!(specs[0].label, "settings_test_a.setting.show_widgets");
        assert_eq!(specs[0].tooltip, None);
        assert!(specs.iter().all(|spec| spec.check().is_ok()));
    }

    #[test]
    fn labels_and_tooltips_override_and_handles_stay_with_their_mod() {
        let settings = Settings::new("settings_test_b");
        let other = Settings::new("settings_test_c");
        let volume = settings.register_range("volume", 0.0..=1.0, 0.25, 0.5).label("custom.volume").tooltip("custom.volume.tip").done();
        let specs = registered_for("settings_test_b");
        assert_eq!(specs[0].label, "custom.volume");
        assert_eq!(specs[0].tooltip.as_deref(), Some("custom.volume.tip"));

        // Another mod's facade reads the type's zero and cannot write, in either direction.
        assert_eq!(other.get(&volume), 0.0);
        assert!(!other.set(&volume, 0.75));
        assert_eq!(settings.get(&volume), 0.5);
    }

    #[test]
    fn set_writes_through_and_changed_fires_and_out_of_bounds_writes_are_refused() {
        let settings = Settings::new("settings_test_d");
        let level = settings.register_range("level", 0.0..=10.0, 1.0, 2.0).done();
        let heard = Arc::new(AtomicUsize::new(0));
        let sink = heard.clone();
        SettingsEvents::CHANGED.register(move |change| {
            if change.mod_id == "settings_test_d" {
                sink.fetch_add(1, Ordering::Relaxed);
            }
        });

        assert!(settings.set(&level, 7.0));
        assert_eq!(settings.get(&level), 7.0);
        assert_eq!(heard.load(Ordering::Relaxed), 1);
        let pending = take_pending_writes();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].value, SettingValue::Range(7.0));
        assert!(take_pending_writes().is_empty(), "the bridge drains the queue once");

        assert!(!settings.set(&level, 11.0), "outside the range");
        assert!(!settings.set(&level, f64::NAN), "not a number the slider can hold");
        assert_eq!(settings.get(&level), 7.0);
        assert_eq!(heard.load(Ordering::Relaxed), 1, "refused writes fire nothing");
    }

    #[test]
    fn host_values_announce_changes_and_seeding_only_fills() {
        let settings = Settings::new("settings_test_e");
        let on = settings.register_bool("on", true).done();
        let heard = Arc::new(AtomicUsize::new(0));
        let sink = heard.clone();
        SettingsEvents::CHANGED.register(move |change| {
            if change.mod_id == "settings_test_e" {
                sink.fetch_add(1, Ordering::Relaxed);
            }
        });

        host_value("settings_test_e", "on", SettingValue::Toggle(false), false);
        assert!(!settings.get(&on), "a seeded value is the game's persisted one");
        assert_eq!(heard.load(Ordering::Relaxed), 0, "seeding is silent");

        host_value("settings_test_e", "on", SettingValue::Toggle(true), false);
        assert!(!settings.get(&on), "seeding never overwrites a reported value");

        host_value("settings_test_e", "on", SettingValue::Toggle(true), true);
        assert!(settings.get(&on));
        assert_eq!(heard.load(Ordering::Relaxed), 1);

        host_value("settings_test_e", "on", SettingValue::Choice(0), true);
        assert!(settings.get(&on), "a value of the wrong kind is ignored");
        assert_eq!(heard.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_spec_that_cannot_work_is_refused_by_check_with_its_reason() {
        let spec = |kind| SettingSpec { mod_id: "m".into(), key: "k".into(), label: "l".into(), tooltip: None, kind };
        assert_eq!(spec(SettingKind::Range { min: 1.0, max: 1.0, step: 0.1, default: 1.0 }).check(), Err(SettingError::EmptyRange));
        assert_eq!(spec(SettingKind::Range { min: 0.0, max: 1.0, step: 0.0, default: 0.5 }).check(), Err(SettingError::InvalidStep));
        assert_eq!(spec(SettingKind::Range { min: 0.0, max: 1.0, step: 0.1, default: 1.5 }).check(), Err(SettingError::DefaultOutOfRange));
        assert_eq!(spec(SettingKind::Choice { options: vec![], default: 0 }).check(), Err(SettingError::InvalidChoice));
        assert_eq!(spec(SettingKind::Choice { options: vec!["a".into()], default: 1 }).check(), Err(SettingError::InvalidChoice));
        assert_eq!(spec(SettingKind::Color { default: 0xFF00_0000 }).check(), Err(SettingError::ColorAlpha));
        assert_eq!(spec(SettingKind::Toggle { default: true }).check(), Ok(()));

        let bad_key = SettingSpec { key: "Bad Key".into(), ..spec(SettingKind::Toggle { default: true }) };
        assert_eq!(bad_key.check(), Err(SettingError::InvalidKey("Bad Key".into())));
    }

    #[test]
    fn screens_register_per_mod_and_a_second_replaces_the_first() {
        let settings = Settings::new("settings_test_f");
        settings.register_screen(|_| false);
        settings.register_screen(|_| true);
        let factory = registered_screen_for("settings_test_f").expect("a factory is kept");
        assert!(factory(&ConfigScreenContext { mod_id: "settings_test_f".into() }), "the second factory wins");
        assert!(registered_screen_for("settings_test_g").is_none());
    }
}
