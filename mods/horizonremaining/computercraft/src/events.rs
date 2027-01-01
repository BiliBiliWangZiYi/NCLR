//! The computer's event queue: the events a running program can pull with `os.pullEvent`.
//!
//! Pure: no host, no world. A program's run is **resumed by deterministic replay** (see
//! `runtime::run_events_with`): the queue is the program's only stateful input, so re-running
//! the chunk with the same event prefix reaches the same suspended `pullEvent` with the same
//! scopes. The tick only re-runs a waiting program when [`ready_to_run`] says a matching
//! event has arrived since it suspended, so a program that never receives cannot wedge the
//! tick — that (a per-tick resume) plus the run's own step budget is the bounding mechanism.

use crate::runtime::LuaValue;

/// How many events one program invocation keeps. The queue is replayed from its head on every
/// resume, so it is bounded like every other buffer this port keeps; enqueuing past the bound
/// drops the oldest event (a recorded deviation from upstream's larger queue).
pub const MAX_EVENTS: usize = 64;

/// The event a modem packet delivers to a program that holds its channel open.
pub const MODEM_MESSAGE: &str = "modem_message";

/// The event a rednet message delivers (`rednet.receive` pulls these).
pub const REDNET_MESSAGE: &str = "rednet_message";

/// The event a due `os.startTimer` timer delivers, carrying its id.
pub const TIMER: &str = "timer";

/// The event a reached `os.setAlarm` alarm delivers, carrying its id.
pub const ALARM: &str = "alarm";

/// One queued event: its name and the arguments `os.pullEvent` returns after the name.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The event's name (`modem_message`).
    pub name: String,
    /// The event's arguments, in the order `os.pullEvent` returns them.
    pub args: Vec<LuaValue>,
}

impl Event {
    /// The `modem_message` a packet delivers: the artefact's arguments are
    /// `event, side, channel, replyChannel, message, distance`, and this port's
    /// per-computer `side` is the receiver's own modem side, which the router does not
    /// carry, so the arguments are `channel, replyChannel, message, distance` — exactly
    /// the values the terminal line and `print(c, m)` in the brief's program read.
    #[must_use]
    pub fn modem_message(channel: i32, reply_channel: i32, message: &str, distance: f64) -> Self {
        Self {
            name: MODEM_MESSAGE.to_owned(),
            args: vec![
                LuaValue::Number(f64::from(channel)),
                LuaValue::Number(f64::from(reply_channel)),
                LuaValue::Str(message.to_owned()),
                LuaValue::Number(distance),
            ],
        }
    }

    /// The `rednet_message` a `rednet.send` delivers: the artefact's arguments
    /// are `senderId, message, protocol` (protocol `nil` when none was given).
    #[must_use]
    pub fn rednet_message(sender: i64, message: LuaValue, protocol: Option<&str>) -> Self {
        Self {
            name: REDNET_MESSAGE.to_owned(),
            args: vec![
                LuaValue::Number(sender as f64),
                message,
                protocol.map_or(LuaValue::Nil, |text| LuaValue::Str(text.to_owned())),
            ],
        }
    }

    /// The `timer` event a due `os.startTimer` delivers: the artefact's arguments
    /// are `event, timerId`.
    #[must_use]
    pub fn timer(id: i64) -> Self {
        Self {
            name: TIMER.to_owned(),
            args: vec![LuaValue::Number(id as f64)],
        }
    }

    /// The `alarm` event a reached `os.setAlarm` delivers: the artefact's
    /// arguments are `event, alarmId`.
    #[must_use]
    pub fn alarm(id: i64) -> Self {
        Self {
            name: ALARM.to_owned(),
            args: vec![LuaValue::Number(id as f64)],
        }
    }

    /// Whether this is the `timer` event carrying `id`.
    #[must_use]
    pub fn is_timer(&self, id: i64) -> bool {
        self.name == TIMER && self.args.first() == Some(&LuaValue::Number(id as f64))
    }

    /// Whether this event is the one `filter` asks for (`None` asks for any event).
    #[must_use]
    pub fn matches(&self, filter: Option<&str>) -> bool {
        filter.is_none_or(|asked| asked == self.name)
    }

    /// Every value `os.pullEvent` returns for this event: its name first, then its arguments
    /// — the Lua multiple return `local t,c,r,m = os.pullEvent('modem_message')` binds.
    #[must_use]
    pub fn values(&self) -> Vec<LuaValue> {
        let mut values = Vec::with_capacity(self.args.len() + 1);
        values.push(LuaValue::Str(self.name.clone()));
        values.extend(self.args.iter().cloned());
        values
    }
}

