//! The computer's clocks: `os.clock` ticks and recorded ingame day-time samples.
//!
//! Pure: no host, no world. The glue owns the two sampling sources — one
//! powered block-entity tick per tick, and the level's day time read when a
//! sample is first recorded — and this module owns what a suspended program's
//! deterministic replay may re-derive: samples are recorded by call order
//! (the slice-16 timers pattern), so the n-th clock read of a replayed run
//! answers the value its first pass recorded, byte for byte.

/// The recorded clock state of one computer invocation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clock {
    /// Powered ticks since the invocation started (reset by
    /// [`Clock::clear_invocation`], like the artefact's `OSAPI.startup`
    /// clearing its clock int at boot).
    pub ticks: i64,
    /// Tick counts recorded at each `os.clock()` call, in call order.
    pub clock_samples: Vec<i64>,
    /// Level day times recorded at each ingame `os.time`/`day`/`epoch`
    /// call, in call order (one sample serves all three reads).
    pub day_samples: Vec<i64>,
    clock_calls: usize,
    day_calls: usize,
}

impl Clock {
    /// Resets the per-run call counters; called when a tick seeds a run.
    pub fn begin_run(&mut self) {
        self.clock_calls = 0;
        self.day_calls = 0;
    }

    /// Ends the invocation: ticks and samples are forgotten (a load, a power
    /// cycle, or a finished program). Mirrors `OSAPI.startup` clearing the
    /// clock at boot.
    pub fn clear_invocation(&mut self) {
        self.ticks = 0;
        self.clock_samples.clear();
        self.day_samples.clear();
        self.begin_run();
    }

    /// Advances the tick counter by one powered tick.
    pub fn tick(&mut self) {
        self.ticks = self.ticks.saturating_add(1);
    }

    /// `os.clock()`: seconds since invocation start at 20 ticks per second
    /// (the artefact's `clock * 0.05`), recorded by call order.
    #[must_use]
    pub fn clock(&mut self) -> f64 {
        let sample = match self.clock_samples.get(self.clock_calls) {
            Some(sample) => *sample,
            None => {
                let sample = self.ticks;
                self.clock_samples.push(sample);
                sample
            }
        };
        self.clock_calls += 1;
        sample as f64 * 0.05
    }

    /// The recorded level day time for this call: the n-th ingame read of a
    /// run answers the n-th recorded sample; `now` is recorded (and
    /// answered) only when this run reaches past the recorded samples.
    #[must_use]
    pub fn day_time(&mut self, now: Option<i64>) -> Option<i64> {
        if let Some(sample) = self.day_samples.get(self.day_calls) {
            let sample = *sample;
            self.day_calls += 1;
            return Some(sample);
        }
        let now = now?;
        self.day_calls += 1;
        self.day_samples.push(now);
        Some(now)
    }
}

/// `os.time("ingame")` for a level day time: decimal hours, 6.0 at dawn
/// (`ServerComputer.getTimeOfDay`: `((dayTime + 6000) % 24000) / 1000`).
#[must_use]
pub fn ingame_time(day_time: i64) -> f64 {
    ((day_time + 6_000) % 24_000) as f64 / 1_000.0
}

/// `os.day("ingame")` for a level day time:
/// `(dayTime + 6000) / 24000 + 1` with truncating division, as Java does.
#[must_use]
pub fn ingame_day(day_time: i64) -> i64 {
    (day_time + 6_000) / 24_000 + 1
}

/// `os.epoch("ingame")` for a level day time, in milliseconds:
/// `day * 86400000 + (long)(time * 3600000)`.
#[must_use]
pub fn ingame_epoch(day_time: i64) -> i64 {
    ingame_day(day_time) * 86_400_000 + (ingame_time(day_time) * 3_600_000.0) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ingame_clock_derives_from_the_day_time_the_artefacts_way() {
        // Hand-computed from the javap formulas (see oslib-probe-0.2.30.md):
        // dayTime 0 is dawn (1000 of 24000 ticks to 7.0 at 1000 is one hour
        // past dawn); 18000 wraps past midnight into day 2 at CC 0.0.
        assert_eq!(ingame_time(0), 6.0);
        assert_eq!(ingame_day(0), 1);
        assert_eq!(ingame_epoch(0), 108_000_000);
        assert_eq!(ingame_time(1_000), 7.0);
        assert_eq!(ingame_day(1_000), 1);
        assert_eq!(ingame_epoch(1_000), 111_600_000);
        assert_eq!(ingame_time(18_000), 0.0);
        assert_eq!(ingame_day(18_000), 2);
        assert_eq!(ingame_epoch(18_000), 172_800_000);
        assert_eq!(ingame_time(18_100), 0.1);
        assert_eq!(ingame_day(18_100), 2);
    }

    #[test]
    fn clock_samples_replay_by_call_order() {
        let mut clock = Clock::default();
        for _ in 0..100 {
            clock.tick();
        }
        assert_eq!(clock.clock(), 5.0, "100 ticks at 20/s is 5 seconds");
        // A replay pass re-reads at a later tick count but answers the
        // recorded sample for the calls its first pass made.
        clock.begin_run();
        for _ in 0..40 {
            clock.tick();
        }
        assert_eq!(clock.clock(), 5.0, "the replayed first read is recorded");
        assert_eq!(clock.clock(), 7.0, "a new read past the prefix samples now");
        clock.clear_invocation();
        assert_eq!(clock.ticks, 0);
        assert_eq!(clock.clock(), 0.0, "a fresh invocation starts at zero");
    }

    #[test]
    fn day_samples_replay_by_call_order_without_resampling() {
        let mut clock = Clock::default();
        assert_eq!(clock.day_time(Some(1_000)), Some(1_000));
        clock.begin_run();
        assert_eq!(
            clock.day_time(Some(9_999)),
            Some(1_000),
            "the replayed read answers its recorded sample, not the host"
        );
        assert_eq!(
            clock.day_time(Some(9_999)),
            Some(9_999),
            "a read past the recorded prefix samples and records"
        );
        clock.begin_run();
        assert_eq!(clock.day_time(None), Some(1_000), "replay needs no host");
        assert_eq!(clock.day_time(None), Some(9_999), "both samples recorded");
        clock.clear_invocation();
        assert_eq!(clock.day_time(None), None, "cleared with the invocation");
    }
}
