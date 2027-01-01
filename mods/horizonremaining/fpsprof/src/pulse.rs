//! The minute's summary: counted with a few additions a frame, sent to the server once a minute.
//! Game-independent. The wire format is read by `fpsprof_server` (`src/wire.rs`, the same file).

use std::collections::HashMap;
use std::time::{Duration, Instant};

pub use crate::wire::Summary;

/// Frame lengths are counted in steps of a quarter of a millisecond, up to 256 ms.
const STEP_MS: f32 = 0.25;
const STEPS: usize = 1024;
/// A prediction is answered in a ping and a tick or two. A change that comes later than three
/// pings and this is somebody else's: the block was kept, and then broken or blown up.
const ANSWER: Duration = Duration::from_secs(1);
/// The most predictions remembered at once.
const PENDING_MAX: usize = 512;

/// Frame lengths of one minute, without keeping (or sorting) each of them.
pub struct Frames {
    count: Vec<u32>,
    /// Frames past the last step, summed.
    long: (u32, f64),
    n: u32,
    total_ms: f64,
    max_ms: f32,
    over: [u32; 3],
    /// Frames over 50 ms in which at least one chunk arrived.
    slow_with_chunks: u32,
}

impl Default for Frames {
    fn default() -> Self {
        Self {
            count: vec![0; STEPS],
            long: (0, 0.0),
            n: 0,
            total_ms: 0.0,
            max_ms: 0.0,
            over: [0; 3],
            slow_with_chunks: 0,
        }
    }
}

impl Frames {
    pub fn push(&mut self, ms: f32, chunks: u32) {
        self.n += 1;
        self.total_ms += f64::from(ms);
        self.max_ms = self.max_ms.max(ms);
        match self.count.get_mut((ms / STEP_MS) as usize) {
            Some(c) => *c += 1,
            None => self.long = (self.long.0 + 1, self.long.1 + f64::from(ms)),
        }
        for (o, limit) in self.over.iter_mut().zip([50.0, 100.0, 250.0]) {
            *o += u32::from(ms > limit);
        }
        self.slow_with_chunks += u32::from(ms > 50.0 && chunks > 0);
    }

    fn fps(&self) -> f64 {
        if self.n == 0 { 0.0 } else { f64::from(self.n) * 1000.0 / self.total_ms.max(0.001) }
    }

    /// The FPS of the slowest 1% of frames (their mean length).
    fn low1(&self) -> f64 {
        if self.n == 0 {
            return 0.0;
        }
        let want = self.n.div_ceil(100);
        let (mut left, mut sum) = (want, 0.0);
        if self.long.0 > 0 {
            let k = self.long.0.min(left);
            sum += self.long.1 / f64::from(self.long.0) * f64::from(k);
            left -= k;
        }
        for (i, &c) in self.count.iter().enumerate().rev() {
            if left == 0 {
                break;
            }
            let k = c.min(left);
            sum += (i as f64 + 0.5) * f64::from(STEP_MS) * f64::from(k);
            left -= k;
        }
        1000.0 * f64::from(want) / sum.max(0.001)
    }
}

/// Pings of one minute: sent, answered, and how much one differs from the next.
#[derive(Default)]
pub struct Pings {
    sent: u32,
    got: u32,
    sum: f64,
    max: f32,
    last: Option<f32>,
    delta: (u32, f64),
}

impl Pings {
    /// The next minute's: it goes on from this one's last ping.
    pub fn next(&self) -> Self {
        Self {
            last: self.last,
            ..Self::default()
        }
    }
    pub fn sent(&mut self) {
        self.sent += 1;
    }
    /// How long the server may take to put a block back, by the last ping.
    pub fn patience(&self) -> Duration {
        ANSWER + Duration::from_secs_f32(self.last.unwrap_or(0.0).clamp(0.0, 2000.0) * 0.003)
    }
    pub fn answered(&mut self, ms: f32) {
        self.got += 1;
        self.sum += f64::from(ms);
        self.max = self.max.max(ms);
        if let Some(last) = self.last.replace(ms) {
            self.delta = (self.delta.0 + 1, self.delta.1 + f64::from((ms - last).abs()));
        }
    }
}

/// The player's own block changes, shown before the server agreed, and those it took back.
pub struct Predictions<K, S> {
    pending: HashMap<K, (S, S, Instant)>,
    pub made: u32,
    pub undone: u32,
}

impl<K, S> Default for Predictions<K, S> {
    fn default() -> Self {
        Self { pending: HashMap::new(), made: 0, undone: 0 }
    }
}

