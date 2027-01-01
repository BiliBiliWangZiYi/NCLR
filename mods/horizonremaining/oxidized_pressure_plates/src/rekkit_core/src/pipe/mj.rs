use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {

    pub min_in: f32,
    pub max_in: f32,

    pub activation: f32,
    pub capacity: f32,

    pub loss: f32,
    pub loss_every: i64,
}

impl Config {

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

    pub const fn losing(self, mj: f32) -> Self {
        Self {
            loss: mj,
            loss_every: 1,
            ..self
        }
    }
}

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Power {
    pub stored: f32,

    pub lost_at: i64,
}

impl Power {

    pub fn receive(&mut self, config: &Config, mj: f32) {
        self.stored = (self.stored + mj).min(config.capacity);
    }

    pub fn works(&self, config: &Config) -> bool {
        self.stored >= config.activation
    }

    pub fn fade(&mut self, config: &Config, now: i64) {
        if now < self.lost_at {
            self.lost_at = now;
        } else if config.loss > 0.0 && self.lost_at + config.loss_every <= now {
            self.lost_at = now;
            self.stored = (self.stored - config.loss).max(0.0);
        }
    }

    pub fn spend(&mut self, min: f32, max: f32) -> f32 {
        let used = self.would_spend(min, max);
        self.stored -= used;
        used
    }

    pub fn would_spend(&self, min: f32, max: f32) -> f32 {
        if self.stored >= min {
            self.stored.min(max)
        } else {
            0.0
        }
    }
}
