// SPDX-License-Identifier: GPL-3.0-only
fn menu_frame(loading: &mut Loading, batch: &HudBatch) {
    if loading.menu.options_open {
        crate::game::options::smooth_lists::frame_options(&mut loading.menu.options);
    } else if let Some(title) = &mut loading.menu.title {
        crate::game::options::smooth_lists::frame_title(title, (batch.width, batch.height));
    }
}
