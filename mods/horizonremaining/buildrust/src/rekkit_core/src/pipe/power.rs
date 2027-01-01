//! Conductive power pipes (`PipeTransportPower`): six per-side stores that pass MJ on to the neighbours that asked.

use super::connect::Material;
use crate::side::Direction;
use serde::{Deserialize, Serialize};

/// A side reaching this explodes the pipe (`receiveEnergy`, `>= 10000.0`).
pub const EXPLODE_AT: f32 = 10_000.0;
/// Above this the pipe shows overload (`overload = highestPower > 7500.0`).
pub const OVERLOAD_AT: f32 = 7_500.0;
/// `BuildRustTransport.usePipeLoss`; `DefaultProps.USE_PIPELOSS` is true.
pub const USE_PIPE_LOSS: bool = true;

/// What a material keeps of the MJ it passes on: `PipeTransportPower.powerResistance` is 0.05,
/// and `PipePowerGold` sets 0.005.
pub const fn resistance_of(material: Material) -> f32 {
    match material {
        Material::Gold => 0.005,
        _ => 0.05,
    }
}

/// What the pipe asks of a receiver on one side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Receiver {
    /// Its `powerRequest()`.
    pub ask: i32,
    /// Whether it takes power now (its `getPowerProvider()` is not null).
    pub takes: bool,
}

/// What the pipe asks of its neighbours.
pub trait Around {
    /// A conductive pipe that joins on this side (`instanceof TileGenericPipe`).
    fn pipe(&self, side: Direction) -> bool;
    /// A power receiver that is not a pipe on this side, if there is one.
    fn receiver(&self, side: Direction) -> Option<Receiver>;
}

/// What the glue must do after a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// `receive` on the pipe on `side`, from the side facing back (`receiveEnergy`).
    ToPipe { side: Direction, mj: f32 },
    /// Hand `mj` to the receiver on `side` (`prov.receiveEnergy`).
    ToMachine { side: Direction, mj: f32 },
    /// `request` on the pipe on `side`, from the side facing back (`requestEnergy`).
    Request { side: Direction, mj: i32 },
    /// The pipe blows up and is removed.
    Explode,
}

/// A conductive pipe's energy (`PipeTransportPower`): the stores and requests, now and next, and what the client draws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerPipe {
    /// `internalPower`: MJ per side for this interval.
    pub stored_now: [f32; 6],
    /// `internalNextPower`: MJ per side for the next interval.
    pub stored_next: [f32; 6],
    /// `powerQuery`: MJ asked of each side for this interval.
    pub query_now: [i32; 6],
    /// `nextPowerQuery`: MJ asked of each side for the next interval.
    pub query_next: [i32; 6],
    /// `displayPower`: bars per side, 0..=100.
    pub display: [i16; 6],
    pub overload: bool,
    /// The share kept back when MJ passes through (`powerResitance`).
    pub resistance: f32,
    /// The game time of the last step (`currentDate`).
    pub at: i64,
}

impl PowerPipe {
    /// A pipe placed at game time `now` (`initialize`).
    pub fn new(material: Material, now: i64) -> Self {
        Self {
            stored_now: [0.0; 6],
            stored_next: [0.0; 6],
            query_now: [0; 6],
            query_next: [0; 6],
            display: [0; 6],
            overload: false,
            resistance: resistance_of(material),
            at: now,
        }
    }

    /// Nothing in it and nothing asked of it: the same as a pipe just placed.
    pub fn is_idle(&self) -> bool {
        let asked = self.query_now.iter().chain(&self.query_next);
        let held = self.stored_now.iter().chain(&self.stored_next);
        asked.into_iter().all(|&mj| mj == 0) && held.into_iter().all(|&mj| mj <= 0.0)
    }

    /// The interval change (`step`), once per game time: what arrived is now, what was left is
    /// next, and a side nobody asked for loses 1 MJ.
    fn step(&mut self, now: i64) {
        if self.at == now {
            return;
        }
        self.at = now;
        self.query_now = self.query_next;
        self.query_next = [0; 6];
        std::mem::swap(&mut self.stored_now, &mut self.stored_next);
        for (q, s) in self.query_now.iter().zip(self.stored_next.iter_mut()) {
            if *q == 0 && *s > 0.0 {
                *s -= 1.0;
            }
        }
    }

