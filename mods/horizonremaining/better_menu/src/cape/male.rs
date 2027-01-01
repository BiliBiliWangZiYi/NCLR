//! Draws capes in screens.
use crate::compat::*;
use crate::cape::bild::Stueck;
use crate::cape::klub::{Cape, ort};
use mod_api::DrawContext;

/// A filled rectangle with round corners.
pub fn rund(draw: &mut dyn DrawContext, [x, y, b, h]: [f32; 4], ecke: f32, farbe: u32) {
    let n = ecke as i32;
    for i in 0..n {
        let d = ecke - i as f32 - 0.5;
        let ein = (ecke - (ecke * ecke - d * d).max(0.0).sqrt()).round();
        draw.fill([x + ein, y + i as f32, b - 2.0 * ein, 1.0], farbe);
        draw.fill([x + ein, y + h - 1.0 - i as f32, b - 2.0 * ein, 1.0], farbe);
    }
    draw.fill([x, y + ecke, b, h - 2.0 * ecke], farbe);
}
#[derive(Clone, Copy, PartialEq)]
pub enum Weise {
    Grob,
    Klein,
}
impl Weise {
    /// `foto` for a photo; the game's own picture for the rest.
    pub fn von(c: &Cape, foto: Self) -> Self {
        if c.foto { foto } else { Self::Grob }
    }
}
/// The back of a cape, `h` high; with a time it sways.
pub fn umhang(draw: &mut dyn DrawContext, id: &str, weise: Weise, [x, y]: [f32; 2], h: f32, t: f32) {
    let b = h * 0.625;
    // Whole multiples of a tile's third, so no strip crosses a seam.
    const N: usize = 48;
    let schwung = |i: usize| if t == 0.0 { 0.0 } else { let f = i as f32 / N as f32; (t * 2.2 - f * 5.0).sin() * f * h * 0.022 };
    let sz = h / N as f32;
    for i in 0..N {
        let hell = if t == 0.0 { 255 } else { (241.0 + 14.0 * (t * 2.2 - i as f32 / N as f32 * 5.0).cos()) as u32 };
        let farbe = Some(0xFF00_0000 | hell << 16 | hell << 8 | hell);
        let (a, c) = (schwung(i), schwung(i + 1));
        let mut stueck = |name: &str, x0: f32, x1: f32, u: [f32; 2], v: [f32; 2]| {
            let (o, un) = (y + i as f32 * sz, y + (i + 1) as f32 * sz);
            draw.sprite_quad(name, [[x + x0 + a, o], [x + x1 + a, o], [x + x1 + c, un], [x + x0 + c, un]], [[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]], farbe)
        };
        let f = [i as f32 / N as f32, (i + 1) as f32 / N as f32];
        let da = match weise {
            Weise::Grob => stueck(&ort(id, Stueck::Grund), 0.0, b, [1.0 / 64.0, 11.0 / 64.0], f.map(|f| (1.0 + 16.0 * f) / 32.0)),
            Weise::Klein => stueck(&ort(id, Stueck::Vorschau), 0.0, b, [0.0, 40.0 / 64.0], f),
        };
        if !da {
            rund(draw, [x, y, b, h], 4.0, 0x18FF_FFFF);
            return;
        }
    }
}