/// Pulls the first event at or after `cursor` that `filter` matches (`None` matches any):
/// the event, and the cursor just past it. Events the filter does not match stay queued for
/// a later pull that asks for them; `None` when no queued event matches yet.
#[must_use]
pub fn pull(events: &[Event], cursor: usize, filter: Option<&str>) -> Option<(usize, Event)> {
    let at = events
        .iter()
        .skip(cursor)
        .position(|event| event.matches(filter))?
        + cursor;
    Some((at + 1, events[at].clone()))
}

/// Pulls the first `rednet_message` at or after `cursor` whose protocol matches
/// `protocol` (`None` takes any), for `rednet.receive`: non-matching rednet
/// messages before it are discarded (the artefact's receive ignores them),
/// other event kinds stay queued. Returns the cursor just past the taken
/// event, or — when none matches — the cursor past every rednet message
/// scanned, so a suspension resumes past the discarded ones.
#[must_use]
pub fn pull_rednet(
    events: &[Event],
    cursor: usize,
    protocol: Option<&str>,
) -> (usize, Option<Event>) {
    let mut cursor = cursor;
    while let Some(event) = events.get(cursor) {
        if event.name != REDNET_MESSAGE {
            // Another kind is scanned past (the queue's cursor only moves
            // forward in a run, as `pull`'s does); it stays in the saved
            // queue for a later run that asks for it.
            cursor += 1;
            continue;
        }
        cursor += 1;
        let sent_protocol = event.args.get(2);
        let matches = match (protocol, sent_protocol) {
            (None, _) => true,
            (Some(wanted), Some(LuaValue::Str(text))) => wanted == text,
            (Some(_), _) => false,
        };
        if matches {
            return (cursor, Some(event.clone()));
        }
        // A rednet message for another protocol is discarded, as upstream's
        // receive discards it.
    }
    (cursor, None)
}

/// What a timed `rednet.receive` scan found: the message it waited for, its own
/// timeout firing first, or neither yet.
#[derive(Debug, Clone, PartialEq)]
pub enum TimedPull {
    /// The first matching `rednet_message` in queue order.
    Message(Event),
    /// The receive's own timer fired before any matching message.
    Timeout,
    /// Neither is queued yet: the receive suspends.
    Pending,
}

/// Pulls for a timed `rednet.receive` (`protocol` as in [`pull_rednet`], `timer_id`
/// the receive's own `os.startTimer` id): scans in queue order, discarding
/// non-matching rednet messages as the artefact's receive does, and answers
/// whichever comes first — a matching message or the timeout's `timer` event.
/// Returns the cursor just past the event that decided it (or past every rednet
/// message scanned, when pending).
#[must_use]
pub fn pull_timed_rednet(
    events: &[Event],
    cursor: usize,
    protocol: Option<&str>,
    timer_id: i64,
) -> (usize, TimedPull) {
    let mut cursor = cursor;
    while let Some(event) = events.get(cursor) {
        cursor += 1;
        if event.is_timer(timer_id) {
            return (cursor, TimedPull::Timeout);
        }
        if event.name != REDNET_MESSAGE {
            continue;
        }
        let sent_protocol = event.args.get(2);
        let matches = match (protocol, sent_protocol) {
            (None, _) => true,
            (Some(wanted), Some(LuaValue::Str(text))) => wanted == text,
            (Some(_), _) => false,
        };
        if matches {
            return (cursor, TimedPull::Message(event.clone()));
        }
        // A rednet message for another protocol is discarded, as upstream's
        // receive discards it.
    }
    (cursor, TimedPull::Pending)
}

/// Whether a program suspended at `cursor` asking for `filter` may run again: a matching
/// event stands in the queue at or after the place it suspended, or — for a timed
/// wait — the `timer` event carrying `wake_timer` does. A waiting program whose
/// queue has not gained either does not run at all, which is what bounds the tick.
#[must_use]
pub fn ready_to_run(
    events: &[Event],
    cursor: usize,
    filter: Option<&str>,
    wake_timer: Option<i64>,
) -> bool {
    events
        .iter()
        .skip(cursor)
        .any(|event| event.matches(filter) || wake_timer.is_some_and(|id| event.is_timer(id)))
}

/// Records `os.queueEvent` calls by call order (slice 31): the n-th call of
/// a run enqueues its event once; a replayed run's repeat calls record
/// nothing, so the saved queue the loopback folds into never duplicates.
/// `recorded` persists in the computer's compound (a count only); `calls`
/// is per-run and reset by [`Queued::begin_run`], the timers pattern.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queued {
    /// `os.queueEvent` calls recorded this invocation.
    pub recorded: usize,
    calls: usize,
}

