// SPDX-License-Identifier: GPL-3.0-only
//! Frame hook helper for Code of Conduct prompt (whose `Prompt::scroll` is module-private).

use super::Game;
use smooth_scrolling_core::universal_scroll::{ContainerKey, ScrollDomain};

pub fn frame(game: &mut Game<'_>) {
    let Some(prompt) = game.code_of_conduct.as_mut() else {
        return;
    };
    let owner = std::ptr::from_ref(&*prompt).addr();
    let next = crate::game::smooth_universal::pool_frame(
        ContainerKey::new(crate::game::smooth_universal::KIND_CODE_OF_CONDUCT, owner, 0),
        f64::from(prompt.scroll.amount),
        0.0,
        f64::from(f32::MAX),
        prompt.scroll.held(),
        true,
        ScrollDomain::Vanilla,
    );
    prompt.scroll.amount = next as f32;
}
