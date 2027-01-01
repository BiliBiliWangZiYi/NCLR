//! The options, readable from the injected game code: a snapshot taken after every change.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};

use crate::malilib::config::ConfigFile;
use crate::malilib::options::Kind;
use crate::options::OPTIONS;

#[derive(Clone)]
enum Value {
    Bool(bool),
    Number(f64),
    Str(Arc<str>),
    List(Arc<Vec<String>>),
}

struct Entry {
    value: Value,
    modified: bool,
}

static VALUES: RwLock<Option<HashMap<&'static str, Entry>>> = RwLock::new(None);

/// Asked for every block entity of a frame, so not looked up by name.
pub static MOVING_PISTON: AtomicBool = AtomicBool::new(false);
pub static POTION_GLINT: AtomicBool = AtomicBool::new(false);

/// Takes the values from the config again.
pub fn refresh(c: &ConfigFile) {
    let map: HashMap<&'static str, Entry> = OPTIONS
        .iter()
        .map(|o| {
            let value = match o.kind {
                Kind::Bool(_) | Kind::Nested { .. } | Kind::Toggle { .. } => Value::Bool(o.bool(c)),
                Kind::Int { .. } => Value::Number(o.int(c) as f64),
                Kind::Double { .. } => Value::Number(o.double(c)),
                Kind::StringList(_) => Value::List(Arc::new(o.list(c))),
                _ => Value::Str(o.string(c).into()),
            };
            (o.name, Entry { value, modified: o.modified(c) })
        })
        .collect();
    *VALUES.write().unwrap_or_else(|e| e.into_inner()) = Some(map);
    MOVING_PISTON.store(on("movingPistonBlockSelectable"), Relaxed);
    POTION_GLINT.store(on("potionItemShouldHaveEnchantmentGlint"), Relaxed);
}

fn with<R>(name: &str, f: impl FnOnce(&Entry) -> R) -> Option<R> {
    VALUES.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(name).map(f)
}

/// `getBooleanValue()`.
pub fn on(name: &str) -> bool {
    with(name, |e| matches!(e.value, Value::Bool(true))).unwrap_or(false)
}

/// `getIntegerValue()` and `getDoubleValue()`.
pub fn number(name: &str) -> f64 {
    with(name, |e| if let Value::Number(n) = e.value { n } else { 0.0 }).unwrap_or(0.0)
}

/// The value of an option whose tweak acts only when `isModified()`.
pub fn modified(name: &str) -> Option<f64> {
    with(name, |e| match e.value {
        Value::Number(n) if e.modified => Some(n),
        _ => None,
    })
    .flatten()
}

pub fn string(name: &str) -> Arc<str> {
    with(name, |e| if let Value::Str(s) = &e.value { Some(s.clone()) } else { None }).flatten().unwrap_or_else(|| "".into())
}

pub fn list(name: &str) -> Arc<Vec<String>> {
    with(name, |e| if let Value::List(l) = &e.value { Some(l.clone()) } else { None }).flatten().unwrap_or_default()
}

/// What the injected code asks the mod to say or do on the client's next tick.
static MESSAGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `InfoUtils.printActionbarMessage`.
pub fn message(text: String) {
    MESSAGES.lock().unwrap_or_else(|e| e.into_inner()).push(text);
}

