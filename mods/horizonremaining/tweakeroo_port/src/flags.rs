//! The config, readable from anywhere (the injected game code included): the on/off flags as
//! atomics, the other values as a snapshot taken after every change.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};

use crate::malilib::config::ConfigFile;
use crate::malilib::options::{Kind, Opt};
use crate::options::*;

pub const CONFIG_PATH: &str = "config/tweakeroo.json";

static TWEAK_FLAGS: [AtomicBool; 89] = [const { AtomicBool::new(false) }; 89];
static DISABLE_FLAGS: [AtomicBool; 50] = [const { AtomicBool::new(false) }; 50];
static CONFIG: Mutex<Option<ConfigFile>> = Mutex::new(None);

#[derive(Clone)]
enum Value {
    Bool(bool),
    Int(i64),
    Double(f64),
    Str(Arc<str>),
    List(Arc<Vec<String>>),
    Color(u32),
}

static VALUES: RwLock<Option<HashMap<&'static str, Value>>> = RwLock::new(None);

/// `FeatureToggle.X.getBooleanValue()`.
pub fn tweak(i: usize) -> bool {
    TWEAK_FLAGS[i].load(Relaxed)
}

/// `Configs.Disable.X.getBooleanValue()`.
pub fn disabled(i: usize) -> bool {
    DISABLE_FLAGS[i].load(Relaxed)
}

/// Every option that holds a value.
pub fn values() -> impl Iterator<Item = &'static Opt> {
    GENERIC.iter().chain(&FIXES).chain(&LISTS).chain(&INTERNAL)
}

pub fn opt(name: &str) -> &'static Opt {
    values().chain(&HOTKEYS).chain(&TWEAKS).chain(&DISABLE).find(|o| o.name == name).unwrap_or_else(|| panic!("tweakeroo: no option {name}"))
}

/// The config, loaded on first use. `f` must not call into the game.
pub fn with<R>(f: impl FnOnce(&mut ConfigFile) -> R) -> R {
    let mut guard = CONFIG.lock().unwrap_or_else(|e| e.into_inner());
    let c = guard.get_or_insert_with(|| ConfigFile::load(CONFIG_PATH));
    f(c)
}

/// Takes the flags and values from the config again.
pub fn refresh() {
    let map = with(|c| {
        for (flag, o) in TWEAK_FLAGS.iter().zip(&TWEAKS) {
            flag.store(o.bool(c), Relaxed);
        }
        for (flag, o) in DISABLE_FLAGS.iter().zip(&DISABLE) {
            flag.store(o.bool(c), Relaxed);
        }
        values()
            .map(|o| {
                let v = match o.kind {
                    Kind::Bool(_) | Kind::Nested { .. } | Kind::Toggle { .. } => Value::Bool(o.bool(c)),
                    Kind::Int { .. } => Value::Int(o.int(c)),
                    Kind::Double { .. } => Value::Double(o.double(c)),
                    Kind::Color(_) => Value::Color(o.color(c)),
                    Kind::StringList(_) => Value::List(Arc::new(o.list(c))),
                    _ => Value::Str(o.string(c).into()),
                };
                (o.name, v)
            })
            .collect::<HashMap<_, _>>()
    });
    *VALUES.write().unwrap_or_else(|e| e.into_inner()) = Some(map);
}

fn value(name: &str) -> Option<Value> {
    VALUES.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(name).cloned()
}

pub fn bool(name: &str) -> bool {
    matches!(value(name), Some(Value::Bool(true)))
}

pub fn int(name: &str) -> i64 {
    match value(name) {
        Some(Value::Int(v)) => v,
        _ => 0,
    }
}

pub fn double(name: &str) -> f64 {
    match value(name) {
        Some(Value::Double(v)) => v,
        _ => 0.0,
    }
}

pub fn string(name: &str) -> Arc<str> {
    match value(name) {
        Some(Value::Str(v)) => v,
        _ => "".into(),
    }
}

pub fn list(name: &str) -> Arc<Vec<String>> {
    match value(name) {
        Some(Value::List(v)) => v,
        _ => Arc::default(),
    }
}

pub fn color(name: &str) -> u32 {
    match value(name) {
        Some(Value::Color(v)) => v,
        _ => 0,
    }
}