impl Queued {
    /// Resets the per-run call counter; called when a tick seeds a run.
    pub fn begin_run(&mut self) {
        self.calls = 0;
    }

    /// Forgets every recorded call (a fresh invocation).
    pub fn clear(&mut self) {
        self.recorded = 0;
        self.calls = 0;
    }

    /// Offers one queued event: a first-pass call pushes it onto `sink`
    /// (the run's loopback, folded into the saved queue after the run); a
    /// replayed call (its call-order index already recorded) pushes
    /// nothing. The sink keeps the queue bound, dropping its oldest.
    pub fn offer(&mut self, event: Event, sink: &mut Vec<Event>) {
        let replay = self.calls < self.recorded;
        self.calls += 1;
        if replay {
            return;
        }
        self.recorded += 1;
        sink.push(event);
        if sink.len() > MAX_EVENTS {
            sink.remove(0);
        }
    }
}

/// Adds `event` to the queue, dropping the oldest when the queue is at [`MAX_EVENTS`].
pub fn enqueue(events: &mut Vec<Event>, event: Event) {
    if events.len() >= MAX_EVENTS {
        events.remove(0);
    }
    events.push(event);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modem() -> Event {
        Event::modem_message(65_536, 65_537, "hello", 3.0)
    }

    #[test]
    fn a_modem_message_carries_the_artefacts_arguments() {
        let event = modem();
        assert_eq!(event.name, MODEM_MESSAGE);
        assert_eq!(
            event.args,
            [
                LuaValue::Number(65_536.0),
                LuaValue::Number(65_537.0),
                LuaValue::Str("hello".to_owned()),
                LuaValue::Number(3.0),
            ]
        );
        assert_eq!(
            event.values(),
            [
                LuaValue::Str(MODEM_MESSAGE.to_owned()),
                LuaValue::Number(65_536.0),
                LuaValue::Number(65_537.0),
                LuaValue::Str("hello".to_owned()),
                LuaValue::Number(3.0),
            ]
        );
    }

    #[test]
    fn pull_returns_the_first_match_and_leaves_the_rest_queued() {
        let timer = Event {
            name: "timer".to_owned(),
            args: vec![LuaValue::Number(1.0)],
        };
        let events = vec![timer, modem()];
        let (cursor, event) = pull(&events, 0, Some(MODEM_MESSAGE)).expect("the modem event");
        assert_eq!(event.name, MODEM_MESSAGE);
        assert_eq!(cursor, 2);
        // The unmatched timer is still there for a pull that asks for any event.
        let (cursor, event) = pull(&events, 0, None).expect("any event");
        assert_eq!(event.name, "timer");
        assert_eq!(cursor, 1);
        assert_eq!(pull(&events, 2, None), None);
        assert_eq!(pull(&events, 0, Some("disk")), None);
    }

    #[test]
    fn a_waiting_program_is_ready_only_once_a_match_arrives_after_it_suspended() {
        let events = vec![modem()];
        // Suspended past the modem event already consumed: not ready on the same queue.
        assert!(!ready_to_run(&events, 1, Some(MODEM_MESSAGE), None));
        assert!(ready_to_run(&events, 0, Some(MODEM_MESSAGE), None));
        // A later arrival of the asked-for kind makes it ready; another kind does not.
        let mut events = events;
        enqueue(
            &mut events,
            Event {
                name: "timer".to_owned(),
                args: Vec::new(),
            },
        );
        assert!(!ready_to_run(&events, 1, Some(MODEM_MESSAGE), None));
        enqueue(&mut events, modem());
        assert!(ready_to_run(&events, 1, Some(MODEM_MESSAGE), None));
        // A timed wait also wakes on its own timer event — and only its own.
        let mut timed = vec![Event::timer(9)];
        assert!(ready_to_run(&timed, 0, Some(REDNET_MESSAGE), Some(9)));
        assert!(!ready_to_run(&timed, 0, Some(REDNET_MESSAGE), Some(8)));
        assert!(!ready_to_run(&timed, 0, Some(REDNET_MESSAGE), None));
        timed.clear();
        assert!(!ready_to_run(&timed, 0, Some(REDNET_MESSAGE), Some(9)));
    }

    #[test]
    fn a_rednet_message_carries_sender_message_and_protocol() {
        let event = Event::rednet_message(7, LuaValue::Str("hello".to_owned()), Some("dns"));
        assert_eq!(event.name, REDNET_MESSAGE);
        assert_eq!(
            event.args,
            [
                LuaValue::Number(7.0),
                LuaValue::Str("hello".to_owned()),
                LuaValue::Str("dns".to_owned())
            ]
        );
        let bare = Event::rednet_message(7, LuaValue::Number(1.0), None);
        assert_eq!(bare.args[2], LuaValue::Nil);
    }

    #[test]
    fn pull_rednet_discards_other_protocols_and_leaves_other_kinds_queued() {
        let dns = Event::rednet_message(1, LuaValue::Str("d".to_owned()), Some("dns"));
        let modem = modem();
        let wanted = Event::rednet_message(2, LuaValue::Str("hi".to_owned()), Some("chat"));
        let events = vec![dns, modem, wanted.clone()];
        let (cursor, taken) = pull_rednet(&events, 0, Some("chat"));
        assert_eq!(taken, Some(wanted.clone()));
        assert_eq!(cursor, 3);
        // No match: the cursor still advances past the scanned rednet messages
        // (they are discarded), and a later scan starts after them.
        let (cursor, taken) = pull_rednet(&events, 0, Some("other"));
        assert_eq!(taken, None);
        assert_eq!(cursor, 3);
        // Any protocol takes the first rednet message; kinds before it stay.
        let (cursor, taken) = pull_rednet(&events, 0, None);
        assert_eq!(
            taken.as_ref().map(|event| &event.args[0]),
            Some(&LuaValue::Number(1.0))
        );
        assert_eq!(cursor, 1);
    }

    #[test]
    fn the_queue_is_bounded_and_drops_the_oldest() {
        let mut events = Vec::new();
        for index in 0..(MAX_EVENTS + 2) {
            enqueue(
                &mut events,
                Event {
                    name: format!("e{index}"),
                    args: Vec::new(),
                },
            );
        }
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(events[0].name, "e2");
    }

    #[test]
    fn a_timer_and_an_alarm_carry_their_id() {
        let timer = Event::timer(7);
        assert_eq!(timer.name, TIMER);
        assert_eq!(timer.args, [LuaValue::Number(7.0)]);
        let alarm = Event::alarm(3);
        assert_eq!(alarm.name, ALARM);
        assert_eq!(alarm.args, [LuaValue::Number(3.0)]);
    }

    #[test]
    fn queued_calls_enqueue_once_and_replay_by_call_order() {
        let mut queued = Queued::default();
        let mut sink: Vec<Event> = Vec::new();
        queued.offer(Event::timer(1), &mut sink);
        queued.offer(Event::timer(2), &mut sink);
        assert_eq!(sink.len(), 2, "first-pass calls enqueue");
        assert_eq!(queued.recorded, 2);
        // Replay: both calls are already recorded, nothing enqueues again,
        // and a new call past the prefix enqueues exactly once.
        queued.begin_run();
        queued.offer(Event::timer(1), &mut sink);
        queued.offer(Event::timer(2), &mut sink);
        assert_eq!(sink.len(), 2, "replayed calls do not duplicate");
        queued.offer(Event::timer(3), &mut sink);
        assert_eq!(sink.len(), 3, "a new call enqueues");
        assert_eq!(queued.recorded, 3);
        queued.clear();
        assert_eq!(queued.recorded, 0);
    }

    #[test]
    fn a_timed_receive_answers_whichever_comes_first_in_the_queue() {
        let noise = Event::rednet_message(1, LuaValue::Str("d".to_owned()), Some("dns"));
        let timeout = Event::timer(9);
        let wanted = Event::rednet_message(2, LuaValue::Str("hi".to_owned()), Some("chat"));
        // The timeout stands before the wanted message: the receive times out,
        // discarding the dns noise on the way (the artefact's order).
        let events = vec![noise.clone(), timeout.clone(), wanted.clone()];
        let (cursor, outcome) = pull_timed_rednet(&events, 0, Some("chat"), 9);
        assert_eq!(outcome, TimedPull::Timeout);
        assert_eq!(cursor, 2);
        // Another timer is not this receive's timeout: the scan runs on and
        // takes the message.
        let (cursor, outcome) = pull_timed_rednet(&events, 0, Some("chat"), 8);
        assert_eq!(outcome, TimedPull::Message(wanted.clone()));
        assert_eq!(cursor, 3);
        // A message before its timeout wins.
        let events = vec![wanted.clone(), timeout];
        let (cursor, outcome) = pull_timed_rednet(&events, 0, Some("chat"), 9);
        assert_eq!(outcome, TimedPull::Message(wanted));
        assert_eq!(cursor, 1);
        // Neither queued: pending, with the cursor past the discarded noise.
        let events = vec![noise];
        let (cursor, outcome) = pull_timed_rednet(&events, 0, Some("chat"), 9);
        assert_eq!(outcome, TimedPull::Pending);
        assert_eq!(cursor, 1);
    }
}
