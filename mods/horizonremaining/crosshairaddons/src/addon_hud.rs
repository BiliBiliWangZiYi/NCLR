//! `AddonHud.java`, `ProgressPixelGridHud.java` and WalksyLib's `HudElements.pixelGrid`: what each
//! icon draws, and where its HUD space puts it.

use std::borrow::Cow;

use mod_api::GuiDraw;
use mod_api::client::hud_layout::{Blend, PoseOp};
use walksylib::hud::{self, Element};
use walksylib::pixel_grid::{PixelGrid, PixelGridAnimation};

/// A 1 by 1 white sprite: each lit cell is this sprite stretched, so the crosshair's inverting
/// blend applies to it exactly as to the crosshair texture.
pub const PIXEL_SPRITE: &str = "crosshairaddons:hud/pixel";

/// An icon placed on the screen.
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    cell: i32,
}

/// Where the icon of `id` sits on a screen of `screen` GUI pixels. `shift` moves the icons that
/// hang on the middle of the screen with the centred crosshair.
pub fn place(id: &str, animation: &PixelGridAnimation, screen: [f32; 2], shift: [f32; 2]) -> Placement {
    let element = Element::of(animation);
    let space = hud::get(id, &element);
    let [mut x, mut y] = space.position(&element, screen);
    if space.anchor_x == 0.5 {
        x += shift[0];
    }
    if space.anchor_y == 0.5 {
        y += shift[1];
    }
    Placement {
        x,
        y,
        width: element.width(space.scale),
        height: element.height(space.scale),
        cell: element.cell_pixels(space.scale) as i32,
    }
}

/// What an icon draws: its current frame, cut to `progress` (the rocket icon) when given.
pub fn draw_icon(
    id: &str,
    animation: &PixelGridAnimation,
    progress: Option<f32>,
    blend: bool,
    screen: [f32; 2],
    shift: [f32; 2],
    out: &mut Vec<GuiDraw>,
) {
    let Some(frame) = animation.current_frame() else {
        return;
    };
    let at = place(id, animation, screen, shift);
    let cropped;
    let grid: &PixelGrid = match progress {
        Some(p) => match hud::crop(frame, p) {
            Some(c) => {
                cropped = c;
                &cropped
            }
            None => return,
        },
        None => frame,
    };
    out.push(GuiDraw::Push(vec![PoseOp::Translate(at.x, at.y)]));
    let mode = if blend { Blend::Crosshair } else { Blend::Textured };
    let cell = at.cell;
    for (gx, gy, len, color) in hud::runs(grid) {
        out.push(GuiDraw::Sprite {
            sprite: Cow::Borrowed(PIXEL_SPRITE),
            x: gx as i32 * cell,
            y: gy as i32 * cell,
            w: len as i32 * cell,
            h: cell,
            region: None,
            color: color as u32,
            blend: mode,
        });
    }
    out.push(GuiDraw::Pop);
}
