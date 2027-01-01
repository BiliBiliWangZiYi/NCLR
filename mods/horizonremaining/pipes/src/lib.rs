//! Pipes for Horizon: item and fluid transport pipes that work against Tinkers' Construct's
//! furnaces, tanks, casting blocks and chests (and the vanilla chest) over PlutoLib's public
//! neighbour reach. A clean-room design in the classic extraction-pipe style; no other mod's
//! code or assets are used, and nothing here injects — every reach into the game goes through
//! PlutoLib, exactly as Tinkers' Construct itself does.
//!
//! Entry point, and how it is shaped on the new mod API: the authored
//! (old-route) edition of this crate exposed `pub fn hooks() ->
//! pluto_lib::ModHooks`, whose body ran the four `register()` calls
//! below and returned `pluto_lib::no_hooks()`. On the new API the
//! loader's entry is the one marked `impl mod_api::Hooks` at the crate
//! root — the `#[mod_api::horizon_mod]` macro generates the `hooks()`
//! factory, and a hand-written factory must not be supplied (modding
//! book, "Writing hooks"). The `register()` list therefore runs inside
//! the `register` hook, the registration-phase moment PlutoLib's own
//! new-API entry uses the same way; mods run in dependency order, so
//! PlutoLib's registration precedes this one. The four `register()`
//! bodies are shared with the authored edition unchanged — only this
//! entry block is converted.
mod common;
mod connections;
mod filter_pipe;
mod fluid_pipe;
mod item_pipe;

use mod_api::RegistrationContext;

/// Pipes' loader entry on the new mod API. The type carries no state:
/// every behaviour is registered through PlutoLib's public registries
/// from the `register` hook, and the mod subscribes to no game hook of
/// its own — the new-API form of the authored edition's
/// `pluto_lib::no_hooks()` return.
#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, cx: &RegistrationContext) {
        // The registrations go into PlutoLib's own registries, not the game's
        // registrar; PlutoLib consumes them from its side of the bridge. The two
        // parameters are the hook's contract and are intentionally unused here.
        let _ = registrar;
        let _ = cx;
        item_pipe::register();
        fluid_pipe::register();
        filter_pipe::register();
        connections::register();
    }
}
