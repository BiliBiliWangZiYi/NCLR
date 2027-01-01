// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! Twirls: a roll in flight on a key, eased in and out (the original's `twirling` package: the
//! ease types, `Twirl`, `TwirlData` and the input side of `TwirlManager`). No game code here: the
//! client feeds it the clock and the keys, sends what it says to send and reads the angle back.

use std::f64::consts::{PI, TAU};

/// The original's `EaseType`s, in the order its config lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    Back,
    Cubic,
    Elastic,
    Expo,
    Linear,
    Random,
    Sine,
}

pub const EASES: [Ease; 7] = [
    Ease::Back,
    Ease::Cubic,
    Ease::Elastic,
    Ease::Expo,
    Ease::Linear,
    Ease::Random,
    Ease::Sine,
];

/// A cheap random number for the Random ease, 0..1, from a shared counter.
fn random01() -> f64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEED: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut x = SEED.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

impl Ease {
    pub fn id(self) -> &'static str {
        match self {
            Ease::Back => "Back",
            Ease::Cubic => "Cubic",
            Ease::Elastic => "Elastic",
            Ease::Expo => "Expo",
            Ease::Linear => "Linear",
            Ease::Random => "Random",
            Ease::Sine => "Sine",
        }
    }
    pub fn index(self) -> u8 {
        EASES.iter().position(|e| *e == self).unwrap_or(4) as u8
    }
    pub fn from_index(i: u8) -> Ease {
        EASES.get(i as usize).copied().unwrap_or(Ease::Linear)
    }

    pub fn ease_in(self, t: f64) -> f64 {
        if self == Ease::Random {
            return random01() * 3.0;
        }
        if self == Ease::Linear {
            return t;
        }
        if t < 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Ease::Back => {
                let s = 2.594_909_5;
                t * t * (t * (s + 1.0) - s)
            }
            Ease::Cubic => t * t * t,
            Ease::Elastic => {
                let p = 0.45;
                -(2f64.powf(10.0 * (t - 1.0))) * ((2.0 * PI * (t - 1.0 - p / 4.0)) / p).sin()
            }
            Ease::Expo => 2f64.powf(10.0 * t - 10.0) - 0.001,
            Ease::Sine => 1.0 - (PI * 0.5 * t).cos(),
            Ease::Linear | Ease::Random => t,
        }
    }

    pub fn ease_out(self, t: f64) -> f64 {
        if self == Ease::Random {
            return if t >= 1.0 { 1.0 } else { random01() * 3.0 };
        }
        if self == Ease::Linear {
            return t;
        }
        if t < 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Ease::Back => {
                let s = 2.594_909_5;
                (t - 1.0).powi(2) * ((t - 1.0) * (s + 1.0) + s) + 1.0
            }
            Ease::Cubic => (t - 1.0).powi(3) + 1.0,
            Ease::Elastic => {
                let p = 0.45;
                2f64.powf(-10.0 * t) * ((2.0 * PI * (t - p / 4.0)) / p).sin() + 1.0
            }
            Ease::Expo => 1.001 * -(2f64.powf(-10.0 * t)) + 1.0,
            Ease::Sine => (PI * 0.5 * t).sin(),
            Ease::Linear | Ease::Random => t,
        }
    }

    pub fn ease_in_out(self, t: f64) -> f64 {
        if self == Ease::Random {
            return random01() * 3.0;
        }
        if self == Ease::Linear {
            return t;
        }
        if t < 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Ease::Back => {
                let s = 2.594_909_5;
                if t <= 0.5 {
                    2.0 * t * t * (2.0 * t * (s + 1.0) - s)
                } else {
                    0.5 * (2.0 * t - 2.0).powi(2) * ((2.0 * t - 2.0) * (s + 1.0) + s) + 1.0
                }
            }
            Ease::Cubic => {
                if t <= 0.5 {
                    4.0 * t.powi(3)
                } else {
                    4.0 * (t - 1.0).powi(3) + 1.0
                }
            }
            Ease::Elastic => {
                let p = 0.45;
                let sin = (2.0 * PI * (2.0 * t - 1.1125) / p).sin();
                if t <= 0.5 {
                    -0.5 * 2f64.powf(20.0 * t - 10.0) * sin
                } else {
                    0.5 * 2f64.powf(-20.0 * t + 10.0) * sin
                }
            }
            Ease::Expo => {
                if t <= 0.5 {
                    0.5 * 2f64.powf(20.0 * t - 10.0) - 0.0005
                } else {
                    0.50025 * -(2f64.powf(-20.0 * t + 10.0)) + 1.0
                }
            }
            Ease::Sine => 0.5 - 0.5 * (PI * t).cos(),
            Ease::Linear | Ease::Random => t,
        }
    }

    pub fn mult(self) -> f64 {
        match self {
            Ease::Back => 2.9931,
            Ease::Cubic => 1.9099,
            Ease::Elastic => 4.4127,
            Ease::Expo => 4.4171,
            Ease::Linear => 0.6366,
            Ease::Random | Ease::Sine => 1.0,
        }
    }
    pub fn flip_time(self) -> f64 {
        if self == Ease::Back { 0.518_781 } else { 2.0 }
    }
    pub fn flip_start(self) -> f64 {
        if self == Ease::Back { 0.481_219 } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    In,
    Out,
    Both,
}

