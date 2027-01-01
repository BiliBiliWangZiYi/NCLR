//! Skin Cubes: the outer layer of player skins as solid cubes. It follows the game's own
//! "3D skin layers" option (Skin Customization), which turns it on and off. The geometry is in
//! `cubes`; `game/model.rs` puts it on the game's player models.
use mod_api::Hooks;

pub mod cubes;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {}