impl<K: std::hash::Hash + Eq, S: PartialEq> Predictions<K, S> {
    pub fn predicted(&mut self, at: K, old: S, new: S, now: Instant) {
        self.made += 1;
        if self.pending.len() >= PENDING_MAX {
            self.pending.retain(|_, (_, _, t)| now - *t < 7 * ANSWER);
        }
        if self.pending.len() < PENDING_MAX {
            self.pending.insert(at, (old, new, now));
        }
    }

    /// The server changed a block: taken back when it is as it was before the prediction.
    pub fn from_server(&mut self, at: &K, old: &S, new: &S, now: Instant, patience: Duration) {
        if self.pending.is_empty() {
            return;
        }
        if let Some((before, shown, t)) = self.pending.remove(at)
            && now - t < patience
            && *new == before
            && *old == shown
        {
            self.undone += 1;
        }
    }
}

pub fn summary(
    seconds: f32,
    frames: &Frames,
    pings: &Pings,
    (made, undone): (u32, u32),
    chunks: u32,
    background_s: u32,
    render_distance: i32,
) -> Summary {
    let c = |v: f64| v.round().clamp(0.0, f64::from(u16::MAX)) as u16;
    Summary {
        seconds: c(f64::from(seconds)),
        background_s: c(f64::from(background_s)),
        fps_x10: c(frames.fps() * 10.0),
        low1_x10: c(frames.low1() * 10.0),
        max_ms: c(f64::from(frames.max_ms)),
        over50: c(f64::from(frames.over[0])),
        over100: c(f64::from(frames.over[1])),
        over250: c(f64::from(frames.over[2])),
        slow_with_chunks: c(f64::from(frames.slow_with_chunks)),
        chunks: c(f64::from(chunks)),
        ping: c(pings.sum / f64::from(pings.got.max(1))),
        ping_max: c(f64::from(pings.max)),
        jitter_x10: c(pings.delta.1 / f64::from(pings.delta.0.max(1)) * 10.0),
        pings_sent: c(f64::from(pings.sent)),
        pings_lost: c(f64::from(pings.sent.saturating_sub(pings.got))),
        blocks: c(f64::from(made)),
        blocks_undone: c(f64::from(undone)),
        render_distance: c(f64::from(render_distance)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_give_the_average_the_low_and_the_long_ones() {
        let mut f = Frames::default();
        for _ in 0..990 {
            f.push(10.0, 0);
        }
        for i in 0..10 {
            f.push(100.5, i % 2);
        }
        // 9900 + 1005 ms for 1000 frames.
        assert!((f.fps() - 91.7).abs() < 0.1, "{}", f.fps());
        assert!((f.low1() - 9.95).abs() < 0.1, "{}", f.low1());
        assert_eq!(f.over, [10, 10, 0]);
        assert_eq!(f.slow_with_chunks, 5);
        f.push(4000.0, 0);
        assert_eq!((f.max_ms, f.over[2]), (4000.0, 1));
        // The slowest 1% of 1001 frames are 11: one of 4000 ms and ten of about 100.
        assert!((f.low1() - 11_000.0 / 5006.0).abs() < 0.02, "{}", f.low1());
        assert_eq!(Frames::default().low1(), 0.0);
    }

    #[test]
    fn pings_give_jitter_and_loss() {
        let mut p = Pings::default();
        for ms in [100.0, 120.0, 90.0] {
            p.sent();
            p.answered(ms);
        }
        p.sent();
        assert_eq!(p.patience().as_millis(), 1270);
        let s = summary(60.0, &Frames::default(), &p, (3, 1), 7, 0, 12);
        assert_eq!((s.ping, s.ping_max, s.jitter_x10), (103, 120, 250));
        assert_eq!((s.pings_sent, s.pings_lost), (4, 1));
        assert_eq!((s.blocks, s.blocks_undone, s.chunks, s.render_distance), (3, 1, 7, 12));
        assert_eq!(Summary::read(&s.write()), Some(s));
    }

    #[test]
    fn only_a_block_put_back_as_it_was_is_undone() {
        let (t, mut p) = (Instant::now(), Predictions::default());
        p.predicted(1, "air", "stone", t);
        p.from_server(&1, &"stone", &"air", t, ANSWER);
        p.predicted(2, "air", "stairs", t);
        p.from_server(&2, &"stairs", &"stairs_corner", t, ANSWER);
        p.from_server(&3, &"stone", &"air", t, ANSWER);
        p.predicted(4, "air", "stone", t);
        p.from_server(&4, &"stone", &"air", t + ANSWER, ANSWER);
        assert_eq!((p.made, p.undone), (3, 1));
        for i in 0..2000 {
            p.predicted(i, "air", "stone", t);
        }
        assert!(p.pending.len() <= PENDING_MAX);
    }
}
