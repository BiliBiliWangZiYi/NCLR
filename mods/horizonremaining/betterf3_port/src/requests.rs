//! What the mod asks of the game through the `tick` mixin, which alone may change it.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static SHOW: AtomicBool = AtomicBool::new(false);
static CLOSE: AtomicBool = AtomicBool::new(false);
static CROSSHAIR: AtomicBool = AtomicBool::new(false);
static TPS: AtomicBool = AtomicBool::new(false);
static PING: AtomicBool = AtomicBool::new(false);
/// The close asked for here is under way: the slide-out has finished, so it is not caught again.
static CLOSING_NOW: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct Asked {
    pub show: bool,
    pub close: bool,
    pub hide_crosshair: bool,
    pub tps_graph: bool,
    pub ping_graph: bool,
}

pub fn take() -> Asked {
    Asked {
        show: SHOW.swap(false, Relaxed),
        close: CLOSE.swap(false, Relaxed),
        hide_crosshair: CROSSHAIR.swap(false, Relaxed),
        tps_graph: TPS.swap(false, Relaxed),
        ping_graph: PING.swap(false, Relaxed),
    }
}

pub fn show_overlay() {
    SHOW.store(true, Relaxed);
}

pub fn close_overlay() {
    CLOSE.store(true, Relaxed);
}

pub fn close_pending() -> bool {
    CLOSE.load(Relaxed)
}

pub fn hide_crosshair() {
    CROSSHAIR.store(true, Relaxed);
}

/// Horizon has no profiler chart, so `always_show_profiler` has nothing to open.
pub fn auto_f3(tps: bool, ping: bool) {
    SHOW.store(true, Relaxed);
    TPS.store(tps, Relaxed);
    PING.store(ping, Relaxed);
}

pub fn set_closing_now(on: bool) {
    CLOSING_NOW.store(on, Relaxed);
}

pub fn closing_now() -> bool {
    CLOSING_NOW.load(Relaxed)
}
