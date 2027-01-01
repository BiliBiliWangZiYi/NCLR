//! PlutoLib native pack — the build-locked half of the split new-API
//! PlutoLib.
//!
//! NCLR WASM adaptation: the original native mixin and support-module payload is
//! retained in `src/mixins` and `src/modules`, but ABI 1 cannot execute native
//! engine-internal injections. The compiled WASM entry is therefore hook-free.
//!
//! Everything on the native route lives in this package and nowhere else:
//! the `[[native.mixin]]` rows that change values inside game functions,
//! the `[[native.module]]` support modules placed inside game-crate
//! files, and the declared `internals` (see `horizon-mod.toml`). The
//! core package (`pluto_lib`) declares none of those, so it keeps its
//! `uses.json` cross-build portability; this pack is re-pinned and
//! rebuilt for every game build it targets, and when it falls out of a
//! build, the core and the mods built on it keep running — only the
//! features behind these seams stop.
//!
//! The mixin helpers under `src/mixins/` and the support modules under
//! `src/modules/` are payload files for the launcher's
//! function-replacement build; they are deliberately NOT modules of
//! this crate (the book: helpers are not declared in `src/lib.rs`, and
//! a support module's source holds its items without a wrapper). This
//! crate itself carries no `mod_api` surface: its `Hooks` impl exists
//! because a native mod's entry point is its `#[horizon_mod]` type,
//! and it registers nothing — every seam of the pack is a manifest row.

/// The pack's entry point. Registers no API surface (see crate docs).
#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, _r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {}
}
