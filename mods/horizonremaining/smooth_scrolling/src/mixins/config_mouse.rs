// SPDX-License-Identifier: GPL-3.0-only
fn config_mouse(game: &mut Game<'_>, pressed: bool, right: bool) -> std::ops::ControlFlow<Result<()>> {
    use crate::game::options::smooth_config_screen as screen;
    use std::ops::ControlFlow::{Break, Continue};

    if !screen::active(game) { return Continue(()) }
    Break(screen::mouse(game, pressed, right))
}
