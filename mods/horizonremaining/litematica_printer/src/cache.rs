//! `Printer`'s position cache, its reasons and the time of the last placement.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use litematica::pos::P;
use litematica::st::St;

use crate::msg;
use crate::opt::{Get, o};
use crate::states::at;

#[derive(Default)]
pub struct Cache {
    /// By position and whether it is for clicks: since when and until when.
    held: HashMap<(P, bool), (Instant, Instant)>,
    causes: HashMap<P, String>,
    because: HashMap<P, P>,
    retries: HashMap<P, (Instant, u32)>,
    pub signs: HashSet<P>,
    last: u64,
    pub sleeping: bool,
    pub box_cursor: usize,
}
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
pub fn cache() -> MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

// ---- `lastPlaced`
pub fn placed_now(extra: u64) {
    let mut c = cache();
    c.last = c.last.max(millis() + extra);
}
pub fn delayed() -> bool {
    (millis() as f64) < cache().last as f64 + 1000.0 * o::EASY_PLACE_MODE_DELAY.d()
}
/// `Printer.isSleeping`.
pub fn sleeping() -> bool {
    cache().sleeping
}
/// `sleepWhenRequired`.
pub fn sleep_if_emptied() -> bool {
    if !o::USE_INVENTORY_CACHE.on() || o::PRINTER_SLEEP_STACK_EMPTIED.i() <= 0 || crate::inv::last_count() > 0 {
        return false;
    }
    emptied_sleep();
    msg::unique_bar("Sleeping because stack is emptied!");
    cache().sleeping = true;
    true
}
pub fn emptied_sleep() {
    placed_now(o::PRINTER_SLEEP_STACK_EMPTIED.i().max(0) as u64);
}

// ---- positions left alone for a while
pub fn hold(p: P, clicked: bool) {
    hold_for(p, clicked, if clicked { o::EASY_PLACE_CACHE_TIME.i().max(0) as u64 } else { 2800 });
}
pub fn hold_for(p: P, clicked: bool, ms: u64) {
    let now = Instant::now();
    let until = now + Duration::from_millis(ms);
    let mut c = cache();
    if c.held.get(&(p, clicked)).is_none_or(|h| until > h.1) {
        c.held.insert((p, clicked), (now, until));
    }
}
pub fn held(p: P, clicked: bool) -> bool {
    let now = Instant::now();
    let mut c = cache();
    if c.held.len() > 16 {
        c.held.retain(|_, h| now <= h.1);
    }
    let active = |k: bool| c.held.get(&(p, k)).is_some_and(|h| now <= h.1);
    active(true) || !clicked && active(false)
}
/// `onPredictionResolved`: the server did not take the block, so it is tried again at once, twice at most.
pub fn resolved(p: P, server: St) {
    let now = Instant::now();
    let want = crate::states::sch(p);
    let mut c = cache();
    let Some(h) = c.held.get(&(p, false)).copied() else { return };
    if !server.replaceable() || now > h.1 || now - h.0 < Duration::from_millis(25) || want.is_air() || want.same_block(server) {
        return;
    }
    let streak = c.retries.get(&p).filter(|r| now - r.0 <= Duration::from_secs(5)).map_or(0, |r| r.1);
    if streak >= 2 {
        return;
    }
    if c.retries.len() > 4096 {
        c.retries.clear();
    }
    c.retries.insert(p, (now, streak + 1));
    c.held.remove(&(p, false));
    drop(c);
    msg::debug(|| format!("Server rejected placement at {}, retrying now", at(p)));
}

// ---- why something waits
pub fn clear_causes() {
    cache().causes.clear();
}
pub fn uncause(p: P) {
    cache().causes.remove(&p);
}
pub fn has_cause(p: P) -> bool {
    cache().causes.contains_key(&p)
}
/// `recordCause`, and the message about it.
pub fn blame(p: P, reason: String, by: P) {
    cause(p, reason, Some(by));
    msg::unique(|| reason_of(p));
}
pub fn cause(p: P, reason: String, by: Option<P>) {
    let mut c = cache();
    if let Some(by) = by {
        c.because.insert(p, by);
    }
    c.causes.insert(p, reason + "\n");
}
pub fn reason_of(p: P) -> String {
    let c = cache();
    let (mut out, mut q, mut seen) = (String::from("<"), p, HashSet::new());
    for n in 0.. {
        if n > 10 {
            out += &format!("{}RECURSIVE_COUNT_EXCEED", at(q));
            break;
        }
        if seen.contains(&q) {
            out += &format!("{}Recursive ", at(q));
            break;
        }
        out += &c.causes.get(&q).cloned().unwrap_or_else(|| format!("{} : Not registered", at(q)));
        let Some(next) = c.because.get(&q) else { break };
        seen.insert(q);
        out.push(' ');
        q = *next;
    }
    out + ">"
}
/// `containsPositionAsReason`.
pub fn leads_to(from: P, to: P) -> bool {
    let c = cache();
    let (mut q, mut seen) = (from, HashSet::new());
    while seen.insert(q) {
        if q == to {
            return true;
        }
        let Some(next) = c.because.get(&q) else { return false };
        q = *next;
    }
    false
}
pub fn world_changed() {
    *cache() = Cache::default();
}
