//! The features and their options: what they are, what the player chose, and the file it is kept in.

use crate::text;
use std::collections::HashMap;
use std::sync::{LazyLock, RwLock, RwLockReadGuard, RwLockWriteGuard, PoisonError};

/// The panels of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cat {
    General,
    Dungeon,
    Floor7,
    Visual,
    Misc,
}
pub const CATS: [(Cat, &str); 5] = [(Cat::General, "GENERAL"), (Cat::Dungeon, "DUNGEON"), (Cat::Floor7, "Floor 7"), (Cat::Visual, "VISUAL"), (Cat::Misc, "MISC")];

/// What a button of the menu does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Hud,
    Reset,
    Command(&'static str),
    Simulator,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Head,
    Toggle(bool),
    Number { from: f64, to: f64, step: f64, usual: f64, unit: &'static str },
    Pick(usize, &'static [&'static str]),
    /// 0xAARRGGBB, and whether its alpha is the player's to choose.
    Color(u32, bool),
    Checks(&'static [(&'static str, bool)]),
    Line(&'static str),
    Key(&'static str),
    Button(Act),
}
/// When an option shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    Always,
    On(&'static str),
    Off(&'static str),
    Among(&'static str, &'static [usize]),
}
#[derive(Clone, Copy, Debug)]
pub struct Set {
    pub id: &'static str,
    pub name: &'static str,
    /// In English, and in French.
    pub tip: [&'static str; 2],
    pub kind: Kind,
    pub when: When,
}
impl Set {
    const fn new(id: &'static str, name: &'static str, kind: Kind) -> Self {
        Self { id, name, tip: ["", ""], kind, when: When::Always }
    }
    pub const fn on(mut self, id: &'static str) -> Self {
        self.when = When::On(id);
        self
    }
    pub const fn off(mut self, id: &'static str) -> Self {
        self.when = When::Off(id);
        self
    }
    pub const fn among(mut self, id: &'static str, which: &'static [usize]) -> Self {
        self.when = When::Among(id, which);
        self
    }
    pub const fn tip(mut self, english: &'static str, french: &'static str) -> Self {
        self.tip = [english, french];
        self
    }
}
pub const fn head(name: &'static str) -> Set {
    Set::new("", name, Kind::Head)
}
pub const fn toggle(id: &'static str, name: &'static str, on: bool) -> Set {
    Set::new(id, name, Kind::Toggle(on))
}
pub const fn slide(id: &'static str, name: &'static str, usual: f64, from: f64, to: f64, step: f64, unit: &'static str) -> Set {
    Set::new(id, name, Kind::Number { from, to, step, usual, unit })
}
pub const fn pick(id: &'static str, name: &'static str, usual: usize, names: &'static [&'static str]) -> Set {
    Set::new(id, name, Kind::Pick(usual, names))
}
pub const fn color(id: &'static str, name: &'static str, argb: u32, alpha: bool) -> Set {
    Set::new(id, name, Kind::Color(argb, alpha))
}
pub const fn checks(id: &'static str, name: &'static str, all: &'static [(&'static str, bool)]) -> Set {
    Set::new(id, name, Kind::Checks(all))
}
pub const fn line(id: &'static str, name: &'static str, usual: &'static str) -> Set {
    Set::new(id, name, Kind::Line(usual))
}
pub const fn key(id: &'static str, name: &'static str, usual: &'static str) -> Set {
    Set::new(id, name, Kind::Key(usual))
}
pub const fn button(name: &'static str, act: Act) -> Set {
    Set::new("", name, Kind::Button(act))
}
#[derive(Clone, Copy, Debug)]
pub struct Feature {
    pub id: &'static str,
    pub cat: Cat,
    pub name: &'static str,
    pub tip: [&'static str; 2],
    pub on: bool,
    pub sets: &'static [Set],
}
pub const fn feature(cat: Cat, id: &'static str, name: &'static str, tip: [&'static str; 2], sets: &'static [Set]) -> Feature {
    // Everything waits to be chosen.
    Feature { id, cat, name, tip, on: false, sets }
}
impl Feature {
    pub const fn starts(mut self) -> Self {
        self.on = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Pick(usize),
    Color(u32),
    Checks(u32),
    Text(String),
}
impl Value {
    fn usual(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::Head | Kind::Button(_) => return None,
            Kind::Toggle(on) => Self::Bool(on),
            Kind::Number { usual, .. } => Self::Number(usual),
            Kind::Pick(n, _) => Self::Pick(n),
            Kind::Color(argb, _) => Self::Color(argb),
            Kind::Checks(all) => Self::Checks(all.iter().enumerate().fold(0, |bits, (n, c)| bits | u32::from(c.1) << n)),
            Kind::Line(text) | Kind::Key(text) => Self::Text(text.to_owned()),
        })
    }
    fn write(&self) -> String {
        match self {
            Self::Bool(on) => u8::from(*on).to_string(),
            Self::Number(n) => n.to_string(),
            Self::Pick(n) => n.to_string(),
            Self::Color(argb) => format!("{argb:08x}"),
            Self::Checks(bits) => bits.to_string(),
            Self::Text(text) => text.replace(['\t', '\n', '\r'], " "),
        }
    }
    fn read(kind: Kind, said: &str) -> Option<Self> {
        Some(match kind {
            Kind::Head | Kind::Button(_) => return None,
            Kind::Toggle(_) => Self::Bool(said == "1"),
            Kind::Number { from, to, .. } => Self::Number(said.parse::<f64>().ok().filter(|n| n.is_finite())?.clamp(from, to)),
            Kind::Pick(_, names) => Self::Pick(said.parse().ok().filter(|n| *n < names.len())?),
            Kind::Color(..) => Self::Color(u32::from_str_radix(said, 16).ok()?),
            Kind::Checks(_) => Self::Checks(said.parse().ok()?),
            Kind::Line(_) | Kind::Key(_) => Self::Text(said.to_owned()),
        })
    }
}

/// Every option by its name, once.
static SETS: LazyLock<HashMap<&'static str, Set>> = LazyLock::new(|| crate::features().flat_map(|f| f.sets).filter(|s| !s.id.is_empty()).map(|s| (s.id, *s)).collect());

pub struct Cfg {
    on: HashMap<&'static str, bool>,
    values: HashMap<&'static str, Value>,
    /// Where a block of the HUD is, and how large.
    pub huds: HashMap<String, [f32; 3]>,
    /// Where a panel of the menu is, and whether it is folded.
    pub panels: HashMap<String, ([f32; 2], bool)>,
    pub dirty: bool,
}
impl Cfg {
    pub fn new() -> Self {
        let on = crate::features().map(|f| (f.id, f.on)).collect();
        let values = SETS.values().filter_map(|s| Some((s.id, Value::usual(s.kind)?))).collect();
        Self { on, values, huds: HashMap::new(), panels: HashMap::new(), dirty: false }
    }
    pub fn read(text: &str) -> Self {
        let mut cfg = Self::new();
        for line in text.lines() {
            let words: Vec<&str> = line.split('\t').collect();
            match words[..] {
                ["f", id, on] => {
                    if let Some(kept) = cfg.on.get_mut(id) {
                        *kept = on == "1";
                    }
                }
                ["s", id, said] => {
                    if let Some(set) = SETS.get(id) && let Some(value) = Value::read(set.kind, said) {
                        cfg.values.insert(set.id, value);
                    }
                }
                ["h", id, x, y, scale] => {
                    if let [Ok(x), Ok(y), Ok(scale)] = [x, y, scale].map(str::parse::<f32>) && [x, y, scale].iter().all(|n| n.is_finite()) {
                        cfg.huds.insert(id.to_owned(), [x, y, scale.clamp(0.3, 5.0)]);
                    }
                }
                ["p", id, x, y, folded] => {
                    if let [Ok(x), Ok(y)] = [x, y].map(str::parse::<f32>) && x.is_finite() && y.is_finite() {
                        cfg.panels.insert(id.to_owned(), ([x, y], folded == "1"));
                    }
                }
                _ => {}
            }
        }
        cfg
    }
    /// Only what is not as it starts.
    pub fn write(&self) -> String {
        let mut lines: Vec<String> = crate::features().filter(|f| self.on[f.id] != f.on).map(|f| format!("f\t{}\t{}", f.id, u8::from(self.on[f.id]))).collect();
        lines.extend(self.values.iter().filter(|(id, v)| Value::usual(SETS[*id].kind).as_ref() != Some(v)).map(|(id, v)| format!("s\t{id}\t{}", v.write())));
        lines.extend(self.huds.iter().map(|(id, [x, y, s])| format!("h\t{id}\t{x}\t{y}\t{s}")));
        lines.extend(self.panels.iter().map(|(id, ([x, y], folded))| format!("p\t{id}\t{x}\t{y}\t{}", u8::from(*folded))));
        lines.sort();
        lines.join("\n") + "\n"
    }
    pub fn feature(&self, id: &str) -> bool {
        self.on.get(id).copied().unwrap_or(false)
    }
    pub fn switch(&mut self, id: &str) -> bool {
        let Some(on) = self.on.get_mut(id) else { return false };
        *on = !*on;
        self.dirty = true;
        *on
    }
    pub fn value(&self, id: &str) -> Option<&Value> {
        self.values.get(id)
    }
    pub fn put(&mut self, id: &str, value: Value) {
        if let Some(kept) = self.values.get_mut(id) && *kept != value {
            *kept = value;
            self.dirty = true;
        }
    }
    pub fn reset(&mut self, feature: &Feature) {
        for set in feature.sets.iter().filter(|s| !s.id.is_empty()) {
            if let Some(value) = Value::usual(set.kind) {
                self.put(set.id, value);
            }
        }
    }
    pub fn shows(&self, set: &Set) -> bool {
        match set.when {
            When::Always => true,
            When::On(id) => self.value(id) == Some(&Value::Bool(true)),
            When::Off(id) => self.value(id) != Some(&Value::Bool(true)),
            When::Among(id, which) => matches!(self.value(id), Some(Value::Pick(n)) if which.contains(n)),
        }
    }
}
static CFG: LazyLock<RwLock<Cfg>> = LazyLock::new(|| RwLock::new(Cfg::new()));
pub fn cfg() -> RwLockReadGuard<'static, Cfg> {
    CFG.read().unwrap_or_else(PoisonError::into_inner)
}
pub fn change() -> RwLockWriteGuard<'static, Cfg> {
    CFG.write().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a feature is on.
