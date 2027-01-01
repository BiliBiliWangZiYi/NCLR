//! Pending `os.startTimer` timers and `os.setAlarm` alarms for one computer.
//!
//! Pure: no host, no world. Deadlines are **remaining ticks**, decremented once per
//! computer tick (the block-entity tick in `lib.rs`), so a pending timer survives a
//! save/reload with its remaining time intact and no absolute tick counter needs
//! persisting. A timer whose remaining ticks reach zero fires: the glue enqueues a
//! `timer` (or `alarm`) event carrying its id on the slice-12 queue.
//!
//! Replay: a suspended program is resumed by re-running its chunk (see
//! [`crate::runtime`]), so its `os.startTimer` calls happen again. Allocation is by
//! **call order within a run**: [`Timers::begin_run`] resets the call counters, and
//! the *n*-th `start` of a run answers the *n*-th started id without resurrecting a
//! timer that already fired or was cancelled, so a replayed program sees the same
//! ids it saw when it suspended. Cancellation is replay-stable the same way: the
//! first cancel of an id in a run answers `true` again on replay.

/// Ticks in one second of game time: the artefact schedules a timer `timeout`
/// seconds out at 20 ticks per second.
pub const TICKS_PER_SECOND: u64 = 20;

/// Ticks in one Minecraft day, for alarm arithmetic.
pub const TICKS_PER_DAY: i64 = 24_000;

/// How many timers/alarms one program invocation may hold at once. A recorded
/// bound, like the event queue's: the started-id lists are kept in the saved
/// compound for the whole invocation.
pub const MAX_PENDING: usize = 256;

/// What fired on a tick: a timer or an alarm, and its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// A `timer` event with this id is due.
    Timer(i64),
    /// An `alarm` event with this id is due.
    Alarm(i64),
}

/// One pending timer or alarm: its id and the ticks left until it fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    /// The id the program holds.
    pub id: i64,
    /// Ticks left; it fires on the tick that brings this to zero.
    pub left: u64,
    /// Whether this is an alarm (`alarm` event) rather than a timer.
    pub alarm: bool,
}

/// The timer state of one computer invocation: what is pending, what was started
/// (in call order, for replay), what was cancelled, and the next ids. The call
/// counters and cancel-seen sets are per-run and reset by [`Timers::begin_run`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timers {
    /// Timers/alarms not yet fired or cancelled, in creation order.
    pub pending: Vec<Pending>,
    /// Timer ids in the order `os.startTimer` calls started them this invocation.
    pub started: Vec<i64>,
    /// Timer ids cancelled this invocation.
    pub cancelled: Vec<i64>,
    /// The next timer id to allocate (never reused within a computer's life).
    pub next_timer: i64,
    /// Alarm ids in the order `os.setAlarm` calls started them this invocation.
    pub alarms_started: Vec<i64>,
    /// Alarm ids cancelled this invocation.
    pub alarms_cancelled: Vec<i64>,
    /// The next alarm id to allocate.
    pub next_alarm: i64,
    start_calls: usize,
    alarm_calls: usize,
    cancel_seen: Vec<i64>,
    alarm_cancel_seen: Vec<i64>,
}

impl Timers {
    /// Resets the per-run replay counters; called when a tick seeds a run.
    pub fn begin_run(&mut self) {
        self.start_calls = 0;
        self.alarm_calls = 0;
        self.cancel_seen.clear();
        self.alarm_cancel_seen.clear();
    }

    /// Ends the invocation: pending, started and cancelled are forgotten (a load,
    /// a power cycle, or a finished program). The next-id counters keep climbing,
    /// so an id is never reused by a later invocation of the same computer.
    pub fn clear_invocation(&mut self) {
        self.pending.clear();
        self.started.clear();
        self.cancelled.clear();
        self.alarms_started.clear();
        self.alarms_cancelled.clear();
        self.begin_run();
    }

