//! The block a sneaking player with an Aspect of the Void would etherwarp onto: green when the
//! server would let them, red when something is in the way.

use crate::stack::{entry, text, whole};
use mod_api::{Compound, WorldDepth, WorldLine, WorldQuad};

/// How far this item etherwarps, in blocks; `None` when it can't.
pub fn reach(tag: &Compound) -> Option<f64> {
    let number = |key| entry(tag, key).and_then(whole).unwrap_or(0);
    let aspect = matches!(text(tag, "id")?.as_str(), "ASPECT_OF_THE_VOID" | "ASPECT_OF_THE_END");
    (aspect && number("ethermerge") == 1).then(|| 57.0 + number("tuned_transmission").clamp(0, 4) as f64)
}
/// Where one looks, from the yaw and the pitch in degrees.
pub fn look([yaw, pitch]: [f32; 2]) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}
/// The eyes: the camera's place, which the crosshair goes by, unless it is away from the player.
pub fn eyes(camera: [f64; 3], own: [f64; 3]) -> [f64; 3] {
    let far: f64 = (0..3).map(|n| (camera[n] - own[n]).powi(2)).sum();
    if far < 1.0 { camera } else { own }
}
/// The box around all of `boxes`, each two corners in one block; the whole block when there are none.
pub fn bounds(boxes: &[[f64; 6]]) -> [f64; 6] {
    let Some(first) = boxes.first() else { return [0.0, 0.0, 0.0, 1.0, 1.0, 1.0] };
    boxes.iter().fold(*first, |all, one| std::array::from_fn(|n| if n < 3 { all[n].min(one[n]) } else { all[n].max(one[n]) }))
}

/// Just over the block's own faces, which it would fight with.
const OVER: f64 = 0.003;
/// What marks the block at `block`, whose shape is within `bounds`.
pub fn shape(block: [i32; 3], bounds: [f64; 6], goes: bool) -> (Vec<WorldQuad>, Vec<WorldLine>) {
    marked(block, bounds, if goes { 0x30FF_50 } else { 0xFF_2828 }, 0x60, WorldDepth::Tested)
}
/// A block's faces, as strong as `alpha`, and its edges.
pub fn marked(block: [i32; 3], bounds: [f64; 6], rgb: u32, alpha: u32, depth: WorldDepth) -> (Vec<WorldQuad>, Vec<WorldLine>) {
    let at = |n: usize, high: bool| {
        f64::from(block[n]) + if high { bounds[n + 3] + OVER } else { bounds[n] - OVER }
    };
    let corner = |bits: usize| -> [f64; 3] { std::array::from_fn(|n| at(n, bits >> n & 1 == 1)) };
    // Corners by their bits: 1 east, 2 up, 4 south.
    const FACES: [[usize; 4]; 6] = [[2, 6, 7, 3], [0, 1, 5, 4], [0, 2, 3, 1], [4, 5, 7, 6], [0, 4, 6, 2], [1, 3, 7, 5]];
    const EDGES: [[usize; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
    let quads = FACES.map(|face| WorldQuad::new(face.map(corner), alpha << 24 | rgb, depth));
    let lines = EDGES.map(|[a, b]| WorldLine::new(corner(a), corner(b), 0xFF00_0000 | rgb, 2.5, depth));
    (quads.into(), lines.into())
}
