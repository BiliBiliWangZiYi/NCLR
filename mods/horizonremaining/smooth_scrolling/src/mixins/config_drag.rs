// SPDX-License-Identifier: GPL-3.0-only
fn config_drag(game: &mut Game<'_>) -> std::ops::ControlFlow<Result<()>> {
    use crate::game::options::smooth_config_screen as screen;
    use std::ops::ControlFlow::{Break, Continue};

    if !screen::active(game) { return Continue(()) }
    screen::drag(game);
    Break(Ok(()))
}
