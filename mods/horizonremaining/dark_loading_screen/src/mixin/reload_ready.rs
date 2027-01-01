// `isReadyToFadeOut` counts a real second, whatever the fade-in was moved to. The rest is the
// function itself.
fn reload_ready(reload: &mut PackReload, frame_time: Option<std::time::Instant>) -> ::core::ops::ControlFlow<Option<(ReloadKind, StageResult)>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    let (Some(now), Some(real)) = (frame_time, mod_dark_loading_screen::fade::ready_time(frame_time)) else {
        return Continue(());
    };
    let ready = reload.overlay.ready_to_finish(real);
    if ready == reload.overlay.ready_to_finish(now) {
        return Continue(());
    }
    if !ready || !reload.handle.as_ref().is_some_and(|h| h.is_finished()) {
        return Break(None);
    }
    let Some(handle) = reload.handle.take() else { return Break(None) };
    let staged = handle.join().unwrap_or_else(|_| Err("the pack reload worker panicked".into()));
    Break(Some((reload.kind, staged)))
}
