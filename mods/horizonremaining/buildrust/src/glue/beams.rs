//! The laser lines (`Utils.createLaser`, `RenderLaser`): thin boxes along an axis, and the beams of
//! the laser and the path marker, drawn from the block entity that owns them.

use mod_api::BlockEntityDrawContext;
use rekkit_hooks::model_box::{ModelBox, block_box};

pub const BLUE: &str = "buildrust:block/blocks_001";
pub const RED: &str = "buildrust:block/blocks_002";
pub const STRIPES: &str = "buildrust:block/blocks_003";
const WHITE: u32 = 0x00FF_FFFF;

/// One box of the original's `EntityBlock`, `size` blocks from `at` (from the drawing block's
/// corner), a block of its sprite at a time.
pub fn solid(
    draw: &mut dyn BlockEntityDrawContext,
    sprite: &str,
    at: [f32; 3],
    size: [f32; 3],
    tint: u32,
) {
    let pieces = size.map(|along| along.ceil().max(0.0) as u32);
    for x in 0..pieces[0] {
        for y in 0..pieces[1] {
            for z in 0..pieces[2] {
                let low = [x as f32, y as f32, z as f32];
                let high = std::array::from_fn(|i| (size[i] - low[i]).min(1.0));
                for (corners, uv) in block_box([0.0; 3], high) {
                    let place =
                        |corner: [f32; 3]| std::array::from_fn(|i| corner[i] + low[i] + at[i]);
                    draw.quad(sprite, corners.map(place), uv, tint);
                }
            }
        }
    }
}

/// `Utils.createLaser`: a line a tenth of a block thick between two blocks on one axis, the lower
/// one first.
pub fn line(
    draw: &mut dyn BlockEntityDrawContext,
    sprite: &str,
    pos: [i32; 3],
    from: [i32; 3],
    to: [i32; 3],
) {
    let long: [f32; 3] = std::array::from_fn(|i| (to[i] - from[i]) as f32);
    if long == [0.0; 3] {
        return;
    }
    let at = std::array::from_fn(|i| {
        let middle = if long[i] == 0.0 { 0.45 } else { 0.5 };
        (from[i] - pos[i]) as f32 + middle
    });
    let size = long.map(|along| if along == 0.0 { 0.1 } else { along });
    solid(draw, sprite, at, size, WHITE);
}

/// `RenderLaser`: a beam a pixel thick from `head` to `tail`, both from the drawing block's corner.
/// `shift` is how far its sprite has run on, in pixels (`RenderEnergyLaser.displayStage`).
pub fn beam(
    draw: &mut dyn BlockEntityDrawContext,
    sprite: &str,
    head: [f32; 3],
    tail: [f32; 3],
    shift: f32,
) {
    let [dx, dy, dz]: [f32; 3] = std::array::from_fn(|i| tail[i] - head[i]);
    let flat = dx.hypot(dz);
    let long = flat.hypot(dy);
    draw.push();
    draw.translate(head);
    draw.rotate_about([0.0, 1.0, 0.0], -dz.atan2(dx).to_degrees(), [0.0; 3]);
    draw.rotate_about([0.0, 0.0, 1.0], dy.atan2(flat).to_degrees(), [0.0; 3]);
    let mut done = 0.0;
    while done < long {
        let part = (long - done).min(1.0);
        // The last piece is squeezed, sprite and all.
        let piece = ModelBox::new([0.0, -0.5, -0.5], [16.0, 1.0, 1.0], [shift, 0.0]);
        for (corners, uv) in piece.quads() {
            let corners = corners.map(|[x, y, z]| [x * part + done, y, z]);
            draw.quad(sprite, corners, uv, WHITE);
        }
        done += part;
    }
    draw.pop();
}