pub fn take_messages() -> Vec<String> {
    std::mem::take(&mut *MESSAGES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `TimedCounter` of `BlockEventThrottler`: the game tick and the block events played in it.
static BLOCK_EVENTS: Mutex<(i64, i64)> = Mutex::new((-1, 0));

/// Whether `BlockEventThrottler.throttle` cancels a block event.
pub fn throttle_block_event(block: &str, time: i64, distance_sqr: f64) -> bool {
    if !on("blockEventThrottler") || !list("blockEventThrottlerTargetBlocks").iter().any(|b| b == block) {
        return false;
    }
    let mut counter = BLOCK_EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    if counter.0 != time {
        *counter = (time, 0);
    }
    counter.1 += 1;
    if counter.1 <= number("blockEventThrottlerThreshold") as i64 {
        return false;
    }
    let range = number("blockEventThrottlerWhitelistRange");
    distance_sqr >= range * range
}

/// A number in 0..1.
pub fn random() -> f64 {
    static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut x = SEED.load(Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    SEED.store(x, Relaxed);
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// The hotkeys held down now, by option name (`isKeybindHeld`).
static HELD: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

pub fn held(name: &str) -> bool {
    HELD.read().unwrap_or_else(|e| e.into_inner()).contains(&name)
}

pub fn set_held(names: Vec<&'static str>) {
    *HELD.write().unwrap_or_else(|e| e.into_inner()) = names;
}

/// The sign clicks and placements remembered for at most 10 seconds (`SignEditRejectionTracker`,
/// `SignPlacementTracker`).
pub struct Tracker(Mutex<Vec<([i32; 3], bool, std::time::Instant)>>);

pub static REJECTED_SIGNS: Tracker = Tracker(Mutex::new(Vec::new()));
pub static PLACED_SIGNS: Tracker = Tracker(Mutex::new(Vec::new()));

impl Tracker {
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<([i32; 3], bool, std::time::Instant)>> {
        let mut list = self.0.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|e| e.2.elapsed().as_secs() < 10);
        list
    }

    pub fn record(&self, pos: [i32; 3], front: bool) {
        let mut list = self.list();
        if list.len() >= 64 {
            list.remove(0);
        }
        list.push((pos, front, std::time::Instant::now()));
    }

    pub fn consume(&self, pos: [i32; 3], front: bool) -> bool {
        let mut list = self.list();
        let at = list.iter().position(|e| e.0 == pos && e.1 == front);
        at.map(|i| list.remove(i)).is_some()
    }

    pub fn clear(&self) {
        self.list().clear();
    }
}

/// The hotkeys whose work is the game's own, for its next tick.
static ACTIONS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

pub fn act(name: &'static str) {
    ACTIONS.lock().unwrap_or_else(|e| e.into_inner()).push(name);
}

pub fn take_actions() -> Vec<&'static str> {
    std::mem::take(&mut *ACTIONS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `SafeAfkHelper`: when the player was hurt last, and the health the server gave last.
pub struct Hurt(Mutex<(Option<std::time::Instant>, f32)>);

pub static HURT: Hurt = Hurt(Mutex::new((None, 0.0)));

impl Hurt {
    fn lock(&self) -> std::sync::MutexGuard<'_, (Option<std::time::Instant>, f32)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn record(&self) {
        self.lock().0 = Some(std::time::Instant::now());
    }

    pub fn reset(&self) {
        self.lock().0 = None;
    }

    pub fn recent(&self) -> bool {
        self.lock().0.is_some_and(|t| t.elapsed().as_secs() < 15)
    }

    pub fn health_changed(&self, health: f32) -> bool {
        std::mem::replace(&mut self.lock().1, health) != health
    }
}

static ROCKET: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// `updateCooldownOnUse`.
pub fn rocket_used() {
    *ROCKET.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

/// Seconds since the last rocket was used.
pub fn since_rocket() -> f64 {
    ROCKET.lock().unwrap_or_else(|e| e.into_inner()).map_or(f64::INFINITY, |t| t.elapsed().as_secs_f64())
}

/// Commands (whole, cut) of the info view and their text with argument colours, once the game has parsed them.
static COMMANDS: Mutex<Vec<((String, String), Option<String>)>> = Mutex::new(Vec::new());

/// `CommandSuggestions.formatText` of `cut`, the start of `command`; none until the next tick.
pub fn highlighted(command: &str, cut: &str) -> Option<String> {
    let mut all = COMMANDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, done)) = all.iter().find(|((a, b), _)| a == command && b == cut) {
        return done.clone();
    }
    if all.len() >= 256 {
        all.clear();
    }
    all.push(((command.into(), cut.into()), None));
    None
}

/// Has `format` colour what is asked for.
pub fn highlight(format: impl Fn(&str, &str) -> String) {
    for ((command, cut), done) in COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut() {
        if done.is_none() {
            *done = Some(format(command, cut));
        }
    }
}

/// A new world has its own commands.
pub fn forget_commands() {
    COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

// ---- flyDrag, disableCreativeFlyLandingExitFlying

static FLYING: Mutex<Option<(bool, i32)>> = Mutex::new(None);
pub fn set_flying(state: Option<(bool, i32)>) {
    *FLYING.lock().unwrap() = state;
}
pub fn take_flying() -> Option<(bool, i32)> {
    FLYING.lock().unwrap().take()
}

// ---- disablePistonBlockBreakingParticle

thread_local!(static PISTON_BROKE: std::cell::RefCell<Vec<[i32; 3]>> = const { std::cell::RefCell::new(Vec::new()) });
pub fn piston_broke(blocks: impl Iterator<Item = [i32; 3]>) {
    PISTON_BROKE.with_borrow_mut(|b| b.extend(blocks));
}
pub fn take_piston_broken() -> Vec<[i32; 3]> {
    PISTON_BROKE.take()
}

// ---- serverMsptMetricsStatistic

/// `MetricsStatistic`: every `len` samples of its parent become one of its own.
struct Statistic {
    max: bool,
    len: usize,
    buffer: Vec<[i64; 4]>,
    samples: std::collections::VecDeque<[i64; 4]>,
}

impl Statistic {
    const fn new(max: bool, len: usize) -> Self {
        Self { max, len, buffer: Vec::new(), samples: std::collections::VecDeque::new() }
    }
    fn add(&mut self, sample: [i64; 4]) -> Option<[i64; 4]> {
        self.buffer.push(sample);
        if self.buffer.len() < self.len {
            return None;
        }
        let out = std::array::from_fn(|c| {
            let column = self.buffer.iter().map(|s| s[c]);
            if self.max { column.max().unwrap_or(0) } else { (column.sum::<i64>() as f64 / self.len as f64) as i64 }
        });
        self.buffer.clear();
        if self.samples.len() == 240 {
            self.samples.pop_front();
        }
        self.samples.push_back(out);
        Some(out)
    }
}

/// `RichStatisticManager`: second average, second maximum, minute average, and the minutes' average of the second maxima.
static MSPT: Mutex<([i64; 4], [Statistic; 4])> =
    Mutex::new(([0; 4], [Statistic::new(false, 20), Statistic::new(true, 20), Statistic::new(false, 60), Statistic::new(false, 60)]));

pub fn mspt_sample(sample: [i64; 4]) {
    let (last, [second_avg, second_max, minute_avg, minute_max]) = &mut *MSPT.lock().unwrap();
    if *last == sample {
        return;
    }
    *last = sample;
    if let Some(s) = second_avg.add(sample) {
        minute_avg.add(s);
    }
    if let Some(s) = second_max.add(sample) {
        minute_max.add(s);
    }
}

/// The chosen statistic's samples and the line above the chart; `None` for the vanilla chart.
pub fn mspt_samples() -> Option<(Vec<[i64; 4]>, String)> {
    let (index, name) = match &*string("serverMsptMetricsStatisticType") {
        "second_avg" => (0, "Average MSPT per second"),
        "second_max" => (1, "Maximum MSPT per second"),
        "minute_avg" => (2, "Average MSPT per minute"),
        "minute_max" => (3, "Maximum MSPT per minute"),
        _ => return None,
    };
    let samples = MSPT.lock().unwrap().1[index].samples.iter().copied().collect();
    Some((samples, format!("Statistic type: {name}")))
}

/// The world's day time while a shader pack reads the game time instead; `i64::MIN` when not.
pub static SHADER_DAY: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);

/// prioritizedCommandSuggestions: those first, in the order of the list; the rest as they were.
pub fn suggestion_order(_typed: &str, texts: &[&str]) -> Vec<usize> {
    let vips = list("prioritizedCommandSuggestions");
    let mut order: Vec<usize> = (0..texts.len()).collect();
    // `rank.put`: the last of two equal entries counts.
    order.sort_by_key(|&i| vips.iter().rposition(|v| v == texts[i]).unwrap_or(usize::MAX));
    order
}

pub type Matrix = Option<[f32; 16]>;
std::thread_local! {
    /// The transform of the item the thread draws next.
    static ITEM_TRANSFORM: std::cell::Cell<Matrix> = const { std::cell::Cell::new(None) };
    static ITEM_TRANSFORMS: std::cell::RefCell<HashMap<String, Matrix>> = std::cell::RefCell::new(HashMap::new());
}

pub fn set_item_transform(matrix: Matrix) {
    ITEM_TRANSFORM.set(matrix);
}

pub fn item_transform_known(item: &str) -> bool {
    let known = ITEM_TRANSFORMS.with_borrow(|all| all.get(item).copied());
    if let Some(matrix) = known {
        ITEM_TRANSFORM.set(matrix);
    }
    known.is_some()
}

pub fn keep_item_transform(item: &str, matrix: Matrix) {
    ITEM_TRANSFORMS.with_borrow_mut(|all| all.insert(item.into(), matrix));
    ITEM_TRANSFORM.set(matrix);
}

/// Each entity's yaw as the server told it; only the dropped items' are used (`mixin/more.rs`).
static YAWS: std::sync::LazyLock<std::sync::Mutex<HashMap<i32, f32>>> = std::sync::LazyLock::new(Default::default);
pub fn entity_yaw(id: i32, yaw: Option<f32>) {
    let mut yaws = YAWS.lock().unwrap_or_else(|e| e.into_inner());
    match yaw {
        Some(yaw) => yaws.insert(id, yaw),
        None => yaws.remove(&id),
    };
}
pub fn told_yaw(id: i32) -> Option<f32> {
    YAWS.lock().unwrap_or_else(|e| e.into_inner()).get(&id).copied()
}
pub fn forget_yaws() {
    YAWS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// `ItemEntityRendererMixin` and `PreciseItemEntityModelUtils`: no bob, the yaw snapped or 0, and in the model's own
/// transform the translation (0, 0.125, 0) and the scale 0.25 with its rotation kept. What Horizon applies after this
/// is that own transform, so its translation and scale are taken back first.
pub fn item_pose(_min: [f32; 3], _max: [f32; 3], yaw: f32) -> Matrix {
    const LEN: f32 = 0.25;
    let m = ITEM_TRANSFORM.get()?;
    let scale = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
    if scale == 0.0 {
        return None;
    }
    // Where the model's middle (0.5, 0.5, 0.5) goes is the translation.
    let at = |i: usize| (m[i] + m[4 + i] + m[8 + i]) * 0.5 + m[12 + i];
    let k = LEN / scale;
    let mut turn = 0.0f32;
    if on("preciseItemEntityModelYawSnap") {
        let yaw = (yaw + 360.0) % 360.0;
        if let Some(r) = [0.0f32, 90.0, 180.0, 270.0, 360.0].into_iter().find(|r| r - 45.0 <= yaw && yaw < r + 45.0) {
            turn = -r.to_radians();
        }
    }
    let (sin, cos) = turn.sin_cos();
    let (x, y, z) = (-at(0) * k, LEN / 2.0 - at(1) * k, -at(2) * k);
    #[rustfmt::skip]
    let out = [
        cos * k, 0.0, -sin * k, 0.0,
        0.0, k, 0.0, 0.0,
        sin * k, 0.0, cos * k, 0.0,
        cos * x + sin * z, y, cos * z - sin * x, 1.0,
    ];
    Some(out)
}

/// particleLimit's limit on its way into the particle engine of this thread.
pub fn ask_particle_room() -> bool {
    let limit = modified("particleLimit").map(|n| n.max(0.0) as usize);
    PARTICLE_ROOM.set(limit);
    limit.is_some()
}
pub fn take_particle_room() -> Option<usize> {
    PARTICLE_ROOM.take()
}
thread_local! {
    static PARTICLE_ROOM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}
