use super::connect::Material;
use crate::side::Direction;
use serde::{Deserialize, Serialize};

pub const EXPLODE_AT: f32 = 10_000.0;

pub const OVERLOAD_AT: f32 = 7_500.0;

pub const USE_PIPE_LOSS: bool = true;

pub const fn resistance_of(material: Material) -> f32 {
    match material {
        Material::Gold => 0.005,
        _ => 0.05,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Receiver {

    pub ask: i32,

    pub takes: bool,
}

pub trait Around {

    fn pipe(&self, side: Direction) -> bool;

    fn receiver(&self, side: Direction) -> Option<Receiver>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {

    ToPipe { side: Direction, mj: f32 },

    ToMachine { side: Direction, mj: f32 },

    Request { side: Direction, mj: i32 },

    Explode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerPipe {

    pub stored_now: [f32; 6],

    pub stored_next: [f32; 6],

    pub query_now: [i32; 6],

    pub query_next: [i32; 6],

    pub display: [i16; 6],
    pub overload: bool,

    pub resistance: f32,

    pub at: i64,
}

impl PowerPipe {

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

    pub fn is_idle(&self) -> bool {
        let asked = self.query_now.iter().chain(&self.query_next);
        let held = self.stored_now.iter().chain(&self.stored_next);
        asked.into_iter().all(|&mj| mj == 0) && held.into_iter().all(|&mj| mj <= 0.0)
    }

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

    pub fn request(&mut self, now: i64, side: Direction, mj: i32) {
        self.step(now);
        self.query_next[side as usize] += mj;
    }

    pub fn tick(&mut self, now: i64, around: &impl Around) -> Vec<Action> {
        if self.stored_next.iter().any(|&mj| mj >= EXPLODE_AT) {
            return vec![Action::Explode];
        }
        self.step(now);
        self.display = [0; 6];
        let mut out = Vec::new();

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

        for (i, side) in Direction::ALL.into_iter().enumerate() {
            let transfer: i32 = (0..6).filter(|&j| j != i).map(|j| self.query_now[j]).sum();
            if transfer != 0 && around.pipe(side) {
                out.push(Action::Request { side, mj: transfer });
            }
        }
        out
    }

    fn show(&mut self, a: usize, b: usize, mj: f32) {
        let bars = (mj * 0.1).ceil() as i16;
        self.display[a] = self.display[a].saturating_add(bars);
        self.display[b] = self.display[b].saturating_add(bars);
    }
}

fn takes_share(around: &impl Around, side: Direction) -> bool {
    around.pipe(side) || around.receiver(side).is_some()
}
