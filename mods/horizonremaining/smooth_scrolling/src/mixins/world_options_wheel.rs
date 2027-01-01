// SPDX-License-Identifier: GPL-3.0-only
fn world_options_wheel(game: &mut Game<'_>, delta: f32) -> std::ops::ControlFlow<()> {
    if crate::game::smooth_edit_box::world_options_wheel(game, delta) {
        return std::ops::ControlFlow::Break(());
    }
    let is_controller = game.pad_stick_scroll();
    if let Some(o) = game.world_options.as_mut() {
        let owner = std::ptr::from_ref(&*o).addr();
        if o.view == View::Options {
            if let Some(working) = crate::game::smooth_universal::pool_begin_input(
                crate::game::smooth_universal::SLOT_PRIMARY,
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_WORLD_OPTIONS,
                    owner,
                    0,
                ),
                f64::from(o.scroll),
                0.0,
                f64::from(f32::MAX),
                false,
                true,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
                is_controller,
            ) {
                o.scroll = working as f32;
            }
        } else if let Some(rules) = o.rules.as_mut() {
            let r_owner = std::ptr::from_ref(&*rules).addr();
            if let Some(working) = crate::game::smooth_universal::pool_begin_input(
                crate::game::smooth_universal::SLOT_SECONDARY,
                smooth_scrolling_core::universal_scroll::ContainerKey::new(
                    crate::game::smooth_universal::KIND_WORLD_OPTIONS_RULES,
                    r_owner,
                    0,
                ),
                f64::from(rules.scroll.amount),
                0.0,
                f64::from(f32::MAX),
                rules.scroll.held(),
                true,
                smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla,
                is_controller,
            ) {
                rules.scroll.amount = working as f32;
            }
        }
    }
    std::ops::ControlFlow::Continue(())
}
