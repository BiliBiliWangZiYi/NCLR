//! The boxes of the originals' entity models (`ModelRenderer.addBox`), for block entity renderers.

/// A face to draw: its corners in blocks, from the top left against the clock as seen from its
/// front, and `[left, top, right, bottom]` of its sprite, in sixteenths.
pub type Quad = ([[f32; 3]; 4], [f32; 4]);

/// A box and where its unfolded sides are on its texture.
#[derive(Clone, Copy, Debug)]
pub struct ModelBox {
    /// The low corner and the size, in pixels.
    pub at: [f32; 3],
    pub size: [f32; 3],
    /// `ModelRenderer`'s texture offset, and the texture's size.
    pub offset: [f32; 2],
    pub texture: [f32; 2],
}

impl ModelBox {
    /// On the 64x32 texture a `ModelRenderer` has when it is given none.
    pub const fn new(at: [f32; 3], size: [f32; 3], offset: [f32; 2]) -> Self {
        Self {
            at,
            size,
            offset,
            texture: [64.0, 32.0],
        }
    }

    /// Down, up, north, south, west, east; `TexturedQuad`'s corners as the original pairs them.
    pub fn quads(&self) -> [Quad; 6] {
        let [x1, y1, z1] = self.at.map(|v| v / 16.0);
        let [w, h, d] = self.size;
        let [x2, y2, z2] = [x1 + w / 16.0, y1 + h / 16.0, z1 + d / 16.0];
        let [u, v] = self.offset;
        let uv = |left: f32, top: f32, right: f32, bottom: f32| {
            let [tw, th] = self.texture;
            let (x, y) = (16.0 / tw, 16.0 / th);
            [left * x, top * y, right * x, bottom * y]
        };
        // The sides are upside down and mirrored: these models are made for a flipped world.
        let low = v + d + h;
        [
            (
                [[x1, y1, z2], [x1, y1, z1], [x2, y1, z1], [x2, y1, z2]],
                uv(u + d, v, u + d + w, v + d),
            ),
            (
                [[x1, y2, z1], [x1, y2, z2], [x2, y2, z2], [x2, y2, z1]],
                uv(u + d + w, v + d, u + d + w * 2.0, v),
            ),
            (
                [[x2, y2, z1], [x2, y1, z1], [x1, y1, z1], [x1, y2, z1]],
                uv(u + d + w, low, u + d, v + d),
            ),
            (
                [[x1, y2, z2], [x1, y1, z2], [x2, y1, z2], [x2, y2, z2]],
                uv(u + d * 2.0 + w * 2.0, low, u + d * 2.0 + w, v + d),
            ),
            (
                [[x1, y2, z1], [x1, y1, z1], [x1, y1, z2], [x1, y2, z2]],
                uv(u + d, low, u, v + d),
            ),
            (
                [[x2, y2, z2], [x2, y1, z2], [x2, y1, z1], [x2, y2, z1]],
                uv(u + d * 2.0 + w, low, u + d + w, v + d),
            ),
        ]
    }
}

/// A box in a block, `low` to `high` in blocks, each side showing the part of its sprite it covers.
pub fn block_box(low: [f32; 3], high: [f32; 3]) -> [Quad; 6] {
    let ([x1, y1, z1], [x2, y2, z2]) = (low, high);
    let uv =
        |left: f32, top: f32, right: f32, bottom: f32| [left, top, right, bottom].map(|v| v * 16.0);
    let [down, up] = [1.0 - y1, 1.0 - y2];
    [
        (
            [[x1, y1, z2], [x1, y1, z1], [x2, y1, z1], [x2, y1, z2]],
            uv(x1, z1, x2, z2),
        ),
        (
            [[x1, y2, z1], [x1, y2, z2], [x2, y2, z2], [x2, y2, z1]],
            uv(x1, z1, x2, z2),
        ),
        (
            [[x2, y2, z1], [x2, y1, z1], [x1, y1, z1], [x1, y2, z1]],
            uv(1.0 - x2, up, 1.0 - x1, down),
        ),
        (
            [[x1, y2, z2], [x1, y1, z2], [x2, y1, z2], [x2, y2, z2]],
            uv(x1, up, x2, down),
        ),
        (
            [[x1, y2, z1], [x1, y1, z1], [x1, y1, z2], [x1, y2, z2]],
            uv(z1, up, z2, down),
        ),
        (
            [[x2, y2, z2], [x2, y1, z2], [x2, y1, z1], [x2, y2, z1]],
            uv(1.0 - z2, up, 1.0 - z1, down),
        ),
    ]
}

/// The turn that lays a model whose front is up onto its side, about the block's middle.
pub fn lay(front: &str) -> ([f32; 3], f32) {
    match front {
        "north" => ([1.0, 0.0, 0.0], -90.0),
        "south" => ([1.0, 0.0, 0.0], 90.0),
        "east" => ([0.0, 0.0, 1.0], -90.0),
        "west" => ([0.0, 0.0, 1.0], 90.0),
        "down" => ([0.0, 0.0, 1.0], 180.0),
        _ => ([1.0, 0.0, 0.0], 0.0),
    }
}