pub fn on(id: &str) -> bool {
    debug_assert!(crate::features().any(|f| f.id == id), "no feature {id}");
    cfg().feature(id)
}
/// Whether an option is.
pub fn is(id: &str) -> bool {
    match cfg().value(id) {
        Some(Value::Bool(on)) => *on,
        _ => unknown(id, false),
    }
}
pub fn num(id: &str) -> f64 {
    match cfg().value(id) {
        Some(Value::Number(n)) => *n,
        _ => unknown(id, 0.0),
    }
}
pub fn choice(id: &str) -> usize {
    match cfg().value(id) {
        Some(Value::Pick(n)) => *n,
        _ => unknown(id, 0),
    }
}
pub fn argb(id: &str) -> u32 {
    match cfg().value(id) {
        Some(Value::Color(argb)) => *argb,
        _ => unknown(id, 0),
    }
}
/// Whether box `n` of a list is ticked.
pub fn ticked(id: &str, n: usize) -> bool {
    match cfg().value(id) {
        Some(Value::Checks(bits)) => bits >> n & 1 == 1,
        _ => unknown(id, false),
    }
}
/// A text of the player's, `&a` made into `§a`.
pub fn words(id: &str) -> String {
    match cfg().value(id) {
        Some(Value::Text(text)) => text::amp(text),
        _ => unknown(id, String::new()),
    }
}
/// Whether `key` is the one chosen for `id`.
pub fn keyed(id: &str, key: &str) -> bool {
    match cfg().value(id) {
        Some(Value::Text(text)) => !text.is_empty() && text == key,
        _ => unknown(id, false),
    }
}
fn unknown<T>(id: &str, value: T) -> T {
    debug_assert!(false, "no such option, or of another kind: {id}");
    value
}