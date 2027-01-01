// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
// The event is not the function's to change, so a moved mouse takes the rest of its way here, at its new place.
fn dreams_pointer(
    game: &mut Game<'_>,
    event_loop: &dyn EventLoopCtl,
    id: WindowId,
    event: &WindowEvent,
    origin: input_trace::InputOrigin,
) -> ::core::ops::ControlFlow<()> {
    if !::core::matches!(event, WindowEvent::CursorMoved { .. }) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let mut event = event.clone();
    game.apply_pointer_request(event_loop);
    crate::game::native_hooks::render_frame_pre::fnr_dreams_monitor::pointer(game, &mut event);
    game.with_user_input(false, |game| game.handle_window_event_as(event_loop, id, event, origin));
    game.forget_stale_native_title_request();
    ::core::ops::ControlFlow::Break(())
}
