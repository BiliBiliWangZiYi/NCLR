// SPDX-License-Identifier: GPL-3.0-only
fn config_draw(game: &mut Game<'_>, batch: &mut HudBatch) -> std::ops::ControlFlow<()> {
    use crate::game::options::smooth_config_screen as screen;
    use std::ops::ControlFlow::{Break, Continue};

    if !screen::active(game) { return Continue(()) }
    screen::draw(game, batch);
    Break(())
}
