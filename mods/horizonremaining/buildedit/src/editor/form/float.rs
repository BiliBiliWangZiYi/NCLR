//! Small windows of their own (a list to choose from, a picture, a script): Escape shuts the one
//! opened last, before it shuts the editor.
use egui::{Context, Id};
use std::sync::{Mutex, MutexGuard};

/// The windows drawn, each with its last pass, and the one to shut.
static SHOWN: Mutex<(Vec<(Id, u64)>, Option<Id>)> = Mutex::new((Vec::new(), None));
fn shown() -> MutexGuard<'static, (Vec<(Id, u64)>, Option<Id>)> {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}
/// Called by an open window in every frame; false when Escape has shut it.
pub fn stays(ctx: &Context, id: Id) -> bool {
    let (now, mut s) = (ctx.cumulative_pass_nr(), shown());
    if s.1 == Some(id) {
        s.1 = None;
        s.0.retain(|w| w.0 != id);
        return false;
    }
    match s.0.iter_mut().find(|w| w.0 == id) {
        Some(w) => w.1 = now,
        None => s.0.push((id, now)),
    }
    true
}
/// Shuts the window opened last; false when none is open.
pub fn shut_last(ctx: &Context) -> bool {
    let (now, mut s) = (ctx.cumulative_pass_nr(), shown());
    s.0.retain(|w| w.1 + 2 >= now);
    s.1 = s.0.last().map(|w| w.0);
    s.1.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::form::testing::Hand;
    #[test]
    fn escape_shuts_the_last_window_and_then_nothing() {
        let (mut h, a, b) = (Hand::new(), Id::unique("test float a"), Id::unique("test float b"));
        let mut open = [true, true];
        let mut ctx = None;
        let mut show = |h: &mut Hand, open: &mut [bool; 2]| h.frame(|ui| {
            for (id, o) in [a, b].into_iter().zip(open.iter_mut()) {
                *o = *o && stays(ui.ctx(), id);
            }
            ctx = Some(ui.ctx().clone());
        });
        show(&mut h, &mut open);
        let c = h.ctx.clone();
        assert!(shut_last(&c));
        show(&mut h, &mut open);
        assert_eq!(open, [true, false]);
        assert!(shut_last(&c));
        show(&mut h, &mut open);
        assert_eq!(open, [false, false]);
        assert!(!shut_last(&c));
    }
}