    /// `os.startTimer(seconds)`: answers the timer's id, or an error message for a
    /// negative or non-finite timeout. A replayed call (past [`Timers::begin_run`])
    /// answers its recorded id without touching the pending set.
    pub fn start(&mut self, seconds: f64) -> Result<i64, String> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err("timeout must be a finite, non-negative number".to_owned());
        }
        if let Some(id) = self.started.get(self.start_calls) {
            let id = *id;
            self.start_calls += 1;
            return Ok(id);
        }
        if self.pending.iter().filter(|p| !p.alarm).count() >= MAX_PENDING {
            return Err("too many timers".to_owned());
        }
        self.next_timer += 1;
        let id = self.next_timer;
        // The artefact converts seconds to ticks at 20 per second.
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        let left = (seconds * TICKS_PER_SECOND as f64) as u64;
        self.pending.push(Pending {
            id,
            left,
            alarm: false,
        });
        self.started.push(id);
        self.start_calls += 1;
        Ok(id)
    }

    /// `os.cancelTimer(id)`: `true` when a pending timer was cancelled (or this is
    /// the replay of that cancel), `false` for an unknown, fired or already
    /// cancelled-in-this-run id.
    pub fn cancel(&mut self, id: i64) -> bool {
        Self::cancel_in(
            &mut self.pending,
            false,
            id,
            &mut self.cancelled,
            &mut self.cancel_seen,
        )
    }

    /// `os.setAlarm(time)`: `time` is the artefact's decimal-hours clock
    /// (`os.time()`: 6.0 at dawn, 12.0 at noon), `now_day_ticks` is the level's
    /// day time in ticks. Answers the alarm's id.
    pub fn set_alarm(&mut self, time: f64, now_day_ticks: i64) -> Result<i64, String> {
        let Some(left) = alarm_remaining(time, now_day_ticks) else {
            return Err("time must be a number in [0, 24)".to_owned());
        };
        if let Some(id) = self.alarms_started.get(self.alarm_calls) {
            let id = *id;
            self.alarm_calls += 1;
            return Ok(id);
        }
        if self.pending.iter().filter(|p| p.alarm).count() >= MAX_PENDING {
            return Err("too many alarms".to_owned());
        }
        self.next_alarm += 1;
        let id = self.next_alarm;
        self.pending.push(Pending {
            id,
            left,
            alarm: true,
        });
        self.alarms_started.push(id);
        self.alarm_calls += 1;
        Ok(id)
    }

    /// `os.cancelAlarm(id)`: the alarm half of [`Timers::cancel`].
    pub fn cancel_alarm(&mut self, id: i64) -> bool {
        Self::cancel_in(
            &mut self.pending,
            true,
            id,
            &mut self.alarms_cancelled,
            &mut self.alarm_cancel_seen,
        )
    }

    /// The shared cancel rule: removing a pending entry records the cancel; a
    /// recorded cancel answers `true` once per run (its replay) and never twice.
    fn cancel_in(
        pending: &mut Vec<Pending>,
        alarm: bool,
        id: i64,
        cancelled_out: &mut Vec<i64>,
        seen: &mut Vec<i64>,
    ) -> bool {
        if let Some(at) = pending
            .iter()
            .position(|entry| entry.alarm == alarm && entry.id == id)
        {
            pending.remove(at);
            cancelled_out.push(id);
            seen.push(id);
            return true;
        }
        if cancelled_out.contains(&id) && !seen.contains(&id) {
            seen.push(id);
            return true;
        }
        false
    }

    /// Advances every pending timer/alarm by one tick, answering what fired this
    /// tick in creation order. A timer started with no ticks left fires here, on
    /// the first tick after it was started.
    pub fn tick(&mut self) -> Vec<Due> {
        let mut due = Vec::new();
        let mut still = Vec::with_capacity(self.pending.len());
        for mut entry in self.pending.drain(..) {
            entry.left = entry.left.saturating_sub(1);
            if entry.left == 0 {
                due.push(if entry.alarm {
                    Due::Alarm(entry.id)
                } else {
                    Due::Timer(entry.id)
                });
            } else {
                still.push(entry);
            }
        }
        self.pending = still;
        due
    }
}