impl Mode {
    pub fn index(self) -> u8 {
        match self {
            Mode::In => 0,
            Mode::Out => 1,
            Mode::Both => 2,
        }
    }
    pub fn from_index(i: u8) -> Mode {
        match i {
            0 => Mode::In,
            1 => Mode::Out,
            _ => Mode::Both,
        }
    }
}

/// The axis a twirl turns about: 0 X, 1 Y (a roll along the flight, the default), 2 Z.
pub type Axis = u8;

/// The original's `AxisType`, as the settings list it: Y, X, Z, Random.
pub fn axis_of_setting(index: u32) -> Axis {
    match index {
        1 => 0,
        2 => 2,
        3 => match (random01() * 3.0) as u8 {
            0 => 0,
            1 => 2,
            _ => 1,
        },
        _ => 1,
    }
}

/// One twirl (the original's `Twirl` record).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Twirl {
    pub ease: Ease,
    pub direction: i8,
    pub time_ms: i64,
    pub mode: Mode,
    pub axis: Axis,
    pub offset: f64,
}

/// A twirl key's settings: twirl one or two.
#[derive(Clone, Copy, Debug)]
pub struct TwirlSetup {
    pub ease: Ease,
    pub seconds: f64,
    pub axis: Axis,
}

/// One player's twirls (the original's `TwirlData`).
#[derive(Clone, Debug)]
pub struct TwirlData {
    pub stagnant: bool,
    pub is_client: bool,
    has_sent: bool,
    pub progress: f64,
    offset: f64,
    prev_tick_baked: f64,
    baked: f64,
    pre_packet_progress: f64,
    prev_progress: f64,
    grace_ticks: i32,
    eased: f64,
    start_ms: i64,
    pub direction: i8,
    pub last_axis: Option<Axis>,
    pub queue: Vec<Twirl>,
}

const PACKET_SEND_PROGRESS_TIME: f64 = 0.75;

impl TwirlData {
    pub fn new(now_ms: i64, is_client: bool) -> Self {
        Self {
            stagnant: false,
            is_client,
            has_sent: false,
            progress: 0.0,
            offset: 0.0,
            prev_tick_baked: 0.0,
            baked: 0.0,
            pre_packet_progress: 0.0,
            prev_progress: 0.0,
            grace_ticks: 0,
            eased: 0.0,
            start_ms: now_ms,
            direction: 0,
            last_axis: None,
            queue: Vec::new(),
        }
    }

    /// `updateTwirl`, once a client tick. Twirls this client should send the server are pushed
    /// on `send`.
    pub fn update(&mut self, now: i64, send: &mut Vec<Twirl>) {
        if self.queue.is_empty() {
            self.handle_empty_queue(now);
            self.stagnant = self.grace_ticks <= 0;
            return;
        }
        self.prev_tick_baked = self.baked;
        self.pre_packet_progress = self.prev_progress;
        self.prev_progress = self.progress;
        let curr = self.queue[0];
        self.last_axis = Some(curr.axis);
        let flip = curr.ease.flip_time();
        let packet_grace = if self.queue.len() > 1 && curr.mode == Mode::Out && flip > 0.0 && flip < 1.0
        {
            flip
        } else {
            PACKET_SEND_PROGRESS_TIME
        };
        let time = curr.time_ms.max(1) as f64;
        self.progress = self.offset + (now - self.start_ms) as f64 / time;
        if self.progress > 1.0 {
            let to_end = (1.0 - self.offset) * time;
            let overshoot = (now - self.start_ms) as f64 - to_end;
            if self.queue.len() == 1 {
                self.progress = 1.0;
                self.direction = curr.direction;
                self.eased = self.do_ease();
                self.baked = (self.eased + curr.offset) * f64::from(self.direction);
                self.next_twirl(now, 0.0, 0.0, send);
                return;
            }
            self.next_twirl(now, 0.0, overshoot, send);
        } else if self.is_client && self.progress > packet_grace && !self.has_sent && self.queue.len() > 1 {
            protected(self.queue[1], send);
            self.has_sent = true;
        } else if self.queue.len() > 1 && curr.mode == Mode::Out {
            let next = self.queue[1];
            if curr.direction != next.direction
                && curr.axis == next.axis
                && curr.ease == next.ease
                && self.pre_packet_progress <= flip
                && self.offset + ((now + 25) - self.start_ms) as f64 / time >= flip
            {
                self.next_twirl(now, next.ease.flip_start(), 0.0, send);
            }
        }
        self.direction = self.queue.first().map_or(1, |t| t.direction);
        self.eased = self.do_ease();
        self.baked = (self.eased + self.queue.first().map_or(0.0, |t| t.offset)) * f64::from(self.direction);
    }

