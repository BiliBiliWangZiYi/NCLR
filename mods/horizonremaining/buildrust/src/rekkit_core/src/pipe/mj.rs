//! Minecraft Joules in a machine or a pipe (`PowerProvider`).

use serde::{Deserialize, Serialize};

/// What a machine takes, keeps and needs before it works (`IPowerProvider.configure`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// The least and the most one push may bring.
    pub min_in: f32,
    pub max_in: f32,
    /// The machine works while it holds at least this.
    pub activation: f32,
    pub capacity: f32,
    /// What it loses every `loss_every` ticks.
    pub loss: f32,
    pub loss_every: i64,
}

impl Config {
    /// In the original's order, without the latency: `PneumaticPowerProvider` sets that to 0.
    pub const fn new(min_in: f32, max_in: f32, activation: f32, capacity: f32) -> Self {
        Self {
            min_in,
            max_in,
            activation,
            capacity,
            loss: 1.0,
            loss_every: 100,
        }
    }

    /// Loses `mj` every tick (`configurePowerPerdition`).
    pub const fn losing(self, mj: f32) -> Self {
        Self {
            loss: mj,
            loss_every: 1,
            ..self
        }
    }
}

/// `SafeTimeTracker.markTimeIfDelay`: true, and marks `now`, when `latency` ticks have passed since `last`.
pub fn due(last: &mut i64, now: i64, latency: i64) -> bool {
    if now < *last {
        *last = now;
        false
    } else if *last + latency <= now {
        *last = now;
        true
    } else {
        false
    }
}

/// The energy a machine holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Power {
    pub stored: f32,
    /// The game time of the last loss.
    pub lost_at: i64,
}

impl Power {
    /// Adds `mj`; what does not fit is lost (`receiveEnergy`).
    pub fn receive(&mut self, config: &Config, mj: f32) {
        self.stored = (self.stored + mj).min(config.capacity);
    }

    /// Whether the machine works this tick (`update`); after its work comes `fade`.
    pub fn works(&self, config: &Config) -> bool {
        self.stored >= config.activation
    }

    /// The loss of a tick at game time `now`.
    pub fn fade(&mut self, config: &Config, now: i64) {
        if now < self.lost_at {
            self.lost_at = now;
        } else if config.loss > 0.0 && self.lost_at + config.loss_every <= now {
            self.lost_at = now;
            self.stored = (self.stored - config.loss).max(0.0);
        }
    }

    /// Takes all it holds up to `max`, or nothing if it holds less than `min` (`useEnergy`).
    pub fn spend(&mut self, min: f32, max: f32) -> f32 {
        let used = self.would_spend(min, max);
        self.stored -= used;
        used
    }

    /// What `spend` would take.
    pub fn would_spend(&self, min: f32, max: f32) -> f32 {
        if self.stored >= min {
            self.stored.min(max)
        } else {
            0.0
        }
    }
}