/// The ticks from `now_day_ticks` until the artefact clock reads `time` (decimal
/// hours: 0.0 is midnight, 6.0 dawn, 12.0 noon, so day tick 0 — dawn — is CC time
/// 6.0 and one CC hour is 1000 ticks). An alarm for exactly now waits a full day,
/// as the artefact's crossing check does. `None` for a time outside `[0, 24)`.
#[must_use]
pub fn alarm_remaining(time: f64, now_day_ticks: i64) -> Option<u64> {
    if !time.is_finite() || !(0.0..24.0).contains(&time) {
        return None;
    }
    // One CC hour is 1000 ticks and CC 6.0 is dawn (day tick 0).
    let target = ((time - 6.0) * 1000.0).round() as i64;
    let target = target.rem_euclid(TICKS_PER_DAY);
    let now = now_day_ticks.rem_euclid(TICKS_PER_DAY);
    let remaining = (target - now).rem_euclid(TICKS_PER_DAY);
    #[allow(clippy::cast_sign_loss)]
    let remaining = if remaining == 0 {
        TICKS_PER_DAY as u64
    } else {
        remaining as u64
    };
    Some(remaining)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timer_fires_after_its_delay_in_ticks() {
        let mut timers = Timers::default();
        let id = timers.start(1.0).expect("a one-second timer starts");
        assert_eq!(id, 1);
        for _ in 0..19 {
            assert!(timers.tick().is_empty(), "nothing is due before its second");
        }
        assert_eq!(timers.tick(), vec![Due::Timer(1)]);
        assert!(timers.pending.is_empty());
        assert!(
            timers.tick().is_empty(),
            "a fired timer does not fire again"
        );
    }

    #[test]
    fn a_zero_delay_timer_fires_on_the_next_tick() {
        let mut timers = Timers::default();
        let id = timers.start(0.0).expect("a zero timer starts");
        assert_eq!(timers.tick(), vec![Due::Timer(id)]);
    }

    #[test]
    fn timers_fire_in_expiry_order_across_ticks() {
        let mut timers = Timers::default();
        let slow = timers.start(0.1).expect("slow starts"); // 2 ticks
        let fast = timers.start(0.05).expect("fast starts"); // 1 tick
        assert_eq!(timers.tick(), vec![Due::Timer(fast)]);
        assert_eq!(timers.tick(), vec![Due::Timer(slow)]);
    }

    #[test]
    fn replaying_a_start_answers_the_same_id_without_rescheduling() {
        let mut timers = Timers::default();
        let id = timers.start(1.0).expect("starts");
        for _ in 0..5 {
            timers.tick();
        }
        timers.begin_run();
        // The resumed program re-runs its startTimer call: same id, and the
        // pending remainder is the original 15 ticks, not a fresh 20.
        assert_eq!(timers.start(1.0).expect("replay starts"), id);
        assert_eq!(timers.pending.len(), 1);
        assert_eq!(timers.pending[0].left, 15);
        for _ in 0..14 {
            assert!(timers.tick().is_empty());
        }
        assert_eq!(timers.tick(), vec![Due::Timer(id)]);
    }

    #[test]
    fn a_cancelled_timer_never_fires_and_its_cancel_replays_true() {
        let mut timers = Timers::default();
        let id = timers.start(1.0).expect("starts");
        assert!(timers.cancel(id), "cancelling a pending timer answers true");
        for _ in 0..25 {
            assert!(timers.tick().is_empty(), "a cancelled timer never fires");
        }
        // Replay: the start answers the same id (but does not resurrect it) and
        // the cancel answers true once more in this run — and only once.
        timers.begin_run();
        assert_eq!(timers.start(1.0).expect("replay"), id);
        assert!(
            timers.pending.is_empty(),
            "replay does not resurrect a cancelled timer"
        );
        assert!(timers.cancel(id), "the replayed cancel answers true again");
        assert!(
            !timers.cancel(id),
            "a second cancel in one run answers false"
        );
    }

    #[test]
    fn cancelling_an_unknown_or_fired_timer_is_false() {
        let mut timers = Timers::default();
        assert!(!timers.cancel(99));
        let id = timers.start(0.05).expect("starts");
        timers.tick();
        assert!(!timers.cancel(id), "a fired timer cannot be cancelled");
    }

    #[test]
    fn a_negative_or_nonfinite_timeout_is_refused() {
        let mut timers = Timers::default();
        assert!(timers.start(-1.0).is_err());
        assert!(timers.start(f64::NAN).is_err());
        assert!(timers.start(f64::INFINITY).is_err());
        assert!(timers.pending.is_empty());
    }

    #[test]
    fn an_alarm_counts_down_to_its_clock_time_and_wraps_the_day() {
        // Dawn is day tick 0 and CC time 6.0; 6.1 is 100 ticks later.
        assert_eq!(alarm_remaining(6.1, 0), Some(100));
        // Noon (CC 12.0) is day tick 6000.
        assert_eq!(alarm_remaining(12.0, 0), Some(6_000));
        // An alarm for the current clock time waits a full day.
        assert_eq!(alarm_remaining(6.0, 0), Some(24_000));
        // Past midnight wraps: CC 0.1 is day tick 18100.
        assert_eq!(alarm_remaining(0.1, 0), Some(18_100));
        assert_eq!(alarm_remaining(6.1, 23_900), Some(200));
        assert_eq!(alarm_remaining(-0.5, 0), None);
        assert_eq!(alarm_remaining(24.0, 0), None);
        assert_eq!(alarm_remaining(f64::NAN, 0), None);
    }

    #[test]
    fn an_alarm_fires_with_its_own_event_and_cancels_separately() {
        let mut timers = Timers::default();
        let alarm = timers.set_alarm(6.1, 0).expect("alarm sets");
        let timer = timers.start(0.05).expect("timer starts");
        assert_eq!(timers.tick(), vec![Due::Timer(timer)]);
        for _ in 0..98 {
            assert!(timers.tick().is_empty());
        }
        assert_eq!(timers.tick(), vec![Due::Alarm(alarm)]);

        let mut timers = Timers::default();
        let alarm = timers.set_alarm(6.1, 0).expect("alarm sets");
        assert!(timers.cancel_alarm(alarm));
        assert!(
            !timers.cancel(alarm),
            "timer ids and alarm ids are separate spaces"
        );
        timers.begin_run();
        assert_eq!(timers.set_alarm(6.1, 0).expect("replay"), alarm);
        assert!(
            timers.pending.is_empty(),
            "replay does not resurrect a cancelled alarm"
        );
        assert!(
            timers.cancel_alarm(alarm),
            "the replayed alarm cancel answers true"
        );
    }

    #[test]
    fn a_new_invocation_forgets_started_ids_but_never_reuses_them() {
        let mut timers = Timers::default();
        let first = timers.start(1.0).expect("starts");
        timers.clear_invocation();
        let second = timers.start(1.0).expect("starts again");
        assert_eq!(second, first + 1);
        assert_eq!(timers.pending.len(), 1);
    }
}
