// SPDX-License-Identifier: GPL-3.0-only
fn startup_pack_begin(loading: &mut Loading, event: &WindowEvent) -> std::ops::ControlFlow<Result<()>> {
    use std::ops::ControlFlow::{Break, Continue};
    let WindowEvent::MouseWheel { delta, .. } = event else { return Continue(()) };
    if loading.gui.is_none() || loading.menu.pending.is_some() {
        return Continue(());
    }
    let raw = match delta {
        MouseScrollDelta::LineDelta(_, y) => *y,
        MouseScrollDelta::PixelDelta(p) => (p.y / 30.0) as f32,
    };
    let step = if loading.settings.discrete_scroll {
        horizon_client::mouse::java_signum(f64::from(raw)) as f32
    } else { raw };
    let amount = step * loading.settings.mouse_wheel_sensitivity;
    use crate::game::options::smooth_lists;
    let cursor = loading.menu.cursor;
    let handled = if loading.menu.options_open {
        smooth_lists::wheel_options(&mut loading.menu.options, cursor, amount)
    } else {
        let batch = HudBatch::new(loading.menu_size(), loading.settings.gui_scale_inputs());
        let size = (batch.width, batch.height);
        loading.menu.title.as_mut().is_some_and(|title| {
            if !smooth_lists::begin_title_wheel(title, amount, cursor, size) { return false }
            title.scroll_worlds(amount, cursor, size);
            smooth_lists::end_title_wheel(title);
            true
        })
    };
    if !handled {
        return Continue(());
    }
    if !loading.menu.key_synthetic {
        loading.menu_key_focus_mouse(event);
        super::narrator::narrate_input(&mut loading.menu.narration, event, loading.menu.cursor);
    }
    Break(Ok(()))
}