    fn next_twirl(&mut self, now: i64, offset: f64, overshoot: f64, send: &mut Vec<Twirl>) {
        if !self.queue.is_empty() {
            self.queue.remove(0);
        }
        self.progress = offset;
        self.offset = offset;
        if let Some(next) = self.queue.first().copied() {
            self.start_ms = now - overshoot as i64;
            if self.is_client && !self.has_sent {
                protected(next, send);
            }
            self.progress = self.offset + (now - self.start_ms) as f64 / next.time_ms.max(1) as f64;
        } else {
            self.start_ms = now;
            self.grace_ticks = 10;
        }
        self.has_sent = false;
    }

    fn handle_empty_queue(&mut self, now: i64) {
        self.start_ms = now;
        if self.grace_ticks > 0 {
            self.grace_ticks -= 1;
            self.prev_tick_baked = self.baked;
            return;
        }
        self.eased = 0.0;
        self.baked = 0.0;
        self.prev_tick_baked = 0.0;
    }

    fn do_ease(&self) -> f64 {
        let Some(curr) = self.queue.first() else {
            return 0.0;
        };
        match curr.mode {
            Mode::In => curr.ease.ease_in(self.progress) / 2.0,
            Mode::Out => 0.5 + curr.ease.ease_out(self.progress) / 2.0,
            Mode::Both => curr.ease.ease_in_out(self.progress),
        }
    }

    /// `getEasedTwirlAngleRadians`: `Mth.rotLerpRad` between the last two ticks.
    pub fn angle(&self, partial: f64) -> f64 {
        let (a, b) = (self.prev_tick_baked * TAU, self.baked * TAU);
        let mut d = (b - a) % TAU;
        if d < -PI {
            d += TAU;
        }
        if d >= PI {
            d -= TAU;
        }
        a + partial * d
    }

    pub fn axis(&self) -> Axis {
        self.queue.first().map(|t| t.axis).or(self.last_axis).unwrap_or(1)
    }

    /// `getTwirlAOAProgress`.
    pub fn aoa_progress(&self) -> f64 {
        match self.queue.first() {
            None => 0.0,
            Some(t) => match t.mode {
                Mode::Both => 1.0,
                Mode::In => self.progress,
                Mode::Out => 1.0 - self.progress,
            },
        }
    }

    pub fn is_rolling(&self) -> bool {
        !self.queue.is_empty()
    }

    /// `sendEaseInOutTwirl`.
    fn ease_in_out(&mut self, direction: i8, setup: TwirlSetup, send: &mut Vec<Twirl>) {
        let half = (setup.seconds * 1000.0 * setup.ease.mult() / 2.0) as i64;
        let first = Twirl {
            ease: setup.ease,
            direction,
            time_ms: half,
            mode: Mode::In,
            axis: setup.axis,
            offset: 0.0,
        };
        self.queue.push(first);
        if self.queue.len() == 1 {
            send.push(first);
        }
        self.queue.push(Twirl { mode: Mode::Out, ..first });
    }

    /// `alternatingTwirlInput`.
    pub fn alternating(&mut self, setup: TwirlSetup, send: &mut Vec<Twirl>) {
        if self.queue.len() > 1 {
            return;
        }
        let direction = if self.queue.is_empty() { 1 } else { -self.direction };
        self.ease_in_out(direction, setup, send);
    }

