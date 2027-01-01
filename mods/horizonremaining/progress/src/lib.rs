//! No code: this mod only lists the Progress server's client mods as dependencies.
use mod_api::*;

#[derive(Default)]
struct Progress;

#[mod_api::horizon_mod]
impl Hooks for Progress {}
