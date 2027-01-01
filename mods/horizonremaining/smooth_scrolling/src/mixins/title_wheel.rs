// SPDX-License-Identifier: GPL-3.0-only
fn title_wheel(game: &mut Game<'_>, event: &WindowEvent) {
    crate::game::chat::smooth_text::capture(game, event);
    crate::game::smooth_edit_box::capture(game, event);
    // Finish the preceding wheel dispatch before the next event can hit-test.
    crate::game::smooth_universal::title_wheel_end(game);
    if let Some(title) = &mut game.title {
        crate::game::options::smooth_lists::end_title_wheel(title);
    }
    crate::game::smooth_edit_box::before_window_event(game, event);
    crate::game::smooth_universal::title_wheel_start(game, event);
    let WindowEvent::MouseWheel { delta, .. } = event else { return };
    let is_controller = game.pad_stick_scroll();
    let controller_allowed = is_controller
        && smooth_scrolling_core::settings::current()
            .universal
            .allows(smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla, true);
    if game.screen != Screen::Playing
        || (game.pad_synthetic_input() && !controller_allowed)
        || game.prompt_open()
    {
        return;
    }
    let raw = match delta {
        winit::event::MouseScrollDelta::LineDelta(_, y) => f64::from(*y),
        winit::event::MouseScrollDelta::PixelDelta(p) => p.y / 30.0,
    };
    let step = if game.settings.discrete_scroll {
        horizon_client::mouse::java_signum(raw)
    } else {
        raw
    };
    let amount = (step * f64::from(game.settings.mouse_wheel_sensitivity)) as f32;
    let size = game.gui_size();
    if let Some(title) = &mut game.title {
        crate::game::options::smooth_lists::begin_title_wheel(title, amount, game.cursor, size);
    }
}