/// `config.setXValue(..)` from a hotkey or a scroll: clamped, saved and seen at once.
pub fn set(name: &str, text: &str) {
    let o = opt(name);
    with(|c| {
        o.set_text(c, text);
        c.save_if_dirty();
    });
    refresh();
}

pub fn set_tweak(i: usize, on: bool) {
    with(|c| {
        TWEAKS[i].set_bool(c, on);
        c.save_if_dirty();
    });
    refresh();
}

static MESSAGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `InfoUtils.printActionbarMessage`, shown at the next chance.
pub fn message(text: String) {
    MESSAGES.lock().unwrap_or_else(|e| e.into_inner()).push(text);
}

pub fn take_messages() -> Vec<String> {
    std::mem::take(&mut MESSAGES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The gamma the lightmap uses in place of the Brightness option (`FeatureCallbackGamma`).
pub fn gamma_override() -> Option<f32> {
    tweak(crate::options::tw::GAMMA_OVERRIDE).then(|| double("gammaOverrideValue") as f32)
}

/// `MixinPlayer_reachOverride`: the block (`entity` false) or entity reach in place of `original`.
pub fn reach(entity: bool, original: f64, singleplayer: bool) -> f64 {
    let (tweak_index, name, extra) = if entity {
        (crate::options::tw::ENTITY_REACH_OVERRIDE, "entityReachDistance", 3.0)
    } else {
        (crate::options::tw::BLOCK_REACH_OVERRIDE, "blockReachDistance", 1.0)
    };
    if !tweak(tweak_index) {
        return original;
    }
    let value = double(name);
    if singleplayer || value < original {
        value.clamp(0.0, 64.0 + extra)
    } else {
        // The Java allows a little more reach on servers too; here a server's own reach stays the limit.
        value.clamp(0.0, original)
    }
}

/// `MixinAbilities`: the flying speed set by `tweakFlySpeed`.
pub fn fly_speed() -> Option<f32> {
    tweak(crate::options::tw::FLY_SPEED).then(|| double(crate::keys::active_fly_speed()) as f32)
}

/// `MiscUtils.getChatBackgroundColor` over a line's own `0xAA000000`.
pub fn chat_background(original: u32) -> u32 {
    if !tweak(crate::options::tw::CHAT_BACKGROUND_COLOR) {
        return original;
    }
    let new = color("chatBackgroundColor") as u32;
    let alpha = (f64::from(new >> 24) / 255.0) * (f64::from(original >> 24) / 255.0) / 0.5 * 255.0;
    (new & 0x00FF_FFFF) | ((alpha as u32) << 24)
}

static CHAT_TEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn keep_chat_text(text: String) {
    if tweak(crate::options::tw::CHAT_PERSISTENT_TEXT) {
        *CHAT_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = text;
    }
}

pub fn kept_chat_text() -> Option<String> {
    let text = CHAT_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    (tweak(crate::options::tw::CHAT_PERSISTENT_TEXT) && !text.is_empty()).then_some(text)
}

static SIGN_TEXT: std::sync::Mutex<Option<[String; 4]>> = std::sync::Mutex::new(None);

/// `copyTextFromSign`.
pub fn copy_sign(lines: &[String; 4]) {
    if tweak(crate::options::tw::SIGN_COPY) {
        *SIGN_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(lines.clone());
    }
}

pub fn copied_sign() -> Option<[String; 4]> {
    let kept = SIGN_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    kept.filter(|_| tweak(crate::options::tw::SIGN_COPY))
}

/// A block position and the face it was mined from.
type Mined = ([i32; 3], [i32; 3]);
static MINING: std::sync::Mutex<Option<Mined>> = std::sync::Mutex::new(None);

pub fn breaking(target: Option<Mined>) {
    *MINING.lock().unwrap_or_else(|e| e.into_inner()) = target;
}

pub fn broken() -> Option<Mined> {
    MINING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

static SEEING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set while entities are being collected for drawing: the viewer's "spectator" answer then
/// follows `tweakRenderInvisibleEntities`.
pub fn seeing(on: bool) {
    SEEING.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn sees_invisible() -> bool {
    SEEING.load(std::sync::atomic::Ordering::Relaxed) && tweak(crate::options::tw::RENDER_INVISIBLE_ENTITIES)
}

static GROUNDED: AtomicBool = AtomicBool::new(true);

/// `LocalPlayer.onGround`, as the last tick left it (the mod API does not answer it for the local player).
pub fn set_grounded(on: bool) {
    GROUNDED.store(on, Relaxed);
}

pub fn grounded() -> bool {
    GROUNDED.load(Relaxed)
}

static REQUESTS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// A hotkey that needs the game itself: done at the next tick.
pub fn request(name: &'static str) {
    REQUESTS.lock().unwrap_or_else(|e| e.into_inner()).push(name);
}

pub fn take_requests() -> Vec<&'static str> {
    std::mem::take(&mut *REQUESTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `copySignText`: kept whether or not `tweakSignCopy` is on.
pub fn set_copied_sign(lines: [String; 4]) {
    *SIGN_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(lines);
}

/// The FOV the zoom started with, while it is on.
static ZOOM_STARTED: std::sync::Mutex<Option<f64>> = std::sync::Mutex::new(None);

/// `onZoomActivated` / `onZoomDeactivated`: with sensitivity adjusting on, a FOV scrolled while
/// zoomed goes back if `zoomResetFovOnActivate`.
pub fn zoom_active(on: bool) {
    let mut started = ZOOM_STARTED.lock().unwrap_or_else(|e| e.into_inner());
    if on && started.is_none() {
        *started = Some(double("zoomFov"));
    } else if !on && let Some(before) = started.take() {
        drop(started);
        if bool("zoomAdjustMouseSensitivity") && bool("zoomResetFovOnActivate") && before != double("zoomFov") {
            set("zoomFov", &before.to_string());
        }
    }
}

/// The player's own FOV setting (`options.fov`), as the last tick saw it.
static FOV_SETTING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(70);

pub fn set_fov_setting(fov: u32) {
    FOV_SETTING.store(fov, Relaxed);
}

/// `setMouseSensitivityForZoom`.
pub fn zoom_sensitivity(sensitivity: f64) -> f64 {
    let started = ZOOM_STARTED.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    let fov = double("zoomFov");
    let original = f64::from(FOV_SETTING.load(Relaxed));
    if started && bool("zoomAdjustMouseSensitivity") && fov < original {
        sensitivity.min(0.04 + (0.5 - 0.04) * (1.0 - (original - fov) / original))
    } else {
        sensitivity
    }
}

/// Pickup clicks (inventory slot, mouse button) for the next tick.
static CLICKS: std::sync::Mutex<Vec<(usize, i32)>> = std::sync::Mutex::new(Vec::new());

pub fn click_later(clicks: &[(usize, i32)]) {
    let mut queued = CLICKS.lock().unwrap_or_else(|e| e.into_inner());
    queued.clear();
    queued.extend_from_slice(clicks);
}

pub fn take_clicks() -> Vec<(usize, i32)> {
    std::mem::take(&mut *CLICKS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The GUI scale option as it was before a container screen took `customInventoryGuiScale`.
static GUI_SCALE_BEFORE: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

/// `MixinWindow`: with `tweakCustomInventoryScreenScale`, container screens have their own GUI
/// scale. Returns the value to set now.
pub fn inventory_gui_scale(container: bool, current: u32) -> Option<u32> {
    let want = (container && tweak(crate::options::tw::CUSTOM_INVENTORY_SCREEN_SCALE))
        .then(|| int("customInventoryGuiScale").max(0) as u32)
        .filter(|scale| *scale > 0);
    let mut before = GUI_SCALE_BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    match want {
        Some(scale) => {
            before.get_or_insert(current);
            (current != scale).then_some(scale)
        }
        None => before.take(),
    }
}

static DARKNESS_APPLIED: AtomicBool = AtomicBool::new(false);

/// `FeatureCallbackDarkness`: `tweakDarknessVisibility` puts the darkness pulse option at its
/// override value and puts it back after. Returns the value to set now.
pub fn darkness_scale(current: f64) -> Option<f64> {
    let on = tweak(crate::options::tw::DARKNESS_VISIBILITY);
    if on == DARKNESS_APPLIED.swap(on, Relaxed) {
        return None;
    }
    if !on {
        return Some(double("darknessScaleValueOriginal"));
    }
    if current <= 1.0 && current != double("darknessScaleOverrideValue") {
        set("darknessScaleValueOriginal", &current.to_string());
    }
    Some(double("darknessScaleOverrideValue"))
}
