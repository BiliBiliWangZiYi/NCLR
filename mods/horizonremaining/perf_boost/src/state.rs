//! What the hooks and the mixin share while the game runs.
use crate::{
    config::Config,
    dynres::{DynRes, Limits},
    values::{Level, Switch},
};
use std::sync::{LazyLock, Mutex, PoisonError};

#[derive(Default)]
pub struct State {
    /// None until read, and again once it may have changed.
    cfg: Option<Config>,
    /// What the settings were last switched to; None before the first frame.
    session: Option<Switch>,
    dynres: DynRes,
    /// The renderer has the boost's resolution, not the player's.
    scaled: bool,
    status: bool,
    notes: Vec<String>,
}

/// The world's resolution for this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolution {
    /// The player's own, as the renderer has it.
    Unchanged,
    /// Give the player's own back.
    Own,
    /// This one, in percent.
    Boost(u32),
}

/// A frame, for dynamic resolution.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub ms: f32,
    /// GPU time in percent of the CPU's.
    pub gpu_percent: f64,
    /// The game's Max Framerate; 260 is unlimited.
    pub max_fps: u32,
    /// The player's Resolution Scale, in percent.
    pub base: u32,
    /// In a world with no menu open.
    pub playing: bool,
    /// The resolution is the game's alone: its own Dynamic Resolution is on, or a recording is
    /// being exported.
    pub taken: bool,
}

impl State {
    pub fn config(&mut self, get: impl Fn(&str) -> Option<String>) -> Config {
        *self.cfg.get_or_insert_with(|| Config::read(get))
    }
    pub fn has_config(&self) -> bool {
        self.cfg.is_some()
    }
    pub fn set_config(&mut self, cfg: Config) {
        self.cfg = Some(cfg);
    }
    pub fn forget_config(&mut self) {
        self.cfg = None;
    }

    /// What to switch the settings to, when it isn't what they were last switched to (taken as
    /// done from now on). `on`: the mod is on.
    pub fn switch_to(&mut self, cfg: Config, on: bool) -> Option<Switch> {
        let level = if on { cfg.switch.level } else { Level::Off };
        let want = Switch {
            level,
            // Off gives everything back either way.
            cap_distance: cfg.switch.cap_distance || level == Level::Off,
        };
        (self.session.replace(want) != Some(want)).then_some(want)
    }

    pub fn resolution(&mut self, cfg: Config, on: bool, frame: Frame) -> Resolution {
        let active = on && cfg.switch.level != Level::Off && cfg.dynamic_resolution && !frame.taken;
        if !active {
            self.dynres = DynRes::default();
            return if std::mem::take(&mut self.scaled) {
                Resolution::Own
            } else {
                Resolution::Unchanged
            };
        }
        if frame.playing {
            // The frame limiter's cap is a target the boost can't beat.
            let capped = (1..260).contains(&frame.max_fps);
            let limits = Limits {
                target_fps: if capped {
                    cfg.target_fps.min(frame.max_fps)
                } else {
                    cfg.target_fps
                },
                min_scale: cfg.min_scale,
                base: frame.base,
            };
            self.dynres.frame(frame.ms, frame.gpu_percent, limits);
        } else {
            self.dynres.pause();
        }
        self.scaled = true;
        Resolution::Boost(self.dynres.scale(frame.base))
    }

    pub fn ask_status(&mut self) {
        self.status = true;
    }
    pub fn take_status(&mut self) -> bool {
        std::mem::take(&mut self.status)
    }
    /// A line for the chat, shown once the player is in a world.
    pub fn note(&mut self, line: String) {
        self.notes.push(line);
    }
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }
}

pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
    f(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_switches_once() {
        let mut s = State::default();
        let c = Config::default();
        assert_eq!(s.switch_to(c, true), Some(c.switch));
        assert_eq!(s.switch_to(c, true), None);
        let off = s.switch_to(c, false).unwrap();
        assert_eq!(off.level, Level::Off);
        // The cap means nothing while off.
        let mut uncapped = c;
        uncapped.switch.cap_distance = false;
        assert_eq!(s.switch_to(uncapped, false), None);
        assert_eq!(s.switch_to(uncapped, true), Some(uncapped.switch));
    }

    #[test]
    fn your_resolution_comes_back_once() {
        let mut s = State::default();
        let c = Config::default();
        let slow = Frame {
            ms: 25.0,
            gpu_percent: 200.0,
            max_fps: 260,
            base: 100,
            playing: true,
            taken: false,
        };
        assert_eq!(s.resolution(c, false, slow), Resolution::Unchanged);
        let mut last = Resolution::Unchanged;
        for _ in 0..20 {
            last = s.resolution(c, true, slow);
        }
        assert_eq!(last, Resolution::Boost(85));
        // A menu keeps it.
        let menu = Frame {
            playing: false,
            ..slow
        };
        assert_eq!(s.resolution(c, true, menu), Resolution::Boost(85));
        let taken = Frame {
            taken: true,
            ..slow
        };
        assert_eq!(s.resolution(c, true, taken), Resolution::Own);
        assert_eq!(s.resolution(c, true, taken), Resolution::Unchanged);
        // A cap the game already meets is no reason to lower it.
        let capped = Frame {
            max_fps: 40,
            ..slow
        };
        for _ in 0..20 {
            last = s.resolution(c, true, capped);
        }
        assert_eq!(last, Resolution::Boost(100));
    }
}
