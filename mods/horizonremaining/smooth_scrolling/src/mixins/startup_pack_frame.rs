// SPDX-License-Identifier: GPL-3.0-only
fn startup_pack_frame(loading: &mut Loading, batch: &HudBatch) {
    crate::game::options::smooth_settings::ensure_loaded();
    if loading.menu.options_open {
        crate::game::options::smooth_lists::classic_frame(
            &mut loading.menu.options,
            (batch.width, batch.height),
        );
        crate::game::options::smooth_lists::frame_options(&mut loading.menu.options);
    } else if let Some(title) = loading.menu.title.as_mut() {
        crate::game::options::smooth_lists::frame_title(title, (batch.width, batch.height));
        crate::game::smooth_universal::title_frame(title);
    }
}
