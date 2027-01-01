// SPDX-License-Identifier: GPL-3.0-only
fn menu_pack_wheel(loading: &mut Loading, amount: f32) -> std::ops::ControlFlow<()> {
    if crate::game::options::smooth_lists::wheel_options(&mut loading.menu.options, loading.menu.cursor, amount) {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
