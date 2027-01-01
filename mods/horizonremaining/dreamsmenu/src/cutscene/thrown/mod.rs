// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What is seen as a server throws the player out, and the card with its words after that.
pub mod beats;
mod card;
mod cause;

pub use cause::{Cause, plain, thrown};

use crate::{audio::{effects, synth}, kit::Rect, ui::{Memory, Ui, inside, soft}};
use mod_api::{ClientHost, DrawContext};
use std::sync::{Mutex, MutexGuard};

/// The card comes up in so many seconds.
const CARD: f32 = 0.45;

/// One of the game's own buttons on its screen for a lost connection.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub label: String,
    /// Where the game has it.
    pub at: Rect,
    pub active: bool,
}

/// That screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub title: String,
    pub words: String,
    pub buttons: Vec<Way>,
}

struct Scene {
    ban: bool,
    time: f32,
    /// So many of the sounds were started.
    cues: usize,
}

impl Scene {
    fn end(&self) -> f32 {
        beats::beats(self.ban).end
    }
    fn runs(&self) -> bool {
        self.time < self.end()
    }
    /// How far the card has come up.
    fn card(&self) -> f32 {
        soft((self.time - self.end()) / CARD)
    }
}

#[derive(Default)]
struct State {
    lost: Option<Lost>,
    scene: Option<Scene>,
    scroller: card::Scroller,
    memory: Memory,
    /// Where the card's buttons were drawn.
    drawn: Vec<Rect>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

struct Held(MutexGuard<'static, Option<State>>);

impl Held {
    fn get(&mut self) -> &mut State {
        self.0.get_or_insert_default()
    }
}

fn state() -> Held {
    Held(STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Tells what the game's screen for a lost connection says; nothing while it isn't open.
pub fn show(lost: Option<Lost>) {
    let mut held = state();
    let state = held.get();
    if lost.is_none() && state.lost.is_some() {
        if state.scene.as_ref().is_some_and(Scene::runs) {
            effects::stop_thrown();
        }
        *state = State::default();
    }
    state.lost = lost;
}

/// Whether that screen is open.
pub fn is_up() -> bool {
    state().get().lost.is_some()
}

pub fn begin(ban: bool) {
    state().get().scene = Some(Scene { ban, time: 0.0, cues: 0 });
}

/// Goes on by `dt` seconds; whether it is a ban, and how far the scene is while it runs.
pub fn advance(dt: f32) -> Option<(bool, f32)> {
    let mut held = state();
    let scene = held.get().scene.as_mut()?;
    scene.time += dt.clamp(0.0, 0.1);
    if !scene.runs() {
        return None;
    }
    let cues = synth::cues(scene.ban);
    while let Some(cue) = cues.get(scene.cues).filter(|cue| scene.time >= cue.at) {
        scene.cues += 1;
        effects::thrown(cue.kind, cue.variant, cue.volume);
    }
    Some((scene.ban, scene.time))
}

/// Ends the scene at once; whether it was running.
pub fn skip() -> bool {
    let mut held = state();
    let Some(scene) = held.get().scene.as_mut().filter(|scene| scene.runs()) else { return false };
    scene.time = scene.end();
    effects::stop_thrown();
    true
}

pub fn wheel(steps: f32) {
    state().get().scroller.wheel(steps);
}

/// Whether the card takes the key.
pub fn key(name: &str) -> bool {
    skip() || state().get().scroller.key(name)
}

/// Where the game should find the mouse: on its own button for the one drawn there.
pub fn pointer(at: [f64; 2]) -> [f64; 2] {
    let mut held = state();
    let state = held.get();
    let mouse = at.map(|v| v as f32);
    let buttons = state.lost.iter().flat_map(|lost| &lost.buttons);
    let hit = state.drawn.iter().zip(buttons).find(|(rect, _)| inside(**rect, mouse));
    hit.map_or([-1.0; 2], |(_, way)| [f64::from(way.at[0] + way.at[2] / 2.0), f64::from(way.at[1] + way.at[3] / 2.0)])
}

/// Draws the scene's veils, or the card.
pub fn draw(host: &dyn ClientHost, out: &mut dyn DrawContext, size @ [w, h]: [f32; 2], mouse: [f32; 2], scale: f32, dt: f32) {
    let mut held = state();
    let state = held.get();
    let mut cover = |rect: Rect, alpha: f32, rgb: u32| {
        if alpha > 0.002 {
            out.fill(rect, ((alpha.min(1.0) * 255.0).round() as u32) << 24 | rgb);
        }
    };
    let whole = [0.0, 0.0, w, h];
    if let Some(scene) = state.scene.as_ref().filter(|scene| scene.runs()) {
        state.drawn.clear();
        let veil = beats::veil(scene.ban, scene.time);
        if !veil.inverted {
            cover(whole, veil.flash, 0xFF_FFFF);
        }
        cover(whole, veil.dark, 0);
        let bar = (((h - w / 2.2) / 2.0).clamp(0.05 * h, 0.2 * h) * veil.bars).round();
        cover([0.0, 0.0, w, bar], 1.0, 0);
        cover([0.0, h - bar, w, bar], 1.0, 0);
        return;
    }
    if let Some(lost) = &state.lost {
        let mut ui = Ui::new(host, &mut *out, size, mouse, scale, dt, &mut state.memory);
        state.drawn = card::draw(&mut ui, lost, &mut state.scroller);
        ui.finish();
    }
    if let Some(scene) = &state.scene {
        let alpha = 1.0 - scene.card();
        if alpha > 0.002 {
            out.fill(whole, ((alpha * 255.0).round() as u32) << 24);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test, as they share the state.
    #[test]
    fn the_scene_plays_once_and_its_buttons_lead_to_the_games() {
        let at = [167.0, 200.0, 200.0, 20.0];
        let lost = Lost { title: "Connection Lost".into(), words: "Bye".into(), buttons: vec![Way { label: "Back".into(), at, active: true }] };
        show(Some(lost.clone()));
        assert!(is_up() && !skip() && advance(0.1).is_none());
        begin(false);
        assert_eq!(advance(5.0), Some((false, 0.1)));
        assert!(key("key.keyboard.a") && !key("key.keyboard.a") && advance(0.1).is_none());
        state().get().drawn = vec![[100.0, 150.0, 120.0, 20.0]];
        assert_eq!(pointer([110.0, 155.0]), [267.0, 210.0]);
        assert_eq!(pointer([267.0, 210.0]), [-1.0, -1.0]);
        show(None);
        assert!(!is_up() && state().get().scene.is_none());
    }
}
