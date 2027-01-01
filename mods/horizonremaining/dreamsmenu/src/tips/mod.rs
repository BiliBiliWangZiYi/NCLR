// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Small cards in the upper right corner that tell of something once, when it first matters.
mod draw;
pub mod markup;

pub use draw::{draw, press, width, write};

use crate::{config, settings, ui::{approach, soft}};
use mod_api::ClientHost;
use std::{
    sync::{Mutex, MutexGuard, atomic::{AtomicBool, AtomicU32, Ordering}},
    time::{Duration, Instant},
};

/// A tip goes after so many seconds in sight.
const LIFE: f32 = 30.0;
const ENTER: f32 = 0.35;
const LEAVE: f32 = 0.28;
/// How long a tip takes to make way for a panel.
const ASIDE: f32 = 0.18;
const MOST: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    /// The world was entered with a cutscene.
    Cutscene,
    /// The menu's music plays.
    Music,
    /// Space is heard from its places.
    Spatial,
}

/// What the button on a tip does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Opens the mod's settings at this tab.
    Settings(usize),
    /// Opens the game's options for sound.
    Sounds,
}

impl Tip {
    fn id(self) -> &'static str {
        match self {
            Self::Cutscene => "tip.cutscene",
            Self::Music => "tip.music",
            Self::Spatial => "tip.spatial",
        }
    }
    fn act(self) -> (Act, &'static str) {
        match self {
            Self::Cutscene => (Act::Settings(settings::CUTSCENES), "dreamsmenu.tip.action.settings"),
            Self::Music => (Act::Settings(settings::SOUND), "dreamsmenu.tip.action.settings"),
            Self::Spatial => (Act::Sounds, "options.sounds.title"),
        }
    }
}

struct Slot {
    tip: Tip,
    /// How far it has come in, from 0 to 1.
    enter: f32,
    closing: bool,
    /// For how long it was in sight.
    seen: f32,
    hovered: bool,
    /// There is no room for it now.
    hidden: bool,
    y: Option<f32>,
    goal: f32,
    /// The words' lines and the places on it, once it was measured.
    layout: Option<draw::Layout>,
}

struct Tips {
    slots: Vec<Slot>,
    /// The window's, in GUI pixels.
    width: f32,
    last: Option<Instant>,
    /// Where the uppermost one goes.
    base: Option<f32>,
    aside: f32,
    /// A panel was where the tips are.
    asked_aside: Option<Instant>,
    /// They can be clicked.
    live: bool,
    /// A button of the mouse that went down on a tip.
    swallowed: Option<i32>,
}

static TIPS: Mutex<Tips> =
    Mutex::new(Tips { slots: Vec::new(), width: 0.0, last: None, base: None, aside: 0.0, asked_aside: None, live: false, swallowed: None });
/// The settings have to be written down.
static UNSAVED: AtomicBool = AtomicBool::new(false);
static ACT: Mutex<Option<Act>> = Mutex::new(None);
/// The tab the settings are to open at, once the game's options are there.
static TAB: Mutex<Option<usize>> = Mutex::new(None);

fn tips() -> MutexGuard<'static, Tips> {
    TIPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows it if the player wants tips and never saw this one.
pub fn show(tip: Tip) {
    if !config::read(|c| c.enabled && c.tips) || config::read(|c| c.tips_seen.iter().any(|id| id == tip.id())) {
        return;
    }
    config::set(|c| c.tips_seen.push(tip.id().to_owned()));
    UNSAVED.store(true, Ordering::Relaxed);
    tips().slots.push(Slot {
        tip,
        enter: 0.0,
        closing: false,
        seen: 0.0,
        hovered: false,
        hidden: false,
        y: None,
        goal: 0.0,
        layout: None,
    });
}

