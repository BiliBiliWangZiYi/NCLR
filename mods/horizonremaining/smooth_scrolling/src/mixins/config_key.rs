// SPDX-License-Identifier: GPL-3.0-only
fn config_key(game: &mut Game<'_>, key: KeyCode) -> std::ops::ControlFlow<Result<()>> {
    use crate::game::options::smooth_config_screen as screen;
    use std::ops::ControlFlow::{Break, Continue};

    if screen::active(game) {
        return Break(screen::key(game, key));
    }
    crate::game::smooth_universal::options_key_start(game);
    Continue(())
}