    /// `holdTwirlSend`.
    pub fn hold(&mut self, direction: i8, setup: TwirlSetup, send: &mut Vec<Twirl>) {
        if self.queue.len() > 1 {
            if direction == self.direction && self.axis() == setup.axis {
                self.add_in_between_linear((setup.seconds * 1000.0) as i64, send);
            } else if self.queue.len() < 3 {
                self.ease_in_out(direction, setup, send);
            }
        } else {
            self.ease_in_out(direction, setup, send);
        }
    }

    /// `addInBetweenLinearTwirl`.
    fn add_in_between_linear(&mut self, time_ms: i64, send: &mut Vec<Twirl>) {
        if self.queue.len() != 2 || self.has_sent || self.progress < 0.6 {
            return;
        }
        let first = self.queue[0];
        let ease = if first.ease == Ease::Random { Ease::Random } else { Ease::Linear };
        let twirl = Twirl {
            ease,
            direction: first.direction,
            time_ms: time_ms / 2,
            mode: Mode::Both,
            axis: first.axis,
            offset: 0.5,
        };
        send.push(twirl);
        let at = self.queue.len() - 1;
        self.queue.insert(at, twirl);
    }
}

/// `sendProtectedTwirlPacket`: the in-between twirls are sent when they are made.
fn protected(twirl: Twirl, send: &mut Vec<Twirl>) {
    if twirl.mode != Mode::Both {
        send.push(twirl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(ease: Ease) -> TwirlSetup {
        TwirlSetup { ease, seconds: 0.67, axis: 1 }
    }

    #[test]
    fn eases_start_at_zero_and_end_at_one() {
        for e in EASES {
            if e == Ease::Random {
                continue;
            }
            assert!(e.ease_in(0.0).abs() < 0.01, "{e:?}");
            assert_eq!(e.ease_in(1.0), 1.0);
            assert_eq!(e.ease_out(1.0), 1.0);
            assert!(e.ease_in_out(0.0).abs() < 0.01);
            assert!((e.ease_in_out(0.5) - 0.5).abs() < 0.02, "{e:?} {}", e.ease_in_out(0.5));
        }
    }

    #[test]
    fn a_twirl_turns_once_round_and_ends() {
        let mut d = TwirlData::new(0, true);
        let mut sent = Vec::new();
        d.alternating(setup(Ease::Sine), &mut sent);
        assert_eq!(sent.len(), 1);
        assert_eq!(d.queue.len(), 2);
        let mut most = 0.0f64;
        let mut now = 0;
        for _ in 0..200 {
            now += 50;
            d.update(now, &mut sent);
            most = most.max(d.baked.abs());
        }
        assert!((most - 1.0).abs() < 1e-9, "{most}");
        assert!(d.stagnant);
        assert_eq!(d.angle(1.0), 0.0);
        // The second half was sent too.
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1].mode, Mode::Out);
    }

    #[test]
    fn alternating_twirls_change_direction() {
        let mut d = TwirlData::new(0, true);
        let mut sent = Vec::new();
        d.alternating(setup(Ease::Back), &mut sent);
        d.update(50, &mut sent);
        let first = d.direction;
        // Mid-twirl the queue is full: a second press waits.
        d.alternating(setup(Ease::Back), &mut sent);
        assert_eq!(d.queue.len(), 2);
        let mut now = 50;
        while d.queue.len() > 1 {
            now += 50;
            d.update(now, &mut sent);
        }
        d.alternating(setup(Ease::Back), &mut sent);
        assert_eq!(d.queue.len(), 3);
        assert_eq!(d.queue[2].direction, -first);
    }

    #[test]
    fn holding_adds_linear_turns_in_between() {
        let mut d = TwirlData::new(0, true);
        let mut sent = Vec::new();
        let mut now = 0;
        let mut both = 0;
        for _ in 0..60 {
            d.hold(1, setup(Ease::Linear), &mut sent);
            now += 50;
            d.update(now, &mut sent);
            both = both.max(d.queue.iter().filter(|t| t.mode == Mode::Both).count());
        }
        assert!(both >= 1);
        assert!(sent.iter().any(|t| t.mode == Mode::Both));
    }

    #[test]
    fn indices_round_trip() {
        for e in EASES {
            assert_eq!(Ease::from_index(e.index()), e);
        }
        for m in [Mode::In, Mode::Out, Mode::Both] {
            assert_eq!(Mode::from_index(m.index()), m);
        }
    }
}
