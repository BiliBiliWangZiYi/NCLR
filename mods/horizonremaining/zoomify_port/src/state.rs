//! `Zoomify.kt` and the values its mixins read (Zoomify 2.17.2 by isXander, LGPL-3.0-or-later).

use std::sync::{Mutex, MutexGuard};

use crate::settings::{self, KeyBehaviour, OverlayVisibility, SoundBehaviour, SpyglassBehaviour};
use crate::zoom::{Kind, ZoomHelper};

/// What the game holds that the Java code reads from the camera entity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    /// The camera is the player's own (`cameraEntity is AbstractClientPlayer`).
    pub player: bool,
    pub first_person: bool,
    /// `Player.isScoping`.
    pub scoping: bool,
    /// `isHolding(SPYGLASS)`: either hand.
    pub holding: bool,
    /// `inventory.hasAnyMatching(SPYGLASS)`.
    pub carrying: bool,
    /// The player's feet, where `Player.playSound` plays.
    pub position: [f64; 3],
}

pub struct State {
    pub zooming: bool,
    pub secondary_zooming: bool,
    pub facts: Facts,
    zoom: ZoomHelper,
    secondary: ZoomHelper,
    previous_divisor: f64,
    scroll_steps: i32,
    should_play_sound: bool,
}

/// What the spyglass rules ask the client to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Use,
    Stop,
}

impl State {
    pub fn new() -> Self {
        State {
            zooming: false,
            secondary_zooming: false,
            facts: Facts::default(),
            zoom: ZoomHelper::new(Kind::Regular, settings::get),
            secondary: ZoomHelper::new(Kind::Secondary, settings::get),
            previous_divisor: 1.0,
            scroll_steps: 0,
            should_play_sound: false,
        }
    }

    /// `tick`: `held` is the zoom key's `isDown`, `zoom_clicks` and `secondary_clicks` its consumed clicks.
    pub fn tick(&mut self, held: bool, zoom_clicks: u32, secondary_clicks: u32) -> Vec<Sound> {
        let prev_zooming = self.zooming;
        match settings::get().zoom_key_behaviour {
            KeyBehaviour::Hold => self.zooming = held,
            KeyBehaviour::Toggle => {
                for _ in 0..zoom_clicks {
                    self.zooming = !self.zooming;
                }
            }
        }
        for _ in 0..secondary_clicks {
            self.secondary_zooming = !self.secondary_zooming;
        }
        let sounds = self.handle_spyglass(prev_zooming);
        self.zoom.tick(self.zooming, self.scroll_steps);
        self.secondary.tick(self.secondary_zooming, self.scroll_steps);
        sounds
    }

    fn handle_spyglass(&mut self, prev_zooming: bool) -> Vec<Sound> {
        let mut sounds = Vec::new();
        let f = self.facts;
        if !f.player {
            return sounds;
        }
        let s = settings::get();
        match s.spyglass_behaviour {
            SpyglassBehaviour::OnlyZoomWhileHolding => {
                if !f.holding {
                    self.zooming = false;
                }
            }
            SpyglassBehaviour::OnlyZoomWhileCarrying => {
                if !f.carrying {
                    self.zooming = false;
                }
            }
            SpyglassBehaviour::Override => {
                if f.scoping {
                    self.zooming = self.zooming && f.first_person;
                }
            }
            SpyglassBehaviour::Combine => {}
        }
        let requires = s.spyglass_behaviour != SpyglassBehaviour::Combine;
        if requires && f.scoping {
            self.zooming = true;
        }
        if self.should_play_sound && !self.zooming && prev_zooming {
            sounds.push(Sound::Stop);
        }
        self.should_play_sound = match s.spyglass_sound_behaviour {
            SoundBehaviour::Never => false,
            SoundBehaviour::Always => true,
            SoundBehaviour::OnlySpyglass => f.scoping || (requires && self.zooming && f.holding),
            SoundBehaviour::WithOverlay => self.render_overlay(f.first_person && f.scoping, f.holding, f.carrying) && requires,
        };
        if self.should_play_sound && self.zooming && !prev_zooming {
            sounds.push(Sound::Use);
        }
        sounds
    }

    /// `shouldRenderOverlay`.
    pub fn render_overlay(&self, using_spyglass: bool, holding: bool, carrying: bool) -> bool {
        let s = settings::get();
        match s.spyglass_overlay_visibility {
            OverlayVisibility::Never => false,
            OverlayVisibility::Always => self.zooming,
            OverlayVisibility::Holding => using_spyglass || (self.zooming && holding) && s.spyglass_behaviour != SpyglassBehaviour::Combine,
            OverlayVisibility::Carrying => self.zooming && carrying,
        }
    }

    /// `getZoomDivisor`.
    pub fn zoom_divisor(&mut self, tick_delta: f32) -> f32 {
        if !self.zooming {
            if !settings::get().retain_zoom_steps {
                self.scroll_steps = 0;
            }
            self.zoom.reset();
        }
        self.previous_divisor = self.zoom.zoom_divisor(tick_delta);
        (self.previous_divisor * self.secondary.zoom_divisor(tick_delta)) as f32
    }

    /// `previousZoomDivisor`: the regular zoom's last divisor.
    pub fn previous_divisor(&self) -> f64 {
        self.previous_divisor
    }

    /// `mouseZoom`.
    pub fn mouse_zoom(&mut self, delta: i32) {
        if delta > 0 {
            self.scroll_steps += 1;
        } else if delta < 0 {
            self.scroll_steps -= 1;
        }
        let (min, max) = (self.zoom.min_scroll_tiers(), self.zoom.max_scroll_tiers());
        self.scroll_steps = self.scroll_steps.clamp(min, max.max(min));
    }
}

impl Default for State {
    fn default() -> Self {
        State::new()
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g: MutexGuard<'_, Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::new))
}
