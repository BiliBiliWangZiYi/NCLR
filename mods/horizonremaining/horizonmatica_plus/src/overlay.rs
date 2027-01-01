//! WASM overlay facade. Model-instance colouring and palette hooks are unavailable in ABI 1.
use mod_api::{ClientHost, WorldDrawContext};
use crate::world::World;
pub const BOX: &str = "horizonmatica_plus:block/box";
pub const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
pub fn clear() {}
pub fn models_changed() {}
pub fn stats() -> (usize, usize, usize, usize) { (0, 0, 0, 0) }
pub fn block_changed(_p: [i32; 3]) {}
pub fn chunk_changed(_chunk: [i32; 2]) {}
pub fn tick(_w: &World<'_>) {}
pub fn draw(_host: &dyn ClientHost, _camera: [f64; 3], _draw: &mut dyn WorldDrawContext) {}
