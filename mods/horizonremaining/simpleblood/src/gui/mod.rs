//! The settings screens (`gui/*`), the Blood button and `/simpleblood`.

pub mod access;
pub mod backup;
pub mod figure;
mod gfx;
pub mod pages;
mod picker;
mod presets;
pub mod scene;
pub mod screen;
mod sounds;
mod widget;

use std::cell::RefCell;
use std::sync::{Mutex, PoisonError};

use crate::config::{self, Config};

pub use pages::MODDED_MOBS;
use widget::{Run, Set};

/// `TileShapeChange.Reshape`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reshape {
    pub pixel_size: bool,
    pub shapes: bool,
}

impl Reshape {
    pub const PIXEL_SIZE: Self = Reshape { pixel_size: true, shapes: false };
    pub const SHAPES: Self = Reshape { pixel_size: false, shapes: true };

    fn between(from: &Config, to: &Config) -> Self {
        Reshape {
            pixel_size: from.surfaces.resolution != to.surfaces.resolution,
            shapes: from.surfaces.detailed_shapes != to.surfaces.detailed_shapes,
        }
    }
    fn any(self) -> bool {
        self.pixel_size || self.shapes
    }
    fn and(self, other: Self) -> Self {
        Reshape { pixel_size: self.pixel_size || other.pixel_size, shapes: self.shapes || other.shapes }
    }
}

/// What a control asks of the screen it is on; done once the click is over.
enum Act {
    /// The page again, its head too.
    Rebuild,
    /// The page's list again.
    Refresh,
    Toast(String),
    Picker(i32, Set<i32>, Option<String>),
    /// A colour typed into the picker.
    Hsv(i32),
    ClosePicker,
    Popup(pages::MobEntry),
    ClosePopup,
    Page(usize),
    Search(String),
    Done,
    Cancel,
    Undo,
    ResetPage,
    BackToDefault,
    /// The scene again, and at a third of its speed.
    Replay,
    Slow,
    Drip,
    Spray,
    Clear,
    Save,
    Load,
    Copy,
    Paste,
    OpenFolder,
    ResetAll,
    Preset(usize),
    Reshape(Reshape, Run),
    /// The own colour into the own skin: `Upload` and `Remove` ask first.
    Skin(SkinJob),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SkinJob {
    Upload,
    Save,
    Remove,
}

thread_local! {
    static ACTS: RefCell<Vec<Act>> = const { RefCell::new(Vec::new()) };
}

fn act(act: Act) {
    ACTS.with_borrow_mut(|a| a.push(act));
}
fn take_acts() -> Vec<Act> {
    ACTS.take()
}

/// What the game module must do, on its next tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Open,
    Close,
    /// `BloodSurfaces.unloadAll`, `clear`
    Unload,
    Clear,
    /// `TestEffects.drops`, `burst`
    Drip,
    Spray,
    /// `SavedStains.otherSizes`: resize blood of another pixel size, or keep it.
    OtherSizes { resize: bool },
    /// `BloodClearing`
    ClearLooking,
    ClearAround(f64),
    /// `SkinColours.putInOwnSkin`: the colour, or `skin::NONE`.
    Skin { colour: i32, upload: bool },
}

static ASKS: Mutex<Vec<Ask>> = Mutex::new(Vec::new());
/// Answers to a command, for the chat: a key and its arguments.
static REPLIES: Mutex<Vec<(&'static str, Vec<String>)>> = Mutex::new(Vec::new());
/// `SavedStains.anyBloodSaved`; the game module sets it.
pub static ANY_BLOOD_SAVED: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

pub fn ask(ask: Ask) {
    ASKS.lock().unwrap_or_else(PoisonError::into_inner).push(ask);
}
pub fn take_asks() -> Vec<Ask> {
    std::mem::take(&mut *ASKS.lock().unwrap_or_else(PoisonError::into_inner))
}
pub fn reply(key: &'static str, args: Vec<String>) {
    REPLIES.lock().unwrap_or_else(PoisonError::into_inner).push((key, args));
}

fn edit(change: impl FnOnce(&mut Config)) {
    let mut config = (*config::get()).clone();
    change(&mut config);
    config::set(config);
}