/// The player falls into space; `directional` if the game lets them hear where a sound is.
pub fn falls(directional: bool) {
    static CHECKED: AtomicBool = AtomicBool::new(false);
    if !CHECKED.swap(true, Ordering::Relaxed) && !directional && config::read(config::Config::is_heard) {
        show(Tip::Spatial);
    }
}

pub fn tick(host: &dyn ClientHost) {
    if UNSAVED.swap(false, Ordering::Relaxed) {
        config::save(host);
    }
}

/// A panel is drawn that ends so far to the right.
pub fn step_aside(right: f32) {
    let mut tips = tips();
    if right > tips.width - draw::MARGIN - draw::WIDTH {
        tips.asked_aside = Some(Instant::now());
    }
}

/// What the player asked for on a tip, for the game to do.
pub fn take_act() -> Option<Act> {
    ACT.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Has the settings open at this tab over the game's options.
pub fn open_tab(tab: usize) {
    *TAB.lock().unwrap_or_else(|e| e.into_inner()) = Some(tab);
}
pub fn take_tab() -> Option<usize> {
    TAB.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The places of the game's own toasts that are taken, one bit each from the top.
static TOASTS: AtomicU32 = AtomicU32::new(0);

pub fn set_toasts(slots: u32) {
    TOASTS.store(slots, Ordering::Relaxed);
}

/// The options were only there for the settings, which were closed.
static LEAVES: AtomicBool = AtomicBool::new(false);

pub fn leave_options() {
    LEAVES.store(true, Ordering::Relaxed);
}
pub fn take_leave() -> bool {
    LEAVES.swap(false, Ordering::Relaxed)
}

impl Tips {
    fn waits(&self) -> bool {
        self.asked_aside.is_some_and(|at| at.elapsed() < Duration::from_millis(100))
    }

    /// Moves them all on; `free` if the mouse can reach them.
    fn update(&mut self, dt: f32, free: bool) {
        let waits = self.waits();
        self.aside = approach(self.aside, if waits { 1.0 } else { 0.0 }, dt / ASIDE);
        let dt = dt.min(0.25);
        for slot in &mut self.slots {
            if slot.closing {
                slot.enter = approach(slot.enter, 0.0, dt / LEAVE);
                continue;
            }
            slot.enter = approach(slot.enter, 1.0, dt / ENTER);
            if slot.enter >= 1.0 && !slot.hovered && !slot.hidden && !waits {
                // It stays longer while its button can't be pressed.
                slot.seen += if free { dt } else { dt / 3.0 };
                slot.closing = slot.seen >= LIFE;
            }
            let goal = slot.goal;
            let y = slot.y.get_or_insert(goal);
            *y += (goal - *y) * (1.0 - (-12.0 * dt).exp());
        }
        self.slots.retain(|slot| !slot.closing || slot.enter > 0.0);
    }
}

impl Slot {
    /// How far it is off to the right, from 0 to 1.
    fn away(&self, aside: f32) -> f32 {
        (1.0 - soft(self.enter)).max(soft(aside))
    }
    /// How much of its time is left.
    fn remaining(&self) -> f32 {
        (1.0 - self.seen / LIFE).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_comes_stays_and_goes() {
        let slot = Slot { tip: Tip::Music, enter: 0.0, closing: false, seen: 0.0, hovered: false, hidden: false, y: None, goal: 4.0, layout: None };
        let mut tips = Tips { slots: vec![slot], width: 427.0, last: None, base: None, aside: 0.0, asked_aside: None, live: false, swallowed: None };
        (0..10).for_each(|_| tips.update(0.1, true));
        assert_eq!((tips.slots[0].enter, tips.slots[0].y), (1.0, Some(4.0)));
        let seen = tips.slots[0].seen;
        tips.slots[0].hovered = true;
        tips.update(0.2, true);
        assert_eq!(tips.slots[0].seen, seen);
        tips.slots[0].hovered = false;
        (0..150).for_each(|_| tips.update(0.2, true));
        assert!(tips.slots.is_empty());
    }
}
