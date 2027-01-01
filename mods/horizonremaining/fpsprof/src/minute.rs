//! The game side of the minute's summary: feeds `pulse`, times a small ping every few seconds and
//! sends the summary. Does nothing on a server without `fpsprof_server` (its channel is absent).

use crate::pulse::{Frames, Pings, Predictions, summary};
use crate::wire::{PING, REPORT};
use mod_api::{
    BlockPos, BlockState, ClientBlockChangedEvent, ClientHost, HandlerThread, Host, IPayloadContext,
    IPayloadHandler, PayloadBytes, PayloadHandleError, PayloadId, Registrar,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);
const PING_EVERY: Duration = Duration::from_secs(5);
/// Joining a world loads it: its first frames say nothing about playing.
const SETTLE: Duration = Duration::from_secs(10);

struct Minute {
    started: Instant,
    /// The window's focus and the options are read, and the clock looked at, once a second.
    next_second: Instant,
    next_ping: Instant,
    focused: bool,
    background_s: u32,
    seq: u32,
    /// The ping under way.
    waiting: Option<(u32, Instant)>,
    frames: Frames,
    pings: Pings,
    blocks: Predictions<BlockPos, BlockState>,
    chunks: u32,
}

impl Minute {
    fn new(now: Instant, seq: u32) -> Self {
        Self {
            started: now,
            next_second: now,
            next_ping: now,
            focused: true,
            background_s: 0,
            seq,
            waiting: None,
            frames: Frames::default(),
            pings: Pings::default(),
            blocks: Predictions::default(),
            chunks: 0,
        }
    }
}

/// None while off: outside a server that takes the summary, or switched off.
static MINUTE_NOW: Mutex<Option<Minute>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static JOINED: AtomicBool = AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, Option<Minute>> {
    MINUTE_NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// There when the player switched the summary off.
fn off_file(host: &dyn Host) -> PathBuf {
    host.instance_dir().join("config").join("fpsprof-report-off")
}

/// Switches the summary (`Some`) and says whether it is on.
pub fn reporting(host: &dyn Host, switch: Option<bool>) -> bool {
    let file = off_file(host);
    match switch {
        Some(true) => {
            let _ = std::fs::remove_file(&file);
            begin(Instant::now());
        }
        Some(false) => {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&file, "");
            end();
        }
        None => {}
    }
    !file.exists()
}

fn begin(now: Instant) {
    if JOINED.load(Relaxed) {
        *lock() = Some(Minute::new(now, 0));
        ON.store(true, Relaxed);
    }
}

fn end() {
    ON.store(false, Relaxed);
    *lock() = None;
}

pub fn joined(host: &mut dyn ClientHost) {
    JOINED.store(true, Relaxed);
    if !off_file(&*host).exists() {
        begin(Instant::now() + SETTLE);
    }
}

pub fn left() {
    JOINED.store(false, Relaxed);
    end();
}

pub fn register(r: &mut dyn Registrar) {
    let mut payloads = r.payload_handlers();
    // Optional: a server without the mod takes this client, and nothing is sent to it.
    let mut view = payloads.registrar("1").optional();
    view.play_to_server(PayloadId(REPORT.into()), Arc::new(Unheard));
    // On the network thread, so that the time is the connection's and not the frame's or tick's.
    let mut view = view.executes_on(HandlerThread::Network);
    view.play_bidirectional(PayloadId(PING.into()), Arc::new(Unheard), Some(Arc::new(Pong)));
}

/// The server's half, in `fpsprof_server`.
struct Unheard;
impl IPayloadHandler for Unheard {
    fn handle(
        &self,
        _: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        Ok(())
    }
}

struct Pong;
impl IPayloadHandler for Pong {
    fn handle(
        &self,
        data: PayloadBytes,
        _: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let now = Instant::now();
        if let Some(m) = lock().as_mut()
            && let Some((seq, sent)) = m.waiting
            && data.0[..] == seq.to_le_bytes()
        {
            m.waiting = None;
            m.pings.answered((now - sent).as_secs_f32() * 1000.0);
        }
        Ok(())
    }
}

pub fn block_changed(event: &ClientBlockChangedEvent) {
    if !ON.load(Relaxed) {
        return;
    }
    if let Some(m) = lock().as_mut() {
        let now = Instant::now();
        if event.predicted {
            m.blocks.predicted(event.pos, event.old, event.new, now);
        } else {
            let patience = m.pings.patience();
            m.blocks
                .from_server(&event.pos, &event.old, &event.new, now, patience);
        }
    }
}

/// Each frame: a few additions; once a second a look at the clock and the window's focus.
pub fn frame(host: &mut dyn ClientHost, now: Instant, ms: f32, chunks: u32) {
    if !ON.load(Relaxed) {
        return;
    }
    let mut ping = None;
    let mut report = None;
    {
        let mut guard = lock();
        let Some(m) = guard.as_mut() else { return };
        if now < m.started {
            return;
        }
        m.chunks += chunks;
        if m.focused {
            m.frames.push(ms, chunks);
        }
        if now < m.next_second {
            return;
        }
        m.next_second = now + Duration::from_secs(1);
        m.focused = host.window_focused() || std::env::var_os("FPSPROF_BACKGROUND").is_some();
        m.background_s += u32::from(!m.focused);
        if now >= m.next_ping {
            m.next_ping = now + PING_EVERY;
            m.seq = m.seq.wrapping_add(1);
            // One not answered by now is lost.
            m.waiting = Some((m.seq, Instant::now()));
            ping = Some(m.seq);
        }
        if now - m.started >= MINUTE {
            let distance = host.graphics_options().render_distance;
            report = Some(summary(
                (now - m.started).as_secs_f32(),
                &m.frames,
                &m.pings,
                (m.blocks.made, m.blocks.undone),
                m.chunks,
                m.background_s,
                distance,
            ));
            // A ping or a block still waiting is the next minute's.
            let mut next = Minute::new(now, m.seq);
            next.next_second = m.next_second;
            next.next_ping = m.next_ping;
            next.focused = m.focused;
            next.waiting = m.waiting;
            next.pings = m.pings.next();
            m.blocks.made = 0;
            m.blocks.undone = 0;
            std::mem::swap(&mut next.blocks, &mut m.blocks);
            *m = next;
        }
        if ping.is_some() {
            m.pings.sent();
        }
    }
    if let Some(seq) = ping {
        let id = PayloadId(PING.into());
        let _ = end;
        let _ = host.send_payload_to_server(&id, PayloadBytes(seq.to_le_bytes().to_vec()));
    }
    if let Some(s) = report {
        let _ = host.send_payload_to_server(&PayloadId(REPORT.into()), PayloadBytes(s.write()));
    }
}
