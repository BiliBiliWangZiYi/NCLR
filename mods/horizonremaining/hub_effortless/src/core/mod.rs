//! What the mod works out without the game: shapes, messages, inventory, undo, block states and
//! the menu's layout. Nothing here uses Horizon, so it is tested with plain rustc:
//!
//! ```text
//! rustc --edition 2024 --test api/src/core/mod.rs -o core-tests && ./core-tests
//! ```

pub mod grants;
pub mod inventory;
pub mod modifiers;
pub mod orient;
pub mod protocol;
pub mod radial;
pub mod shapes;
pub mod undo;
