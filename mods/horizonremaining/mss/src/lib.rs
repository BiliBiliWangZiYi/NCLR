//! Moog's Soaring Structures — the one `impl Hooks` at the crate root.
//!
//! The mod has no hook: its 35 structures are placed by world generation from
//! data (`data/mss/worldgen/`, `data/mss/structure/`, `data/mss/loot_table/`,
//! `data/mss/tags/`), and the jar contains no classes at all — every type it
//! names belongs to the `moogs_structures` library, whose surface the pin's
//! `horizon-port-pack` worldgen carry maps onto vanilla/Horizon data types
//! (see `src/runtime.rs`). Nothing here registers a block, an item, an entity
//! or a structure type, so the `impl Hooks` below is empty on purpose.
//!
//! `src/runtime.rs` is the port's catalogue: the 35 structure ids the jar
//! defines, and tests that prove the carried files and the catalogue agree
//! and that nothing shipped names a `moogs_structures:` type no pin surface
//! can decode.
pub mod runtime;

use mod_api::{self, Hooks};

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {}
