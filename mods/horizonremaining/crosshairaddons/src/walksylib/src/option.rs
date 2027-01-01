//! `api/config`: the options a mod hands the screen. Each reads and writes the mod's own fields.

use mod_api::ClientHost;

use crate::pixel_grid::PixelGridAnimation;

pub type Get<T> = Box<dyn Fn() -> T>;
pub type Set<T> = Box<dyn Fn(T)>;

/// A selection list's entry: the value saved, its name, and the item drawn beside it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub icon_item: Option<String>,
}

/// `hudSpace(name, element)` of a pixel grid option.
pub struct HudSpec {
    pub id: String,
    pub name: String,
    /// `element.visible()`.
    pub visible: Box<dyn Fn(&dyn ClientHost) -> bool>,
    /// The share of the icon's columns drawn (`ProgressPixelGridHud`).
    pub progress: Option<Box<dyn Fn() -> f32>>,
}

pub enum Kind {
    Bool { get: Get<bool>, set: Set<bool>, default: bool },
    Int { get: Get<i32>, set: Set<i32>, default: i32, min: i32, max: i32, step: i32 },
    List { get: Get<Vec<String>>, set: Set<Vec<String>>, default: Vec<String>, entries: Box<dyn Fn(&dyn ClientHost) -> Vec<Entry>> },
    Grid { get: Get<PixelGridAnimation>, set: Set<PixelGridAnimation>, default: PixelGridAnimation, hud: Option<HudSpec> },
}

pub struct Opt {
    pub name: &'static str,
    pub description: Option<&'static str>,
    /// `availability(..., AvailabilityMode.HIDE)`: the row is left out while this is false.
    pub shown: Box<dyn Fn() -> bool>,
    pub kind: Kind,
}

impl Opt {
    pub fn new(name: &'static str, kind: Kind) -> Opt {
        Opt { name, description: None, shown: Box::new(|| true), kind }
    }

    pub fn description(mut self, text: &'static str) -> Opt {
        self.description = Some(text);
        self
    }

    pub fn shown_when(mut self, shown: impl Fn() -> bool + 'static) -> Opt {
        self.shown = Box::new(shown);
        self
    }

    /// `canReset() && hasChanged()`, or a moved HUD element.
    pub fn changed(&self) -> bool {
        match &self.kind {
            Kind::Bool { get, default, .. } => get() != *default,
            Kind::Int { get, default, .. } => get() != *default,
            Kind::List { get, default, .. } => get() != *default,
            Kind::Grid { get, default, .. } => get() != *default,
        }
    }

    pub fn reset(&self) {
        match &self.kind {
            Kind::Bool { set, default, .. } => set(*default),
            Kind::Int { set, default, .. } => set(*default),
            Kind::List { set, default, .. } => set(default.clone()),
            Kind::Grid { set, default, .. } => set(default.clone()),
        }
    }
}

pub struct Group {
    pub name: &'static str,
    pub options: Vec<Opt>,
}

/// The mod's entry in the screen: what Fabric's metadata gives, and its one category's groups.
pub struct Page {
    pub name: &'static str,
    pub authors: &'static str,
    pub description: &'static str,
    /// Resource path of the mod's icon, and its size in texels.
    pub icon: (&'static str, i32),
    pub category: &'static str,
    pub groups: Vec<Group>,
    /// Run after every save (`onSave`, after the file is written).
    pub save: Box<dyn Fn()>,
}