    /// Takes `mj` in from `side` (`receiveEnergy`); true when that side reaches the explosion point.
    pub fn receive(&mut self, now: i64, side: Direction, mj: f32) -> bool {
        self.step(now);
        let kept = if USE_PIPE_LOSS {
            mj * (1.0 - self.resistance)
        } else {
            mj
        };
        let stored = &mut self.stored_next[side as usize];
        *stored += kept;
        *stored >= EXPLODE_AT
    }

    /// Asks `side` for `mj` (`requestEnergy`); it counts for the next interval.
    pub fn request(&mut self, now: i64, side: Direction, mj: i32) {
        self.step(now);
        self.query_next[side as usize] += mj;
    }

    /// One game tick (`updateEntity`): shares each side's MJ over the other sides that asked,
    /// asks the receivers for what they need, and passes the requests on to the pipes.
    pub fn tick(&mut self, now: i64, around: &impl Around) -> Vec<Action> {
        if self.stored_next.iter().any(|&mj| mj >= EXPLODE_AT) {
            return vec![Action::Explode];
        }
        self.step(now);
        self.display = [0; 6];
        let mut out = Vec::new();

        // Each side's MJ is split over the others by their requests (`div`, then `watts`).
        for (i, _) in Direction::ALL.into_iter().enumerate() {
            let total = self.stored_now[i];
            if total <= 0.0 {
                continue;
            }
            let div: f32 = Direction::ALL
                .into_iter()
                .enumerate()
                .filter(|&(j, to)| j != i && self.query_now[j] > 0 && takes_share(around, to))
                .map(|(j, _)| self.query_now[j] as f32)
                .sum();
            for (j, to) in Direction::ALL.into_iter().enumerate() {
                if j == i || self.query_now[j] <= 0 {
                    continue;
                }
                let watts = total / div * self.query_now[j] as f32;
                let action = if around.pipe(to) {
                    Action::ToPipe {
                        side: to,
                        mj: watts,
                    }
                } else {
                    match around.receiver(to) {
                        Some(r) if r.takes => Action::ToMachine {
                            side: to,
                            mj: watts,
                        },
                        _ => continue,
                    }
                };
                self.show(i, j, watts);
                self.stored_now[i] -= watts;
                out.push(action);
            }
        }

        // The bars the client draws, and the overload flag.
        let mut highest = 0.0_f32;
        for (i, side) in Direction::ALL.into_iter().enumerate() {
            let mj = self.stored_now[i];
            highest = highest.max(mj);
            let bars = (self.display[i] as f32).max((mj * 0.1).ceil());
            self.display[i] = bars.min(100.0) as i16;
            if let Some(r) = around.receiver(side) {
                if r.ask > 0 {
                    self.request(now, side, r.ask);
                }
            }
        }
        self.overload = highest > OVERLOAD_AT;

        // A side's requests are passed on to the pipes that join it (`transferQuery`).
        for (i, side) in Direction::ALL.into_iter().enumerate() {
            let transfer: i32 = (0..6).filter(|&j| j != i).map(|j| self.query_now[j]).sum();
            if transfer != 0 && around.pipe(side) {
                out.push(Action::Request { side, mj: transfer });
            }
        }
        out
    }

    /// Adds the bars for `mj` moved from side `a` to side `b` (`displayPower`).
    fn show(&mut self, a: usize, b: usize, mj: f32) {
        let bars = (mj * 0.1).ceil() as i16;
        self.display[a] = self.display[a].saturating_add(bars);
        self.display[b] = self.display[b].saturating_add(bars);
    }
}

/// Whether a side shares in the energy: a pipe or a receiver.
fn takes_share(around: &impl Around, side: Direction) -> bool {
    around.pipe(side) || around.receiver(side).is_some()
}
