// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The moving portrait beside the animation styles: what the page asks for and what
//! `engine/portrait.rs` drew.
use crate::kit::Rect;
use std::{sync::{Mutex, MutexGuard}, time::{Duration, Instant}};

/// The picture the portrait is drawn into.
pub const PICTURE: &str = "dreamsmenu:portrait";

/// What a style shows at the moment.
#[derive(Clone, Default)]
pub struct Step {
    pub caption: String,
    pub index: usize,
    pub count: usize,
    /// Seconds since it began.
    pub time: f32,
}

#[derive(Clone)]
pub struct Ask {
    pub style: String,
    /// Its size in GUI pixels, and in the window's.
    pub size: [f32; 2],
    pub pixels: [u32; 2],
    /// The mouse, from the portrait's corner in GUI pixels.
    pub mouse: [f32; 2],
    at: Instant,
}

#[derive(Default)]
struct Desk {
    ask: Option<Ask>,
    step: Step,
    /// The style the player in the scene goes through.
    acting: Option<String>,
    acted: Step,
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    ask: None,
    step: Step { caption: String::new(), index: 0, count: 0, time: 0.0 },
    acting: None,
    acted: Step { caption: String::new(), index: 0, count: 0, time: 0.0 },
});

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks for a portrait of a style at `rect`; what it shows now.
pub fn ask(style: &str, rect: Rect, mouse: [f32; 2], scale: f32) -> Step {
    let size = [rect[2], rect[3]];
    let mut desk = desk();
    desk.ask = Some(Ask {
        style: style.to_owned(),
        size,
        pixels: size.map(|v| (v * scale).round().max(1.0) as u32),
        mouse: [mouse[0] - rect[0], mouse[1] - rect[1]],
        at: Instant::now(),
    });
    desk.step.clone()
}

/// The portrait a page still shows.
pub fn asked() -> Option<Ask> {
    desk().ask.clone().filter(|ask| ask.at.elapsed() < Duration::from_millis(500))
}

pub fn tell(step: Step) {
    desk().step = step;
}

/// Lets the player in the scene go through a style's moves; `None` ends it.
pub fn act(style: Option<&str>) -> Step {
    let mut desk = desk();
    if desk.acting.as_deref() != style {
        desk.acting = style.map(str::to_owned);
        desk.acted = Step::default();
    }
    desk.acted.clone()
}

pub fn acting() -> Option<String> {
    desk().acting.clone()
}

pub fn tell_act(step: Step) {
    desk().acted = step;
}
