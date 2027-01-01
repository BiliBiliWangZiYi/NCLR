//! `Breaker`: mines one block over the next ticks.
use std::sync::Mutex;

use litematica::native_api::Native;
use litematica::pos::{Dir, P};
use litematica::st::St;

use crate::inv;
use crate::opt::Get;
use crate::states::cli;

static TARGET: Mutex<Option<(P, St)>> = Mutex::new(None);
fn target() -> std::sync::MutexGuard<'static, Option<(P, St)>> {
    TARGET.lock().unwrap_or_else(|e| e.into_inner())
}
fn gone(s: St) -> bool {
    s.is_air() || s.replaceable()
}
pub fn busy() -> bool {
    target().is_some()
}
/// `startBreakingBlock`.
pub fn start(n: &mut dyn Native, p: P) -> bool {
    let s = cli(n, p);
    if target().is_some_and(|t| t.0 == p && !gone(s) && t.1.same_block(s)) {
        return true;
    }
    *target() = None;
    if gone(s) {
        return false;
    }
    if n.hardness(p) == 0.0 {
        return n.start_destroy(p, Dir::Up);
    }
    if let Some(stack) = inv::best_tool(n, s).and_then(|i| inv::stacks(n.host()).get(i).cloned().flatten())
        && !inv::swap_to(n, &stack)
    {
        return false;
    }
    if n.destroy_progress(p) >= 1.0 {
        return n.start_destroy(p, Dir::Up);
    }
    if !n.start_destroy(p, Dir::Up) {
        return false;
    }
    if !gone(cli(n, p)) {
        *target() = Some((p, s));
    }
    true
}
/// `onClientTick`: goes on while the printer runs.
pub fn tick(n: &mut dyn Native) {
    let Some((p, was)) = *target() else { return };
    let s = cli(n, p);
    let mut over = gone(s) || !was.same_block(s);
    if !over {
        let held = litematica::options::hotkeys::EASY_PLACE_ACTIVATION.held();
        if (held || crate::auto_enabled(n) && !n.attack_down()) && n.continue_destroy(p, Dir::Up) {
            n.break_particles(p, Dir::Up);
            n.swing(false);
        }
        over = gone(cli(n, p));
    }
    if over {
        *target() = None;
        n.stop_destroy();
    }
}
pub fn world_changed() {
    *target() = None;
}
